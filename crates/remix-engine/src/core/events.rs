// The event writer (`--events FD`, docs/events.md version 1): one JSON object per line, flushed at once.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Event lines with sorted keys and compact separators, `null` kept, UTF-8 not escaped: the bytes the
//! Python engine writes. `remix-events::to_line` puts `v` first and drops nulls, so it is not used.

use std::io::{self, Write};

use serde_json::{Map, Value, json};

use super::canonical;
use super::errors::{EngineError, Failure};

/// The event protocol's version.
pub const VERSION: u64 = 1;

/// Writes event objects to a sink it owns until it is dropped.
pub struct Events {
	out: Box<dyn Write + Send>,
}

impl Events {
	/// Events written to any sink (a test passes a buffer).
	pub fn new(out: Box<dyn Write + Send>) -> Self {
		Self { out }
	}

	/// Events on standard output, which then carries nothing else.
	pub fn stdout() -> Self {
		Self::new(Box::new(io::stdout()))
	}

	/// Events on an inherited descriptor, opened as `/dev/fd/N`. Windows has no such path, so a number there is a usage error.
	pub fn fd(number: u64) -> Result<Self, Failure> {
		#[cfg(unix)]
		{
			let file = std::fs::OpenOptions::new()
				.write(true)
				.open(format!("/dev/fd/{number}"))
				.map_err(|error| {
					EngineError::new(
						"file.missing",
						format!("--events {number}: the descriptor cannot be opened for writing"),
					)
					.with_detail(error.to_string())
				})?;
			Ok(Self::new(Box::new(file)))
		}
		#[cfg(not(unix))]
		{
			Err(Failure::Usage(format!(
				"--events {number}: only `-` (standard output) works on this host"
			)))
		}
	}

	/// The writer for the `--events` argument: none for no argument, standard output for `-`, a descriptor for a number.
	pub fn open(spec: Option<&str>) -> Result<Option<Self>, Failure> {
		match spec {
			None => Ok(None),
			Some("-") => Ok(Some(Self::stdout())),
			Some(text) if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) => {
				match text.parse::<u64>() {
					Ok(number) => Self::fd(number).map(Some),
					Err(_) => Err(bad_descriptor(text).into()),
				}
			}
			Some(text) => Err(bad_descriptor(text).into()),
		}
	}

	fn write(&mut self, kind: &str, fields: Value) -> io::Result<()> {
		let mut object: Map<String, Value> = match fields {
			Value::Object(map) => map,
			_ => Map::new(),
		};
		object.insert("v".into(), json!(VERSION));
		object.insert("kind".into(), json!(kind));
		let mut line = canonical::compact(&Value::Object(object));
		line.push('\n');
		self.out.write_all(line.as_bytes())?;
		self.out.flush()
	}

	/// A stage began: `n` of `of`.
	pub fn stage(&mut self, id: &str, n: u64, of: u64, title: &str) -> io::Result<()> {
		self.write("stage", json!({"id": id, "n": n, "of": of, "title": title}))
	}

	/// Progress in bytes.
	pub fn progress(&mut self, id: &str, done: u64, total: u64) -> io::Result<()> {
		self.progress_in(id, done, total, "bytes")
	}

	/// Progress in another unit.
	pub fn progress_in(&mut self, id: &str, done: u64, total: u64, unit: &str) -> io::Result<()> {
		self.write(
			"progress",
			json!({"id": id, "done": done, "total": total, "unit": unit}),
		)
	}

	/// A log line from the engine.
	pub fn log(&mut self, level: &str, text: &str) -> io::Result<()> {
		self.log_from(level, text, "engine")
	}

	/// A log line from another source (`remix` or `qemu`).
	pub fn log_from(&mut self, level: &str, text: &str, source: &str) -> io::Result<()> {
		self.write(
			"log",
			json!({"level": level, "text": text, "source": source}),
		)
	}

	/// A warning about a file or key.
	pub fn warning(&mut self, code: &str, text: &str, subject: Option<&str>) -> io::Result<()> {
		self.write(
			"warning",
			json!({"code": code, "text": text, "subject": subject}),
		)
	}

	/// An error, with the detail and subject kept as `null` when absent.
	pub fn error(
		&mut self,
		code: &str,
		message: &str,
		detail: Option<&str>,
		subject: Option<&str>,
	) -> io::Result<()> {
		self.write(
			"error",
			json!({"code": code, "message": message, "detail": detail, "subject": subject}),
		)
	}

	/// The `error` event of an [`EngineError`].
	pub fn engine_error(&mut self, error: &EngineError) -> io::Result<()> {
		self.error(
			error.code,
			&error.message,
			error.detail.as_deref(),
			error.subject.as_deref(),
		)
	}

	/// A file the command made; `kind_of` is `iso`, `payload`, `package`, `log`, `screenshot`, `parts` or `image`.
	pub fn artefact(&mut self, kind_of: &str, path: &str, sha256: &str) -> io::Result<()> {
		self.write(
			"artefact",
			json!({"kind_of": kind_of, "path": path, "sha256": sha256}),
		)
	}

	/// The last event: the outcome and, when there is one, the receipt.
	pub fn done(&mut self, outcome: &str, receipt: Option<&str>) -> io::Result<()> {
		self.write("done", json!({"outcome": outcome, "receipt": receipt}))
	}

	/// Flushes the sink.
	pub fn close(&mut self) -> io::Result<()> {
		self.out.flush()
	}
}

/// Python's `repr` of a short string, enough for a message: single quotes unless the text holds one and no double quote.
pub fn python_repr(text: &str) -> String {
	let quote = if text.contains('\'') && !text.contains('"') {
		'"'
	} else {
		'\''
	};
	let mut out = String::from(quote);
	for c in text.chars() {
		match c {
			'\\' => out.push_str("\\\\"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			'\t' => out.push_str("\\t"),
			c if c == quote => {
				out.push('\\');
				out.push(c);
			}
			c if (c as u32) < 0x20 || c as u32 == 0x7f => {
				out.push_str(&format!("\\x{:02x}", c as u32))
			}
			c => out.push(c),
		}
	}
	out.push(quote);
	out
}

fn bad_descriptor(text: &str) -> EngineError {
	EngineError::new(
		"file.missing",
		format!(
			"--events wants a file descriptor number or -, not {}",
			python_repr(text)
		),
	)
}

/// A command given both `--json` and `--events -` is a usage error: both want standard output.
pub fn check_standard_output(json: bool, events: Option<&str>) -> Result<(), Failure> {
	if json && events == Some("-") {
		return Err(Failure::Usage(
			"--json and --events - both write to standard output".into(),
		));
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use std::sync::{Arc, Mutex};

	use super::*;

	#[derive(Clone, Default)]
	struct Capture(Arc<Mutex<Vec<u8>>>);

	impl Write for Capture {
		fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
			self.0.lock().unwrap().extend_from_slice(buf);
			Ok(buf.len())
		}
		fn flush(&mut self) -> io::Result<()> {
			Ok(())
		}
	}

	fn collect(write: impl FnOnce(&mut Events)) -> String {
		let capture = Capture::default();
		let mut events = Events::new(Box::new(capture.clone()));
		write(&mut events);
		let bytes = capture.0.lock().unwrap().clone();
		String::from_utf8(bytes).unwrap()
	}

	#[test]
	fn every_kind_has_its_shape_and_the_version_with_sorted_keys() {
		let text = collect(|e| {
			e.stage("cabinet", 4, 7, "Write the remix cabinet").unwrap();
			e.progress("extract", 1_048_576, 432_013_312).unwrap();
			e.log("info", "hello").unwrap();
			e.warning(
				"WARN-UNDECLARED",
				"no licence",
				Some("files/Quill/QUILL32.EXE"),
			)
			.unwrap();
			e.error(
				"guard.mismatch",
				"changed",
				Some("why"),
				Some("i386/txtsetup.sif"),
			)
			.unwrap();
			e.artefact("iso", "afterglow-remix.iso", &"ab".repeat(32))
				.unwrap();
			e.done("built", None).unwrap();
		});
		let lines: Vec<&str> = text.lines().collect();
		assert_eq!(
			lines[0],
			r#"{"id":"cabinet","kind":"stage","n":4,"of":7,"title":"Write the remix cabinet","v":1}"#
		);
		assert_eq!(
			lines[1],
			r#"{"done":1048576,"id":"extract","kind":"progress","total":432013312,"unit":"bytes","v":1}"#
		);
		assert_eq!(
			lines[2],
			r#"{"kind":"log","level":"info","source":"engine","text":"hello","v":1}"#
		);
		assert_eq!(
			lines[3],
			r#"{"code":"WARN-UNDECLARED","kind":"warning","subject":"files/Quill/QUILL32.EXE","text":"no licence","v":1}"#
		);
		assert_eq!(
			lines[4],
			r#"{"code":"guard.mismatch","detail":"why","kind":"error","message":"changed","subject":"i386/txtsetup.sif","v":1}"#
		);
		assert_eq!(
			lines[5],
			format!(
				r#"{{"kind":"artefact","kind_of":"iso","path":"afterglow-remix.iso","sha256":"{}","v":1}}"#,
				"ab".repeat(32)
			)
		);
		assert_eq!(
			lines[6],
			r#"{"kind":"done","outcome":"built","receipt":null,"v":1}"#
		);
		assert_eq!(text.matches('\n').count(), 7);
	}

	#[test]
	fn absent_fields_stay_as_null() {
		let text = collect(|e| {
			e.error("tool.missing", "gone", None, None).unwrap();
			e.warning("W", "t", None).unwrap();
		});
		assert_eq!(
			text.lines().next().unwrap(),
			r#"{"code":"tool.missing","detail":null,"kind":"error","message":"gone","subject":null,"v":1}"#
		);
		assert!(text.contains(r#""subject":null"#));
	}

	#[test]
	fn text_with_a_newline_stays_on_one_line_and_is_not_escaped_to_ascii() {
		let text = collect(|e| e.log("info", "two\nlines — kept").unwrap());
		assert_eq!(text.matches('\n').count(), 1);
		assert_eq!(
			text,
			"{\"kind\":\"log\",\"level\":\"info\",\"source\":\"engine\",\"text\":\"two\\nlines — kept\",\"v\":1}\n"
		);
	}

	#[test]
	fn no_events_option_gives_no_writer() {
		assert!(Events::open(None).unwrap().is_none());
	}

	#[test]
	fn a_bad_descriptor_is_a_file_missing_error() {
		for bad in ["x", "", "-1", "1.5"] {
			match Events::open(Some(bad)) {
				Err(Failure::Engine(error)) => {
					assert_eq!(error.code, "file.missing");
					assert!(
						error
							.message
							.starts_with("--events wants a file descriptor number or -, not "),
						"{}",
						error.message
					);
				}
				_ => panic!("{bad:?} should be refused"),
			}
		}
	}

	#[test]
	fn the_event_stream_and_a_json_document_do_not_share_standard_output() {
		assert!(matches!(
			check_standard_output(true, Some("-")),
			Err(Failure::Usage(_))
		));
		assert!(check_standard_output(true, Some("3")).is_ok());
		assert!(check_standard_output(false, Some("-")).is_ok());
	}

	#[test]
	fn python_repr_picks_quotes_like_python() {
		assert_eq!(python_repr("x"), "'x'");
		assert_eq!(python_repr("it's"), "\"it's\"");
		assert_eq!(python_repr("a\\b"), "'a\\\\b'");
	}

	#[cfg(unix)]
	#[test]
	fn a_descriptor_that_is_a_pipe_receives_the_lines() {
		use std::io::Read;
		use std::os::fd::AsRawFd;
		let (mut reader, writer) = std::io::pipe().unwrap();
		let mut events = Events::fd(writer.as_raw_fd() as u64).unwrap();
		events.log("info", "x").unwrap();
		drop(events);
		drop(writer);
		let mut text = String::new();
		reader.read_to_string(&mut text).unwrap();
		assert_eq!(
			text,
			"{\"kind\":\"log\",\"level\":\"info\",\"source\":\"engine\",\"text\":\"x\",\"v\":1}\n"
		);
	}
}
