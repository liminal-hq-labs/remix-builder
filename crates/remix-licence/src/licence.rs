// What a licence string means to the checker: known, copyleft, non-commercial, or free text.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Licence expressions, parsed with the `spdx` crate in lax mode, and the table of identifiers the
//! tool has texts for (`known-licences.toml`, RMX-12).

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;
use spdx::{Expression, LicenseItem, ParseMode};

#[derive(Deserialize)]
struct KnownFile {
	licence: Vec<KnownEntry>,
}

#[derive(Deserialize)]
struct KnownEntry {
	id: String,
	copyleft: bool,
}

fn known() -> &'static HashMap<String, bool> {
	static KNOWN: OnceLock<HashMap<String, bool>> = OnceLock::new();
	KNOWN.get_or_init(|| {
		let file: KnownFile = toml::from_str(include_str!("../known-licences.toml"))
			.expect("known-licences.toml is valid (a test reads it)");
		file.licence
			.into_iter()
			.map(|entry| (entry.id, entry.copyleft))
			.collect()
	})
}

/// The SPDX identifiers the tool has texts for.
pub fn known_ids() -> Vec<&'static str> {
	let mut ids: Vec<&'static str> = known().keys().map(String::as_str).collect();
	ids.sort_unstable();
	ids
}

/// How the checker reads a licence string.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
	/// It parsed as an SPDX expression.
	pub spdx: bool,
	/// Every identifier in it is one the tool has a text for.
	pub all_known: bool,
	/// Some identifier in it is copyleft.
	pub copyleft: bool,
	/// Some part of it is a non-commercial licence.
	pub non_commercial: bool,
	/// The `LicenseRef-` names in it.
	pub refs: Vec<String>,
	/// The identifiers it names, as written in the SPDX list.
	pub ids: Vec<String>,
}

fn family_copyleft(id: &str) -> bool {
	[
		"GPL-",
		"LGPL-",
		"AGPL-",
		"MPL-",
		"CC-BY-SA-",
		"EUPL-",
		"EPL-",
		"CPL-",
		"OSL-",
		"CDDL-",
	]
	.iter()
	.any(|prefix| id.starts_with(prefix))
}

fn looks_non_commercial(text: &str) -> bool {
	let lower = text.to_ascii_lowercase();
	lower.contains("non-commercial")
		|| lower.contains("noncommercial")
		|| lower.contains("-nc-")
		|| lower.ends_with("-nc")
}

/// Reads a licence string.
pub fn read(licence: &str) -> Reading {
	let text = licence.trim();
	let mut reading = Reading {
		non_commercial: looks_non_commercial(text),
		..Reading::default()
	};
	let Ok(expression) = Expression::parse_mode(text, ParseMode::LAX) else {
		return reading;
	};
	reading.spdx = true;
	reading.all_known = true;
	for requirement in expression.requirements() {
		match &requirement.req.license {
			LicenseItem::Spdx { id, .. } => {
				let name = id.name;
				reading.ids.push(name.to_string());
				match known().get(name) {
					Some(copyleft) => reading.copyleft |= *copyleft,
					None => {
						reading.all_known = false;
						reading.copyleft |= family_copyleft(name);
					}
				}
			}
			LicenseItem::Other(other) => {
				reading.refs.push(other.lic_ref.clone());
			}
		}
	}
	reading
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_known_table_lists_the_briefed_identifiers() {
		let ids = known_ids();
		for id in [
			"GPL-2.0",
			"GPL-2.0-or-later",
			"GPL-3.0",
			"LGPL-2.1",
			"LGPL-2.1-or-later",
			"LGPL-3.0",
			"MIT",
			"Apache-2.0",
			"BSD-2-Clause",
			"BSD-3-Clause",
			"ISC",
			"Zlib",
			"MPL-2.0",
			"OFL-1.1",
			"CC0-1.0",
			"CC-BY-4.0",
			"CC-BY-SA-4.0",
		] {
			assert!(ids.contains(&id), "{id}");
		}
		assert_eq!(ids.len(), 17);
		// Every one is a real SPDX identifier, so a typo in the table is caught.
		for id in ids {
			assert!(spdx::license_id(id).is_some(), "{id}");
		}
	}

	#[test]
	fn expressions_parse_in_lax_mode() {
		let with = read("GPL-2.0-or-later WITH Classpath-exception-2.0");
		assert!(with.spdx && with.all_known && with.copyleft);
		let either = read("Apache-2.0 OR MIT");
		assert!(either.spdx && either.all_known && !either.copyleft);
		assert_eq!(either.ids, ["Apache-2.0", "MIT"]);
		let plus = read("GPL-2.0+");
		assert!(plus.spdx && plus.copyleft);
	}

	#[test]
	fn license_refs_are_named_and_free_text_is_not_spdx() {
		let reference = read("LicenseRef-Sunset");
		assert!(reference.spdx);
		assert_eq!(reference.refs, ["Sunset"]);
		let mixed = read("MIT AND LicenseRef-Sunset");
		assert_eq!(mixed.refs, ["Sunset"]);
		assert!(mixed.all_known);
		let free = read("Free for all, see the LICENSE file");
		assert!(!free.spdx);
	}

	#[test]
	fn unknown_identifiers_and_non_commercial_are_seen() {
		let unknown = read("AGPL-3.0-only");
		assert!(unknown.spdx && !unknown.all_known && unknown.copyleft);
		let nc = read("CC-BY-NC-4.0");
		assert!(nc.non_commercial && !nc.all_known);
		assert!(read("Non-commercial use only").non_commercial);
		assert!(!read("CC-BY-4.0").non_commercial);
	}
}
