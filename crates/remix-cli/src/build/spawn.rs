// Running one engine command: relay its lines, forward a cancel, end its process group when it ignores one.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The supervisor. It reads the engine's output as it is written, relays each good line, turns a
//! bad one into a `log`, and on a cancel sends SIGTERM to the engine's own PID, waits for its
//! `done`, then ends the process group the engine leads. It signals nothing else, ever.

use std::ffi::OsString;
use std::process::ExitStatus;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use remix_events::{ErrorEvent, Event, Outcome, ProtocolError, parse_line};

use super::cancel::Cancel;
use super::relay::Reporter;
use super::{Stop, cancel_grace, memory_cap, scope_available};
use crate::context::Ctx;
use crate::engine::{Engine, Line};
use crate::error::CliError;

/// What the engine's standard output carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
	/// Event lines (`--events -`); the run succeeds when the engine says `done` and exits 0.
	Events,
	/// Nothing structured (`kit`); each line is logged and the run succeeds on exit 0.
	Plain,
}

/// How a successful engine run ended.
#[derive(Debug, PartialEq, Eq)]
pub struct Ran {
	/// The outcome the engine's `done` named (none in [`Mode::Plain`]).
	pub outcome: Option<Outcome>,
}

fn error_from_event(event: &ErrorEvent) -> CliError {
	let mut error = CliError::new(&event.code, event.message.clone());
	error.detail = event.detail.clone();
	error.subject = event.subject.clone();
	error.args = event.args.clone();
	// An engine error often carries no `detail` placeholder; the catalogue's text may need one.
	error
		.args
		.entry("detail".to_string())
		.or_insert_with(|| event.message.clone());
	error
}

fn describe(status: &ExitStatus) -> String {
	match (status.code(), crate::sys::signal_of(status)) {
		(Some(code), _) => format!("exit code {code}"),
		(None, Some(signal)) => format!("signal {signal}"),
		_ => "an unknown status".to_string(),
	}
}

fn gib(bytes: u64) -> String {
	let gib = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
	if (gib - gib.round()).abs() < 0.05 {
		format!("{} GB", gib.round() as u64)
	} else {
		format!("{gib:.1} GB")
	}
}

fn excerpt(line: &str) -> String {
	let mut text: String = line.chars().take(120).collect();
	if line.chars().count() > 120 {
		text.push('…');
	}
	text
}

/// Runs `args` as an engine command to the end and relays it. `Ok` means the engine finished
/// well; a failure, a cancel and a protocol error are a [`Stop`].
pub fn run_engine(
	reporter: &mut Reporter,
	engine: &Engine,
	ctx: &Ctx,
	name: &str,
	args: &[OsString],
	mode: Mode,
	cancel: &Cancel,
) -> Result<Ran, Stop> {
	let cap = memory_cap();
	let mut running = engine.spawn_streaming(ctx, args, cap, scope_available())?;
	let grace = cancel_grace();

	let mut done: Option<Outcome> = None;
	let mut engine_error: Option<ErrorEvent> = None;
	let mut fatal: Option<CliError> = None;
	let mut stderr_tail: Vec<String> = Vec::new();
	let mut terminate_sent: Option<Instant> = None;
	let mut killed = false;
	let mut cancelled = false;
	let mut status: Option<ExitStatus> = None;

	loop {
		match running.lines.recv_timeout(Duration::from_millis(20)) {
			Ok(Line::Out(line)) => match mode {
				Mode::Plain => {
					if !line.trim().is_empty() {
						reporter.log(&line);
					}
				}
				Mode::Events => {
					if line.trim().is_empty() {
						continue;
					}
					match parse_line(&line) {
						Ok(envelope) => {
							match &envelope.event {
								Event::Done { outcome, .. } => done = Some(*outcome),
								Event::Error(error) => engine_error = Some(error.clone()),
								_ => {}
							}
							reporter.relay(&line, &envelope);
						}
						Err(ProtocolError::Version(version)) => {
							fatal.get_or_insert_with(|| {
								CliError::new(
									"engine.protocol",
									format!("remix-engine {name} wrote protocol version {version}"),
								)
								.arg(
									"detail",
									format!(
										"The engine wrote protocol version {version}; remix reads version 1."
									),
								)
								.detail(excerpt(&line))
							});
							if terminate_sent.is_none() {
								terminate_sent = Some(Instant::now());
								crate::sys::terminate(&mut running.child);
							}
						}
						Err(error) => reporter.log(&format!(
							"the engine wrote a line that is not an event ({error}): {}",
							excerpt(&line)
						)),
					}
				}
			},
			Ok(Line::Err(line)) => {
				if !line.trim().is_empty() {
					reporter.engine_stderr(&line);
					stderr_tail.push(line);
					if stderr_tail.len() > 12 {
						stderr_tail.remove(0);
					}
				}
			}
			Err(RecvTimeoutError::Timeout) => {}
			Err(RecvTimeoutError::Disconnected) => std::thread::sleep(Duration::from_millis(10)),
		}

		if status.is_none() {
			if cancel.requested() && terminate_sent.is_none() {
				cancelled = true;
				terminate_sent = Some(Instant::now());
				crate::sys::terminate(&mut running.child);
			}
			if let Some(sent) = terminate_sent
				&& !killed && sent.elapsed() >= grace
			{
				killed = true;
				// The child is not reaped yet, so its process group id is still its own.
				crate::sys::kill_group(&running.child);
			}
			// Look without reaping: a leader that has exited but not been waited for still holds
			// its group, so a cancelled run can end every process the engine started.
			let exited = crate::sys::has_exited(&mut running.child);
			if exited {
				if cancelled || fatal.is_some() {
					crate::sys::kill_group(&running.child);
				}
				status = running.child.wait().ok();
				// Take what the readers still hold, then stop.
				while let Ok(line) = running.lines.recv_timeout(Duration::from_millis(250)) {
					match line {
						Line::Out(line) if mode == Mode::Events => {
							if let Ok(envelope) = parse_line(&line) {
								match &envelope.event {
									Event::Done { outcome, .. } => done = Some(*outcome),
									Event::Error(error) => engine_error = Some(error.clone()),
									_ => {}
								}
								reporter.relay(&line, &envelope);
							}
						}
						Line::Out(line) => reporter.log(&line),
						Line::Err(line) => {
							if !line.trim().is_empty() {
								reporter.engine_stderr(&line);
								stderr_tail.push(line);
								if stderr_tail.len() > 12 {
									stderr_tail.remove(0);
								}
							}
						}
					}
				}
				break;
			}
		}
	}

	let status = status.expect("the loop ends with the child waited for");
	if let Some(error) = fatal {
		return Err(Stop::Failed {
			error,
			emitted: false,
		});
	}
	if cancelled
		|| cancel.requested()
		|| done == Some(Outcome::Cancelled)
		|| status.code() == Some(130)
	{
		return Err(Stop::Cancelled);
	}
	let finished = match mode {
		Mode::Events => {
			status.success() && matches!(done, Some(Outcome::Built | Outcome::Verified))
		}
		Mode::Plain => status.success(),
	};
	if finished {
		return Ok(Ran { outcome: done });
	}
	if let Some(event) = engine_error {
		return Err(Stop::Failed {
			error: error_from_event(&event),
			emitted: true,
		});
	}
	if crate::sys::signal_of(&status) == Some(9) || status.code() == Some(137) {
		let cap_text = gib(cap);
		return Err(Stop::Failed {
			error: CliError::new(
				"memory.cap",
				format!("remix-engine {name} ran out of its memory allowance ({cap_text})"),
			)
			.arg("cap", cap_text),
			emitted: false,
		});
	}
	let why = if mode == Mode::Events && status.success() {
		"exited without saying it was done".to_string()
	} else {
		format!("stopped with {}", describe(&status))
	};
	let mut error = CliError::new("engine.failed", format!("remix-engine {name} {why}"))
		.arg("detail", format!("remix-engine {name} {why}."));
	if !stderr_tail.is_empty() {
		error.detail = Some(stderr_tail.join("\n"));
	}
	Err(Stop::Failed {
		error,
		emitted: false,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_engine_error_without_a_detail_placeholder_gets_its_message() {
		let event = ErrorEvent {
			code: "lock.drift".to_string(),
			message: "the remix has drifted".to_string(),
			detail: None,
			subject: None,
			args: Default::default(),
			extra: Default::default(),
		};
		assert_eq!(
			error_from_event(&event).args["detail"],
			"the remix has drifted"
		);
	}

	#[test]
	fn sizes_are_shown_in_gibibytes() {
		assert_eq!(gib(3 * 1024 * 1024 * 1024), "3 GB");
		assert_eq!(gib(1536 * 1024 * 1024), "1.5 GB");
	}

	#[test]
	fn a_long_line_is_cut_for_the_log() {
		assert_eq!(excerpt("short"), "short");
		assert_eq!(excerpt(&"x".repeat(200)).chars().count(), 121);
	}

	#[cfg(unix)]
	#[test]
	fn an_exit_is_described_by_its_code_or_its_signal() {
		use std::os::unix::process::ExitStatusExt;
		assert_eq!(describe(&ExitStatus::from_raw(2 << 8)), "exit code 2");
		assert_eq!(describe(&ExitStatus::from_raw(9)), "signal 9");
	}
}
