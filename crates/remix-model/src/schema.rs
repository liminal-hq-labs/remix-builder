// The recipe schema the engine prints, read for validation and table order.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The schema document (`remix-engine schema --json`, `docs/briefs/engine/INTERFACES.md`).
//!
//! `remix-model` embeds the committed copy so the app edits without spawning the engine (RMX-71).
//! The rules live in the engine; this module reads what the document says: which keys exist,
//! their types and limits, the base kinds and kit features each needs, and the order of tables.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::error::ModelError;

/// How a key sits in the recipe.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyKind {
	/// One value in a table.
	#[default]
	Value,
	/// An array of tables (`[[files]]`).
	ArrayTable,
}

/// A key, or a field of an array-table key.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct KeySpec {
	/// The dotted key, or the field's name.
	pub key: String,
	/// Value or array-table.
	#[serde(default)]
	pub kind: KeyKind,
	/// `string`, `bool`, `int`, `enum`, `path`, `list` or `sha256`.
	#[serde(default, rename = "type")]
	pub ty: Option<String>,
	/// The choices of an `enum`.
	#[serde(default)]
	pub choices: Vec<String>,
	/// The default value.
	#[serde(default)]
	pub default: Option<Value>,
	/// The smallest `int`.
	#[serde(default)]
	pub min: Option<i64>,
	/// The largest `int`, or the longest `string`.
	#[serde(default)]
	pub max: Option<i64>,
	/// A regular expression a `string` must match whole.
	#[serde(default)]
	pub pattern: Option<String>,
	/// The element type of a `list`.
	#[serde(default)]
	pub of: Option<Value>,
	/// The fields of an array-table key.
	#[serde(default)]
	pub fields: Vec<KeySpec>,
	/// How a child's list merges with the base's.
	#[serde(default)]
	pub merge: Option<String>,
	/// The field that names one entry of an array-table key.
	#[serde(default)]
	pub identity: Option<String>,
	/// A field's `required`.
	#[serde(default)]
	pub required: bool,
	/// The base kinds the key applies to.
	#[serde(default)]
	pub bases: Vec<String>,
	/// The kit features the key needs.
	#[serde(default)]
	pub needs: Vec<String>,
	/// Applies to the test install CD and the `v86` image only.
	#[serde(default)]
	pub test_only: bool,
	/// A `path` key's folder: the value must be written `<under>/name`, in that subfolder.
	#[serde(default)]
	pub under: Option<String>,
	/// Enum values the engine does not offer yet, each with the reason.
	#[serde(default)]
	pub unavailable: BTreeMap<String, String>,
	/// Kit features an enum value needs on top of `needs`.
	#[serde(default)]
	pub needs_by_value: BTreeMap<String, Vec<String>>,
	/// Which block of the lock holds it.
	#[serde(default)]
	pub lock: Option<String>,
	/// One line for people.
	#[serde(default)]
	pub summary: Option<String>,
}

impl KeySpec {
	/// The type of a `list`'s elements (`string` when the schema does not say).
	pub fn element_type(&self) -> String {
		match &self.of {
			Some(Value::String(name)) => name.clone(),
			Some(Value::Object(map)) => map
				.get("type")
				.and_then(Value::as_str)
				.unwrap_or("string")
				.to_string(),
			_ => "string".to_string(),
		}
	}

	/// The field that names one entry of an array-table key. The schema's `identity` when it
	/// carries one; otherwise the engine's own choice: `destination` for `files`, `id` for
	/// `components` and `name` for the rest.
	pub fn identity_field(&self) -> String {
		if let Some(identity) = &self.identity {
			return identity.clone();
		}
		match self.key.as_str() {
			"files" => "destination",
			"components" => "id",
			_ => "name",
		}
		.to_string()
	}

	/// The field called `name` of an array-table key.
	pub fn field(&self, name: &str) -> Option<&KeySpec> {
		self.fields.iter().find(|field| field.key == name)
	}

	/// The key split into its table path and its last segment (`a.b.c` is `["a","b"]` and `c`).
	pub fn split(&self) -> (Vec<&str>, &str) {
		split_key(&self.key)
	}
}

/// Splits a dotted key into table path and last segment.
pub fn split_key(key: &str) -> (Vec<&str>, &str) {
	let mut parts: Vec<&str> = key.split('.').collect();
	let last = parts.pop().unwrap_or("");
	(parts, last)
}

/// A trim profile of the schema's top-level `trim` object.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TrimProfile {
	/// `full` or `compact`.
	pub id: String,
	/// Its name.
	#[serde(default)]
	pub title: String,
	/// One line for people.
	#[serde(default)]
	pub summary: String,
	/// The groups it leaves off.
	#[serde(default)]
	pub groups: Vec<String>,
}

/// A user group of the schema's top-level `trim` object.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TrimGroup {
	/// `games`, `gecko` and so on.
	pub id: String,
	/// Its name.
	#[serde(default)]
	pub title: String,
	/// What it is, one line.
	#[serde(default)]
	pub summary: String,
	/// The kit features it needs; a kit that lacks one cannot leave the group off.
	#[serde(default)]
	pub needs: Vec<String>,
	/// An add-on Setup installs from its own installer (Gecko, WineVDM): see `docs/trim.md`.
	#[serde(default)]
	pub addon: bool,
	/// What the group is worth on the installed system, in bytes.
	#[serde(default)]
	pub installed_bytes: u64,
	/// What it is worth in the `v86` image's parts, in bytes.
	#[serde(default)]
	pub parts_bytes: u64,
}

/// The schema's top-level `trim` object (WP-RMX-14a): what the app lists.
#[derive(Clone, Debug, Default, Deserialize)]
pub struct TrimData {
	/// The profiles, `full` first.
	#[serde(default)]
	pub profiles: Vec<TrimProfile>,
	/// The user groups.
	#[serde(default)]
	pub groups: Vec<TrimGroup>,
}

#[derive(Deserialize)]
struct Document {
	schema: u32,
	#[serde(default)]
	engine: Value,
	#[serde(default)]
	base_kinds: Vec<String>,
	keys: Vec<KeySpec>,
	#[serde(default)]
	trim: TrimData,
}

/// The recipe schema.
#[derive(Clone, Debug)]
pub struct Schema {
	/// The document's own version.
	pub version: u32,
	/// The engine that wrote it.
	pub engine: Value,
	/// The base kinds the engine knows.
	pub base_kinds: Vec<String>,
	/// Every key, in the canonical table order.
	pub keys: Vec<KeySpec>,
	/// The trim profiles and groups (empty for a schema from before WP-RMX-14a).
	pub trim: TrimData,
	sha256: String,
}

impl Schema {
	/// The schema committed with the engine, `engine/schema/recipe-schema.json` (RMX-71). It is
	/// read from the repository's own path: the workspace is never published, as `build.rs` also
	/// reads `patterns/` from outside the crate. A test keeps it equal to what the engine prints.
	pub fn embedded() -> Schema {
		const TEXT: &str = include_str!("../../../engine/schema/recipe-schema.json");
		Schema::from_json(TEXT).expect("the embedded schema is valid")
	}

	/// Reads a schema document.
	pub fn from_json(text: &str) -> Result<Schema, ModelError> {
		let document: Document = serde_json::from_str(text)
			.map_err(|error| ModelError::invalid("schema", error.to_string()))?;
		if document.schema != 1 {
			return Err(ModelError::invalid(
				"schema",
				format!(
					"schema document version {} is not supported",
					document.schema
				),
			));
		}
		Ok(Schema {
			version: document.schema,
			engine: document.engine,
			base_kinds: document.base_kinds,
			keys: document.keys,
			trim: document.trim,
			sha256: hex::encode(Sha256::digest(text.as_bytes())),
		})
	}

	/// The SHA-256 of the document's bytes, as written to `.remix/schema.sha256`.
	pub fn sha256(&self) -> &str {
		&self.sha256
	}

	/// The key called `key`.
	pub fn key(&self, key: &str) -> Option<&KeySpec> {
		self.keys.iter().find(|spec| spec.key == key)
	}

	/// The tables in the order `remix.toml` is written in: `recipe`, `base`, then each table of
	/// the schema where its first key appears.
	pub fn table_order(&self) -> Vec<String> {
		let mut order = vec!["recipe".to_string(), "base".to_string()];
		for spec in &self.keys {
			let first = spec.key.split('.').next().unwrap_or("").to_string();
			if !order.contains(&first) {
				order.push(first);
			}
		}
		order
	}

	/// The base kinds a key's `bases` do not list, as a reason, or `None` when it applies.
	pub fn unsupported_by_base(&self, spec: &KeySpec, base_kind: &str) -> Option<String> {
		(!spec.bases.iter().any(|kind| kind == base_kind))
			.then(|| format!("this base ({base_kind}) cannot apply it"))
	}

	/// Why an enum `value` of `spec` cannot be used: the engine does not offer it yet, or the
	/// kit lacks a feature that value needs (`features` is `None` when no kit is known).
	pub fn unsupported_value(
		&self,
		spec: &KeySpec,
		value: &str,
		features: Option<&BTreeSet<String>>,
	) -> Option<String> {
		if let Some(reason) = spec.unavailable.get(value) {
			return Some(format!("\"{value}\" is not available: {reason}"));
		}
		let features = features?;
		spec.needs_by_value
			.get(value)?
			.iter()
			.find(|need| !features.contains(*need))
			.map(|need| format!("\"{value}\" needs the {need} feature, which the kit lacks"))
	}

	/// The first of a key's `needs` the kit's `features` lack, as a reason.
	pub fn unsupported_by_kit(
		&self,
		spec: &KeySpec,
		features: &BTreeSet<String>,
	) -> Option<String> {
		spec.needs
			.iter()
			.find(|need| !features.contains(*need))
			.map(|need| format!("the kit lacks the {need} feature it needs"))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_embedded_schema_reads() {
		let schema = Schema::embedded();
		assert_eq!(schema.base_kinds, vec!["afterglow-fork"]);
		assert_eq!(schema.sha256().len(), 64);
		let scheme = schema.key("appearance.scheme").unwrap();
		assert_eq!(scheme.ty.as_deref(), Some("enum"));
		assert_eq!(scheme.choices.len(), 10);
		assert!(scheme.choices.contains(&"indigo-light".to_string()));
		let files = schema.key("files").unwrap();
		assert_eq!(files.kind, KeyKind::ArrayTable);
		assert_eq!(files.identity_field(), "destination");
		let source = files.field("source").unwrap();
		assert!(source.required);
		assert_eq!(source.under.as_deref(), Some("files"));
		assert_eq!(schema.key("components").unwrap().identity_field(), "id");
		assert_eq!(schema.key("shortcuts").unwrap().identity_field(), "name");
	}

	#[test]
	fn table_order_follows_the_keys() {
		let order = Schema::embedded().table_order();
		assert_eq!(&order[..4], ["recipe", "base", "remix", "appearance"]);
		assert!(
			order.iter().position(|table| table == "files")
				> order.iter().position(|table| table == "iso")
		);
	}

	#[test]
	fn the_same_text_gives_the_same_digest() {
		assert_eq!(Schema::embedded().sha256(), Schema::embedded().sha256());
	}

	#[test]
	fn a_bad_document_is_refused() {
		assert!(Schema::from_json("{}").is_err());
		assert!(Schema::from_json(r#"{"schema":2,"keys":[]}"#).is_err());
	}

	#[test]
	fn needs_and_bases_are_reported() {
		let schema = Schema::embedded();
		let contrast = schema.key("typography.contrast").unwrap();
		let features: BTreeSet<String> = ["themes-10".to_string()].into();
		assert!(schema.unsupported_by_kit(contrast, &features).is_some());
		let scheme = schema.key("appearance.scheme").unwrap();
		assert!(schema.unsupported_by_kit(scheme, &features).is_none());
		assert!(
			schema
				.unsupported_by_base(scheme, "afterglow-fork")
				.is_none()
		);
		assert!(schema.unsupported_by_base(scheme, "other-base").is_some());
	}

	#[test]
	fn unavailable_and_value_needs_are_reported() {
		let schema = Schema::embedded();
		let face = schema.key("typography.ui_face").unwrap();
		assert!(
			schema
				.unsupported_value(face, "adwaita-sans", None)
				.unwrap()
				.contains("Adwaita Sans")
		);
		assert!(
			schema
				.unsupported_value(face, "afterglow-ui", None)
				.is_none()
		);
		let distribution = schema.key("remix.distribution").unwrap();
		let none: BTreeSet<String> = BTreeSet::new();
		assert!(
			schema
				.unsupported_value(distribution, "public", Some(&none))
				.is_some()
		);
		assert!(
			schema
				.unsupported_value(distribution, "private", Some(&none))
				.is_none()
		);
		assert!(
			schema
				.unsupported_value(distribution, "public", None)
				.is_none()
		);
	}

	/// The embedded copy is what the engine prints. Skipped when `python3` is not installed.
	#[test]
	fn the_embedded_schema_is_what_the_engine_prints() {
		if cfg!(windows) {
			// The engine imports POSIX-only modules (fcntl, resource), so it does not start there.
			eprintln!("SKIPPED on Windows: the engine does not run there (docs/engine.md, Hosts)");
			return;
		}
		let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
		let output = match std::process::Command::new("python3")
			.args(["-P", "-m", "remix_engine", "schema", "--json"])
			.env("PYTHONPATH", root.join("engine/src"))
			.output()
		{
			Ok(output) => output,
			Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
			Err(error) => panic!("python3 did not start: {error}"),
		};
		assert!(
			output.status.success(),
			"the engine's schema command failed: {}",
			String::from_utf8_lossy(&output.stderr)
		);
		let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
		let committed: Value =
			serde_json::from_str(include_str!("../../../engine/schema/recipe-schema.json"))
				.unwrap();
		assert_eq!(
			printed, committed,
			"engine/schema/recipe-schema.json is out of date; rewrite it with `remix-engine schema --json`"
		);
	}
}
