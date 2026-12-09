// What the app reads back from `remix`: the `check` answer, `out/receipt.json`, `out/SHA256SUMS` and the payload manifest.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Plain data read from JSON (`docs/briefs/rust/README.md`, "The `--json` output" and the receipt). Nothing here is
//! written back; a field that is missing is an empty value, so a newer `remix` never breaks the screens.

use std::path::{Path, PathBuf};

use remix_events::ErrorEvent;
use serde_json::Value;

fn text(value: &Value, key: &str) -> String {
	value
		.get(key)
		.and_then(Value::as_str)
		.unwrap_or_default()
		.to_string()
}

/// One line of "Before building".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckItem {
	/// The item's id.
	pub id: String,
	/// `ready`, `failed` or `skipped`.
	pub state: String,
	/// What it says.
	pub text: String,
	/// The error code when it failed.
	pub code: Option<String>,
}

/// A download the check lists; D2 asks before it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
	/// What it is.
	pub what: String,
	/// Where from.
	pub host: String,
	/// Its size in bytes, when known.
	pub size: Option<u64>,
}

/// The answer of `remix --json check`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckReport {
	/// Whether a build can start.
	pub ready: bool,
	/// The items, in order.
	pub items: Vec<CheckItem>,
	/// How many licence warnings there are.
	pub warnings: usize,
	/// What a build would download.
	pub downloads: Vec<Download>,
	/// Minutes to build the disc.
	pub build_minutes: u64,
	/// Minutes to test-boot it.
	pub boot_minutes: u64,
}

impl CheckReport {
	/// Whether something failed that stops a build. The test boot's KVM item does not: a build can go ahead without it.
	pub fn blocked(&self) -> bool {
		self.items
			.iter()
			.any(|item| item.state == "failed" && item.id != "kvm")
	}

	/// Whether this computer cannot run the test boot.
	pub fn no_kvm(&self) -> bool {
		self.items
			.iter()
			.any(|item| item.id == "kvm" && item.state == "failed")
	}

	/// Whether the remix only needs preparing: what a build keeps beside the recipe is missing or out of date. Writing it
	/// again (`remix lock`) is what fixes it.
	pub fn needs_preparing(&self) -> bool {
		self.items.iter().any(|item| {
			item.id == "recipe_lock"
				&& item.state == "failed"
				&& item.code.as_deref() == Some("lock.drift")
		})
	}

	/// Reads a `check` result's `data`.
	pub fn from_data(data: &Value) -> CheckReport {
		let list = |key: &str| {
			data.get(key)
				.and_then(Value::as_array)
				.cloned()
				.unwrap_or_default()
		};
		CheckReport {
			ready: data.get("ready").and_then(Value::as_bool).unwrap_or(false),
			items: list("items")
				.iter()
				.map(|item| CheckItem {
					id: text(item, "id"),
					state: text(item, "state"),
					text: text(item, "text"),
					code: item.get("code").and_then(Value::as_str).map(str::to_string),
				})
				.collect(),
			warnings: list("warnings").len(),
			downloads: list("downloads")
				.iter()
				.map(|item| Download {
					what: text(item, "what"),
					host: text(item, "host"),
					size: item.get("size").and_then(Value::as_u64),
				})
				.collect(),
			build_minutes: data
				.pointer("/estimate/build_minutes")
				.and_then(Value::as_u64)
				.unwrap_or(0),
			boot_minutes: data
				.pointer("/estimate/boot_minutes")
				.and_then(Value::as_u64)
				.unwrap_or(0),
		}
	}
}

/// One stage of a finished build.
#[derive(Clone, Debug, PartialEq)]
pub struct ReceiptStage {
	/// The stage's id.
	pub id: String,
	/// The seconds it took.
	pub seconds: f64,
}

/// A file the receipt names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiptFile {
	/// The kind (`iso`, `screenshot`, …).
	pub kind: String,
	/// Its path below `out/`.
	pub path: String,
	/// Its size in bytes.
	pub size: u64,
	/// Its SHA-256, when known.
	pub sha256: Option<String>,
}

/// The files a build changed on the disc, from the payload manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
	/// Files added.
	pub added: Vec<String>,
	/// Files changed.
	pub changed: Vec<String>,
	/// Files removed.
	pub removed: Vec<String>,
}

/// `out/receipt.json`, and what lives beside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Receipt {
	/// The `out/` folder it was read from.
	pub out: PathBuf,
	/// The remix's title.
	pub title: String,
	/// `built`, `verified` or `failed`.
	pub outcome: String,
	/// The recipe's digest, to tell when the folder has changed since.
	pub recipe_sha256: String,
	/// The lock's digest.
	pub lock_sha256: String,
	/// The stages and their times.
	pub stages: Vec<ReceiptStage>,
	/// The files.
	pub artefacts: Vec<ReceiptFile>,
	/// How many licence warnings the build raised.
	pub warnings: usize,
	/// How many licence failures.
	pub failures: usize,
	/// How many sources were packaged.
	pub sources_packaged: usize,
	/// How many components the licence package lists.
	pub components: usize,
	/// The changes against the base.
	pub changes: Changes,
}

impl Receipt {
	/// The seconds a stage took last time, for "typically".
	pub fn typical(&self, id: &str) -> Option<f64> {
		self.stages
			.iter()
			.find(|stage| stage.id == id)
			.map(|stage| stage.seconds)
	}

	/// The disc: the first `iso` artefact.
	pub fn disc(&self) -> Option<&ReceiptFile> {
		self.artefacts.iter().find(|file| file.kind == "iso")
	}

	/// The test-boot pictures, in order.
	pub fn screenshots(&self) -> Vec<PathBuf> {
		self.artefacts
			.iter()
			.filter(|file| file.kind == "screenshot")
			.map(|file| self.out.join(&file.path))
			.collect()
	}

	/// Whether the test boot ran and passed.
	pub fn boot_passed(&self) -> bool {
		self.outcome == "verified"
	}

	/// Reads `<remix>/out/receipt.json`, `SHA256SUMS`, the payload manifest and the package's inventory, if they are there.
	pub fn read(remix: &Path) -> Option<Receipt> {
		let out = remix.join("out");
		let value: Value =
			serde_json::from_str(&std::fs::read_to_string(out.join("receipt.json")).ok()?).ok()?;
		let sums = std::fs::read_to_string(out.join("SHA256SUMS")).unwrap_or_default();
		let sum_of = |path: &str| {
			sums.lines().find_map(|line| {
				let (sum, name) = line.split_once("  ")?;
				(name == path).then(|| sum.to_string())
			})
		};
		let list = |pointer: &str| {
			value
				.pointer(pointer)
				.and_then(Value::as_array)
				.cloned()
				.unwrap_or_default()
		};
		let artefacts: Vec<ReceiptFile> = list("/artefacts")
			.iter()
			.map(|item| {
				let path = text(item, "path");
				ReceiptFile {
					kind: text(item, "kind_of"),
					size: item.get("size").and_then(Value::as_u64).unwrap_or(0),
					sha256: item
						.get("sha256")
						.and_then(Value::as_str)
						.map(str::to_string)
						.or_else(|| sum_of(&path)),
					path,
				}
			})
			.collect();
		let payload = artefacts
			.iter()
			.find(|file| file.kind == "payload")
			.map(|file| out.join(&file.path));
		let components = std::fs::read_to_string(out.join("licences").join("inventory.json"))
			.ok()
			.and_then(|text| serde_json::from_str::<Value>(&text).ok())
			.and_then(|inventory| {
				inventory
					.get("components")
					.and_then(Value::as_array)
					.map(Vec::len)
			})
			.unwrap_or(0);
		Some(Receipt {
			title: value
				.pointer("/remix/title")
				.and_then(Value::as_str)
				.unwrap_or_default()
				.to_string(),
			outcome: text(&value, "outcome"),
			recipe_sha256: text(&value, "recipe_sha256"),
			lock_sha256: text(&value, "lock_sha256"),
			stages: list("/stages")
				.iter()
				.map(|stage| ReceiptStage {
					id: text(stage, "id"),
					seconds: stage.get("seconds").and_then(Value::as_f64).unwrap_or(0.0),
				})
				.collect(),
			warnings: list("/licences/warnings").len(),
			failures: list("/licences/failures").len(),
			sources_packaged: list("/licences/sources_packaged").len(),
			components,
			changes: payload.map(|path| changes_in(&path)).unwrap_or_default(),
			artefacts,
			out,
		})
	}
}

/// The `disc` section of a payload manifest: the files added, changed and removed.
pub fn changes_in(manifest: &Path) -> Changes {
	let Some(value) = std::fs::read_to_string(manifest)
		.ok()
		.and_then(|text| serde_json::from_str::<Value>(&text).ok())
	else {
		return Changes::default();
	};
	let paths = |name: &str| -> Vec<String> {
		value
			.pointer(&format!("/disc/{name}"))
			.and_then(Value::as_array)
			.map(|items| {
				items
					.iter()
					.filter_map(|item| match item {
						Value::String(path) => Some(path.clone()),
						other => other
							.get("path")
							.and_then(Value::as_str)
							.map(str::to_string),
					})
					.collect()
			})
			.unwrap_or_default()
	};
	Changes {
		added: paths("added"),
		changed: paths("changed"),
		removed: paths("removed"),
	}
}

/// Whether the remix's recipe or lock was written after the receipt, so the last build no longer matches it.
pub fn changed_since(remix: &Path) -> bool {
	let modified = |path: PathBuf| {
		std::fs::metadata(path)
			.and_then(|meta| meta.modified())
			.ok()
	};
	let Some(built) = modified(remix.join("out").join("receipt.json")) else {
		return false;
	};
	["remix.toml", "remix.lock.json"]
		.iter()
		.filter_map(|name| modified(remix.join(name)))
		.any(|time| time > built)
}

/// A size for people: `455 MB` (decimal, as a download is quoted).
pub fn size_text(bytes: u64) -> String {
	const UNITS: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
	let mut value = bytes as f64;
	let mut unit = 0;
	while value >= 1000.0 && unit < UNITS.len() - 1 {
		value /= 1000.0;
		unit += 1;
	}
	if unit == 0 {
		format!("{bytes} bytes")
	} else if value >= 100.0 {
		format!("{value:.0} {}", UNITS[unit])
	} else {
		format!("{value:.1} {}", UNITS[unit])
	}
}

/// `m:ss` for a number of seconds.
pub fn clock(seconds: u64) -> String {
	format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The words of an `error` event from the error catalogue: its title, what to do, and whether the catalogue knew
/// the code. An event that does not carry every argument the advice names (the engine's own refusals carry only their
/// message) keeps the catalogue's title and says what happened in the event's own words, never a bare `{placeholder}`.
pub fn error_words(error: &ErrorEvent) -> (String, String, bool) {
	match remix_events::catalogue::lookup(&error.code) {
		Some(entry) => {
			let what = remix_events::catalogue::render(
				&entry.what_to_do,
				&crate::plain::plain_args(&error.code, error.args.clone()),
			);
			let unfilled = what.contains('{') && what.contains('}');
			let what = if unfilled && !error.message.is_empty() {
				error.message.clone()
			} else {
				what
			};
			(entry.title.clone(), what, true)
		}
		None => (error.code.clone(), error.message.clone(), false),
	}
}
