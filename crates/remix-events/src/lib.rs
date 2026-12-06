// The event protocol: the objects `remix-engine` and `remix` write, one JSON object per line.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The event protocol, version 1 (`docs/events.md`, `docs/briefs/engine/INTERFACES.md` "Events").
//!
//! Every line is one compact JSON object with `"v":1` first and `"kind"` second. A reader refuses
//! a larger `v`, ignores fields it does not know, and keeps reading after a bad line.

pub mod catalogue;

use std::collections::BTreeMap;
use std::io::BufRead;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The protocol version this crate reads and writes.
pub const PROTOCOL: u32 = 1;

/// A line that could not be read as an event.
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
	/// The line is not JSON, or not an event this reader understands.
	#[error("not an event: {0}")]
	Malformed(String),
	/// The line has no `v` field.
	#[error("the line has no protocol version")]
	NoVersion,
	/// The line's `v` is larger than [`PROTOCOL`].
	#[error("protocol version {0} is newer than this reader's version {PROTOCOL}")]
	Version(u64),
	/// The input could not be read.
	#[error("could not read the event stream: {0}")]
	Io(#[from] std::io::Error),
}

impl ProtocolError {
	/// The catalogue code for this error.
	pub fn code(&self) -> &'static str {
		"engine.protocol"
	}
}

/// What `progress` counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
	/// Bytes.
	Bytes,
	/// Files.
	Files,
}

/// A `log` line's level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
	/// Debug.
	Debug,
	/// Information.
	Info,
}

/// Who wrote a `log` line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
	/// `remix-engine`.
	Engine,
	/// `remix`.
	Remix,
	/// QEMU.
	Qemu,
}

/// What kind of file an `artefact` event names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtefactKind {
	/// A disc image.
	Iso,
	/// A payload manifest.
	Payload,
	/// The licence package.
	Package,
	/// A log.
	Log,
	/// A test-boot screenshot.
	Screenshot,
	/// The `v86` disk parts.
	Parts,
	/// The `v86` image.
	Image,
	/// `out/receipt.json`; `remix`'s own.
	Receipt,
}

/// How a run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
	/// The build finished.
	Built,
	/// The test boot passed.
	Verified,
	/// The run failed.
	Failed,
	/// The run was cancelled.
	Cancelled,
}

/// An `error` event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ErrorEvent {
	/// The stable code (`errors/catalogue.toml`).
	pub code: String,
	/// The message, in words.
	pub message: String,
	/// Technical text folded under "Details".
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub detail: Option<String>,
	/// What the error is about, such as a path.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub subject: Option<String>,
	/// The catalogue's `{placeholders}`; `remix`'s own errors only.
	#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
	pub args: BTreeMap<String, String>,
	/// Other fields, such as `command` and `package` on `not-built`; never from the engine.
	#[serde(flatten)]
	pub extra: BTreeMap<String, Value>,
}

/// A `result` event: the answer of a one-shot `remix --json` command. The engine never writes one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResultEvent {
	/// The command's name.
	pub command: String,
	/// The command's answer.
	pub data: Value,
}

/// One event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
	/// A stage started.
	Stage {
		/// The stage's id.
		id: String,
		/// Its number, from 1.
		n: u32,
		/// How many stages there are.
		of: u32,
		/// Its title.
		title: String,
	},
	/// Determinate progress inside the current stage.
	Progress {
		/// The stage's id.
		id: String,
		/// How much is done.
		done: u64,
		/// How much there is.
		total: u64,
		/// What is counted.
		unit: Unit,
	},
	/// A log line.
	Log {
		/// Its level.
		level: Level,
		/// Its text.
		text: String,
		/// Who wrote it.
		source: Source,
	},
	/// Something the user may want to know; never stops a build.
	Warning {
		/// The stable code.
		code: String,
		/// The text.
		text: String,
		/// What it is about.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		subject: Option<String>,
	},
	/// The run stopped.
	Error(ErrorEvent),
	/// A file was written.
	Artefact {
		/// The file's kind (`kind_of`, because `kind` is the event's).
		kind_of: ArtefactKind,
		/// Where it is.
		path: String,
		/// Its SHA-256, when known.
		#[serde(default, skip_serializing_if = "Option::is_none")]
		sha256: Option<String>,
	},
	/// The run finished; always the last event of a streaming command.
	Done {
		/// How it ended.
		outcome: Outcome,
		/// The receipt's path, when there is one.
		#[serde(default)]
		receipt: Option<String>,
	},
	/// A one-shot command's answer.
	Result(ResultEvent),
}

/// An event with its protocol version.
#[derive(Clone, Debug, PartialEq)]
pub struct Envelope {
	/// The protocol version.
	pub v: u32,
	/// The event.
	pub event: Event,
}

impl Envelope {
	/// An event at the current protocol version.
	pub fn new(event: Event) -> Self {
		Envelope { v: PROTOCOL, event }
	}
}

#[derive(Serialize)]
struct Flat<'a> {
	v: u32,
	#[serde(flatten)]
	event: &'a Event,
}

/// Read one line.
pub fn parse_line(line: &str) -> Result<Envelope, ProtocolError> {
	let value: Value = serde_json::from_str(line.trim())
		.map_err(|error| ProtocolError::Malformed(error.to_string()))?;
	let Value::Object(mut map) = value else {
		return Err(ProtocolError::Malformed(
			"the line is not an object".to_string(),
		));
	};
	let v = map.remove("v").ok_or(ProtocolError::NoVersion)?;
	let v = v
		.as_u64()
		.ok_or_else(|| ProtocolError::Malformed("`v` is not a number".to_string()))?;
	if v > u64::from(PROTOCOL) {
		return Err(ProtocolError::Version(v));
	}
	let event = serde_json::from_value(Value::Object(map))
		.map_err(|error| ProtocolError::Malformed(error.to_string()))?;
	Ok(Envelope { v: v as u32, event })
}

/// Write one event as a compact JSON line, `v` first and `kind` second, without a newline.
pub fn to_line(envelope: &Envelope) -> String {
	let flat = Flat {
		v: envelope.v,
		event: &envelope.event,
	};
	serde_json::to_string(&flat).expect("an event always serializes")
}

/// Reads events from a stream, one per line, and keeps going after a bad line.
pub struct LineReader<R: BufRead> {
	reader: R,
}

impl<R: BufRead> LineReader<R> {
	/// Reads from `reader`.
	pub fn new(reader: R) -> Self {
		LineReader { reader }
	}
}

impl<R: BufRead> Iterator for LineReader<R> {
	type Item = Result<Envelope, ProtocolError>;

	fn next(&mut self) -> Option<Self::Item> {
		loop {
			let mut line = String::new();
			match self.reader.read_line(&mut line) {
				Ok(0) => return None,
				Ok(_) if line.trim().is_empty() => continue,
				Ok(_) => return Some(parse_line(&line)),
				Err(error) => return Some(Err(ProtocolError::Io(error))),
			}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Cursor;

	fn round_trip(line: &str) {
		let parsed = parse_line(line).unwrap();
		assert_eq!(to_line(&parsed), line);
	}

	#[test]
	fn every_kind_round_trips() {
		round_trip(
			r#"{"v":1,"kind":"stage","id":"cabinet","n":4,"of":7,"title":"Write the remix cabinet"}"#,
		);
		round_trip(
			r#"{"v":1,"kind":"progress","id":"extract","done":1048576,"total":432013312,"unit":"bytes"}"#,
		);
		round_trip(r#"{"v":1,"kind":"log","level":"info","text":"hello","source":"engine"}"#);
		round_trip(
			r#"{"v":1,"kind":"warning","code":"WARN-UNDECLARED","text":"x","subject":"files/Quill/QUILL32.EXE"}"#,
		);
		round_trip(r#"{"v":1,"kind":"warning","code":"WARN-CONTACT","text":"x"}"#);
		round_trip(
			r#"{"v":1,"kind":"error","code":"guard.mismatch","message":"m","detail":"d","subject":"i386/txtsetup.sif"}"#,
		);
		round_trip(
			r#"{"v":1,"kind":"error","code":"not-built","message":"remix build is not built yet","command":"build","package":"WP-RMX-7"}"#,
		);
		round_trip(r#"{"v":1,"kind":"artefact","kind_of":"iso","path":"a.iso","sha256":"ab"}"#);
		round_trip(r#"{"v":1,"kind":"done","outcome":"built","receipt":null}"#);
		round_trip(r#"{"v":1,"kind":"result","command":"set","data":{"journal":"remix set a b"}}"#);
	}

	#[test]
	fn an_error_keeps_its_args_and_extra_fields() {
		let line = r#"{"v":1,"kind":"error","code":"folder.unsafe","message":"m","args":{"path":"/","reason":"r"},"command":"init"}"#;
		let Event::Error(error) = parse_line(line).unwrap().event else {
			panic!("not an error")
		};
		assert_eq!(error.args["path"], "/");
		assert_eq!(error.extra["command"], "init");
		assert_eq!(to_line(&parse_line(line).unwrap()), line);
	}

	#[test]
	fn a_larger_version_is_refused() {
		let error =
			parse_line(r#"{"v":2,"kind":"done","outcome":"built","receipt":null}"#).unwrap_err();
		assert!(matches!(error, ProtocolError::Version(2)));
		assert_eq!(error.code(), "engine.protocol");
	}

	#[test]
	fn unknown_fields_are_ignored() {
		let line = r#"{"v":1,"kind":"stage","id":"a","n":1,"of":2,"title":"t","colour":"red"}"#;
		let Event::Stage { id, .. } = parse_line(line).unwrap().event else {
			panic!("not a stage")
		};
		assert_eq!(id, "a");
	}

	#[test]
	fn a_line_without_a_version_is_refused() {
		assert!(matches!(
			parse_line(r#"{"kind":"done","outcome":"built","receipt":null}"#),
			Err(ProtocolError::NoVersion)
		));
	}

	#[test]
	fn a_bad_line_does_not_stop_the_reader() {
		let text = "not json\n\n{\"v\":1,\"kind\":\"done\",\"outcome\":\"failed\",\"receipt\":null}\n{\"v\":9,\"kind\":\"x\"}\n{\"v\":1,\"kind\":\"log\",\"level\":\"debug\",\"text\":\"t\",\"source\":\"qemu\"}\n";
		let results: Vec<_> = LineReader::new(Cursor::new(text)).collect();
		assert_eq!(results.len(), 4);
		assert!(results[0].is_err());
		assert!(results[1].is_ok());
		assert!(matches!(results[2], Err(ProtocolError::Version(9))));
		assert!(results[3].is_ok());
	}

	#[test]
	fn every_artefact_kind_is_lowercase_on_the_wire() {
		for kind in [
			"iso",
			"payload",
			"package",
			"log",
			"screenshot",
			"parts",
			"image",
			"receipt",
		] {
			round_trip(&format!(
				r#"{{"v":1,"kind":"artefact","kind_of":"{kind}","path":"p"}}"#
			));
		}
	}
}
