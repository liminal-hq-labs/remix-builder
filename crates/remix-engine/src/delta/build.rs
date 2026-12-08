// The remix disc: the seven stages of INTERFACES.md from a remix folder and its base kit to a stage folder holding the disc, its payload
// manifest and the licence package.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/build.py`: `folder`, `base`, `extract`, `cabinet`, `live`, `iso` and `licences`. `reactos.cab` is never changed, every
//! edit is guarded by the kit's SHA-256 of the published file, and two builds of one folder give the same bytes. The stage is the cached
//! extraction made again with hard links (a plain copy where a link cannot be made), so it costs no second copy of the disc; every edit
//! writes a new file, so the cache's own files never change.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::Value;
use sha2::{Digest, Sha256};

use super::edits::{self, Install};
use super::firstlogon;
use super::hiveinf;
use super::payload::{self, Files};
use super::plan::{self, Plan};
use crate::commands::Context;
use crate::core::canonical;
use crate::core::errors::EngineError;
use crate::core::events::Events;
use crate::core::hashing::sha256_file;
use crate::core::log::log;
use crate::core::work::ensure;
use crate::disc::cab::{PathFlavour, Reader};
use crate::disc::cab_write::{Cabinets, build_cabinet};
use crate::disc::disctree;
use crate::disc::inf::py_path;
use crate::disc::isoread::{make_writable, remove_tree};
use crate::disc::isowrite::{Disc, detect_writer, write_iso};
use crate::disc::probe::{self, Reader as ProbeReader};
use crate::kit::inventory;
use crate::kit::kit::{self, Kit};
use crate::kit::notices;
use crate::recipe::lockfile;
use crate::recipe::recipe::{self, Resolved};
use crate::recipe::trim_apply::{REACTOS_INF, REGISTRY_INF};
use crate::recipe::trim_resolve::totals;

/// The time every file in the cabinet and on the disc carries: 2026-12-01 00:00:00 UTC. A constant, so the disc is a function of its
/// inputs.
pub const EPOCH: i64 = 1_796_083_200;
/// The stages: id and title, in order.
pub const STAGES: [(&str, &str); 7] = [
	("folder", "Read the remix folder"),
	("base", "Check the base disc and kit"),
	("extract", "Extract and check the base disc"),
	("cabinet", "Write the remix cabinet"),
	("live", "Change the live environment"),
	("iso", "Write the disc"),
	("licences", "Write the licence package"),
];

/// What a build made, in the stage folder: the disc, the test install CD (or `None`), the payload manifest, the build's nonce, the disc's
/// name and the ISO writer's identity.
#[derive(Debug, Clone)]
pub struct BuildResult {
	/// The published disc.
	pub iso: PathBuf,
	/// The test install CD.
	pub install_cd: Option<PathBuf>,
	/// The payload manifest.
	pub payload: PathBuf,
	/// The build's nonce.
	pub nonce: String,
	/// `NAME` of the files.
	pub name: String,
	/// The ISO writer, as `mkisofs 3.02a09`.
	pub writer: String,
}

/// `NAME` of the files: the title lower-cased with spaces as hyphens, and any other character that is not a letter, digit, dot, underscore
/// or hyphen as a hyphen.
pub fn disc_name(title: &str) -> String {
	let lowered = title.to_lowercase().replace(' ', "-");
	let mut out = String::new();
	let mut dashing = false;
	for c in lowered.chars() {
		if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-') {
			out.push(c);
			dashing = false;
		} else if !dashing {
			out.push('-');
			dashing = true;
		}
	}
	let trimmed = out.trim_matches(['-', '.']);
	if trimmed.is_empty() {
		"remix".to_string()
	} else {
		trimmed.to_string()
	}
}

/// One build's state: the events and the stage counter.
struct Run<'a> {
	events: Option<&'a mut Events>,
	number: usize,
}

impl Run<'_> {
	fn stage(&mut self, identifier: &str) {
		self.number += 1;
		let (id, title) = STAGES[self.number - 1];
		debug_assert_eq!(id, identifier);
		log(
			"remix-iso",
			&format!("{}/{} {title}", self.number, STAGES.len()),
		);
		if let Some(events) = self.events.as_mut() {
			let _ = events.stage(id, self.number as u64, STAGES.len() as u64, title);
		}
	}

	fn progress(&mut self, identifier: &str, done: u64, total: u64, unit: &str) {
		if let Some(events) = self.events.as_mut() {
			let _ = events.progress_in(identifier, done, total, unit);
		}
	}

	fn warning(&mut self, code: &str, text: &str, subject: Option<&str>) {
		log("remix-iso", &format!("{code}: {text}"));
		if let Some(events) = self.events.as_mut() {
			let _ = events.warning(code, text, subject);
		}
	}
}

fn unsafe_folder(path: &Path, error: impl std::fmt::Display) -> EngineError {
	EngineError::new(
		"folder.unsafe",
		format!("{} cannot be used: {error}", py_path(path)),
	)
	.with_subject(py_path(path))
}

/// The disc's files on the disk and what each should hold (`files`), changed only through `put` and `remove`.
struct Tree {
	root: PathBuf,
	files: Files,
	guard: BTreeMap<String, String>,
}

impl Tree {
	/// A file of the base, checked against the kit's SHA-256 for it.
	fn need(&self, path: &str) -> Result<Vec<u8>, EngineError> {
		let Some(expected) = self.guard.get(path) else {
			return Err(
				EngineError::new("guard.mismatch", format!("{path} is not in the kit"))
					.with_subject(path),
			);
		};
		edits::read_guarded(&self.root, path, expected)
	}

	fn read(&self, path: &str) -> Result<Vec<u8>, EngineError> {
		std::fs::read(self.root.join(path)).map_err(|error| {
			EngineError::new("file.missing", format!("{path} cannot be read: {error}"))
				.with_subject(path)
		})
	}

	fn put(&mut self, path: &str, data: &[u8]) -> Result<(), EngineError> {
		edits::replace_file(&self.root, path, data)?;
		self.files.insert(
			path.to_string(),
			(data.len() as u64, hex::encode(Sha256::digest(data))),
		);
		Ok(())
	}

	fn remove(&mut self, path: &str) -> Result<(), EngineError> {
		std::fs::remove_file(self.root.join(path))
			.map_err(|error| unsafe_folder(&self.root.join(path), error))?;
		self.files.remove(path);
		Ok(())
	}

	/// A second tree of the same files, made with hard links: an edit through `put` writes a new file, so neither tree changes the other.
	fn fork(&self, root: &Path) -> Result<Tree, EngineError> {
		fn folders(base: &Path, from: &Path, root: &Path) -> std::io::Result<()> {
			for entry in std::fs::read_dir(from)? {
				let entry = entry?;
				if entry.file_type()?.is_dir() {
					let relative = entry.path();
					let relative = relative
						.strip_prefix(base)
						.unwrap_or(&relative)
						.to_path_buf();
					std::fs::create_dir_all(root.join(relative))?;
					folders(base, &entry.path(), root)?;
				}
			}
			Ok(())
		}
		std::fs::create_dir_all(root).map_err(|error| unsafe_folder(root, error))?;
		folders(&self.root, &self.root, root).map_err(|error| unsafe_folder(root, error))?;
		for path in self.files.keys() {
			link_or_copy(&self.root.join(path), &root.join(path))
				.map_err(|error| unsafe_folder(&root.join(path), error))?;
		}
		Ok(Tree {
			root: root.to_path_buf(),
			files: self.files.clone(),
			guard: self.guard.clone(),
		})
	}
}

fn link_or_copy(from: &Path, to: &Path) -> std::io::Result<()> {
	if let Some(parent) = to.parent() {
		std::fs::create_dir_all(parent)?;
	}
	if std::fs::hard_link(from, to).is_err() {
		std::fs::copy(from, to)?;
	}
	Ok(())
}

/// A copy of the cached extraction made with hard links where the file system allows and with copies where it does not.
fn copy_tree(source: &Path, target: &Path) -> Result<(), EngineError> {
	fn walk(source: &Path, target: &Path) -> std::io::Result<()> {
		std::fs::create_dir_all(target)?;
		for entry in std::fs::read_dir(source)? {
			let entry = entry?;
			let kind = entry.file_type()?;
			let to = target.join(entry.file_name());
			if kind.is_dir() {
				walk(&entry.path(), &to)?;
			} else if kind.is_symlink() {
				#[cfg(unix)]
				std::os::unix::fs::symlink(std::fs::read_link(entry.path())?, &to)?;
				#[cfg(not(unix))]
				std::fs::copy(entry.path(), &to).map(|_| ())?;
			} else {
				link_or_copy(&entry.path(), &to)?;
			}
		}
		Ok(())
	}
	walk(source, target).map_err(|error| {
		EngineError::new(
			"folder.unsafe",
			format!("could not copy the extracted disc: {error}"),
		)
		.with_subject(py_path(target))
	})?;
	make_writable(target);
	Ok(())
}

/// The base disc the recipe names: it exists, is a fork disc and is the kit's disc (`base.missing`, `base.kind`, `base.mismatch`).
fn check_base(
	context: &Context,
	resolved: &Resolved,
	kit_info: &Value,
	remix_dir: &Path,
	scratch: &Path,
) -> Result<PathBuf, EngineError> {
	let named = resolved.text("base.iso_path");
	if named.is_empty() {
		return Err(EngineError::new(
			"base.missing",
			"the remix names no base disc: set [base] iso_path",
		)
		.with_subject("base.iso_path"));
	}
	let iso = if Path::new(&named).is_absolute() {
		PathBuf::from(&named)
	} else {
		remix_dir.join(&named)
	};
	if !iso.is_file() {
		return Err(EngineError::new(
			"base.missing",
			format!("the base disc {} is not a file", py_path(&iso)),
		)
		.with_subject(py_path(&iso)));
	}
	let expected = &kit_info["iso"];
	if resolved.value("base.iso_sha256") != expected["sha256"] {
		return Err(EngineError::new(
			"base.mismatch",
			"the remix's base.iso_sha256 is not the disc the kit describes",
		)
		.with_subject("base.iso_sha256"));
	}
	let size = std::fs::metadata(&iso).map(|meta| meta.len()).unwrap_or(0);
	let same = Some(size) == expected["size"].as_u64()
		&& sha256_file(&iso)
			.map_err(|error| {
				EngineError::new(
					"base.missing",
					format!("{} cannot be read: {error}", py_path(&iso)),
				)
				.with_subject(py_path(&iso))
			})?
			.as_str() == expected["sha256"].as_str().unwrap_or("");
	if !same {
		let reader = ProbeReader {
			tools: &context.tools,
			runner: context.runner.as_ref(),
		};
		let found = probe::probe(&reader, &iso, scratch)?;
		let kind = found["kind"].as_str().unwrap_or("").to_string();
		let name = iso
			.file_name()
			.map(|name| name.to_string_lossy().into_owned())
			.unwrap_or_default();
		if Some(kind.as_str()) != kit_info["kind"].as_str() {
			return Err(EngineError::new(
				"base.kind",
				format!("{name} is not an Afterglow fork disc ({kind})"),
			)
			.with_subject(py_path(&iso)));
		}
		return Err(EngineError::new(
			"base.mismatch",
			format!("{name} is not the disc the kit describes (size or SHA-256 differ)"),
		)
		.with_subject(py_path(&iso)));
	}
	Ok(iso)
}

/// Checks every file of the extracted tree against `disc-tree.json` (`guard.mismatch` naming the first bad path); returns the listing.
fn check_extracted(
	tree: &Path,
	disc_tree: &Value,
	run: &mut Run<'_>,
) -> Result<Files, EngineError> {
	let listing = disctree::list_tree(tree).map_err(|error| unsafe_folder(tree, error))?;
	run.progress(
		"extract",
		listing.len() as u64,
		listing.len() as u64,
		"files",
	);
	let pairs = |rows: &[Value]| -> Files {
		rows.iter()
			.map(|entry| {
				(
					entry["path"].as_str().unwrap_or("").to_string(),
					(
						entry["size"].as_u64().unwrap_or(0),
						entry["sha256"].as_str().unwrap_or("").to_string(),
					),
				)
			})
			.collect()
	};
	let now = pairs(&listing);
	let wanted = pairs(disc_tree["files"].as_array().map_or(&[][..], Vec::as_slice));
	let mut paths: Vec<&String> = now.keys().chain(wanted.keys()).collect();
	paths.sort();
	paths.dedup();
	for path in paths {
		if now.get(path) != wanted.get(path) {
			let what = if !now.contains_key(path) {
				"is not in the extracted disc"
			} else if !wanted.contains_key(path) {
				"is not in the kit"
			} else {
				"does not match the kit"
			};
			return Err(
				EngineError::new("guard.mismatch", format!("{path} {what}")).with_subject(path)
			);
		}
	}
	Ok(now)
}

/// What building a cabinet needs.
struct Host<'a> {
	context: &'a Context,
}

impl Host<'_> {
	fn cabinets(&self) -> Cabinets<'_> {
		Cabinets {
			tools: &self.context.tools,
			runner: self.context.runner.as_ref(),
			flavour: PathFlavour::default(),
		}
	}

	fn reader(&self) -> Reader<'_> {
		Reader {
			tools: &self.context.tools,
			runner: self.context.runner.as_ref(),
			flavour: PathFlavour::default(),
		}
	}

	fn cabinet(&self, plan: &Plan, scratch: &Path) -> Result<(Vec<u8>, Vec<u8>), EngineError> {
		build_cabinet(
			&self.cabinets(),
			&plan.members,
			&plan.directories.paths,
			EPOCH,
			scratch,
		)
	}
}

/// `remix.cab`, `remix.inf`, `remixreg.inf`, the `txtsetup.sif` lines and the theme's `unattend.inf` line, written into `tree`.
fn cabinet_stage(
	host: &Host<'_>,
	tree: &mut Tree,
	plan: &Plan,
	texts: &[(String, Vec<u8>)],
	scratch: &Path,
) -> Result<(), EngineError> {
	for name in ["i386/remix.cab", "i386/remix.inf", "i386/remixreg.inf"] {
		if tree.files.contains_key(name) {
			return Err(EngineError::new(
				"guard.mismatch",
				format!("the base disc already has {name}"),
			)
			.with_subject(name));
		}
	}
	let (cabinet, listing) = host.cabinet(plan, scratch)?;
	tree.put("i386/remix.cab", &cabinet)?;
	tree.put("i386/remix.inf", &listing)?;
	tree.put("i386/remixreg.inf", &hiveinf::render(&plan.ops)?)?;
	let txtsetup = edits::add_remix_cabinet(&tree.need(edits::TXTSETUP)?)?;
	tree.put(edits::TXTSETUP, &txtsetup)?;
	if let Some(applied) = &plan.trim {
		// The trim leaves lines out of `reactos.inf` (and `registry.inf`); `reactos.cab` itself is never changed.
		tree.put(REACTOS_INF, &applied.reactos_inf)?;
		tree.put(REGISTRY_INF, &applied.registry_inf)?;
		let [groups, files, ..] = totals(&applied.selection);
		log(
			"remix-iso",
			&format!(
				"trim: {groups} group(s), {files} file(s) left off, {} INF(s) filtered, {} shortcut line(s) and {} registry value(s) taken out",
				applied.replaced.len(),
				applied.shortcuts_removed.len(),
				applied.registry_removed.len()
			),
		);
	}
	if let Some(theme) = &plan.theme_value {
		let data = edits::set_theme(&tree.need(edits::UNATTEND)?, theme, edits::UNATTEND)?;
		tree.put(edits::UNATTEND, &data)?;
	}
	for (name, data) in texts {
		tree.put(&format!("LICENSES/{name}"), data)?;
	}
	Ok(())
}

fn live_stage(tree: &mut Tree, plan: &Plan, run: &mut Run<'_>) -> Result<(), EngineError> {
	if let Some(theme) = &plan.theme_value
		&& tree.files.contains_key(edits::LIVE_UNATTEND)
	{
		let data = edits::set_theme(
			&tree.need(edits::LIVE_UNATTEND)?,
			theme,
			edits::LIVE_UNATTEND,
		)?;
		tree.put(edits::LIVE_UNATTEND, &data)?;
	}
	for (path, data) in &plan.live_files {
		tree.put(path, data)?;
	}
	for path in &plan.live_removed {
		tree.remove(path)?;
	}
	for note in &plan.notes {
		run.warning("WARN-LIVE", note, None);
	}
	Ok(())
}

fn boot_names(tree: &mut Tree, resolved: &Resolved) -> Result<(), EngineError> {
	let keys = ["boot.media_title", "boot.live_name", "boot.setup_name"];
	if keys.iter().all(|key| resolved.is_default(key)) {
		return Ok(());
	}
	let pick = |key: &str| (!resolved.is_default(key)).then(|| resolved.text(key));
	let (title, live, setup) = (pick(keys[0]), pick(keys[1]), pick(keys[2]));
	let data = edits::rename_boot(
		&tree.need(edits::FREELDR)?,
		title.as_deref(),
		setup.as_deref(),
		live.as_deref(),
	)?;
	tree.put(edits::FREELDR, &data)
}

/// The test install CD's tree: answers, `DefaultOS=Setup`, no debugger, and the reporting cabinet when the remix has no script.
fn install_cd_stage(
	host: &Host<'_>,
	tree: &mut Tree,
	plan: &Plan,
	resolved: &Resolved,
	scratch: &Path,
	published_has_script: bool,
) -> Result<(), EngineError> {
	if !published_has_script {
		let (cabinet, listing) = host.cabinet(plan, scratch)?;
		tree.put("i386/remix.cab", &cabinet)?;
		tree.put("i386/remix.inf", &listing)?;
		tree.put("i386/remixreg.inf", &hiveinf::render(&plan.ops)?)?;
	}
	let install = Install {
		computer_name: resolved.text("install.computer_name"),
		owner_name: resolved.text("install.owner_name"),
		locale: resolved.text("install.locale"),
		time_zone: resolved.text("install.time_zone"),
	};
	let unattend = edits::install_answers(&tree.read(edits::UNATTEND)?, &install)?;
	tree.put(edits::UNATTEND, &unattend)?;
	let freeldr = edits::install_freeldr(&tree.read(edits::FREELDR)?)?;
	tree.put(edits::FREELDR, &freeldr)?;
	let txtsetup = edits::install_txtsetup(&tree.read(edits::TXTSETUP)?)?;
	tree.put(edits::TXTSETUP, &txtsetup)
}

fn write_stage(stage: &Path, name: &str, data: &[u8]) -> Result<(), EngineError> {
	let target = stage.join(name);
	if let Some(parent) = target.parent() {
		std::fs::create_dir_all(parent).map_err(|error| unsafe_folder(parent, error))?;
	}
	std::fs::write(&target, data).map_err(|error| unsafe_folder(&target, error))
}

/// Builds the remix disc of `remix_dir` on the base kit `kit_path` into `stage`, with `events` if given.
pub fn build(
	context: &Context,
	remix_dir: &Path,
	kit_path: &Path,
	stage: &Path,
	install_cd: bool,
	events: Option<&mut Events>,
) -> Result<BuildResult, EngineError> {
	let mut run = Run { events, number: 0 };
	std::fs::create_dir_all(stage).map_err(|error| unsafe_folder(stage, error))?;
	let holder =
		ensure(&context.work, &["stage"]).map_err(|error| unsafe_folder(&context.work, error))?;
	let scratch = tempfile::Builder::new()
		.prefix("remix-iso-")
		.tempdir_in(holder)
		.map_err(|error| unsafe_folder(&context.work, error))?
		.keep();
	let result = run_build(
		context, remix_dir, kit_path, stage, install_cd, &mut run, &scratch,
	);
	remove_tree(&scratch);
	result
}

fn run_build(
	context: &Context,
	remix_dir: &Path,
	kit_path: &Path,
	stage: &Path,
	install_cd: bool,
	run: &mut Run<'_>,
	scratch: &Path,
) -> Result<BuildResult, EngineError> {
	let host = Host { context };
	// 1. folder
	run.stage("folder");
	let kit_recipe = recipe::load_kit(kit_path)?;
	let resolved = recipe::load(remix_dir, Some(&kit_recipe), true)?;
	lockfile::check(remix_dir, Some(&kit_recipe))?;
	let lock_path = remix_dir.join(lockfile::NAME);
	let lock_sha = sha256_file(&lock_path).map_err(|error| unsafe_folder(&lock_path, error))?;

	// 2. base
	run.stage("base");
	let opened: Kit = Kit::open(kit_path)?;
	if opened.json["kind"].as_str() != Some(kit::KIND) {
		return Err(EngineError::new(
			"base.kind",
			format!(
				"the kit is for {}, not {}",
				crate::core::events::python_repr(opened.json["kind"].as_str().unwrap_or("")),
				crate::core::events::python_repr(kit::KIND)
			),
		)
		.with_subject(py_path(kit_path)));
	}
	let probing = ensure(scratch, &["probe"]).map_err(|error| unsafe_folder(scratch, error))?;
	let iso = check_base(context, &resolved, &opened.json, remix_dir, &probing)?;
	let token = firstlogon::nonce(&lock_sha, &opened.sha256);

	// 3. extract
	run.stage("extract");
	let sha = opened.json["iso"]["sha256"].as_str().unwrap_or("");
	let (cached, _document) = kit::extract_disc(context, &iso, sha)?;
	let root = scratch.join("tree");
	copy_tree(&cached, &root)?;
	let guard: BTreeMap<String, String> = opened.disc_tree["files"]
		.as_array()
		.into_iter()
		.flatten()
		.map(|entry| {
			(
				entry["path"].as_str().unwrap_or("").to_string(),
				entry["sha256"].as_str().unwrap_or("").to_string(),
			)
		})
		.collect();
	let listing = check_extracted(&root, &opened.disc_tree, run)?;
	let base_files: Files = listing.clone();
	let mut tree = Tree {
		root: root.clone(),
		files: listing,
		guard,
	};

	// 4. cabinet
	run.stage("cabinet");
	let inventory_doc = inventory::with_remix(&opened.inventory, &resolved)?;
	for warning in inventory::warnings(&inventory_doc) {
		run.warning(
			warning["code"].as_str().unwrap_or(""),
			warning["text"].as_str().unwrap_or(""),
			warning["subject"].as_str(),
		);
	}
	let readme = notices::render_readme(&resolved, &opened.json)?;
	let changes = notices::render_changes(&resolved)?;
	let notice_files: Vec<(String, Vec<u8>)> = vec![
		("REMIX-README.txt".to_string(), readme.clone()),
		("REMIX-CHANGES.txt".to_string(), changes.clone()),
	];
	for (name, _) in &notice_files {
		if tree.files.contains_key(name) {
			return Err(EngineError::new(
				"guard.mismatch",
				format!("the base disc already has {name}"),
			)
			.with_subject(name));
		}
	}
	let texts = plan::licence_texts(&resolved)?;
	let reader = host.reader();
	let published = plan::build(
		&reader,
		&resolved,
		&opened,
		&root,
		&notice_files,
		&token,
		false,
	)?;
	for path in resolved
		.value("trim.files")
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
	{
		run.warning(
			"WARN-TRIM-PATH",
			&format!(
				"{path} is left off outside the named groups, which is not tested: boot the remix and look"
			),
			Some(path),
		);
	}
	let testcd_plan = if published.script.is_some() {
		None
	} else {
		Some(plan::build(
			&reader,
			&resolved,
			&opened,
			&root,
			&notice_files,
			&token,
			true,
		)?)
	};
	let testcd_plan_ref: &Plan = testcd_plan.as_ref().unwrap_or(&published);
	cabinet_stage(&host, &mut tree, &published, &texts, &scratch.join("cab"))?;
	for (name, data) in &notice_files {
		tree.put(name, data)?;
	}

	// 5. live
	run.stage("live");
	live_stage(&mut tree, &published, run)?;

	// 6. iso
	run.stage("iso");
	boot_names(&mut tree, &resolved)?;
	edits::check_no_answers(&root)?;
	let writer = detect_writer(&context.tools, context.runner.as_ref())?;
	log("remix-iso", &format!("writing with {}", writer.identity()));
	let name = disc_name(&resolved.text("remix.title"));
	let publisher = opened.json["iso"]["publisher"]
		.as_str()
		.unwrap_or("")
		.to_string();
	let volume = resolved.text("iso.volume");
	let mut cd_tree = if install_cd {
		Some(tree.fork(&scratch.join("tree-cd"))?)
	} else {
		None
	};
	let disc_files = tree.files.clone();
	let flavour = PathFlavour::default();
	let out = write_iso(
		context.runner.as_ref(),
		&Disc {
			tree: &root,
			out: &stage.join(format!("{name}.iso")),
			scratch: &scratch.join("iso"),
			writer: &writer,
			epoch: EPOCH,
			volume: &volume,
			publisher: &publisher,
			planned: &tree.files,
			hybrid: true,
			flavour,
		},
	)?;
	let size = std::fs::metadata(&out).map(|meta| meta.len()).unwrap_or(0);
	run.progress("iso", size, size, "bytes");
	let file_name = |path: &Path| {
		path.file_name()
			.map(|name| name.to_string_lossy().into_owned())
			.unwrap_or_default()
	};
	let digest = |path: &Path| sha256_file(path).map_err(|error| unsafe_folder(path, error));
	if let Some(events) = run.events.as_mut() {
		let _ = events.artefact("iso", &file_name(&out), &digest(&out)?);
	}
	let mut cd_out = None;
	if let Some(cd) = cd_tree.as_mut() {
		install_cd_stage(
			&host,
			cd,
			testcd_plan_ref,
			&resolved,
			&scratch.join("cab-cd"),
			published.script.is_some(),
		)?;
		let written = write_iso(
			context.runner.as_ref(),
			&Disc {
				tree: &cd.root,
				out: &stage.join(format!("{name}.install-cd.iso")),
				scratch: &scratch.join("iso-cd"),
				writer: &writer,
				epoch: EPOCH,
				volume: &volume,
				publisher: &publisher,
				planned: &cd.files,
				hybrid: true,
				flavour,
			},
		)?;
		if let Some(events) = run.events.as_mut() {
			let _ = events.artefact("iso", &file_name(&written), &digest(&written)?);
		}
		cd_out = Some(written);
	}

	// 7. licences
	run.stage("licences");
	write_stage(
		stage,
		"inventory.json",
		&canonical::dumps_bytes(&inventory_doc, false),
	)?;
	write_stage(stage, "REMIX-README.txt", &readme)?;
	write_stage(stage, "REMIX-CHANGES.txt", &changes)?;
	let catalogue: Vec<Value> = opened.sources["sources"]
		.as_array()
		.cloned()
		.unwrap_or_default();
	write_stage(
		stage,
		"SOURCE.txt",
		&notices::render_source(&resolved, &opened.json, &inventory_doc, &catalogue),
	)?;
	write_stage(
		stage,
		"CREDITS.txt",
		&notices::render_credits(&resolved, &inventory_doc, Some(&opened.base)),
	)?;
	let licences = stage.join("LICENSES");
	if licences.exists() {
		std::fs::remove_dir_all(&licences).map_err(|error| unsafe_folder(&licences, error))?;
	}
	std::fs::create_dir_all(&licences).map_err(|error| unsafe_folder(&licences, error))?;
	for (notice, data) in &opened.notices {
		if notice.starts_with("LICENSES/") {
			write_stage(stage, notice, data)?;
		}
	}
	for (text, data) in &texts {
		write_stage(stage, &format!("LICENSES/{text}"), data)?;
	}
	let title = resolved.text("remix.title");
	let remix_sha = resolved.sha256();
	let manifest = payload::manifest(&payload::Inputs {
		kit_json: &opened.json,
		kit_sha256: &opened.sha256,
		title: &title,
		remix_sha256: &remix_sha,
		lock_sha256: &lock_sha,
		plan: &published,
		testcd_only: &testcd_plan_ref.testcd_only,
		base_files: &base_files,
		disc_files: &disc_files,
	});
	let payload_path = stage.join(format!("{name}.payload.json"));
	canonical::write(&payload_path, &manifest, false)
		.map_err(|error| unsafe_folder(&payload_path, error))?;
	if let Some(events) = run.events.as_mut() {
		let _ = events.artefact(
			"payload",
			&file_name(&payload_path),
			&digest(&payload_path)?,
		);
		let _ = events.done("built", None);
	}
	Ok(BuildResult {
		iso: out,
		install_cd: cd_out,
		payload: payload_path,
		nonce: token,
		name,
		writer: writer.identity(),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_disc_is_named_from_the_title() {
		assert_eq!(disc_name("Sunset"), "sunset");
		assert_eq!(disc_name("My Remix 2.0"), "my-remix-2.0");
		assert_eq!(disc_name("  A!!B  "), "a-b");
		assert_eq!(disc_name("..x.."), "x");
		assert_eq!(disc_name("???"), "remix");
		assert_eq!(disc_name(""), "remix");
		assert_eq!(disc_name("Caf\u{e9}"), "caf");
	}

	#[test]
	fn the_stages_are_the_interfaces_seven() {
		let ids: Vec<&str> = STAGES.iter().map(|(id, _)| *id).collect();
		assert_eq!(
			ids,
			[
				"folder", "base", "extract", "cabinet", "live", "iso", "licences"
			]
		);
	}
}
