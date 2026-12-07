// The build lock: one build of a remix folder at a time.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `.remix/build.lock`, held with a file lock for the life of a build and holding its process id.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::Write;
use std::path::PathBuf;

use crate::error::ModelError;
use crate::folder::RemixFolder;

/// The lock on a remix folder's build. Dropping it releases the lock.
#[derive(Debug)]
pub struct BuildLock {
	file: File,
	path: PathBuf,
}

impl BuildLock {
	/// Takes the lock, or fails with `build.locked` naming the process that holds it.
	pub fn acquire(folder: &RemixFolder) -> Result<BuildLock, ModelError> {
		let path = folder.root().join(crate::layout::BUILD_LOCK);
		let mut file = OpenOptions::new()
			.read(true)
			.write(true)
			.create(true)
			.truncate(false)
			.open(&path)
			.map_err(|error| ModelError::io(&path, error))?;
		match file.try_lock() {
			Ok(()) => {}
			Err(TryLockError::WouldBlock) => {
				// Windows locks are mandatory: another handle cannot read the locked file, so the
				// holder also leaves its id in a file beside it.
				let pid = fs::read_to_string(pid_path(&path))
					.or_else(|_| fs::read_to_string(&path))
					.map(|text| text.trim().to_string())
					.unwrap_or_default();
				return Err(ModelError::BuildLocked {
					pid: if pid.is_empty() {
						"unknown".to_string()
					} else {
						pid
					},
				});
			}
			Err(TryLockError::Error(error)) => return Err(ModelError::io(&path, error)),
		}
		file.set_len(0)
			.map_err(|error| ModelError::io(&path, error))?;
		write!(file, "{}", std::process::id()).map_err(|error| ModelError::io(&path, error))?;
		file.flush().map_err(|error| ModelError::io(&path, error))?;
		if cfg!(windows) {
			fs::write(pid_path(&path), std::process::id().to_string())
				.map_err(|error| ModelError::io(&path, error))?;
		}
		Ok(BuildLock { file, path })
	}

	/// Where the lock file is.
	pub fn path(&self) -> &std::path::Path {
		&self.path
	}
}

/// The file that holds the holder's id where the lock file itself cannot be read (Windows).
fn pid_path(lock: &std::path::Path) -> PathBuf {
	let mut name = lock.as_os_str().to_os_string();
	name.push(".pid");
	PathBuf::from(name)
}

impl Drop for BuildLock {
	fn drop(&mut self) {
		if cfg!(windows) {
			let _ = fs::remove_file(pid_path(&self.path));
		}
		let _ = self.file.unlock();
	}
}
