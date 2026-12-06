// The fetcher: resumable, checked before the rename, deleting what does not match.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`fetch`]. It writes `<sha256>.part`, resumes from its size with a `Range` request where the
//! server allows (a server that sends the whole file again restarts it from zero), checks the
//! SHA-256 before the rename, and on a mismatch deletes the file and names the source.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::cache::{Cache, CacheState};
use crate::catalogue::SourceEntry;
use crate::error::FetchError;
use crate::transport::Transport;

const CHUNK: usize = 64 * 1024;

/// Fetches `entry` into `cache` and returns the cached file. `progress(done, total)` is called
/// after each chunk with the bytes held so far and the size (0 when unknown). Setting `cancel`
/// stops at the next chunk and keeps the partial file. A source already in the cache is returned
/// without touching `transport`.
pub fn fetch(
	entry: &SourceEntry,
	cache: &Cache,
	transport: &dyn Transport,
	progress: &mut dyn FnMut(u64, u64),
	cancel: &AtomicBool,
) -> Result<PathBuf, FetchError> {
	let name = entry.id.clone();
	let failed = |detail: String| FetchError::Failed {
		name: name.clone(),
		detail,
	};
	let (Some(file_path), Some(part_path), Some(url), Some(want)) = (
		cache.file_path(entry),
		cache.part_path(entry),
		entry.url.as_deref(),
		entry.sha256.as_deref(),
	) else {
		return Err(failed(
			"it has no pinned URL and SHA-256 to fetch".to_string(),
		));
	};
	if cache.state(entry) == CacheState::Fetched {
		return Ok(file_path);
	}
	std::fs::create_dir_all(cache.root())
		.map_err(|error| failed(format!("{}: {error}", cache.root().display())))?;

	let mut from = std::fs::metadata(&part_path)
		.map(|meta| meta.len())
		.unwrap_or(0);
	if entry.size.is_some_and(|size| from > size) {
		let _ = std::fs::remove_file(&part_path);
		from = 0;
	}

	let mut hasher = Sha256::new();
	let mut done = 0u64;
	if from > 0 && entry.size == Some(from) {
		// Everything is already here; only the check is left.
		done = hash_into(&part_path, &mut hasher).map_err(|error| failed(error.to_string()))?;
	} else {
		let body = transport.get(url, from).map_err(|error| match error {
			FetchError::Failed { detail, .. } => failed(detail),
			other => other,
		})?;
		let total = entry.size.or(body.total).unwrap_or(0);
		let mut file = if body.start == 0 {
			File::create(&part_path)
		} else {
			// The server honoured the Range request: keep what is there.
			OpenOptions::new().append(true).open(&part_path)
		}
		.map_err(|error| failed(format!("{}: {error}", part_path.display())))?;
		if body.start > 0 {
			done = hash_into(&part_path, &mut hasher).map_err(|error| failed(error.to_string()))?;
			if done != body.start {
				return Err(failed(format!(
					"the kept part is {done} bytes and the server resumed at {}",
					body.start
				)));
			}
		}
		progress(done, total);
		let mut reader = body.reader;
		let mut buffer = vec![0u8; CHUNK];
		loop {
			if cancel.load(Ordering::Relaxed) {
				return Err(FetchError::Cancelled);
			}
			let read = match reader.read(&mut buffer) {
				Ok(0) => break,
				Ok(read) => read,
				Err(error) => return Err(failed(format!("the connection broke: {error}"))),
			};
			file.write_all(&buffer[..read])
				.map_err(|error| failed(format!("{}: {error}", part_path.display())))?;
			hasher.update(&buffer[..read]);
			done += read as u64;
			progress(done, total);
		}
		file.flush()
			.map_err(|error| failed(format!("{}: {error}", part_path.display())))?;
		if let Some(size) = entry.size.or(body.total)
			&& done < size
		{
			return Err(failed(format!(
				"the server stopped after {done} of {size} bytes"
			)));
		}
	}

	let found = hex::encode(hasher.finalize());
	if !found.eq_ignore_ascii_case(want) {
		let _ = std::fs::remove_file(&part_path);
		return Err(FetchError::Mismatch { name });
	}
	std::fs::rename(&part_path, &file_path)
		.map_err(|error| failed(format!("{}: {error}", file_path.display())))?;
	progress(done, entry.size.unwrap_or(done));
	Ok(file_path)
}

/// Feeds a file into the hasher and gives its length.
fn hash_into(path: &std::path::Path, hasher: &mut Sha256) -> std::io::Result<u64> {
	let mut file = File::open(path)?;
	let mut buffer = vec![0u8; CHUNK];
	let mut total = 0u64;
	loop {
		let read = file.read(&mut buffer)?;
		if read == 0 {
			return Ok(total);
		}
		hasher.update(&buffer[..read]);
		total += read as u64;
	}
}

#[cfg(test)]
mod tests {
	use std::io::Cursor;

	use super::*;
	use crate::transport::{Body, Offline};

	struct Fixed(Vec<u8>);

	impl Transport for Fixed {
		fn get(&self, _url: &str, from: u64) -> Result<Body, FetchError> {
			Ok(Body {
				reader: Box::new(Cursor::new(self.0[from as usize..].to_vec())),
				start: from,
				total: Some(self.0.len() as u64),
			})
		}
	}

	fn entry_for(bytes: &[u8]) -> SourceEntry {
		SourceEntry {
			id: "demo".to_string(),
			name: "Demo".to_string(),
			url: Some("http://example.invalid/demo.tar".to_string()),
			sha256: Some(hex::encode(Sha256::digest(bytes))),
			size: Some(bytes.len() as u64),
			licence: "MIT".to_string(),
			covers: Vec::new(),
			fetchable: true,
		}
	}

	#[test]
	fn a_good_download_lands_in_the_cache() {
		let dir = tempfile::tempdir().unwrap();
		let cache = Cache::new(dir.path());
		let bytes = vec![7u8; 200_000];
		let entry = entry_for(&bytes);
		let mut last = (0, 0);
		let path = fetch(
			&entry,
			&cache,
			&Fixed(bytes.clone()),
			&mut |done, total| last = (done, total),
			&AtomicBool::new(false),
		)
		.unwrap();
		assert_eq!(std::fs::read(path).unwrap(), bytes);
		assert_eq!(last, (200_000, 200_000));
		assert!(!cache.part_path(&entry).unwrap().exists());
	}

	#[test]
	fn a_cached_source_needs_no_transport() {
		let dir = tempfile::tempdir().unwrap();
		let cache = Cache::new(dir.path());
		let entry = entry_for(b"abc");
		fetch(
			&entry,
			&cache,
			&Fixed(b"abc".to_vec()),
			&mut |_, _| {},
			&AtomicBool::new(false),
		)
		.unwrap();
		assert!(
			fetch(
				&entry,
				&cache,
				&Offline,
				&mut |_, _| {},
				&AtomicBool::new(false)
			)
			.is_ok()
		);
	}

	#[test]
	fn the_wrong_bytes_are_deleted_and_named() {
		let dir = tempfile::tempdir().unwrap();
		let cache = Cache::new(dir.path());
		let mut entry = entry_for(b"abc");
		entry.sha256 = Some(hex::encode(Sha256::digest(b"other")));
		let error = fetch(
			&entry,
			&cache,
			&Fixed(b"abc".to_vec()),
			&mut |_, _| {},
			&AtomicBool::new(false),
		)
		.unwrap_err();
		assert!(matches!(error, FetchError::Mismatch { ref name } if name == "demo"));
		assert_eq!(cache.state(&entry), CacheState::Missing);
	}

	#[test]
	fn a_cancel_keeps_the_part() {
		let dir = tempfile::tempdir().unwrap();
		let cache = Cache::new(dir.path());
		let bytes = vec![1u8; 300_000];
		let entry = entry_for(&bytes);
		let cancel = AtomicBool::new(false);
		let error = fetch(
			&entry,
			&cache,
			&Fixed(bytes),
			&mut |done, _| {
				if done > 0 {
					cancel.store(true, Ordering::Relaxed);
				}
			},
			&cancel,
		)
		.unwrap_err();
		assert!(matches!(error, FetchError::Cancelled));
	}
}
