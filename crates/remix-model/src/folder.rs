// The remix folder: opening it, making it, editing it in transactions and snapshotting it for undo.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`RemixFolder`] and its edits. Every edit goes through [`RemixFolder::transaction`]: the
//! closure works on a copy of the recipe and a list of pending file writes; nothing touches the
//! folder until it succeeds, when the files and the recipe are written to temporary names and
//! renamed into place and one entry is appended to the journal.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use sha2::{Digest, Sha256};
use toml_edit::{Array, DocumentMut, Item, Table, Value};

use crate::destination;
use crate::error::ModelError;
use crate::journal::{self, JournalEntry};
use crate::kit::KitFiles;
use crate::patterns::Pattern;
use crate::safe::{self, SafetyContext};
use crate::schema::{KeyKind, KeySpec, Schema};
use crate::value::{self, display};
use crate::{layout, tomledit};

const OWNED_TEXT: &str = "Written by remix. A folder with this file is one remix may write in.\n";
const RECIPE_HEADER: &str = "# A remix of Afterglow for ReactOS. Edit it with remix or by hand; comments and order are kept.\n\n";

/// The disc and kit a remix is built on (`[base]`). There is no release form until the fork has a
/// release (RMX-63).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BaseSpec {
	/// The base kind, `afterglow-fork`.
	pub kind: String,
	/// The base disc image, as given (absolute).
	pub iso_path: PathBuf,
	/// Its SHA-256, measured by `init`.
	pub iso_sha256: String,
	/// The kit made from it, when named.
	pub kit_path: Option<PathBuf>,
	/// The kit's SHA-256, when named.
	pub kit_sha256: Option<String>,
}

/// What `init` needs besides the pattern and the base.
#[derive(Clone, Debug, Default)]
pub struct InitOptions {
	/// `[remix] title`; when empty, the pattern's own `remix.title`, and when it has none, the
	/// folder's name.
	pub title: String,
	/// The command that made the folder, as the first journal entry (none writes no entry).
	pub argv: Option<Vec<String>>,
}

/// One file an edit wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRecord {
	/// The path inside the folder.
	pub path: String,
	/// Its SHA-256.
	pub sha256: String,
	/// Its size in bytes.
	pub size: u64,
}

/// One key or entry an edit changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyChange {
	/// The key, or the array-table key of an entry.
	pub key: String,
	/// What it was (the schema's default for a key not yet set), or `None`.
	pub before: Option<String>,
	/// What it is, or `None` when removed.
	pub after: Option<String>,
}

/// What one edit did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
	/// The keys and entries changed.
	pub changes: Vec<KeyChange>,
	/// The files written.
	pub files: Vec<FileRecord>,
}

/// The kinds of thing `remove` takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
	/// A `[[files]]` entry, named by its destination.
	File,
	/// A `[[wallpapers.extra]]` entry, named by its list name.
	Wallpaper,
	/// A `[[shortcuts]]` entry.
	Shortcut,
	/// A `[[startup]]` entry.
	Startup,
	/// A `[[components]]` entry, named by its id.
	Component,
}

impl ItemKind {
	/// The schema key of the array of tables.
	pub fn key(self) -> &'static str {
		match self {
			ItemKind::File => "files",
			ItemKind::Wallpaper => "wallpapers.extra",
			ItemKind::Shortcut => "shortcuts",
			ItemKind::Startup => "startup",
			ItemKind::Component => "components",
		}
	}

	/// The kind a command-line word names.
	pub fn from_word(word: &str) -> Option<ItemKind> {
		Some(match word {
			"file" => ItemKind::File,
			"wallpaper" => ItemKind::Wallpaper,
			"shortcut" => ItemKind::Shortcut,
			"startup" => ItemKind::Startup,
			"component" => ItemKind::Component,
			_ => return None,
		})
	}
}

/// A shortcut to add.
#[derive(Clone, Debug, Default)]
pub struct ShortcutSpec {
	/// Its name.
	pub name: String,
	/// What it runs.
	pub target: String,
	/// Arguments.
	pub arguments: Option<String>,
	/// An `.ico` to copy into `icons/`.
	pub icon: Option<PathBuf>,
	/// The folder it starts in.
	pub working_dir: Option<String>,
}

/// A component to add or update; only the fields given change.
#[derive(Clone, Debug, Default)]
pub struct ComponentSpec {
	/// Its id.
	pub id: String,
	/// Its name.
	pub name: Option<String>,
	/// Its licence: an SPDX expression or free text.
	pub licence: Option<String>,
	/// Its copyright line.
	pub copyright: Option<String>,
	/// A licence text to copy into `licences/<id>/`.
	pub licence_file: Option<PathBuf>,
	/// Where its source is: a URL, or `included`.
	pub source: Option<String>,
	/// A note about the source.
	pub source_note: Option<String>,
	/// Its home page.
	pub homepage: Option<String>,
}

/// A copy of a folder's recipe, journal and user files, for the app's undo.
#[derive(Clone, Debug)]
pub struct Snapshot {
	recipe: String,
	journal: Option<String>,
	files: BTreeMap<String, SnapFile>,
}

#[derive(Clone, Debug)]
enum SnapFile {
	Bytes(Vec<u8>),
	Large { sha256: String },
}

/// Files over this size are remembered by SHA-256 only in a snapshot: restoring keeps them if
/// they are still there and fails with `file.missing` if not.
const SNAPSHOT_LIMIT: u64 = 8 * 1024 * 1024;

const USER_FOLDERS: [&str; 5] = [
	layout::FILES,
	layout::WALLPAPERS,
	layout::ICONS,
	layout::REG,
	layout::LICENCES,
];

/// A remix folder.
#[derive(Clone, Debug)]
pub struct RemixFolder {
	root: PathBuf,
	recipe: String,
	schema: Arc<Schema>,
	base: BaseSpec,
	kit_features: Option<BTreeSet<String>>,
}

fn temp_name(path: &Path) -> PathBuf {
	static COUNTER: AtomicU32 = AtomicU32::new(0);
	let name = path
		.file_name()
		.map(|n| n.to_string_lossy())
		.unwrap_or_default();
	path.with_file_name(format!(
		".{name}.rmx-tmp-{}-{}",
		std::process::id(),
		COUNTER.fetch_add(1, Ordering::Relaxed)
	))
}

fn parse_doc(text: &str) -> Result<DocumentMut, ModelError> {
	text.parse().map_err(|error: toml_edit::TomlError| {
		ModelError::invalid(layout::RECIPE, error.to_string())
	})
}

/// The SHA-256 and size of a file, streamed.
pub fn hash_file(path: &Path) -> Result<(String, u64), ModelError> {
	let mut file = File::open(path).map_err(|error| ModelError::io(path, error))?;
	let mut hasher = Sha256::new();
	let mut buffer = vec![0u8; 1 << 16];
	let mut size = 0u64;
	loop {
		let read = file
			.read(&mut buffer)
			.map_err(|error| ModelError::io(path, error))?;
		if read == 0 {
			break;
		}
		hasher.update(&buffer[..read]);
		size += read as u64;
	}
	Ok((hex::encode(hasher.finalize()), size))
}

fn write_text(path: &Path, text: &str) -> Result<(), ModelError> {
	let temp = temp_name(path);
	fs::write(&temp, text).map_err(|error| ModelError::io(&temp, error))?;
	fs::rename(&temp, path).map_err(|error| ModelError::io(path, error))
}

fn parse_base(doc: &DocumentMut) -> Result<BaseSpec, ModelError> {
	let text = |key: &str| {
		crate::tomledit::get(doc, key)
			.and_then(Item::as_str)
			.map(str::to_string)
	};
	let need = |key: &str| {
		text(key).ok_or_else(|| ModelError::invalid(key, "the recipe has no such value"))
	};
	Ok(BaseSpec {
		kind: need("base.kind")?,
		iso_path: PathBuf::from(need("base.iso_path")?),
		iso_sha256: need("base.iso_sha256")?,
		kit_path: text("base.kit_path").map(PathBuf::from),
		kit_sha256: text("base.kit_sha256"),
	})
}

impl RemixFolder {
	/// Opens the remix folder at `dir` with the embedded schema. `folder.not-remix` when
	/// `.remix/owned` is absent.
	pub fn open(dir: &Path) -> Result<RemixFolder, ModelError> {
		RemixFolder::open_with(dir, Arc::new(Schema::embedded()))
	}

	/// Opens the remix folder at `dir` against `schema`.
	pub fn open_with(dir: &Path, schema: Arc<Schema>) -> Result<RemixFolder, ModelError> {
		let root = safe::resolve(dir);
		if !root.join(layout::OWNED).is_file() {
			return Err(ModelError::NotRemix { path: root });
		}
		let recipe_path = root.join(layout::RECIPE);
		let recipe = fs::read_to_string(&recipe_path)
			.map_err(|error| ModelError::io(&recipe_path, error))?;
		let base = parse_base(&parse_doc(&recipe)?)?;
		Ok(RemixFolder {
			root,
			recipe,
			schema,
			base,
			kit_features: None,
		})
	}

	/// Makes a remix folder from `pattern` on `base`, with the title the pattern's, or the folder's name when it has none.
	pub fn init(
		dir: &Path,
		pattern: &Pattern,
		base: BaseSpec,
		schema: &Schema,
		ctx: &SafetyContext,
	) -> Result<RemixFolder, ModelError> {
		RemixFolder::init_with(dir, pattern, base, schema, ctx, InitOptions::default())
	}

	/// Makes a remix folder, with a title and the first journal entry.
	pub fn init_with(
		dir: &Path,
		pattern: &Pattern,
		base: BaseSpec,
		schema: &Schema,
		ctx: &SafetyContext,
		options: InitOptions,
	) -> Result<RemixFolder, ModelError> {
		let root = safe::resolve(dir);
		if root.join(layout::RECIPE).exists() {
			return Err(ModelError::NotEmpty { path: root });
		}
		if root.is_dir() {
			let owned = root.join(layout::OWNED).is_file();
			let empty = fs::read_dir(&root)
				.map(|mut entries| entries.next().is_none())
				.unwrap_or(false);
			if !owned && !empty {
				return Err(ModelError::NotEmpty { path: root });
			}
		}
		let mut context = ctx.clone();
		context.base_isos.push(base.iso_path.clone());
		safe::check_target(&root, &context).map_err(|refusal| ModelError::Unsafe {
			path: refusal.path,
			reason: refusal.reason,
		})?;
		if let Some(need) = pattern.unmet_need(None) {
			return Err(ModelError::PatternNeeds {
				pattern: pattern.id.clone(),
				needs: need.to_string(),
			});
		}
		let order = schema.table_order();
		let mut doc = DocumentMut::new();
		tomledit::merge(&mut doc, &order, pattern.recipe.as_table(), &mut Vec::new());
		tomledit::set(
			&mut doc,
			&order,
			"recipe.extends",
			Value::from("base:afterglow"),
		);
		tomledit::set(
			&mut doc,
			&order,
			"base.kind",
			Value::from(base.kind.as_str()),
		);
		tomledit::set(
			&mut doc,
			&order,
			"base.iso_path",
			Value::from(base.iso_path.to_string_lossy().as_ref()),
		);
		tomledit::set(
			&mut doc,
			&order,
			"base.iso_sha256",
			Value::from(base.iso_sha256.as_str()),
		);
		if let Some(kit) = &base.kit_path {
			tomledit::set(
				&mut doc,
				&order,
				"base.kit_path",
				Value::from(kit.to_string_lossy().as_ref()),
			);
		}
		if let Some(sum) = &base.kit_sha256 {
			tomledit::set(
				&mut doc,
				&order,
				"base.kit_sha256",
				Value::from(sum.as_str()),
			);
		}
		// `--title` wins, then the title the pattern sets, then the folder's name.
		let pattern_title = doc
			.get("remix")
			.and_then(|remix| remix.get("title"))
			.and_then(|title| title.as_str())
			.is_some_and(|title| !title.is_empty());
		if !options.title.is_empty() {
			tomledit::set(
				&mut doc,
				&order,
				"remix.title",
				Value::from(options.title.clone()),
			);
		} else if !pattern_title {
			let title = root
				.file_name()
				.map(|name| name.to_string_lossy().to_string())
				.unwrap_or_else(|| "My remix".to_string());
			tomledit::set(&mut doc, &order, "remix.title", Value::from(title));
		}
		tomledit::set(
			&mut doc,
			&order,
			"remix.pattern",
			Value::from(pattern.id.as_str()),
		);
		let recipe = format!("{RECIPE_HEADER}{}", doc.to_string().trim_start());

		fs::create_dir_all(&root).map_err(|error| ModelError::io(&root, error))?;
		for folder in layout::INIT_FOLDERS {
			let path = root.join(folder);
			fs::create_dir_all(&path).map_err(|error| ModelError::io(&path, error))?;
		}
		let owned = root.join(layout::OWNED);
		fs::write(&owned, OWNED_TEXT).map_err(|error| ModelError::io(&owned, error))?;
		let mut hashes = BTreeMap::new();
		for (relative, bytes) in &pattern.files {
			let path = root.join(relative);
			if let Some(parent) = path.parent() {
				fs::create_dir_all(parent).map_err(|error| ModelError::io(parent, error))?;
			}
			fs::write(&path, bytes).map_err(|error| ModelError::io(&path, error))?;
			hashes.insert(relative.clone(), hex::encode(Sha256::digest(bytes)));
		}
		write_text(&root.join(layout::RECIPE), &recipe)?;
		write_text(
			&root.join(layout::SCHEMA_DIGEST),
			&format!("{}\n", schema.sha256()),
		)?;
		if let Some(argv) = options.argv {
			let text = journal::append(
				"",
				&JournalEntry {
					argv,
					sha256: hashes,
				},
			)?;
			write_text(&root.join(layout::JOURNAL), &text)?;
		}
		Ok(RemixFolder {
			root,
			recipe,
			schema: Arc::new(schema.clone()),
			base,
			kit_features: None,
		})
	}

	/// The folder's absolute path.
	pub fn root(&self) -> &Path {
		&self.root
	}

	/// The text of `remix.toml`.
	pub fn recipe_text(&self) -> &str {
		&self.recipe
	}

	/// The recipe as an editable document.
	pub fn document(&self) -> Result<DocumentMut, ModelError> {
		parse_doc(&self.recipe)
	}

	/// The schema the folder is edited against.
	pub fn schema(&self) -> &Schema {
		&self.schema
	}

	/// The value of a dotted key, as the recipe has it.
	pub fn get(&self, key: &str) -> Option<Item> {
		let doc = parse_doc(&self.recipe).ok()?;
		crate::tomledit::get(&doc, key).cloned()
	}

	/// The `[base]` table.
	pub fn base(&self) -> BaseSpec {
		self.base.clone()
	}

	/// Tells the folder which features the kit has, so `set` can refuse keys that need others.
	pub fn set_kit_features(&mut self, features: Option<BTreeSet<String>>) {
		self.kit_features = features;
	}

	/// Reads the features from the kit `[base] kit_path` names, when that file is there.
	pub fn load_kit_features(&mut self) -> Result<(), ModelError> {
		if let Some(path) = &self.base.kit_path
			&& path.is_file()
		{
			self.kit_features = Some(KitFiles::open(path)?.features());
		}
		Ok(())
	}

	/// True when the folder was written against another schema than `schema`.
	pub fn schema_drift(&self, schema: &Schema) -> bool {
		fs::read_to_string(self.root.join(layout::SCHEMA_DIGEST))
			.map(|text| text.trim() != schema.sha256())
			.unwrap_or(true)
	}

	/// The journal.
	pub fn journal(&self) -> Result<journal::Journal, ModelError> {
		let path = self.root.join(layout::JOURNAL);
		match fs::read_to_string(&path) {
			Ok(text) => journal::Journal::parse(&text),
			Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
				Ok(journal::Journal::default())
			}
			Err(error) => Err(ModelError::io(&path, error)),
		}
	}

	/// Runs one edit. Nothing is written unless `f` succeeds; then the files and the recipe are
	/// written and `argv` (the command in canonical form) is appended to the journal.
	pub fn transaction<T>(
		&mut self,
		argv: Vec<String>,
		f: impl FnOnce(&mut Tx) -> Result<T, ModelError>,
	) -> Result<T, ModelError> {
		let mut tx = Tx {
			root: self.root.clone(),
			schema: Arc::clone(&self.schema),
			base_kind: self.base.kind.clone(),
			features: self.kit_features.clone(),
			order: self.schema.table_order(),
			doc: parse_doc(&self.recipe)?,
			pending: BTreeMap::new(),
		};
		tx.migrate_destinations();
		let value = f(&mut tx)?;
		let recipe = tx.doc.to_string();
		let mut sha256 = BTreeMap::new();
		for (path, pending) in &tx.pending {
			match pending {
				Pending::Bytes(bytes) => {
					sha256.insert(path.clone(), hex::encode(Sha256::digest(bytes)));
				}
				Pending::Copy(source) => {
					sha256.insert(path.clone(), hash_file(source)?.0);
				}
				Pending::Delete => {}
			}
		}
		let journal_path = self.root.join(layout::JOURNAL);
		let old_journal = fs::read_to_string(&journal_path).unwrap_or_default();
		let journal_text = journal::append(&old_journal, &JournalEntry { argv, sha256 })?;

		// Write every new file to a temporary name first, then rename them all into place.
		let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
		let mut deletes: Vec<PathBuf> = Vec::new();
		let result = (|| -> Result<(), ModelError> {
			for (relative, pending) in &tx.pending {
				let target = self.root.join(relative);
				match pending {
					Pending::Delete => deletes.push(target),
					Pending::Bytes(bytes) => {
						let temp = prepare_parent(&target)?;
						fs::write(&temp, bytes).map_err(|error| ModelError::io(&temp, error))?;
						staged.push((temp, target));
					}
					Pending::Copy(source) => {
						let temp = prepare_parent(&target)?;
						fs::copy(source, &temp).map_err(|error| ModelError::io(source, error))?;
						staged.push((temp, target));
					}
				}
			}
			for (text, target) in [
				(&recipe, self.root.join(layout::RECIPE)),
				(&journal_text, journal_path.clone()),
			] {
				let temp = temp_name(&target);
				let mut file = File::create(&temp).map_err(|error| ModelError::io(&temp, error))?;
				file.write_all(text.as_bytes())
					.map_err(|error| ModelError::io(&temp, error))?;
				staged.push((temp, target));
			}
			Ok(())
		})();
		if let Err(error) = result {
			for (temp, _) in &staged {
				let _ = fs::remove_file(temp);
			}
			return Err(error);
		}
		for (temp, target) in &staged {
			fs::rename(temp, target).map_err(|error| ModelError::io(target, error))?;
		}
		for target in &deletes {
			let _ = fs::remove_file(target);
			prune_empty_parents(&self.root, target);
		}
		self.recipe = recipe;
		Ok(value)
	}

	/// A copy of the recipe, the journal and the user's files, for undo. Files over 8 MiB are
	/// remembered by SHA-256 only.
	pub fn snapshot(&self) -> Snapshot {
		let mut files = BTreeMap::new();
		for folder in USER_FOLDERS {
			collect_files(&self.root, &self.root.join(folder), &mut files);
		}
		Snapshot {
			recipe: self.recipe.clone(),
			journal: fs::read_to_string(self.root.join(layout::JOURNAL)).ok(),
			files,
		}
	}

	/// Puts the folder back as `snapshot` found it.
	pub fn restore(&mut self, snapshot: Snapshot) -> Result<(), ModelError> {
		let mut now = BTreeMap::new();
		for folder in USER_FOLDERS {
			collect_files(&self.root, &self.root.join(folder), &mut now);
		}
		for (path, wanted) in &snapshot.files {
			let target = self.root.join(path);
			match (wanted, now.get(path)) {
				(SnapFile::Bytes(bytes), Some(SnapFile::Bytes(have))) if have == bytes => {}
				(SnapFile::Bytes(bytes), _) => {
					let temp = prepare_parent(&target)?;
					fs::write(&temp, bytes).map_err(|error| ModelError::io(&temp, error))?;
					fs::rename(&temp, &target).map_err(|error| ModelError::io(&target, error))?;
				}
				(SnapFile::Large { sha256 }, _) => {
					let ok = target.is_file()
						&& hash_file(&target)
							.map(|(sum, _)| &sum == sha256)
							.unwrap_or(false);
					if !ok {
						return Err(ModelError::FileMissing { path: target });
					}
				}
			}
		}
		for path in now.keys() {
			if !snapshot.files.contains_key(path) {
				let target = self.root.join(path);
				let _ = fs::remove_file(&target);
				prune_empty_parents(&self.root, &target);
			}
		}
		write_text(&self.root.join(layout::RECIPE), &snapshot.recipe)?;
		match &snapshot.journal {
			Some(text) => write_text(&self.root.join(layout::JOURNAL), text)?,
			None => {
				let _ = fs::remove_file(self.root.join(layout::JOURNAL));
			}
		}
		self.base = parse_base(&parse_doc(&snapshot.recipe)?)?;
		self.recipe = snapshot.recipe;
		Ok(())
	}
}

fn prepare_parent(target: &Path) -> Result<PathBuf, ModelError> {
	if let Some(parent) = target.parent() {
		fs::create_dir_all(parent).map_err(|error| ModelError::io(parent, error))?;
	}
	Ok(temp_name(target))
}

fn collect_files(root: &Path, dir: &Path, out: &mut BTreeMap<String, SnapFile>) {
	let Ok(entries) = fs::read_dir(dir) else {
		return;
	};
	for entry in entries.flatten() {
		let path = entry.path();
		let Ok(meta) = fs::symlink_metadata(&path) else {
			continue;
		};
		if meta.is_dir() {
			collect_files(root, &path, out);
		} else if meta.is_file() {
			let relative = path
				.strip_prefix(root)
				.unwrap_or(&path)
				.to_string_lossy()
				.replace('\\', "/");
			let kept = if meta.len() <= SNAPSHOT_LIMIT {
				fs::read(&path).ok().map(SnapFile::Bytes)
			} else {
				hash_file(&path)
					.ok()
					.map(|(sha256, _)| SnapFile::Large { sha256 })
			};
			if let Some(kept) = kept {
				out.insert(relative, kept);
			}
		}
	}
}

/// Removes empty folders above a deleted file, stopping below the top-level user folders.
fn prune_empty_parents(root: &Path, file: &Path) {
	let mut current = file.parent();
	while let Some(dir) = current {
		let depth = dir
			.strip_prefix(root)
			.map(|p| p.components().count())
			.unwrap_or(0);
		if depth <= 1 || fs::remove_dir(dir).is_err() {
			break;
		}
		current = dir.parent();
	}
}

#[derive(Debug)]
enum Pending {
	Bytes(Vec<u8>),
	Copy(PathBuf),
	Delete,
}

/// One edit in progress. Every method works on a copy of the recipe and a list of pending file
/// writes, which [`RemixFolder::transaction`] commits together.
#[derive(Debug)]
pub struct Tx {
	root: PathBuf,
	schema: Arc<Schema>,
	base_kind: String,
	features: Option<BTreeSet<String>>,
	order: Vec<String>,
	doc: DocumentMut,
	pending: BTreeMap<String, Pending>,
}

fn string_of(item: Option<&Item>) -> Option<String> {
	item.and_then(Item::as_str).map(str::to_string)
}

impl Tx {
	/// Rewrites a `[[files]]` destination written in the old relative form (`Quill/QUILL32.EXE`) as
	/// the stored one (`C:\Quill\QUILL32.EXE`), so every edit leaves a recipe the engine accepts.
	/// A destination that is not valid in either form is left alone for the engine to refuse.
	fn migrate_destinations(&mut self) {
		let Some(array) = self
			.doc
			.get_mut("files")
			.and_then(Item::as_array_of_tables_mut)
		else {
			return;
		};
		for entry in array.iter_mut() {
			let Some(old) = string_of(entry.get("destination")) else {
				continue;
			};
			if let Ok(new) = destination::stored(&old)
				&& new != old
			{
				tomledit::set_value(entry, "destination", Value::from(new));
			}
		}
	}

	fn exists(&self, relative: &str) -> bool {
		match self.pending.get(relative) {
			Some(Pending::Delete) => false,
			Some(_) => true,
			None => self.root.join(relative).exists(),
		}
	}

	fn spec(&self, key: &str) -> Result<KeySpec, ModelError> {
		self.schema
			.key(key)
			.cloned()
			.ok_or_else(|| ModelError::KeyUnknown {
				key: key.to_string(),
			})
	}

	fn check_support(&self, spec: &KeySpec) -> Result<(), ModelError> {
		if let Some(reason) = self.schema.unsupported_by_base(spec, &self.base_kind) {
			return Err(ModelError::KeyUnsupported {
				key: spec.key.clone(),
				reason,
			});
		}
		if let Some(features) = &self.features
			&& let Some(reason) = self.schema.unsupported_by_kit(spec, features)
		{
			return Err(ModelError::KeyUnsupported {
				key: spec.key.clone(),
				reason,
			});
		}
		Ok(())
	}

	fn current(&self, spec: &KeySpec) -> Option<String> {
		match tomledit::get(&self.doc, &spec.key) {
			Some(Item::Value(v)) => Some(display(v)),
			_ => spec.default.as_ref().map(|default| match default {
				serde_json::Value::String(s) => s.clone(),
				other => other.to_string(),
			}),
		}
	}

	/// Sets a value key, checked against the schema.
	pub fn set(&mut self, key: &str, value_text: &str) -> Result<Change, ModelError> {
		let spec = self.spec(key)?;
		if spec.kind == KeyKind::ArrayTable {
			return Err(ModelError::invalid(
				key,
				"it is a list of tables; use remix add and remix remove",
			));
		}
		self.check_support(&spec)?;
		let exists = |relative: &str| self.exists(relative);
		let value = value::parse(&spec, value_text, &exists)
			.map_err(|reason| ModelError::invalid(key, reason))?;
		if spec.ty.as_deref() == Some("enum")
			&& let Some(reason) =
				self.schema
					.unsupported_value(&spec, value_text, self.features.as_ref())
		{
			return Err(ModelError::KeyUnsupported {
				key: key.to_string(),
				reason,
			});
		}
		let before = self.current(&spec);
		let after = display(&value);
		tomledit::set(&mut self.doc, &self.order, key, value);
		Ok(Change {
			changes: vec![KeyChange {
				key: key.to_string(),
				before,
				after: Some(after),
			}],
			files: Vec::new(),
		})
	}

	/// Removes a value key, so the inherited value applies again.
	pub fn unset(&mut self, key: &str) -> Result<Change, ModelError> {
		let spec = self.spec(key)?;
		if spec.kind == KeyKind::ArrayTable {
			return Err(ModelError::invalid(
				key,
				"it is a list of tables; use remix remove",
			));
		}
		let before = match tomledit::get(&self.doc, key) {
			Some(Item::Value(v)) => Some(display(v)),
			_ => None,
		};
		if !tomledit::unset(&mut self.doc, key) {
			return Err(ModelError::ItemMissing {
				name: key.to_string(),
			});
		}
		Ok(Change {
			changes: vec![KeyChange {
				key: key.to_string(),
				before,
				after: spec.default.as_ref().map(|default| match default {
					serde_json::Value::String(s) => s.clone(),
					other => other.to_string(),
				}),
			}],
			files: Vec::new(),
		})
	}

	fn entry_exists(&self, key: &str, identity: &str, name: &str) -> bool {
		tomledit::entries(&self.doc, key)
			.iter()
			.any(|entry| string_of(entry.get(identity)).as_deref() == Some(name))
	}

	fn identity_of(&self, key: &str) -> String {
		self.schema
			.key(key)
			.map(KeySpec::identity_field)
			.unwrap_or_else(|| "name".to_string())
	}

	fn check_field(&self, key: &str, field: &str, text: &str) -> Result<Value, ModelError> {
		let spec = self.spec(key)?;
		self.check_support(&spec)?;
		let exists = |relative: &str| self.exists(relative);
		match spec.field(field) {
			Some(field_spec) => value::parse(field_spec, text, &exists)
				.map_err(|reason| ModelError::invalid(&format!("{key}.{field}"), reason)),
			None => Ok(Value::from(text)),
		}
	}

	fn push_entry(&mut self, key: &str, fields: Vec<(&str, Value)>) {
		let mut table = Table::new();
		for (name, value) in fields {
			let mut value = value;
			value.decor_mut().set_prefix(" ");
			table.insert(name, Item::Value(value));
		}
		tomledit::push_entry(&mut self.doc, &self.order, key, table);
	}

	fn record(&self, relative: &str, source: &Path) -> Result<FileRecord, ModelError> {
		let (sha256, size) = hash_file(source)?;
		Ok(FileRecord {
			path: relative.to_string(),
			sha256,
			size,
		})
	}

	/// Copies `src` to `files/<dest>` and adds a `[[files]]` entry.
	pub fn add_file(
		&mut self,
		src: &Path,
		dest: &str,
		component: Option<&str>,
	) -> Result<Change, ModelError> {
		let dest = destination::stored(dest)?;
		if !src.is_file() {
			return Err(ModelError::FileMissing {
				path: src.to_path_buf(),
			});
		}
		let identity = self.identity_of("files");
		if self.entry_exists("files", &identity, &dest) {
			return Err(ModelError::ItemExists { name: dest });
		}
		let relative = format!("{}/{}", layout::FILES, destination::relative(&dest));
		let record = self.record(&relative, src)?;
		self.pending
			.insert(relative.clone(), Pending::Copy(src.to_path_buf()));
		let mut fields = vec![
			("source", self.check_field("files", "source", &relative)?),
			(
				"destination",
				self.check_field("files", "destination", &dest)?,
			),
		];
		if let Some(component) = component {
			fields.push((
				"component",
				self.check_field("files", "component", component)?,
			));
		}
		self.push_entry("files", fields);
		Ok(Change {
			changes: vec![KeyChange {
				key: "files".to_string(),
				before: None,
				after: Some(destination::relative(&dest)),
			}],
			files: vec![record],
		})
	}

	/// Keeps `original` in `wallpapers/`, writes `bmp` (the caller converts, RMX-72) beside it as
	/// `<stem>.bmp`, and adds a `[[wallpapers.extra]]` entry (and `wallpapers.default` when asked).
	pub fn add_wallpaper(
		&mut self,
		original: &Path,
		bmp: &[u8],
		name: &str,
		component: Option<&str>,
		default: bool,
	) -> Result<Change, ModelError> {
		if !original.is_file() {
			return Err(ModelError::FileMissing {
				path: original.to_path_buf(),
			});
		}
		let identity = self.identity_of("wallpapers.extra");
		if self.entry_exists("wallpapers.extra", &identity, name) {
			return Err(ModelError::ItemExists {
				name: name.to_string(),
			});
		}
		let stem = sanitize(
			&original
				.file_stem()
				.map(|s| s.to_string_lossy().to_string())
				.unwrap_or_else(|| "wallpaper".to_string()),
		);
		let extension = original
			.extension()
			.map(|e| e.to_string_lossy().to_ascii_lowercase())
			.unwrap_or_default();
		let bmp_relative = format!("{}/{stem}.bmp", layout::WALLPAPERS);
		let original_relative = if extension.is_empty() {
			format!("{}/{stem}", layout::WALLPAPERS)
		} else {
			format!("{}/{stem}.{extension}", layout::WALLPAPERS)
		};
		for relative in [&bmp_relative, &original_relative] {
			if self.exists(relative) {
				return Err(ModelError::ItemExists {
					name: relative.clone(),
				});
			}
		}
		let mut files = Vec::new();
		let mut fields = vec![
			("name", self.check_field("wallpapers.extra", "name", name)?),
			("source", Value::from(bmp_relative.as_str())),
		];
		if original_relative == bmp_relative {
			self.pending
				.insert(bmp_relative.clone(), Pending::Bytes(bmp.to_vec()));
			files.push(FileRecord {
				path: bmp_relative.clone(),
				sha256: hex::encode(Sha256::digest(bmp)),
				size: bmp.len() as u64,
			});
		} else {
			files.push(FileRecord {
				path: bmp_relative.clone(),
				sha256: hex::encode(Sha256::digest(bmp)),
				size: bmp.len() as u64,
			});
			files.push(self.record(&original_relative, original)?);
			self.pending
				.insert(bmp_relative.clone(), Pending::Bytes(bmp.to_vec()));
			self.pending.insert(
				original_relative.clone(),
				Pending::Copy(original.to_path_buf()),
			);
		}
		fields.push(("original", Value::from(original_relative.as_str())));
		if let Some(component) = component {
			fields.push((
				"component",
				self.check_field("wallpapers.extra", "component", component)?,
			));
		}
		files.sort_by(|a, b| a.path.cmp(&b.path));
		self.push_entry("wallpapers.extra", fields);
		let mut changes = vec![KeyChange {
			key: "wallpapers.extra".to_string(),
			before: None,
			after: Some(name.to_string()),
		}];
		if default {
			let change = self.set("wallpapers.default", name)?;
			changes.extend(change.changes);
		}
		Ok(Change { changes, files })
	}

	/// Adds a `[[shortcuts]]` entry; an icon is copied into `icons/`.
	pub fn add_shortcut(&mut self, spec: ShortcutSpec) -> Result<Change, ModelError> {
		let identity = self.identity_of("shortcuts");
		if self.entry_exists("shortcuts", &identity, &spec.name) {
			return Err(ModelError::ItemExists { name: spec.name });
		}
		let mut fields = vec![
			("name", self.check_field("shortcuts", "name", &spec.name)?),
			(
				"target",
				self.check_field("shortcuts", "target", &spec.target)?,
			),
		];
		if let Some(arguments) = &spec.arguments {
			fields.push((
				"arguments",
				self.check_field("shortcuts", "arguments", arguments)?,
			));
		}
		if let Some(dir) = &spec.working_dir {
			fields.push((
				"working_dir",
				self.check_field("shortcuts", "working_dir", dir)?,
			));
		}
		let mut files = Vec::new();
		if let Some(icon) = &spec.icon {
			if !icon.is_file() {
				return Err(ModelError::FileMissing { path: icon.clone() });
			}
			let file_name = icon
				.file_name()
				.map(|n| sanitize(&n.to_string_lossy()))
				.unwrap_or_else(|| "icon.ico".to_string());
			let relative = format!("{}/{file_name}", layout::ICONS);
			files.push(self.record(&relative, icon)?);
			self.pending
				.insert(relative.clone(), Pending::Copy(icon.clone()));
			fields.push(("icon", Value::from(relative.as_str())));
		}
		self.push_entry("shortcuts", fields);
		Ok(Change {
			changes: vec![KeyChange {
				key: "shortcuts".to_string(),
				before: None,
				after: Some(spec.name),
			}],
			files,
		})
	}

	/// Adds a `[[startup]]` entry.
	pub fn add_startup(&mut self, name: &str, command: &str) -> Result<Change, ModelError> {
		let identity = self.identity_of("startup");
		if self.entry_exists("startup", &identity, name) {
			return Err(ModelError::ItemExists {
				name: name.to_string(),
			});
		}
		let fields = vec![
			("name", self.check_field("startup", "name", name)?),
			("command", self.check_field("startup", "command", command)?),
		];
		self.push_entry("startup", fields);
		Ok(Change {
			changes: vec![KeyChange {
				key: "startup".to_string(),
				before: None,
				after: Some(name.to_string()),
			}],
			files: Vec::new(),
		})
	}

	/// Adds a `[[components]]` entry, or updates the fields given on the one with this id.
	pub fn upsert_component(&mut self, spec: ComponentSpec) -> Result<Change, ModelError> {
		let identity = self.identity_of("components");
		let text_fields: Vec<(&str, &Option<String>)> = vec![
			("name", &spec.name),
			("licence", &spec.licence),
			("copyright", &spec.copyright),
			("source", &spec.source),
			("source_note", &spec.source_note),
			("homepage", &spec.homepage),
		];
		let mut values = Vec::new();
		for (field, value) in text_fields {
			if let Some(text) = value {
				values.push((field, self.check_field("components", field, text)?));
			}
		}
		let mut files = Vec::new();
		let mut licence_path = None;
		if let Some(file) = &spec.licence_file {
			if !file.is_file() {
				return Err(ModelError::FileMissing { path: file.clone() });
			}
			let file_name = file
				.file_name()
				.map(|n| sanitize(&n.to_string_lossy()))
				.unwrap_or_else(|| "LICENSE".to_string());
			let relative = format!("{}/{}/{file_name}", layout::LICENCES, spec.id);
			files.push(self.record(&relative, file)?);
			self.pending
				.insert(relative.clone(), Pending::Copy(file.clone()));
			licence_path = Some(relative);
		}
		let existing = tomledit::entries(&self.doc, "components")
			.iter()
			.position(|entry| string_of(entry.get(&identity)).as_deref() == Some(spec.id.as_str()));
		let mut changes = Vec::new();
		match existing {
			None => {
				let mut fields = vec![("id", self.check_field("components", "id", &spec.id)?)];
				fields.extend(values);
				if let Some(path) = &licence_path {
					let mut array = Array::new();
					array.push(path.as_str());
					fields.push(("licence_files", Value::Array(array)));
				}
				self.push_entry("components", fields);
				changes.push(KeyChange {
					key: "components".to_string(),
					before: None,
					after: Some(spec.id.clone()),
				});
			}
			Some(index) => {
				let entry = self
					.doc
					.get_mut("components")
					.and_then(Item::as_array_of_tables_mut)
					.and_then(|array| array.get_mut(index))
					.expect("the entry was just found");
				for (field, value) in values {
					let before = string_of(entry.get(field));
					let after = display(&value);
					tomledit::set_value(entry, field, value);
					changes.push(KeyChange {
						key: format!("components.{}.{field}", spec.id),
						before,
						after: Some(after),
					});
				}
				if let Some(path) = &licence_path {
					let mut array = entry
						.get("licence_files")
						.and_then(Item::as_array)
						.cloned()
						.unwrap_or_default();
					if !array.iter().any(|v| v.as_str() == Some(path.as_str())) {
						array.push(path.as_str());
					}
					tomledit::set_value(entry, "licence_files", Value::Array(array));
					changes.push(KeyChange {
						key: format!("components.{}.licence_files", spec.id),
						before: None,
						after: Some(path.clone()),
					});
				}
			}
		}
		Ok(Change { changes, files })
	}

	/// Sets or clears (`None`) the `component` of the files entry or wallpaper called `dest_or_name`.
	pub fn set_component_of(
		&mut self,
		dest_or_name: &str,
		component: Option<&str>,
	) -> Result<Change, ModelError> {
		let as_stored = destination::stored(dest_or_name).ok();
		for key in ["files", "wallpapers.extra"] {
			let identity = self.identity_of(key);
			let wanted = match (key, &as_stored) {
				("files", Some(stored)) => stored.as_str(),
				_ => dest_or_name,
			};
			let found = tomledit::entries(&self.doc, key)
				.iter()
				.position(|entry| string_of(entry.get(&identity)).as_deref() == Some(wanted));
			let Some(index) = found else { continue };
			let (parents, last) = crate::schema::split_key(key);
			let mut table = self.doc.as_table_mut();
			for part in parents {
				table = table
					.get_mut(part)
					.and_then(Item::as_table_mut)
					.expect("the parent exists");
			}
			let entry = table
				.get_mut(last)
				.and_then(Item::as_array_of_tables_mut)
				.and_then(|array| array.get_mut(index))
				.expect("the entry was just found");
			let before = string_of(entry.get("component"));
			match component {
				Some(id) => tomledit::set_value(entry, "component", Value::from(id)),
				None => {
					entry.remove("component");
				}
			}
			return Ok(Change {
				changes: vec![KeyChange {
					key: format!("{key}.component"),
					before,
					after: component.map(str::to_string),
				}],
				files: Vec::new(),
			});
		}
		Err(ModelError::ItemMissing {
			name: dest_or_name.to_string(),
		})
	}

	/// Removes the entry called `name` and the files it brought, when nothing else refers to them.
	pub fn remove(&mut self, kind: ItemKind, name: &str) -> Result<Change, ModelError> {
		let key = kind.key();
		let identity = self.identity_of(key);
		let name = if kind == ItemKind::File {
			destination::stored(name).unwrap_or_else(|_| name.to_string())
		} else {
			name.to_string()
		};
		let index = tomledit::entries(&self.doc, key)
			.iter()
			.position(|entry| string_of(entry.get(&identity)).as_deref() == Some(name.as_str()))
			.ok_or_else(|| ModelError::ItemMissing { name: name.clone() })?;
		let entry = tomledit::entries(&self.doc, key)[index].clone();
		let mut referenced: Vec<String> = Vec::new();
		for field in ["source", "original", "icon"] {
			if matches!(kind, ItemKind::Component | ItemKind::Startup) {
				break;
			}
			if let Some(path) = string_of(entry.get(field)) {
				referenced.push(path);
			}
		}
		if kind == ItemKind::Component
			&& let Some(array) = entry.get("licence_files").and_then(Item::as_array)
		{
			referenced.extend(array.iter().filter_map(|v| v.as_str().map(str::to_string)));
		}
		tomledit::remove_entry(&mut self.doc, key, index);
		let mut changes = vec![KeyChange {
			key: key.to_string(),
			before: Some(if kind == ItemKind::File {
				destination::relative(&name)
			} else {
				name.clone()
			}),
			after: None,
		}];
		if kind == ItemKind::Wallpaper
			&& tomledit::get(&self.doc, "wallpapers.default")
				.and_then(Item::as_str)
				.is_some_and(|default| default == name)
		{
			tomledit::unset(&mut self.doc, "wallpapers.default");
			changes.push(KeyChange {
				key: "wallpapers.default".to_string(),
				before: Some(name.clone()),
				after: None,
			});
		}
		referenced.sort();
		referenced.dedup();
		for path in referenced {
			if !self.still_referenced(&path)
				&& USER_FOLDERS
					.iter()
					.any(|folder| path.starts_with(&format!("{folder}/")))
				&& !path.split('/').any(|part| part == "..")
				&& self.exists(&path)
			{
				self.pending.insert(path, Pending::Delete);
			}
		}
		Ok(Change {
			changes,
			files: Vec::new(),
		})
	}

	fn still_referenced(&self, path: &str) -> bool {
		fn scan(table: &Table, path: &str) -> bool {
			table.iter().any(|(_, item)| match item {
				Item::Value(v) => match v {
					Value::String(s) => s.value() == path,
					Value::Array(a) => a.iter().any(|v| v.as_str() == Some(path)),
					_ => false,
				},
				Item::Table(t) => scan(t, path),
				Item::ArrayOfTables(a) => a.iter().any(|t| scan(t, path)),
				Item::None => false,
			})
		}
		scan(self.doc.as_table(), path)
	}
}

/// A file name safe to keep in the folder.
fn sanitize(name: &str) -> String {
	let cleaned: String = name
		.chars()
		.map(|c| {
			if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
				c
			} else {
				'-'
			}
		})
		.collect();
	let cleaned = cleaned.trim_matches('.').to_string();
	if cleaned.is_empty() {
		"file".to_string()
	} else {
		cleaned
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::path::PathBuf;

	fn fixtures() -> PathBuf {
		Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patterns")
	}

	struct Env {
		_dir: tempfile::TempDir,
		root: PathBuf,
		ctx: SafetyContext,
		iso: PathBuf,
	}

	fn env() -> Env {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path().canonicalize().unwrap();
		let iso = root.join("discs/base.iso");
		fs::create_dir_all(iso.parent().unwrap()).unwrap();
		fs::write(&iso, b"iso").unwrap();
		let ctx = SafetyContext {
			home: Some(root.join("home")),
			work: root.join("work"),
			repository: None,
			base_isos: vec![iso.clone()],
		};
		Env {
			_dir: dir,
			root,
			ctx,
			iso,
		}
	}

	fn base(env: &Env) -> BaseSpec {
		BaseSpec {
			kind: "afterglow-fork".to_string(),
			iso_path: env.iso.clone(),
			iso_sha256: hash_file(&env.iso).unwrap().0,
			kit_path: None,
			kit_sha256: None,
		}
	}

	fn make(env: &Env, pattern: &str) -> RemixFolder {
		let patterns = crate::patterns::from_dir(&fixtures()).unwrap();
		let pattern = patterns.iter().find(|p| p.id == pattern).unwrap();
		RemixFolder::init_with(
			&env.root.join("mine"),
			pattern,
			base(env),
			&Schema::embedded(),
			&env.ctx,
			InitOptions {
				title: "Mine".to_string(),
				argv: Some(vec!["init".to_string(), ".".to_string()]),
			},
		)
		.unwrap()
	}

	fn argv(words: &[&str]) -> Vec<String> {
		words.iter().map(|w| w.to_string()).collect()
	}

	#[test]
	fn init_writes_the_folder_in_canonical_order() {
		let env = env();
		let folder = make(&env, "dark");
		let text = folder.recipe_text();
		let positions: Vec<usize> = ["[recipe]", "[base]", "[remix]", "[appearance]", "[desktop]"]
			.iter()
			.map(|table| {
				text.find(table)
					.unwrap_or_else(|| panic!("{table} in\n{text}"))
			})
			.collect();
		assert!(positions.windows(2).all(|w| w[0] < w[1]), "{text}");
		assert!(text.contains("extends = \"base:afterglow\""));
		assert!(text.contains("kind = \"afterglow-fork\""));
		assert!(text.contains("title = \"Mine\""));
		assert!(text.contains("pattern = \"dark\""));
		assert!(text.contains("# The palette."));
		assert!(text.contains("scheme = \"graphite\" # dark"));
		for folder_name in layout::INIT_FOLDERS {
			assert!(folder.root().join(folder_name).is_dir(), "{folder_name}");
		}
		assert!(folder.root().join(layout::OWNED).is_file());
		assert!(!folder.root().join(layout::OUT).exists());
		assert_eq!(folder.journal().unwrap().entries.len(), 1);
		assert!(!folder.schema_drift(&Schema::embedded()));
		let reopened = RemixFolder::open(folder.root()).unwrap();
		assert_eq!(reopened.base(), folder.base());
	}

	fn titled(env: &Env, pattern_title: Option<&str>, title: &str, folder: &str) -> String {
		let remix = pattern_title
			.map(|t| format!("title = \"{t}\"\n"))
			.unwrap_or_default();
		let pattern = Pattern::parse(&format!(
			"[pattern]\nid = \"t\"\ntitle = \"T\"\nsummary = \"s\"\n\n[remix]\n{remix}distribution = \"public\"\n"
		))
		.unwrap();
		let made = RemixFolder::init_with(
			&env.root.join(folder),
			&pattern,
			base(env),
			&Schema::embedded(),
			&env.ctx,
			InitOptions {
				title: title.to_string(),
				argv: None,
			},
		)
		.unwrap();
		made.recipe_text().to_string()
	}

	#[test]
	fn init_title_is_the_option_then_the_pattern_then_the_folder() {
		let env = env();
		let given = titled(&env, Some("From pattern"), "Given", "a");
		assert!(given.contains("title = \"Given\""), "{given}");
		let pattern = titled(&env, Some("From pattern"), "", "b");
		assert!(pattern.contains("title = \"From pattern\""), "{pattern}");
		assert!(!pattern.contains("title = \"b\""), "{pattern}");
		let folder = titled(&env, None, "", "c");
		assert!(folder.contains("title = \"c\""), "{folder}");
	}

	#[test]
	fn init_copies_pattern_files_and_array_tables() {
		let env = env();
		let folder = make(&env, "kiosk");
		assert!(folder.root().join("files/Kiosk/README.TXT").is_file());
		assert!(folder.recipe_text().contains("[[startup]]"));
		let entry = &folder.journal().unwrap().entries[0];
		assert!(entry.sha256.contains_key("files/Kiosk/README.TXT"));
	}

	#[test]
	fn init_refuses_unsafe_and_unready_targets() {
		let env = env();
		let patterns = crate::patterns::from_dir(&fixtures()).unwrap();
		let schema = Schema::embedded();
		let try_init = |dir: &Path, pattern: &Pattern| {
			RemixFolder::init(dir, pattern, base(&env), &schema, &env.ctx).unwrap_err()
		};
		let full = env.root.join("full");
		fs::create_dir(&full).unwrap();
		fs::write(full.join("notes.txt"), "keep").unwrap();
		assert_eq!(try_init(&full, &patterns[0]).code(), "folder.not-empty");
		assert_eq!(
			try_init(&env.ctx.work, &patterns[0]).code(),
			"folder.unsafe"
		);
		assert_eq!(
			try_init(&env.root.join("discs"), &patterns[0]).code(),
			"folder.not-empty"
		);
		make(&env, "dark");
		assert_eq!(
			try_init(&env.root.join("mine"), &patterns[0]).code(),
			"folder.not-empty"
		);
	}

	#[test]
	fn open_needs_the_marker() {
		let env = env();
		assert_eq!(
			RemixFolder::open(&env.root).unwrap_err().code(),
			"folder.not-remix"
		);
	}

	#[test]
	fn set_and_unset_keep_comments_and_report_before_and_after() {
		let env = env();
		let mut folder = make(&env, "dark");
		let change = folder
			.transaction(argv(&["set", "appearance.scheme", "ember"]), |tx| {
				tx.set("appearance.scheme", "ember")
			})
			.unwrap();
		assert_eq!(change.changes[0].before.as_deref(), Some("graphite"));
		assert_eq!(change.changes[0].after.as_deref(), Some("ember"));
		assert!(folder.recipe_text().contains("scheme = \"ember\" # dark"));
		assert!(folder.recipe_text().contains("# The palette."));
		folder
			.transaction(argv(&["set", "typography.contrast", "1500"]), |tx| {
				tx.set("typography.contrast", "1500")
			})
			.unwrap();
		let text = folder.recipe_text().to_string();
		assert!(text.find("[desktop]").unwrap() < text.find("[typography]").unwrap());
		let change = folder
			.transaction(argv(&["unset", "typography.contrast"]), |tx| {
				tx.unset("typography.contrast")
			})
			.unwrap();
		assert_eq!(change.changes[0].after.as_deref(), Some("1400"));
		assert!(!folder.recipe_text().contains("typography"));
		assert_eq!(folder.journal().unwrap().entries.len(), 4);
		assert_eq!(
			RemixFolder::open(folder.root()).unwrap().recipe_text(),
			folder.recipe_text()
		);
	}

	#[test]
	fn a_failed_edit_changes_nothing() {
		let env = env();
		let mut folder = make(&env, "dark");
		let before = folder.recipe_text().to_string();
		let error = folder
			.transaction(argv(&["set", "appearance.scheme", "pink"]), |tx| {
				tx.set("remix.title", "Changed")?;
				tx.set("appearance.scheme", "pink")
			})
			.unwrap_err();
		assert_eq!(error.code(), "key.invalid");
		assert_eq!(folder.recipe_text(), before);
		assert_eq!(
			fs::read_to_string(folder.root().join("remix.toml")).unwrap(),
			before
		);
		assert_eq!(folder.journal().unwrap().entries.len(), 1);
	}

	#[test]
	fn keys_are_checked_against_the_base_and_the_kit() {
		let env = env();
		let mut folder = make(&env, "dark");
		let run = |folder: &mut RemixFolder, key: &str, value: &str| {
			folder
				.transaction(argv(&["set", key, value]), |tx| tx.set(key, value))
				.unwrap_err()
				.code()
		};
		assert_eq!(run(&mut folder, "no.such.key", "1"), "key.unknown");
		// A value the engine does not offer yet is refused even when the kit is unknown.
		assert_eq!(
			run(&mut folder, "typography.ui_face", "adwaita-sans"),
			"key.unsupported"
		);
		assert_eq!(run(&mut folder, "files", "x"), "key.invalid");
		// Unknown features: the key is left to the engine.
		folder
			.transaction(argv(&["set", "welcome.tour", "menu"]), |tx| {
				tx.set("welcome.tour", "menu")
			})
			.unwrap();
		folder.set_kit_features(Some(BTreeSet::from(["savers".to_string()])));
		assert_eq!(
			run(&mut folder, "remix.distribution", "public"),
			"key.unsupported"
		);
		assert_eq!(
			run(&mut folder, "welcome.tour", "autostart"),
			"key.unsupported"
		);
		assert_eq!(
			run(&mut folder, "typography.contrast", "1500"),
			"key.unsupported"
		);
		folder.set_kit_features(Some(BTreeSet::from(["typography".to_string()])));
		folder
			.transaction(argv(&["set", "typography.contrast", "1500"]), |tx| {
				tx.set("typography.contrast", "1500")
			})
			.unwrap();
	}

	#[test]
	fn add_file_copies_and_remove_deletes_when_nothing_refers_to_it() {
		let env = env();
		let mut folder = make(&env, "dark");
		let src = env.root.join("QUILL32.EXE");
		fs::write(&src, b"binary").unwrap();
		let change = folder
			.transaction(argv(&["add", "file"]), |tx| {
				tx.add_file(&src, "Quill\\QUILL32.EXE", Some("quill"))
			})
			.unwrap();
		assert_eq!(change.files[0].path, "files/Quill/QUILL32.EXE");
		assert_eq!(change.files[0].size, 6);
		assert_eq!(
			fs::read(folder.root().join("files/Quill/QUILL32.EXE")).unwrap(),
			b"binary"
		);
		let recipe: DocumentMut = folder.recipe_text().parse().unwrap();
		assert_eq!(
			recipe["files"][0]["destination"].as_str(),
			Some("C:\\Quill\\QUILL32.EXE")
		);
		assert!(folder.recipe_text().contains("component = \"quill\""));
		let again = folder
			.transaction(argv(&["add", "file"]), |tx| {
				tx.add_file(&src, "Quill/QUILL32.EXE", None)
			})
			.unwrap_err();
		assert_eq!(again.code(), "item.exists");
		let missing = folder
			.transaction(argv(&["remove"]), |tx| {
				tx.remove(ItemKind::File, "Quill/NOPE.EXE")
			})
			.unwrap_err();
		assert_eq!(missing.code(), "item.missing");
		folder
			.transaction(argv(&["remove"]), |tx| {
				tx.remove(ItemKind::File, "Quill/QUILL32.EXE")
			})
			.unwrap();
		assert!(!folder.root().join("files/Quill").exists());
		assert!(folder.root().join("files").is_dir());
		assert!(!folder.recipe_text().contains("[[files]]"));
	}

	#[test]
	fn an_old_relative_destination_is_found_and_rewritten_on_the_next_edit() {
		let env = env();
		let mut folder = make(&env, "dark");
		let src = env.root.join("NOTES.TXT");
		fs::write(&src, b"notes").unwrap();
		folder
			.transaction(argv(&["add", "file"]), |tx| {
				tx.add_file(&src, "Sunset/NOTES.TXT", None)
			})
			.unwrap();
		// A recipe from before the stored form was fixed.
		let old = folder
			.recipe_text()
			.replace("C:\\Sunset\\NOTES.TXT", "Sunset/NOTES.TXT")
			.replace("'C:\\Sunset\\NOTES.TXT'", "\"Sunset/NOTES.TXT\"");
		assert!(old.contains("Sunset/NOTES.TXT"), "{old}");
		fs::write(folder.root().join("remix.toml"), old).unwrap();
		let mut folder = RemixFolder::open(folder.root()).unwrap();
		folder
			.transaction(argv(&["set", "x"]), |tx| {
				tx.set_component_of("Sunset/NOTES.TXT", Some("sunset"))
			})
			.unwrap();
		let recipe: DocumentMut = folder.recipe_text().parse().unwrap();
		assert_eq!(
			recipe["files"][0]["destination"].as_str(),
			Some("C:\\Sunset\\NOTES.TXT")
		);
		assert_eq!(recipe["files"][0]["component"].as_str(), Some("sunset"));
		folder
			.transaction(argv(&["remove"]), |tx| {
				tx.remove(ItemKind::File, "Sunset\\NOTES.TXT")
			})
			.unwrap();
		assert!(!folder.recipe_text().contains("[[files]]"));
	}

	#[test]
	fn add_file_refuses_bad_destinations_without_touching_the_folder() {
		let env = env();
		let mut folder = make(&env, "dark");
		let src = env.root.join("a.txt");
		fs::write(&src, b"a").unwrap();
		for bad in [
			"",
			"../x/a.txt",
			"D:\\x\\a.txt",
			"a.txt",
			"x/CON.txt",
			"/etc/a",
		] {
			let error = folder
				.transaction(argv(&["add", "file"]), |tx| tx.add_file(&src, bad, None))
				.unwrap_err();
			assert_eq!(error.code(), "key.invalid", "{bad}");
		}
		assert!(!folder.recipe_text().contains("[[files]]"));
		assert!(!folder.root().join("files/x").exists());
	}

	#[test]
	fn wallpapers_keep_the_original_and_the_bmp() {
		let env = env();
		let mut folder = make(&env, "dark");
		let jpg = env.root.join("My Lake.jpg");
		fs::write(&jpg, b"jpeg").unwrap();
		let change = folder
			.transaction(argv(&["add", "wallpaper"]), |tx| {
				tx.add_wallpaper(&jpg, b"BMbytes", "Lake", None, true)
			})
			.unwrap();
		let paths: Vec<_> = change.files.iter().map(|f| f.path.as_str()).collect();
		assert_eq!(paths, ["wallpapers/My-Lake.bmp", "wallpapers/My-Lake.jpg"]);
		let text = folder.recipe_text();
		assert!(text.contains("source = \"wallpapers/My-Lake.bmp\""));
		assert!(text.contains("original = \"wallpapers/My-Lake.jpg\""));
		assert!(text.contains("default = \"Lake\""));
		folder
			.transaction(argv(&["remove"]), |tx| {
				tx.remove(ItemKind::Wallpaper, "Lake")
			})
			.unwrap();
		assert!(!folder.root().join("wallpapers/My-Lake.bmp").exists());
		assert!(!folder.recipe_text().contains("default"));
		let bmp = env.root.join("sea.bmp");
		fs::write(&bmp, b"BMsea").unwrap();
		let change = folder
			.transaction(argv(&["add", "wallpaper"]), |tx| {
				tx.add_wallpaper(&bmp, b"BMsea", "Sea", Some("me"), false)
			})
			.unwrap();
		assert_eq!(change.files.len(), 1);
	}

	#[test]
	fn shortcuts_startup_and_components() {
		let env = env();
		let mut folder = make(&env, "dark");
		let icon = env.root.join("app.ico");
		fs::write(&icon, b"ico").unwrap();
		folder
			.transaction(argv(&["add", "shortcut"]), |tx| {
				tx.add_shortcut(ShortcutSpec {
					name: "Quill".to_string(),
					target: "C:\\Quill\\QUILL32.EXE".to_string(),
					icon: Some(icon.clone()),
					..ShortcutSpec::default()
				})
			})
			.unwrap();
		assert!(folder.root().join("icons/app.ico").is_file());
		assert!(folder.recipe_text().contains("icon = \"icons/app.ico\""));
		folder
			.transaction(argv(&["add", "startup"]), |tx| {
				tx.add_startup("Quill", "C:\\Quill\\QUILL32.EXE")
			})
			.unwrap();
		let licence = env.root.join("LICENSE-MIT");
		fs::write(&licence, b"MIT").unwrap();
		folder
			.transaction(argv(&["add", "component"]), |tx| {
				tx.upsert_component(ComponentSpec {
					id: "quill".to_string(),
					licence: Some("MIT".to_string()),
					licence_file: Some(licence.clone()),
					..ComponentSpec::default()
				})
			})
			.unwrap();
		let change = folder
			.transaction(argv(&["add", "component"]), |tx| {
				tx.upsert_component(ComponentSpec {
					id: "quill".to_string(),
					name: Some("Quill".to_string()),
					..ComponentSpec::default()
				})
			})
			.unwrap();
		assert_eq!(change.changes[0].key, "components.quill.name");
		let text = folder.recipe_text();
		assert!(
			text.contains("licence_files = [\"licences/quill/LICENSE-MIT\"]"),
			"{text}"
		);
		assert_eq!(text.matches("[[components]]").count(), 1);
		folder
			.transaction(argv(&["remove"]), |tx| {
				tx.remove(ItemKind::Shortcut, "Quill")
			})
			.unwrap();
		assert!(!folder.root().join("icons/app.ico").exists());
		folder
			.transaction(argv(&["remove"]), |tx| {
				tx.remove(ItemKind::Component, "quill")
			})
			.unwrap();
		assert!(!folder.root().join("licences/quill").exists());
	}

	#[test]
	fn a_shared_file_stays_until_nothing_refers_to_it() {
		let env = env();
		let mut folder = make(&env, "dark");
		let icon = env.root.join("app.ico");
		fs::write(&icon, b"ico").unwrap();
		for name in ["One", "Two"] {
			folder
				.transaction(argv(&["add", "shortcut"]), |tx| {
					tx.add_shortcut(ShortcutSpec {
						name: name.to_string(),
						target: "x".to_string(),
						icon: Some(icon.clone()),
						..ShortcutSpec::default()
					})
				})
				.unwrap();
		}
		folder
			.transaction(argv(&["remove"]), |tx| tx.remove(ItemKind::Shortcut, "One"))
			.unwrap();
		assert!(folder.root().join("icons/app.ico").exists());
		folder
			.transaction(argv(&["remove"]), |tx| tx.remove(ItemKind::Shortcut, "Two"))
			.unwrap();
		assert!(!folder.root().join("icons/app.ico").exists());
	}

	#[test]
	fn the_component_of_an_entry_can_be_set_and_cleared() {
		let env = env();
		let mut folder = make(&env, "dark");
		let src = env.root.join("a.exe");
		fs::write(&src, b"a").unwrap();
		folder
			.transaction(argv(&["add", "file"]), |tx| {
				tx.add_file(&src, "App/a.exe", None)
			})
			.unwrap();
		folder
			.transaction(argv(&["x"]), |tx| {
				tx.set_component_of("App/a.exe", Some("app"))
			})
			.unwrap();
		assert!(folder.recipe_text().contains("component = \"app\""));
		folder
			.transaction(argv(&["x"]), |tx| tx.set_component_of("App/a.exe", None))
			.unwrap();
		assert!(!folder.recipe_text().contains("component"));
		let error = folder
			.transaction(argv(&["x"]), |tx| tx.set_component_of("nope", None))
			.unwrap_err();
		assert_eq!(error.code(), "item.missing");
	}

	#[test]
	fn a_snapshot_restores_the_recipe_the_journal_and_the_files() {
		let env = env();
		let mut folder = make(&env, "dark");
		let src = env.root.join("a.exe");
		fs::write(&src, b"a").unwrap();
		folder
			.transaction(argv(&["add", "file"]), |tx| {
				tx.add_file(&src, "App/a.exe", None)
			})
			.unwrap();
		let snapshot = folder.snapshot();
		let recipe = folder.recipe_text().to_string();
		folder
			.transaction(argv(&["remove"]), |tx| {
				tx.remove(ItemKind::File, "App/a.exe")
			})
			.unwrap();
		folder
			.transaction(argv(&["set"]), |tx| tx.set("remix.title", "Other"))
			.unwrap();
		let extra = env.root.join("b.exe");
		fs::write(&extra, b"b").unwrap();
		folder
			.transaction(argv(&["add", "file"]), |tx| {
				tx.add_file(&extra, "App/b.exe", None)
			})
			.unwrap();
		folder.restore(snapshot).unwrap();
		assert_eq!(folder.recipe_text(), recipe);
		assert_eq!(
			fs::read_to_string(folder.root().join("remix.toml")).unwrap(),
			recipe
		);
		assert!(folder.root().join("files/App/a.exe").is_file());
		assert!(!folder.root().join("files/App/b.exe").exists());
		assert_eq!(folder.journal().unwrap().entries.len(), 2);
	}

	#[test]
	fn the_journal_records_what_files_were_written() {
		let env = env();
		let mut folder = make(&env, "dark");
		let src = env.root.join("a.exe");
		fs::write(&src, b"a").unwrap();
		folder
			.transaction(argv(&["add", "file", "x"]), |tx| {
				tx.add_file(&src, "App/a.exe", None)
			})
			.unwrap();
		let journal = folder.journal().unwrap();
		let entry = journal.entries.last().unwrap();
		assert_eq!(entry.argv, argv(&["add", "file", "x"]));
		assert_eq!(
			entry.sha256["files/App/a.exe"],
			hex::encode(Sha256::digest(b"a"))
		);
	}
}
