// The cold-boot check of a finished disk: boot it, wait for a still desktop, take its picture and ask the guest to power off.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The disk is booted read-only (`-snapshot`, its writes kept in a temporary file in the machine's folder), so the installed disk the
//! normal form copies is the one the install left, not one a second boot has touched. A port of `image/coldboot.py`; time, the
//! process host and the desktop rule are injected, so a test runs it with no sleeping and no QEMU.
//!
//! QEMU's `-snapshot` writes its temporary file to `$TMPDIR`: the caller's host starts QEMU with `TMPDIR` set to
//! [`temporary_folder`], which keeps it off the RAM disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::core::log::{Clock, log};
use crate::host::accel::Accel;
use crate::host::signals::Signals;
use crate::vm::driver::{Graces, PrivateVm, VmError, VmSpec};
use crate::vm::ppm::read_ppm;
use crate::vm::procinfo::VmHost;
use crate::vm::stages::accel_option;

/// Seconds between frames.
pub const INTERVAL: f64 = 4.0;
/// Seconds of a boot before a still frame counts as the desktop.
pub const MINIMUM: f64 = 30.0;
/// Frames in a row that must agree.
pub const STILL_FRAMES: u32 = 3;
/// The share of sampled pixels that may change between two frames (a clock, a caret).
pub const STILL_TOLERANCE: f64 = 0.01;
/// Every this many pixels are sampled.
pub const SAMPLE_STEP: usize = 13;
/// How long the guest has to power off.
pub const POWER_OFF_WAIT: f64 = 30.0;
/// A boot screen or a blank frame has far fewer colours.
pub const MIN_COLOURS: usize = 24;
/// No one colour may cover more of the frame than this.
pub const MAX_SHARE: f64 = 0.92;

/// A screen as the monitor dumps it: the size and the sampled pixels, enough to tell a still desktop from a boot screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
	/// Width in pixels.
	pub width: u32,
	/// Height in pixels.
	pub height: u32,
	/// Every thirteenth pixel's RGB bytes.
	pub sample: Vec<u8>,
}

impl Frame {
	fn pixels(&self) -> impl Iterator<Item = &[u8]> {
		self.sample
			.as_chunks::<3>()
			.0
			.iter()
			.map(|pixel| pixel.as_slice())
	}

	/// How many times each sampled colour occurs.
	pub fn colours(&self) -> HashMap<[u8; 3], usize> {
		let mut counts: HashMap<[u8; 3], usize> = HashMap::new();
		for pixel in self.pixels() {
			*counts.entry([pixel[0], pixel[1], pixel[2]]).or_default() += 1;
		}
		counts
	}

	/// The share of sampled pixels that differ from `other`'s (1.0 when the frames are not the same shape).
	pub fn differs_from(&self, other: &Frame) -> f64 {
		if (self.width, self.height) != (other.width, other.height)
			|| self.sample.len() != other.sample.len()
		{
			return 1.0;
		}
		let pixels = self.sample.len() / 3;
		if pixels == 0 {
			return 1.0;
		}
		let changed = self
			.pixels()
			.zip(other.pixels())
			.filter(|(a, b)| a != b)
			.count();
		changed as f64 / pixels as f64
	}
}

/// Reads the frame a `screendump` wrote.
pub fn read_frame(ppm: &Path) -> Result<Frame, String> {
	let bytes = std::fs::read(ppm).map_err(|error| error.to_string())?;
	let (width, height, pixels) = read_ppm(&bytes)?;
	let mut sample = Vec::new();
	let mut index = 0;
	while index + 3 <= pixels.len() {
		sample.extend_from_slice(&pixels[index..index + 3]);
		index += 3 * SAMPLE_STEP;
	}
	Ok(Frame {
		width,
		height,
		sample,
	})
}

/// A frame with many colours and no single one over most of it: not blank, not a text boot screen. This cannot tell a desktop from a
/// logon prompt; the picture and the Winlogon values are what show that.
pub fn looks_like_desktop(frame: &Frame) -> bool {
	let counts = frame.colours();
	let total: usize = counts.values().sum();
	total > 0
		&& counts.len() >= MIN_COLOURS
		&& counts.values().copied().max().unwrap_or(0) as f64 / total as f64 <= MAX_SHARE
}

/// How a cold boot ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColdBootResult {
	/// Whether a still desktop showed.
	pub ok: bool,
	/// Whole seconds the boot took.
	pub seconds: i64,
	/// The picture of the desktop (or of the last frame, on a failure).
	pub frame: Option<PathBuf>,
	/// What happened, in words.
	pub detail: String,
	/// What the guest wrote to COM1 during the boot.
	pub serial_bytes: u64,
	/// Lines of it that are the first-logon step's (`remix: ...`), which must be none.
	pub serial_remix_lines: Vec<String>,
	/// Whether a stop was asked for.
	pub cancelled: bool,
}

impl ColdBootResult {
	fn failed(seconds: i64, frame: Option<PathBuf>, detail: String) -> Self {
		Self {
			ok: false,
			seconds,
			frame,
			detail,
			serial_bytes: 0,
			serial_remix_lines: Vec::new(),
			cancelled: false,
		}
	}
}

/// What a cold boot needs besides the disk.
pub struct ColdBoot {
	/// The sound card, if any.
	pub devices: Vec<String>,
	/// Guest memory.
	pub memory_mb: u32,
	/// The accelerator.
	pub accel: Accel,
	/// How long to wait for a desktop.
	pub timeout: f64,
	/// Seconds between frames.
	pub interval: f64,
	/// Seconds before a still frame counts.
	pub minimum: f64,
	/// How long the guest has to power off.
	pub power_off_wait: f64,
	/// The QEMU program, when there is one.
	pub qemu: Option<PathBuf>,
	/// The program's name.
	pub qemu_name: String,
	/// The process host (started with `TMPDIR` at [`temporary_folder`]).
	pub host: Arc<dyn VmHost>,
	/// Time.
	pub clock: Arc<dyn Clock>,
	/// The cancel flag.
	pub signals: Signals,
}

/// Where the machine's temporary file goes: a folder of its own under the run's folder.
pub fn temporary_folder(run_dir: &Path) -> PathBuf {
	run_dir.join("tmp")
}

fn serial_facts(path: &Path) -> (u64, Vec<String>) {
	let Ok(data) = std::fs::read(path) else {
		return (0, Vec::new());
	};
	let text: String = data
		.iter()
		.map(|byte| {
			if byte.is_ascii() {
				char::from(*byte)
			} else {
				'\u{FFFD}'
			}
		})
		.collect();
	let lines = text
		.replace('\r', "\n")
		.split('\n')
		.filter(|line| line.contains("remix: "))
		.map(|line| line.trim().to_string())
		.collect();
	(data.len() as u64, lines)
}

/// Asks the guest to shut down with the ACPI power button, and stops the machine if it has not ended after a wait.
fn power_off(machine: &mut PrivateVm, wait: f64) -> Result<(), VmError> {
	let _ = machine.monitor(&["system_powerdown"], 0.3);
	if machine.wait_exit(wait)? {
		log("image", "the guest powered off");
	} else {
		log(
			"image",
			&format!(
				"the guest did not power off in {} s; stopping the machine",
				wait as i64
			),
		);
	}
	Ok(())
}

/// Boots `disk` and waits for a desktop. The result's `frame` is the picture of the desktop (or of the last frame, on a failure).
pub fn cold_boot(
	disk: &Path,
	run_dir: &Path,
	setup: &ColdBoot,
	is_desktop: &dyn Fn(&Frame) -> bool,
) -> Result<ColdBootResult, VmError> {
	let mut machine = PrivateVm::new(run_dir, Arc::clone(&setup.host), Arc::clone(&setup.clock));
	let mut spec = VmSpec::new(disk, accel_option(setup.accel));
	spec.boot_order = Some("c".into());
	spec.memory_mb = setup.memory_mb;
	spec.extra = std::iter::once("-snapshot".to_string())
		.chain(setup.devices.iter().cloned())
		.collect();
	let frame_path = run_dir.join("desktop.png");
	let started = setup.clock.monotonic();
	let _ = std::fs::create_dir_all(temporary_folder(run_dir));
	let pid = match machine.start(&spec, setup.qemu.as_deref(), &setup.qemu_name) {
		Ok(pid) => pid,
		Err(error) => {
			return Ok(ColdBootResult::failed(
				0,
				None,
				format!("the finished disk could not be booted: {error}"),
			));
		}
	};
	log(
		"image",
		&format!(
			"cold boot of the finished disk started (pid {pid}, {} MiB)",
			setup.memory_mb
		),
	);
	let waited = wait_for_desktop(&mut machine, setup, is_desktop, &frame_path, started);
	let stopped = machine.stop(Graces::default());
	let outcome = waited?;
	stopped?;
	Ok(match outcome {
		Waited::Desktop(seconds) => {
			let (size, lines) = serial_facts(&machine.serial_path);
			ColdBootResult {
				ok: true,
				seconds,
				frame: Some(frame_path),
				detail: format!("a still desktop after {seconds} s"),
				serial_bytes: size,
				serial_remix_lines: lines,
				cancelled: false,
			}
		}
		Waited::Cancelled => ColdBootResult {
			cancelled: true,
			..ColdBootResult::failed(
				(setup.clock.monotonic() - started) as i64,
				None,
				"stopped".into(),
			)
		},
		Waited::Gave(reason) => ColdBootResult::failed(
			(setup.clock.monotonic() - started) as i64,
			frame_path.is_file().then_some(frame_path),
			reason,
		),
	})
}

enum Waited {
	Desktop(i64),
	Gave(String),
	Cancelled,
}

fn wait_for_desktop(
	machine: &mut PrivateVm,
	setup: &ColdBoot,
	is_desktop: &dyn Fn(&Frame) -> bool,
	frame_path: &Path,
	started: f64,
) -> Result<Waited, VmError> {
	let (mut still, mut previous): (u32, Option<Frame>) = (0, None);
	loop {
		setup.clock.sleep(setup.interval);
		if setup.signals.cancelled() {
			return Ok(Waited::Cancelled);
		}
		let elapsed = setup.clock.monotonic() - started;
		if !machine.running()? {
			let why = machine
				.exit_record
				.as_ref()
				.map_or("gone", |record| record.reason);
			return Ok(Waited::Gave(format!(
				"the machine ended before a desktop showed ({why})"
			)));
		}
		if elapsed > setup.timeout {
			machine.screenshot(frame_path);
			return Ok(Waited::Gave(format!(
				"no still desktop in {} s",
				setup.timeout as i64
			)));
		}
		if !machine.screenshot(frame_path) {
			continue;
		}
		let Ok(current) = read_frame(&machine.directory.join("screen.ppm")) else {
			continue;
		};
		still = match &previous {
			Some(before) if current.differs_from(before) <= STILL_TOLERANCE => still + 1,
			_ => 1,
		};
		let desktop = elapsed >= setup.minimum && still >= STILL_FRAMES && is_desktop(&current);
		previous = Some(current);
		if desktop {
			let seconds = elapsed as i64;
			power_off(machine, setup.power_off_wait)?;
			return Ok(Waited::Desktop(seconds));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_desktop_rule_wants_many_colours_and_no_blank_screen() {
		let flat = Frame {
			width: 4,
			height: 4,
			sample: vec![0; 48],
		};
		let busy = Frame {
			width: 8,
			height: 8,
			sample: (0..8 * 8 * 3).map(|value| (value % 251) as u8).collect(),
		};
		assert!(!looks_like_desktop(&flat) && looks_like_desktop(&busy));
		assert_eq!(busy.differs_from(&busy), 0.0);
		assert!(busy.differs_from(&flat) > 0.9);
		let small = Frame {
			width: 2,
			height: 2,
			sample: vec![0; 12],
		};
		assert_eq!(flat.differs_from(&small), 1.0);
	}

	#[test]
	fn the_serial_facts_count_bytes_and_find_first_logon_lines() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("serial.txt");
		std::fs::write(&path, b"boot\r\nremix: start 1\r\nplain\xff\n").unwrap();
		assert_eq!(
			serial_facts(&path),
			(29, vec!["remix: start 1".to_string()])
		);
		assert_eq!(serial_facts(&dir.path().join("none")), (0, vec![]));
	}
}
