// A stand-in for qemu-system-i386 that behaves like the real one for what the engine asks of it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Answers `-version`, writes the pid file, serves the monitor socket (`screendump` writes a 4x2 P6 picture, `quit` ends the
//! program; `system_powerdown` ends it too) and plays the stage's steps from the JSON file `FAKE_QEMU_SCRIPT` names: an object
//! mapping a stage (`text`, `gui`, `logon`: the first, second and third start, the third again for later ones unless the script has `cold`, which the fourth and later starts play) to steps. `"desktop": true` makes
//! `screendump` write a busy 64x48 picture that looks like a desktop to the cold-boot check instead of the 4x2 one. A step is `["serial", TEXT]`, `["wait", SECONDS]`, `["disk-copy", PATH]`
//! (`"disk"` is the same; copy that file over the disk image) or `["exit", STATUS]`. A port of `FAKE_QEMU` in
//! `engine/tests/vm_support.py`. On Windows the monitor is an `AF_UNIX` socket through `uds_windows`.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::net::UnixListener;
#[cfg(windows)]
use uds_windows::UnixListener;

use serde_json::Value;

fn value<'a>(args: &'a [String], flag: &str) -> &'a str {
	let at = args
		.iter()
		.position(|arg| arg == flag)
		.unwrap_or_else(|| panic!("{flag} is missing"));
	&args[at + 1]
}

fn serve(listener: &UnixListener, desktop: bool) {
	let Ok((mut connection, _)) = listener.accept() else {
		std::thread::sleep(Duration::from_millis(5));
		return;
	};
	let _ = connection.set_nonblocking(false);
	let _ = connection.set_read_timeout(Some(Duration::from_millis(200)));
	let _ = connection.write_all(b"QEMU monitor\r\n(qemu) ");
	let mut buffer = [0u8; 4096];
	let read = connection.read(&mut buffer).unwrap_or(0);
	let text = String::from_utf8_lossy(&buffer[..read]).into_owned();
	for line in text.lines() {
		if let Some(path) = line.strip_prefix("screendump ") {
			let _ = std::fs::write(path, picture(desktop));
		}
		if line == "quit" || line == "system_powerdown" {
			std::process::exit(0);
		}
	}
}

/// The 4x2 picture of a machine that shows nothing, or a 64x48 one with many colours and no dominant one.
fn picture(desktop: bool) -> Vec<u8> {
	if !desktop {
		let mut picture = b"P6\n4 2\n255\n".to_vec();
		picture.extend(0..24u8);
		return picture;
	}
	let mut picture = b"P6\n64 48\n255\n".to_vec();
	for index in 0..64 * 48usize {
		picture.extend([
			(index * 7 % 251) as u8,
			(index * 13 % 241) as u8,
			(index * 3 % 239) as u8,
		]);
	}
	picture
}

fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().skip(1).collect();
	if args.iter().any(|arg| arg == "-version") {
		println!("QEMU emulator version 9.9.9 (fake)");
		return ExitCode::SUCCESS;
	}
	let monitor = value(&args, "-monitor")
		.split_once(':')
		.expect("unix:PATH")
		.1
		.split(',')
		.next()
		.unwrap()
		.to_string();
	let serial = PathBuf::from(
		value(&args, "-serial")
			.split_once(':')
			.expect("file:PATH")
			.1,
	);
	let disk = args
		.iter()
		.find(|arg| arg.starts_with("file=") && !arg.contains("media=cdrom"))
		.map(|arg| arg.split(',').next().unwrap()[5..].to_string())
		.expect("a disk");
	let script =
		PathBuf::from(std::env::var_os("FAKE_QEMU_SCRIPT").expect("FAKE_QEMU_SCRIPT is set"));
	let mut state = script.clone().into_os_string();
	state.push(".count");
	let state = PathBuf::from(state);
	let count: usize = std::fs::read_to_string(&state)
		.ok()
		.and_then(|text| text.trim().parse().ok())
		.unwrap_or(0);
	std::fs::write(&state, (count + 1).to_string()).expect("the count is written");
	let scripts: Value =
		serde_json::from_slice(&std::fs::read(&script).expect("the script is there"))
			.expect("JSON");
	let desktop = scripts["desktop"].as_bool().unwrap_or(false);
	// The fourth start and later play `cold` when the script has one, else `logon` again, as the Python fake does.
	let stage = if count >= 3 && scripts.get("cold").is_some() {
		"cold"
	} else {
		["text", "gui", "logon"][count.min(2)]
	};
	let steps = scripts[stage].as_array().cloned().unwrap_or_default();
	std::fs::write(
		value(&args, "-pidfile"),
		format!("{}\n", std::process::id()),
	)
	.expect("the pid file is written");
	let listener = UnixListener::bind(&monitor).expect("the monitor socket binds");
	listener
		.set_nonblocking(true)
		.expect("the socket is non-blocking");
	for step in steps {
		let name = step[0].as_str().unwrap_or("");
		match name {
			"serial" => {
				let mut file = std::fs::OpenOptions::new()
					.create(true)
					.append(true)
					.open(&serial)
					.expect("the serial file opens");
				let _ = file.write_all(step[1].as_str().unwrap_or("").as_bytes());
			}
			"wait" => {
				let end = Instant::now() + Duration::from_secs_f64(step[1].as_f64().unwrap_or(0.0));
				while Instant::now() < end {
					serve(&listener, desktop);
				}
			}
			"disk" | "disk-copy" => {
				std::fs::copy(step[1].as_str().unwrap_or(""), &disk)
					.expect("the disk is copied over");
			}
			"exit" => return ExitCode::from(step[1].as_u64().unwrap_or(0) as u8),
			_ => {}
		}
	}
	loop {
		serve(&listener, desktop);
	}
}
