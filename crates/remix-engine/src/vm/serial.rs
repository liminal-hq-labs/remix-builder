// The first-logon log as the guest's serial port carries it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix: start NONCE`, `remix: status ACTION NONCE RC` and `remix: done NONCE` (INTERFACES.md, "The first-logon log"), found
//! anywhere in the text, since a kernel message may share the line.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex_lite::Regex;
use serde_json::{Value, json};

fn patterns() -> &'static (Regex, Regex, Regex) {
	static PATTERNS: OnceLock<(Regex, Regex, Regex)> = OnceLock::new();
	PATTERNS.get_or_init(|| {
		(
			Regex::new(r"remix: start ([0-9A-Za-z]+)").unwrap(),
			Regex::new(r"remix: status (\S+) ([0-9A-Za-z]+) (\d+)").unwrap(),
			Regex::new(r"remix: done ([0-9A-Za-z]+)").unwrap(),
		)
	})
}

/// What a serial log says about the first logon, in the order it said it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LogonLog {
	/// The nonce of each `start` line.
	pub started: Vec<String>,
	/// Each `status` line: the action id, the nonce and the exit code.
	pub statuses: Vec<(String, String, i64)>,
	/// The nonce of each `done` line.
	pub done: Vec<String>,
}

impl LogonLog {
	/// Every nonce the log carries.
	pub fn nonces(&self) -> BTreeSet<String> {
		self.started
			.iter()
			.chain(self.done.iter())
			.chain(self.statuses.iter().map(|(_, nonce, _)| nonce))
			.cloned()
			.collect()
	}

	/// The report's `first_logon.actions`: each action's id and exit code, the last word for an id that appears twice, in the order
	/// each id first appeared.
	pub fn actions(&self) -> Vec<Value> {
		let mut order: Vec<&str> = Vec::new();
		let mut last: Vec<i64> = Vec::new();
		for (id, _, rc) in &self.statuses {
			match order.iter().position(|seen| seen == id) {
				Some(at) => last[at] = *rc,
				None => {
					order.push(id);
					last.push(*rc);
				}
			}
		}
		order
			.iter()
			.zip(last)
			.map(|(id, rc)| json!({"id": id, "rc": rc}))
			.collect()
	}
}

/// Reads a serial log.
pub fn parse(text: &str) -> LogonLog {
	let (start, status, done) = patterns();
	let mut log = LogonLog::default();
	for line in text.replace('\r', "\n").split('\n') {
		log.started
			.extend(start.captures_iter(line).map(|found| found[1].to_string()));
		for found in status.captures_iter(line) {
			let rc = found[3].parse().unwrap_or(i64::MAX);
			log.statuses
				.push((found[1].to_string(), found[2].to_string(), rc));
		}
		log.done
			.extend(done.captures_iter(line).map(|found| found[1].to_string()));
	}
	log
}

/// Why the first logon failed, or `None` when it did not: a different nonce, a non-zero status, or no `done` for this nonce.
pub fn judge(log: &LogonLog, nonce: &str) -> Option<String> {
	if let Some(other) = log.nonces().into_iter().find(|seen| seen != nonce) {
		return Some(format!(
			"the first-logon log carries the nonce {other}, not this build's {nonce}"
		));
	}
	for (id, _, rc) in &log.statuses {
		if *rc != 0 {
			return Some(format!("the first-logon action {id} ended with {rc}"));
		}
	}
	if !log.done.iter().any(|seen| seen == nonce) {
		return Some("the first logon never wrote 'remix: done' to the serial port".into());
	}
	None
}

#[cfg(test)]
mod tests {
	use super::*;

	const NONCE: &str = "3f9c0a7e5d21b864";

	fn good() -> String {
		format!(
			"remix: start {NONCE}\r\nremix: status shortcut-01 {NONCE} 0\r\nremix: status file-01 {NONCE} 0\r\nremix: done {NONCE}\r\n"
		)
	}

	#[test]
	fn start_status_and_done_are_read_in_order() {
		let logged = parse(&good());
		assert_eq!(logged.started, [NONCE]);
		assert_eq!(logged.done, [NONCE]);
		assert_eq!(
			logged.statuses,
			[
				("shortcut-01".into(), NONCE.into(), 0),
				("file-01".into(), NONCE.into(), 0)
			]
		);
		assert_eq!(
			logged.actions(),
			[
				json!({"id": "shortcut-01", "rc": 0}),
				json!({"id": "file-01", "rc": 0})
			]
		);
		assert_eq!(judge(&logged, NONCE), None);
	}

	#[test]
	fn lines_are_found_among_kernel_noise_and_with_a_trailing_space() {
		let text = format!(
			"(WIN32K) paint\r\nremix: start {NONCE} \r\nXXremix: status a-01 {NONCE} 0 \r\nboot\r\nremix: done {NONCE} \r\n"
		);
		assert_eq!(judge(&parse(&text), NONCE), None);
	}

	#[test]
	fn a_different_nonce_fails() {
		let why = judge(&parse(&good().replace(NONCE, "0123456789abcdef")), NONCE).unwrap();
		assert!(why.contains("0123456789abcdef") && why.contains(NONCE));
	}

	#[test]
	fn a_nonzero_status_fails_and_names_the_action() {
		let text = good().replace(&format!("file-01 {NONCE} 0"), &format!("file-01 {NONCE} 1"));
		let why = judge(&parse(&text), NONCE).unwrap();
		assert!(why.contains("file-01") && why.contains('1'));
	}

	#[test]
	fn a_log_with_no_done_line_fails() {
		let why = judge(
			&parse(&good().replace(&format!("remix: done {NONCE}\r\n"), "")),
			NONCE,
		)
		.unwrap();
		assert!(why.contains("done"));
		assert!(judge(&parse(""), NONCE).is_some() && parse("").actions().is_empty());
	}

	#[test]
	fn a_done_line_for_another_nonce_is_not_this_builds() {
		let text = format!("remix: start {NONCE}\r\nremix: done 0123456789abcdef\r\n");
		assert!(
			judge(&parse(&text), NONCE)
				.unwrap()
				.contains("0123456789abcdef")
		);
	}

	#[test]
	fn the_last_status_of_an_id_wins() {
		let text = format!(
			"remix: status a-01 {NONCE} 1\nremix: status b-01 {NONCE} 0\nremix: status a-01 {NONCE} 0\n"
		);
		assert_eq!(
			parse(&text).actions(),
			[
				json!({"id": "a-01", "rc": 0}),
				json!({"id": "b-01", "rc": 0})
			]
		);
	}
}
