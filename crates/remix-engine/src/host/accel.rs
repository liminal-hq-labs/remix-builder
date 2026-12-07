// The accelerator QEMU runs the i386 guest with, per host.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! KVM when `/dev/kvm` is usable (Linux), HVF on Intel macOS, WHPX on Windows when QEMU lists it, else
//! TCG (software emulation, allowed only with `--allow-tcg`). HVF on Apple silicon runs arm64 guests
//! only, so an x86 guest there is TCG.

use std::fs::OpenOptions;

use super::process::{ToolCall, ToolRunner};
use super::tools::Found;

/// An accelerator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accel {
	/// Linux KVM.
	Kvm,
	/// macOS Hypervisor.framework (Intel Macs).
	Hvf,
	/// Windows Hypervisor Platform.
	Whpx,
	/// Software emulation.
	Tcg,
}

impl Accel {
	/// The name QEMU's `-accel` takes (TCG without its thread option).
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Kvm => "kvm",
			Self::Hvf => "hvf",
			Self::Whpx => "whpx",
			Self::Tcg => "tcg",
		}
	}
}

/// Whether `/dev/kvm` can be opened for reading and writing.
pub fn kvm_usable() -> bool {
	cfg!(target_os = "linux")
		&& OpenOptions::new()
			.read(true)
			.write(true)
			.open("/dev/kvm")
			.is_ok()
}

/// What the choice depends on, so a test can ask about every host.
#[derive(Debug, Clone, Copy)]
pub struct Host<'a> {
	/// `std::env::consts::OS`.
	pub os: &'a str,
	/// `std::env::consts::ARCH`.
	pub arch: &'a str,
	/// Whether KVM is usable.
	pub kvm: bool,
	/// Whether `qemu-system-i386 -accel help` lists WHPX.
	pub whpx_listed: bool,
}

/// The accelerator for a host.
pub fn choose(host: Host<'_>) -> Accel {
	match host.os {
		"linux" if host.kvm => Accel::Kvm,
		"macos" if host.arch == "x86_64" => Accel::Hvf,
		"windows" if host.whpx_listed => Accel::Whpx,
		_ => Accel::Tcg,
	}
}

/// Whether QEMU lists an accelerator, from the output of `-accel help`.
pub fn lists(help: &str, name: &str) -> bool {
	help.lines()
		.any(|line| line.trim().eq_ignore_ascii_case(name))
}

/// The accelerator of this machine. On Windows it asks `qemu` (when found) whether WHPX is built in.
pub fn detect(runner: &dyn ToolRunner, qemu: Option<&Found>) -> Accel {
	let whpx_listed = cfg!(windows)
		&& qemu.is_some_and(|qemu| {
			let mut call = ToolCall::new(&qemu.path, ["-accel", "help"]);
			call.timeout = Some(std::time::Duration::from_secs(20));
			runner
				.run(&call)
				.is_ok_and(|output| lists(&output.stdout_text(), "whpx"))
		});
	choose(Host {
		os: std::env::consts::OS,
		arch: std::env::consts::ARCH,
		kvm: kvm_usable(),
		whpx_listed,
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn host<'a>(os: &'a str, arch: &'a str, kvm: bool, whpx_listed: bool) -> Host<'a> {
		Host {
			os,
			arch,
			kvm,
			whpx_listed,
		}
	}

	#[test]
	fn each_host_picks_its_accelerator_and_falls_back_to_tcg() {
		assert_eq!(choose(host("linux", "x86_64", true, false)), Accel::Kvm);
		assert_eq!(choose(host("linux", "x86_64", false, false)), Accel::Tcg);
		assert_eq!(choose(host("macos", "x86_64", false, false)), Accel::Hvf);
		assert_eq!(choose(host("macos", "aarch64", false, false)), Accel::Tcg);
		assert_eq!(choose(host("windows", "x86_64", false, true)), Accel::Whpx);
		assert_eq!(choose(host("windows", "x86_64", false, false)), Accel::Tcg);
	}

	#[test]
	fn the_accelerator_list_is_read_by_line() {
		assert!(lists(
			"Accelerators supported in QEMU binary:\ntcg\nwhpx\n",
			"whpx"
		));
		assert!(!lists(
			"Accelerators supported in QEMU binary:\ntcg\n",
			"whpx"
		));
		assert_eq!(Accel::Tcg.as_str(), "tcg");
	}
}
