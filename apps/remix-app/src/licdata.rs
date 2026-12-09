// What S7 shows, read in-process from the recipe, the kit and the cache.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The licence manager's data (`docs/licences.md`). Components and files come from the recipe and the kit's
//! `inventory.json` (`remix-licence`'s types), the sources from the kit's `sources.json` and the cache's state
//! (`remix-sources`, read only), the warnings from `remix_licence::warnings`. Nothing is fetched here and nothing is
//! written: edits go through [`Session`](crate::session::Session) and downloads through `remix licences fetch`.

use std::path::{Path, PathBuf};

use remix_licence::inventory::{Inventory, Origin};
use remix_licence::{Check, Distribution, RecipeFacts, UserComponent, UserFile, warnings};
use remix_model::kit::KitFiles;
use remix_sources::{Cache, CacheState, Catalogue, SourceEntry, plan};

use crate::session::Session;

/// A row of the Components tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComponentRow {
	/// The id.
	pub id: String,
	/// The name.
	pub name: String,
	/// The licence, or `undeclared`.
	pub licence: String,
	/// Where it comes from: the origin's word, or `you`.
	pub from: String,
	/// Where its source is.
	pub source: String,
	/// Whether the packaged sources cover it.
	pub packaged: bool,
	/// Whether it is the person's own.
	pub yours: bool,
}

/// A row of the Your files tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileRow {
	/// Where it goes on the installed system, or the wallpaper's name.
	pub dest: String,
	/// The key `licences declare` takes for it.
	pub key: String,
	/// The component, if declared.
	pub component: Option<String>,
	/// The licence, if declared.
	pub licence: Option<String>,
	/// The source note.
	pub note: Option<String>,
}

/// Where a source stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceState {
	/// In the cache.
	Fetched,
	/// Partly downloaded.
	Partial,
	/// Not here.
	Missing,
	/// Not pinned: listed, never fetched.
	Unavailable,
	/// The remix folder: made at build time.
	MadeAtBuild,
}

/// A row of the Sources tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRow {
	/// The id.
	pub id: String,
	/// The name.
	pub name: String,
	/// The size, when measured.
	pub size: Option<u64>,
	/// The state.
	pub state: SourceState,
	/// Whether the recipe packages it.
	pub included: bool,
	/// The host it would come from.
	pub host: String,
}

/// A warning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WarningRow {
	/// `WARN-*`.
	pub code: String,
	/// What it is about, as the tool names it (a path in the package, a component id).
	pub subject: String,
	/// What it is about, as the page names it: the same name the Your files and Software tables use.
	pub name: String,
	/// The licence the warning names, for a licence the tool does not know.
	pub licence: String,
	/// The tool's own sentence.
	pub text: String,
}

/// How a check stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckState {
	/// The last build passed it.
	Passed,
	/// The last build failed it.
	Failed,
	/// No build has run it.
	NotRun,
}

/// Everything S7 shows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LicData {
	/// Whether a kit was found; without one the base's components and the sources are not known.
	pub kit: bool,
	/// The Components tab.
	pub components: Vec<ComponentRow>,
	/// The Your files tab.
	pub files: Vec<FileRow>,
	/// The Sources tab.
	pub sources: Vec<SourceRow>,
	/// What the included, fetchable sources weigh.
	pub total: u64,
	/// What is still to download for them.
	pub to_fetch: u64,
	/// Included sources whose size is not measured.
	pub unknown_sizes: usize,
	/// The warnings.
	pub warnings: Vec<WarningRow>,
	/// The checks from the last build.
	pub checks: Vec<(Check, CheckState)>,
}

fn host_of(url: &str) -> String {
	url.split("://")
		.nth(1)
		.unwrap_or(url)
		.split('/')
		.next()
		.unwrap_or_default()
		.to_string()
}

fn origin_word(origin: Origin) -> String {
	serde_json::to_value(origin)
		.ok()
		.and_then(|value| value.as_str().map(str::to_string))
		.unwrap_or_default()
}

fn get(entry: &std::collections::BTreeMap<String, String>, key: &str) -> Option<String> {
	entry.get(key).filter(|v| !v.is_empty()).cloned()
}

/// The kit the folder names, or the one `remix` made in the work folder for its disc.
pub fn kit_path(session: &Session, work: &Path) -> Option<PathBuf> {
	let base = session.folder().base();
	if let Some(kit) = base.kit_path
		&& kit.is_file()
	{
		return Some(kit);
	}
	let cached = work.join("kits").join(format!("{}.tar", base.iso_sha256));
	cached.is_file().then_some(cached)
}

/// The recipe's licence facts.
pub fn facts(session: &Session) -> RecipeFacts {
	let root = session.root();
	let components = session.entries("components");
	let mut user_files: Vec<UserFile> = session
		.entries("files")
		.iter()
		.filter_map(|file| {
			Some(UserFile {
				path: format!(
					"files/{}",
					remix_model::destination::relative(&get(file, "destination")?)
				),
				component: get(file, "component"),
				source: get(file, "source").map(|source| root.join(source)),
			})
		})
		.collect();
	user_files.extend(
		session
			.entries("wallpapers.extra")
			.iter()
			.filter_map(|wallpaper| {
				let name = get(wallpaper, "name")?;
				Some(UserFile {
					path: get(wallpaper, "source").unwrap_or_else(|| format!("wallpapers/{name}")),
					component: get(wallpaper, "component"),
					source: None,
				})
			}),
	);
	RecipeFacts {
		distribution: match session.string("remix.distribution").as_str() {
			"public" => Distribution::Public,
			"commercial" => Distribution::Commercial,
			_ => Distribution::Private,
		},
		contact: Some(session.string("remix.contact")).filter(|c| !c.is_empty()),
		sources_include: session.list("sources.include"),
		user_components: components
			.iter()
			.filter_map(|component| {
				Some(UserComponent {
					id: get(component, "id")?,
					licence: get(component, "licence"),
					source_note: get(component, "source_note"),
					licence_files: Vec::new(),
				})
			})
			.collect(),
		user_files,
	}
}

/// What a warning's subject is called on the pages: a file as it is installed, a wallpaper by its name, a component by its
/// name. The tool's own subjects are paths in its package (`files/Sam/readme.txt`) and ids, which no page shows.
fn subject_name(session: &Session, data: &LicData, subject: &str) -> String {
	if let Some(destination) = subject.strip_prefix("files/") {
		return format!("C:\\{}", destination.replace('/', "\\"));
	}
	let wallpaper = session
		.entries("wallpapers.extra")
		.into_iter()
		.find(|entry| {
			let name = entry.get("name");
			entry.get("source").map(String::as_str) == Some(subject)
				|| name.is_some_and(|name| subject == format!("wallpapers/{name}"))
		});
	if let Some(name) = wallpaper.and_then(|entry| entry.get("name").cloned()) {
		return name;
	}
	data.components
		.iter()
		.find(|component| component.id == subject)
		.map_or_else(|| subject.to_string(), |component| component.name.clone())
}

/// Reads everything S7 shows. `work` is the work folder (its `sources/` is the cache, its `kits/` the kit cache).
pub fn load(session: &Session, work: &Path) -> LicData {
	let mut data = LicData::default();
	let kit = kit_path(session, work).and_then(|path| KitFiles::open(&path).ok());
	data.kit = kit.is_some();
	let inventory = kit
		.as_ref()
		.and_then(|kit| kit.file("inventory.json"))
		.and_then(|bytes| Inventory::from_json(&String::from_utf8_lossy(bytes)).ok())
		.unwrap_or(Inventory {
			schema: 1,
			from: "none".to_string(),
			components: Vec::new(),
			files: Vec::new(),
			undeclared: Vec::new(),
		});
	let include = session.list("sources.include");
	let user_ids: Vec<String> = session
		.entries("components")
		.iter()
		.filter_map(|c| get(c, "id"))
		.collect();
	let catalogue = kit
		.as_ref()
		.and_then(|kit| kit.file("sources.json"))
		.and_then(|bytes| Catalogue::from_json(bytes).ok())
		.map(|catalogue| catalogue.with_remix_folder(user_ids));

	let mut packaged: Vec<String> = Vec::new();
	if let Some(catalogue) = &catalogue {
		for id in &include {
			if let Some(entry) = catalogue.find(id) {
				packaged.extend(entry.covers.iter().cloned());
			}
		}
	}
	let folder_packaged = include.iter().any(|id| id == "remix-folder");
	for component in inventory
		.components
		.iter()
		.filter(|c| c.origin != Origin::Remix)
	{
		data.components.push(ComponentRow {
			id: component.id.clone(),
			name: component.name.clone(),
			licence: component.licence.clone(),
			from: origin_word(component.origin),
			source: component.source.clone().unwrap_or_default(),
			packaged: packaged.contains(&component.id),
			yours: false,
		});
	}
	let components = session.entries("components");
	for component in &components {
		let Some(id) = get(component, "id") else {
			continue;
		};
		data.components.push(ComponentRow {
			name: get(component, "name").unwrap_or_else(|| id.clone()),
			licence: get(component, "licence").unwrap_or_else(|| "undeclared".to_string()),
			from: "you".to_string(),
			source: get(component, "source")
				.or_else(|| get(component, "source_note"))
				.unwrap_or_default(),
			packaged: folder_packaged,
			yours: true,
			id,
		});
	}
	let describe = |component: &Option<String>| {
		let found = component.as_ref().and_then(|id| {
			components
				.iter()
				.find(|entry| entry.get("id").map(String::as_str) == Some(id.as_str()))
		});
		(
			found.and_then(|c| get(c, "licence")),
			found.and_then(|c| get(c, "source_note").or_else(|| get(c, "source"))),
		)
	};
	for file in session.entries("files") {
		let Some(dest) = get(&file, "destination") else {
			continue;
		};
		let component = get(&file, "component");
		let (licence, note) = describe(&component);
		let dest = remix_model::destination::relative(&dest);
		data.files.push(FileRow {
			key: dest.clone(),
			dest: format!("C:\\{}", dest.replace('/', "\\")),
			component,
			licence,
			note,
		});
	}
	for wallpaper in session.entries("wallpapers.extra") {
		let Some(name) = get(&wallpaper, "name") else {
			continue;
		};
		let component = get(&wallpaper, "component");
		let (licence, note) = describe(&component);
		data.files.push(FileRow {
			key: name.clone(),
			dest: name,
			component,
			licence,
			note,
		});
	}

	if let Some(catalogue) = &catalogue {
		let cache = Cache::new(work);
		let included: Vec<&SourceEntry> = catalogue
			.sources
			.iter()
			.filter(|entry| include.contains(&entry.id))
			.collect();
		let sizes = plan(&included, &cache, u64::MAX / 4);
		data.total = sizes.total;
		data.to_fetch = sizes.to_fetch;
		data.unknown_sizes = sizes.unknown.len();
		for entry in &catalogue.sources {
			let state = if entry.is_remix_folder() {
				SourceState::MadeAtBuild
			} else {
				match cache.state(entry) {
					CacheState::Fetched => SourceState::Fetched,
					CacheState::Partial(_) => SourceState::Partial,
					CacheState::Missing => SourceState::Missing,
					CacheState::NotAvailable => SourceState::Unavailable,
				}
			};
			data.sources.push(SourceRow {
				id: entry.id.clone(),
				name: if entry.name.is_empty() {
					entry.id.clone()
				} else {
					entry.name.clone()
				},
				size: entry.size,
				state,
				included: include.contains(&entry.id),
				host: entry.url.as_deref().map(host_of).unwrap_or_default(),
			});
		}
	}

	let facts = facts(session);
	let found: Vec<WarningRow> = warnings(&facts, &inventory)
		.into_iter()
		.map(|finding| {
			let name = subject_name(session, &data, &finding.subject);
			let licence = data
				.components
				.iter()
				.find(|component| component.id == finding.subject)
				.map(|component| component.licence.clone())
				.unwrap_or_default();
			WarningRow {
				code: finding.code.to_string(),
				subject: finding.subject,
				name,
				licence,
				text: finding.text,
			}
		})
		.collect();
	data.warnings = found;

	let receipt = crate::report::Receipt::read(session.root());
	data.checks = Check::ALL
		.iter()
		.map(|check| {
			let state = match &receipt {
				None => CheckState::NotRun,
				Some(_) if *check == Check::Match && !receipt_has_match(session.root()) => {
					CheckState::NotRun
				}
				Some(_) if receipt_failed(session.root(), check.code()) => CheckState::Failed,
				Some(_) => CheckState::Passed,
			};
			(*check, state)
		})
		.collect();
	data
}

fn receipt_json(remix: &Path) -> Option<serde_json::Value> {
	serde_json::from_str(&std::fs::read_to_string(remix.join("out/receipt.json")).ok()?).ok()
}

fn receipt_failed(remix: &Path, code: &str) -> bool {
	receipt_json(remix)
		.and_then(|value| value.pointer("/licences/failures").cloned())
		.and_then(|list| list.as_array().cloned())
		.is_some_and(|list| {
			list.iter()
				.any(|item| item.get("code").and_then(|c| c.as_str()) == Some(code))
		})
}

/// Whether the build compared the disc's notices (a test boot's read-back does; a build alone only has the package).
fn receipt_has_match(remix: &Path) -> bool {
	receipt_json(remix)
		.is_some_and(|value| value.get("outcome").and_then(|o| o.as_str()) != Some("failed"))
}
