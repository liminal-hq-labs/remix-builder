// What a command prints: a result line or text on success, an error object or a message on failure.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Output (`docs/events.md`, "The `--json` output"). A one-shot command with `--json` prints zero
//! or more `warning` lines, then exactly one `result` or `error` line on standard output and
//! nothing else; people's text goes to standard error. Without `--json` the result is text on
//! standard output.

use std::process::ExitCode;

use remix_events::{Envelope, Event, ResultEvent, to_line};
use serde_json::Value;

use crate::error::CliError;

/// A warning printed before the result.
#[derive(Debug)]
pub struct Warning {
	/// The stable code.
	pub code: String,
	/// The text.
	pub text: String,
	/// What it is about.
	pub subject: Option<String>,
}

/// A command's success.
#[derive(Debug)]
pub struct Reply {
	/// The `data` of the `result` object.
	pub data: Value,
	/// The text without `--json`.
	pub human: String,
	/// Warnings, printed first.
	pub warnings: Vec<Warning>,
	/// The exit code: 0, or 3 for a host that is not ready.
	pub exit: u8,
	/// The command already wrote its own output (a streaming command's event lines); only the
	/// exit code is left to give.
	pub streamed: bool,
}

impl Reply {
	/// A reply that ends with exit code 0.
	pub fn new(data: Value, human: impl Into<String>) -> Self {
		Reply {
			data,
			human: human.into(),
			warnings: Vec::new(),
			exit: 0,
			streamed: false,
		}
	}

	/// The end of a streaming command, which has printed everything itself.
	pub fn streamed(exit: u8) -> Self {
		Reply {
			data: Value::Null,
			human: String::new(),
			warnings: Vec::new(),
			exit,
			streamed: true,
		}
	}
}

/// Prints a success and gives its exit code.
pub fn success(command: &str, json: bool, reply: Reply) -> ExitCode {
	if reply.streamed {
		return ExitCode::from(reply.exit);
	}
	if json {
		for warning in &reply.warnings {
			let event = Event::Warning {
				code: warning.code.clone(),
				text: warning.text.clone(),
				subject: warning.subject.clone(),
			};
			println!("{}", to_line(&Envelope::new(event)));
		}
		let event = Event::Result(ResultEvent {
			command: command.to_string(),
			data: reply.data,
		});
		println!("{}", to_line(&Envelope::new(event)));
	} else {
		for warning in &reply.warnings {
			eprintln!("remix: warning: {}", warning.text);
		}
		if !reply.human.is_empty() {
			print!("{}", reply.human);
			if !reply.human.ends_with('\n') {
				println!();
			}
		}
	}
	ExitCode::from(reply.exit)
}

/// Prints a failure and gives its exit code.
pub fn failure(json: bool, error: &CliError) -> ExitCode {
	if json {
		println!(
			"{}",
			to_line(&Envelope::new(Event::Error(error.to_event())))
		);
	} else {
		eprintln!("{}", error.render());
	}
	ExitCode::from(error.exit_code())
}
