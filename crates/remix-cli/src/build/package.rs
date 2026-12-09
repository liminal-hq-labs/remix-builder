// The licence package: the engine's files, the kit's notices, the two generated texts, packaged sources and the sums.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Finishes `out/licences/` (`docs/briefs/engine/INTERFACES.md` "The licence package", RMX-74):
//! moves the engine's files from the stage into `licences/`, copies `README-AFTERGLOW.txt` and
//! `AFTERGLOW-CHANGES.txt` from the kit's `notices/`, writes `INVENTORY.txt` and `WARNINGS.txt`,
//! adds `source/` when the recipe packages sources, writes `SHA256SUMS` last, and runs the
//! independent checker over the result.

use std::path::Path;

use remix_licence::{Finding, Inventory, NOT_LEGAL_ADVICE, PackageInput, RecipeFacts};
use remix_model::ModelError;
use remix_model::kit::KitFiles;

use super::sources;
use super::sums;
use crate::context::Ctx;
use crate::error::CliError;
use remix_sources::SourceEntry;

/// What the engine writes into the stage for the package.
const ENGINE_FILES: [&str; 5] = [
	"inventory.json",
	"REMIX-README.txt",
	"REMIX-CHANGES.txt",
	"SOURCE.txt",
	"CREDITS.txt",
];

/// The notices copied from the kit.
const KIT_NOTICES: [&str; 2] = ["README-AFTERGLOW.txt", "AFTERGLOW-CHANGES.txt"];

/// What the package step found.
#[derive(Debug, Default)]
pub struct Packaged {
	/// The warnings (never a failure).
	pub warnings: Vec<Finding>,
	/// The ids of the sources packaged.
	pub sources: Vec<String>,
}

fn io(path: &Path, error: std::io::Error) -> CliError {
	ModelError::io(path, error).into()
}

fn plain_inventory(inventory: &Inventory) -> String {
	let mut text = String::from(
		"What is on this disc, and under which licence.\n\
		 Made from inventory.json. This is not legal advice.\n\n",
	);
	for component in &inventory.components {
		text.push_str(&format!("{} ({})\n", component.name, component.id));
		text.push_str(&format!("  licence: {}\n", component.licence));
		if let Some(copyright) = &component.copyright {
			text.push_str(&format!("  copyright: {copyright}\n"));
		}
		if let Some(source) = &component.source {
			text.push_str(&format!("  source: {source}\n"));
		}
		text.push('\n');
	}
	if !inventory.undeclared.is_empty() {
		text.push_str("Your files (licence not declared)\n");
		for path in &inventory.undeclared {
			text.push_str(&format!("  {path}\n"));
		}
	}
	text
}

fn plain_warnings(warnings: &[Finding]) -> String {
	let mut text = String::new();
	if warnings.is_empty() {
		text.push_str("No warnings.\n");
	}
	for warning in warnings {
		text.push_str(&format!(
			"{} {}: {}\n",
			warning.code, warning.subject, warning.text
		));
	}
	text.push('\n');
	text.push_str(NOT_LEGAL_ADVICE);
	text.push('\n');
	text
}

/// Extracts what the checker compares the package against from the kit into `into`.
fn extract_kit(kit: &KitFiles, into: &Path) -> Result<(), CliError> {
	for name in ["disc-tree.json", "cab-tree.json"] {
		if let Some(bytes) = kit.file(name) {
			let path = into.join(name);
			std::fs::write(&path, bytes).map_err(|error| io(&path, error))?;
		}
	}
	let notices = into.join("notices");
	std::fs::create_dir_all(&notices).map_err(|error| io(&notices, error))?;
	for name in kit.notices() {
		let Some(bytes) = kit.file(&format!("notices/{name}")) else {
			continue;
		};
		let path = notices.join(&name);
		if let Some(parent) = path.parent() {
			std::fs::create_dir_all(parent).map_err(|error| io(parent, error))?;
		}
		std::fs::write(&path, bytes).map_err(|error| io(&path, error))?;
	}
	Ok(())
}

/// The names the remix's own licence texts have in `LICENSES/`, on the remix disc and in the package: the component's id, a
/// hyphen and the file's own name (the engine's `text_name`).
fn remix_text_names(facts: &RecipeFacts) -> Vec<String> {
	facts
		.user_components
		.iter()
		.flat_map(|component| {
			component
				.licence_files
				.iter()
				.map(|file| format!("LICENSES/{}-{file}", component.id))
		})
		.collect()
}

/// Adds the remix's own licence texts to `notices`, the disc's notices as the kit holds them: the engine writes the same texts into
/// the remix disc's `LICENSES/`, so the remix disc has them and the base disc does not. The bytes are the package's (a text the
/// package lacks is added empty, so `LIC-MATCH` names it).
fn add_remix_texts(facts: &RecipeFacts, package: &Path, notices: &Path) -> Result<(), CliError> {
	for name in remix_text_names(facts) {
		let bytes = std::fs::read(package.join(&name)).unwrap_or_default();
		let path = notices.join(&name);
		if let Some(parent) = path.parent() {
			std::fs::create_dir_all(parent).map_err(|error| io(parent, error))?;
		}
		std::fs::write(&path, bytes).map_err(|error| io(&path, error))?;
	}
	Ok(())
}

/// Finishes the package in `stage/licences/` and checks it. A failed `LIC-*` check is
/// `licence.failed`.
pub fn assemble(
	ctx: &Ctx,
	kit: &KitFiles,
	stage: &Path,
	facts: &RecipeFacts,
	included: &[&SourceEntry],
) -> Result<Packaged, CliError> {
	let package = stage.join("licences");
	std::fs::create_dir_all(&package).map_err(|error| io(&package, error))?;
	for name in ENGINE_FILES {
		let from = stage.join(name);
		if from.exists() {
			let to = package.join(name);
			std::fs::rename(&from, &to).map_err(|error| io(&from, error))?;
		}
	}
	let licences = stage.join("LICENSES");
	if licences.exists() {
		let to = package.join("LICENSES");
		std::fs::rename(&licences, &to).map_err(|error| io(&licences, error))?;
	}
	for name in KIT_NOTICES {
		if let Some(bytes) = kit.file(&format!("notices/{name}")) {
			let path = package.join(name);
			std::fs::write(&path, bytes).map_err(|error| io(&path, error))?;
		}
	}

	let mut packaged = Packaged::default();
	let inventory = remix_licence::read_inventory(&package).ok();
	if let Some(inventory) = &inventory {
		packaged.warnings = remix_licence::warnings(facts, inventory);
		let path = package.join("INVENTORY.txt");
		std::fs::write(&path, plain_inventory(inventory)).map_err(|error| io(&path, error))?;
	}
	let path = package.join("WARNINGS.txt");
	std::fs::write(&path, plain_warnings(&packaged.warnings)).map_err(|error| io(&path, error))?;

	if !facts.sources_include.is_empty() {
		packaged.sources = sources::package(&ctx.work, included, &package)?;
	}
	sums::write(&package, &[])?;

	let scratch = tempfile::Builder::new()
		.prefix("remix-package-check-")
		.tempdir_in(ctx.work.as_path())
		.map_err(|error| io(&ctx.work, error))?;
	extract_kit(kit, scratch.path())?;
	let disc_tree = scratch.path().join("disc-tree.json");
	let cab_tree = scratch.path().join("cab-tree.json");
	let notices = scratch.path().join("notices");
	add_remix_texts(facts, &package, &notices)?;
	let report = remix_licence::check(&PackageInput {
		package: &package,
		disc_tree: disc_tree.is_file().then_some(disc_tree.as_path()),
		cab_tree: cab_tree.is_file().then_some(cab_tree.as_path()),
		disc_notices: notices.is_dir().then_some(notices.as_path()),
		facts,
	});
	if let Some(first) = report.failures.first() {
		let all: Vec<String> = report
			.failures
			.iter()
			.map(|f| format!("{} {}: {}", f.code, f.subject, f.text))
			.collect();
		return Err(CliError::new(
			"licence.failed",
			format!("{} {}: {}", first.code, first.subject, first.text),
		)
		.arg("check", first.code)
		.arg("detail", format!("{}: {}", first.subject, first.text))
		.detail(all.join("\n")));
	}
	Ok(packaged)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn remix_texts_are_named_by_component_and_file() {
		let facts = RecipeFacts {
			user_components: vec![remix_licence::UserComponent {
				id: "quill".to_string(),
				licence_files: vec!["LICENSE-MIT".to_string(), "LICENSE-APACHE".to_string()],
				..Default::default()
			}],
			..Default::default()
		};
		assert_eq!(
			remix_text_names(&facts),
			[
				"LICENSES/quill-LICENSE-MIT",
				"LICENSES/quill-LICENSE-APACHE"
			]
		);
	}

	#[test]
	fn the_disc_notices_gain_the_remix_texts_from_the_package() {
		let dir = tempfile::tempdir().unwrap();
		let package = dir.path().join("package");
		let notices = dir.path().join("notices");
		std::fs::create_dir_all(package.join("LICENSES")).unwrap();
		std::fs::create_dir_all(&notices).unwrap();
		std::fs::write(package.join("LICENSES/quill-LICENSE-MIT"), b"mit").unwrap();
		let facts = RecipeFacts {
			user_components: vec![remix_licence::UserComponent {
				id: "quill".to_string(),
				licence_files: vec!["LICENSE-MIT".to_string(), "LICENSE-GONE".to_string()],
				..Default::default()
			}],
			..Default::default()
		};
		add_remix_texts(&facts, &package, &notices).unwrap();
		assert_eq!(
			std::fs::read(notices.join("LICENSES/quill-LICENSE-MIT")).unwrap(),
			b"mit"
		);
		assert!(
			std::fs::read(notices.join("LICENSES/quill-LICENSE-GONE"))
				.unwrap()
				.is_empty()
		);
	}

	#[test]
	fn warnings_end_with_the_not_legal_advice_line() {
		assert!(plain_warnings(&[]).starts_with("No warnings.\n"));
		let text = plain_warnings(&[Finding {
			code: "WARN-CONTACT",
			subject: "remix.contact".to_string(),
			text: "No contact.".to_string(),
		}]);
		assert!(text.starts_with("WARN-CONTACT remix.contact: No contact.\n"));
		assert!(text.trim_end().ends_with("It is not legal advice."));
	}
}
