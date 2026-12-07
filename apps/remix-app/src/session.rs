// An open remix folder: every edit is one `remix-model` transaction with the argv the CLI would journal.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The open remix (RMX-8). The app edits the folder in-process through `remix-model`, one
//! [`RemixFolder::transaction`] per control change, each with the canonical argument vector the command line
//! would journal, so the folder is the CLI's byte for byte (the parity test replays the journal with `remix`).
//! Undo and redo restore a [`Snapshot`], the journal included, so an undone edit leaves no entry behind.
//!
//! Nothing here needs the toolkit, so it is tested without a window.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use remix_model::schema::KeyKind;
use remix_model::{
	BaseSpec, ComponentSpec, InitOptions, ItemKind, ModelError, Pattern, RemixFolder,
	SafetyContext, Schema, ShortcutSpec, Snapshot, hash_file,
};
use toml_edit::{Item, Value};

/// Whether a key can be set on this folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Avail {
	/// It can.
	Ready,
	/// The schema has no such key, or the base cannot apply it.
	Missing,
	/// The kit lacks a feature the key needs.
	Needs(String),
	/// The key needs a feature and no kit is cached to check it against.
	Unchecked,
}

struct Step {
	snapshot: Snapshot,
	label: String,
}

/// An open remix.
pub struct Session {
	folder: RemixFolder,
	undo: Vec<Step>,
	redo: Vec<Step>,
	features: Option<BTreeSet<String>>,
}

/// A path made absolute and tidied (`.` and `..` folded away) without resolving links, as the CLI journals it.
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

fn argv(words: &[&str]) -> Vec<String> {
	words.iter().map(|word| word.to_string()).collect()
}

fn option(words: &mut Vec<String>, name: &str, value: Option<&str>) {
	if let Some(value) = value {
		words.push(name.to_string());
		words.push(value.to_string());
	}
}

fn item_text(item: &Item) -> Option<String> {
	match item {
		Item::Value(Value::String(text)) => Some(text.value().clone()),
		Item::Value(Value::Boolean(flag)) => Some(flag.value().to_string()),
		Item::Value(Value::Integer(number)) => Some(number.value().to_string()),
		_ => None,
	}
}

fn default_text(value: &serde_json::Value) -> String {
	match value {
		serde_json::Value::String(text) => text.clone(),
		serde_json::Value::Null => String::new(),
		other => other.to_string(),
	}
}

impl Session {
	fn wrap(mut folder: RemixFolder) -> Session {
		let _ = folder.load_kit_features();
		let features = folder.base().kit_path.as_ref().and_then(|path| {
			remix_model::kit::KitFiles::open(path)
				.ok()
				.map(|kit| kit.features())
		});
		Session {
			folder,
			undo: Vec::new(),
			redo: Vec::new(),
			features,
		}
	}

	/// Opens the remix folder at `dir` with the embedded schema.
	pub fn open(dir: &Path) -> Result<Session, ModelError> {
		RemixFolder::open(dir).map(Session::wrap)
	}

	/// Opens the remix folder at `dir` against another schema (the engine's own file, in a test).
	pub fn open_with(dir: &Path, schema: std::sync::Arc<Schema>) -> Result<Session, ModelError> {
		RemixFolder::open_with(dir, schema).map(Session::wrap)
	}

	/// Makes a remix folder from `pattern` on the base disc `iso`, as `remix init` does (no engine probe: the kind is
	/// checked at build). The first journal entry is the `init` command.
	pub fn create(
		dir: &Path,
		pattern: &Pattern,
		iso: &Path,
		title: &str,
		safety: &SafetyContext,
	) -> Result<Session, ModelError> {
		let iso = absolute(iso);
		if !iso.is_file() {
			return Err(ModelError::FileMissing { path: iso });
		}
		if let Some(need) = pattern.unmet_need(None) {
			return Err(ModelError::PatternNeeds {
				pattern: pattern.id.clone(),
				needs: need.to_string(),
			});
		}
		let target = remix_model::safe::resolve(dir);
		let (iso_sha256, _) = hash_file(&iso)?;
		let base = BaseSpec {
			kind: "afterglow-fork".to_string(),
			iso_path: iso.clone(),
			iso_sha256,
			kit_path: None,
			kit_sha256: None,
		};
		let words = vec![
			"init".to_string(),
			".".to_string(),
			"--pattern".to_string(),
			pattern.id.clone(),
			"--base-iso".to_string(),
			iso.to_string_lossy().to_string(),
			"--title".to_string(),
			title.to_string(),
		];
		let schema = Schema::embedded();
		RemixFolder::init_with(
			&target,
			pattern,
			base,
			&schema,
			safety,
			InitOptions {
				title: title.to_string(),
				argv: Some(words),
			},
		)
		.map(Session::wrap)
	}

	/// The folder.
	pub fn folder(&self) -> &RemixFolder {
		&self.folder
	}

	/// The folder's path.
	pub fn root(&self) -> &Path {
		self.folder.root()
	}

	/// The remix's title.
	pub fn title(&self) -> String {
		let title = self.string("remix.title");
		if title.is_empty() {
			self.folder
				.root()
				.file_name()
				.map(|name| name.to_string_lossy().to_string())
				.unwrap_or_default()
		} else {
			title
		}
	}

	/// The kit's features, when a kit is cached.
	pub fn features(&self) -> Option<&BTreeSet<String>> {
		self.features.as_ref()
	}

	/// The schema's trim profiles and groups (S5).
	pub fn trim_data(&self) -> &remix_model::schema::TrimData {
		&self.folder.schema().trim
	}

	/// The `[trim]` keys and the target as they stand now.
	pub fn trim_choice(&self) -> remix_model::trim::TrimChoice {
		remix_model::trim::TrimChoice {
			profile: self.string("trim.profile"),
			remove: self.list("trim.remove"),
			keep: self.list("trim.keep"),
			target: self.string("remix.target"),
		}
	}

	/// Whether the schema has `key`.
	pub fn has_key(&self, key: &str) -> bool {
		self.folder.schema().key(key).is_some()
	}

	/// The first of `keys` the schema has: how a screen follows a schema that renames a key.
	pub fn first_key<'a>(&self, keys: &[&'a str]) -> Option<&'a str> {
		keys.iter().copied().find(|key| self.has_key(key))
	}

	/// The choices of an `enum` key.
	pub fn choices(&self, key: &str) -> Vec<String> {
		self.folder
			.schema()
			.key(key)
			.map(|spec| spec.choices.clone())
			.unwrap_or_default()
	}

	/// The most characters a `string` key takes, or the largest `int`.
	pub fn max(&self, key: &str) -> Option<i64> {
		self.folder.schema().key(key).and_then(|spec| spec.max)
	}

	/// Whether `key` can be set, and if not why.
	pub fn avail(&self, key: &str) -> Avail {
		let schema = self.folder.schema();
		let Some(spec) = schema.key(key) else {
			return Avail::Missing;
		};
		if schema
			.unsupported_by_base(spec, &self.folder.base().kind)
			.is_some()
		{
			return Avail::Missing;
		}
		if spec.needs.is_empty() {
			return Avail::Ready;
		}
		match &self.features {
			None => Avail::Unchecked,
			Some(features) => spec
				.needs
				.iter()
				.find(|need| !features.contains(*need))
				.map_or(Avail::Ready, |need| Avail::Needs(need.clone())),
		}
	}

	/// The value of `key` as text: what the recipe says, else the schema's default, else empty.
	pub fn string(&self, key: &str) -> String {
		if let Some(text) = self.folder.get(key).as_ref().and_then(item_text) {
			return text;
		}
		self.folder
			.schema()
			.key(key)
			.and_then(|spec| spec.default.as_ref())
			.map(default_text)
			.unwrap_or_default()
	}

	/// Whether the recipe sets `key` itself.
	pub fn is_set(&self, key: &str) -> bool {
		self.folder.get(key).is_some()
	}

	/// The value of a `bool` key.
	pub fn flag(&self, key: &str) -> bool {
		self.string(key) == "true"
	}

	/// The value of a `list` key.
	pub fn list(&self, key: &str) -> Vec<String> {
		match self.folder.get(key) {
			Some(Item::Value(Value::Array(array))) => array
				.iter()
				.filter_map(|value| value.as_str().map(str::to_string))
				.collect(),
			_ => Vec::new(),
		}
	}

	/// The entries of an array-of-tables key such as `files` or `wallpapers.extra`, each as its text fields.
	pub fn entries(&self, key: &str) -> Vec<BTreeMap<String, String>> {
		let Ok(document) = self.folder.document() else {
			return Vec::new();
		};
		let mut table: &dyn toml_edit::TableLike = document.as_table();
		let mut parts = key.split('.').peekable();
		while let Some(part) = parts.next() {
			let Some(item) = table.get(part) else {
				return Vec::new();
			};
			if parts.peek().is_none() {
				return item
					.as_array_of_tables()
					.map(|array| {
						array
							.iter()
							.map(|entry| {
								entry
									.iter()
									.filter_map(|(name, item)| {
										item_text(item).map(|text| (name.to_string(), text))
									})
									.collect()
							})
							.collect()
					})
					.unwrap_or_default();
			}
			match item.as_table_like() {
				Some(next) => table = next,
				None => return Vec::new(),
			}
		}
		Vec::new()
	}

	/// The journal's commands as `remix …` lines.
	pub fn commands(&self) -> Vec<String> {
		self.folder
			.journal()
			.map(|journal| {
				journal
					.entries
					.iter()
					.map(|entry| format!("remix {}", shell_join(&entry.argv)))
					.collect()
			})
			.unwrap_or_default()
	}

	/// How many edits can be undone.
	pub fn undo_depth(&self) -> usize {
		self.undo.len()
	}

	/// The label of the edit Undo would take back.
	pub fn undo_label(&self) -> Option<&str> {
		self.undo.last().map(|step| step.label.as_str())
	}

	/// The label of the edit Redo would put back.
	pub fn redo_label(&self) -> Option<&str> {
		self.redo.last().map(|step| step.label.as_str())
	}

	fn edit<T>(
		&mut self,
		words: Vec<String>,
		run: impl FnOnce(&mut remix_model::Tx) -> Result<T, ModelError>,
	) -> Result<T, ModelError> {
		let snapshot = self.folder.snapshot();
		let label = words.iter().take(3).cloned().collect::<Vec<_>>().join(" ");
		let value = self.folder.transaction(words, run)?;
		self.undo.push(Step { snapshot, label });
		self.redo.clear();
		Ok(value)
	}

	/// `remix set KEY VALUE`.
	pub fn set(&mut self, key: &str, value: &str) -> Result<(), ModelError> {
		if self.string(key) == value && self.is_set(key) {
			return Ok(());
		}
		let words = argv(&["set", key, value]);
		self.edit(words, |tx| tx.set(key, value)).map(|_| ())
	}

	/// `remix set KEY a,b,c` for a list key, or `remix unset KEY` when the list is empty (and does nothing when it is
	/// already empty and unset), as the command line does.
	pub fn set_list(&mut self, key: &str, values: &[String]) -> Result<(), ModelError> {
		if values.is_empty() {
			return if self.is_set(key) {
				self.unset(key)
			} else {
				Ok(())
			};
		}
		self.set(key, &values.join(","))
	}

	/// `remix unset KEY`.
	pub fn unset(&mut self, key: &str) -> Result<(), ModelError> {
		let words = argv(&["unset", key]);
		self.edit(words, |tx| tx.unset(key)).map(|_| ())
	}

	/// `remix add file SRC DEST [--component ID]`.
	pub fn add_file(
		&mut self,
		src: &Path,
		dest: &str,
		component: Option<&str>,
	) -> Result<(), ModelError> {
		let src = absolute(src);
		let mut words = argv(&["add", "file"]);
		words.push(src.to_string_lossy().to_string());
		words.push(dest.to_string());
		option(&mut words, "--component", component);
		self.edit(words, |tx| tx.add_file(&src, dest, component))
			.map(|_| ())
	}

	/// `remix add wallpaper IMAGE --name N [--component ID] [--default]`; `bmp` is the picture's 24-bit BMP bytes.
	pub fn add_wallpaper(
		&mut self,
		image: &Path,
		bmp: &[u8],
		name: &str,
		component: Option<&str>,
		default: bool,
	) -> Result<(), ModelError> {
		let image = absolute(image);
		let mut words = argv(&["add", "wallpaper"]);
		words.push(image.to_string_lossy().to_string());
		words.push("--name".to_string());
		words.push(name.to_string());
		if let Some(component) = component {
			words.push("--component".to_string());
			words.push(component.to_string());
		}
		if default {
			words.push("--default".to_string());
		}
		self.edit(words, |tx| {
			tx.add_wallpaper(&image, bmp, name, component, default)
		})
		.map(|_| ())
	}

	/// `remix add shortcut NAME TARGET [--arguments A] [--icon I] [--working-dir D]`.
	pub fn add_shortcut(&mut self, mut spec: ShortcutSpec) -> Result<(), ModelError> {
		spec.icon = spec.icon.map(|path| absolute(&path));
		let mut words = argv(&["add", "shortcut", &spec.name, &spec.target]);
		option(&mut words, "--arguments", spec.arguments.as_deref());
		let icon = spec
			.icon
			.as_ref()
			.map(|path| path.to_string_lossy().to_string());
		option(&mut words, "--icon", icon.as_deref());
		option(&mut words, "--working-dir", spec.working_dir.as_deref());
		self.edit(words, |tx| tx.add_shortcut(spec)).map(|_| ())
	}

	/// `remix add startup NAME COMMAND`.
	pub fn add_startup(&mut self, name: &str, command: &str) -> Result<(), ModelError> {
		let words = argv(&["add", "startup", name, command]);
		self.edit(words, |tx| tx.add_startup(name, command))
			.map(|_| ())
	}

	/// `remix add component ID [--name …] [--licence …] [--copyright …] [--licence-file …] [--source …]`.
	pub fn add_component(&mut self, mut spec: ComponentSpec) -> Result<(), ModelError> {
		spec.licence_file = spec.licence_file.map(|path| absolute(&path));
		let mut words = argv(&["add", "component", &spec.id]);
		option(&mut words, "--name", spec.name.as_deref());
		option(&mut words, "--licence", spec.licence.as_deref());
		option(&mut words, "--copyright", spec.copyright.as_deref());
		let text = spec
			.licence_file
			.as_ref()
			.map(|path| path.to_string_lossy().to_string());
		option(&mut words, "--licence-file", text.as_deref());
		option(&mut words, "--source", spec.source.as_deref());
		option(&mut words, "--source-note", spec.source_note.as_deref());
		option(&mut words, "--homepage", spec.homepage.as_deref());
		self.edit(words, |tx| tx.upsert_component(spec)).map(|_| ())
	}

	/// `remix licences declare PATH --component ID`: the file or wallpaper `key` belongs to a component.
	pub fn declare(&mut self, key: &str, component: &str) -> Result<(), ModelError> {
		let words = argv(&["licences", "declare", key, "--component", component]);
		self.edit(words, |tx| tx.set_component_of(key, Some(component)))
			.map(|_| ())
	}

	/// `remix licences include ID` or `remix licences exclude ID`: whether the source is packaged. `order` is the catalogue's
	/// order, which the list in the recipe keeps.
	pub fn package_source(
		&mut self,
		order: &[String],
		id: &str,
		on: bool,
	) -> Result<(), ModelError> {
		let current = self.list("sources.include");
		let list: Vec<String> = if on {
			order
				.iter()
				.filter(|known| current.contains(known) || known.as_str() == id)
				.cloned()
				.collect()
		} else {
			current
				.iter()
				.filter(|known| known.as_str() != id)
				.cloned()
				.collect()
		};
		if list == current {
			return Ok(());
		}
		let words = argv(&["licences", if on { "include" } else { "exclude" }, id]);
		let array = format!(
			"[{}]",
			list.iter()
				.map(|id| format!("\"{id}\""))
				.collect::<Vec<_>>()
				.join(", ")
		);
		self.edit(words, |tx| tx.set("sources.include", &array))
			.map(|_| ())
	}

	/// `remix remove KIND NAME`.
	pub fn remove(&mut self, kind: ItemKind, name: &str) -> Result<(), ModelError> {
		let word = match kind {
			ItemKind::File => "file",
			ItemKind::Wallpaper => "wallpaper",
			ItemKind::Shortcut => "shortcut",
			ItemKind::Startup => "startup",
			ItemKind::Component => "component",
		};
		let words = argv(&["remove", word, name]);
		self.edit(words, |tx| tx.remove(kind, name)).map(|_| ())
	}

	/// Takes back the last edit; its label, or `None` when there is nothing to undo.
	pub fn undo(&mut self) -> Result<Option<String>, ModelError> {
		let Some(step) = self.undo.pop() else {
			return Ok(None);
		};
		let now = self.folder.snapshot();
		self.folder.restore(step.snapshot)?;
		let label = step.label.clone();
		self.redo.push(Step {
			snapshot: now,
			label: step.label,
		});
		Ok(Some(label))
	}

	/// Puts back the edit Undo took; its label, or `None`.
	pub fn redo(&mut self) -> Result<Option<String>, ModelError> {
		let Some(step) = self.redo.pop() else {
			return Ok(None);
		};
		let now = self.folder.snapshot();
		self.folder.restore(step.snapshot)?;
		let label = step.label.clone();
		self.undo.push(Step {
			snapshot: now,
			label: step.label,
		});
		Ok(Some(label))
	}

	/// Whether `key` is a list of tables.
	pub fn is_table_list(&self, key: &str) -> bool {
		self.folder
			.schema()
			.key(key)
			.is_some_and(|spec| spec.kind == KeyKind::ArrayTable)
	}
}

/// Words joined into one shell line, quoting what needs it.
pub fn shell_join(words: &[String]) -> String {
	words
		.iter()
		.map(|word| {
			let plain = !word.is_empty()
				&& word
					.chars()
					.all(|c| c.is_ascii_alphanumeric() || "-_./=:@%+,".contains(c));
			if plain {
				word.clone()
			} else {
				format!("'{}'", word.replace('\'', "'\\''"))
			}
		})
		.collect::<Vec<_>>()
		.join(" ")
}
