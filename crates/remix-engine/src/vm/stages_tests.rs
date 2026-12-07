// Tests for the three-stage install driver, with the fake QEMU of the test kit as a real process.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The fake QEMU serves a real monitor socket, writes the serial text a script gives it and exits (or does not), on every host.
//! The disk check after the text stage is answered by a fake `mdir`, so nothing here needs mtools. A port of the stage tests of
//! `test_vm_stages.py`, with the module constants the Python tests patched as [`Timing`] and the accelerator probe as a value.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use remix_engine_testkit::bin_path;

use super::driver::Graces;
use super::procinfo::{SystemHost, VmHost};
use super::stages::{
	HostAccel, Install, InstallResult, STAGES, Timeouts, Timing, accel_option, choose_accel,
	qemu_for, read_text,
};
use crate::core::errors::EngineError;
use crate::core::log::SystemClock;
use crate::host::accel::Accel;
use crate::host::memory::Memory;
use crate::host::process::{SystemRunner, ToolCall, ToolOutput, ToolRunner};
use crate::host::signals::Signals;
use crate::host::tools::{Environment, Tools};

pub(super) const NONCE: &str = "3f9c0a7e5d21b864";

/// A runner that answers every mtools call with this exit code.
struct Answers(i32);

impl ToolRunner for Answers {
	fn run(&self, _call: &ToolCall) -> io::Result<ToolOutput> {
		Ok(ToolOutput {
			code: Some(self.0),
			stdout: Vec::new(),
			stderr: b"Can't open".to_vec(),
		})
	}
}

/// A resolver that finds `mdir` (this very test program stands in; it is never run).
fn tools_with_mdir() -> Tools {
	let mut env = Environment::default();
	env.vars.insert(
		"REMIX_TOOL_MDIR".into(),
		std::env::current_exe().unwrap().into_os_string(),
	);
	Tools::new(env)
}

pub(super) fn quick() -> Timing {
	Timing {
		shot_every: 0.5,
		frame_every: 0.2,
		settle: 0.2,
		late: 0.4,
		accelerated_timeout: 1800,
		emulated_timeout: 7200,
		tick: 0.05,
		graces: Graces::default(),
	}
}

pub(super) fn good() -> String {
	format!(
		"remix: start {NONCE}\r\nremix: status shortcut-01 {NONCE} 0\r\nremix: done {NONCE}\r\n"
	)
}

/// The script the fake QEMU plays: one list of steps per stage.
pub(super) fn script(dir: &Path, text: &str, gui: &str, logon: &str) -> PathBuf {
	let path = dir.join("script.json");
	std::fs::write(
		&path,
		format!("{{\"text\": {text}, \"gui\": {gui}, \"logon\": {logon}}}"),
	)
	.unwrap();
	let _ = std::fs::remove_file(dir.join("script.json.count"));
	path
}

pub(super) fn logon_steps(serial: &str) -> String {
	format!(
		"[[\"serial\", {}], [\"wait\", 2.5], [\"exit\", 0]]",
		serde_json::to_string(serial).unwrap()
	)
}

struct Fixture {
	dir: tempfile::TempDir,
	host: Arc<dyn VmHost>,
	signals: Signals,
}

impl Fixture {
	fn new(script: &Path) -> Self {
		let host = SystemHost::new(Arc::new(Memory::new()), Arc::new(SystemRunner::default()))
			.with_env("FAKE_QEMU_SCRIPT", &script.display().to_string());
		Self {
			dir: tempfile::tempdir().unwrap(),
			host: Arc::new(host),
			signals: Signals::new(),
		}
	}

	fn run(
		&self,
		runner: Arc<dyn ToolRunner>,
		timeouts: Timeouts,
		expected: usize,
	) -> InstallResult {
		let tools = tools_with_mdir();
		let iso = self.dir.path().join("cd.iso");
		std::fs::write(&iso, b"cd").unwrap();
		let disk = self.dir.path().join("disk.img");
		let run_dir = self.dir.path().join("m");
		let shots = self.dir.path().join("out").join("screenshots");
		let setup = Install {
			iso: &iso,
			disk: &disk,
			run_dir: &run_dir,
			shots_dir: &shots,
			devices: &[],
			memory_mb: 768,
			timeouts,
			expected_actions: expected,
			accel: Accel::Kvm,
			qemu: Some(bin_path("fake-qemu")),
			qemu_name: "qemu-system-i386",
			timing: quick(),
			stage_titles: ["Install the test disc", "Log on for the first time"],
			host: Arc::clone(&self.host),
			clock: Arc::new(SystemClock),
			runner,
			tools: &tools,
			signals: &self.signals,
			validate_disk: false,
		};
		super::stages::install(&setup, None)
	}
}

#[test]
fn three_stages_run_in_order_and_report_the_first_logon() {
	let dir = tempfile::tempdir().unwrap();
	let play = script(
		dir.path(),
		"[[\"exit\", 0]]",
		"[[\"exit\", 0]]",
		&logon_steps(&good()),
	);
	let fixture = Fixture::new(&play);
	let result = fixture.run(Arc::new(Answers(0)), Timeouts::default(), 1);
	assert!(result.error.is_none(), "{:?}", result.error);
	let stages: Vec<(&str, &str)> = result
		.stages
		.iter()
		.map(|record| (record.stage.name, record.outcome))
		.collect();
	assert_eq!(stages, [("text", "ok"), ("gui", "ok"), ("logon", "ok")]);
	assert_eq!(result.outcome("boot_install"), Some("ok"));
	assert_eq!(result.outcome("boot_logon"), Some("ok"));
	assert_eq!(result.nonces_seen, [NONCE]);
	assert_eq!(result.logon.done, [NONCE]);
	assert_eq!(result.serials.len(), 3);
	assert_eq!(
		result.qemu,
		serde_json::json!({"version": "9.9.9", "accel": "kvm", "machine": "pc", "memory_mb": 768})
	);
	let shots = fixture.dir.path().join("out").join("screenshots");
	assert_eq!(
		result.desktop.as_deref(),
		Some(shots.join("desktop.png").as_path())
	);
	assert!(
		std::fs::read(shots.join("desktop.png"))
			.unwrap()
			.starts_with(b"\x89PNG")
	);
	assert!(shots.join("desktop-late.png").exists());
	// The rolling frame becomes `end.png`, unless a slow host spent every look on numbered pictures: either way there is a picture.
	let pictures = std::fs::read_dir(shots.join("logon")).unwrap().count();
	assert!(pictures > 0);
}

#[test]
fn the_cd_boots_first_and_the_disk_after() {
	let dir = tempfile::tempdir().unwrap();
	let play = script(
		dir.path(),
		"[[\"exit\", 0]]",
		"[[\"exit\", 0]]",
		"[[\"exit\", 0]]",
	);
	let result = Fixture::new(&play).run(Arc::new(Answers(0)), Timeouts::default(), 0);
	let commands: Vec<String> = result.stages.iter().map(|r| r.command.join(" ")).collect();
	assert!(commands[0].contains("-boot order=d"));
	assert!(commands[1].contains("-boot order=c") && commands[2].contains("-boot order=c"));
	for command in &commands {
		assert!(
			command.contains("-no-reboot")
				&& command.contains("-nic none")
				&& command.contains("-accel kvm")
		);
	}
}

#[test]
fn a_logon_that_never_ends_is_a_timeout_with_the_last_picture() {
	let dir = tempfile::tempdir().unwrap();
	let play = script(
		dir.path(),
		"[[\"exit\", 0]]",
		"[[\"exit\", 0]]",
		"[[\"serial\", \"nothing yet\\n\"]]",
	);
	let fixture = Fixture::new(&play);
	let timeouts = Timeouts {
		logon: 1,
		..Timeouts::default()
	};
	let result = fixture.run(Arc::new(Answers(0)), timeouts, 0);
	let error = result.error.unwrap();
	assert_eq!(error.code, "boot.timeout");
	let last = result.stages.last().unwrap();
	assert_eq!((last.stage.name, last.outcome), ("logon", "timeout"));
	assert!(
		fixture
			.dir
			.path()
			.join("out/screenshots/logon/timeout.png")
			.exists()
	);
	assert!(result.desktop.is_none() && result.nonces_seen.is_empty());
}

#[test]
fn a_qemu_that_dies_is_a_failure_that_names_the_stage() {
	let dir = tempfile::tempdir().unwrap();
	let play = script(dir.path(), "[[\"exit\", 3]]", "[]", "[]");
	let result = Fixture::new(&play).run(Arc::new(Answers(0)), Timeouts::default(), 0);
	let error = result.error.unwrap();
	assert_eq!(error.code, "logon.failed");
	assert!(error.message.contains("text"), "{}", error.message);
	assert_eq!(
		result.stages.iter().map(|r| r.outcome).collect::<Vec<_>>(),
		["qemu-error"]
	);
}

#[test]
fn a_text_stage_that_leaves_no_system_folder_stops_the_run() {
	let dir = tempfile::tempdir().unwrap();
	let play = script(
		dir.path(),
		"[[\"exit\", 0]]",
		"[[\"exit\", 0]]",
		"[[\"exit\", 0]]",
	);
	let result = Fixture::new(&play).run(Arc::new(Answers(1)), Timeouts::default(), 0);
	assert!(result.error.unwrap().message.contains("no ReactOS folder"));
	assert_eq!(
		result
			.stages
			.iter()
			.map(|r| r.stage.name)
			.collect::<Vec<_>>(),
		["text"]
	);
}

#[test]
fn a_stop_asked_for_ends_the_machine_and_the_run() {
	let dir = tempfile::tempdir().unwrap();
	let play = script(
		dir.path(),
		"[[\"exit\", 0]]",
		"[[\"exit\", 0]]",
		"[[\"serial\", \"booting\\n\"]]",
	);
	let fixture = Fixture::new(&play);
	let signals = fixture.signals.clone();
	let canceller = std::thread::spawn(move || {
		std::thread::sleep(std::time::Duration::from_millis(1500));
		signals.cancel();
	});
	let result = fixture.run(Arc::new(Answers(0)), Timeouts::default(), 0);
	canceller.join().unwrap();
	assert!(result.cancelled && result.error.is_none());
	let last = result.stages.last().unwrap();
	assert_eq!(
		(last.stage.name, last.outcome, last.reason),
		("logon", "cancelled", "stopped")
	);
}

#[test]
fn a_stop_asked_for_before_the_first_stage_starts_nothing() {
	let dir = tempfile::tempdir().unwrap();
	let play = script(dir.path(), "[[\"exit\", 0]]", "[]", "[]");
	let fixture = Fixture::new(&play);
	fixture.signals.cancel();
	let result = fixture.run(Arc::new(Answers(0)), Timeouts::default(), 0);
	assert!(result.cancelled && result.stages.is_empty());
}

fn host(os: &'static str, arch: &'static str, available: Accel) -> HostAccel {
	HostAccel {
		os,
		arch,
		available,
	}
}

#[test]
fn without_hardware_the_run_is_refused_unless_tcg_is_allowed() {
	let linux = host("linux", "x86_64", Accel::Tcg);
	let refused: EngineError = choose_accel(false, linux).unwrap_err();
	assert_eq!(refused.code, "kvm.absent");
	assert!(
		refused
			.message
			.starts_with("/dev/kvm is not usable, and the test boot needs KVM (pass --allow-tcg")
	);
	assert_eq!(choose_accel(true, linux).unwrap(), Accel::Tcg);
	assert_eq!(
		choose_accel(false, host("linux", "x86_64", Accel::Kvm)).unwrap(),
		Accel::Kvm
	);
	for (os, arch, word) in [
		("macos", "x86_64", "HVF"),
		("macos", "aarch64", "Apple silicon"),
		("windows", "x86_64", "WHPX"),
	] {
		let error = choose_accel(false, host(os, arch, Accel::Tcg)).unwrap_err();
		assert!(error.message.contains(word), "{}", error.message);
		assert_eq!(error.code, "kvm.absent");
	}
	assert_eq!(
		choose_accel(false, host("windows", "x86_64", Accel::Whpx)).unwrap(),
		Accel::Whpx
	);
}

#[test]
fn timeouts_default_by_accelerator_and_one_value_covers_every_stage() {
	let timing = Timing::default();
	assert_eq!(
		Timeouts::default().of(&STAGES[0], Accel::Kvm, &timing),
		1800
	);
	assert_eq!(
		Timeouts::default().of(&STAGES[0], Accel::Tcg, &timing),
		7200
	);
	assert_eq!(
		Timeouts::default().of(&STAGES[0], Accel::Whpx, &timing),
		1800
	);
	assert_eq!(Timeouts::all(60).of(&STAGES[2], Accel::Kvm, &timing), 60);
}

#[test]
fn the_qemu_program_follows_the_accelerator() {
	// `qemu-system-i386` lists `tcg` only on macOS and Windows (R0 survey); acceleration is the x86_64 program's.
	assert_eq!(qemu_for(Accel::Kvm), "qemu-system-i386");
	assert_eq!(qemu_for(Accel::Tcg), "qemu-system-i386");
	assert_eq!(qemu_for(Accel::Hvf), "qemu-system-x86_64");
	assert_eq!(qemu_for(Accel::Whpx), "qemu-system-x86_64");
	assert_eq!(accel_option(Accel::Tcg), "tcg,thread=multi");
	assert_eq!(accel_option(Accel::Whpx), "whpx");
}

#[test]
fn a_serial_log_is_read_with_plain_line_ends() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("s.txt");
	std::fs::write(&path, b"a\r\nb\rc\n").unwrap();
	assert_eq!(read_text(&path).unwrap(), "a\nb\nc\n");
	assert!(read_text(&dir.path().join("none")).is_none());
}
