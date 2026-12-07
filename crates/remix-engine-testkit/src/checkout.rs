// A fork checkout: a git repository with the files the kit reads and a commit with a fixed author and date.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `fork_checkout` in `engine/tests/test_kit_support.py`. The commit's author and dates are fixed, so its hash is the
//! same on every run and every host.

use std::path::{Path, PathBuf};
use std::process::Command;

const DATE: &str = "2023-11-14T22:13:20+0000";

fn git(repository: &Path, args: &[&str]) -> String {
	let output = Command::new("git")
		.arg("-C")
		.arg(repository)
		.args(args)
		.env("GIT_AUTHOR_NAME", "t")
		.env("GIT_AUTHOR_EMAIL", "t@example.invalid")
		.env("GIT_COMMITTER_NAME", "t")
		.env("GIT_COMMITTER_EMAIL", "t@example.invalid")
		.env("GIT_AUTHOR_DATE", DATE)
		.env("GIT_COMMITTER_DATE", DATE)
		.env(
			"GIT_CONFIG_GLOBAL",
			if cfg!(windows) { "NUL" } else { "/dev/null" },
		)
		.env(
			"GIT_CONFIG_SYSTEM",
			if cfg!(windows) { "NUL" } else { "/dev/null" },
		)
		.output()
		.expect("git runs");
	assert!(
		output.status.success(),
		"git {args:?}: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A git repository `fork` under `folder` with the fork's files the kit reads, `docs/disc/README-AFTERGLOW.txt` among them, and
/// its commit.
pub fn fork_checkout(folder: &Path, readme: &[u8]) -> (PathBuf, String) {
	let repository = folder.join("fork");
	let assets = repository.join("assets/afterglow");
	std::fs::create_dir_all(&assets).expect("the folder can be made");
	std::fs::create_dir_all(repository.join("docs/disc")).expect("the folder can be made");
	std::fs::write(repository.join("docs/disc/README-AFTERGLOW.txt"), readme).expect("written");
	let write = |name: &str, text: String| {
		std::fs::write(assets.join(name), text).expect("written");
	};
	write(
		"art-provenance.json",
		format!(
			r#"{{"source": {{"repo": "liminal-hq/afterglow-themes", "commit": "{}"}}, "files": []}}"#,
			"e".repeat(40)
		),
	);
	write(
		"savers.toml",
		format!(
			"[source]\nrepo = \"liminal-hq-labs/afterglow-savers\"\ncommit = \"{}\"\n",
			"5".repeat(40)
		),
	);
	write(
		"fonts.toml",
		"[source]\nurl = \"https://example.invalid/Selawik.zip\"\nversion = \"9.9\"\n".to_string(),
	);
	write("optional.toml", String::new());
	git(&repository, &["init", "-q", "."]);
	git(&repository, &["add", "."]);
	git(&repository, &["commit", "-q", "-m", "fork"]);
	let commit = git(&repository, &["rev-parse", "HEAD"]);
	(repository, commit)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_commit_is_the_same_every_time() {
		if !crate::tools_or_skip(&["git"]) {
			return;
		}
		let a = tempfile::tempdir().unwrap();
		let b = tempfile::tempdir().unwrap();
		let (_, first) = fork_checkout(a.path(), b"readme\n");
		let (_, second) = fork_checkout(b.path(), b"readme\n");
		assert_eq!(first, second);
		assert_eq!(first.len(), 40);
	}
}
