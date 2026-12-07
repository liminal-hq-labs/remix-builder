// Helpers WP-RMX-R3's integration tests share: the synthetic fork disc (a port of `fakedisc.py`), the fixtures of the Python engine's tests
// and a remix folder copy.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code, missing_docs)]

use std::path::{Path, PathBuf};
use std::process::Command;

use remix_engine::host::tools::Tools;

/// The publisher the fork's discs carry.
pub const PUBLISHER: &str = "Liminal HQ Labs (unofficial ReactOS remaster)";

/// The repository's root.
pub fn repo() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The Python engine's test fixtures, read in place until they move.
pub fn fixtures() -> PathBuf {
	repo().join("engine/tests/fixtures")
}

/// Copies a folder, dotfiles included.
pub fn copy_tree(from: &Path, to: &Path) {
	std::fs::create_dir_all(to).unwrap();
	for entry in std::fs::read_dir(from).unwrap() {
		let entry = entry.unwrap();
		let target = to.join(entry.file_name());
		if entry.file_type().unwrap().is_dir() {
			copy_tree(&entry.path(), &target);
		} else {
			std::fs::copy(entry.path(), target).unwrap();
		}
	}
}

/// Whether the tools that make a synthetic disc are here: `gcab`, `xorriso` and `mkisofs` or `genisoimage`. When one is not, a test skips
/// with a printed reason, unless `REMIX_REQUIRE_TOOLS=1`, which makes it a failure.
pub fn disc_tools() -> bool {
	let tools = Tools::process();
	let mut missing: Vec<&str> = ["gcab", "xorriso"]
		.into_iter()
		.filter(|name| tools.find(name).is_none())
		.collect();
	if tools.find("mkisofs").is_none() && tools.find("genisoimage").is_none() {
		missing.push("mkisofs or genisoimage");
	}
	if missing.is_empty() {
		return true;
	}
	if std::env::var("REMIX_REQUIRE_TOOLS").is_ok_and(|value| value == "1") {
		panic!("REMIX_REQUIRE_TOOLS=1 and these tools are missing: {missing:?}");
	}
	eprintln!("SKIPPED: these tools are missing on this host: {missing:?}");
	false
}

fn tool(name: &str) -> PathBuf {
	Tools::process().find(name).expect("the tool is here").path
}

/// A real MSZIP cabinet of the named files, made with `gcab`.
fn make_cabinet(path: &Path, work: &Path, members: &[(&str, &[u8])]) {
	let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
	let source = work.join(format!("cab-{stem}"));
	std::fs::create_dir_all(&source).unwrap();
	let mut command = Command::new(tool("gcab"));
	command.args(["-c", "-z", "-n"]).arg(path);
	for (name, data) in members {
		std::fs::write(source.join(name), data).unwrap();
		command.arg(source.join(name));
	}
	let output = command.output().unwrap();
	assert!(output.status.success(), "gcab: {output:?}");
}

/// What a disc is built from: the fixture tree, its cabinets and a few edits.
#[derive(Default, Clone)]
pub struct Tree<'a> {
	/// Adds `i386/afterglow.cab`, so the disc looks like the old pipeline's.
	pub rl: bool,
	/// Files taken out of the tree.
	pub drop: &'a [&'a str],
	/// Files added or replaced.
	pub add: &'a [(&'a str, &'a [u8])],
}

/// Copies the fixture to `work/tree`, adds `i386/reactos.cab` (and `i386/afterglow.cab`), applies the edits and returns the tree.
pub fn build_tree(work: &Path, spec: &Tree<'_>) -> PathBuf {
	let tree = work.join("tree");
	copy_tree(&fixtures().join("synthetic-fork"), &tree);
	make_cabinet(
		&tree.join("i386/reactos.cab"),
		work,
		&[("hello.txt", b"hello\n"), ("world.txt", b"world\n")],
	);
	if spec.rl {
		make_cabinet(
			&tree.join("i386/afterglow.cab"),
			work,
			&[("extra.txt", b"extra\n")],
		);
	}
	for name in spec.drop {
		std::fs::remove_file(tree.join(name)).unwrap();
	}
	for (name, data) in spec.add {
		let path = tree.join(name);
		std::fs::create_dir_all(path.parent().unwrap()).unwrap();
		std::fs::write(path, data).unwrap();
	}
	tree
}

/// Writes `tree` into an ISO with the fork's `mkisofs` flags (a hidden boot catalogue, an isohybrid-style boot signature). cdrtools and
/// cdrkit spell the boot options differently, so the flags follow whichever writer is installed.
pub fn write_iso(tree: &Path, out: &Path, publisher: &str) -> PathBuf {
	let tools = Tools::process();
	let writer = tools
		.find("mkisofs")
		.or_else(|| tools.find("genisoimage"))
		.expect("a writer")
		.path;
	let banner = Command::new(&writer).arg("-version").output().unwrap();
	let said = format!(
		"{}{}",
		String::from_utf8_lossy(&banner.stdout),
		String::from_utf8_lossy(&banner.stderr)
	);
	let cdrtools = !said.contains("genisoimage");
	let mut command = Command::new(&writer);
	command.args([
		"-quiet",
		"-iso-level",
		"4",
		"-publisher",
		publisher,
		"-preparer",
		publisher,
		"-volid",
		"Afterglow",
		"-volset",
		"Afterglow",
	]);
	if cdrtools {
		command.args([
			"-eltorito-platform",
			"x86",
			"-eltorito-boot",
			"loader/isoboot.bin",
			"-eltorito-catalog",
			"boot.catalog",
			"-duplicates-once",
		]);
	} else {
		command.args(["-b", "loader/isoboot.bin", "-c", "boot.catalog"]);
	}
	command.args([
		"-no-emul-boot",
		"-boot-load-size",
		"4",
		"-hide",
		"boot.catalog",
		"-no-cache-inodes",
		"-o",
	]);
	command.arg(out).arg(tree);
	let output = command.output().unwrap();
	assert!(output.status.success(), "{writer:?}: {output:?}");
	let mut data = std::fs::read(out).unwrap();
	data[510] = 0x55;
	data[511] = 0xaa;
	std::fs::write(out, data).unwrap();
	out.to_path_buf()
}

/// The synthetic fork disc in `work/NAME.iso`.
pub fn synthetic_disc(work: &Path, name: &str, spec: &Tree<'_>, publisher: &str) -> PathBuf {
	let folder = work.join(name);
	std::fs::create_dir_all(&folder).unwrap();
	let tree = build_tree(&folder, spec);
	write_iso(&tree, &work.join(format!("{name}.iso")), publisher)
}
