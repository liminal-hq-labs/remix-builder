// add: copy a file in, or add a component, wallpaper, shortcut or program started at logon.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix add file|component|wallpaper|shortcut|startup`. The journal records each in canonical
//! form: absolute source paths, options in a fixed order, only the options given.

mod wallpaper;

use remix_model::{ComponentSpec, ShortcutSpec};

use super::{absolute, argv, edit_reply};
use crate::cli::Add;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// Pushes `--name value` when the option was given.
fn option(words: &mut Vec<String>, name: &str, value: Option<&str>) {
	if let Some(value) = value {
		words.push(name.to_string());
		words.push(value.to_string());
	}
}

/// `remix add ...`.
pub fn run(ctx: &Ctx, what: Add) -> Result<Reply, CliError> {
	let mut folder = ctx.open_folder(false)?;
	match what {
		Add::File {
			src,
			dest,
			component,
		} => {
			let src = absolute(&src);
			let mut words = argv(&["add", "file"]);
			words.push(src.to_string_lossy().to_string());
			words.push(dest.clone());
			option(&mut words, "--component", component.as_deref());
			let change = folder.transaction(words.clone(), |tx| {
				tx.add_file(&src, &dest, component.as_deref())
			})?;
			Ok(edit_reply(&words, &change))
		}
		Add::Component {
			id,
			name,
			licence,
			copyright,
			licence_file,
			source,
			source_note,
			homepage,
		} => {
			let licence_file = licence_file.map(|path| absolute(&path));
			let mut words = argv(&["add", "component", &id]);
			option(&mut words, "--name", name.as_deref());
			option(&mut words, "--licence", licence.as_deref());
			option(&mut words, "--copyright", copyright.as_deref());
			let licence_text = licence_file
				.as_ref()
				.map(|p| p.to_string_lossy().to_string());
			option(&mut words, "--licence-file", licence_text.as_deref());
			option(&mut words, "--source", source.as_deref());
			option(&mut words, "--source-note", source_note.as_deref());
			option(&mut words, "--homepage", homepage.as_deref());
			let spec = ComponentSpec {
				id,
				name,
				licence,
				copyright,
				licence_file,
				source,
				source_note,
				homepage,
			};
			let change = folder.transaction(words.clone(), |tx| tx.upsert_component(spec))?;
			Ok(edit_reply(&words, &change))
		}
		Add::Wallpaper {
			image,
			name,
			component,
			default,
		} => wallpaper::run(&mut folder, &image, &name, component.as_deref(), default),
		Add::Shortcut {
			name,
			target,
			arguments,
			icon,
			working_dir,
		} => {
			let icon = icon.map(|path| absolute(&path));
			let mut words = argv(&["add", "shortcut", &name, &target]);
			option(&mut words, "--arguments", arguments.as_deref());
			let icon_text = icon.as_ref().map(|p| p.to_string_lossy().to_string());
			option(&mut words, "--icon", icon_text.as_deref());
			option(&mut words, "--working-dir", working_dir.as_deref());
			let spec = ShortcutSpec {
				name,
				target,
				arguments,
				icon,
				working_dir,
			};
			let change = folder.transaction(words.clone(), |tx| tx.add_shortcut(spec))?;
			Ok(edit_reply(&words, &change))
		}
		Add::Startup { name, command } => {
			let words = argv(&["add", "startup", &name, &command]);
			let change = folder.transaction(words.clone(), |tx| tx.add_startup(&name, &command))?;
			Ok(edit_reply(&words, &change))
		}
	}
}
