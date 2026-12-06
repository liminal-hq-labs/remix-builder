// The cache of fetched sources: `WORK/sources/<sha256>`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The cache. A finished file is named by its SHA-256 and only ever appears by a rename after the
//! hash matched; a download in progress is `<sha256>.part`.

use std::path::{Path, PathBuf};

use crate::catalogue::SourceEntry;

/// Where a source is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheState {
	/// In the cache, checked.
	Fetched,
	/// Partly downloaded: this many bytes are kept for a resume.
	Partial(u64),
	/// Fetchable and not here.
	Missing,
	/// Not pinned or not fetchable: listed, never fetched.
	NotAvailable,
}

/// `WORK/sources`.
#[derive(Clone, Debug)]
pub struct Cache {
	root: PathBuf,
}

impl Cache {
	/// The cache of this work folder.
	pub fn new(work: &Path) -> Cache {
		Cache {
			root: work.join("sources"),
		}
	}

	/// The cache folder itself.
	pub fn root(&self) -> &Path {
		&self.root
	}

	/// The path a fetched source has, when its pin is well formed.
	pub fn file_path(&self, entry: &SourceEntry) -> Option<PathBuf> {
		let sha256 = entry.sha256.as_deref().filter(|_| entry.is_fetchable())?;
		Some(self.root.join(sha256))
	}

	/// The path of its download in progress.
	pub fn part_path(&self, entry: &SourceEntry) -> Option<PathBuf> {
		let sha256 = entry.sha256.as_deref().filter(|_| entry.is_fetchable())?;
		Some(self.root.join(format!("{sha256}.part")))
	}

	/// Where the source stands. A file whose size is not the measured size counts as missing.
	pub fn state(&self, entry: &SourceEntry) -> CacheState {
		let (Some(file), Some(part)) = (self.file_path(entry), self.part_path(entry)) else {
			return CacheState::NotAvailable;
		};
		if let Ok(meta) = std::fs::metadata(&file)
			&& meta.is_file()
			&& entry.size.is_none_or(|size| size == meta.len())
		{
			return CacheState::Fetched;
		}
		match std::fs::metadata(&part) {
			Ok(meta) if meta.is_file() && meta.len() > 0 => CacheState::Partial(meta.len()),
			_ => CacheState::Missing,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn entry(size: Option<u64>) -> SourceEntry {
		SourceEntry {
			id: "x".to_string(),
			name: "X".to_string(),
			url: Some("http://x/x.tar".to_string()),
			sha256: Some("a".repeat(64)),
			size,
			licence: "MIT".to_string(),
			covers: Vec::new(),
			fetchable: true,
		}
	}

	#[test]
	fn states_follow_the_files() {
		let dir = tempfile::tempdir().unwrap();
		let cache = Cache::new(dir.path());
		let entry = entry(Some(3));
		assert_eq!(cache.state(&entry), CacheState::Missing);
		std::fs::create_dir_all(cache.root()).unwrap();
		std::fs::write(cache.part_path(&entry).unwrap(), b"ab").unwrap();
		assert_eq!(cache.state(&entry), CacheState::Partial(2));
		std::fs::write(cache.file_path(&entry).unwrap(), b"abcd").unwrap();
		assert_eq!(cache.state(&entry), CacheState::Partial(2), "wrong size");
		std::fs::write(cache.file_path(&entry).unwrap(), b"abc").unwrap();
		assert_eq!(cache.state(&entry), CacheState::Fetched);
	}

	#[test]
	fn an_unpinned_source_is_not_available() {
		let dir = tempfile::tempdir().unwrap();
		let mut entry = entry(None);
		entry.sha256 = None;
		assert_eq!(
			Cache::new(dir.path()).state(&entry),
			CacheState::NotAvailable
		);
	}
}
