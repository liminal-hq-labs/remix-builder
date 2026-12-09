// The inventory the engine writes (INTERFACES.md `inventory.json`), read by the checker.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The types of `inventory.json`, written to match INTERFACES.md; a difference is a bug here.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The schema number this reader understands.
pub const SCHEMA: u32 = 1;

/// Where a component comes from. `Remix` is the user's; every other is the tool's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
	/// ReactOS itself.
	Reactos,
	/// Wine-derived code shipped separately.
	Wine,
	/// WineVDM (otvdm).
	Winevdm,
	/// Wine Gecko.
	WineGecko,
	/// Droid fonts.
	Droid,
	/// The Afterglow fork's own work.
	AfterglowFork,
	/// The Afterglow themes.
	AfterglowThemes,
	/// The Afterglow screen savers.
	AfterglowSavers,
	/// Porchlight.
	AfterglowPorchlight,
	/// Afterfetch.
	Afterfetch,
	/// The Afterglow UI font.
	AfterglowUiFont,
	/// The user's own.
	Remix,
}

/// One component of the remix: a body of files with one licence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
	/// The stable id.
	pub id: String,
	/// The name people read.
	pub name: String,
	/// Where it comes from.
	pub origin: Origin,
	/// A version or pin.
	#[serde(default)]
	pub version: Option<String>,
	/// An SPDX expression, free text, or `undeclared`.
	pub licence: String,
	/// File names in `LICENSES/`.
	#[serde(default)]
	pub licence_texts: Vec<String>,
	/// The copyright line.
	#[serde(default)]
	pub copyright: Option<String>,
	/// Where the corresponding source is, or `included:source/<file>`.
	#[serde(default)]
	pub source: Option<String>,
	/// Globs over disc paths and installed paths, matched without regard to case.
	#[serde(default)]
	pub paths: Vec<String>,
	/// Credits, as the engine wrote them.
	#[serde(default)]
	pub credits: Vec<serde_json::Value>,
	/// `false` for a user component without a licence.
	#[serde(default = "yes")]
	pub declared: bool,
}

fn yes() -> bool {
	true
}

impl Component {
	/// Whether the component is the user's, so only warnings apply to it.
	pub fn is_user(&self) -> bool {
		self.origin == Origin::Remix
	}
}

/// A path that more than one glob matches, and the component that wins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileOwner {
	/// The path, as on the disc or installed.
	pub path: String,
	/// The id of the winning component.
	pub component: String,
}

/// `inventory.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
	/// Always 1.
	pub schema: u32,
	/// `checkout` or `table`.
	#[serde(default)]
	pub from: String,
	/// Every component.
	pub components: Vec<Component>,
	/// Which component wins where globs overlap.
	#[serde(default)]
	pub files: Vec<FileOwner>,
	/// The user's files with no licence declared, as the folder paths they came from (the engine
	/// writes `{"path", "source", "group"}`; a bare string is read too).
	#[serde(default, deserialize_with = "undeclared_sources")]
	pub undeclared: Vec<String>,
}

/// Reads `undeclared`: each entry is a string, or the engine's object, whose `source` (the file's
/// place in the remix folder, as `WARN-UNDECLARED` names it) is kept, else its `path`.
fn undeclared_sources<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
	D: serde::Deserializer<'de>,
{
	#[derive(Deserialize)]
	#[serde(untagged)]
	enum Entry {
		Text(String),
		Object {
			#[serde(default)]
			source: Option<String>,
			#[serde(default)]
			path: Option<String>,
		},
	}
	let entries = Vec::<Entry>::deserialize(deserializer)?;
	entries
		.into_iter()
		.map(|entry| match entry {
			Entry::Text(text) => Ok(text),
			Entry::Object { source, path } => source
				.or(path)
				.ok_or_else(|| serde::de::Error::custom("an undeclared entry names no file")),
		})
		.collect()
}

/// Why an inventory could not be read.
#[derive(Debug)]
pub enum InventoryError {
	/// The text is not the JSON of an inventory.
	Json(serde_json::Error),
	/// The schema number is not one this reader knows.
	Schema(u32),
}

impl fmt::Display for InventoryError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		match self {
			InventoryError::Json(error) => write!(f, "inventory.json is not readable: {error}"),
			InventoryError::Schema(n) => write!(
				f,
				"inventory.json has schema {n}; this reader knows {SCHEMA}"
			),
		}
	}
}

impl std::error::Error for InventoryError {}

impl Inventory {
	/// Reads `inventory.json` text.
	pub fn from_json(text: &str) -> Result<Inventory, InventoryError> {
		let inventory: Inventory = serde_json::from_str(text).map_err(InventoryError::Json)?;
		if inventory.schema != SCHEMA {
			return Err(InventoryError::Schema(inventory.schema));
		}
		Ok(inventory)
	}

	/// The component with this id.
	pub fn component(&self, id: &str) -> Option<&Component> {
		self.components.iter().find(|component| component.id == id)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const SAMPLE: &str = r#"{"schema":1,"from":"checkout","components":[{"id":"reactos","name":"ReactOS 0.4.16","origin":"reactos","version":"0.4.16-release 822e8647","licence":"GPL-2.0-or-later","licence_texts":["COPYING"],"copyright":"ReactOS Team and contributors","source":"https://example.invalid/","paths":["i386/**"],"credits":[],"declared":true},{"id":"mine","name":"Mine","origin":"remix","licence":"undeclared","declared":false}],"files":[{"path":"a","component":"reactos"}],"undeclared":["files/x"]}"#;

	#[test]
	fn reads_the_interfaces_shape() {
		let inventory = Inventory::from_json(SAMPLE).unwrap();
		assert_eq!(inventory.components.len(), 2);
		assert_eq!(inventory.components[0].origin, Origin::Reactos);
		assert!(inventory.components[1].is_user());
		assert!(!inventory.components[1].declared);
		assert_eq!(inventory.undeclared, ["files/x"]);
	}

	#[test]
	fn reads_the_engines_undeclared_objects() {
		let text = r#"{"schema":1,"components":[],"undeclared":[{"group":"Your files (licence not declared)","path":"C:/Sam/a.txt","source":"files/Sam/a.txt"},{"path":"C:/Sam/b.txt"},"files/c"]}"#;
		let inventory = Inventory::from_json(text).unwrap();
		assert_eq!(
			inventory.undeclared,
			["files/Sam/a.txt", "C:/Sam/b.txt", "files/c"]
		);
		assert!(Inventory::from_json(r#"{"schema":1,"components":[],"undeclared":[{}]}"#).is_err());
	}

	#[test]
	fn refuses_another_schema_and_unknown_origins() {
		assert!(matches!(
			Inventory::from_json(r#"{"schema":2,"components":[]}"#),
			Err(InventoryError::Schema(2))
		));
		assert!(
			Inventory::from_json(
				r#"{"schema":1,"components":[{"id":"x","name":"x","origin":"mystery","licence":"MIT"}]}"#
			)
			.is_err()
		);
	}

	#[test]
	fn every_origin_name_in_the_contract_parses() {
		for name in [
			"reactos",
			"wine",
			"winevdm",
			"wine-gecko",
			"droid",
			"afterglow-fork",
			"afterglow-themes",
			"afterglow-savers",
			"afterglow-porchlight",
			"afterfetch",
			"afterglow-ui-font",
			"remix",
		] {
			let text = format!(
				r#"{{"schema":1,"components":[{{"id":"x","name":"x","origin":"{name}","licence":"MIT"}}]}}"#
			);
			assert!(Inventory::from_json(&text).is_ok(), "{name}");
		}
	}
}
