// licences declare and undeclare: a licence, a copyright or a source note for the user's own files.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences declare PATH... [--component ID] [--licence L] …` and `undeclare PATH...`.
//! Both edit the recipe through the model's `upsert_component` and `set_component_of` in one
//! transaction, so the journal holds one `remix licences …` line for each.

use std::path::PathBuf;

use remix_model::{Change, ComponentSpec, ModelError};

use super::load::{self, Recipe};
use crate::cmd::{absolute, argv, edit_reply};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// The arguments of `declare`.
pub struct Declaration {
	pub paths: Vec<String>,
	pub component: Option<String>,
	pub licence: Option<String>,
	pub copyright: Option<String>,
	pub licence_file: Option<PathBuf>,
	pub source: Option<String>,
	pub source_note: Option<String>,
}

/// Something a path names: the key `set_component_of` takes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Target {
	key: String,
	component: Option<String>,
}

fn tidy(path: &str) -> String {
	let slashed = path.trim().replace('\\', "/");
	slashed
		.trim_start_matches("./")
		.trim_end_matches('/')
		.to_string()
}

/// The files and wallpapers a path names: one file, a folder of them, or a wallpaper.
fn resolve(recipe: &Recipe, path: &str) -> Vec<Target> {
	let wanted = tidy(path);
	let bare = wanted.strip_prefix("files/").unwrap_or(&wanted).to_string();
	let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
	let file = |dest: &str, component: &Option<String>| Target {
		key: dest.to_string(),
		component: component.clone(),
	};
	let exact: Vec<Target> = recipe
		.files
		.iter()
		.filter(|f| same(&f.dest, &bare) || same(&f.dest, &wanted))
		.map(|f| file(&f.dest, &f.component))
		.collect();
	if !exact.is_empty() {
		return exact;
	}
	let wallpapers: Vec<Target> = recipe
		.wallpapers
		.iter()
		.filter(|w| {
			same(&w.name, &wanted)
				|| same(&w.source, &wanted)
				|| w.source
					.rsplit('/')
					.next()
					.is_some_and(|name| same(name, &wanted))
		})
		.map(|w| Target {
			key: w.name.clone(),
			component: w.component.clone(),
		})
		.collect();
	if !wallpapers.is_empty() {
		return wallpapers;
	}
	let prefix = format!("{}/", bare.to_ascii_lowercase());
	recipe
		.files
		.iter()
		.filter(|f| {
			f.dest
				.replace('\\', "/")
				.to_ascii_lowercase()
				.starts_with(&prefix)
		})
		.map(|f| file(&f.dest, &f.component))
		.collect()
}

fn resolve_all(recipe: &Recipe, paths: &[String]) -> Result<Vec<Target>, CliError> {
	let mut targets: Vec<Target> = Vec::new();
	for path in paths {
		let found = resolve(recipe, path);
		if found.is_empty() {
			return Err(CliError::from(ModelError::ItemMissing {
				name: path.clone(),
			}));
		}
		for target in found {
			if !targets.iter().any(|seen| seen.key == target.key) {
				targets.push(target);
			}
		}
	}
	Ok(targets)
}

/// A component id from a path: the first folder, else the file's stem, in `[a-z0-9-]`.
fn slug(target: &str) -> String {
	let slashed = target.replace('\\', "/");
	let first = match slashed.split_once('/') {
		Some((folder, _)) => folder.to_string(),
		None => slashed
			.rsplit_once('.')
			.map(|(stem, _)| stem.to_string())
			.unwrap_or(slashed),
	};
	let mut id = String::new();
	for c in first.to_ascii_lowercase().chars() {
		let keep = c.is_ascii_alphanumeric();
		if keep {
			id.push(c);
		} else if !id.ends_with('-') && !id.is_empty() {
			id.push('-');
		}
	}
	let id = id.trim_end_matches('-').to_string();
	if id.is_empty() {
		"mine".to_string()
	} else {
		id
	}
}

fn merge(into: &mut Change, from: Change) {
	into.changes.extend(from.changes);
	into.files.extend(from.files);
}

/// `remix licences declare`.
pub fn declare(ctx: &Ctx, args: Declaration) -> Result<Reply, CliError> {
	let mut folder = ctx.open_folder(false)?;
	let recipe = load::read(&folder)?;
	let targets = resolve_all(&recipe, &args.paths)?;
	let given = args.licence.is_some()
		|| args.copyright.is_some()
		|| args.licence_file.is_some()
		|| args.source.is_some()
		|| args.source_note.is_some();
	let component = match args.component.clone() {
		Some(id) => id,
		None if !given => {
			return Err(CliError::new(
				"usage",
				"declare needs --component or at least one of --licence, --copyright, --licence-file, --source or --source-note",
			)
			.arg(
				"reason",
				"declare needs --component or a licence, copyright, licence file or source.",
			));
		}
		None => {
			let own: Vec<&str> = targets
				.iter()
				.filter_map(|target| target.component.as_deref())
				.collect();
			match own.first() {
				Some(first) if own.len() == targets.len() && own.iter().all(|id| id == first) => {
					first.to_string()
				}
				_ => slug(&targets[0].key),
			}
		}
	};
	let licence_file = args.licence_file.as_deref().map(absolute);

	// The canonical line: the component is always spelled out so a replay does not guess.
	let mut words = argv(&["licences", "declare"]);
	words.extend(args.paths.iter().cloned());
	words.extend(argv(&["--component", &component]));
	for (flag, value) in [
		("--licence", args.licence.as_deref()),
		("--copyright", args.copyright.as_deref()),
	] {
		if let Some(value) = value {
			words.extend(argv(&[flag, value]));
		}
	}
	if let Some(path) = &licence_file {
		words.extend(argv(&["--licence-file", &path.to_string_lossy()]));
	}
	for (flag, value) in [
		("--source", args.source.as_deref()),
		("--source-note", args.source_note.as_deref()),
	] {
		if let Some(value) = value {
			words.extend(argv(&[flag, value]));
		}
	}

	let spec = ComponentSpec {
		id: component.clone(),
		licence: args.licence.clone(),
		copyright: args.copyright.clone(),
		licence_file,
		source: args.source.clone(),
		source_note: args.source_note.clone(),
		..ComponentSpec::default()
	};
	let change = folder.transaction(words.clone(), |tx| {
		let mut total = tx.upsert_component(spec)?;
		for target in &targets {
			let change = tx.set_component_of(&target.key, Some(&component))?;
			merge(&mut total, change);
		}
		Ok(total)
	})?;
	Ok(edit_reply(&words, &change))
}

/// `remix licences undeclare`.
pub fn undeclare(ctx: &Ctx, paths: Vec<String>) -> Result<Reply, CliError> {
	let mut folder = ctx.open_folder(false)?;
	let recipe = load::read(&folder)?;
	let targets = resolve_all(&recipe, &paths)?;
	let mut words = argv(&["licences", "undeclare"]);
	words.extend(paths);
	let change = folder.transaction(words.clone(), |tx| {
		let mut total = Change::default();
		for target in &targets {
			let change = tx.set_component_of(&target.key, None)?;
			merge(&mut total, change);
		}
		Ok(total)
	})?;
	Ok(edit_reply(&words, &change))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::cmd::licences::load::{FileItem, WallpaperItem};

	fn recipe() -> Recipe {
		Recipe {
			files: vec![
				FileItem {
					dest: "Sunset/TOOL.EXE".to_string(),
					source: "files/Sunset/TOOL.EXE".to_string(),
					component: Some("sunset".to_string()),
				},
				FileItem {
					dest: "Sunset/NOTES.TXT".to_string(),
					source: "files/Sunset/NOTES.TXT".to_string(),
					component: None,
				},
				FileItem {
					dest: "Other/X.DLL".to_string(),
					source: "files/Other/X.DLL".to_string(),
					component: None,
				},
			],
			wallpapers: vec![WallpaperItem {
				name: "Lake".to_string(),
				source: "wallpapers/lake.bmp".to_string(),
				component: None,
			}],
			..Recipe::default()
		}
	}

	#[test]
	fn a_path_names_a_file_a_folder_or_a_wallpaper() {
		let recipe = recipe();
		assert_eq!(resolve(&recipe, "Sunset/TOOL.EXE").len(), 1);
		assert_eq!(resolve(&recipe, "files/sunset/tool.exe").len(), 1);
		assert_eq!(resolve(&recipe, "Sunset\\").len(), 2);
		assert_eq!(resolve(&recipe, "Sunset").len(), 2);
		assert_eq!(resolve(&recipe, "lake.bmp")[0].key, "Lake");
		assert_eq!(resolve(&recipe, "wallpapers/lake.bmp")[0].key, "Lake");
		assert!(resolve(&recipe, "Nowhere").is_empty());
	}

	#[test]
	fn a_component_id_comes_from_the_path() {
		assert_eq!(slug("Sunset Tools/TOOL.EXE"), "sunset-tools");
		assert_eq!(slug("TOOL.EXE"), "tool");
		assert_eq!(slug("..."), "mine");
	}
}
