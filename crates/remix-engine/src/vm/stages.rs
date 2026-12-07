// The unattended install on a raw disk: QEMU three times on one disk, each run ended by the guest itself.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `-no-reboot` turns a restart into an exit. Text-mode Setup (boot the CD), the graphical second stage (boot the disk) and the
//! first logon (boot the disk), where the first-logon script reports on COM1 and powers the guest off. The answers, the disc and
//! what to check afterwards belong to the caller. A port of `vm/stages.py`; the module constants that its tests patched are the
//! [`Timing`] struct here and the clock is injected, so a test shortens both.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::driver::{ExitRecord, Graces, PrivateVm, VmError, VmSpec};
use super::mtools::{FatImage, PARTITION_OFFSET};
use super::procinfo::VmHost;
use super::serial::{self, LogonLog};
use crate::core::errors::EngineError;
use crate::core::events::Events;
use crate::core::hashing::sha256_file;
use crate::core::log::{Clock, log};
use crate::host::accel::{self, Accel};
use crate::host::process::ToolRunner;
use crate::host::signals::Signals;
use crate::host::tools::{Found, Tools};

/// The size of the blank disk (sparse).
pub const DISK_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// The schedule of a run: how often it looks and how long it waits. Python's module constants.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
	/// Seconds between numbered screenshots.
	pub shot_every: f64,
	/// Seconds between the rolling frame that becomes a stage's last picture.
	pub frame_every: f64,
	/// Seconds from the last first-logon status to the desktop picture.
	pub settle: f64,
	/// And to a second desktop picture, inside the guest's 20 s shutdown delay.
	pub late: f64,
	/// A stage's time limit with hardware acceleration.
	pub accelerated_timeout: i64,
	/// A stage's time limit without.
	pub emulated_timeout: i64,
	/// Seconds between looks at the machine.
	pub tick: f64,
	/// How long `stop` waits at each step.
	pub graces: Graces,
}

impl Default for Timing {
	fn default() -> Self {
		Self {
			shot_every: 60.0,
			frame_every: 10.0,
			settle: 5.0,
			late: 12.0,
			accelerated_timeout: 1800,
			emulated_timeout: 7200,
			tick: 2.0,
			graces: Graces::default(),
		}
	}
}

/// One of the three runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
	/// The folder of its screenshots and its machine.
	pub name: &'static str,
	/// `d` the CD, `c` the disk.
	pub boot_order: &'static str,
	/// `boot_install` or `boot_logon`.
	pub event: &'static str,
}

/// The three runs, in order.
pub const STAGES: [Stage; 3] = [
	Stage {
		name: "text",
		boot_order: "d",
		event: "boot_install",
	},
	Stage {
		name: "gui",
		boot_order: "c",
		event: "boot_install",
	},
	Stage {
		name: "logon",
		boot_order: "c",
		event: "boot_logon",
	},
];

/// Seconds each stage may run; zero means the default (1,800 with hardware acceleration, 7,200 without).
#[derive(Debug, Clone, Copy, Default)]
pub struct Timeouts {
	/// The text stage.
	pub text: i64,
	/// The graphical stage.
	pub gui: i64,
	/// The logon stage.
	pub logon: i64,
}

impl Timeouts {
	/// The same limit for every stage.
	pub fn all(seconds: i64) -> Self {
		Self {
			text: seconds,
			gui: seconds,
			logon: seconds,
		}
	}

	/// The limit of `stage`.
	pub fn of(&self, stage: &Stage, accel: Accel, timing: &Timing) -> i64 {
		let own = match stage.name {
			"text" => self.text,
			"gui" => self.gui,
			_ => self.logon,
		};
		if own != 0 {
			own
		} else if accel == Accel::Tcg {
			timing.emulated_timeout
		} else {
			timing.accelerated_timeout
		}
	}
}

/// A screenshot: its file and the event id of the stage it was taken in.
#[derive(Debug, Clone)]
pub struct Shot {
	/// The picture.
	pub path: PathBuf,
	/// `boot_install` or `boot_logon`.
	pub stage: &'static str,
}

/// How one run went.
#[derive(Debug, Clone)]
pub struct StageRecord {
	/// Which run.
	pub stage: Stage,
	/// Whole seconds it took.
	pub seconds: i64,
	/// `ok`, `timeout`, `qemu-error` or `cancelled`.
	pub outcome: &'static str,
	/// How the machine ended.
	pub reason: &'static str,
	/// The command line it ran.
	pub command: Vec<String>,
	/// The command, QEMU's logs and the exit, as `qemu.log` shows them.
	pub machine_log: String,
}

/// What the three runs left.
#[derive(Debug, Default)]
pub struct InstallResult {
	/// Each stage's record.
	pub stages: Vec<StageRecord>,
	/// Every serial log by stage.
	pub serials: Vec<(&'static str, PathBuf)>,
	/// The screenshots in order.
	pub screenshots: Vec<Shot>,
	/// The desktop picture, if the first logon got that far.
	pub desktop: Option<PathBuf>,
	/// The nonces the first-logon log carried.
	pub nonces_seen: Vec<String>,
	/// The first-logon log.
	pub logon: LogonLog,
	/// The report's `qemu` object.
	pub qemu: serde_json::Value,
	/// Set when a stage failed.
	pub error: Option<EngineError>,
	/// Set when a stop was asked for.
	pub cancelled: bool,
}

impl InstallResult {
	/// Total seconds of the stages of an event.
	pub fn seconds(&self, event: &str) -> i64 {
		self.stages
			.iter()
			.filter(|record| record.stage.event == event)
			.map(|record| record.seconds)
			.sum()
	}

	/// `ok`, or the first outcome that was not, of an event's stages; `None` when none ran.
	pub fn outcome(&self, event: &str) -> Option<&'static str> {
		let records: Vec<&StageRecord> = self
			.stages
			.iter()
			.filter(|record| record.stage.event == event)
			.collect();
		if records.is_empty() {
			return None;
		}
		Some(
			records
				.iter()
				.map(|record| record.outcome)
				.find(|outcome| *outcome != "ok")
				.unwrap_or("ok"),
		)
	}

	/// The first-logon serial log.
	pub fn serial_path(&self) -> Option<&Path> {
		self.serials
			.iter()
			.find(|(name, _)| *name == "logon")
			.map(|(_, path)| path.as_path())
	}
}

/// What the host's acceleration looks like, so a test can name every host.
#[derive(Debug, Clone, Copy)]
pub struct HostAccel {
	/// `std::env::consts::OS`.
	pub os: &'static str,
	/// `std::env::consts::ARCH`.
	pub arch: &'static str,
	/// The accelerator that is available, or `Tcg`.
	pub available: Accel,
}

/// Which accelerator this host has: KVM when `/dev/kvm` is usable (Linux); HVF on Intel macOS and WHPX on Windows when the
/// x86_64 QEMU lists them (`qemu-system-i386` lists `tcg` only on every host, so the question goes to `qemu-system-x86_64`, which
/// `qemu_x86_64` is); else TCG.
pub fn probe_accel(runner: &dyn ToolRunner, qemu_x86_64: Option<&Found>) -> HostAccel {
	let (os, arch) = (std::env::consts::OS, std::env::consts::ARCH);
	let listed = |name: &str| {
		qemu_x86_64.is_some_and(|qemu| {
			let mut call = crate::host::process::ToolCall::new(&qemu.path, ["-accel", "help"]);
			call.timeout = Some(std::time::Duration::from_secs(20));
			runner
				.run(&call)
				.is_ok_and(|output| accel::lists(&output.stdout_text(), name))
		})
	};
	let chosen = accel::choose(accel::Host {
		os,
		arch,
		kvm: accel::kvm_usable(),
		whpx_listed: os == "windows" && listed("whpx"),
	});
	let available = if chosen == Accel::Hvf && !listed("hvf") {
		Accel::Tcg
	} else {
		chosen
	};
	HostAccel {
		os,
		arch,
		available,
	}
}

/// The accelerator to run with, or `kvm.absent` naming what this host would have needed.
pub fn choose_accel(allow_tcg: bool, host: HostAccel) -> Result<Accel, EngineError> {
	if host.available != Accel::Tcg {
		return Ok(host.available);
	}
	if allow_tcg {
		return Ok(Accel::Tcg);
	}
	let what = match (host.os, host.arch) {
		("linux", _) => "/dev/kvm is not usable, and the test boot needs KVM".to_string(),
		("macos", "aarch64") => {
			"this Apple silicon Mac has no accelerator for an x86 guest, and the test boot needs one".to_string()
		}
		("macos", _) => "HVF is not available, and the test boot needs it".to_string(),
		("windows", _) => {
			"WHPX (the Windows Hypervisor Platform) is not available to QEMU, and the test boot needs it"
				.to_string()
		}
		_ => "this host has no accelerator for an x86 guest, and the test boot needs one".to_string(),
	};
	Err(EngineError::new(
		"kvm.absent",
		format!("{what} (pass --allow-tcg to run it, slowly, without)"),
	))
}

/// The QEMU program for an accelerator: `qemu-system-i386` for KVM and TCG, `qemu-system-x86_64` for HVF and WHPX, because the
/// i386 binary lists no accelerator but TCG on macOS and Windows (R0 survey: `-accel hvf` and `-accel whpx` are "invalid
/// accelerator" there). Unproven: that the x86_64 binary boots this guest under HVF or WHPX.
pub fn qemu_for(accel: Accel) -> &'static str {
	match accel {
		Accel::Hvf | Accel::Whpx => "qemu-system-x86_64",
		Accel::Kvm | Accel::Tcg => "qemu-system-i386",
	}
}

/// The `-accel` value of an accelerator.
pub fn accel_option(accel: Accel) -> &'static str {
	match accel {
		Accel::Tcg => "tcg,thread=multi",
		other => other.as_str(),
	}
}

/// The report's `qemu` object, from the machine's identity record.
pub fn qemu_facts(vm: &PrivateVm, memory_mb: u32) -> serde_json::Value {
	let meta = vm.metadata();
	let version_line = meta
		.as_ref()
		.map(|meta| meta.qemu_version.clone())
		.unwrap_or_default();
	let words: Vec<&str> = version_line.split_whitespace().collect();
	let version = words
		.iter()
		.position(|word| *word == "version")
		.and_then(|at| words.get(at + 1))
		.copied()
		.unwrap_or("");
	serde_json::json!({
		"version": version,
		"accel": meta.as_ref().map(|meta| meta.accel.split(',').next().unwrap_or("")).unwrap_or(""),
		"machine": meta.as_ref().map(|meta| meta.machine.as_str()).unwrap_or(""),
		"memory_mb": memory_mb,
	})
}

/// A picture taken by the watch.
struct Taken {
	path: PathBuf,
	desktop: bool,
}

/// Watches the logon stage's serial log and takes the desktop pictures once the last first-logon action has reported.
struct Watch {
	path: PathBuf,
	folder: PathBuf,
	expected: usize,
	ready: Option<f64>,
	taken: usize,
}

impl Watch {
	fn poll(&mut self, vm: &PrivateVm, now: f64, timing: &Timing) -> Option<Taken> {
		let text = read_text(&self.path)?;
		let logged = serial::parse(&text);
		let finished = !logged.done.is_empty()
			|| (self.expected > 0 && logged.statuses.len() >= self.expected);
		if finished && self.ready.is_none() {
			self.ready = Some(now);
		}
		let ready = self.ready?;
		let due = [timing.settle, timing.late].get(self.taken).copied()?;
		if now - ready < due {
			return None;
		}
		let name = if self.taken == 0 {
			"desktop.png"
		} else {
			"desktop-late.png"
		};
		let target = self.folder.parent().unwrap_or(Path::new(".")).join(name);
		let took = vm.screenshot(&target);
		let desktop = self.taken == 0;
		self.taken += 1;
		took.then_some(Taken {
			path: target,
			desktop,
		})
	}
}

/// A text file as Python's `read_text(errors="replace")` gives it: bad bytes replaced and every line ending a plain `\n`.
pub fn read_text(path: &Path) -> Option<String> {
	let bytes = std::fs::read(path).ok()?;
	Some(
		String::from_utf8_lossy(&bytes)
			.replace("\r\n", "\n")
			.replace('\r', "\n"),
	)
}

fn describe(vm: &PrivateVm, argv: &[String]) -> String {
	let mut parts = vec![format!("$ {}", argv.join(" "))];
	for (label, path) in [("vm.log", &vm.log_path), ("vm.err", &vm.error_path)] {
		let text = read_text(path).unwrap_or_default();
		let text = text.trim();
		if !text.is_empty() {
			parts.push(format!("-- {label}\n{text}"));
		}
	}
	if let Some(record) = &vm.exit_record {
		parts.push(format!(
			"-- exit: status {}, {}",
			record
				.status
				.map_or("None".to_string(), |status| status.to_string()),
			record.reason
		));
	}
	parts.join("\n") + "\n"
}

/// What the three runs need that is not about one run.
pub struct Install<'a> {
	/// The test install CD.
	pub iso: &'a Path,
	/// The raw disk (made 4 GiB and sparse when missing).
	pub disk: &'a Path,
	/// The folder the three machines' folders go in.
	pub run_dir: &'a Path,
	/// The folder of the stages' screenshots.
	pub shots_dir: &'a Path,
	/// More QEMU arguments.
	pub devices: &'a [String],
	/// Guest memory.
	pub memory_mb: u32,
	/// The stages' time limits.
	pub timeouts: Timeouts,
	/// How many `remix: status` lines end the first logon's work, for the desktop picture (zero waits for `done`).
	pub expected_actions: usize,
	/// The accelerator.
	pub accel: Accel,
	/// The QEMU program, when there is one.
	pub qemu: Option<PathBuf>,
	/// The program's name, for the message when it is missing.
	pub qemu_name: &'a str,
	/// The schedule.
	pub timing: Timing,
	/// The titles of the two `stage` events.
	pub stage_titles: [&'a str; 2],
	/// The process host.
	pub host: Arc<dyn VmHost>,
	/// Time.
	pub clock: Arc<dyn Clock>,
	/// How tools run.
	pub runner: Arc<dyn ToolRunner>,
	/// Where tools are.
	pub tools: &'a Tools,
	/// The cancel flag.
	pub signals: &'a Signals,
	/// Whether to check the disk's geometry before mtools reads it (a test whose runner answers for a blank disk says no).
	pub validate_disk: bool,
}

fn emit(
	result: &mut InstallResult,
	events: &mut Option<&mut Events>,
	out: &Path,
	path: &Path,
	stage: &'static str,
) -> Result<(), VmError> {
	let sha = sha256_file(path)
		.map_err(|error| VmError::Failed(format!("cannot read {}: {error}", path.display())))?;
	if let Some(events) = events.as_deref_mut() {
		let relative = path
			.strip_prefix(out)
			.unwrap_or(path)
			.to_string_lossy()
			.replace('\\', "/");
		let _ = events.artefact("screenshot", &relative, &sha);
	}
	result.screenshots.push(Shot {
		path: path.to_path_buf(),
		stage,
	});
	Ok(())
}

/// Runs one stage to its end: the guest's own exit, a timeout, a QEMU failure or a cancel. Takes a numbered picture every minute and
/// a last one at the end, and stops the machine (by its confirmed identity) if it is still there.
#[allow(clippy::too_many_arguments)]
fn run_stage(
	vm: &mut PrivateVm,
	spec: &VmSpec,
	stage: Stage,
	setup: &Install,
	timeout: i64,
	result: &mut InstallResult,
	events: &mut Option<&mut Events>,
	mut watch: Option<Watch>,
) -> Result<StageRecord, VmError> {
	let clock = Arc::clone(&setup.clock);
	let shots = setup.shots_dir;
	let out = shots.parent().unwrap_or(Path::new("."));
	let folder = shots.join(stage.name);
	std::fs::create_dir_all(&folder)
		.map_err(|error| VmError::Failed(format!("cannot make {}: {error}", folder.display())))?;
	if let Ok(entries) = std::fs::read_dir(&folder) {
		for entry in entries.flatten() {
			if entry.path().extension().is_some_and(|ext| ext == "png") {
				let _ = std::fs::remove_file(entry.path());
			}
		}
	}
	let started = clock.monotonic();
	let (mut last_shot, mut last_frame) = (started, started);
	let pid = vm.start(spec, setup.qemu.as_deref(), setup.qemu_name)?;
	let argv = vm.command(spec, setup.qemu_name)?;
	log(
		"vm",
		&format!(
			"{}: started (pid {pid}, {}, boot {})",
			stage.name,
			spec.accel,
			spec.boot_order.as_deref().unwrap_or("")
		),
	);
	let (mut count, mut outcome) = (0, "ok");
	let looked: Result<(), VmError> = (|| {
		while vm.running()? {
			clock.sleep(setup.timing.tick);
			let now = clock.monotonic();
			if setup.signals.cancelled() {
				outcome = "cancelled";
				break;
			}
			if let Some(watch) = watch.as_mut()
				&& let Some(taken) = watch.poll(vm, now, &setup.timing)
			{
				if taken.desktop {
					result.desktop = Some(taken.path.clone());
				}
				emit(result, events, out, &taken.path, stage.event)?;
			}
			if now - last_shot >= setup.timing.shot_every {
				last_shot = now;
				last_frame = now;
				count += 1;
				let numbered = folder.join(format!("{count:03}.png"));
				if vm.screenshot(&numbered) {
					emit(result, events, out, &numbered, stage.event)?;
				}
			} else if now - last_frame >= setup.timing.frame_every {
				last_frame = now;
				vm.screenshot(&folder.join("last.png"));
			}
			if now - started > timeout as f64 {
				outcome = "timeout";
				let stuck = folder.join("timeout.png");
				if vm.screenshot(&stuck) {
					emit(result, events, out, &stuck, stage.event)?;
				}
				break;
			}
		}
		Ok(())
	})();
	let stopped = vm.stop(setup.timing.graces);
	looked?;
	stopped?;
	let last = folder.join("last.png");
	if outcome == "ok" && last.exists() {
		let end = folder.join("end.png");
		if std::fs::rename(&last, &end).is_ok() {
			emit(result, events, out, &end, stage.event)?;
		}
	}
	let _ = std::fs::remove_file(&last);
	let record = vm.exit_record.clone().unwrap_or(ExitRecord {
		status: None,
		reason: "gone",
	});
	if outcome == "ok" && record.unexpected() {
		outcome = "qemu-error";
	}
	let seconds = (clock.monotonic() - started) as i64;
	log(
		"vm",
		&format!(
			"{}: {outcome} after {seconds}s ({})",
			stage.name, record.reason
		),
	);
	Ok(StageRecord {
		stage,
		seconds,
		outcome,
		reason: record.reason,
		machine_log: describe(vm, &argv),
		command: argv,
	})
}

fn failure(stage: &Stage, record: &StageRecord, timeout: i64, shots: &Path) -> EngineError {
	if record.outcome == "timeout" {
		return EngineError::new(
			"boot.timeout",
			format!(
				"the {} stage of the test boot did not end in {timeout} s",
				stage.name
			),
		)
		.with_detail(format!("see {}", shots.join(stage.name).display()));
	}
	let log = record.machine_log.trim();
	let tail: String = {
		let chars: Vec<char> = log.chars().collect();
		chars[chars.len().saturating_sub(400)..].iter().collect()
	};
	let mut error = EngineError::new(
		"logon.failed",
		format!(
			"QEMU ended unexpectedly in the {} stage ({})",
			stage.name, record.reason
		),
	);
	if !tail.is_empty() {
		error = error.with_detail(tail);
	}
	error
}

/// Installs `setup.iso` (a test install CD) onto the raw disk and runs it to the first logon's end. Never fails for what the guest
/// did: a failed or timed-out stage is `result.error`, with every picture and log kept. A stop asked for is `result.cancelled`.
pub fn install(setup: &Install, mut events: Option<&mut Events>) -> InstallResult {
	let mut result = InstallResult::default();
	if !setup.disk.exists()
		&& let Err(error) =
			std::fs::File::create(setup.disk).and_then(|file| file.set_len(DISK_BYTES))
	{
		result.error = Some(EngineError::new(
			"logon.failed",
			format!("cannot make the disk {}: {error}", setup.disk.display()),
		));
		return result;
	}
	let mut announced: Vec<&str> = Vec::new();
	for stage in STAGES {
		if setup.signals.cancelled() {
			result.cancelled = true;
			break;
		}
		if !announced.contains(&stage.event) {
			announced.push(stage.event);
			if let Some(events) = events.as_deref_mut() {
				let _ = events.stage(
					stage.event,
					announced.len() as u64,
					2,
					setup.stage_titles[announced.len() - 1],
				);
			}
		}
		let mut machine = PrivateVm::new(
			setup.run_dir.join(stage.name),
			Arc::clone(&setup.host),
			Arc::clone(&setup.clock),
		);
		let mut spec = VmSpec::new(setup.disk, accel_option(setup.accel));
		spec.cdrom = Some(setup.iso.to_path_buf());
		spec.boot_order = Some(stage.boot_order.to_string());
		spec.memory_mb = setup.memory_mb;
		spec.extra = setup.devices.to_vec();
		let watch = (stage.name == "logon").then(|| Watch {
			path: machine.serial_path.clone(),
			folder: setup.shots_dir.join(stage.name),
			expected: setup.expected_actions,
			ready: None,
			taken: 0,
		});
		let timeout = setup.timeouts.of(&stage, setup.accel, &setup.timing);
		let record = match run_stage(
			&mut machine,
			&spec,
			stage,
			setup,
			timeout,
			&mut result,
			&mut events,
			watch,
		) {
			Ok(record) => record,
			Err(error) => {
				result.error = Some(EngineError::new(
					"logon.failed",
					format!("the {} stage could not run: {error}", stage.name),
				));
				break;
			}
		};
		result
			.serials
			.push((stage.name, machine.serial_path.clone()));
		result.qemu = qemu_facts(&machine, setup.memory_mb);
		if record.outcome == "cancelled" {
			result.cancelled = true;
			result.stages.push(record);
			break;
		}
		let failed = record.outcome != "ok";
		if failed {
			result.error = Some(failure(&stage, &record, timeout, setup.shots_dir));
		}
		result.stages.push(record);
		if failed {
			break;
		}
		if stage.name == "text" {
			let make = if setup.validate_disk {
				FatImage::new
			} else {
				FatImage::unchecked
			};
			let fat = make(
				setup.disk,
				PARTITION_OFFSET,
				Arc::clone(&setup.runner),
				setup.tools.clone(),
			);
			match fat.exists("ReactOS/system32") {
				Ok(true) => {}
				Ok(false) => {
					result.error = Some(
						EngineError::new(
							"logon.failed",
							"text-mode Setup left no ReactOS folder on the disk",
						)
						.with_detail(format!("see {}", setup.shots_dir.join("text").display())),
					);
					break;
				}
				Err(error) => {
					result.error = Some(EngineError::new(
						"logon.failed",
						format!("text-mode Setup left a disk that cannot be read: {error}"),
					));
					break;
				}
			}
		}
	}
	if let Some(logon) = result.serial_path().and_then(read_text) {
		result.logon = serial::parse(&logon);
		result.nonces_seen = result.logon.nonces().into_iter().collect();
	}
	result
}
