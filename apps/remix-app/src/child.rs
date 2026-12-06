// The only child processes the app starts: `remix`, in its own process group, read through `remix-events`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Spawning, reading and cancelling (`docs/app-screens.md`, "It never runs QEMU itself").
//!
//! The app runs `remix` and nothing else of its own accord: `build`, `verify`, `check`, `doctor` and
//! `licences fetch --yes`. A streaming child gets its own process group (`process_group(0)`, so its PID is its
//! group's id), its standard output is read on one thread through [`remix_events::LineReader`], and the events are
//! posted in batches of at most [`BATCH_WINDOW`], so a build that writes thousands of lines a second costs the UI
//! thread one message every few frames. Cancel signals the PID the app holds, never a name; after the grace period
//! the child's own group is ended. The signals are sent with `kill(1)` by number, because the app has no `unsafe`
//! and no signal crate (swap: `rustix` or `nix` when the manifest may change).

use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use remix_events::{Envelope, Event, Level, LineReader, Source};

/// How long events are gathered before they are posted.
pub const BATCH_WINDOW: Duration = Duration::from_millis(40);

/// The most events one message carries.
pub const BATCH_MAX: usize = 4000;

static BIN: Mutex<Option<PathBuf>> = Mutex::new(None);
static GRACE: Mutex<Option<Duration>> = Mutex::new(None);

/// Uses this `remix` (a test points it at a script) until it is set to `None`. The program's own environment cannot be
/// changed without `unsafe`, so the tests set these instead of `REMIX_BIN` and `REMIX_APP_CANCEL_GRACE`.
pub fn override_bin(path: Option<PathBuf>) {
	*BIN.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = path;
}

/// Uses this grace period after Cancel until it is set to `None`.
pub fn override_grace(grace: Option<Duration>) {
	*GRACE
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner()) = grace;
}

/// Where `remix` is: the override, else `$REMIX_BIN`, else `remix` on the path.
pub fn remix_bin() -> PathBuf {
	if let Some(path) = BIN
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner())
		.clone()
	{
		return path;
	}
	std::env::var_os("REMIX_BIN")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("remix"))
}

/// How long a cancelled build has to say `done` before its group is ended: 30 seconds, or
/// `$REMIX_APP_CANCEL_GRACE` seconds (tests shorten it).
pub fn cancel_grace() -> Duration {
	if let Some(grace) = *GRACE
		.lock()
		.unwrap_or_else(|poisoned| poisoned.into_inner())
	{
		return grace;
	}
	std::env::var("REMIX_APP_CANCEL_GRACE")
		.ok()
		.and_then(|text| text.parse::<f64>().ok())
		.filter(|seconds| *seconds >= 0.0)
		.map(Duration::from_secs_f64)
		.unwrap_or(Duration::from_secs(30))
}

/// The program that opens a folder or a file for the person (`$REMIX_OPEN`, else `xdg-open`).
pub fn opener() -> PathBuf {
	std::env::var_os("REMIX_OPEN")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from("xdg-open"))
}

/// Asks the desktop to open `path`. The answer is not waited for.
pub fn open_path(path: &Path) {
	let _ = Command::new(opener())
		.arg(path)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.spawn();
}

/// The arguments every `remix` call starts with: the folder, the work folder and JSON.
pub fn base_args(dir: &Path, work: &Path, offline: bool) -> Vec<String> {
	let mut args = vec![
		"--json".to_string(),
		"--dir".to_string(),
		dir.to_string_lossy().to_string(),
		"--work".to_string(),
		work.to_string_lossy().to_string(),
	];
	if offline {
		args.push("--offline".to_string());
	}
	args
}

/// A running child the app started: its PID and whether it has ended.
#[derive(Clone, Debug)]
pub struct ChildHandle {
	pid: u32,
	ended: Arc<AtomicBool>,
}

impl ChildHandle {
	/// The PID the app holds.
	pub fn pid(&self) -> u32 {
		self.pid
	}

	/// Whether the child has exited.
	pub fn ended(&self) -> bool {
		self.ended.load(Ordering::SeqCst)
	}

	/// SIGTERM to the child's PID only. False when it had already ended.
	pub fn terminate(&self) -> bool {
		if self.ended() {
			return false;
		}
		signal(&["-s", "TERM", &self.pid.to_string()])
	}

	/// SIGKILL to the child's own process group (its PID is the group's id). False when it had already ended and its
	/// group is empty.
	pub fn kill_group(&self) -> bool {
		signal(&["-s", "KILL", "--", &format!("-{}", self.pid)])
	}
}

fn signal(args: &[&str]) -> bool {
	Command::new("kill")
		.args(args)
		.stdin(Stdio::null())
		.stdout(Stdio::null())
		.stderr(Stdio::null())
		.status()
		.is_ok_and(|status| status.success())
}

/// What the reader hands over.
#[derive(Debug)]
pub enum Piece {
	/// Events, with the time since the child started when the batch was closed.
	Events(Vec<Event>, Duration),
	/// The child ended with this exit code (`None` when a signal ended it).
	Ended(Option<i32>, Duration),
}

fn log(text: impl Into<String>, source: Source) -> Event {
	Event::Log {
		level: Level::Info,
		text: text.into(),
		source,
	}
}

/// Starts `remix` with `args` in its own process group and reads its events. `post` is called from a reader thread
/// with each batch and once more when the child has ended. A line that is not an event, and anything on standard
/// error, becomes a `log` line with source `remix`.
pub fn spawn_stream(
	args: &[String],
	post: impl Fn(Piece) + Send + Sync + 'static,
) -> Result<ChildHandle, String> {
	let mut command = Command::new(remix_bin());
	command
		.args(args)
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped());
	#[cfg(unix)]
	{
		use std::os::unix::process::CommandExt;
		command.process_group(0);
	}
	let mut child = command
		.spawn()
		.map_err(|error| format!("{}: {error}", remix_bin().display()))?;
	let started = Instant::now();
	let handle = ChildHandle {
		pid: child.id(),
		ended: Arc::new(AtomicBool::new(false)),
	};
	let stdout = child.stdout.take().expect("piped");
	let stderr = child.stderr.take().expect("piped");
	let (sender, receiver) = mpsc::channel::<Event>();
	let post = Arc::new(post);

	let errors = sender.clone();
	let err_thread = std::thread::spawn(move || {
		for line in BufReader::new(stderr).lines().map_while(Result::ok) {
			if !line.trim().is_empty() {
				let _ = errors.send(log(line, Source::Remix));
			}
		}
	});
	let out = sender;
	let out_thread = std::thread::spawn(move || {
		// A line that is not an event becomes a log line, so nothing the child says is lost.
		let reader = BufReader::new(stdout);
		let mut text = String::new();
		let mut reader = reader;
		loop {
			text.clear();
			match reader.read_line(&mut text) {
				Ok(0) | Err(_) => break,
				Ok(_) => {}
			}
			let line = text.trim_end_matches(['\n', '\r']);
			if line.trim().is_empty() {
				continue;
			}
			let event = match LineReader::new(line.as_bytes()).next() {
				Some(Ok(Envelope { event, .. })) => event,
				_ => log(line, Source::Remix),
			};
			if out.send(event).is_err() {
				break;
			}
		}
	});

	let ended = Arc::clone(&handle.ended);
	let batcher_post = Arc::clone(&post);
	let waiter = Arc::new(Mutex::new(Some(child)));
	std::thread::spawn(move || {
		// Gathers events for a short window, then posts them; when both pipes close, waits for the exit.
		while let Ok(first) = receiver.recv() {
			let mut batch = vec![first];
			let window = Instant::now();
			while batch.len() < BATCH_MAX {
				let left = BATCH_WINDOW.saturating_sub(window.elapsed());
				match receiver.recv_timeout(left) {
					Ok(event) => batch.push(event),
					Err(_) => break,
				}
			}
			batcher_post(Piece::Events(batch, started.elapsed()));
		}
		let _ = out_thread.join();
		let _ = err_thread.join();
		let code = waiter
			.lock()
			.ok()
			.and_then(|mut child| child.take())
			.and_then(|mut child| child.wait().ok())
			.and_then(|status| status.code());
		ended.store(true, Ordering::SeqCst);
		batcher_post(Piece::Ended(code, started.elapsed()));
	});
	Ok(handle)
}

/// Runs `remix` to its end and returns what it printed on standard output (a one-shot command: `check`, `doctor`).
pub fn run_once(args: &[String]) -> Result<(Option<i32>, Vec<Event>), String> {
	let mut output = Command::new(remix_bin())
		.args(args)
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()
		.map_err(|error| format!("{}: {error}", remix_bin().display()))?;
	let mut text = String::new();
	if let Some(mut out) = output.stdout.take() {
		let _ = out.read_to_string(&mut text);
	}
	let status = output.wait().map_err(|error| error.to_string())?;
	let events = LineReader::new(text.as_bytes())
		.filter_map(Result::ok)
		.map(|envelope| envelope.event)
		.collect();
	Ok((status.code(), events))
}
