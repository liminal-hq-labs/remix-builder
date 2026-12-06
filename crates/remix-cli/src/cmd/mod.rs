// The dispatch table: one arm per command, and the shared helpers the commands use.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The commands. [`dispatch`] holds one arm per command; a package that builds one of the
//! commands that still answer "not built yet" changes its arm from `not_built` to its handler.

mod add;
mod build;
mod check;
mod diff;
mod doctor;
mod edit;
mod explain;
mod init;
mod journal;
mod licences;
mod lock;
mod patterns;
mod verify;

use std::path::{Component, Path, PathBuf};

use remix_model::{Change, Pattern, patterns as model_patterns};
use serde_json::{Value, json};

pub use licences::LicencesCmd;

use crate::cli::Command;
use crate::commands;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// The name of a command, as `result` objects and errors name it.
pub fn name(command: &Command) -> &'static str {
	match command {
		Command::Doctor => "doctor",
		Command::Patterns => "patterns",
		Command::Init { .. } => "init",
		Command::Set { .. } => "set",
		Command::Unset { .. } => "unset",
		Command::Add(_) => "add",
		Command::Remove { .. } => "remove",
		Command::Explain => "explain",
		Command::Diff { .. } => "diff",
		Command::Preview(_) => "preview",
		Command::Licences(_) => "licences",
		Command::Check { .. } => "check",
		Command::Lock => "lock",
		Command::Build { .. } => "build",
		Command::Verify { .. } => "verify",
		Command::Journal => "journal",
	}
}

/// Runs a command.
pub fn dispatch(ctx: &Ctx, command: Command) -> Result<Reply, CliError> {
	match command {
		Command::Doctor => doctor::run(ctx),
		Command::Patterns => patterns::run(ctx),
		Command::Init {
			dir,
			pattern,
			base_iso,
			kit,
			title,
		} => init::run(ctx, &dir, &pattern, &base_iso, kit.as_deref(), title),
		Command::Set { key, value } => edit::set(ctx, &key, &value),
		Command::Unset { key } => edit::unset(ctx, &key),
		Command::Add(what) => add::run(ctx, what),
		Command::Remove { kind, name } => edit::remove(ctx, kind, &name),
		Command::Explain => explain::run(ctx),
		Command::Diff { against } => diff::run(ctx, against.as_deref()),
		Command::Lock => lock::run(ctx),
		Command::Journal => journal::run(ctx),
		Command::Preview(_) => not_built("preview"),
		Command::Licences(command) => licences::run(ctx, command),
		Command::Check { test_boot } => check::run(ctx, test_boot),
		Command::Build { test_boot, events } => build::run(ctx, test_boot, events),
		Command::Verify { events } => verify::run(ctx, events),
	}
}

/// The answer of a command no package has built yet.
fn not_built(name: &str) -> Result<Reply, CliError> {
	let row = commands::find(name).expect("every unbuilt command has a row");
	let mut error = CliError::new("not-built", format!("remix {name} is not built yet"));
	error.human = Some(format!(
		"remix {name}: not built yet. {} ({}) builds it; see docs/work-packages.md.",
		row.package, row.package_name
	));
	error.extra.insert("command".to_string(), Value::from(name));
	error
		.extra
		.insert("package".to_string(), Value::from(row.package));
	Err(error)
}

/// The patterns: `$REMIX_PATTERNS` (a folder, for development and tests) or the embedded ones.
pub fn load_patterns() -> Result<Vec<Pattern>, CliError> {
	match std::env::var_os("REMIX_PATTERNS") {
		Some(dir) if !dir.is_empty() => Ok(model_patterns::from_dir(Path::new(&dir))?),
		_ => Ok(model_patterns::all()),
	}
}

/// The canonical argument vector of a command: the words, as strings.
pub fn argv(words: &[&str]) -> Vec<String> {
	words.iter().map(|word| word.to_string()).collect()
}

/// A path made absolute and tidied (`.` and `..` folded away) without resolving links, as the
/// journal stores it.
pub fn absolute(path: &Path) -> PathBuf {
	let full = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
	let mut tidy = PathBuf::new();
	for part in full.components() {
		match part {
			Component::ParentDir => {
				tidy.pop();
			}
			Component::CurDir => {}
			other => tidy.push(other.as_os_str()),
		}
	}
	tidy
}

/// The reply of an edit: the journal line, what changed and the files written.
pub fn edit_reply(argv: &[String], change: &Change) -> Reply {
	let line = format!("remix {}", shell_words::join(argv));
	let changes: Vec<Value> = change
		.changes
		.iter()
		.map(|c| json!({"key": c.key, "before": c.before, "after": c.after}))
		.collect();
	let files: Vec<Value> = change
		.files
		.iter()
		.map(|f| json!({"path": f.path, "sha256": f.sha256, "size": f.size}))
		.collect();
	let mut human = String::new();
	for c in &change.changes {
		match (&c.before, &c.after) {
			(None, Some(after)) => human.push_str(&format!("Added {}: {after}\n", c.key)),
			(Some(before), None) => human.push_str(&format!("Removed {}: {before}\n", c.key)),
			(before, Some(after)) => human.push_str(&format!(
				"Set {}: {} → {after}\n",
				c.key,
				before
					.as_deref()
					.filter(|text| !text.is_empty())
					.unwrap_or("(not set)")
			)),
			(None, None) => {}
		}
	}
	for f in &change.files {
		human.push_str(&format!("  wrote {} ({} bytes)\n", f.path, f.size));
	}
	Reply::new(
		json!({"journal": line, "changes": changes, "files": files}),
		human,
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn absolute_folds_dots_without_resolving_links() {
		let path = absolute(Path::new("/a/b/../c/./d"));
		assert_eq!(path, Path::new("/a/c/d"));
		assert!(absolute(Path::new("relative/../x")).is_absolute());
	}
}
