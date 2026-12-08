// The state of one build (or test boot), changed only by the events `remix` sends.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A [`BuildRun`] is plain data: the stage list, the determinate progress where there is some, the log, the newest
//! test-boot picture and how the run ended. [`BuildRun::apply`] is the only way events change it, so a recorded stream
//! replayed through it gives the same screen every time (the clock is the `Duration` each batch carries, never the
//! wall clock).

use std::path::PathBuf;
use std::time::Duration;

use lintel_widgets::log_view::{BatchSummary, LogBuffer, Severity};
use remix_events::{ArtefactKind, ErrorEvent, Event, Level, Outcome, Unit};

use crate::child::ChildHandle;
use crate::i18n::{Key, msg};
use crate::report::clock;

/// The most lines the log view keeps.
pub const LOG_LINES: usize = 200_000;

/// What the log shows.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum LogFilter {
	/// Every line.
	#[default]
	All,
	/// Warnings and errors.
	Warnings,
	/// Errors only.
	Errors,
}

impl LogFilter {
	/// Whether a line of this severity shows.
	pub fn shows(self, severity: Severity) -> bool {
		match self {
			LogFilter::All => true,
			LogFilter::Warnings => matches!(severity, Severity::Warning | Severity::Error),
			LogFilter::Errors => severity == Severity::Error,
		}
	}
}

/// What is running.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RunKind {
	/// `remix build`, with or without the test boot.
	Build {
		/// Whether `--test-boot` was given.
		test_boot: bool,
	},
	/// `remix licences fetch`.
	Fetch,
}

/// One stage the run has reached.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageRow {
	/// The id.
	pub id: String,
	/// The title the event carried.
	pub title: String,
	/// Its number, from 1.
	pub n: u32,
	/// When it started.
	pub started: Duration,
	/// When the next stage (or the end) came.
	pub finished: Option<Duration>,
}

/// The catalogue string for a stage id the app knows.
pub fn stage_key(id: &str) -> Option<Key> {
	Some(match id {
		"preflight" => msg::STAGE_PREFLIGHT,
		"folder" => msg::STAGE_FOLDER,
		"base" => msg::STAGE_BASE,
		"extract" => msg::STAGE_EXTRACT,
		"cabinet" => msg::STAGE_CABINET,
		"live" => msg::STAGE_LIVE,
		"iso" => msg::STAGE_ISO,
		"licences" => msg::STAGE_LICENCES,
		"package" => msg::STAGE_PACKAGE,
		"boot_install" => msg::STAGE_BOOT_INSTALL,
		"boot_logon" => msg::STAGE_BOOT_LOGON,
		_ => return None,
	})
}

/// What applying a batch calls for.
#[derive(Debug, Default)]
pub struct Applied {
	/// The newest test-boot picture the batch named.
	pub screenshot: Option<PathBuf>,
	/// What the live region should say now (at most every ten seconds).
	pub announce: Option<String>,
	/// What the assertive live region should say: the first error of the run, once.
	pub alert: Option<String>,
	/// What the batch held.
	pub summary: BatchSummary,
}

/// One run.
pub struct BuildRun {
	/// Its number, so a late message from an older run is dropped.
	pub id: u64,
	/// What it is.
	pub kind: RunKind,
	/// The stages reached.
	pub stages: Vec<StageRow>,
	/// How many stages there will be, as the newest `stage` said.
	pub of: u32,
	/// Determinate progress inside the current stage.
	pub progress: Option<(u64, u64, Unit)>,
	/// The time of the newest message, from the start.
	pub now: Duration,
	/// Every line.
	pub all: LogBuffer,
	/// The lines the filter shows (the same buffer when it shows all).
	pub shown: LogBuffer,
	/// The filter.
	pub filter: LogFilter,
	/// The newest test-boot picture.
	pub shot: Option<PathBuf>,
	/// The `error` event that stopped it.
	pub error: Option<ErrorEvent>,
	/// Warnings so far.
	pub warnings: usize,
	/// Errors so far.
	pub errors: usize,
	/// How it ended, from its `done`.
	pub outcome: Option<(Outcome, Option<String>)>,
	/// The exit code, once the process ended (`Some(None)`: a signal).
	pub exit: Option<Option<i32>>,
	/// The process, while it runs.
	pub handle: Option<ChildHandle>,
	/// Cancel was asked for and the child has not said `done`.
	pub stopping: bool,
	/// The child was ended by the app after the grace period.
	pub forced: bool,
	/// Whether the log follows its tail.
	pub follow: bool,
	/// When the live region last spoke.
	pub announced: Option<Duration>,
	/// An error has been announced; the assertive region speaks once per run.
	pub alerted: bool,
	/// The recipe changed after the run began.
	pub stale: bool,
	/// Lines the log view dropped off its start.
	pub dropped: usize,
	/// The lines of the log, for the file the run writes beside the receipt (kept only to count).
	pub lines: usize,
}

fn stamp(at: Duration) -> String {
	clock(at.as_secs())
}

impl BuildRun {
	/// A run that has just started.
	pub fn new(id: u64, kind: RunKind) -> BuildRun {
		let all = LogBuffer::new();
		BuildRun {
			id,
			kind,
			stages: Vec::new(),
			of: 0,
			progress: None,
			now: Duration::ZERO,
			shown: all.clone(),
			all,
			filter: LogFilter::All,
			shot: None,
			error: None,
			warnings: 0,
			errors: 0,
			outcome: None,
			exit: None,
			handle: None,
			stopping: false,
			forced: false,
			follow: true,
			announced: None,
			alerted: false,
			stale: false,
			dropped: 0,
			lines: 0,
		}
	}

	/// Whether the process is still running (it has not ended and has not said `done`).
	pub fn running(&self) -> bool {
		self.exit.is_none()
	}

	/// The index of the stage showing as current.
	pub fn current(&self) -> Option<usize> {
		if self.outcome.is_some() {
			return None;
		}
		self.stages.len().checked_sub(1)
	}

	/// Changes the filter and refills the shown buffer.
	pub fn set_filter(&mut self, filter: LogFilter) {
		self.filter = filter;
		if filter == LogFilter::All {
			self.shown = self.all.clone();
			return;
		}
		let shown = LogBuffer::new();
		for index in 0..self.all.len() {
			if let Some((severity, text)) = self.all.line(index)
				&& filter.shows(severity)
			{
				shown.push(severity, &text);
			}
		}
		self.shown = shown;
	}

	fn push(&mut self, out: &mut Vec<(Severity, String)>, severity: Severity, line: String) {
		self.lines += 1;
		// A drive build keeps the run's lines in the interface's log ring, where `logs` and `wait_for` can see them.
		#[cfg(feature = "drive")]
		lintel_drive::log::push(
			match severity {
				Severity::Debug => lintel_drive::protocol::LogLevel::Debug,
				Severity::Warning => lintel_drive::protocol::LogLevel::Warn,
				Severity::Error => lintel_drive::protocol::LogLevel::Error,
				_ => lintel_drive::protocol::LogLevel::Info,
			},
			"remix",
			line.clone(),
		);
		out.push((severity, line));
	}

	/// Applies a batch of events seen at `at`.
	pub fn apply(&mut self, events: Vec<Event>, at: Duration) -> Applied {
		self.now = at;
		let mut applied = Applied::default();
		let mut lines: Vec<(Severity, String)> = Vec::new();
		for event in events {
			let t = stamp(at);
			match event {
				Event::Stage { id, n, of, title } => {
					if let Some(last) = self.stages.last_mut() {
						last.finished = Some(at);
					}
					self.progress = None;
					self.of = of;
					let line = format!("{t} stage {n} of {of}: {title}");
					self.stages.push(StageRow {
						id,
						title,
						n,
						started: at,
						finished: None,
					});
					self.push(&mut lines, Severity::Info, line);
				}
				Event::Progress {
					done, total, unit, ..
				} => self.progress = Some((done, total, unit)),
				Event::Log {
					level,
					text,
					source,
				} => {
					let severity = match level {
						Level::Debug => Severity::Debug,
						Level::Info => Severity::classify(&text),
					};
					let severity = if severity == Severity::Debug && level == Level::Info {
						Severity::Info
					} else {
						severity
					};
					let source = format!("{source:?}").to_lowercase();
					self.push(&mut lines, severity, format!("{t} {source}: {text}"));
				}
				Event::Warning {
					code,
					text,
					subject,
				} => {
					self.warnings += 1;
					let subject = subject.map(|s| format!(" ({s})")).unwrap_or_default();
					self.push(
						&mut lines,
						Severity::Warning,
						format!("{t} warning {code}: {text}{subject}"),
					);
				}
				Event::Error(error) => {
					self.errors += 1;
					if !self.alerted {
						self.alerted = true;
						let (title, what, _) = crate::report::error_words(&error);
						applied.alert = Some(
							crate::i18n::t(msg::COMMON_ERROR_EDIT)
								.arg("title", title)
								.arg("what", what)
								.resolve(),
						);
					}
					self.push(
						&mut lines,
						Severity::Error,
						format!("{t} error {}: {}", error.code, error.message),
					);
					if let Some(detail) = error.detail.as_deref() {
						for line in detail.lines() {
							self.push(&mut lines, Severity::Error, format!("{t}   {line}"));
						}
					}
					self.error = Some(error);
				}
				Event::Artefact {
					kind_of,
					path,
					sha256,
				} => {
					if kind_of == ArtefactKind::Screenshot {
						applied.screenshot = Some(PathBuf::from(&path));
						self.shot = Some(PathBuf::from(&path));
					}
					let kind = format!("{kind_of:?}").to_lowercase();
					let sum = sha256
						.map(|sum| format!(" {}", sum.chars().take(12).collect::<String>()))
						.unwrap_or_default();
					self.push(
						&mut lines,
						Severity::Info,
						format!("{t} wrote {kind} {path}{sum}"),
					);
				}
				Event::Done { outcome, receipt } => {
					if let Some(last) = self.stages.last_mut() {
						last.finished = Some(at);
					}
					self.progress = None;
					self.stopping = false;
					self.outcome = Some((outcome, receipt));
				}
				Event::Result(_) => {}
			}
		}
		applied.summary = self.all.extend(
			lines
				.iter()
				.map(|(severity, line)| (*severity, line.as_str())),
		);
		if self.filter != LogFilter::All {
			self.shown.extend(
				lines
					.iter()
					.filter(|(severity, _)| self.filter.shows(*severity))
					.map(|(severity, line)| (*severity, line.as_str())),
			);
		}
		self.trim();
		let due = self
			.announced
			.is_none_or(|last| at.saturating_sub(last) >= Duration::from_secs(10));
		if due
			&& let Some(row) = self.stages.last()
			&& (self.announced.is_some() || applied.summary.lines > 0)
		{
			let title = stage_key(&row.id)
				.map(crate::i18n::s)
				.unwrap_or_else(|| row.title.clone());
			let words = if self.of > 0 {
				crate::i18n::t(msg::ANNOUNCE_STAGE).arg("of", self.of)
			} else {
				crate::i18n::t(msg::ANNOUNCE_STAGE_OPEN)
			};
			applied.announce = Some(words.arg("n", row.n).arg("title", title).resolve());
			self.announced = Some(at);
		}
		applied
	}

	/// Keeps the newest [`LOG_LINES`] lines: past 5% over, the buffer is rebuilt from its tail.
	fn trim(&mut self) {
		if self.all.len() <= LOG_LINES + LOG_LINES / 20 {
			return;
		}
		let start = self.all.len() - LOG_LINES;
		self.dropped += start;
		let kept = LogBuffer::new();
		let lines: Vec<(Severity, String)> = (start..self.all.len())
			.filter_map(|i| self.all.line(i))
			.collect();
		kept.extend(
			lines
				.iter()
				.map(|(severity, line)| (*severity, line.as_str())),
		);
		self.all = kept;
		let filter = self.filter;
		self.set_filter(filter);
	}

	/// Seconds the stage at `index` has taken, or took.
	pub fn stage_seconds(&self, index: usize) -> u64 {
		let Some(row) = self.stages.get(index) else {
			return 0;
		};
		row.finished
			.unwrap_or(self.now)
			.saturating_sub(row.started)
			.as_secs()
	}
}
