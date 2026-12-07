// The relay: one place every event of a run passes through on its way to the log, the events file and the screen.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The reporter. Every line the engine writes, and every event `remix` adds, goes through here:
//! to standard output with `--events` or `--json`, to `build.events.jsonl` as it was received, to
//! `build.log` as text, and without `--events` to standard error as plain text. Stage events are
//! renumbered so a whole run counts from 1.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::Instant;

use remix_events::{
	ArtefactKind, Envelope, ErrorEvent, Event, Level, Outcome, Source, catalogue, to_line,
};

use super::{now_secs, rfc3339};
use crate::error::CliError;

/// A stage that has finished, for the receipt.
#[derive(Clone, Debug, PartialEq)]
pub struct StageTime {
	/// The stage's id.
	pub id: String,
	/// Its title.
	pub title: String,
	/// How long it took, to a tenth of a second.
	pub seconds: f64,
}

/// A file an `artefact` event named.
#[derive(Clone, Debug, PartialEq)]
pub struct Artefact {
	/// Its kind.
	pub kind: ArtefactKind,
	/// Its path, relative to the stage (and so to `out/`).
	pub path: String,
}

/// The sink for a run's events.
#[derive(Debug)]
pub struct Reporter {
	events_mode: bool,
	total: u32,
	n: u32,
	current: Option<(String, String, Instant)>,
	/// The stages that have finished.
	pub stages: Vec<StageTime>,
	/// The files the run named.
	pub artefacts: Vec<Artefact>,
	/// The code of the last `error` event relayed.
	pub last_error: Option<String>,
	events_file: Option<File>,
	log_file: Option<File>,
}

/// A message for people, from an `error` event: the catalogue's title, what to do and the details.
///
/// The engine's errors carry no `args`, so what a placeholder names is read from the error's
/// `subject` (the file, path or stage it is about) when the event does not give it.
pub fn render_error(error: &ErrorEvent) -> String {
	let mut args = error.args.clone();
	if let Some(subject) = &error.subject {
		for name in ["file", "path", "stage", "name"] {
			args.entry(name.to_string())
				.or_insert_with(|| subject.clone());
		}
	}
	let mut text = match catalogue::lookup(&error.code) {
		Some(entry) => format!(
			"{}\n{}",
			entry.title,
			catalogue::render(&entry.what_to_do, &args)
		),
		None => error.message.clone(),
	};
	if let Some(detail) = error.detail.as_deref().filter(|d| !d.trim().is_empty()) {
		text.push_str("\nDetails:\n");
		text.push_str(detail.trim_end());
	}
	text
}

fn clock() -> String {
	let stamp = rfc3339(now_secs());
	stamp[11..19].to_string()
}

impl Reporter {
	/// A reporter for a run of `total` stages. With `events_mode` the event lines go to standard
	/// output and nothing else does.
	pub fn new(events_mode: bool, total: u32) -> Reporter {
		Reporter {
			events_mode,
			total,
			n: 0,
			current: None,
			stages: Vec::new(),
			artefacts: Vec::new(),
			last_error: None,
			events_file: None,
			log_file: None,
		}
	}

	/// Whether event lines are the output.
	pub fn events_mode(&self) -> bool {
		self.events_mode
	}

	/// Starts writing `<name>.log` and `<name>.events.jsonl` in `dir` (the stage folder).
	pub fn attach(&mut self, dir: &Path, name: &str) -> Result<(), CliError> {
		let open = |file: String| {
			let path = dir.join(file);
			File::create(&path).map_err(|error| remix_model::ModelError::io(&path, error))
		};
		self.log_file = Some(open(format!("{name}.log"))?);
		self.events_file = Some(open(format!("{name}.events.jsonl"))?);
		Ok(())
	}

	/// Lets go of the log and events files, so the folder they are in can be renamed (Windows
	/// refuses to rename a folder with a file open in it). Lines are dropped from the files until
	/// [`Reporter::resume_files`].
	pub fn release_files(&mut self) {
		self.log_file = None;
		self.events_file = None;
	}

	/// Opens the files [`Reporter::attach`] made again, in `dir`, to add to them.
	pub fn resume_files(&mut self, dir: &Path, name: &str) -> Result<(), CliError> {
		let open = |file: String| {
			let path = dir.join(file);
			OpenOptions::new()
				.append(true)
				.open(&path)
				.map_err(|error| remix_model::ModelError::io(&path, error))
		};
		self.log_file = Some(open(format!("{name}.log"))?);
		self.events_file = Some(open(format!("{name}.events.jsonl"))?);
		Ok(())
	}

	/// Writes one line to every sink. `text` is the plain rendering, when the event has one.
	fn put(&mut self, line: &str, text: Option<String>) {
		if self.events_mode {
			let stdout = std::io::stdout();
			let mut out = stdout.lock();
			let _ = out.write_all(format!("{line}\n").as_bytes());
			let _ = out.flush();
		}
		if let Some(file) = self.events_file.as_mut() {
			let _ = file.write_all(format!("{line}\n").as_bytes());
		}
		if let Some(text) = text {
			if let Some(file) = self.log_file.as_mut() {
				let stamped: String = text
					.lines()
					.map(|part| format!("[{}] {part}\n", clock()))
					.collect();
				let _ = file.write_all(stamped.as_bytes());
			}
			if !self.events_mode {
				eprintln!("{text}");
			}
		}
	}

	fn finish_stage(&mut self) {
		if let Some((id, title, started)) = self.current.take() {
			let seconds = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
			self.stages.push(StageTime { id, title, seconds });
		}
	}

	/// Closes the last stage's timing.
	pub fn close(&mut self) {
		self.finish_stage();
	}

	/// A stage starts, `remix`'s own or the engine's; the number counts the run from 1.
	pub fn stage(&mut self, id: &str, title: &str) {
		self.finish_stage();
		self.n += 1;
		self.total = self.total.max(self.n);
		self.current = Some((id.to_string(), title.to_string(), Instant::now()));
		let event = Event::Stage {
			id: id.to_string(),
			n: self.n,
			of: self.total,
			title: title.to_string(),
		};
		let text = format!("{}/{} {title}", self.n, self.total);
		self.put(&to_line(&Envelope::new(event)), Some(text));
	}

	/// Relays a good line from the engine as received (a stage is renumbered; `done` is not
	/// relayed: `remix` ends the run with its own).
	pub fn relay(&mut self, raw: &str, envelope: &Envelope) {
		match &envelope.event {
			Event::Stage { id, title, .. } => self.stage(id, title),
			Event::Done { .. } | Event::Result(_) => {}
			Event::Progress { .. } => self.put(raw, None),
			Event::Log { text, level, .. } => {
				let text = if *level == Level::Debug {
					format!("(debug) {text}")
				} else {
					text.clone()
				};
				self.put(raw, Some(text));
			}
			Event::Warning { text, .. } => self.put(raw, Some(format!("warning: {text}"))),
			Event::Error(error) => {
				self.last_error = Some(error.code.clone());
				self.put(raw, Some(render_error(error)));
			}
			Event::Artefact { kind_of, path, .. } => {
				self.artefacts.push(Artefact {
					kind: *kind_of,
					path: path.clone(),
				});
				self.put(raw, Some(format!("wrote {path}")));
			}
		}
	}

	/// A log line of `remix`'s own.
	pub fn log(&mut self, text: &str) {
		let event = Event::Log {
			level: Level::Info,
			text: text.to_string(),
			source: Source::Remix,
		};
		self.put(&to_line(&Envelope::new(event)), Some(text.to_string()));
	}

	/// A line the engine wrote to standard error: kept in the log, shown to people, never an event.
	pub fn engine_stderr(&mut self, text: &str) {
		if let Some(file) = self.log_file.as_mut() {
			let _ = file.write_all(format!("[{}] engine: {text}\n", clock()).as_bytes());
		}
		eprintln!("{text}");
	}

	/// A warning of `remix`'s own.
	pub fn warning(&mut self, code: &str, text: &str, subject: Option<&str>) {
		let event = Event::Warning {
			code: code.to_string(),
			text: text.to_string(),
			subject: subject.map(str::to_string),
		};
		self.put(
			&to_line(&Envelope::new(event)),
			Some(format!("warning: {text}")),
		);
	}

	/// An `error` of `remix`'s own, rendered from the catalogue.
	pub fn error(&mut self, error: &CliError) {
		let event = error.to_event();
		self.last_error = Some(event.code.clone());
		let text = render_error(&event);
		self.put(&to_line(&Envelope::new(Event::Error(event))), Some(text));
	}

	/// An `artefact` of `remix`'s own (the package, the receipt).
	pub fn artefact(&mut self, kind: ArtefactKind, path: &str, sha256: Option<String>) {
		if kind != ArtefactKind::Receipt {
			self.artefacts.push(Artefact {
				kind,
				path: path.to_string(),
			});
		}
		let event = Event::Artefact {
			kind_of: kind,
			path: path.to_string(),
			sha256,
		};
		self.put(
			&to_line(&Envelope::new(event)),
			Some(format!("wrote {path}")),
		);
	}

	/// The last event of the run.
	pub fn done(&mut self, outcome: Outcome, receipt: Option<&str>) {
		self.finish_stage();
		let event = Event::Done {
			outcome,
			receipt: receipt.map(str::to_string),
		};
		let text = format!("done: {}", format!("{outcome:?}").to_lowercase());
		self.put(&to_line(&Envelope::new(event)), Some(text));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_error_is_shown_from_the_catalogue_with_its_details() {
		let mut error = ErrorEvent {
			code: "build.locked".to_string(),
			message: "m".to_string(),
			detail: Some("held by 42".to_string()),
			subject: None,
			args: Default::default(),
			extra: Default::default(),
		};
		error.args.insert("pid".to_string(), "42".to_string());
		let text = render_error(&error);
		assert!(text.starts_with("This remix is already building\n"));
		assert!(text.contains("process 42"));
		assert!(text.ends_with("Details:\nheld by 42"));
		error.code = "guard.mismatch".to_string();
		error.subject = Some("i386/txtsetup.sif".to_string());
		assert!(render_error(&error).contains("i386/txtsetup.sif is not the published one"));
		error.code = "no.such.code".to_string();
		assert!(render_error(&error).starts_with("m\n"));
	}

	#[test]
	fn stages_count_the_run_from_one_whoever_wrote_them() {
		let mut reporter = Reporter::new(false, 3);
		reporter.stage("preflight", "Check");
		reporter.stage("folder", "Read the folder");
		reporter.stage("a", "A");
		reporter.stage("b", "B");
		assert_eq!(reporter.n, 4);
		assert_eq!(reporter.total, 4);
		reporter.close();
		assert_eq!(reporter.stages.len(), 4);
	}
}
