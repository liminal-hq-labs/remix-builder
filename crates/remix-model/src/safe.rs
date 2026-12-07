// Refuses the folders remix must never write: the home folder, the repository, the work folder and links into them.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Safe targets (SPEC "Safety"). The rules of `reactos-liminal`'s `safepaths.validate_output`, kept
//! after that engine was retired: canonicalize first, then compare, so a symlink or a relative
//! path cannot hide where a folder really is.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::layout;

/// What the target is checked against.
#[derive(Clone, Debug, Default)]
pub struct SafetyContext {
	/// The home folder.
	pub home: Option<PathBuf>,
	/// The work folder.
	pub work: PathBuf,
	/// The repository the binary runs from, when it runs from one.
	pub repository: Option<PathBuf>,
	/// The base disc images, which no remix folder may hold.
	pub base_isos: Vec<PathBuf>,
}

/// A refusal: the folder and the reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsafe {
	/// The folder as given.
	pub path: PathBuf,
	/// Why it is refused.
	pub reason: String,
}

/// `path` made absolute and with every symlink of its existing part resolved. The part that does
/// not exist yet is appended after lexical normalization.
pub fn resolve(path: &Path) -> PathBuf {
	let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
	let mut normal = PathBuf::new();
	for component in absolute.components() {
		match component {
			Component::ParentDir => {
				normal.pop();
			}
			Component::CurDir => {}
			other => normal.push(other.as_os_str()),
		}
	}
	let mut existing = normal.clone();
	let mut tail = Vec::new();
	loop {
		if let Ok(real) = existing.canonicalize() {
			let mut result = without_verbatim(real);
			for part in tail.iter().rev() {
				result.push(part);
			}
			return result;
		}
		match (
			existing.file_name().map(|name| name.to_os_string()),
			existing.parent(),
		) {
			(Some(name), Some(parent)) => {
				tail.push(name);
				existing = parent.to_path_buf();
			}
			_ => return normal,
		}
	}
}

/// `\\?\C:\dir` as `C:\dir`: Windows' canonical form is the verbatim one, which no one wants to read.
fn without_verbatim(path: PathBuf) -> PathBuf {
	let text = path.to_string_lossy();
	match text.strip_prefix(r"\\?\") {
		Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
		_ => path,
	}
}

fn is_within(path: &Path, root: &Path) -> bool {
	path == root || path.starts_with(root)
}

/// Which file a record is, as (device, inode), and how many names it has. Only Unix gives both
/// from the standard library; elsewhere there is no identity, so hard links to a base disc are
/// not detected (the symlink and path rules still apply).
#[cfg(unix)]
fn identity(meta: &fs::Metadata) -> Option<(u64, u64, u64)> {
	use std::os::unix::fs::MetadataExt;
	Some((meta.dev(), meta.ino(), meta.nlink()))
}

#[cfg(not(unix))]
fn identity(_meta: &fs::Metadata) -> Option<(u64, u64, u64)> {
	None
}

fn same_file(first: &fs::Metadata, second: &fs::Metadata) -> bool {
	matches!((identity(first), identity(second)), (Some(a), Some(b)) if a.0 == b.0 && a.1 == b.1)
}

struct Protected {
	home: Option<PathBuf>,
	work: PathBuf,
	repository: Option<PathBuf>,
	isos: Vec<(PathBuf, Option<fs::Metadata>)>,
}

impl Protected {
	fn new(context: &SafetyContext) -> Self {
		Protected {
			home: context.home.as_deref().map(resolve),
			work: resolve(&context.work),
			repository: context.repository.as_deref().map(resolve),
			isos: context
				.base_isos
				.iter()
				.map(|iso| (resolve(iso), fs::metadata(iso).ok()))
				.collect(),
		}
	}

	/// Why writing in `resolved` is refused, if it is.
	fn refuse(&self, resolved: &Path) -> Option<String> {
		if resolved.parent().is_none() {
			return Some("it is the root of the file system".to_string());
		}
		if self.home.as_deref() == Some(resolved) {
			return Some("it is the home folder itself".to_string());
		}
		if let Some(repository) = &self.repository
			&& (is_within(resolved, repository) || is_within(repository, resolved))
		{
			return Some(format!(
				"it overlaps the repository remix runs from ({})",
				repository.display()
			));
		}
		if is_within(resolved, &self.work) || is_within(&self.work, resolved) {
			return Some(format!(
				"it is, holds or sits inside the work folder ({})",
				self.work.display()
			));
		}
		for (iso, _) in &self.isos {
			if is_within(iso, resolved) || is_within(resolved, iso) {
				return Some(format!("it holds the base disc ({})", iso.display()));
			}
		}
		None
	}
}

/// Checks that `remix` may write in `path` (a remix folder to open, or a folder to make).
pub fn check_target(path: &Path, context: &SafetyContext) -> Result<(), Unsafe> {
	let refuse = |reason: String| Unsafe {
		path: path.to_path_buf(),
		reason,
	};
	let protected = Protected::new(context);
	let resolved = resolve(path);
	if let Some(reason) = protected.refuse(&resolved) {
		return Err(refuse(reason));
	}
	match fs::metadata(&resolved) {
		Ok(meta) if !meta.is_dir() => {
			return Err(refuse("it exists and is not a folder".to_string()));
		}
		Ok(_) => {
			let owned = resolved.join(layout::OWNED).is_file();
			let empty = fs::read_dir(&resolved)
				.map(|mut entries| entries.next().is_none())
				.unwrap_or(false);
			if !owned && !empty {
				return Err(refuse(
					"it has files in it and was not made by remix (no .remix/owned)".to_string(),
				));
			}
			if let Some(reason) = find_alias(&resolved, &protected) {
				return Err(refuse(reason));
			}
		}
		Err(_) => {}
	}
	Ok(())
}

/// A link inside `folder` into a protected place, or a hard link to a base disc.
fn find_alias(folder: &Path, protected: &Protected) -> Option<String> {
	let mut seen: BTreeSet<(u64, u64, PathBuf)> = BTreeSet::new();
	let mut pending = vec![folder.to_path_buf()];
	while let Some(current) = pending.pop() {
		let Ok(entries) = fs::read_dir(&current) else {
			continue;
		};
		for entry in entries.flatten() {
			let path = entry.path();
			let Ok(meta) = fs::symlink_metadata(&path) else {
				continue;
			};
			if meta.file_type().is_symlink() {
				let target = resolve(&path);
				if !is_within(&target, folder)
					&& let Some(reason) = protected.refuse(&target)
				{
					return Some(format!(
						"{} is a link into a place remix never writes ({reason})",
						path.display()
					));
				}
			} else if meta.is_dir() {
				// Without a device and inode, the resolved path stands in, so a loop still ends.
				let key = identity(&meta)
					.map(|(dev, ino, _)| (dev, ino, PathBuf::new()))
					.unwrap_or_else(|| (0, 0, resolve(&path)));
				if seen.insert(key) {
					pending.push(path);
				}
			} else if meta.is_file() && identity(&meta).is_some_and(|id| id.2 > 1) {
				for (iso, iso_meta) in &protected.isos {
					if let Some(iso_meta) = iso_meta
						&& same_file(&meta, iso_meta)
					{
						return Some(format!(
							"{} is a hard link to the base disc {}",
							path.display(),
							iso.display()
						));
					}
				}
			}
		}
	}
	None
}

#[cfg(test)]
mod tests {
	use super::*;
	#[cfg(unix)]
	use std::os::unix::fs::symlink;

	struct Setup {
		_dir: tempfile::TempDir,
		root: PathBuf,
		context: SafetyContext,
	}

	fn setup() -> Setup {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path().canonicalize().unwrap();
		let work = root.join("work");
		fs::create_dir_all(work.join("kits")).unwrap();
		let repository = root.join("repo");
		fs::create_dir_all(repository.join("docs")).unwrap();
		let home = root.join("home");
		fs::create_dir_all(&home).unwrap();
		let iso = root.join("discs").join("base.iso");
		fs::create_dir_all(iso.parent().unwrap()).unwrap();
		fs::write(&iso, b"iso").unwrap();
		let context = SafetyContext {
			home: Some(home),
			work,
			repository: Some(repository),
			base_isos: vec![iso],
		};
		Setup {
			_dir: dir,
			root,
			context,
		}
	}

	fn reason(path: &Path, context: &SafetyContext) -> String {
		check_target(path, context).unwrap_err().reason
	}

	#[test]
	fn a_new_or_empty_folder_is_fine() {
		let s = setup();
		assert!(check_target(&s.root.join("mine"), &s.context).is_ok());
		fs::create_dir(s.root.join("empty")).unwrap();
		assert!(check_target(&s.root.join("empty"), &s.context).is_ok());
	}

	#[test]
	fn the_root_and_the_home_folder_are_refused() {
		let s = setup();
		assert!(reason(Path::new("/"), &s.context).contains("root"));
		assert!(reason(s.context.home.as_ref().unwrap(), &s.context).contains("home folder"));
		assert!(check_target(&s.context.home.as_ref().unwrap().join("remix"), &s.context).is_ok());
	}

	#[test]
	fn the_repository_is_refused_inside_and_out() {
		let s = setup();
		let repository = s.context.repository.clone().unwrap();
		assert!(reason(&repository, &s.context).contains("repository"));
		assert!(reason(&repository.join("docs"), &s.context).contains("repository"));
		assert!(reason(&s.root, &s.context).contains("repository"));
	}

	#[test]
	fn the_work_folder_and_any_folder_holding_it_are_refused() {
		let s = setup();
		let work = s.context.work.clone();
		assert!(reason(&work, &s.context).contains("work folder"));
		assert!(reason(&work.join("kits"), &s.context).contains("work folder"));
		let mut context = s.context.clone();
		context.repository = None;
		assert!(reason(&s.root, &context).contains("work folder"));
	}

	#[test]
	fn a_folder_holding_the_base_disc_is_refused() {
		let s = setup();
		let discs = s.root.join("discs");
		assert!(reason(&discs, &s.context).contains("base disc"));
		let mut context = s.context.clone();
		context.repository = None;
		assert!(reason(&s.context.base_isos[0], &context).contains("base disc"));
	}

	#[test]
	fn an_unrelated_folder_with_files_is_refused_and_kept() {
		let s = setup();
		let precious = s.root.join("documents");
		fs::create_dir(&precious).unwrap();
		fs::write(precious.join("notes.txt"), "keep me").unwrap();
		assert!(reason(&precious, &s.context).contains(".remix/owned"));
		assert_eq!(
			fs::read_to_string(precious.join("notes.txt")).unwrap(),
			"keep me"
		);
	}

	#[test]
	fn a_marked_folder_is_fine() {
		let s = setup();
		let mine = s.root.join("mine");
		fs::create_dir_all(mine.join(".remix")).unwrap();
		fs::write(mine.join(".remix/owned"), "").unwrap();
		fs::write(mine.join("remix.toml"), "").unwrap();
		assert!(check_target(&mine, &s.context).is_ok());
	}

	#[test]
	fn a_file_is_not_a_folder() {
		let s = setup();
		let file = s.root.join("file");
		fs::write(&file, "x").unwrap();
		assert!(reason(&file, &s.context).contains("not a folder"));
	}

	// Links and inode identity are Unix-only here; Windows links need privileges the standard library cannot assume.
	#[cfg(unix)]
	#[test]
	fn a_symlink_to_a_protected_folder_is_the_protected_folder() {
		let s = setup();
		let link = s.root.join("link");
		symlink(&s.context.work, &link).unwrap();
		assert!(reason(&link, &s.context).contains("work folder"));
		let sub = s.root.join("sub");
		symlink(s.context.home.as_ref().unwrap(), &sub).unwrap();
		assert!(reason(&sub, &s.context).contains("home folder"));
	}

	// Links and inode identity are Unix-only here; Windows links need privileges the standard library cannot assume.
	#[cfg(unix)]
	#[test]
	fn a_symlink_inside_the_folder_into_a_protected_place_is_refused() {
		let s = setup();
		let mine = s.root.join("mine");
		fs::create_dir_all(mine.join(".remix")).unwrap();
		fs::write(mine.join(".remix/owned"), "").unwrap();
		symlink(s.context.work.join("kits"), mine.join("kits")).unwrap();
		assert!(reason(&mine, &s.context).contains("link into a place"));
	}

	// Links and inode identity are Unix-only here; Windows links need privileges the standard library cannot assume.
	#[cfg(unix)]
	#[test]
	fn a_hard_link_to_the_base_disc_inside_the_folder_is_refused() {
		let s = setup();
		let mine = s.root.join("mine");
		fs::create_dir_all(mine.join(".remix")).unwrap();
		fs::write(mine.join(".remix/owned"), "").unwrap();
		fs::hard_link(&s.context.base_isos[0], mine.join("copy.iso")).unwrap();
		assert!(reason(&mine, &s.context).contains("hard link"));
	}

	#[test]
	fn dot_dot_cannot_hide_a_protected_folder() {
		let s = setup();
		let sneaky = s.root.join("mine").join("..").join("home");
		assert!(reason(&sneaky, &s.context).contains("home folder"));
	}

	#[test]
	fn a_verbatim_drive_path_is_shown_plainly_and_other_paths_are_left_alone() {
		assert_eq!(
			without_verbatim(PathBuf::from(r"\\?\C:\Users\me")),
			PathBuf::from(r"C:\Users\me")
		);
		let share = PathBuf::from(r"\\?\UNC\host\share");
		assert_eq!(without_verbatim(share.clone()), share);
		let plain = PathBuf::from("/a/b");
		assert_eq!(without_verbatim(plain.clone()), plain);
	}

	#[test]
	fn resolve_keeps_the_part_that_does_not_exist() {
		let s = setup();
		let resolved = resolve(&s.root.join("a").join("b"));
		assert_eq!(resolved, s.root.join("a").join("b"));
	}
}
