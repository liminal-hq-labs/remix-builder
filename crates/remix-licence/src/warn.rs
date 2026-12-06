// The warnings: the user's own choices, shown and never blocking.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `WARN-UNDECLARED`, `WARN-NO-SOURCE`, `WARN-CONTACT`, `WARN-NONCOMMERCIAL`,
//! `WARN-LICENCE-UNKNOWN` and `WARN-MICROSOFT` (`docs/licences.md` "Warnings").

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};

use crate::facts::{Distribution, RecipeFacts};
use crate::inventory::Inventory;
use crate::licence;
use crate::pe;
use crate::{Finding, Warning};

/// A PE larger than this is not read for its version resource; its name is still checked.
const PE_READ_LIMIT: u64 = 64 * 1024 * 1024;

/// One user component, from the recipe or from the inventory.
struct UserView {
	id: String,
	licence: Option<String>,
	source_note: Option<String>,
	has_text: bool,
}

fn non_blank(text: &Option<String>) -> Option<String> {
	text.as_deref()
		.map(str::trim)
		.filter(|text| !text.is_empty())
		.map(str::to_string)
}

fn declared(licence: Option<String>) -> Option<String> {
	licence.filter(|licence| !licence.eq_ignore_ascii_case("undeclared"))
}

/// The user's components: the recipe's, then any in the inventory that the recipe does not name.
fn user_views(facts: &RecipeFacts, inventory: &Inventory) -> Vec<UserView> {
	let mut views: Vec<UserView> = facts
		.user_components
		.iter()
		.map(|component| UserView {
			id: component.id.clone(),
			licence: declared(non_blank(&component.licence)),
			source_note: non_blank(&component.source_note),
			has_text: !component.licence_files.is_empty(),
		})
		.collect();
	for component in inventory
		.components
		.iter()
		.filter(|component| component.is_user())
	{
		if views.iter().any(|view| view.id == component.id) {
			continue;
		}
		let licence = if component.declared {
			declared(non_blank(&Some(component.licence.clone())))
		} else {
			None
		};
		views.push(UserView {
			id: component.id.clone(),
			licence,
			source_note: non_blank(&component.source),
			has_text: !component.licence_texts.is_empty(),
		});
	}
	views
}

fn microsoft_names() -> &'static GlobSet {
	static NAMES: OnceLock<GlobSet> = OnceLock::new();
	NAMES.get_or_init(|| {
		let mut builder = GlobSetBuilder::new();
		for line in include_str!("../microsoft-names.txt").lines() {
			let line = line.trim();
			if line.is_empty() || line.starts_with('#') {
				continue;
			}
			let glob = GlobBuilder::new(line)
				.case_insensitive(true)
				.build()
				.or_else(|_| Glob::new(line))
				.expect("microsoft-names.txt holds valid patterns (a test reads it)");
			builder.add(glob);
		}
		builder.build().expect("microsoft-names.txt builds")
	})
}

/// Whether a file name is on the list of Microsoft redistributables.
pub fn is_microsoft_name(path: &str) -> bool {
	let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
	microsoft_names().is_match(name.to_ascii_lowercase())
}

fn pe_names_microsoft(path: &Path) -> bool {
	let Ok(meta) = fs::metadata(path) else {
		return false;
	};
	if !meta.is_file() || meta.len() > PE_READ_LIMIT {
		return false;
	}
	fs::read(path).is_ok_and(|bytes| pe::is_microsoft(&bytes))
}

fn finding(warning: Warning, subject: impl Into<String>, text: impl Into<String>) -> Finding {
	Finding {
		code: warning.code(),
		subject: subject.into(),
		text: text.into(),
	}
}

/// Every warning the recipe's facts and the inventory earn. Never blocks a build.
pub fn warnings(facts: &RecipeFacts, inventory: &Inventory) -> Vec<Finding> {
	let views = user_views(facts, inventory);
	let mut out = Vec::new();

	// WARN-UNDECLARED: a file with no component, or a component with no licence.
	let mut undeclared: BTreeSet<String> = BTreeSet::new();
	for file in &facts.user_files {
		let licence = file
			.component
			.as_deref()
			.and_then(|id| views.iter().find(|view| view.id == id))
			.and_then(|view| view.licence.as_ref());
		if licence.is_none() {
			undeclared.insert(file.path.clone());
		}
	}
	undeclared.extend(inventory.undeclared.iter().cloned());
	for path in undeclared {
		out.push(finding(
			Warning::Undeclared,
			path,
			"This file has no licence declared. It is listed as \"Your files (licence not declared)\".",
		));
	}

	for view in &views {
		let reading = view.licence.as_deref().map(licence::read);
		// WARN-NO-SOURCE
		if reading.as_ref().is_some_and(|reading| reading.copyleft) && view.source_note.is_none() {
			out.push(finding(
				Warning::NoSource,
				&view.id,
				"This component is under a copyleft licence and has no source note. Say where its source is.",
			));
		}
		// WARN-NONCOMMERCIAL
		if facts.distribution == Distribution::Commercial
			&& reading
				.as_ref()
				.is_some_and(|reading| reading.non_commercial)
		{
			out.push(finding(
				Warning::NonCommercial,
				&view.id,
				"This component carries a non-commercial licence and the remix is marked commercial.",
			));
		}
		// WARN-LICENCE-UNKNOWN
		if let (Some(text), Some(reading)) = (view.licence.as_deref(), reading.as_ref()) {
			let unknown_id = reading.spdx && !reading.all_known;
			let missing_text = !reading.refs.is_empty() && !view.has_text;
			if !reading.spdx || unknown_id || missing_text {
				let why = if missing_text {
					"a LicenseRef with no licence text supplied"
				} else if reading.spdx {
					"an identifier the tool has no text for"
				} else {
					"not an SPDX expression"
				};
				out.push(finding(
					Warning::LicenceUnknown,
					&view.id,
					format!(
						"The licence \"{text}\" is {why}, so the tool cannot add its text. Supply the text file."
					),
				));
			}
		}
	}

	// WARN-CONTACT
	if facts.distribution == Distribution::Public && non_blank(&facts.contact).is_none() {
		out.push(finding(
			Warning::Contact,
			"remix.contact",
			"The remix is public and has no contact, so SOURCE.txt carries only the Labs' offer as received.",
		));
	}

	// WARN-MICROSOFT
	for file in &facts.user_files {
		let by_name = is_microsoft_name(&file.path);
		let by_resource = file.source.as_deref().is_some_and(pe_names_microsoft);
		if by_name || by_resource {
			out.push(finding(
				Warning::Microsoft,
				&file.path,
				if by_resource {
					"This file's version resource names Microsoft as its company."
				} else {
					"This file's name is on the list of Microsoft redistributables."
				},
			));
		}
	}

	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_name_list_loads_and_matches_the_briefed_names() {
		for name in [
			"files/Sunset/MSVCR120.DLL",
			"msvcp140.dll",
			"C:\\ReactOS\\system32\\mfc42.dll",
			"d3dx9_43.dll",
			"xinput1_3.dll",
			"msvbvm60.dll",
			"comctl32.ocx",
			"vcruntime140_1.dll",
		] {
			assert!(is_microsoft_name(name), "{name}");
		}
		assert!(!is_microsoft_name("files/Sunset/TOOL.EXE"));
		assert!(!is_microsoft_name("files/msvcr120.dll.txt"));
	}
}
