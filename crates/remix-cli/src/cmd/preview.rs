// preview: the desktop mock, each wallpaper and each shortcut icon as PNG files.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix preview [--out DIR]` (RMX-18, RMX-34). It reads the folder and draws, with
//! `remix-preview`, `desktop@1x.png` and `desktop@2x.png` (the chosen scheme's colours and default
//! wallpaper, labelled "Preview, not a screenshot"), `wallpaper-<name>.png` for each
//! `[[wallpapers.extra]]` (its stored BMP, as the build will write it) and
//! `icon-<name>-32.png` and `icon-<name>-16.png` for each shortcut icon. The pictures go to `DIR`
//! (default `out-preview/` in the folder; `out/` is only ever written by `remix build`). Nothing
//! here opens a socket or runs the engine.

use std::path::{Component, Path, PathBuf};

use remix_model::safe;
use remix_model::{ModelError, RemixFolder, layout};
use remix_preview::{
	DesktopIcon, DesktopSpec, Fit, MOCK_SIZE, PreviewError, encode_png, ico_frames, image_to_png,
	render_desktop,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::absolute;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// What `.remix/owned` says, as `remix-model` writes it.
const OWNED_TEXT: &str = "Written by remix. A folder with this file is one remix may write in.\n";

/// The folder the pictures go to when `--out` is not given.
pub const DEFAULT_OUT: &str = "out-preview";

/// The scheme the recipe names, `dusk` (the key's default) when it names none.
pub fn scheme_of(recipe: &toml::Table) -> String {
	recipe
		.get("appearance")
		.and_then(toml::Value::as_table)
		.and_then(|table| table.get("scheme"))
		.and_then(toml::Value::as_str)
		.unwrap_or("dusk")
		.to_string()
}

/// How the recipe places a wallpaper, `Fill` when it says nothing. The key is `wallpapers.fit`
/// (the engine's schema); `settings.wallpaper_style` is read too, because the schema `remix-model`
/// embeds still names it so.
pub fn fit_of(recipe: &toml::Table) -> Fit {
	let word = |table: &str, key: &str| {
		recipe
			.get(table)
			.and_then(toml::Value::as_table)
			.and_then(|table| table.get(key))
			.and_then(toml::Value::as_str)
	};
	match word("wallpapers", "fit").or_else(|| word("settings", "wallpaper_style")) {
		Some("fit") => Fit::Fit,
		Some("stretch") => Fit::Stretch,
		Some("centre") => Fit::Centre,
		Some("tile") => Fit::Tile,
		_ => Fit::Fill,
	}
}

/// The recipe text as a table; an unreadable recipe is as good as an empty one here, because
/// the folder was opened (and so parsed) first.
pub fn table_of(folder: &RemixFolder) -> toml::Table {
	folder.recipe_text().parse().unwrap_or_default()
}

/// A picture problem as the command's error: `image.unreadable`, or `key.invalid` for a scheme
/// the preview has no colours for.
pub fn error(what: &str, error: PreviewError) -> CliError {
	CliError::new(error.code(), format!("{what}: {error}"))
		.arg("path", what.to_string())
		.detail(error.to_string())
}

fn entries<'a>(table: &'a toml::Table, path: &[&str]) -> Vec<&'a toml::Table> {
	let mut node = table;
	for (index, part) in path.iter().enumerate() {
		match node.get(*part) {
			Some(toml::Value::Table(next)) if index + 1 < path.len() => node = next,
			Some(toml::Value::Array(list)) if index + 1 == path.len() => {
				return list.iter().filter_map(toml::Value::as_table).collect();
			}
			_ => return Vec::new(),
		}
	}
	Vec::new()
}

fn text<'a>(table: &'a toml::Table, key: &str) -> Option<&'a str> {
	table
		.get(key)
		.and_then(toml::Value::as_str)
		.filter(|value| !value.is_empty())
}

/// Reads a file the recipe names, from inside the folder.
fn read(folder: &Path, relative: &str) -> Result<Vec<u8>, CliError> {
	let inside = Path::new(relative)
		.components()
		.all(|part| matches!(part, Component::Normal(_)));
	let path = folder.join(relative);
	if !inside {
		return Err(CliError::new(
			"file.missing",
			format!("{relative} is not a path inside the folder"),
		)
		.arg("path", relative.to_string()));
	}
	std::fs::read(&path).map_err(|source| {
		CliError::new("file.missing", format!("{}: {source}", path.display()))
			.arg("path", path.display().to_string())
	})
}

/// A name as a file name: the characters Windows forbids in names are already refused by the
/// schema, so this only guards a path separator.
fn file_part(name: &str) -> String {
	name.chars()
		.map(|c| if matches!(c, '/' | '\\') { '_' } else { c })
		.collect()
}

/// One file written, and its line in the result.
struct Writer {
	out: PathBuf,
	files: Vec<Value>,
	human: String,
}

impl Writer {
	fn write(&mut self, mut entry: Value, name: &str, bytes: &[u8]) -> Result<(), CliError> {
		let path = self.out.join(name);
		std::fs::write(&path, bytes).map_err(|source| ModelError::io(&path, source))?;
		entry["path"] = Value::from(name);
		entry["sha256"] = Value::from(hex::encode(Sha256::digest(bytes)));
		self.human.push_str(&format!("  wrote {name}\n"));
		self.files.push(entry);
		Ok(())
	}
}

/// Runs `preview`.
pub fn run(ctx: &Ctx, out: Option<&Path>) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let recipe = table_of(&folder);
	let scheme = scheme_of(&recipe);
	let fit = fit_of(&recipe);
	let root = folder.root().to_path_buf();

	let out_dir = match out {
		Some(dir) => absolute(dir),
		None => absolute(&root).join(DEFAULT_OUT),
	};
	let outside = !safe::resolve(&out_dir).starts_with(safe::resolve(&root));
	if outside {
		safe::check_target(&out_dir, &ctx.safety(Vec::new())).map_err(|refusal| {
			CliError::from(ModelError::Unsafe {
				path: refusal.path,
				reason: refusal.reason,
			})
		})?;
	}
	std::fs::create_dir_all(&out_dir).map_err(|source| ModelError::io(&out_dir, source))?;
	if outside {
		// A new or empty folder is marked as remix's, so running the command again may write in it.
		let marker = out_dir.join(layout::OWNED);
		if !marker.is_file() {
			let folder = out_dir.join(".remix");
			std::fs::create_dir_all(&folder).map_err(|source| ModelError::io(&folder, source))?;
			std::fs::write(&marker, OWNED_TEXT)
				.map_err(|source| ModelError::io(&marker, source))?;
		}
	}

	// The default wallpaper is one of the folder's own; a base wallpaper's name has no file here.
	let wallpapers = entries(&recipe, &["wallpapers", "extra"]);
	let default_name = recipe
		.get("wallpapers")
		.and_then(toml::Value::as_table)
		.and_then(|table| text(table, "default"));
	let mut notes = Vec::new();
	let mut wallpaper = None;
	if let Some(name) = default_name {
		match wallpapers
			.iter()
			.find(|entry| text(entry, "name") == Some(name))
			.and_then(|entry| text(entry, "source"))
		{
			Some(source) => wallpaper = Some(read(&root, source)?),
			None => notes.push(format!(
				"The default wallpaper \"{name}\" is the base's own; the desktop shows its plain colour."
			)),
		}
	}

	let shortcuts: Vec<&toml::Table> = entries(&recipe, &["shortcuts"]);
	let mut icons = Vec::new();
	let mut frames_of = Vec::new();
	for shortcut in &shortcuts {
		let Some(name) = text(shortcut, "name") else {
			continue;
		};
		let ico = match text(shortcut, "icon") {
			Some(icon) if icon.ends_with(".ico") && Path::new(icon).is_relative() => {
				Some(read(&root, icon).map(|bytes| (icon, bytes))?)
			}
			_ => None,
		};
		if let Some((icon, bytes)) = &ico {
			let frames = ico_frames(bytes).map_err(|failure| error(icon, failure))?;
			frames_of.push((name.to_string(), frames));
		}
		if text(shortcut, "place").unwrap_or("desktop") == "desktop" {
			icons.push(DesktopIcon {
				label: name.to_string(),
				ico: ico.map(|(_, bytes)| bytes),
			});
		}
	}

	let spec = DesktopSpec {
		scheme: scheme.clone(),
		size: MOCK_SIZE,
		wallpaper,
		fit,
		icons,
	};
	let mut writer = Writer {
		out: out_dir.clone(),
		files: Vec::new(),
		human: format!("Preview of the {scheme} scheme in {}\n", out_dir.display()),
	};
	for (scale, name) in [(1, "desktop@1x.png"), (2, "desktop@2x.png")] {
		let image =
			render_desktop(&spec, scale).map_err(|failure| error("the desktop", failure))?;
		let entry = json!({"kind": "desktop", "width": image.width(), "height": image.height()});
		writer.write(entry, name, &encode_png(&image))?;
	}
	for entry in &wallpapers {
		let (Some(name), Some(source)) = (text(entry, "name"), text(entry, "source")) else {
			continue;
		};
		let png = image_to_png(&read(&root, source)?).map_err(|failure| error(source, failure))?;
		let file = format!("wallpaper-{}.png", file_part(name));
		writer.write(json!({"kind": "wallpaper", "name": name}), &file, &png)?;
	}
	for (name, frames) in &frames_of {
		for frame in frames {
			let file = format!("icon-{}-{}.png", file_part(name), frame.size);
			let entry = json!({"kind": "icon", "name": name, "size": frame.size});
			writer.write(entry, &file, &encode_png(&frame.rgba))?;
		}
	}
	for note in notes {
		writer.human.push_str(&format!("{note}\n"));
	}
	Ok(Reply::new(
		json!({"out": out_dir.to_string_lossy(), "files": writer.files}),
		writer.human,
	))
}
