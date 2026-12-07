// The model's public API as the CLI and the app use it: staged promotion and the build lock.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Integration tests for `remix_model::stage` and `remix_model::lockfile`.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use remix_model::lockfile::BuildLock;
use remix_model::stage::{StagedOut, recover};
use remix_model::{BaseSpec, RemixFolder, SafetyContext, Schema, patterns};

fn folder(root: &Path) -> RemixFolder {
	let iso = root.join("base.iso");
	fs::write(&iso, b"iso").unwrap();
	let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns");
	let pattern = patterns::from_dir(&fixtures).unwrap().remove(0);
	let ctx = SafetyContext {
		home: None,
		work: root.join("work"),
		repository: None,
		base_isos: vec![iso.clone()],
	};
	let base = BaseSpec {
		kind: "afterglow-fork".to_string(),
		iso_path: iso,
		iso_sha256: "00".repeat(32),
		kit_path: None,
		kit_sha256: None,
	};
	RemixFolder::init(
		&root.join("mine"),
		&pattern,
		base,
		&Schema::embedded(),
		&ctx,
	)
	.unwrap()
}

#[test]
fn promotion_replaces_out_whole_and_removes_the_previous() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	let out = folder.root().join("out");
	fs::create_dir(&out).unwrap();
	fs::write(out.join("old.iso"), "old").unwrap();
	let stage = StagedOut::begin(&folder).unwrap();
	assert!(stage.path().starts_with(folder.root()));
	assert!(
		stage
			.path()
			.file_name()
			.unwrap()
			.to_string_lossy()
			.starts_with(".out.rmx-stage-")
	);
	fs::write(stage.path().join("new.iso"), "new").unwrap();
	assert!(
		out.join("old.iso").exists(),
		"out/ is untouched until promotion"
	);
	stage.promote().unwrap();
	assert!(out.join("new.iso").exists() && !out.join("old.iso").exists());
	assert!(!folder.root().join(".out.rmx-previous").exists());
}

#[test]
fn an_abandoned_stage_leaves_out_alone() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	let out = folder.root().join("out");
	fs::create_dir(&out).unwrap();
	fs::write(out.join("old.iso"), "old").unwrap();
	let stage = StagedOut::begin(&folder).unwrap();
	let path = stage.path().to_path_buf();
	stage.abandon();
	assert!(!path.exists());
	assert!(out.join("old.iso").exists());
}

#[test]
fn the_first_promotion_has_no_previous_out() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	let stage = StagedOut::begin(&folder).unwrap();
	fs::write(stage.path().join("a"), "a").unwrap();
	stage.promote().unwrap();
	assert!(folder.root().join("out/a").exists());
}

#[test]
fn an_interrupted_promotion_is_recovered_when_the_folder_is_opened() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	// The crash fell between the two renames: out/ was moved aside and the stage not yet moved in.
	let previous = folder.root().join(".out.rmx-previous");
	fs::create_dir(&previous).unwrap();
	fs::write(previous.join("old.iso"), "old").unwrap();
	recover(&folder).unwrap();
	assert_eq!(
		fs::read_to_string(folder.root().join("out/old.iso")).unwrap(),
		"old"
	);
	assert!(!previous.exists());
}

#[test]
fn a_finished_promotion_leaves_only_the_new_out() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	fs::create_dir(folder.root().join("out")).unwrap();
	fs::create_dir(folder.root().join(".out.rmx-previous")).unwrap();
	recover(&folder).unwrap();
	assert!(folder.root().join("out").exists());
	assert!(!folder.root().join(".out.rmx-previous").exists());
}

/// Makes a folder's modification time long ago. Windows opens a folder for writing only with backup
/// semantics; elsewhere `touch -t` (the same on Linux and macOS) does it, since a read-only handle
/// to a folder cannot set times on macOS.
fn age(folder: &std::path::Path) {
	#[cfg(windows)]
	{
		use std::os::windows::fs::OpenOptionsExt;
		let long_ago =
			std::time::SystemTime::now() - std::time::Duration::from_secs(2 * 24 * 60 * 60);
		fs::OpenOptions::new()
			.write(true)
			.custom_flags(0x0200_0000)
			.open(folder)
			.unwrap()
			.set_modified(long_ago)
			.unwrap();
	}
	#[cfg(not(windows))]
	{
		let status = std::process::Command::new("touch")
			.args(["-t", "200001010000"])
			.arg(folder)
			.status()
			.unwrap();
		assert!(status.success());
	}
}

#[test]
fn a_recent_stage_is_kept_and_an_old_one_is_removed() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	let recent = folder.root().join(".out.rmx-stage-recent");
	let old = folder.root().join(".out.rmx-stage-old");
	fs::create_dir(&recent).unwrap();
	fs::create_dir(&old).unwrap();
	age(&old);
	recover(&folder).unwrap();
	assert!(recent.exists());
	assert!(!old.exists());
}

#[test]
fn a_second_build_lock_is_refused_with_the_first_pid() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	let first = BuildLock::acquire(&folder).unwrap();
	let error = BuildLock::acquire(&folder).unwrap_err();
	assert_eq!(error.code(), "build.locked");
	assert_eq!(error.args()["pid"], std::process::id().to_string());
	drop(first);
	BuildLock::acquire(&folder).unwrap();
}

#[test]
fn promotion_waits_out_a_file_held_open_in_the_stage_for_a_moment() {
	// Windows refuses to rename a folder while a file in it is open (os error 5). A scanner or a
	// slow writer lets go within a moment, so the rename is tried again for a short while.
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	let stage = StagedOut::begin(&folder).unwrap();
	let mut held = fs::File::create(stage.path().join("build.log")).unwrap();
	held.write_all(b"line\n").unwrap();
	let release = std::thread::spawn(move || {
		std::thread::sleep(Duration::from_millis(200));
		drop(held);
	});
	stage.promote().unwrap();
	release.join().unwrap();
	assert_eq!(
		fs::read(folder.root().join("out/build.log")).unwrap(),
		b"line\n"
	);
}

#[test]
fn promotion_waits_out_a_file_held_open_in_the_old_out() {
	let dir = tempfile::tempdir().unwrap();
	let folder = folder(&dir.path().canonicalize().unwrap());
	let out = folder.root().join("out");
	fs::create_dir(&out).unwrap();
	let held = fs::File::create(out.join("old.log")).unwrap();
	let stage = StagedOut::begin(&folder).unwrap();
	fs::write(stage.path().join("new.iso"), "new").unwrap();
	let release = std::thread::spawn(move || {
		std::thread::sleep(Duration::from_millis(200));
		drop(held);
	});
	stage.promote().unwrap();
	release.join().unwrap();
	assert!(out.join("new.iso").exists() && !out.join("old.log").exists());
	assert!(!folder.root().join(".out.rmx-previous").exists());
}
