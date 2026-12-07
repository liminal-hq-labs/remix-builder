// A private QEMU machine: its own monitor socket, metadata, log and serial file in its own folder.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A foreground child of this process in its own process group. It is stopped through its monitor or, once its identity (pid,
//! start time, boot id and its own socket path on the command line) is confirmed, by signal; never by a process name.
//! Screenshots come from the monitor's `screendump`. A port of `engine/src/remix_engine/vm/vm.py`.
//!
//! Hosts: Linux confirms identity from `/proc`. macOS and Windows cannot, so the live child handle is the proof and a machine
//! recorded by an earlier run is [`Verdict::Unknown`], which is never signalled. On Windows the binary is run where it is
//! (a copy named `vmbox` would lose the DLLs QEMU loads from its own folder) and a stop that `quit` does not achieve ends with
//! `Child::kill`.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::{BuildHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::monitor;
use super::ppm::ppm_to_png;
use super::procinfo::{QemuChild, Signal, VmHost};
use crate::core::canonical::write_string;
use crate::core::log::{Clock, civil, log};

/// The machine definition, recorded in each machine's metadata beside the QEMU version.
pub const MACHINE: &str = "pc";
/// The vendor is pinned because under KVM `pentium3` keeps the host's CPUID vendor: a golden disk installed on an AMD runner then
/// sees an Intel runner's CPU as new hardware, installs it and grows the SYSTEM hive. A Pentium III is Intel, so every host
/// reports the same.
pub const CPU: &str = "pentium3,vendor=GenuineIntel";

/// What a recorded process turned out to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
	/// Alive and confirmed as this machine.
	Ours,
	/// No such process.
	Gone,
	/// The pid now belongs to something else.
	NotOurs,
	/// The host will not say.
	Unknown,
}

/// Why the machine did not start, answer or stop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VmError {
	/// The machine did not start, did not answer or did not stop.
	Failed(String),
	/// Still alive after the monitor, a signal and a kill, or could not be stopped safely.
	Stop(String),
	/// A process is recorded as this machine but the host will not confirm it, so nothing was signalled.
	Identity(String),
}

impl fmt::Display for VmError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			Self::Failed(text) | Self::Stop(text) | Self::Identity(text) => f.write_str(text),
		}
	}
}

impl std::error::Error for VmError {}

fn failed(text: impl Into<String>) -> VmError {
	VmError::Failed(text.into())
}

/// How the machine ended. A guest's own shutdown and, with the machine's `-no-reboot`, its restart both end QEMU with status 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExitRecord {
	/// The exit status (negative: a signal), `None` when it is not known.
	pub status: Option<i32>,
	/// `guest-shutdown`, `guest-shutdown-or-reboot`, `stopped`, `qemu-error`, `killed-by-signal` or `gone`.
	pub reason: &'static str,
}

impl ExitRecord {
	/// Whether the end was not the guest's own.
	pub fn unexpected(&self) -> bool {
		matches!(self.reason, "qemu-error" | "killed-by-signal")
	}
}

/// What to run: one raw disk, an optional CD and how it boots.
#[derive(Debug, Clone)]
pub struct VmSpec {
	/// The raw disk.
	pub disk: PathBuf,
	/// A CD.
	pub cdrom: Option<PathBuf>,
	/// `c` the disk, `d` the CD.
	pub boot_order: Option<String>,
	/// Guest memory.
	pub memory_mb: u32,
	/// The `-accel` value (`kvm`, `tcg,thread=multi`, `hvf`, `whpx`).
	pub accel: String,
	/// The drive's cache mode.
	pub disk_cache: String,
	/// False: a guest restart ends the run, which is how each install stage finishes.
	pub allow_reboot: bool,
	/// More QEMU arguments (the `v86` image's sound card), placed before the monitor options.
	pub extra: Vec<String>,
}

impl VmSpec {
	/// A spec for `disk` with Python's defaults.
	pub fn new(disk: impl Into<PathBuf>, accel: impl Into<String>) -> Self {
		Self {
			disk: disk.into(),
			cdrom: None,
			boot_order: None,
			memory_mb: 768,
			accel: accel.into(),
			disk_cache: "writeback".into(),
			allow_reboot: false,
			extra: Vec::new(),
		}
	}
}

fn reject_control(text: &str) -> Result<&str, VmError> {
	if text.chars().any(|c| (c as u32) < 32) {
		return Err(failed(format!(
			"a path with a control character cannot go on a QEMU command line: {text:?}"
		)));
	}
	Ok(text)
}

/// A path as a QEMU option value: a comma is the option separator and `,,` is its escape. Spaces need nothing, since the command
/// is an argument list and never passes through a shell.
pub fn option_path(path: &Path) -> Result<String, VmError> {
	Ok(reject_control(&path.display().to_string())?.replace(',', ",,"))
}

/// A path QEMU reads whole from a legacy option (monitor, serial) where escaping is not dependable: a comma is refused.
pub fn plain_path(label: &str, path: &Path) -> Result<String, VmError> {
	let text = reject_control(&path.display().to_string())?.to_string();
	if text.contains(',') {
		return Err(failed(format!(
			"the {label} path contains a comma, which QEMU reads as an option separator: {}",
			path.display()
		)));
	}
	Ok(text)
}

/// What `vm.json` records.
#[derive(Debug, Clone, PartialEq)]
pub struct Meta {
	/// The process id.
	pub pid: u32,
	/// Its start time in ticks (Linux).
	pub start_ticks: Option<u64>,
	/// The host's boot id (Linux).
	pub boot_id: Option<String>,
	/// The socket path the command line must carry.
	pub marker: String,
	/// The machine's folder.
	pub directory: String,
	/// The machine type.
	pub machine: String,
	/// The CPU.
	pub cpu: String,
	/// The `-accel` value.
	pub accel: String,
	/// Whether a guest restart was allowed.
	pub allow_reboot: bool,
	/// The QEMU binary.
	pub qemu: String,
	/// QEMU's version line.
	pub qemu_version: String,
	/// How it ended, once it has.
	pub exit: Option<ExitRecord>,
}

impl Meta {
	/// The text of `vm.json`: Python's `json.dumps(meta, indent=2) + "\n"`, keys in insertion order.
	pub fn render(&self) -> String {
		fn string(text: &str) -> String {
			let mut out = String::new();
			write_string(&mut out, text, true);
			out
		}
		let ticks = self
			.start_ticks
			.map_or("null".to_string(), |ticks| ticks.to_string());
		let boot = self.boot_id.as_deref().map_or("null".to_string(), string);
		let exit = match &self.exit {
			None => "null".to_string(),
			Some(record) => format!(
				"{{\n    \"status\": {},\n    \"reason\": {}\n  }}",
				record
					.status
					.map_or("null".to_string(), |status| status.to_string()),
				string(record.reason)
			),
		};
		format!(
			"{{\n  \"pid\": {},\n  \"start_ticks\": {ticks},\n  \"boot_id\": {boot},\n  \"marker\": {},\n  \"directory\": {},\n  \"machine\": {},\n  \"cpu\": {},\n  \"accel\": {},\n  \"allow_reboot\": {},\n  \"qemu\": {},\n  \"qemu_version\": {},\n  \"exit\": {exit}\n}}\n",
			self.pid,
			string(&self.marker),
			string(&self.directory),
			string(&self.machine),
			string(&self.cpu),
			string(&self.accel),
			self.allow_reboot,
			string(&self.qemu),
			string(&self.qemu_version),
		)
	}

	pub(super) fn parse(text: &str) -> Option<Self> {
		let value: Value = serde_json::from_str(text).ok()?;
		let text_of = |key: &str| {
			value
				.get(key)
				.and_then(Value::as_str)
				.unwrap_or_default()
				.to_string()
		};
		let exit = value
			.get("exit")
			.filter(|exit| exit.is_object())
			.map(|exit| {
				let reason = exit.get("reason").and_then(Value::as_str).unwrap_or("gone");
				ExitRecord {
					status: exit
						.get("status")
						.and_then(Value::as_i64)
						.and_then(|status| i32::try_from(status).ok()),
					reason: [
						"guest-shutdown",
						"guest-shutdown-or-reboot",
						"stopped",
						"qemu-error",
						"killed-by-signal",
					]
					.into_iter()
					.find(|known| *known == reason)
					.unwrap_or("gone"),
				}
			});
		Some(Self {
			pid: u32::try_from(value.get("pid")?.as_u64()?).ok()?,
			start_ticks: value.get("start_ticks").and_then(Value::as_u64),
			boot_id: value
				.get("boot_id")
				.and_then(Value::as_str)
				.map(str::to_string),
			marker: text_of("marker"),
			directory: text_of("directory"),
			machine: text_of("machine"),
			cpu: text_of("cpu"),
			accel: text_of("accel"),
			allow_reboot: value
				.get("allow_reboot")
				.and_then(Value::as_bool)
				.unwrap_or(false),
			qemu: text_of("qemu"),
			qemu_version: text_of("qemu_version"),
			exit,
		})
	}
}

/// One QEMU process, kept in `directory`: `mon.sock`, `vm.pid`, `vm.json` (identity, machine, QEMU version, exit), `vm.log`,
/// `vm.err` and `serial.txt`. Build and install runs take a folder of their own from [`fresh_run`](Self::fresh_run).
pub struct PrivateVm {
	/// The machine's folder.
	pub directory: PathBuf,
	/// The monitor socket.
	pub socket_path: PathBuf,
	/// The pid file QEMU writes.
	pub pid_path: PathBuf,
	/// QEMU's own log (`-D`).
	pub log_path: PathBuf,
	/// What QEMU wrote to standard output and error.
	pub error_path: PathBuf,
	/// `vm.json`.
	pub meta_path: PathBuf,
	/// The guest's COM1.
	pub serial_path: PathBuf,
	/// The link (or, on Windows, nothing) that QEMU is started through, named so no tool that kills by name matches it.
	pub executable: PathBuf,
	host: Arc<dyn VmHost>,
	clock: Arc<dyn Clock>,
	/// How the machine ended.
	pub exit_record: Option<ExitRecord>,
	child: Option<Box<dyn QemuChild>>,
	child_status: Option<i32>,
	requested: bool,
	fresh: bool,
}

/// How long `stop` waits after each request.
#[derive(Debug, Clone, Copy)]
pub struct Graces {
	/// After `quit` through the monitor.
	pub quit: f64,
	/// After SIGTERM.
	pub term: f64,
	/// After SIGKILL.
	pub kill: f64,
}

impl Default for Graces {
	fn default() -> Self {
		Self {
			quit: 10.0,
			term: 10.0,
			kill: 5.0,
		}
	}
}

/// The longest monitor socket path used as it is: a Unix socket path holds 104 bytes on macOS and 108 on Linux and on Windows,
/// the terminating NUL included, and a deep work folder (a long user name on Windows) can be longer than that.
const SOCKET_PATH_LIMIT: usize = 96;

/// Where a machine's monitor socket goes: `mon.sock` in its folder, or, when that path is too long for a Unix socket, in a short
/// folder of its own under the system temporary folder, named from the machine's folder so two machines never share one.
pub fn monitor_socket(directory: &Path) -> PathBuf {
	let natural = directory.join("mon.sock");
	if natural.as_os_str().len() <= SOCKET_PATH_LIMIT {
		return natural;
	}
	let mut hasher = std::collections::hash_map::DefaultHasher::new();
	directory.hash(&mut hasher);
	std::env::temp_dir()
		.join(format!("rmx-{:010x}", hasher.finish() & 0xFF_FFFF_FFFF))
		.join("mon.sock")
}

/// How often `wait_exit` looks.
const WAIT_STEP: f64 = 0.1;

impl PrivateVm {
	/// A machine in `directory` (nothing is made until it starts).
	pub fn new(
		directory: impl Into<PathBuf>,
		host: Arc<dyn VmHost>,
		clock: Arc<dyn Clock>,
	) -> Self {
		let directory = directory.into();
		Self {
			socket_path: monitor_socket(&directory),
			pid_path: directory.join("vm.pid"),
			log_path: directory.join("vm.log"),
			error_path: directory.join("vm.err"),
			meta_path: directory.join("vm.json"),
			serial_path: directory.join("serial.txt"),
			executable: directory.join("vmbox"),
			directory,
			host,
			clock,
			exit_record: None,
			child: None,
			child_status: None,
			requested: false,
			fresh: false,
		}
	}

	/// A machine in a new, uniquely named sub-folder of this one (made on start).
	pub fn fresh_run(&self) -> Self {
		let mut hasher = RandomState::new().build_hasher();
		hasher.write_u64(self.clock.now().to_bits());
		let token = hasher.finish() & 0xFF_FFFF;
		let name = format!(
			"run-{}-{}-{token:06x}",
			stamp(self.clock.as_ref()),
			std::process::id()
		);
		let mut run = Self::new(
			self.directory.join(name),
			Arc::clone(&self.host),
			Arc::clone(&self.clock),
		);
		run.fresh = true;
		run
	}

	/// Removes a [`fresh_run`](Self::fresh_run) folder once its machine has ended. Anything else, or a machine still there, is refused.
	pub fn discard(&mut self) -> Result<(), VmError> {
		if !self.fresh {
			return Err(failed(format!(
				"{} was not made by fresh_run() and is not removed",
				self.directory.display()
			)));
		}
		if self.running()? {
			return Err(failed(format!(
				"the machine in {} is still running",
				self.directory.display()
			)));
		}
		let _ = std::fs::remove_dir_all(&self.directory);
		Ok(())
	}

	/// The full QEMU command line. A pure function, so a dry run can print it. `qemu` is what runs when there is no `vmbox` link.
	pub fn command(&self, spec: &VmSpec, qemu: &str) -> Result<Vec<String>, VmError> {
		let monitor = plain_path("monitor socket", &self.socket_path)?;
		let serial = plain_path("serial file", &self.serial_path)?;
		let program = if self.executable.exists() {
			self.executable.display().to_string()
		} else {
			qemu.to_string()
		};
		let mut argv: Vec<String> = vec![program];
		let mut add = |items: &[&str]| argv.extend(items.iter().map(|item| item.to_string()));
		add(&["-accel", &spec.accel]);
		add(&[
			"-machine",
			MACHINE,
			"-cpu",
			CPU,
			"-m",
			&spec.memory_mb.to_string(),
		]);
		add(&["-vga", "std", "-nic", "none", "-display", "none"]);
		add(&[
			"-drive",
			&format!(
				"file={},format=raw,if=ide,index=0,cache={}",
				option_path(&spec.disk)?,
				spec.disk_cache
			),
		]);
		if let Some(cdrom) = &spec.cdrom {
			add(&[
				"-drive",
				&format!(
					"file={},media=cdrom,readonly=on,index=2",
					option_path(cdrom)?
				),
			]);
		}
		if let Some(order) = spec.boot_order.as_deref().filter(|order| !order.is_empty()) {
			add(&["-boot", &format!("order={order}")]);
		}
		argv.extend(spec.extra.iter().cloned());
		let mut add = |items: &[&str]| argv.extend(items.iter().map(|item| item.to_string()));
		add(&["-monitor", &format!("unix:{monitor},server,nowait")]);
		add(&[
			"-pidfile",
			reject_control(&self.pid_path.display().to_string())?,
			"-D",
			reject_control(&self.log_path.display().to_string())?,
		]);
		add(&["-serial", &format!("file:{serial}")]);
		if !spec.allow_reboot {
			argv.push("-no-reboot".into());
		}
		Ok(argv)
	}

	/// Starts the machine as a foreground child in its own process group and returns its pid. On Unix the binary is reached through a
	/// link called `vmbox`. The pid, its start time, the boot id and the socket path the command line must carry are recorded in
	/// `vm.json`, which is what every later signal is checked against.
	pub fn start(
		&mut self,
		spec: &VmSpec,
		qemu: Option<&Path>,
		name: &str,
	) -> Result<u32, VmError> {
		std::fs::create_dir_all(&self.directory).map_err(|error| {
			failed(format!("cannot make {}: {error}", self.directory.display()))
		})?;
		if self.running()? {
			return Err(failed(format!(
				"a machine is already running in {} (pid {})",
				self.directory.display(),
				self.pid().unwrap_or(0)
			)));
		}
		if let Some(parent) = self.socket_path.parent()
			&& parent != self.directory
		{
			std::fs::create_dir_all(parent)
				.map_err(|error| failed(format!("cannot make {}: {error}", parent.display())))?;
		}
		for stale in [
			&self.socket_path,
			&self.pid_path,
			&self.serial_path,
			&self.meta_path,
		] {
			let _ = std::fs::remove_file(stale);
		}
		let Some(binary) = qemu else {
			return Err(failed(format!("{name} is not installed")));
		};
		let _ = std::fs::remove_file(&self.executable);
		#[cfg(unix)]
		std::os::unix::fs::symlink(binary, &self.executable).map_err(|error| {
			failed(format!(
				"cannot link {}: {error}",
				self.executable.display()
			))
		})?;
		let argv = self.command(spec, &binary.display().to_string())?;
		let version = self.host.qemu_version(binary);
		self.exit_record = None;
		self.requested = false;
		self.child_status = None;
		let child = self
			.host
			.launch(&argv, &self.error_path)
			.map_err(|error| failed(format!("QEMU did not start: {error}")))?;
		let pid = child.pid();
		self.child = Some(child);
		let (ticks, boot_id) = if self.host.identifies() {
			match self.start_ticks_of_child(pid) {
				Ok(Some(ticks)) => (Some(ticks), self.host.boot_id().ok()),
				_ => {
					self.finish(Verdict::Gone);
					return Err(failed(format!("QEMU did not start: {}", self.error_text())));
				}
			}
		} else {
			(None, None)
		};
		let _ = std::fs::write(&self.pid_path, format!("{pid}\n"));
		let meta = Meta {
			pid,
			start_ticks: ticks,
			boot_id,
			marker: self.socket_path.display().to_string(),
			directory: self.directory.display().to_string(),
			machine: MACHINE.into(),
			cpu: CPU.into(),
			accel: spec.accel.clone(),
			allow_reboot: spec.allow_reboot,
			qemu: binary.display().to_string(),
			qemu_version: version,
			exit: None,
		};
		std::fs::write(&self.meta_path, meta.render()).map_err(|error| {
			failed(format!(
				"cannot write {}: {error}",
				self.meta_path.display()
			))
		})?;
		self.wait_for_monitor()?;
		Ok(pid)
	}

	fn wait_for_monitor(&mut self) -> Result<(), VmError> {
		let deadline = self.clock.monotonic() + 15.0;
		while !self.host.monitor_ready(&self.socket_path) {
			if !self.running()? {
				// A machine that made its monitor and ended at once did start (the guest's own quick exit is the caller's to
				// judge); one that never made it did not.
				// (`Path::exists` does not see an `AF_UNIX` socket file on Windows, so a machine that ended without a word counts
				// as started there too; one that said why it could not start did not.)
				if self.socket_path.exists() || self.error_text() == "no output" {
					break;
				}
				return Err(failed(format!("QEMU did not start: {}", self.error_text())));
			}
			if self.clock.monotonic() > deadline {
				let _ = self.stop(Graces::default());
				return Err(failed("QEMU opened no monitor socket in 15 seconds"));
			}
			self.clock.sleep(0.1);
		}
		Ok(())
	}

	fn error_text(&self) -> String {
		match std::fs::read(&self.error_path) {
			Ok(bytes) => {
				let text = String::from_utf8_lossy(&bytes).trim().to_string();
				if text.is_empty() {
					"no output".into()
				} else {
					text
				}
			}
			Err(_) => "no output".into(),
		}
	}

	/// What `vm.json` holds.
	pub fn metadata(&self) -> Option<Meta> {
		Meta::parse(&std::fs::read_to_string(&self.meta_path).ok()?)
	}

	/// The machine's pid: from `vm.json`, else the pid file.
	pub fn pid(&self) -> Option<u32> {
		if let Some(meta) = self.metadata() {
			return Some(meta.pid);
		}
		std::fs::read_to_string(&self.pid_path)
			.ok()?
			.trim()
			.parse()
			.ok()
	}

	fn poll_child(&mut self) -> Option<i32> {
		if self.child_status.is_none()
			&& let Some(child) = self.child.as_mut()
		{
			self.child_status = child.poll().ok().flatten();
		}
		self.child_status
	}

	/// The start time of the process, asking again a few times when the host says there is no such process but our own child, which
	/// nothing has reaped yet, cannot have gone: a `/proc` read can miss while a process is being set up under load.
	fn start_ticks_of_child(&mut self, pid: u32) -> std::io::Result<Option<u64>> {
		let mut answer = self.host.start_ticks(pid);
		for _ in 0..5 {
			if !matches!(answer, Ok(None)) || self.child.is_none() || self.poll_child().is_some() {
				break;
			}
			self.clock.sleep(0.02);
			answer = self.host.start_ticks(pid);
		}
		answer
	}

	/// `Ours` (alive and confirmed), `Gone`, `NotOurs` (the pid now belongs to something else: a different start time, boot or
	/// command line) or `Unknown` (the host will not say). Only `Ours` may be signalled.
	pub fn verdict(&mut self) -> Verdict {
		let Some(meta) = self.metadata() else {
			return Verdict::Gone;
		};
		if self.poll_child().is_some() {
			return Verdict::Gone;
		}
		if !self.host.identifies() {
			return if self.child.is_some() {
				Verdict::Ours
			} else {
				Verdict::Unknown
			};
		}
		let pid = meta.pid;
		let ticks = match self.start_ticks_of_child(pid) {
			Ok(None) => return Verdict::Gone,
			Ok(Some(ticks)) => ticks,
			Err(_) => return Verdict::Unknown,
		};
		let boot = match self.host.boot_id() {
			Ok(boot) => boot,
			Err(_) => return Verdict::Unknown,
		};
		if Some(ticks) != meta.start_ticks || Some(boot) != meta.boot_id {
			return self.not_ours_or_ended();
		}
		match self.host.command_line(pid) {
			Err(_) => Verdict::Unknown,
			Ok(None) => Verdict::Gone,
			Ok(Some(line)) => {
				if line.iter().any(|argument| argument.contains(&meta.marker)) {
					Verdict::Ours
				} else {
					self.not_ours_or_ended()
				}
			}
		}
	}

	/// A process that is ending shows an empty command line before it is a zombie, so a machine that stopped on its own looks, for an
	/// instant, like another process in its pid. Our own child that exits within a moment is `Gone` (with its status), not `NotOurs`.
	fn not_ours_or_ended(&mut self) -> Verdict {
		if self.child.is_some() {
			for _ in 0..12 {
				if self.poll_child().is_some() {
					return Verdict::Gone;
				}
				self.clock.sleep(0.02);
			}
		}
		Verdict::NotOurs
	}

	/// True only for a process confirmed as this machine. A recorded pid that now belongs to something else is not running and is
	/// never touched; one that cannot be confirmed is an error.
	pub fn running(&mut self) -> Result<bool, VmError> {
		match self.verdict() {
			Verdict::Ours => Ok(true),
			Verdict::Unknown => Err(VmError::Identity(format!(
				"pid {} is recorded for the machine in {} but the host will not confirm it",
				self.pid().unwrap_or(0),
				self.directory.display()
			))),
			verdict => {
				self.finish(verdict);
				Ok(false)
			}
		}
	}

	/// Records how the machine ended, once.
	fn finish(&mut self, verdict: Verdict) {
		if self.exit_record.is_some() {
			return;
		}
		let status = self.poll_child();
		if verdict == Verdict::NotOurs {
			log(
				"vm",
				&format!(
					"pid {} no longer belongs to the machine in {}; leaving it alone",
					self.pid().unwrap_or(0),
					self.directory.display()
				),
			);
		}
		let meta = self.metadata();
		let allow_reboot = meta.as_ref().is_some_and(|meta| meta.allow_reboot);
		let reason = if self.requested {
			"stopped"
		} else {
			match status {
				None => "gone",
				Some(0) if allow_reboot => "guest-shutdown",
				Some(0) => "guest-shutdown-or-reboot",
				Some(status) if status < 0 => "killed-by-signal",
				Some(_) => "qemu-error",
			}
		};
		let record = ExitRecord { status, reason };
		self.exit_record = Some(record.clone());
		// A socket in a short folder of its own (see `monitor_socket`) is cleared away with the machine.
		if let Some(parent) = self.socket_path.parent()
			&& parent != self.directory
		{
			let _ = std::fs::remove_file(&self.socket_path);
			let _ = std::fs::remove_dir(parent);
		}
		if let Some(mut meta) = meta {
			meta.exit = Some(record);
			let _ = std::fs::write(&self.meta_path, meta.render());
		}
	}

	/// Sends monitor commands in order and returns what the monitor printed.
	pub fn monitor(&self, commands: &[&str], pause: f64) -> Result<String, VmError> {
		monitor::exchange(&self.socket_path, commands, pause, &|seconds| {
			self.clock.sleep(seconds)
		})
		.map_err(|error| {
			failed(format!(
				"cannot reach the monitor at {}: {error}",
				self.socket_path.display()
			))
		})
	}

	/// A PNG of the guest's screen from the monitor's `screendump`. False when the machine is not answering.
	pub fn screenshot(&self, destination: &Path) -> bool {
		let ppm = self.directory.join("screen.ppm");
		let _ = std::fs::remove_file(&ppm);
		if self
			.monitor(&[&format!("screendump {}", ppm.display())], 0.5)
			.is_err()
		{
			return false;
		}
		for _ in 0..20 {
			if std::fs::metadata(&ppm).is_ok_and(|meta| meta.len() > 0) {
				break;
			}
			self.clock.sleep(0.1);
		}
		self.clock.sleep(0.2);
		ppm_to_png(&ppm, destination).is_ok()
	}

	/// Types a string one key at a time (a burst crashes the Run box).
	pub fn type_text(&self, text: &str, key_pause: f64) -> Result<(), VmError> {
		for character in text.chars() {
			self.monitor(
				&[&format!("sendkey {}", monitor::key_for(character))],
				key_pause,
			)?;
		}
		Ok(())
	}

	/// Waits for the machine to end (the guest's own shutdown or restart, or a stop). False on timeout.
	pub fn wait_exit(&mut self, timeout: f64) -> Result<bool, VmError> {
		let deadline = self.clock.monotonic() + timeout;
		while self.running()? {
			if self.clock.monotonic() > deadline {
				return Ok(false);
			}
			self.clock.sleep(WAIT_STEP);
		}
		Ok(true)
	}

	/// Signals the machine's own process, after confirming again that it is one. Never anything else.
	fn signal(&mut self, signal: Signal) -> Result<(), VmError> {
		let verdict = self.verdict();
		if verdict == Verdict::Unknown {
			return Err(VmError::Identity(format!(
				"pid {} is recorded for the machine in {} but the host will not confirm it; not signalled",
				self.pid().unwrap_or(0),
				self.directory.display()
			)));
		}
		if verdict != Verdict::Ours {
			return Ok(());
		}
		let Some(pid) = self.pid() else {
			return Ok(());
		};
		match self.host.signal(pid, signal) {
			Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
			Err(error) if error.kind() == std::io::ErrorKind::Unsupported => {
				// No signal on this host: ending the live child is all there is (Windows).
				if let Some(child) = self.child.as_mut() {
					let _ = child.kill();
				}
			}
			_ => {}
		}
		Ok(())
	}

	/// Quits through the monitor; then SIGTERM, then SIGKILL, each only to a process confirmed as this machine and each followed by
	/// a wait. Fails if the machine is still alive at the end. Never by name.
	pub fn stop(&mut self, graces: Graces) -> Result<(), VmError> {
		if !self.running()? {
			return Ok(());
		}
		self.requested = true;
		let _ = self.monitor(&["quit"], 0.2);
		if self.wait_exit(graces.quit)? {
			return Ok(());
		}
		for (signal, wait) in [(Signal::Term, graces.term), (Signal::Kill, graces.kill)] {
			log(
				"vm",
				&format!(
					"the machine in {} ignored the last request; sending {} to pid {}",
					self.directory.display(),
					signal.name(),
					self.pid().unwrap_or(0)
				),
			);
			self.signal(signal)?;
			if self.wait_exit(wait)? {
				return Ok(());
			}
		}
		Err(VmError::Stop(format!(
			"the machine in {} (pid {}) is still alive after quit, SIGTERM and SIGKILL",
			self.directory.display(),
			self.pid().unwrap_or(0)
		)))
	}
}

/// `YYYYmmdd-HHMMSS` in local time.
pub fn stamp(clock: &dyn Clock) -> String {
	let now = clock.now() as i64;
	let (year, month, day, hour, minute, second) = civil(now, clock.local_offset(now));
	format!("{year:04}{month:02}{day:02}-{hour:02}{minute:02}{second:02}")
}
