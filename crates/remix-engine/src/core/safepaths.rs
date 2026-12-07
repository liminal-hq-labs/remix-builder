// Safe outputs: check every input and output path before anything is written, build into a fresh sibling staging folder, and
// promote it only when every step has finished.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Ownership: a folder is owned when it is empty or holds the marker file `.remix-owned`. A file is
//! owned when it has a sidecar `NAME.remix-owned` beside it. Replacing anything else needs
//! `overwrite`, which still refuses the protected paths (the repository, the work folder, and every
//! ancestor of them).
//!
//! Promotion: a lock file `.NAME.remix-lock` (holding the pid) in the output's parent stops two runs
//! from writing one output. A file is promoted with one atomic rename. A folder is promoted in two
//! renames (the old one to `.NAME.remix-previous`, then the staging folder to `NAME`), and the recovery
//! rule, applied under the lock at the start of the next run, makes an interruption between them
//! harmless: when `.NAME.remix-previous` exists and `NAME` does not, the previous output is moved
//! back; when both exist the promotion finished and the leftover is removed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::errors::EngineError;
use super::log::log;
use super::work::{default_work, expanduser, resolve};
use crate::host::locks::{ProcTable, SystemProcs};

/// The marker that says a folder is the engine's to replace.
pub const MARKER: &str = ".remix-owned";

/// What an output is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	/// A folder.
	Dir,
	/// A file.
	File,
}

/// The paths no output may overlap.
#[derive(Debug, Clone)]
pub struct Policy {
	/// The repository the engine runs from, or the engine's own file when it is not in a checkout.
	pub repo: PathBuf,
	/// The default work folder, protected whatever `--work` says.
	pub default_work: PathBuf,
}

impl Policy {
	/// The policy of this process: the checkout the binary sits in (found by walking up to a `.git`), else the binary itself.
	pub fn process() -> Self {
		let exe = std::env::current_exe()
			.map(|path| resolve(&path))
			.unwrap_or_default();
		let repo = exe
			.ancestors()
			.skip(1)
			.find(|folder| folder.join(".git").exists())
			.map_or_else(|| exe.clone(), Path::to_path_buf);
		Self {
			repo,
			default_work: default_work(),
		}
	}
}

fn unsafe_path(message: String) -> EngineError {
	EngineError::new("folder.unsafe", message)
}

fn io_failure(path: &Path, error: &io::Error) -> EngineError {
	unsafe_path(format!("{}: {error}", path.display()))
}

fn is_within(path: &Path, root: &Path) -> bool {
	path.starts_with(root)
}

/// Whether two paths are one file: the same device and inode on Unix, the same resolved path elsewhere.
pub fn same_file(first: &Path, second: &Path) -> bool {
	#[cfg(unix)]
	{
		use std::os::unix::fs::MetadataExt;
		match (fs::metadata(first), fs::metadata(second)) {
			(Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
			_ => false,
		}
	}
	#[cfg(not(unix))]
	{
		matches!((fs::canonicalize(first), fs::canonicalize(second)), (Ok(a), Ok(b)) if a == b)
	}
}

fn link_count(meta: &fs::Metadata) -> u64 {
	#[cfg(unix)]
	{
		use std::os::unix::fs::MetadataExt;
		meta.nlink()
	}
	#[cfg(not(unix))]
	{
		let _ = meta;
		1
	}
}

/// Whether a folder is the engine's: empty or holding the marker.
pub fn is_owned_directory(path: &Path) -> bool {
	path.is_dir()
		&& (path.join(MARKER).is_file()
			|| fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none()))
}

fn sidecar(path: &Path) -> PathBuf {
	let mut name = path.file_name().unwrap_or_default().to_os_string();
	name.push(MARKER);
	path.with_file_name(name)
}

/// Whether a file is the engine's: it has its sidecar beside it.
pub fn is_owned_file(path: &Path) -> bool {
	path.is_file() && sidecar(path).is_file()
}

/// The first file under `folder` that is a link to `source`. Links to folders are not followed.
fn first_link_to(folder: &Path, source: &Path) -> Option<PathBuf> {
	for entry in fs::read_dir(folder).ok()?.flatten() {
		let path = entry.path();
		let Ok(kind) = entry.file_type() else {
			continue;
		};
		if kind.is_dir() {
			if let Some(found) = first_link_to(&path, source) {
				return Some(found);
			}
		} else if !(kind.is_symlink() && path.is_dir()) && same_file(&path, source) {
			return Some(path);
		}
	}
	None
}

/// Checks an output against its inputs and the protected paths before anything is written. Returns the resolved output
/// path, which is the one to write.
pub fn validate_output(
	policy: &Policy,
	out: &Path,
	inputs: &[PathBuf],
	work: &Path,
	kind: Kind,
	overwrite: bool,
) -> Result<PathBuf, EngineError> {
	let resolved = resolve(&expanduser(out));
	let repo = &policy.repo;
	if is_within(&resolved, repo) || is_within(repo, &resolved) {
		return Err(unsafe_path(format!(
			"the output {} overlaps the protected path {}",
			resolved.display(),
			repo.display()
		)));
	}
	for root in [resolve(work), resolve(&policy.default_work)] {
		if is_within(&root, &resolved) || is_within(&resolved, &root) {
			return Err(unsafe_path(format!(
				"the output {} is, or holds, or sits in the work folder {}",
				resolved.display(),
				root.display()
			)));
		}
	}
	for source in inputs {
		let resolved_source = resolve(&expanduser(source));
		if resolved == resolved_source {
			return Err(unsafe_path(format!(
				"the output and the input are the same path: {}",
				resolved.display()
			)));
		}
		if is_within(&resolved_source, &resolved) || is_within(&resolved, &resolved_source) {
			return Err(unsafe_path(format!(
				"the output {} and the input {} overlap",
				resolved.display(),
				resolved_source.display()
			)));
		}
		if resolved.exists() && same_file(&resolved, &resolved_source) {
			return Err(unsafe_path(format!(
				"the output {} is a link to the input {}",
				resolved.display(),
				resolved_source.display()
			)));
		}
	}
	match kind {
		Kind::File => {
			if resolved.is_dir() {
				return Err(unsafe_path(format!(
					"the output {} is a directory, not a file",
					resolved.display()
				)));
			}
			if resolved.exists() {
				let meta =
					fs::metadata(&resolved).map_err(|error| io_failure(&resolved, &error))?;
				if link_count(&meta) > 1 && inputs.iter().any(|other| same_file(&resolved, other)) {
					return Err(unsafe_path(format!(
						"the output {} is a hard link to an input",
						resolved.display()
					)));
				}
				if !meta.is_file() {
					return Err(unsafe_path(format!(
						"the output {} is not a regular file",
						resolved.display()
					)));
				}
				if !is_owned_file(&resolved) && !overwrite {
					return Err(unsafe_path(format!(
						"{} exists and was not made by remix-engine (no `{}` beside it); pass --overwrite to replace it",
						resolved.display(),
						sidecar(&resolved)
							.file_name()
							.unwrap_or_default()
							.to_string_lossy()
					)));
				}
			}
		}
		Kind::Dir => {
			if resolved.exists() && !resolved.is_dir() {
				return Err(unsafe_path(format!(
					"the output {} exists and is not a directory",
					resolved.display()
				)));
			}
			if resolved.is_dir() {
				for source in inputs {
					if let Some(found) = first_link_to(&resolved, source) {
						return Err(unsafe_path(format!(
							"{} inside the output is a link to the input {}",
							found.display(),
							source.display()
						)));
					}
				}
				if !is_owned_directory(&resolved) && !overwrite {
					return Err(unsafe_path(format!(
						"{} exists and is not owned by remix-engine (no `{MARKER}` and not empty); pass --overwrite to replace it",
						resolved.display()
					)));
				}
			}
		}
	}
	Ok(resolved)
}

/// Renames a path; a test passes one that fails.
pub type Renamer = Box<dyn Fn(&Path, &Path) -> io::Result<()> + Send + Sync>;

/// Holds the lock, recovers an interrupted promotion, and gives a fresh staging path beside the output.
///
/// `path()` is the staging folder (a folder output) or the file to write inside one (a file output). Call
/// `promote()` once every step has finished. When the value is dropped without promoting, the staging
/// folder is kept for diagnosis and the previous output is left as it was.
pub struct StagedOutput {
	out: PathBuf,
	kind: Kind,
	lock: PathBuf,
	previous: PathBuf,
	stage: PathBuf,
	path: PathBuf,
	locked: bool,
	promoted: bool,
	rename: Renamer,
}

impl StagedOutput {
	/// Takes the lock and makes the staging folder, with the real process table and `rename`.
	pub fn begin(out: &Path, kind: Kind) -> Result<Self, EngineError> {
		Self::begin_with(
			out,
			kind,
			&SystemProcs,
			Box::new(|from, to| fs::rename(from, to)),
		)
	}

	/// [`begin`](Self::begin) with a process table and a renamer to inject.
	pub fn begin_with(
		out: &Path,
		kind: Kind,
		procs: &dyn ProcTable,
		rename: Renamer,
	) -> Result<Self, EngineError> {
		let name = out
			.file_name()
			.unwrap_or_default()
			.to_string_lossy()
			.into_owned();
		let parent = out
			.parent()
			.filter(|parent| !parent.as_os_str().is_empty())
			.unwrap_or(Path::new("."));
		let mut staged = Self {
			out: out.to_path_buf(),
			kind,
			lock: parent.join(format!(".{name}.remix-lock")),
			previous: parent.join(format!(".{name}.remix-previous")),
			stage: PathBuf::new(),
			path: PathBuf::new(),
			locked: false,
			promoted: false,
			rename,
		};
		fs::create_dir_all(parent).map_err(|error| io_failure(parent, &error))?;
		staged.acquire(procs)?;
		staged.recover()?;
		let stage = tempfile::Builder::new()
			.prefix(&format!(".{name}.remix-stage-"))
			.tempdir_in(parent)
			.map_err(|error| io_failure(parent, &error))?
			.keep();
		staged.path = if kind == Kind::Dir {
			stage.clone()
		} else {
			stage.join(&name)
		};
		staged.stage = stage;
		Ok(staged)
	}

	/// The folder to build in, or for a file output the file to write.
	pub fn path(&self) -> &Path {
		&self.path
	}

	/// The staging folder. A file output's sidecar goes here.
	pub fn stage(&self) -> &Path {
		&self.stage
	}

	fn acquire(&mut self, procs: &dyn ProcTable) -> Result<(), EngineError> {
		for _ in 0..2 {
			match fs::OpenOptions::new()
				.write(true)
				.create_new(true)
				.open(&self.lock)
			{
				Ok(mut file) => {
					io::Write::write_all(&mut file, std::process::id().to_string().as_bytes())
						.map_err(|error| io_failure(&self.lock, &error))?;
					self.locked = true;
					return Ok(());
				}
				Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
					let live = fs::read_to_string(&self.lock)
						.ok()
						.and_then(|text| text.trim().parse::<u32>().ok())
						.is_some_and(|pid| procs.is_alive(pid));
					if live {
						return Err(unsafe_path(format!(
							"another run is writing {} (lock {}); remove the lock if it is not",
							self.out.display(),
							self.lock.display()
						)));
					}
					// The run that took it is gone.
					let _ = fs::remove_file(&self.lock);
				}
				Err(error) => return Err(io_failure(&self.lock, &error)),
			}
		}
		Err(unsafe_path(format!(
			"cannot take the lock {}",
			self.lock.display()
		)))
	}

	fn recover(&self) -> Result<(), EngineError> {
		if !self.previous.exists() {
			return Ok(());
		}
		if self.out.exists() {
			// The promotion finished; only the old copy was left.
			let _ = fs::remove_dir_all(&self.previous);
		} else {
			(self.rename)(&self.previous, &self.out)
				.map_err(|error| io_failure(&self.previous, &error))?;
			log(
				"safe",
				&format!(
					"restored the previous output {} after an interrupted promotion",
					self.out.display()
				),
			);
		}
		Ok(())
	}

	/// Replaces the output with what was staged.
	pub fn promote(&mut self) -> Result<(), EngineError> {
		let result = match self.kind {
			Kind::File => self.promote_file(),
			Kind::Dir => self.promote_dir(),
		};
		result.map_err(|error| io_failure(&self.out, &error))?;
		self.promoted = true;
		Ok(())
	}

	/// Replaces the file, then carries the sidecar from the staging folder, so it always describes the file beside it.
	fn promote_file(&self) -> io::Result<()> {
		fs::rename(&self.path, &self.out)?;
		let mut rest: Vec<PathBuf> = fs::read_dir(&self.stage)?
			.map(|entry| entry.map(|entry| entry.path()))
			.collect::<io::Result<_>>()?;
		rest.sort();
		for path in rest {
			fs::rename(
				&path,
				self.out
					.with_file_name(path.file_name().unwrap_or_default()),
			)?;
		}
		fs::remove_dir(&self.stage)
	}

	fn promote_dir(&self) -> io::Result<()> {
		let had_previous = self.out.exists();
		if had_previous {
			(self.rename)(&self.out, &self.previous)?;
		}
		if let Err(error) = (self.rename)(&self.stage, &self.out) {
			if had_previous {
				(self.rename)(&self.previous, &self.out)?;
			}
			return Err(error);
		}
		if had_previous {
			let _ = fs::remove_dir_all(&self.previous);
		}
		Ok(())
	}
}

impl Drop for StagedOutput {
	fn drop(&mut self) {
		if !self.promoted && self.stage.exists() {
			log(
				"safe",
				&format!(
					"the run failed; {} is unchanged and the partial work is kept in {} for diagnosis",
					self.out.display(),
					self.stage.display()
				),
			);
		}
		if self.locked {
			let _ = fs::remove_file(&self.lock);
		}
	}
}

/// Writes the sidecar that lets the next run replace `final_path` into its staging folder, so promotion carries it with the file.
pub fn mark_owned_file(final_path: &Path, staging: &Path) -> io::Result<()> {
	let name = sidecar(final_path);
	fs::write(
		staging.join(name.file_name().unwrap_or_default()),
		"written by remix-engine\n",
	)
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;

	struct Procs(Vec<u32>);

	impl ProcTable for Procs {
		fn started_at(&self, _: u32) -> Option<f64> {
			None
		}
		fn is_alive(&self, pid: u32) -> bool {
			self.0.contains(&pid)
		}
	}

	struct Setup {
		_folder: tempfile::TempDir,
		root: PathBuf,
		work: PathBuf,
		policy: Policy,
	}

	fn setup() -> Setup {
		let folder = tempfile::tempdir().unwrap();
		let root = resolve(folder.path());
		let work = root.join("work");
		fs::create_dir_all(&work).unwrap();
		let policy = Policy {
			repo: root.join("repo-elsewhere"),
			default_work: root.join("default-work"),
		};
		Setup {
			_folder: folder,
			root,
			work,
			policy,
		}
	}

	fn tree(folder: &Path) -> BTreeMap<String, Vec<u8>> {
		let mut found = BTreeMap::new();
		let mut stack = vec![folder.to_path_buf()];
		while let Some(current) = stack.pop() {
			for entry in fs::read_dir(&current).unwrap() {
				let path = entry.unwrap().path();
				if path.is_dir() {
					stack.push(path);
				} else {
					found.insert(
						path.strip_prefix(folder)
							.unwrap()
							.to_string_lossy()
							.replace('\\', "/"),
						fs::read(&path).unwrap(),
					);
				}
			}
		}
		found
	}

	fn begin(out: &Path, kind: Kind) -> Result<StagedOutput, EngineError> {
		StagedOutput::begin_with(
			out,
			kind,
			&Procs(vec![std::process::id()]),
			Box::new(|from, to| fs::rename(from, to)),
		)
	}

	fn check(
		s: &Setup,
		out: &Path,
		inputs: &[PathBuf],
		kind: Kind,
		overwrite: bool,
	) -> Result<PathBuf, EngineError> {
		validate_output(&s.policy, out, inputs, &s.work, kind, overwrite)
	}

	#[test]
	fn the_same_path_is_refused() {
		let s = setup();
		let source = s.root.join("in.iso");
		fs::write(&source, b"x").unwrap();
		let refused = check(
			&s,
			&source,
			std::slice::from_ref(&source),
			Kind::File,
			false,
		)
		.unwrap_err();
		assert_eq!(refused.code, "folder.unsafe");
		assert!(refused.message.contains("same path"), "{}", refused.message);
	}

	#[test]
	fn an_output_that_holds_the_input_or_sits_inside_it_is_refused() {
		let s = setup();
		let holder = s.root.join("holder");
		let source = holder.join("in");
		fs::create_dir_all(&source).unwrap();
		for out in [holder.clone(), source.join("out")] {
			let refused =
				check(&s, &out, std::slice::from_ref(&source), Kind::Dir, false).unwrap_err();
			assert!(refused.message.contains("overlap"), "{}", refused.message);
		}
	}

	#[test]
	fn the_work_folder_and_the_repository_are_protected() {
		let s = setup();
		for out in [
			s.work.clone(),
			s.work.join("stage/out"),
			s.policy.default_work.join("x"),
		] {
			let refused = check(&s, &out, &[], Kind::Dir, false).unwrap_err();
			assert!(
				refused.message.contains("work folder"),
				"{}",
				refused.message
			);
		}
		let refused = check(&s, &s.policy.repo.join("out"), &[], Kind::Dir, false).unwrap_err();
		assert!(
			refused.message.contains("protected path"),
			"{}",
			refused.message
		);
	}

	#[test]
	fn an_unrelated_existing_folder_is_refused_and_kept_until_overwrite() {
		let s = setup();
		let out = s.root.join("out");
		fs::create_dir(&out).unwrap();
		fs::write(out.join("mine.txt"), "keep").unwrap();
		let refused = check(&s, &out, &[], Kind::Dir, false).unwrap_err();
		assert!(
			refused.message.contains("--overwrite"),
			"{}",
			refused.message
		);
		assert_eq!(fs::read_to_string(out.join("mine.txt")).unwrap(), "keep");
		assert_eq!(check(&s, &out, &[], Kind::Dir, true).unwrap(), out);
		fs::write(out.join(MARKER), "").unwrap();
		assert_eq!(check(&s, &out, &[], Kind::Dir, false).unwrap(), out);
	}

	#[test]
	fn an_unowned_file_needs_overwrite_and_an_owned_one_does_not() {
		let s = setup();
		let out = s.root.join("remix.iso");
		fs::write(&out, b"old").unwrap();
		let refused = check(&s, &out, &[], Kind::File, false).unwrap_err();
		assert!(
			refused.message.contains("not made by remix-engine"),
			"{}",
			refused.message
		);
		mark_owned_file(&out, &s.root).unwrap();
		assert_eq!(check(&s, &out, &[], Kind::File, false).unwrap(), out);
	}

	#[cfg(unix)]
	#[test]
	fn a_symlink_or_hard_link_to_the_input_is_the_same_file() {
		let s = setup();
		let source = s.root.join("in.iso");
		fs::write(&source, b"x").unwrap();
		std::os::unix::fs::symlink(&source, s.root.join("soft.iso")).unwrap();
		// A link resolves to its target, so it is the same path.
		let refused = check(
			&s,
			&s.root.join("soft.iso"),
			std::slice::from_ref(&source),
			Kind::File,
			false,
		)
		.unwrap_err();
		assert!(refused.message.contains("same path"), "{}", refused.message);
		fs::hard_link(&source, s.root.join("hard.iso")).unwrap();
		let refused = check(
			&s,
			&s.root.join("hard.iso"),
			std::slice::from_ref(&source),
			Kind::File,
			false,
		)
		.unwrap_err();
		assert!(
			refused.message.contains("link to the input"),
			"{}",
			refused.message
		);
		let out = s.root.join("out");
		fs::create_dir(&out).unwrap();
		fs::hard_link(&source, out.join("copy.iso")).unwrap();
		let refused = check(&s, &out, &[source], Kind::Dir, true).unwrap_err();
		assert!(
			refused.message.contains("inside the output is a link"),
			"{}",
			refused.message
		);
	}

	#[test]
	fn promotion_replaces_the_output_and_keeps_the_old_one_when_the_run_fails() {
		let s = setup();
		let out = s.root.join("out");
		fs::create_dir(&out).unwrap();
		fs::write(out.join("old.txt"), "old").unwrap();
		{
			let staged = begin(&out, Kind::Dir).unwrap();
			fs::write(staged.path().join("new.txt"), "new").unwrap();
			// The run fails here: no promote.
		}
		assert_eq!(
			tree(&out),
			BTreeMap::from([("old.txt".to_string(), b"old".to_vec())])
		);
		let kept = fs::read_dir(&s.root)
			.unwrap()
			.filter(|entry| {
				entry
					.as_ref()
					.unwrap()
					.file_name()
					.to_string_lossy()
					.contains(".remix-stage-")
			})
			.count();
		assert_eq!(kept, 1);
		let mut staged = begin(&out, Kind::Dir).unwrap();
		fs::write(staged.path().join("new.txt"), "new").unwrap();
		staged.promote().unwrap();
		drop(staged);
		assert_eq!(
			tree(&out),
			BTreeMap::from([("new.txt".to_string(), b"new".to_vec())])
		);
		assert!(!s.root.join(".out.remix-previous").exists());
		assert!(!s.root.join(".out.remix-lock").exists());
	}

	#[test]
	fn a_file_is_promoted_with_its_sidecar() {
		let s = setup();
		let out = s.root.join("remix.iso");
		let mut staged = begin(&out, Kind::File).unwrap();
		fs::write(staged.path(), b"iso").unwrap();
		mark_owned_file(&out, staged.stage()).unwrap();
		staged.promote().unwrap();
		drop(staged);
		assert_eq!(fs::read(&out).unwrap(), b"iso");
		assert!(s.root.join(format!("remix.iso{MARKER}")).is_file());
	}

	#[test]
	fn an_interrupted_promotion_is_rolled_back_at_once() {
		let s = setup();
		let out = s.root.join("out");
		fs::create_dir(&out).unwrap();
		fs::write(out.join("old.txt"), "old").unwrap();
		let second_fails: Renamer = Box::new(|from, to| {
			if from
				.file_name()
				.unwrap()
				.to_string_lossy()
				.contains(".remix-stage-")
			{
				Err(io::Error::other("interrupted"))
			} else {
				fs::rename(from, to)
			}
		});
		let mut staged =
			StagedOutput::begin_with(&out, Kind::Dir, &Procs(vec![]), second_fails).unwrap();
		let error = staged.promote().unwrap_err();
		assert!(error.message.contains("interrupted"), "{}", error.message);
		drop(staged);
		assert_eq!(
			tree(&out),
			BTreeMap::from([("old.txt".to_string(), b"old".to_vec())])
		);
	}

	#[test]
	fn a_crash_between_the_two_renames_is_recovered_by_the_next_run() {
		let s = setup();
		let out = s.root.join("out");
		let previous = s.root.join(".out.remix-previous");
		fs::create_dir(&out).unwrap();
		fs::write(out.join("old.txt"), "old").unwrap();
		fs::rename(&out, &previous).unwrap();
		drop(begin(&out, Kind::Dir).unwrap());
		assert_eq!(
			tree(&out),
			BTreeMap::from([("old.txt".to_string(), b"old".to_vec())])
		);
		assert!(!previous.exists());
		// A finished promotion whose cleanup was interrupted.
		fs::create_dir(&previous).unwrap();
		fs::write(previous.join("stale.txt"), "stale").unwrap();
		drop(begin(&out, Kind::Dir).unwrap());
		assert_eq!(
			tree(&out),
			BTreeMap::from([("old.txt".to_string(), b"old".to_vec())])
		);
		assert!(!previous.exists());
	}

	#[test]
	fn a_live_lock_stops_a_second_run_and_a_stale_one_is_taken_over() {
		let s = setup();
		let out = s.root.join("out");
		let lock = s.root.join(".out.remix-lock");
		fs::write(&lock, std::process::id().to_string()).unwrap();
		let refused = begin(&out, Kind::Dir).err().unwrap();
		assert!(
			refused.message.contains("another run"),
			"{}",
			refused.message
		);
		fs::write(&lock, "999999999").unwrap();
		let mut staged = begin(&out, Kind::Dir).unwrap();
		assert_eq!(
			fs::read_to_string(&lock).unwrap(),
			std::process::id().to_string()
		);
		staged.promote().unwrap();
		drop(staged);
		assert!(out.is_dir() && !lock.exists());
	}
}
