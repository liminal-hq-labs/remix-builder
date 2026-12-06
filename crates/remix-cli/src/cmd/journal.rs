// journal: the commands that recreate the folder.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix journal`.

use serde_json::json;

use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// Prints each journal entry as a shell-quoted `remix …` line.
pub fn run(ctx: &Ctx) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let journal = folder.journal()?;
	let mut entries = Vec::new();
	let mut human = String::new();
	for (index, entry) in journal.entries.iter().enumerate() {
		let line = entry.to_shell_line();
		human.push_str(&line);
		human.push('\n');
		entries.push(json!({"n": index + 1, "argv": entry.argv, "line": line}));
	}
	Ok(Reply::new(json!({"entries": entries}), human))
}
