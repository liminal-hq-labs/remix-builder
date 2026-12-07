// The trim data: the groups of files a remix can leave off the installed system and the lines of the disc's INFs that go with each.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The trim data, read from `engine/src/remix_engine/data/trim/afterglow-fork.toml` with `include_str!` (the file moves in WP-RMX-R9) and
//! checked on load, so a bad data file stops the build with `trim.unknown` before anything is written. The types, the checks, the
//! `data_sha256` (the SHA-256 of the file's bytes) and the `fnmatch` rules are in `schema::trimdata`, which the schema and the recipe need
//! first; this module is the trim data's own front: the engine's copy, the loader for a file of a test, and the tests of `trim/data.py`.

use std::path::Path;

use crate::core::errors::EngineError;

pub use super::schema::trimdata::{
	Data, Entry, Folder, Group, LICENCE_FILES, NAME, Profile, Shortcut, fnmatchcase, parse,
};

/// The engine's trim data, checked once.
pub fn load() -> &'static Data {
	&super::schema::schema().trim
}

/// The trim data in the file at `path` (for tests).
pub fn load_file(path: &Path) -> Result<Data, EngineError> {
	let bytes = std::fs::read(path).map_err(|error| {
		EngineError::new(
			"trim.unknown",
			format!("the trim data {NAME}: cannot be read: {error}"),
		)
		.with_subject(NAME)
	})?;
	parse(&bytes)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn good() -> String {
		let path = Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../engine/tests/fixtures/trim/good.toml");
		std::fs::read_to_string(path).unwrap()
	}

	fn counts(data: &Data) -> Vec<(String, usize)> {
		data.groups
			.iter()
			.map(|group| (group.id.clone(), group.files.len()))
			.collect()
	}

	#[test]
	fn the_engines_data_loads_and_is_stamped_with_its_disc() {
		let data = load();
		assert_eq!(data.base_kind, "afterglow-fork");
		assert!(
			data.measured_on.len() == 64 && data.measured_on.chars().all(|c| c.is_ascii_hexdigit())
		);
		assert_eq!(data.sha256.len(), 64);
		let profiles: Vec<&str> = data.profiles.iter().map(|p| p.id.as_str()).collect();
		assert_eq!(profiles, ["compact"]);
		assert_eq!(
			data.profile("compact").unwrap().groups,
			[
				"gecko",
				"droid",
				"games",
				"directx-helpers",
				"fonts-extra",
				"wallpapers-stepped",
				"styles-other"
			]
		);
		let mut all: Vec<&str> = data.groups.iter().map(|g| g.id.as_str()).collect();
		all.retain(|id| *id != "porchlight");
		all.sort_unstable();
		assert_eq!(data.user_groups(), all);
	}

	#[test]
	fn the_groups_have_the_files_the_brief_names() {
		let data = load();
		let expected = [
			("gecko", 1),
			("winevdm", 1),
			("droid", 2),
			("games", 4),
			("directx-helpers", 20),
			("fonts-extra", 25),
			("wallpapers-stepped", 10),
			("styles-other", 4),
			("charmap", 2),
			("accessories", 12),
			("net-tools", 7),
			("fs-extra", 6),
			("porchlight", 15),
		];
		let expected: Vec<(String, usize)> = expected
			.iter()
			.map(|(id, count)| (id.to_string(), *count))
			.collect();
		assert_eq!(counts(data), expected);
		let addons: Vec<&str> = data
			.groups
			.iter()
			.filter(|g| g.addon)
			.map(|g| g.id.as_str())
			.collect();
		assert_eq!(addons, ["gecko", "winevdm"]);
		assert_eq!(
			data.group("gecko").unwrap().absent_after_install,
			["ReactOS/system32/gecko", "ReactOS/Installer"]
		);
		assert_eq!(
			data.group("winevdm").unwrap().absent_after_install,
			["Program Files/otvdm"]
		);
	}

	#[test]
	fn no_group_reaches_a_protected_file_and_none_shares_a_file() {
		let data = load();
		let mut seen = std::collections::BTreeSet::new();
		for group in &data.groups {
			for entry in &group.files {
				assert!(!data.is_protected(&entry.name), "{}", entry.name);
				assert!(
					seen.insert(entry.key()),
					"{} is in two groups",
					entry.text()
				);
			}
		}
	}

	#[test]
	fn btrfs_sys_and_licence_texts_are_never_a_group_file() {
		let names: Vec<String> = load()
			.groups
			.iter()
			.flat_map(|g| g.files.iter().map(|e| e.name.to_lowercase()))
			.collect();
		for name in ["btrfs.sys", "copying", "readme-afterglow.txt"] {
			assert!(!names.iter().any(|found| found == name), "{name}");
		}
	}

	#[test]
	fn protected_names() {
		let data = load();
		for (name, expected) in [
			("COPYING", true),
			("copying.lib", true),
			("README-AFTERGLOW.txt", true),
			("iexplore.exe", true),
			("aglui.ttf", true),
			("AGLUIB.ttf", true),
			("tahomabd.ttf", true),
			("shortcuts.inf", true),
			("georgia.ttf", false),
			("sol.exe", false),
			("NOTICE_for_Droid_Font.txt", false),
		] {
			assert_eq!(data.is_protected(name), expected, "{name}");
		}
	}

	#[test]
	fn a_good_fixture_parses_and_its_hash_follows_its_bytes() {
		let text = good();
		let data = parse(text.as_bytes()).unwrap();
		assert_eq!(data.group("games").unwrap().files[0].text(), "sol.exe=2");
		let more = format!("{text}\n# more\n");
		assert_ne!(parse(more.as_bytes()).unwrap().sha256, data.sha256);
	}

	#[test]
	fn a_bad_file_is_refused() {
		let cases: [(&str, &str, &str); 13] = [
			("id = \"games\"\n", "id = \"Games\"\n", "trim.unknown"),
			(
				"files = [\"sol.exe=2\", \"cards.dll=2\"]",
				"files = [\"sol.exe=2\", \"sol.exe=2\"]",
				"trim.unknown",
			),
			(
				"files = [\"sol.exe=2\", \"cards.dll=2\"]",
				"files = [\"sol.exe\", \"cards.dll=2\"]",
				"trim.unknown",
			),
			(
				"files = [\"sol.exe=2\", \"cards.dll=2\"]",
				"files = []",
				"trim.unknown",
			),
			(
				"files = [\"sol.exe=2\", \"cards.dll=2\"]",
				"files = [\"sol.exe=2\", \"cmd.exe=2\"]",
				"trim.protected",
			),
			(
				"files = [\"sol.exe=2\", \"cards.dll=2\"]",
				"files = [\"COPYING=1\"]",
				"trim.protected",
			),
			(
				"groups = [\"games\"]",
				"groups = [\"nothing\"]",
				"trim.unknown",
			),
			(
				"groups = [\"games\"]",
				"groups = [\"porch\"]",
				"trim.unknown",
			),
			("title = \"Games\"\n", "", "trim.unknown"),
			("disc_bytes = 0", "disc_bytes = \"none\"", "trim.unknown"),
			("base_kind = \"afterglow-fork\"\n", "", "trim.unknown"),
			("id = \"compact\"", "id = \"full\"", "trim.unknown"),
			(
				"[[group]]\nid = \"games\"",
				"[[group]]\nid = \"games\"\ntitle = \"x\"\n[[group]]\nid = \"games\"",
				"trim.unknown",
			),
		];
		let text = good();
		for (old, new, code) in cases {
			assert!(text.contains(old), "{old}");
			let refused = parse(text.replacen(old, new, 1).as_bytes()).unwrap_err();
			assert_eq!(refused.code, code, "{old} -> {new}");
		}
	}

	#[test]
	fn a_file_in_two_groups_is_refused() {
		let text = format!(
			"{}\n[[group]]\nid = \"other\"\ntitle = \"Other\"\nsummary = \"s\"\ncomponent = \"reactos\"\nfiles = [\"sol.exe=2\"]\n",
			good()
		);
		let refused = parse(text.as_bytes()).unwrap_err();
		assert_eq!(refused.code, "trim.unknown");
		assert!(refused.message.contains("also in group games"));
	}

	#[test]
	fn a_file_that_is_not_toml_is_refused() {
		assert_eq!(parse(b"[[group\n").unwrap_err().code, "trim.unknown");
		assert_eq!(parse(b"\xff\xfe").unwrap_err().code, "trim.unknown");
	}

	#[test]
	fn a_group_that_empties_a_start_menu_folder_names_the_folder_line_in_every_inf_that_makes_it() {
		let data = load();
		for id in ["games", "accessories"] {
			let mut infs: Vec<&str> = data
				.group(id)
				.unwrap()
				.shortcut_folders
				.iter()
				.map(|item| item.inf.as_str())
				.collect();
			infs.sort_unstable();
			infs.dedup();
			assert_eq!(infs, ["rosapps_shortcuts.inf", "shortcuts.inf"], "{id}");
		}
	}

	#[test]
	fn fnmatch_follows_python_for_sets_and_marks() {
		assert!(fnmatchcase("aglui2.ttf", "aglui*.ttf"));
		assert!(
			fnmatchcase("b", "[a-c]") && fnmatchcase("]", "[]]") && !fnmatchcase("d", "[!a-c]x")
		);
		assert!(fnmatchcase("a[", "a[") && !fnmatchcase("A", "a"));
		assert!(load_file(Path::new("/nonexistent/trim.toml")).is_err());
	}
}
