// `NAME.payload.json` (`remix-payload/1`, INTERFACES.md): what the remix changed on the disc, what the installed system holds because of
// it, the registry values it writes, the first-logon actions and what the live environment gets. A function of the build's inputs: no clock.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/payload.py`.

use std::collections::BTreeMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::firstlogon;
use super::hiveinf;
use super::plan::{INSTALL_ROOT, Plan};
use crate::disc::inf::casefold;
use crate::recipe::trim_apply::Applied;

/// The manifest's schema.
pub const SCHEMA: &str = "remix-payload/1";

/// Each file's `(size, sha256)` by its path on the disc.
pub type Files = BTreeMap<String, (u64, String)>;

fn digest(data: &[u8]) -> String {
	hex::encode(Sha256::digest(data))
}

/// The disc's files against the base's: `added`, `changed` (with `base_sha256`) and `removed`, each sorted by path.
pub fn disc_changes(base: &Files, now: &Files) -> Value {
	let added: Vec<Value> = now
		.iter()
		.filter(|(path, _)| !base.contains_key(*path))
		.map(|(path, (size, sha))| json!({"path": path, "sha256": sha, "size": size}))
		.collect();
	let changed: Vec<Value> = now
		.iter()
		.filter_map(|(path, (size, sha))| {
			let (_, before) = base.get(path)?;
			(before != sha)
				.then(|| json!({"path": path, "sha256": sha, "size": size, "base_sha256": before}))
		})
		.collect();
	let removed: Vec<Value> = base
		.keys()
		.filter(|path| !now.contains_key(*path))
		.map(|path| json!({"path": path}))
		.collect();
	json!({"added": added, "changed": changed, "removed": removed})
}

/// `install.trim`: what the remix leaves off the installed system, for the checks that prove it is not there.
pub fn trim_record(applied: &Applied) -> Value {
	json!({
		"profile": applied.selection.profile,
		"groups": applied.selection.groups,
		"kept_addons": applied.selection.kept_addons,
		"removed": applied.removed,
		"absent": applied.absent,
		"replaced": applied
			.files_installed()
			.iter()
			.map(|(path, data)| json!({"path": path, "sha256": digest(data)}))
			.collect::<Vec<_>>(),
		"shortcuts_removed": applied
			.shortcuts_removed
			.iter()
			.map(|item| json!({"inf": item["inf"], "line": item["line"]}))
			.collect::<Vec<_>>(),
		"registry_removed": applied.registry_removed,
	})
}

/// What the manifest is made from.
pub struct Inputs<'a> {
	/// The kit's `kit.json`.
	pub kit_json: &'a Value,
	/// The kit's SHA-256.
	pub kit_sha256: &'a str,
	/// The remix's title.
	pub title: &'a str,
	/// The recipe's SHA-256.
	pub remix_sha256: &'a str,
	/// The lock file's SHA-256.
	pub lock_sha256: &'a str,
	/// The published plan.
	pub plan: &'a Plan,
	/// What only the test install CD's cabinet carries.
	pub testcd_only: &'a [String],
	/// The base disc's files.
	pub base_files: &'a Files,
	/// The remix disc's files.
	pub disc_files: &'a Files,
}

/// The payload manifest for the published disc. The plan's script is `None` when the remix needs no script; `testcd_only` is what only
/// the test install CD's cabinet carries.
pub fn manifest(inputs: &Inputs<'_>) -> Value {
	let plan = inputs.plan;
	let mut installed: Vec<&super::plan::Installed> = plan.installed.iter().collect();
	installed.sort_by_key(|item| casefold(&item.path));
	let files: Vec<Value> = installed
		.iter()
		.map(|item| {
			json!({
				"path": item.path,
				"sha256": digest(&item.data),
				"size": item.data.len(),
				"how": item.how,
				"component": item.component,
			})
		})
		.collect();
	let first_logon = if plan.script.is_some() {
		json!({
			"script": format!("{INSTALL_ROOT}/{}/{}", firstlogon::FOLDER, firstlogon::SCRIPT),
			"nonce_file": format!("{INSTALL_ROOT}/{}/{}", firstlogon::FOLDER, firstlogon::NONCE_FILE),
			"actions": plan
				.actions
				.iter()
				.map(|action| json!({"id": action.id, "what": action.what}))
				.collect::<Vec<_>>(),
		})
	} else {
		Value::Null
	};
	let mut live: Vec<&(String, Vec<u8>)> = plan.live_files.iter().collect();
	live.sort_by(|a, b| a.0.cmp(&b.0));
	let live_files: Vec<Value> = live
		.iter()
		.map(|(path, data)| json!({"path": path, "sha256": digest(data)}))
		.collect();
	let mut install = json!({
		"files": files,
		"registry": hiveinf::records(&plan.ops),
		"first_logon": first_logon,
		"theme": plan.theme_value,
		"testcd_only": inputs.testcd_only,
	});
	if let Some(applied) = &plan.trim {
		// Present only when the remix trims, so a remix that does not trim keeps the manifest it had (a reader takes a missing key as null).
		install["trim"] = trim_record(applied);
	}
	json!({
		"schema": SCHEMA,
		"base": {"kind": inputs.kit_json["kind"], "iso_sha256": inputs.kit_json["iso"]["sha256"], "kit_sha256": inputs.kit_sha256},
		"remix": {"title": inputs.title, "sha256": inputs.remix_sha256},
		"lock": {"sha256": inputs.lock_sha256},
		"disc": disc_changes(inputs.base_files, inputs.disc_files),
		"install": install,
		"live": {"files": live_files, "theme": plan.theme_value},
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn files(rows: &[(&str, u64, &str)]) -> Files {
		rows.iter()
			.map(|(path, size, sha)| (path.to_string(), (*size, sha.to_string())))
			.collect()
	}

	#[test]
	fn the_disc_changes_are_added_changed_and_removed_by_path() {
		let base = files(&[("a", 1, "x"), ("b", 2, "y"), ("c", 3, "z")]);
		let now = files(&[("a", 1, "x"), ("b", 5, "w"), ("d", 4, "v")]);
		let changes = disc_changes(&base, &now);
		assert_eq!(
			changes["added"],
			json!([{"path": "d", "sha256": "v", "size": 4}])
		);
		assert_eq!(
			changes["changed"],
			json!([{"path": "b", "sha256": "w", "size": 5, "base_sha256": "y"}])
		);
		assert_eq!(changes["removed"], json!([{"path": "c"}]));
	}
}
