// Staged promotion of out/: build beside it, then swap whole, so a failed build leaves the last one.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Staged promotion (SPEC "Safety", RL-74.2). A build is written to `.out.rmx-stage-<random>`
//! beside `out/`. [`StagedOut::promote`] renames `out/` to `.out.rmx-previous`, the stage to
//! `out/`, then removes the previous one; [`recover`] undoes an interruption between the two
//! renames. Only the build driver (WP-RMX-7) calls `promote`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::ModelError;
use crate::folder::RemixFolder;
use crate::layout;

/// How many times a rename that Windows refuses is tried, and the pause before the second try
/// (it grows by the same amount each time: about 1.4 s in all). Windows refuses to rename a
/// folder while anything holds a file inside it open, or a process has it as its working
/// folder, and a scanner or indexer can hold one for a few milliseconds after a write. Other
/// hosts try once.
const RENAME_TRIES: u32 = if cfg!(windows) { 8 } else { 1 };
const RENAME_PAUSE: Duration = Duration::from_millis(50);

/// Renames `from` to `to`, trying again on Windows when the rename is refused for a sharing
/// reason (`ERROR_ACCESS_DENIED` 5, `ERROR_SHARING_VIOLATION` 32, `ERROR_LOCK_VIOLATION` 33).
fn rename_retrying(from: &Path, to: &Path) -> std::io::Result<()> {
	let mut attempt = 1;
	loop {
		match fs::rename(from, to) {
			Err(error) if attempt < RENAME_TRIES && is_transient(&error) => {
				std::thread::sleep(RENAME_PAUSE * attempt);
				attempt += 1;
			}
			other => return other,
		}
	}
}

fn is_transient(error: &std::io::Error) -> bool {
	cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// A stage folder waiting to become `out/`.
#[derive(Debug)]
pub struct StagedOut {
	out: PathBuf,
	previous: PathBuf,
	stage: PathBuf,
}

fn random_suffix() -> String {
	static COUNTER: AtomicU32 = AtomicU32::new(0);
	let nanos = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.subsec_nanos())
		.unwrap_or(0);
	format!(
		"{:x}{:x}{:x}",
		std::process::id(),
		nanos,
		COUNTER.fetch_add(1, Ordering::Relaxed)
	)
}

impl StagedOut {
	/// Recovers an interrupted promotion, then makes a fresh stage folder beside `out/`.
	pub fn begin(folder: &RemixFolder) -> Result<StagedOut, ModelError> {
		recover(folder)?;
		let root = folder.root();
		let stage = root.join(format!("{}{}", layout::OUT_STAGE_PREFIX, random_suffix()));
		fs::create_dir(&stage).map_err(|error| ModelError::io(&stage, error))?;
		Ok(StagedOut {
			out: root.join(layout::OUT),
			previous: root.join(layout::OUT_PREVIOUS),
			stage,
		})
	}

	/// The stage folder to write the build into.
	pub fn path(&self) -> &Path {
		&self.stage
	}

	/// Replaces `out/` with the stage, whole. Nothing may hold a file in the stage open, or have
	/// it as a working folder, when this is called: Windows refuses the rename then (the retries
	/// only cover a hold that ends by itself). When the second rename fails the previous `out/` is
	/// put back.
	pub fn promote(self) -> Result<(), ModelError> {
		let had_previous = self.out.exists();
		if had_previous {
			rename_retrying(&self.out, &self.previous)
				.map_err(|error| ModelError::io(&self.out, error))?;
		}
		if let Err(error) = rename_retrying(&self.stage, &self.out) {
			if had_previous {
				let _ = rename_retrying(&self.previous, &self.out);
			}
			return Err(ModelError::io(&self.stage, error));
		}
		if had_previous {
			let _ = fs::remove_dir_all(&self.previous);
		}
		Ok(())
	}

	/// Throws the stage away and leaves `out/` as it was.
	pub fn abandon(self) {
		let _ = fs::remove_dir_all(&self.stage);
	}
}

/// Puts `.out.rmx-previous` back when `out/` is missing (an interrupted promotion), removes it
/// when `out/` is there (the promotion finished), and removes stage folders older than a day.
pub fn recover(folder: &RemixFolder) -> Result<(), ModelError> {
	let root = folder.root();
	let out = root.join(layout::OUT);
	let previous = root.join(layout::OUT_PREVIOUS);
	if previous.exists() {
		if out.exists() {
			let _ = fs::remove_dir_all(&previous);
		} else {
			rename_retrying(&previous, &out).map_err(|error| ModelError::io(&previous, error))?;
		}
	}
	let day = Duration::from_secs(24 * 60 * 60);
	if let Ok(entries) = fs::read_dir(root) {
		for entry in entries.flatten() {
			let name = entry.file_name();
			if !name.to_string_lossy().starts_with(layout::OUT_STAGE_PREFIX) {
				continue;
			}
			let old = entry
				.metadata()
				.and_then(|meta| meta.modified())
				.ok()
				.and_then(|time| time.elapsed().ok())
				.is_some_and(|age| age > day);
			if old {
				let _ = fs::remove_dir_all(entry.path());
			}
		}
	}
	Ok(())
}
