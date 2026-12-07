// Records the commit the engine was built from as `REMIX_ENGINE_COMMIT`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Sets `REMIX_ENGINE_COMMIT` for the crate: the variable, else `git rev-parse HEAD`, else `unknown`.

use std::process::Command;

/// Runs `git` in the crate's folder and returns its trimmed standard output.
fn git(args: &[&str]) -> Option<String> {
	let output = Command::new("git").args(args).output().ok()?;
	if !output.status.success() {
		return None;
	}
	let text = String::from_utf8(output.stdout).ok()?.trim().to_string();
	(!text.is_empty()).then_some(text)
}

fn main() {
	println!("cargo:rerun-if-env-changed=REMIX_ENGINE_COMMIT");
	println!("cargo:rerun-if-changed=build.rs");
	let commit = std::env::var("REMIX_ENGINE_COMMIT")
		.ok()
		.filter(|value| !value.is_empty())
		.or_else(|| git(&["rev-parse", "HEAD"]))
		.unwrap_or_else(|| "unknown".to_string());
	// A new commit moves HEAD, or the branch it names, so a build from a checkout notices.
	let head = Some("HEAD".to_string())
		.into_iter()
		.chain(git(&["symbolic-ref", "-q", "HEAD"]));
	for path in head {
		if let Some(file) = git(&["rev-parse", "--git-path", &path]) {
			println!("cargo:rerun-if-changed={file}");
		}
	}
	println!("cargo:rustc-env=REMIX_ENGINE_COMMIT={commit}");
}
