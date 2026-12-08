// The test kit's front: fixtures the engine's tests build, and where to find the fake programs.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Everything the engine's tests need that is not the engine: a synthetic fork disc ([`disc`]), a registry hive writer
//! ([`regf`]), FAT disk images ([`fat`]), a fork checkout ([`checkout`]), and two programs, `fake-qemu` and `fake-engine`
//! ([`bin_path`] finds them). A port of `engine/tests/{fakedisc,hive_fixture,vm_support}.py` and of the command line's fake engine.

pub mod checkout;
pub mod disc;
pub mod fat;
pub mod image;
pub mod json;
pub mod oracle;
pub mod regf;

use std::path::{Path, PathBuf};
use std::process::Command;

/// The repository's root, found from this crate's folder.
pub fn repo_root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Where a tool is, searching `PATH` (and on Windows the `.exe` form too). The kit does not use the engine's own finder, so a
/// fault in that cannot hide in the fixtures.
pub fn find_tool(name: &str) -> Option<PathBuf> {
	let path = std::env::var_os("PATH")?;
	for dir in std::env::split_paths(&path) {
		for candidate in [name.to_string(), format!("{name}.exe")] {
			let file = dir.join(&candidate);
			if file.is_file() {
				return Some(file);
			}
		}
	}
	None
}

/// The path of a program this package builds (`fake-qemu` or `fake-engine`). A test of another package is not handed it by Cargo,
/// so it is looked for beside the test's own executable (`target/<profile>/`) and built with `cargo build` once when it is not
/// there yet.
pub fn bin_path(name: &str) -> PathBuf {
	let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
	let exe = std::env::current_exe().expect("the test's own path is known");
	let profile = exe
		.ancestors()
		.find(|dir| dir.file_name().is_some_and(|name| name == "deps"))
		.and_then(Path::parent)
		.expect("the test runs from target/<profile>/deps")
		.to_path_buf();
	let found = profile.join(&file);
	static BUILD: std::sync::Once = std::sync::Once::new();
	if !found.is_file() {
		BUILD.call_once(|| {
			let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
			let mut command = Command::new(cargo);
			command.args([
				"build",
				"--locked",
				"-q",
				"-p",
				"remix-engine-testkit",
				"--bins",
			]);
			if profile.file_name().is_some_and(|name| name == "release") {
				command.arg("--release");
			}
			command.current_dir(repo_root());
			let status = command.status().expect("cargo runs");
			assert!(status.success(), "building the fake programs failed");
		});
	}
	assert!(found.is_file(), "{} was not built", found.display());
	found
}

/// The fake engine under the name `remix` expects of a native engine, `remix-engine[.exe]`. Each test process makes its own copy
/// once (every caller waits for it), because copying over a program another test is running fails on Linux and Windows alike.
pub fn fake_engine_as_remix_engine() -> PathBuf {
	static COPY: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
	COPY.get_or_init(|| {
		let source = bin_path("fake-engine");
		let folder = source
			.parent()
			.expect("a folder")
			.join("fake-native")
			.join(std::process::id().to_string());
		std::fs::create_dir_all(&folder).expect("the folder can be made");
		let target = folder.join(format!("remix-engine{}", std::env::consts::EXE_SUFFIX));
		std::fs::copy(&source, &target).expect("the fake engine can be copied");
		target
	})
	.clone()
}

/// Whether every named tool is on this host. When one is not, a test skips with a printed reason, unless `REMIX_REQUIRE_TOOLS=1`
/// (CI's Linux image has every tool), which makes a missing tool a failure.
pub fn tools_or_skip(names: &[&str]) -> bool {
	let missing: Vec<&&str> = names
		.iter()
		.filter(|name| find_tool(name).is_none())
		.collect();
	if missing.is_empty() {
		return true;
	}
	if std::env::var("REMIX_REQUIRE_TOOLS").is_ok_and(|value| value == "1") {
		panic!("REMIX_REQUIRE_TOOLS=1 and these tools are missing: {missing:?}");
	}
	eprintln!("SKIPPED: these tools are missing on this host: {missing:?}");
	false
}
