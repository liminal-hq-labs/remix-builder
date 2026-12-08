// The actions the app registers for Lintel's drive interface (dev builds only).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The named, typed actions an agent can call besides using the widgets (`docs/drive.md`). They exist only in a build with
//! the `drive` feature and do nothing unless `LINTEL_DRIVE=1` (RMX-347).
//!
//! Queries read the app through `&RemixBuilder`, and the recipe only through [`Session`](crate::session::Session)
//! (`remix-model`). A command is one of the app's own messages, so it goes through `update` like a click: a scheme is set
//! by `Msg::Set`, which the model validates and journals as any edit; a screen is `Msg::Go`; a folder is `Msg::Open`.
//! No action starts a build, a fetch or a download that the interface would not, and none writes outside a folder the app
//! already owns. `folder.open` refuses a folder outside `REMIX_WORK`, `REMIX_TEST_TMP` and the temporary folder.

use std::path::{Path, PathBuf};

use lintel_drive::DriveActions;
use lintel_drive::schema::Schema;
use serde_json::{Value, json};

use crate::app::{Msg, RemixBuilder, Screen};

/// The colour schemes `scheme.set` accepts; the model checks the choice against the schema's own list as well.
const SCHEMES: [&str; 10] = [
	"dusk",
	"dusk-light",
	"ember",
	"ember-light",
	"aurora",
	"aurora-light",
	"graphite",
	"graphite-light",
	"indigo",
	"indigo-light",
];

fn schema(value: Value) -> Schema {
	Schema::parse(&value.to_string()).expect("the drive action schemas are valid")
}

/// The folders `folder.open` may open: `REMIX_WORK`, the tests' `REMIX_TEST_TMP` and the temporary folder.
fn allowed_roots() -> Vec<PathBuf> {
	let mut roots = vec![std::env::temp_dir()];
	for variable in ["REMIX_WORK", "REMIX_TEST_TMP"] {
		if let Some(folder) = std::env::var_os(variable).filter(|folder| !folder.is_empty()) {
			roots.push(PathBuf::from(folder));
		}
	}
	roots
}

/// Whether `path`, with links resolved, lies under one of `roots`.
fn under(path: &Path, roots: &[PathBuf]) -> bool {
	let Ok(real) = path.canonicalize() else {
		return false;
	};
	roots
		.iter()
		.filter_map(|root| root.canonicalize().ok())
		.any(|root| real.starts_with(root))
}

fn summary(app: &RemixBuilder, _: Value) -> Result<Value, String> {
	let notice = app
		.notice()
		.map(|notice| json!({"error": notice.error, "text": notice.text.resolve()}));
	let mut out = json!({
		"screen": app.screen().word(),
		"theme": format!("{:?}", app.theme()),
		"notice": notice,
		"folder": null,
	});
	if let Some(session) = app.session() {
		let count = |key: &str| session.entries(key).len();
		out["folder"] = json!(session.root().display().to_string());
		out["title"] = json!(session.title());
		out["scheme"] = json!(session.string("appearance.scheme"));
		out["wallpaper_default"] = json!(session.string("wallpapers.default"));
		out["wallpapers"] = json!(count("wallpapers.extra"));
		out["apps"] = json!({
			"files": count("files"),
			"shortcuts": count("shortcuts"),
			"startup": count("startup"),
			"components": count("components"),
		});
		out["trim"] = json!({
			"remove": session.list("trim.remove").len(),
			"keep": session.list("trim.keep").len(),
			"files": session.list("trim.files").len(),
		});
		out["undo_depth"] = json!(session.undo_depth());
		out["unsaved"] = json!(app.has_unsaved());
	}
	out["licences"] = match &app.lic {
		Some(lic) => json!({
			"kit": lic.kit,
			"components": lic.components.len(),
			"files": lic.files.len(),
			"sources": lic.sources.len(),
			"warnings": lic.warnings.len(),
			"to_fetch_bytes": lic.to_fetch,
		}),
		None => Value::Null,
	};
	Ok(out)
}

fn build_state(app: &RemixBuilder, _: Value) -> Result<Value, String> {
	let run = |run: &crate::run::BuildRun| {
		json!({
			"running": run.running(),
			"stage": run.stages.last().map(|stage| stage.id.clone()),
			"stage_number": run.stages.last().map(|stage| stage.n),
			"stages_in_all": run.of,
			"warnings": run.warnings,
			"errors": run.errors,
			"last_error": run.error.as_ref().map(|error| format!("{}: {}", error.code, error.message)),
			"outcome": run.outcome.as_ref().map(|(outcome, _)| format!("{outcome:?}").to_lowercase()),
			"exit": run.exit,
		})
	};
	Ok(json!({
		"build": app.run.as_ref().map(run),
		"fetch": app.fetch.as_ref().map(run),
		"checking": app.checking,
		"check_error": app.check_error,
	}))
}

/// The registry of the app's actions.
pub fn actions() -> DriveActions<RemixBuilder> {
	let screens: Vec<&str> = Screen::ALL.iter().map(|screen| screen.word()).collect();
	let mut actions = DriveActions::new();
	actions
		.query(
			"model.summary",
			"The open remix and the app's state, read through remix-model: folder, screen, scheme, counts of wallpapers, apps and trims, the licence state and the notice.",
			Schema::empty_object(),
			summary,
		)
		.query(
			"build.state",
			"Whether a build, a licence fetch or a check is running, its stage, warnings, errors and outcome.",
			Schema::empty_object(),
			build_state,
		)
		.command(
			"screen.go",
			"Show one of the nine screens, as choosing it in the sidebar does.",
			schema(json!({
				"type": "object", "required": ["screen"],
				"properties": {"screen": {"type": "string", "enum": screens, "description": "The screen's word."}},
			})),
			|params: Value| {
				let word = params["screen"].as_str().unwrap_or_default();
				Screen::from_word(word)
					.map(Msg::Go)
					.ok_or_else(|| format!("there is no screen called {word:?}"))
			},
		)
		.command(
			"scheme.set",
			"Set the remix's colour scheme through the model, as choosing it on Appearance does (an edit, journalled and undoable). Needs an open remix.",
			schema(json!({
				"type": "object", "required": ["scheme"],
				"properties": {"scheme": {"type": "string", "enum": SCHEMES, "description": "A scheme id."}},
			})),
			|params: Value| {
				let id = params["scheme"].as_str().unwrap_or_default();
				SCHEMES
					.iter()
					.find(|scheme| **scheme == id)
					.map(|scheme| Msg::Set("appearance.scheme", (*scheme).to_string()))
					.ok_or_else(|| format!("there is no scheme called {id:?}"))
			},
		)
		.command(
			"folder.open",
			"Open a remix folder under REMIX_WORK, REMIX_TEST_TMP or the temporary folder, as Open does.",
			schema(json!({
				"type": "object", "required": ["path"],
				"properties": {"path": {"type": "string", "maxLength": 4096, "description": "An absolute path to a remix folder."}},
			})),
			|params: Value| {
				let path = PathBuf::from(params["path"].as_str().unwrap_or_default());
				if !path.is_absolute() {
					return Err("the path is absolute".to_string());
				}
				if !under(&path, &allowed_roots()) {
					return Err(
						"the path must be an existing folder under REMIX_WORK, REMIX_TEST_TMP or the temporary folder"
							.to_string(),
					);
				}
				Ok(Msg::Open(path))
			},
		);
	actions
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_registry_lists_the_five_actions() {
		let actions = actions();
		assert_eq!(actions.len(), 5);
	}

	#[test]
	fn a_folder_outside_the_roots_is_refused() {
		let work = std::env::temp_dir().join(format!("remix-drive-{}", std::process::id()));
		std::fs::create_dir_all(&work).expect("a folder");
		assert!(under(&work, &allowed_roots()));
		assert!(!under(Path::new("/usr"), &allowed_roots()));
		assert!(!under(&work.join("missing"), &allowed_roots()));
		let _ = std::fs::remove_dir_all(work);
	}
}
