// The work folder: where the engine keeps downloads, extractions, staging and locks, always outside any git checkout.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The work folder (`--work`, `REMIX_WORK`, then the host's cache folder) and the path helpers behind it.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Component, Path, PathBuf};

use super::errors::EngineError;

/// The folders a work folder holds.
pub const SUBFOLDERS: [&str; 7] = ["dl", "kits", "extract", "stage", "vm", "locks", "sources"];

/// The user's home folder: `$HOME`, and on Windows `%USERPROFILE%` when that is unset.
pub fn home_dir() -> Option<PathBuf> {
	let home = std::env::var_os("HOME").filter(|value| !value.is_empty());
	#[cfg(windows)]
	let home = home.or_else(|| std::env::var_os("USERPROFILE").filter(|value| !value.is_empty()));
	home.map(PathBuf::from)
}

/// The work folder when nothing names one: `~/.cache/remix-builder`, and on Windows `%LOCALAPPDATA%\remix-builder`.
pub fn default_work() -> PathBuf {
	#[cfg(windows)]
	if let Some(base) = std::env::var_os("LOCALAPPDATA").filter(|value| !value.is_empty()) {
		return PathBuf::from(base).join("remix-builder");
	}
	home_dir().unwrap_or_default().join(".cache/remix-builder")
}

/// `~` and `~/…` expanded to the home folder, as Python's `expanduser`.
pub fn expanduser(path: &Path) -> PathBuf {
	let mut components = path.components();
	match (components.next(), home_dir()) {
		(Some(Component::Normal(first)), Some(home)) if first == OsStr::new("~") => {
			home.join(components.as_path())
		}
		_ => path.to_path_buf(),
	}
}

/// An absolute path with `.` and `..` folded away and the links of its existing part followed, as Python's
/// non-strict `Path.resolve`. A path that does not exist yet keeps its tail.
pub fn resolve(path: &Path) -> PathBuf {
	let absolute = if path.is_absolute() {
		path.to_path_buf()
	} else {
		std::env::current_dir().unwrap_or_default().join(path)
	};
	let mut resolved = PathBuf::new();
	for component in absolute.components() {
		match component {
			Component::Prefix(_) | Component::RootDir => resolved.push(component.as_os_str()),
			Component::CurDir => {}
			Component::ParentDir => {
				resolved.pop();
			}
			Component::Normal(name) => {
				resolved.push(name);
				// Windows links need a privilege to make and `canonicalize` there writes `\\?\` paths, so only Unix follows them.
				#[cfg(unix)]
				if resolved
					.symlink_metadata()
					.is_ok_and(|meta| meta.file_type().is_symlink())
					&& let Ok(target) = resolved.canonicalize()
				{
					resolved = target;
				}
			}
		}
	}
	resolved
}

/// The git checkout or remix folder that holds `work`, if any.
fn inside_protected(work: &Path) -> Option<PathBuf> {
	work.ancestors()
		.find(|folder| folder.join(".git").exists() || folder.join(".remix").join("owned").exists())
		.map(Path::to_path_buf)
}

/// The work folder: `arg`, else `env_work` (`$REMIX_WORK`), else the host's default. An empty value counts as not given.
/// Refused inside a git checkout or a remix folder.
pub fn resolve_work(
	arg: Option<&OsStr>,
	env_work: Option<OsString>,
) -> Result<PathBuf, EngineError> {
	let raw = arg
		.filter(|value| !value.is_empty())
		.map(PathBuf::from)
		.or_else(|| {
			env_work
				.filter(|value| !value.is_empty())
				.map(PathBuf::from)
		})
		.unwrap_or_else(default_work);
	let work = resolve(&expanduser(&raw));
	match inside_protected(&work) {
		Some(holder) => Err(EngineError::new(
			"folder.unsafe",
			format!(
				"the work folder must be outside any git checkout or remix folder ({}): {}",
				holder.display(),
				work.display()
			),
		)),
		None => Ok(work),
	}
}

/// [`resolve_work`] with `REMIX_WORK` read from the process environment.
pub fn resolve_work_from_environment(arg: Option<&OsStr>) -> Result<PathBuf, EngineError> {
	resolve_work(arg, std::env::var_os("REMIX_WORK"))
}

/// Creates and returns a subfolder of the work folder.
pub fn ensure(work: &Path, parts: &[&str]) -> io::Result<PathBuf> {
	let folder = parts
		.iter()
		.fold(work.to_path_buf(), |folder, part| folder.join(part));
	std::fs::create_dir_all(&folder)?;
	Ok(folder)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn ensure_makes_the_subfolder() {
		let folder = tempfile::tempdir().unwrap();
		let made = ensure(folder.path(), &["extract", "abc"]).unwrap();
		assert_eq!(made, folder.path().join("extract").join("abc"));
		assert!(made.is_dir());
		assert!(SUBFOLDERS.contains(&"locks"));
	}

	#[test]
	fn the_work_folder_comes_from_the_option_then_the_environment_then_the_default() {
		let folder = tempfile::tempdir().unwrap();
		let root = resolve(folder.path());
		assert_eq!(resolve_work(None, None).unwrap(), resolve(&default_work()));
		assert_eq!(
			resolve_work(None, Some(root.join("env").into())).unwrap(),
			root.join("env")
		);
		assert_eq!(
			resolve_work(
				Some(root.join("arg").as_os_str()),
				Some(root.join("env").into())
			)
			.unwrap(),
			root.join("arg")
		);
		// An empty value is not a choice.
		assert_eq!(
			resolve_work(Some(OsStr::new("")), Some(root.join("env").into())).unwrap(),
			root.join("env")
		);
		assert_eq!(
			resolve_work(None, Some(OsString::new())).unwrap(),
			resolve(&default_work())
		);
	}

	#[test]
	fn the_work_folder_is_refused_inside_a_git_checkout_or_a_remix_folder() {
		let folder = tempfile::tempdir().unwrap();
		let root = resolve(folder.path());
		std::fs::create_dir_all(root.join("repo/.git")).unwrap();
		std::fs::create_dir_all(root.join("remix/.remix")).unwrap();
		std::fs::write(root.join("remix/.remix/owned"), "").unwrap();
		for inside in [
			root.join("repo/work"),
			root.join("repo"),
			root.join("remix/work"),
		] {
			let refused = resolve_work(Some(inside.as_os_str()), None).unwrap_err();
			assert_eq!(refused.code, "folder.unsafe", "{inside:?}");
		}
	}

	#[test]
	fn resolve_folds_dots_and_keeps_a_missing_tail() {
		let folder = tempfile::tempdir().unwrap();
		let root = resolve(folder.path());
		assert_eq!(resolve(&root.join("a/./b/../c")), root.join("a/c"));
		assert!(resolve(Path::new("relative")).is_absolute());
	}

	#[cfg(unix)]
	#[test]
	fn resolve_follows_links_of_the_existing_part() {
		let folder = tempfile::tempdir().unwrap();
		let root = resolve(folder.path());
		std::fs::create_dir(root.join("real")).unwrap();
		std::os::unix::fs::symlink(root.join("real"), root.join("link")).unwrap();
		assert_eq!(resolve(&root.join("link/new")), root.join("real/new"));
	}

	#[test]
	fn a_tilde_is_the_home_folder() {
		if let Some(home) = home_dir() {
			assert_eq!(expanduser(Path::new("~/x")), home.join("x"));
			assert_eq!(expanduser(Path::new("~")), home);
		}
		assert_eq!(expanduser(Path::new("a/~")), PathBuf::from("a/~"));
	}
}
