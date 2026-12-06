// What a command can fail with: a catalogue code, a message and the placeholders its help fills in.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`CliError`], the one error every command returns. It becomes an `error` object with
//! `--json` and a line on standard error without, and its code picks the exit code.

use std::collections::BTreeMap;

use remix_events::{ErrorEvent, catalogue};
use remix_model::ModelError;
use serde_json::Value;

/// A command's failure.
#[derive(Debug)]
pub struct CliError {
	/// The catalogue code.
	pub code: String,
	/// The message, in words.
	pub message: String,
	/// Technical text.
	pub detail: Option<String>,
	/// What it is about.
	pub subject: Option<String>,
	/// The catalogue's placeholders.
	pub args: BTreeMap<String, String>,
	/// Other fields of the `error` object.
	pub extra: BTreeMap<String, Value>,
	/// The line people see when it differs from `message`.
	pub human: Option<String>,
}

impl CliError {
	/// An error with a code and a message.
	pub fn new(code: &str, message: impl Into<String>) -> Self {
		CliError {
			code: code.to_string(),
			message: message.into(),
			detail: None,
			subject: None,
			args: BTreeMap::new(),
			extra: BTreeMap::new(),
			human: None,
		}
	}

	/// Adds a placeholder.
	pub fn arg(mut self, name: &str, value: impl Into<String>) -> Self {
		self.args.insert(name.to_string(), value.into());
		self
	}

	/// Adds technical detail.
	pub fn detail(mut self, detail: impl Into<String>) -> Self {
		self.detail = Some(detail.into());
		self
	}

	/// The exit code the catalogue gives this code (1 when it has none).
	pub fn exit_code(&self) -> u8 {
		catalogue::lookup(&self.code)
			.map(|entry| entry.exit)
			.unwrap_or(1)
	}

	/// The `error` event for `--json`.
	pub fn to_event(&self) -> ErrorEvent {
		ErrorEvent {
			code: self.code.clone(),
			message: self.message.clone(),
			detail: self.detail.clone(),
			subject: self.subject.clone(),
			args: self.args.clone(),
			extra: self.extra.clone(),
		}
	}

	/// What to say on standard error.
	pub fn render(&self) -> String {
		let mut text = format!(
			"remix: {}",
			self.human.as_deref().unwrap_or(self.message.as_str())
		);
		let hint_codes = [
			"engine.missing",
			"engine.protocol",
			"engine.failed",
			"schema.drift",
			"lock.drift",
		];
		if hint_codes.contains(&self.code.as_str())
			&& let Some(entry) = catalogue::lookup(&self.code)
		{
			text.push_str("\n  ");
			text.push_str(&catalogue::render(&entry.what_to_do, &self.args));
		}
		if let Some(detail) = &self.detail {
			for line in detail.lines().filter(|line| !line.trim().is_empty()) {
				text.push_str("\n  ");
				text.push_str(line);
			}
		}
		text
	}
}

impl From<ModelError> for CliError {
	fn from(error: ModelError) -> Self {
		let mut mapped = CliError::new(error.code(), error.to_string());
		mapped.args = error.args();
		mapped
	}
}
