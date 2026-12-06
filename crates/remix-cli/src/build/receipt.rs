// out/receipt.json: what was built, from what, by which tools, and how it went.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The receipt (`docs/briefs/rust/README.md` "The `--json` output"). Typed, so its keys keep the
//! order they are documented in; `remix verify` reads it back and changes its outcome.

use std::path::Path;

use remix_events::ArtefactKind;
use remix_model::{ModelError, hash_file};
use serde::{Deserialize, Serialize};

use super::relay::{Artefact, StageTime};
use crate::error::CliError;

/// `receipt.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Receipt {
	/// The protocol version, 1.
	pub v: u32,
	/// The remix.
	pub remix: RemixInfo,
	/// `built`, `verified` or `failed`.
	pub outcome: String,
	/// When the build started, UTC.
	pub started: String,
	/// When it finished, UTC.
	pub finished: String,
	/// The tools that made it.
	pub tools: Tools,
	/// The SHA-256 of the resolved recipe (the lock's, else the file's).
	pub recipe_sha256: String,
	/// The SHA-256 of `remix.lock.json`.
	pub lock_sha256: Option<String>,
	/// The base.
	pub base: BaseInfo,
	/// `iso` or `v86`.
	pub target: String,
	/// The stages, with their times.
	pub stages: Vec<StageEntry>,
	/// The files of the build.
	pub artefacts: Vec<ArtefactEntry>,
	/// The licence package's findings.
	pub licences: LicenceInfo,
	/// The computer it was built on.
	pub host: HostInfo,
}

/// The remix's identity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RemixInfo {
	/// `remix.title`.
	pub title: String,
	/// `remix.version`.
	pub version: String,
	/// The remix folder.
	pub folder: String,
}

/// The tools.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tools {
	/// This binary's version.
	pub remix: String,
	/// The engine.
	pub engine: EngineInfo,
}

/// The engine that ran.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EngineInfo {
	/// `remix-engine`.
	pub name: String,
	/// Its version.
	pub version: String,
	/// Its commit.
	pub commit: Option<String>,
}

/// The base disc and kit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BaseInfo {
	/// `afterglow-fork`.
	pub kind: String,
	/// The disc's SHA-256.
	pub iso_sha256: String,
	/// The kit's SHA-256.
	pub kit_sha256: String,
	/// The fork's commit, when the kit knows it.
	pub fork_commit: Option<String>,
}

/// A stage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageEntry {
	/// Its id.
	pub id: String,
	/// Its title.
	pub title: String,
	/// Its duration in seconds.
	pub seconds: f64,
}

/// A file or folder the build made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtefactEntry {
	/// What it is.
	pub kind_of: ArtefactKind,
	/// Where, relative to `out/`.
	pub path: String,
	/// Its SHA-256 (a folder's: that of its `SHA256SUMS` or `manifest.json`, else none).
	pub sha256: Option<String>,
	/// Its size in bytes (a folder's: all it holds).
	pub size: u64,
}

/// The licence package's findings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LicenceInfo {
	/// The `LIC-*` failures (a promoted build has none).
	pub failures: Vec<Finding>,
	/// The `WARN-*` warnings.
	pub warnings: Vec<Finding>,
	/// The sources packaged.
	pub sources_packaged: Vec<String>,
}

/// A finding, by code and subject.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
	/// The code.
	pub code: String,
	/// What it is about.
	pub subject: String,
}

/// The host.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostInfo {
	/// `linux`.
	pub os: String,
	/// `x86_64`.
	pub arch: String,
	/// Whether `/dev/kvm` is there.
	pub kvm: bool,
}

impl Receipt {
	/// Reads `path`.
	pub fn read(path: &Path) -> Result<Receipt, CliError> {
		let text = std::fs::read_to_string(path).map_err(|error| ModelError::io(path, error))?;
		serde_json::from_str(&text).map_err(|error| {
			CliError::new(
				"build.none",
				format!("{} is not a receipt: {error}", path.display()),
			)
			.arg("path", path.display().to_string())
		})
	}

	/// Writes `path` (replacing it whole) and returns its SHA-256.
	pub fn write(&self, path: &Path) -> Result<String, CliError> {
		let text = serde_json::to_string_pretty(self).expect("a receipt serializes") + "\n";
		let temp = path.with_extension("json.tmp");
		std::fs::write(&temp, &text).map_err(|error| ModelError::io(&temp, error))?;
		std::fs::rename(&temp, path).map_err(|error| ModelError::io(path, error))?;
		Ok(super::sha256_hex(text.as_bytes()))
	}
}

/// The stages as the receipt lists them.
pub fn stage_entries(stages: &[StageTime]) -> Vec<StageEntry> {
	stages
		.iter()
		.map(|stage| StageEntry {
			id: stage.id.clone(),
			title: stage.title.clone(),
			seconds: stage.seconds,
		})
		.collect()
}

fn folder_size(dir: &Path) -> u64 {
	let mut total = 0;
	if let Ok(entries) = std::fs::read_dir(dir) {
		for entry in entries.flatten() {
			match entry.metadata() {
				Ok(meta) if meta.is_dir() => total += folder_size(&entry.path()),
				Ok(meta) => total += meta.len(),
				Err(_) => {}
			}
		}
	}
	total
}

/// The artefacts that are still in `root`, once each, with their sums and sizes.
pub fn artefact_entries(root: &Path, artefacts: &[Artefact]) -> Vec<ArtefactEntry> {
	let mut seen = std::collections::BTreeSet::new();
	let mut out = Vec::new();
	for artefact in artefacts {
		if !seen.insert(artefact.path.clone()) {
			continue;
		}
		let path = root.join(&artefact.path);
		if path.is_dir() {
			let sums = ["SHA256SUMS", "manifest.json"]
				.iter()
				.map(|name| path.join(name))
				.find(|candidate| candidate.is_file());
			out.push(ArtefactEntry {
				kind_of: artefact.kind,
				path: artefact.path.clone(),
				sha256: sums
					.and_then(|file| hash_file(&file).ok())
					.map(|(sum, _)| sum),
				size: folder_size(&path),
			});
		} else if let Ok((sum, size)) = hash_file(&path) {
			out.push(ArtefactEntry {
				kind_of: artefact.kind,
				path: artefact.path.clone(),
				sha256: Some(sum),
				size,
			});
		}
	}
	out
}

/// Whether `/dev/kvm` can be opened.
pub fn kvm_present() -> bool {
	std::fs::OpenOptions::new()
		.read(true)
		.write(true)
		.open("/dev/kvm")
		.is_ok()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sample() -> Receipt {
		Receipt {
			v: 1,
			remix: RemixInfo {
				title: "Sunset".into(),
				version: "1".into(),
				folder: "/r".into(),
			},
			outcome: "built".into(),
			started: "2026-12-05T14:00:00Z".into(),
			finished: "2026-12-05T14:03:31Z".into(),
			tools: Tools {
				remix: "0.1.0".into(),
				engine: EngineInfo {
					name: "remix-engine".into(),
					version: "0.1.0".into(),
					commit: Some("abc".into()),
				},
			},
			recipe_sha256: "r".into(),
			lock_sha256: None,
			base: BaseInfo {
				kind: "afterglow-fork".into(),
				iso_sha256: "i".into(),
				kit_sha256: "k".into(),
				fork_commit: None,
			},
			target: "iso".into(),
			stages: vec![StageEntry {
				id: "preflight".into(),
				title: "Check".into(),
				seconds: 2.1,
			}],
			artefacts: vec![],
			licences: LicenceInfo {
				failures: vec![],
				warnings: vec![],
				sources_packaged: vec![],
			},
			host: HostInfo {
				os: "linux".into(),
				arch: "x86_64".into(),
				kvm: false,
			},
		}
	}

	#[test]
	fn a_receipt_keeps_its_documented_order_and_reads_back() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("receipt.json");
		let receipt = sample();
		receipt.write(&path).unwrap();
		let text = std::fs::read_to_string(&path).unwrap();
		assert!(text.starts_with("{\n  \"v\": 1,\n  \"remix\": {"));
		assert!(text.find("\"outcome\"").unwrap() < text.find("\"started\"").unwrap());
		assert_eq!(Receipt::read(&path).unwrap(), receipt);
	}

	#[test]
	fn artefacts_that_are_gone_are_left_out_and_each_path_counts_once() {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(dir.path().join("a.iso"), "abc").unwrap();
		let a = Artefact {
			kind: ArtefactKind::Iso,
			path: "a.iso".into(),
		};
		let gone = Artefact {
			kind: ArtefactKind::Iso,
			path: "gone.iso".into(),
		};
		let entries = artefact_entries(dir.path(), &[a.clone(), a, gone]);
		assert_eq!(entries.len(), 1);
		assert_eq!(entries[0].size, 3);
	}
}
