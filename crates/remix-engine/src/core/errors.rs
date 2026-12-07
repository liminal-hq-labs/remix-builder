// The one error type the engine raises on purpose, and the codes it may carry (docs/events.md and INTERFACES.md).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `EngineError` and `Failure`, the two things a command can end with besides success.

use std::fmt;
use std::io;

/// Every code an [`EngineError`] may carry.
pub const CODES: &[&str] = &[
	"base.kind",
	"base.mismatch",
	"base.missing",
	"boot.timeout",
	"build.locked",
	"engine.missing",
	"file.missing",
	"folder.unsafe",
	"guard.mismatch",
	"image.failed",
	"key.invalid",
	"key.unsupported",
	"kit.mismatch",
	"lock.drift",
	"kvm.absent",
	"logon.failed",
	"memory.cap",
	"not-built",
	"tool.missing",
	"tool.version",
	"trim.dangling",
	"trim.needed",
	"trim.protected",
	"trim.unknown",
];

/// A failure the engine explains: `code` is one of [`CODES`], `message` says what went wrong,
/// `detail` and `subject` add where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineError {
	/// The machine-readable code.
	pub code: &'static str,
	/// What went wrong, in one line.
	pub message: String,
	/// More about it, printed on a second line.
	pub detail: Option<String>,
	/// The file, tool or key it is about.
	pub subject: Option<String>,
}

impl EngineError {
	/// A new error. An unknown code is a bug in the engine, so it panics, as the Python engine raised `ValueError`.
	pub fn new(code: &'static str, message: impl Into<String>) -> Self {
		assert!(CODES.contains(&code), "unknown error code {code:?}");
		Self {
			code,
			message: message.into(),
			detail: None,
			subject: None,
		}
	}

	/// Adds the detail line.
	pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
		self.detail = Some(detail.into());
		self
	}

	/// Adds the subject.
	pub fn with_subject(mut self, subject: impl Into<String>) -> Self {
		self.subject = Some(subject.into());
		self
	}
}

impl fmt::Display for EngineError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.message)
	}
}

impl std::error::Error for EngineError {}

/// What a command returns instead of an exit code 0 or a code of its own.
#[derive(Debug)]
pub enum Failure {
	/// A failure the engine explains: exit 1 and, with events, an `error` event.
	Engine(EngineError),
	/// The command line was wrong in a way only the command could see: exit 2.
	Usage(String),
	/// A write or read failed. A broken pipe exits 1 silently.
	Io(io::Error),
}

impl From<EngineError> for Failure {
	fn from(error: EngineError) -> Self {
		Self::Engine(error)
	}
}

impl From<io::Error> for Failure {
	fn from(error: io::Error) -> Self {
		Self::Io(error)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_error_carries_its_parts() {
		let error = EngineError::new("tool.missing", "xorriso is not installed")
			.with_detail("it reads the disc")
			.with_subject("xorriso");
		assert_eq!(error.code, "tool.missing");
		assert_eq!(error.to_string(), "xorriso is not installed");
		assert_eq!(error.detail.as_deref(), Some("it reads the disc"));
		assert_eq!(error.subject.as_deref(), Some("xorriso"));
	}

	#[test]
	#[should_panic(expected = "unknown error code")]
	fn an_unknown_code_is_a_bug() {
		let _ = EngineError::new("no.such.code", "x");
	}

	#[test]
	fn the_codes_are_unique() {
		let mut seen = CODES.to_vec();
		seen.sort_unstable();
		seen.dedup();
		assert_eq!(seen.len(), CODES.len());
	}
}
