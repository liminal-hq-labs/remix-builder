// Everything that can fail before a build, in order, as items.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The preflight shared by `remix check` and `remix build` (SPEC "Command line"): the folder, the
//! engine, the recipe and the lock, the files the lock names, the packaged sources, the engine's
//! `doctor`, the base disc and kit, free disk space and KVM. Nothing here changes the folder or
//! opens a socket.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

use nix::sys::statvfs::statvfs;
use remix_licence::{Finding, Inventory};
use remix_model::kit::KitFiles;
use remix_model::{RemixFolder, Schema, hash_file, layout};
use serde_json::Value;

use super::facts;
use super::receipt::kvm_present;
use super::sources;
use crate::context::Ctx;
use crate::engine::Engine;
use crate::error::CliError;
use remix_sources::SourceEntry;

/// The free space a build needs on the work folder's file system (RMX-32): 18 GiB. `doctor` holds
/// the same number; `REMIX_DISK_FLOOR` (bytes) replaces it for development and tests.
pub const DISK_FLOOR_BYTES: u64 = 18 * 1024 * 1024 * 1024;

/// What to check.
#[derive(Clone, Copy, Debug, Default)]
pub struct Options {
	/// The run includes a test boot, so it needs KVM.
	pub test_boot: bool,
	/// Check the recipe, lock, files and sources too (`verify` only needs the host and the kit).
	pub full: bool,
}

/// How an item came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
	/// Fine.
	Ready,
	/// A problem to fix.
	Failed,
	/// Not checked, or not needed.
	Skipped,
}

impl State {
	/// The word in `check`'s result.
	pub fn word(self) -> &'static str {
		match self {
			State::Ready => "ready",
			State::Failed => "failed",
			State::Skipped => "skipped",
		}
	}
}

/// One thing that was checked.
#[derive(Debug)]
pub struct Item {
	/// Its id: `folder`, `engine`, `recipe_lock`, `files`, `sources`, `doctor`, `base`, `disk`, `kvm`.
	pub id: &'static str,
	/// How it came out.
	pub state: State,
	/// A sentence for people.
	pub text: String,
	/// The error, when it failed.
	pub error: Option<CliError>,
}

impl Item {
	fn ready(id: &'static str, text: impl Into<String>) -> Item {
		Item {
			id,
			state: State::Ready,
			text: text.into(),
			error: None,
		}
	}

	fn skipped(id: &'static str, text: impl Into<String>) -> Item {
		Item {
			id,
			state: State::Skipped,
			text: text.into(),
			error: None,
		}
	}

	fn failed(id: &'static str, error: CliError) -> Item {
		Item {
			id,
			state: State::Failed,
			text: error.message.clone(),
			error: Some(error),
		}
	}

	/// The error's code, when it failed.
	pub fn code(&self) -> Option<&str> {
		self.error.as_ref().map(|error| error.code.as_str())
	}
}

/// A source an included id still needs downloaded.
#[derive(Debug)]
pub struct Download {
	/// Its id.
	pub id: String,
	/// What it is.
	pub what: String,
	/// Where from.
	pub url: Option<String>,
	/// The host in the URL.
	pub host: Option<String>,
	/// Its size, when known.
	pub size: Option<u64>,
}

/// What the preflight found.
#[derive(Debug, Default)]
pub struct Report {
	/// The items, in the order they were checked.
	pub items: Vec<Item>,
	/// The licence warnings; they never fail a check.
	pub warnings: Vec<Finding>,
	/// The downloads a build would need.
	pub downloads: Vec<Download>,
	/// The engine, when it was found.
	pub engine: Option<Engine>,
	/// `iso` or `v86`.
	pub target: String,
}

impl Report {
	/// Whether nothing failed.
	pub fn ready(&self) -> bool {
		self.items.iter().all(|item| item.state != State::Failed)
	}

	/// The exit code: 0 ready, 1 when a failed item is a folder problem, else 3 for a host problem
	/// (by each code's exit in the catalogue).
	pub fn exit(&self) -> u8 {
		let codes: Vec<u8> = self
			.items
			.iter()
			.filter_map(|item| item.error.as_ref().map(CliError::exit_code))
			.collect();
		if codes.is_empty() {
			0
		} else if codes.contains(&1) {
			1
		} else {
			3
		}
	}

	/// The failed item a build reports: the first folder problem, else the first host problem.
	pub fn first_failure(&self) -> Option<&CliError> {
		let failed = || self.items.iter().filter_map(|item| item.error.as_ref());
		failed()
			.find(|error| error.exit_code() == 1)
			.or_else(|| failed().next())
	}

	/// [`Report::first_failure`], taken out of the report.
	pub fn first_failure_owned(&mut self) -> Option<CliError> {
		let code = self.first_failure()?.code.clone();
		self.items
			.iter_mut()
			.find_map(|item| item.error.take_if(|error| error.code == code))
	}
}

/// Where the base kit is, or will be made.
#[derive(Debug, PartialEq, Eq)]
pub enum KitState {
	/// A kit file is there.
	Found(PathBuf),
	/// None is cached; `remix-engine kit` writes it here.
	Make(PathBuf),
	/// `[base] kit_path` names a file that is not there.
	Missing(PathBuf),
}

/// The kit the folder names, else the one cached for its disc, else where to make one.
pub fn kit_state(ctx: &Ctx, folder: &RemixFolder) -> KitState {
	let base = folder.base();
	if let Some(named) = base.kit_path {
		return if named.is_file() {
			KitState::Found(named)
		} else {
			KitState::Missing(named)
		};
	}
	let cached = ctx
		.work
		.join("kits")
		.join(format!("{}.tar", base.iso_sha256));
	if cached.is_file() {
		KitState::Found(cached)
	} else {
		KitState::Make(cached)
	}
}

fn disk_floor() -> u64 {
	std::env::var("REMIX_DISK_FLOOR")
		.ok()
		.and_then(|text| super::parse_size(&text))
		.unwrap_or(DISK_FLOOR_BYTES)
}

fn free_bytes(path: &Path) -> u64 {
	let mut probe = path.to_path_buf();
	while !probe.exists() && probe.pop() {}
	statvfs(&probe)
		.map(|stat| stat.blocks_available() * stat.fragment_size())
		.unwrap_or(0)
}

fn gb(bytes: u64) -> String {
	format!("{:.1} GB", bytes as f64 / 1e9)
}

fn host_of(url: &str) -> Option<String> {
	let rest = url.split_once("://")?.1;
	Some(rest.split(['/', ':']).next()?.to_string())
}

fn engine_dir_args(folder: &RemixFolder, kit: Option<&Path>) -> Vec<OsString> {
	let mut args = vec![
		OsString::from("--dir"),
		folder.root().as_os_str().to_os_string(),
	];
	if let Some(kit) = kit {
		args.push(OsString::from("--kit"));
		args.push(kit.as_os_str().to_os_string());
	}
	args
}

/// Files the lock names that are missing or changed, as errors.
fn lock_problems(root: &Path, lock: &Value) -> Vec<CliError> {
	let mut wanted: Vec<(String, Option<String>)> = Vec::new();
	let text =
		|entry: &Value, key: &str| entry.get(key).and_then(Value::as_str).map(str::to_string);
	for key in ["files", "wallpapers", "reg_files"] {
		for entry in lock
			.get(key)
			.and_then(Value::as_array)
			.into_iter()
			.flatten()
		{
			if let Some(source) = text(entry, "source") {
				wanted.push((source, text(entry, "sha256")));
			}
			if let Some(original) = text(entry, "original") {
				wanted.push((original, text(entry, "original_sha256")));
			}
		}
	}
	for component in lock
		.get("components")
		.and_then(Value::as_array)
		.into_iter()
		.flatten()
	{
		for entry in component
			.get("licence_files")
			.and_then(Value::as_array)
			.into_iter()
			.flatten()
		{
			if let Some(source) = text(entry, "source") {
				wanted.push((source, text(entry, "sha256")));
			}
		}
	}
	let mut problems = Vec::new();
	for (path, sha) in wanted {
		let relative = Path::new(&path);
		let plain = relative
			.components()
			.all(|part| matches!(part, Component::Normal(_)));
		let full = root.join(relative);
		if !plain || !full.is_file() {
			problems.push(
				CliError::new("file.missing", format!("{path} is not in the folder"))
					.arg("path", &path),
			);
			continue;
		}
		if let Some(want) = sha
			&& let Ok((found, _)) = hash_file(&full)
			&& !found.eq_ignore_ascii_case(&want)
		{
			problems.push(
				CliError::new(
					"lock.drift",
					format!("{path} has changed since it was locked"),
				)
				.arg("detail", format!("{path} has changed since it was locked")),
			);
		}
	}
	problems
}

/// Runs the preflight.
pub fn run(ctx: &Ctx, folder: &RemixFolder, opts: &Options) -> Report {
	let mut report = Report::default();
	let base = folder.base();
	report.target = folder
		.get("remix.target")
		.and_then(|item| item.as_str().map(str::to_string))
		.unwrap_or_else(|| "iso".to_string());
	let needs_kvm = opts.test_boot || report.target == "v86";

	// The folder.
	if folder.schema_drift(&Schema::embedded()) {
		report.items.push(Item::failed(
			"folder",
			CliError::new(
				"schema.drift",
				"the folder was written against another recipe schema",
			),
		));
	} else {
		report.items.push(Item::ready(
			"folder",
			"The folder is a remix and up to date",
		));
	}

	// The engine.
	let engine = match Engine::connect(ctx) {
		Ok(engine) => {
			report.items.push(Item::ready(
				"engine",
				format!("remix-engine {} was found", engine.version),
			));
			Some(engine)
		}
		Err(error) => {
			report.items.push(Item::failed("engine", error));
			None
		}
	};

	let kit = kit_state(ctx, folder);
	let kit_file = match &kit {
		KitState::Found(path) => Some(path.clone()),
		_ => None,
	};

	if opts.full {
		// The recipe and the lock agree.
		let lock_path = folder.root().join(layout::LOCK);
		let lock_text = std::fs::read_to_string(&lock_path).ok();
		match (&engine, &lock_text) {
			(None, _) => report.items.push(Item::skipped(
				"recipe_lock",
				"Skipped: the engine was not found",
			)),
			(_, None) => report.items.push(Item::failed(
				"recipe_lock",
				CliError::new("lock.drift", "remix.lock.json is missing")
					.arg("detail", "remix.lock.json is missing"),
			)),
			(Some(engine), Some(_)) => {
				let mut args = vec![OsString::from("lock")];
				args.extend(engine_dir_args(folder, kit_file.as_deref()));
				args.push(OsString::from("--check"));
				match engine.command(&ctx.work, &args, true).output() {
					Ok(output) if output.status.success() => report
						.items
						.push(Item::ready("recipe_lock", "Recipe and lock agree")),
					Ok(output) => {
						let said = String::from_utf8_lossy(&output.stderr).trim().to_string();
						let first = said
							.lines()
							.next()
							.unwrap_or("the lock differs")
							.to_string();
						report.items.push(Item::failed(
							"recipe_lock",
							CliError::new("lock.drift", first.clone())
								.arg("detail", first)
								.detail(said),
						));
					}
					Err(error) => report.items.push(Item::failed(
						"recipe_lock",
						CliError::new(
							"engine.failed",
							format!("python3 could not be run: {error}"),
						)
						.arg("detail", "python3 could not be run."),
					)),
				}
			}
		}

		// The files the lock names.
		match lock_text.as_deref().map(serde_json::from_str::<Value>) {
			Some(Ok(lock)) => {
				let problems = lock_problems(folder.root(), &lock);
				match problems.into_iter().next() {
					None => report.items.push(Item::ready(
						"files",
						"Every locked file is there and unchanged",
					)),
					Some(error) => report.items.push(Item::failed("files", error)),
				}
			}
			_ => report
				.items
				.push(Item::skipped("files", "Skipped: there is no lock to read")),
		}

		// The packaged sources.
		report
			.items
			.push(sources_item(ctx, folder, &kit, &mut report.downloads));
	}

	// The engine's own doctor.
	let mut engine_kvm: Option<bool> = None;
	match &engine {
		None => report
			.items
			.push(Item::skipped("doctor", "Skipped: the engine was not found")),
		Some(engine) => {
			let args = [OsString::from("doctor"), OsString::from("--json")];
			let parsed = engine
				.command(&ctx.work, &args, true)
				.output()
				.ok()
				.and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok());
			match parsed {
				None => report.items.push(Item::failed(
					"doctor",
					CliError::new("engine.failed", "the engine's doctor did not answer")
						.arg("detail", "The engine's doctor did not answer."),
				)),
				Some(document) => {
					engine_kvm = document.get("kvm").and_then(Value::as_bool);
					let bad = document
						.get("tools")
						.and_then(Value::as_array)
						.into_iter()
						.flatten()
						.find(|tool| !tool.get("ok").and_then(Value::as_bool).unwrap_or(false));
					match bad {
						None => report.items.push(Item::ready(
							"doctor",
							"The tools a build needs are installed",
						)),
						Some(tool) => {
							let name = tool.get("name").and_then(Value::as_str).unwrap_or("a tool");
							let found = tool.get("version").and_then(Value::as_str);
							let error = match found {
								Some(found) => CliError::new(
									"tool.version",
									format!("{name} is {found}, not the pinned version"),
								)
								.arg("tool", name)
								.arg("found", found)
								.arg("pinned", "the version engine.toml names"),
								None => CliError::new(
									"tool.missing",
									format!("{name} is not installed"),
								)
								.arg("tool", name)
								.arg("package", name),
							};
							report.items.push(Item::failed("doctor", error));
						}
					}
				}
			}
		}
	}

	// The base disc and kit.
	report.items.push(base_item(&base, &kit));

	// Free disk space.
	let floor = disk_floor();
	let extra: u64 = report
		.downloads
		.iter()
		.filter_map(|download| download.size)
		.sum();
	let needed = floor + extra;
	let free = free_bytes(&ctx.work);
	if free >= needed {
		report.items.push(Item::ready(
			"disk",
			format!("{} free on the work folder", gb(free)),
		));
	} else {
		report.items.push(Item::failed(
			"disk",
			CliError::new(
				"disk.space",
				format!(
					"the build needs {} free and there are {}",
					gb(needed),
					gb(free)
				),
			)
			.arg("needed", gb(needed))
			.arg("mount", ctx.work.display().to_string())
			.arg("free", gb(free)),
		));
	}

	// KVM.
	if needs_kvm {
		let present = engine_kvm.unwrap_or_else(kvm_present);
		if present {
			report
				.items
				.push(Item::ready("kvm", "KVM is available for the test boot"));
		} else {
			report.items.push(Item::failed(
				"kvm",
				CliError::new("kvm.absent", "this computer has no KVM"),
			));
		}
	} else {
		report
			.items
			.push(Item::skipped("kvm", "Not needed: there is no test boot"));
	}

	report.engine = engine;
	if opts.full {
		report.warnings = licence_warnings(folder, &kit_file);
	}
	report
}

fn base_item(base: &remix_model::BaseSpec, kit: &KitState) -> Item {
	if !base.iso_path.is_file() {
		return Item::failed(
			"base",
			CliError::new(
				"base.missing",
				format!("the base disc {} is not here", base.iso_path.display()),
			),
		);
	}
	match hash_file(&base.iso_path) {
		Ok((sum, _)) if sum.eq_ignore_ascii_case(&base.iso_sha256) => {}
		Ok(_) => {
			return Item::failed(
				"base",
				CliError::new(
					"base.mismatch",
					format!(
						"{} does not match the SHA-256 the recipe names",
						base.iso_path.display()
					),
				)
				.arg("file", base.iso_path.display().to_string()),
			);
		}
		Err(error) => return Item::failed("base", error.into()),
	}
	match kit {
		KitState::Missing(path) => Item::failed(
			"base",
			CliError::new(
				"kit.missing",
				format!("the kit {} is not here", path.display()),
			)
			.arg("path", path.display().to_string()),
		),
		KitState::Make(_) => Item::ready("base", "The base disc is there; its kit will be made"),
		KitState::Found(path) => match KitFiles::open(path)
			.and_then(|kit| kit.check_disc(&base.iso_sha256).map(|()| kit))
		{
			Ok(_) => Item::ready("base", "The base disc and its kit are there"),
			Err(error) => Item::failed("base", error.into()),
		},
	}
}

fn sources_item(
	ctx: &Ctx,
	folder: &RemixFolder,
	kit: &KitState,
	downloads: &mut Vec<Download>,
) -> Item {
	let recipe = facts::from_recipe(folder.recipe_text(), folder.root());
	let wanted = recipe.sources_include;
	if wanted.is_empty() {
		return Item::ready("sources", "No sources are packaged");
	}
	let catalogue = match kit {
		KitState::Found(path) => KitFiles::open(path)
			.map(|kit| sources::catalogue(&kit))
			.unwrap_or_default(),
		_ => {
			return Item::skipped("sources", "Skipped: the kit is not made yet");
		}
	};
	let mut unfetched = Vec::new();
	for id in &wanted {
		match catalogue.iter().find(|source| &source.id == id) {
			Some(source) if sources::fetched(&ctx.work, source) => {}
			Some(source) if source.sha256.is_some() && source.fetchable && !ctx.offline => {
				downloads.push(download_of(source));
				unfetched.push(source.name.clone());
			}
			Some(source) => unfetched.push(source.name.clone()),
			None => unfetched.push(id.clone()),
		}
	}
	if unfetched.is_empty() {
		return Item::ready(
			"sources",
			format!("{} packaged sources are fetched", wanted.len()),
		);
	}
	if !downloads.is_empty() && downloads.len() == unfetched.len() {
		return Item::ready(
			"sources",
			format!(
				"{} packaged sources still need downloading; run remix licences fetch",
				unfetched.len()
			),
		);
	}
	let name = unfetched.join(", ");
	Item::failed(
		"sources",
		CliError::new(
			"sources.unfetched",
			format!("{name} is ticked in Sources and not downloaded"),
		)
		.arg("name", name),
	)
}

fn download_of(source: &SourceEntry) -> Download {
	Download {
		id: source.id.clone(),
		what: source.name.clone(),
		url: source.url.clone(),
		host: source.url.as_deref().and_then(host_of),
		size: source.size,
	}
}

/// The warnings the recipe and the kit's inventory earn.
fn licence_warnings(folder: &RemixFolder, kit: &Option<PathBuf>) -> Vec<Finding> {
	let Some(kit) = kit.as_deref().and_then(|path| KitFiles::open(path).ok()) else {
		return Vec::new();
	};
	let Some(inventory) = kit
		.file("inventory.json")
		.and_then(|bytes| std::str::from_utf8(bytes).ok())
		.and_then(|text| Inventory::from_json(text).ok())
	else {
		return Vec::new();
	};
	let facts = facts::from_recipe(folder.recipe_text(), folder.root());
	remix_licence::warnings(&facts, &inventory)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_host_in_a_url() {
		assert_eq!(
			host_of("https://github.com/a/b.tar").as_deref(),
			Some("github.com")
		);
		assert_eq!(
			host_of("http://localhost:8080/x").as_deref(),
			Some("localhost")
		);
		assert_eq!(host_of("no url"), None);
	}

	#[test]
	fn sizes_are_shown_in_decimal_gigabytes() {
		assert_eq!(gb(9_000_000_000), "9.0 GB");
	}

	#[test]
	fn a_lock_names_files_that_may_be_gone_or_changed() {
		let dir = tempfile::tempdir().unwrap();
		std::fs::create_dir_all(dir.path().join("files")).unwrap();
		std::fs::write(dir.path().join("files/a"), "abc").unwrap();
		let good = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
		let lock = serde_json::json!({
			"files": [
				{"source": "files/a", "sha256": good},
				{"source": "files/b", "sha256": good},
				{"source": "../escape", "sha256": good}
			],
			"wallpapers": [{"source": "files/a", "sha256": "00", "original": "files/a", "original_sha256": good}]
		});
		let problems = lock_problems(dir.path(), &lock);
		let codes: Vec<&str> = problems.iter().map(|p| p.code.as_str()).collect();
		assert_eq!(codes, ["file.missing", "file.missing", "lock.drift"]);
		assert_eq!(problems[0].args["path"], "files/b");
	}

	#[test]
	fn the_exit_code_prefers_a_folder_problem_over_a_host_problem() {
		let mut report = Report::default();
		assert_eq!(report.exit(), 0);
		report.items.push(Item::failed(
			"disk",
			CliError::new("disk.space", "no space"),
		));
		assert_eq!(report.exit(), 3);
		report
			.items
			.push(Item::failed("files", CliError::new("file.missing", "gone")));
		assert_eq!(report.exit(), 1);
		assert_eq!(report.first_failure().unwrap().code, "file.missing");
	}
}
