// The fetcher, the plan, the package and the tar, against a local server.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Fetching, resuming, refusing and packaging. No test leaves the machine.

#[path = "support/server.rs"]
mod server;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use remix_sources::{
	Cache, CacheState, FetchError, HttpTransport, Offline, SourceEntry, fetch, folder_tar, plan,
	write_package_sources,
};
use server::{Content, Route, Server, generated_byte};
use sha2::{Digest, Sha256};

fn sha(bytes: &[u8]) -> String {
	hex::encode(Sha256::digest(bytes))
}

fn entry(id: &str, url: String, bytes: &[u8]) -> SourceEntry {
	SourceEntry {
		id: id.to_string(),
		name: format!("{id} (test)"),
		url: Some(url),
		sha256: Some(sha(bytes)),
		size: Some(bytes.len() as u64),
		licence: "GPL-2.0-or-later".to_string(),
		covers: vec![id.to_string()],
		fetchable: true,
	}
}

fn sample(len: usize) -> Vec<u8> {
	(0..len as u64).map(generated_byte).collect()
}

fn run(entry: &SourceEntry, cache: &Cache, http: bool) -> Result<PathBuf, FetchError> {
	let cancel = AtomicBool::new(false);
	if http {
		fetch(entry, cache, &HttpTransport::new(), &mut |_, _| {}, &cancel)
	} else {
		fetch(entry, cache, &Offline, &mut |_, _| {}, &cancel)
	}
}

#[test]
fn sizes_are_planned_before_anything_is_fetched() {
	let bytes = sample(5000);
	let server = Server::start(vec![Route::bytes("/a.tar", &bytes)]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let source = entry("a", server.url("/a.tar"), &bytes);
	let plan = plan(&[&source], &cache, 8000);
	assert_eq!(
		(plan.total, plan.to_fetch, plan.free_after),
		(5000, 5000, 3000)
	);
	assert_eq!(cache.state(&source), CacheState::Missing);
	assert_eq!(server.accepts(), 0, "planning opens no socket");
}

#[test]
fn a_fetch_lands_in_the_cache_under_its_hash() {
	let bytes = sample(300_000);
	let server = Server::start(vec![Route::bytes("/a.tar", &bytes)]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let source = entry("a", server.url("/a.tar"), &bytes);
	let path = run(&source, &cache, true).unwrap();
	assert_eq!(path, work.path().join("sources").join(sha(&bytes)));
	assert_eq!(fs::read(&path).unwrap(), bytes);
	assert_eq!(cache.state(&source), CacheState::Fetched);
	assert_eq!(server.requests(), [("/a.tar".to_string(), None)]);
}

#[test]
fn a_bad_checksum_is_rejected_and_the_file_deleted() {
	let bytes = sample(4000);
	let server = Server::start(vec![Route::bytes("/a.tar", &bytes)]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let mut source = entry("reactos", server.url("/a.tar"), &bytes);
	source.sha256 = Some(sha(b"not these bytes"));
	let error = run(&source, &cache, true).unwrap_err();
	assert!(
		matches!(&error, FetchError::Mismatch { name } if name == "reactos"),
		"{error}"
	);
	assert_eq!(error.code(), Some("download.mismatch"));
	let left: Vec<_> = fs::read_dir(cache.root()).unwrap().flatten().collect();
	assert!(left.is_empty(), "the file was deleted: {left:?}");
}

#[test]
fn an_interrupted_fetch_resumes_from_the_part_size() {
	let bytes = sample(500_000);
	let mut route = Route::bytes("/a.tar", &bytes);
	route.cut_first_at = Some(200_000);
	let server = Server::start(vec![route]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let source = entry("a", server.url("/a.tar"), &bytes);
	let error = run(&source, &cache, true).unwrap_err();
	assert_eq!(error.code(), Some("download.failed"), "{error}");
	let kept = match cache.state(&source) {
		CacheState::Partial(kept) => kept,
		other => panic!("expected a partial file, got {other:?}"),
	};
	assert!(kept > 0 && kept <= 200_000, "{kept}");
	let path = run(&source, &cache, true).unwrap();
	assert_eq!(fs::read(path).unwrap(), bytes);
	let requests = server.requests();
	assert_eq!(requests.len(), 2);
	assert_eq!(
		requests[1].1.as_deref(),
		Some(format!("bytes={kept}-").as_str())
	);
}

#[test]
fn a_server_without_range_restarts_from_zero() {
	let bytes = sample(100_000);
	let mut route = Route::bytes("/a.tar", &bytes);
	route.ranges = false;
	let server = Server::start(vec![route]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let source = entry("a", server.url("/a.tar"), &bytes);
	fs::create_dir_all(cache.root()).unwrap();
	fs::write(cache.part_path(&source).unwrap(), &bytes[..30_000]).unwrap();
	let path = run(&source, &cache, true).unwrap();
	assert_eq!(fs::read(path).unwrap(), bytes);
	assert_eq!(server.requests()[0].1.as_deref(), Some("bytes=30000-"));
}

#[test]
fn a_finished_part_is_only_checked() {
	let bytes = sample(10_000);
	let server = Server::start(vec![Route::bytes("/a.tar", &bytes)]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let source = entry("a", server.url("/a.tar"), &bytes);
	fs::create_dir_all(cache.root()).unwrap();
	fs::write(cache.part_path(&source).unwrap(), &bytes).unwrap();
	run(&source, &cache, true).unwrap();
	assert_eq!(server.accepts(), 0);
}

#[test]
fn offline_with_a_full_cache_builds_the_package_and_opens_no_socket() {
	let bytes = sample(20_000);
	let server = Server::start(vec![Route::bytes("/a.tar", &bytes)]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let source = entry("reactos", server.url("/a.tar"), &bytes);
	run(&source, &cache, true).unwrap();
	let before = server.accepts();
	assert_eq!(before, 1);
	run(&source, &cache, false).expect("a cached source needs no connection");
	let out = tempfile::tempdir().unwrap();
	let manifest = write_package_sources(&[&source], &cache, None, out.path()).unwrap();
	assert_eq!(manifest.sources[0].sha256, sha(&bytes));
	assert_eq!(server.accepts(), before, "no socket was opened");
}

#[test]
fn offline_with_an_empty_cache_is_refused_and_opens_no_socket() {
	let bytes = sample(2_000);
	let server = Server::start(vec![Route::bytes("/a.tar", &bytes)]);
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	let source = entry("reactos", server.url("/a.tar"), &bytes);
	let error = run(&source, &cache, false).unwrap_err();
	assert_eq!(error.code(), Some("download.refused"));
	let out = tempfile::tempdir().unwrap();
	let error = write_package_sources(&[&source], &cache, None, out.path()).unwrap_err();
	assert_eq!(error.code(), "sources.unfetched");
	assert_eq!(server.accepts(), 0);
}

#[test]
fn the_package_gets_hard_links_stale_files_go_and_the_manifest_is_a_golden() {
	let (a, b) = (sample(3_000), b"gecko source".to_vec());
	let work = tempfile::tempdir().unwrap();
	let cache = Cache::new(work.path());
	fs::create_dir_all(cache.root()).unwrap();
	let mut one = entry(
		"reactos",
		"https://example.invalid/archive/822e.tar".to_string(),
		&a,
	);
	let mut two = entry(
		"wine-gecko",
		"https://example.invalid/wine-mozilla-2.40-src.tar.bz2".to_string(),
		&b,
	);
	one.licence = "GPL-2.0-or-later".to_string();
	two.licence = "MPL-1.1".to_string();
	fs::write(cache.file_path(&one).unwrap(), &a).unwrap();
	fs::write(cache.file_path(&two).unwrap(), &b).unwrap();

	let folder = tempfile::tempdir().unwrap();
	fs::create_dir_all(folder.path().join("files")).unwrap();
	fs::write(folder.path().join("remix.toml"), "title = \"Sunset\"\n").unwrap();
	fs::write(folder.path().join("files/A.TXT"), "a").unwrap();
	let tar = work.path().join("remix-folder.tar");
	folder_tar(folder.path(), &tar).unwrap();
	let mut mine = SourceEntry {
		id: "remix-folder".to_string(),
		name: String::new(),
		url: None,
		sha256: None,
		size: None,
		licence: "as declared in the remix".to_string(),
		covers: vec!["sunset-tools".to_string()],
		fetchable: false,
	};
	mine.name = "Your remix folder".to_string();

	let out = tempfile::tempdir().unwrap();
	fs::create_dir_all(out.path().join("source")).unwrap();
	fs::write(out.path().join("source/stale.tar"), "old").unwrap();
	let manifest =
		write_package_sources(&[&two, &mine, &one], &cache, Some(&tar), out.path()).unwrap();
	let ids: Vec<_> = manifest.sources.iter().map(|s| s.id.as_str()).collect();
	assert_eq!(ids, ["reactos", "remix-folder", "wine-gecko"]);
	assert!(!out.path().join("source/stale.tar").exists());
	let written = fs::read_to_string(out.path().join("source/manifest.json")).unwrap();
	assert_eq!(written, manifest.to_json());
	for item in &manifest.sources {
		let bytes = fs::read(out.path().join("source").join(&item.file)).unwrap();
		assert_eq!(sha(&bytes), item.sha256);
		assert_eq!(bytes.len() as u64, item.size);
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::MetadataExt;
		let linked =
			fs::metadata(out.path().join("source").join(&manifest.sources[0].file)).unwrap();
		assert_eq!(
			linked.ino(),
			fs::metadata(cache.file_path(&one).unwrap()).unwrap().ino()
		);
	}
	golden("manifest", &written);
	// Running it again changes nothing.
	let again =
		write_package_sources(&[&one, &two, &mine], &cache, Some(&tar), out.path()).unwrap();
	assert_eq!(again, manifest);
}

fn golden(name: &str, text: &str) {
	let path = Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("tests/golden")
		.join(format!("{name}.json"));
	if std::env::var_os("RMX_UPDATE_GOLDEN").is_some() {
		fs::write(&path, text).unwrap();
		return;
	}
	let want = fs::read_to_string(&path).unwrap_or_else(|_| {
		panic!(
			"{} is missing; run with RMX_UPDATE_GOLDEN=1",
			path.display()
		)
	});
	assert_eq!(
		text, want,
		"golden {name} differs; RMX_UPDATE_GOLDEN=1 rewrites it"
	);
}

#[cfg(unix)]
fn make_folder(dir: &Path, mode: u32) {
	use std::os::unix::fs::PermissionsExt;
	fs::create_dir_all(dir.join("files/Sunset")).unwrap();
	fs::create_dir_all(dir.join("licences/tools")).unwrap();
	fs::create_dir_all(dir.join(".remix")).unwrap();
	let files = [
		("remix.toml", &b"title = \"Sunset\"\n"[..], 0o644),
		("remix.lock.json", b"{}\n", 0o644),
		("files/Sunset/TOOL.EXE", b"MZ-tool", 0o755),
		("files/Sunset/NOTES.TXT", b"notes", 0o644),
		("licences/tools/LICENSE-MIT", b"MIT text", 0o644),
		(".remix/journal.toml", b"never packed", 0o644),
	];
	for (name, data, perm) in files {
		let path = dir.join(name);
		fs::write(&path, data).unwrap();
		fs::set_permissions(&path, fs::Permissions::from_mode(perm & mode)).unwrap();
	}
}

#[cfg(unix)]
#[test]
fn the_folder_tar_is_byte_identical_across_runs_touches_and_umasks() {
	use nix::sys::stat::{Mode, umask};
	let work = tempfile::tempdir().unwrap();

	let one = work.path().join("one");
	make_folder(&one, 0o777);
	let first = work.path().join("first.tar");
	let second = work.path().join("second.tar");
	let sum = folder_tar(&one, &first).unwrap();
	assert_eq!(folder_tar(&one, &second).unwrap(), sum, "two runs");
	assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());

	// A touch of every file, days apart.
	let later = std::time::SystemTime::now() + std::time::Duration::from_secs(86_400 * 3);
	for name in [
		"remix.toml",
		"remix.lock.json",
		"files/Sunset/TOOL.EXE",
		"files/Sunset/NOTES.TXT",
		"licences/tools/LICENSE-MIT",
	] {
		let file = fs::OpenOptions::new()
			.write(true)
			.open(one.join(name))
			.unwrap();
		file.set_modified(later).unwrap();
	}
	let touched = work.path().join("touched.tar");
	assert_eq!(folder_tar(&one, &touched).unwrap(), sum, "after a touch");

	// A folder made under another umask, with other permission bits besides the execute bit.
	let previous = umask(Mode::from_bits_truncate(0o077));
	let two = work.path().join("two");
	make_folder(&two, 0o700 | 0o755);
	umask(previous);
	let other = work.path().join("other.tar");
	assert_eq!(folder_tar(&two, &other).unwrap(), sum, "another umask");
	assert_eq!(fs::read(&first).unwrap(), fs::read(&other).unwrap());

	let bytes = fs::read(&first).unwrap();
	let mut archive = tar::Archive::new(bytes.as_slice());
	let mut seen = Vec::new();
	for entry in archive.entries().unwrap() {
		let entry = entry.unwrap();
		let header = entry.header();
		assert_eq!(header.as_bytes()[257..263], *b"ustar\0", "ustar format");
		assert_eq!(
			(
				header.mtime().unwrap(),
				header.uid().unwrap(),
				header.gid().unwrap()
			),
			(0, 0, 0)
		);
		assert!(header.username().unwrap().is_none_or(str::is_empty));
		assert!(header.groupname().unwrap().is_none_or(str::is_empty));
		seen.push((
			entry.path().unwrap().to_string_lossy().to_string(),
			header.mode().unwrap(),
		));
	}
	assert_eq!(
		seen,
		[
			("files/Sunset/NOTES.TXT".to_string(), 0o644),
			("files/Sunset/TOOL.EXE".to_string(), 0o755),
			("licences/tools/LICENSE-MIT".to_string(), 0o644),
			("remix.lock.json".to_string(), 0o644),
			("remix.toml".to_string(), 0o644),
		]
	);
}

/// A 1 GB fetch held in under 64 MB resident. Run once with
/// `cargo test --release -p remix-sources --test fetch -- --ignored --nocapture one_gigabyte`.
#[test]
#[ignore = "serves 1 GB from a local server; run by hand"]
fn one_gigabyte_is_fetched_in_under_64_megabytes() {
	const SIZE: u64 = 1 << 30;
	let mut hasher = Sha256::new();
	let mut buffer = vec![0u8; 1 << 20];
	for chunk in 0..(SIZE >> 20) {
		for (i, slot) in buffer.iter_mut().enumerate() {
			*slot = generated_byte((chunk << 20) + i as u64);
		}
		hasher.update(&buffer);
	}
	let sum = hex::encode(hasher.finalize());
	let server = Server::start(vec![Route {
		path: "/big.tar".to_string(),
		content: Content::Generated(SIZE),
		ranges: true,
		cut_first_at: None,
	}]);
	let work = Path::new("/mnt/games/scratch/remix-builder/wp-17/cache");
	let _ = fs::remove_dir_all(work);
	fs::create_dir_all(work).unwrap();
	let cache = Cache::new(work);
	let source = SourceEntry {
		id: "big".to_string(),
		name: "1 GB".to_string(),
		url: Some(server.url("/big.tar")),
		sha256: Some(sum),
		size: Some(SIZE),
		licence: "MIT".to_string(),
		covers: Vec::new(),
		fetchable: true,
	};
	let path = run(&source, &cache, true).unwrap();
	assert_eq!(fs::metadata(&path).unwrap().len(), SIZE);
	let status = fs::read_to_string("/proc/self/status").unwrap();
	let kib: u64 = status
		.lines()
		.find_map(|line| line.strip_prefix("VmHWM:"))
		.and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse().ok())
		.expect("VmHWM");
	println!("VmHWM after a 1 GiB fetch: {kib} kB ({} MiB)", kib / 1024);
	let _ = fs::remove_dir_all(work);
	assert!(kib < 64 * 1024, "{kib} kB is over 64 MB");
}
