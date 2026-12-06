// set, unset and remove: edits of single keys and entries.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix set`, `remix unset` and `remix remove`.

use remix_model::ItemKind;

use super::{argv, edit_reply};
use crate::cli::RemoveKind;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// `remix set KEY VALUE`.
pub fn set(ctx: &Ctx, key: &str, value: &str) -> Result<Reply, CliError> {
	let mut folder = ctx.open_folder(false)?;
	let words = argv(&["set", key, value]);
	let change = folder.transaction(words.clone(), |tx| tx.set(key, value))?;
	Ok(edit_reply(&words, &change))
}

/// `remix unset KEY`.
pub fn unset(ctx: &Ctx, key: &str) -> Result<Reply, CliError> {
	let mut folder = ctx.open_folder(false)?;
	let words = argv(&["unset", key]);
	let change = folder.transaction(words.clone(), |tx| tx.unset(key))?;
	Ok(edit_reply(&words, &change))
}

/// `remix remove KIND NAME`.
pub fn remove(ctx: &Ctx, kind: RemoveKind, name: &str) -> Result<Reply, CliError> {
	let (word, item) = match kind {
		RemoveKind::File => ("file", ItemKind::File),
		RemoveKind::Wallpaper => ("wallpaper", ItemKind::Wallpaper),
		RemoveKind::Shortcut => ("shortcut", ItemKind::Shortcut),
		RemoveKind::Startup => ("startup", ItemKind::Startup),
		RemoveKind::Component => ("component", ItemKind::Component),
	};
	let mut folder = ctx.open_folder(false)?;
	let words = argv(&["remove", word, name]);
	let change = folder.transaction(words.clone(), |tx| tx.remove(item, name))?;
	Ok(edit_reply(&words, &change))
}
