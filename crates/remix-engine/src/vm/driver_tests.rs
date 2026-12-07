// Tests for who owns a private machine: identity checks before any signal, stop escalation and QEMU path escaping.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Every process is a fake; nothing here signals, starts or looks for a real process. A port of `test_vm.py` and
//! `test_vm_ownership.py`, with the fake host and the fake clock injected.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use super::driver::{Graces, Meta, PrivateVm, Verdict, VmError, VmSpec};
use super::procinfo::{QemuChild, Signal, VmHost};
use crate::core::log::Clock;

const BOOT: &str = "boot-1";

#[derive(Default)]
struct State {
	/// pid to (start ticks, command line).
	processes: HashMap<u32, (u64, Vec<String>)>,
	sent: Vec<(u32, Signal)>,
	/// Signals the fake QEMU does not obey.
	ignores: HashSet<&'static str>,
	boot: String,
	unreadable: HashSet<u32>,
	child_pid: Option<u32>,
	child_status: Option<i32>,
	next_pid: u32,
	/// What a QEMU that dies at start leaves on its error output.
	dies_with: Option<String>,
	/// A process that takes over the pid after the first signal.
	swap_after_signal: bool,
}

#[derive(Clone)]
struct FakeHost(Arc<Mutex<State>>);

impl FakeHost {
	fn new(ignores: &[&'static str]) -> Self {
		Self(Arc::new(Mutex::new(State {
			boot: BOOT.into(),
			next_pid: 4000,
			ignores: ignores.iter().copied().collect(),
			..State::default()
		})))
	}

	fn state(&self) -> MutexGuard<'_, State> {
		self.0.lock().unwrap()
	}

	fn die(&self, pid: u32, status: i32) {
		let mut state = self.state();
		state.processes.remove(&pid);
		if state.child_pid == Some(pid) {
			state.child_status = Some(status);
		}
	}

	fn sent(&self) -> Vec<(u32, Signal)> {
		self.state().sent.clone()
	}
}

struct FakeChild(FakeHost, u32);

impl QemuChild for FakeChild {
	fn pid(&self) -> u32 {
		self.1
	}
	fn poll(&mut self) -> io::Result<Option<i32>> {
		Ok(self.0.state().child_status)
	}
	fn kill(&mut self) -> io::Result<()> {
		self.0.die(self.1, -9);
		Ok(())
	}
}

impl VmHost for FakeHost {
	fn boot_id(&self) -> io::Result<String> {
		Ok(self.state().boot.clone())
	}
	fn start_ticks(&self, pid: u32) -> io::Result<Option<u64>> {
		let state = self.state();
		if state.unreadable.contains(&pid) {
			return Err(io::ErrorKind::PermissionDenied.into());
		}
		Ok(state.processes.get(&pid).map(|(ticks, _)| *ticks))
	}
	fn command_line(&self, pid: u32) -> io::Result<Option<Vec<String>>> {
		Ok(self
			.state()
			.processes
			.get(&pid)
			.map(|(_, line)| line.clone()))
	}
	fn signal(&self, pid: u32, signal: Signal) -> io::Result<()> {
		let (obeyed, swap) = {
			let mut state = self.state();
			state.sent.push((pid, signal));
			(
				!state.ignores.contains(signal.name()) && state.processes.contains_key(&pid),
				state.swap_after_signal,
			)
		};
		if obeyed {
			self.die(pid, if signal == Signal::Term { -15 } else { -9 });
		}
		if swap {
			self.state()
				.processes
				.insert(pid, (4242, vec!["unrelated".into()]));
		}
		Ok(())
	}
	fn launch(&self, argv: &[String], stderr_path: &Path) -> io::Result<Box<dyn QemuChild>> {
		let pid = {
			let mut state = self.state();
			let pid = state.next_pid;
			state.next_pid += 1;
			state.processes.insert(pid, (777, argv.to_vec()));
			state.child_pid = Some(pid);
			state.child_status = None;
			pid
		};
		let text = self.state().dies_with.clone();
		if let Some(text) = text {
			std::fs::write(stderr_path, text)?;
			self.die(pid, 1);
		}
		Ok(Box::new(FakeChild(self.clone(), pid)))
	}
	fn qemu_version(&self, _binary: &Path) -> String {
		"QEMU emulator version 9.9.9".into()
	}
	fn monitor_ready(&self, _socket: &Path) -> bool {
		true
	}
}

/// A clock that only moves when something sleeps.
struct FakeClock(Mutex<f64>);

impl Clock for FakeClock {
	fn now(&self) -> f64 {
		1_700_000_000.0 + *self.0.lock().unwrap()
	}
	fn monotonic(&self) -> f64 {
		*self.0.lock().unwrap()
	}
	fn sleep(&self, seconds: f64) {
		*self.0.lock().unwrap() += seconds;
	}
	fn local_offset(&self, _: i64) -> i64 {
		0
	}
}

fn clock() -> Arc<FakeClock> {
	Arc::new(FakeClock(Mutex::new(0.0)))
}

fn machine(dir: &Path, host: &FakeHost, name: &str) -> PrivateVm {
	PrivateVm::new(dir.join(name), Arc::new(host.clone()), clock())
}

fn started(dir: &Path, host: &FakeHost, name: &str, allow_reboot: bool) -> PrivateVm {
	let mut vm = machine(dir, host, name);
	let mut spec = VmSpec::new(dir.join("d.img"), "tcg");
	spec.allow_reboot = allow_reboot;
	vm.start(
		&spec,
		Some(&dir.join("qemu-system-i386")),
		"qemu-system-i386",
	)
	.unwrap();
	vm
}

fn spec(disk: &str) -> VmSpec {
	VmSpec::new(disk, "kvm")
}

#[test]
fn start_records_identity_machine_and_version() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut vm = started(dir.path(), &host, "vm", false);
	let meta = vm.metadata().unwrap();
	assert_eq!((meta.pid, vm.pid()), (4000, Some(4000)));
	assert_eq!(meta.start_ticks, Some(777));
	assert_eq!(meta.boot_id.as_deref(), Some(BOOT));
	assert_eq!(meta.marker, vm.socket_path.display().to_string());
	assert_eq!(
		(meta.machine.as_str(), meta.cpu.as_str()),
		("pc", "pentium3,vendor=GenuineIntel")
	);
	assert_eq!(meta.qemu_version, "QEMU emulator version 9.9.9");
	assert!(vm.running().unwrap());
}

#[test]
fn vm_json_is_written_as_python_writes_it() {
	let meta = Meta {
		pid: 12,
		start_ticks: Some(34),
		boot_id: Some("abc".into()),
		marker: "/run/mon.sock".into(),
		directory: "/run".into(),
		machine: "pc".into(),
		cpu: "pentium3,vendor=GenuineIntel".into(),
		accel: "kvm".into(),
		allow_reboot: false,
		qemu: "/usr/bin/qemu-system-i386".into(),
		qemu_version: "QEMU emulator version 9.9.9 (caf\u{e9})".into(),
		exit: None,
	};
	let python = r#"{
  "pid": 12,
  "start_ticks": 34,
  "boot_id": "abc",
  "marker": "/run/mon.sock",
  "directory": "/run",
  "machine": "pc",
  "cpu": "pentium3,vendor=GenuineIntel",
  "accel": "kvm",
  "allow_reboot": false,
  "qemu": "/usr/bin/qemu-system-i386",
  "qemu_version": "QEMU emulator version 9.9.9 (caf\u00e9)",
  "exit": null
}
"#;
	assert_eq!(meta.render(), python);
	let mut ended = meta.clone();
	ended.exit = Some(super::driver::ExitRecord {
		status: Some(0),
		reason: "stopped",
	});
	assert!(
		ended
			.render()
			.ends_with("  \"exit\": {\n    \"status\": 0,\n    \"reason\": \"stopped\"\n  }\n}\n")
	);
	assert_eq!(Meta::parse(&ended.render()), Some(ended));
}

#[test]
fn a_stale_pid_with_a_different_start_time_is_never_signalled() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut vm = started(dir.path(), &host, "vm", false);
	// The pid was reused.
	host.state().processes.insert(
		4000,
		(
			999,
			vec!["bash".into(), "-c".into(), "something unrelated".into()],
		),
	);
	assert!(!vm.running().unwrap());
	vm.stop(Graces::default()).unwrap();
	assert!(host.sent().is_empty());
	assert_eq!(vm.exit_record.as_ref().unwrap().reason, "gone");
}

#[test]
fn a_reused_pid_with_the_same_start_time_but_another_command_is_not_ours() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut vm = started(dir.path(), &host, "vm", false);
	host.state()
		.processes
		.insert(4000, (777, vec!["sleep".into(), "100".into()]));
	assert_eq!(vm.verdict(), Verdict::NotOurs);
	vm.stop(Graces::default()).unwrap();
	assert!(host.sent().is_empty());
}

#[test]
fn a_reboot_of_the_host_makes_the_record_stale() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut vm = started(dir.path(), &host, "vm", false);
	host.state().boot = "boot-2".into();
	assert!(!vm.running().unwrap());
	vm.stop(Graces::default()).unwrap();
	assert!(host.sent().is_empty());
}

#[test]
fn an_identity_that_cannot_be_checked_fails_safe() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut vm = started(dir.path(), &host, "vm", false);
	host.state().unreadable.insert(4000);
	assert!(matches!(vm.running(), Err(VmError::Identity(_))));
	assert!(matches!(
		vm.stop(Graces::default()),
		Err(VmError::Identity(_))
	));
	assert!(host.sent().is_empty());
}

#[test]
fn a_machine_that_a_fresh_object_never_started_is_not_signalled() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	std::fs::create_dir_all(dir.path().join("vm")).unwrap();
	std::fs::write(dir.path().join("vm/vm.pid"), "4000").unwrap();
	host.state()
		.processes
		.insert(4000, (1, vec!["anything".into()]));
	let mut vm = machine(dir.path(), &host, "vm");
	assert!(!vm.running().unwrap());
	vm.stop(Graces::default()).unwrap();
	assert!(host.sent().is_empty());
}

#[cfg(unix)]
#[test]
fn stop_asks_the_monitor_first() {
	use std::io::Read;
	use std::os::unix::net::UnixListener;
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut vm = started(dir.path(), &host, "vm", false);
	let listener = UnixListener::bind(&vm.socket_path).unwrap();
	let quitter = host.clone();
	let asked = Arc::new(Mutex::new(String::new()));
	let heard = Arc::clone(&asked);
	let thread = std::thread::spawn(move || {
		let (mut connection, _) = listener.accept().unwrap();
		let mut text = String::new();
		let mut buffer = [0u8; 256];
		while !text.contains("quit") {
			let count = connection.read(&mut buffer).unwrap_or(0);
			if count == 0 {
				break;
			}
			text.push_str(&String::from_utf8_lossy(&buffer[..count]));
		}
		*heard.lock().unwrap() = text;
		quitter.die(4000, 0);
	});
	vm.stop(Graces::default()).unwrap();
	thread.join().unwrap();
	assert_eq!(asked.lock().unwrap().trim(), "quit");
	assert!(host.sent().is_empty());
	assert_eq!(vm.exit_record.as_ref().unwrap().reason, "stopped");
}

#[test]
fn stop_escalates_to_sigterm_then_sigkill() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&["SIGTERM"]);
	let mut vm = started(dir.path(), &host, "vm", false);
	vm.stop(Graces::default()).unwrap();
	assert_eq!(host.sent(), [(4000, Signal::Term), (4000, Signal::Kill)]);
	assert_eq!(vm.exit_record.as_ref().unwrap().reason, "stopped");
}

#[test]
fn stop_fails_loudly_when_the_process_will_not_die() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&["SIGTERM", "SIGKILL"]);
	let mut vm = started(dir.path(), &host, "vm", false);
	let error = vm.stop(Graces::default()).unwrap_err();
	assert!(matches!(&error, VmError::Stop(text) if text.contains("still alive")));
	assert_eq!(
		host.sent()
			.iter()
			.map(|(_, signal)| *signal)
			.collect::<Vec<_>>(),
		[Signal::Term, Signal::Kill]
	);
	// Logs and screenshots stay where they were.
	assert!(vm.serial_path.parent().unwrap().exists());
}

#[test]
fn a_pid_taken_over_during_the_wait_is_not_killed() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&["SIGTERM"]);
	let mut vm = started(dir.path(), &host, "vm", false);
	host.state().swap_after_signal = true;
	vm.stop(Graces::default()).unwrap();
	// SIGKILL was never sent to the new owner of the pid.
	assert_eq!(host.sent(), [(4000, Signal::Term)]);
}

#[test]
fn a_guest_shutdown_is_told_from_a_qemu_failure() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut one = started(dir.path(), &host, "vm", false);
	host.die(4000, 0);
	assert!(!one.running().unwrap());
	let record = one.exit_record.clone().unwrap();
	assert_eq!(record.reason, "guest-shutdown-or-reboot");
	assert!(!record.unexpected());
	let text = std::fs::read_to_string(&one.meta_path).unwrap();
	assert!(text.contains("\"status\": 0") && text.contains("guest-shutdown-or-reboot"));
	let mut two = started(dir.path(), &host, "vm2", false);
	host.die(two.pid().unwrap(), 1);
	assert!(!two.running().unwrap());
	assert!(
		two.exit_record
			.as_ref()
			.is_some_and(|r| r.reason == "qemu-error" && r.unexpected())
	);
	let mut three = started(dir.path(), &host, "vm3", false);
	host.die(three.pid().unwrap(), -11);
	assert!(!three.running().unwrap());
	assert_eq!(
		three.exit_record.as_ref().unwrap().reason,
		"killed-by-signal"
	);
	let mut four = started(dir.path(), &host, "vm4", true);
	host.die(four.pid().unwrap(), 0);
	assert!(!four.running().unwrap());
	assert_eq!(four.exit_record.as_ref().unwrap().reason, "guest-shutdown");
}

#[test]
fn a_machine_that_dies_at_start_reports_why() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	host.state().dies_with = Some("qemu: could not open disk".into());
	let mut vm = machine(dir.path(), &host, "vm");
	let error = vm
		.start(
			&spec("d.img"),
			Some(&dir.path().join("q")),
			"qemu-system-i386",
		)
		.unwrap_err();
	assert!(error.to_string().contains("could not open disk"), "{error}");
}

#[test]
fn a_missing_qemu_is_said_by_name() {
	let dir = tempfile::tempdir().unwrap();
	let mut vm = machine(dir.path(), &FakeHost::new(&[]), "vm");
	let error = vm
		.start(&spec("d.img"), None, "qemu-system-i386")
		.unwrap_err();
	assert_eq!(error.to_string(), "qemu-system-i386 is not installed");
}

#[test]
fn fresh_runs_do_not_collide() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let base = machine(dir.path(), &host, "build-vm");
	let (mut first, mut second) = (base.fresh_run(), base.fresh_run());
	assert_ne!(first.directory, second.directory);
	assert_ne!(first.socket_path.parent(), second.socket_path.parent());
	for run in [&first, &second] {
		assert_eq!(run.directory.parent(), Some(base.directory.as_path()));
	}
	let qemu = dir.path().join("q");
	first.start(&spec("d.img"), Some(&qemu), "q").unwrap();
	second.start(&spec("d.img"), Some(&qemu), "q").unwrap();
	assert_ne!(first.pid(), second.pid());
	assert!(first.running().unwrap() && second.running().unwrap());
	host.die(first.pid().unwrap(), 0);
	assert!(!first.running().unwrap() && second.running().unwrap());
}

#[test]
fn a_fresh_run_folder_is_removed_only_when_it_has_ended() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut base = machine(dir.path(), &host, "build-vm");
	let mut run = base.fresh_run();
	run.start(&spec("d.img"), Some(&dir.path().join("q")), "q")
		.unwrap();
	assert!(
		run.discard()
			.unwrap_err()
			.to_string()
			.contains("still running")
	);
	host.die(run.pid().unwrap(), 0);
	run.discard().unwrap();
	assert!(!run.directory.exists());
	assert!(
		base.discard()
			.unwrap_err()
			.to_string()
			.contains("not removed")
	);
}

fn plain(dir: &Path) -> PrivateVm {
	PrivateVm::new(dir, Arc::new(FakeHost::new(&[])), clock())
}

#[test]
fn the_command_is_private_and_headless() {
	let dir = tempfile::tempdir().unwrap();
	let vm = plain(&dir.path().join("vm"));
	let mut spec = VmSpec::new("d.img", "tcg,thread=multi");
	spec.cdrom = Some("c.iso".into());
	spec.boot_order = Some("d".into());
	spec.memory_mb = 256;
	let command = vm.command(&spec, "qemu-system-i386").unwrap();
	let joined = command.join(" ");
	assert!(joined.contains("-display none") && joined.contains("-nic none"));
	assert!(!command.contains(&"-daemonize".to_string()));
	assert!(joined.contains(&format!("unix:{},server,nowait", vm.socket_path.display())));
	assert!(joined.contains(&format!("-pidfile {}", vm.pid_path.display())));
	assert!(joined.contains("-m 256") && joined.contains("-accel tcg,thread=multi"));
	assert!(joined.contains("format=raw") && command.contains(&"-no-reboot".to_string()));
	assert!(joined.contains("-boot order=d"));
	assert_eq!(command[0], "qemu-system-i386");
}

#[test]
fn the_machine_can_be_allowed_to_reboot() {
	let dir = tempfile::tempdir().unwrap();
	let mut spec = spec("d.img");
	spec.allow_reboot = true;
	let command = plain(dir.path()).command(&spec, "q").unwrap();
	assert!(!command.contains(&"-no-reboot".to_string()));
	assert!(
		!command
			.iter()
			.any(|argument| argument.contains("media=cdrom"))
	);
}

#[test]
fn a_machine_that_was_never_started() {
	let dir = tempfile::tempdir().unwrap();
	let mut vm = plain(dir.path());
	assert!(!vm.running().unwrap() && vm.pid().is_none());
	// Nothing to stop, and nothing else is touched.
	vm.stop(Graces::default()).unwrap();
	assert!(
		vm.monitor(&["info status"], 0.0)
			.unwrap_err()
			.to_string()
			.contains("cannot reach the monitor")
	);
	assert!(!vm.screenshot(&dir.path().join("x.png")));
}

#[test]
fn a_stale_pid_file_is_not_a_running_machine() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("vm.pid"), "999999999").unwrap();
	assert!(!plain(dir.path()).running().unwrap());
}

#[test]
fn commas_in_disk_paths_are_escaped() {
	let dir = tempfile::tempdir().unwrap();
	let mut spec = spec("/data/a,b.img");
	spec.cdrom = Some("/data/x,y,z.iso".into());
	let command = plain(dir.path()).command(&spec, "q").unwrap();
	let drives: Vec<&String> = command.iter().filter(|a| a.starts_with("file=")).collect();
	assert!(drives[0].starts_with("file=/data/a,,b.img,format=raw"));
	assert!(drives[1].starts_with("file=/data/x,,y,,z.iso,media=cdrom"));
}

#[test]
fn spaces_stay_one_argument_and_commas_in_the_machine_folder_are_refused() {
	let dir = tempfile::tempdir().unwrap();
	let spaced = plain(&dir.path().join("my vm"));
	let command = spaced.command(&spec("/data/my disk.img"), "q").unwrap();
	assert!(
		command.contains(
			&"file=/data/my disk.img,format=raw,if=ide,index=0,cache=writeback".to_string()
		)
	);
	assert!(command.contains(&format!(
		"unix:{},server,nowait",
		spaced.socket_path.display()
	)));
	let comma = plain(&dir.path().join("a,b")).command(&spec("d.img"), "q");
	assert!(comma.unwrap_err().to_string().contains("comma"));
	let control = plain(&dir.path().join("vm")).command(&spec("d\n.img"), "q");
	assert!(
		control
			.unwrap_err()
			.to_string()
			.contains("control character")
	);
}

#[test]
fn the_machine_definition_is_unchanged() {
	let dir = tempfile::tempdir().unwrap();
	let mut spec = spec("d.img");
	spec.memory_mb = 64;
	let command = plain(dir.path()).command(&spec, "q").unwrap();
	let at = command.iter().position(|a| a == "-machine").unwrap();
	assert_eq!(
		command[at..at + 5],
		[
			"-machine",
			"pc",
			"-cpu",
			"pentium3,vendor=GenuineIntel",
			"-m"
		]
	);
}

#[cfg(unix)]
#[test]
fn quit_is_the_only_thing_stop_asks_a_dead_monitor() {
	// A machine whose monitor is gone is still ended by signal, never by name.
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let mut vm = started(dir.path(), &host, "vm", false);
	vm.stop(Graces::default()).unwrap();
	assert_eq!(host.sent(), [(4000, Signal::Term)]);
}

#[test]
fn a_socket_path_that_is_too_long_moves_to_a_short_folder_of_its_own() {
	let dir = tempfile::tempdir().unwrap();
	let host = FakeHost::new(&[]);
	let short = machine(dir.path(), &host, "vm");
	assert_eq!(short.socket_path, dir.path().join("vm").join("mon.sock"));
	let deep = dir.path().join("a".repeat(60)).join("b".repeat(60));
	let mut vm = PrivateVm::new(&deep, Arc::new(host.clone()), clock());
	assert!(vm.socket_path.as_os_str().len() < 96);
	assert_ne!(vm.socket_path.parent(), Some(deep.as_path()));
	let other = PrivateVm::new(deep.join("two"), Arc::new(host.clone()), clock());
	assert_ne!(other.socket_path, vm.socket_path);
	vm.start(&spec("d.img"), Some(&dir.path().join("q")), "q")
		.unwrap();
	assert!(vm.socket_path.parent().unwrap().is_dir());
	// The command line and the identity record carry the socket where it is.
	let command = vm.command(&spec("d.img"), "q").unwrap().join(" ");
	assert!(command.contains(&format!("unix:{},server,nowait", vm.socket_path.display())));
	assert_eq!(
		vm.metadata().unwrap().marker,
		vm.socket_path.display().to_string()
	);
	host.die(vm.pid().unwrap(), 0);
	assert!(!vm.running().unwrap());
	assert!(!vm.socket_path.parent().unwrap().exists());
}
