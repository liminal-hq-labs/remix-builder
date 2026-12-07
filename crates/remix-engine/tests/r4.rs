// What WP-RMX-R4 builds, on the synthetic disc: the kit, the inventory, the notices and the trim data.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Ported from `test_kit.py`, `test_kit_support.py`, `test_inventory.py`, `test_inventory_notices.py` and `test_trim_data.py` (the unit
//! part of the last is beside `trim_data.rs`). The standard-input patch of `test_kit.py` is the injected [`Script`]. The goldens of the
//! notices are read in place from `engine/tests/golden/notices`. Every test that needs a tool skips with a printed reason, or fails with
//! `REMIX_REQUIRE_TOOLS=1`.

mod common;
mod r4_common;

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use remix_engine::core::canonical;
use remix_engine::host::tools::Tools;
use remix_engine::kit::inventory::{self, Git};
use remix_engine::kit::kit::{self as kitmod, Kit, KitFailure, Opener, Options, Outside};
use remix_engine::kit::notices;
use remix_engine::recipe::recipe::{self, Resolved};
use serde_json::{Value, json};

use common::run;
use r4_common::{
	PUBLISHER, Script, Tree, catalogue, context, copy_tree, disc_tools, fixtures, fork_checkout,
	golden, have_git, make_kit, porcelain, remix, repo, sha256, synthetic_disc, trees, with_commit,
};

fn folder() -> tempfile::TempDir {
	tempfile::tempdir().unwrap()
}

fn text(value: &Value) -> String {
	value.as_str().unwrap_or("").to_string()
}

/// An opener that must never be asked for anything.
struct Never;

impl Opener for Never {
	fn open(&self, url: &str) -> std::io::Result<Box<dyn Read>> {
		panic!("nothing may be fetched, and {url} was asked for");
	}
}

/// An opener that answers from a table.
struct Table(Vec<(String, Vec<u8>)>, std::cell::RefCell<Vec<String>>);

impl Opener for Table {
	fn open(&self, url: &str) -> std::io::Result<Box<dyn Read>> {
		self.1.borrow_mut().push(url.to_string());
		let body = self.0.iter().find(|(known, _)| known == url).unwrap();
		Ok(Box::new(std::io::Cursor::new(body.1.clone())))
	}
}

fn build(work: &Path, iso: &Path, out: &Path, options: &Options) -> Result<PathBuf, KitFailure> {
	let ctx = context(work);
	let mut prompt = Script::new(false, &[]);
	let mut outside = Outside {
		opener: &Never,
		prompt: &mut prompt,
	};
	kitmod::build(&ctx, iso, out, options, &mut outside)
}

fn engine_error(failure: KitFailure) -> remix_engine::core::errors::EngineError {
	match failure {
		KitFailure::Engine(error) => error,
		other => panic!("an engine error was expected, not {other:?}"),
	}
}

fn tar_files(path: &Path) -> BTreeMap<String, Vec<u8>> {
	kitmod::read_members(path).unwrap()
}

/// A copy of a kit tar with some files replaced (or removed, for `None`) and fresh sums.
fn rewrite(source: &Path, target: &Path, change: &[(&str, Option<Vec<u8>>)]) -> PathBuf {
	let mut files = tar_files(source);
	files.remove("SHA256SUMS");
	for (name, data) in change {
		match data {
			None => {
				files.remove(*name);
			}
			Some(data) => {
				files.insert(name.to_string(), data.clone());
			}
		}
	}
	kitmod::write_tar(target, &files).unwrap();
	target.to_path_buf()
}

/// The synthetic disc, made once per test folder.
fn synthetic(folder: &Path) -> Option<PathBuf> {
	disc_tools().then(|| synthetic_disc(folder, "fork", &Tree::default(), PUBLISHER))
}

/// A synthetic fork disc whose tree has some files replaced, with the tree's name for more edits.
fn disc_with(folder: &Path, add: &[(&str, &[u8])], name: &str) -> PathBuf {
	synthetic_disc(
		folder,
		name,
		&Tree {
			rl: false,
			drop: &[],
			add,
		},
		PUBLISHER,
	)
}

// ---- the kit -----------------------------------------------------------------------------------------------------------------------

#[test]
fn the_kit_holds_every_file_the_interface_names() {
	let Some(root) = Some(folder()).filter(|_| disc_tools()) else {
		return;
	};
	let iso = synthetic(root.path()).unwrap();
	let out = root.path().join("kit.tar");
	build(&root.path().join("work"), &iso, &out, &Options::default()).unwrap();
	let names: Vec<String> = tar_files(&out).into_keys().collect();
	assert_eq!(
		names,
		[
			"SHA256SUMS",
			"base.json",
			"cab-tree.json",
			"disc-tree.json",
			"inventory.json",
			"kit.json",
			"notices/AFTERGLOW-CHANGES.txt",
			"notices/LICENSES/COPYING",
			"notices/README-AFTERGLOW.txt",
			"sources.json",
		]
	);
}

#[test]
fn two_runs_give_the_same_bytes_and_the_tar_is_reproducible() {
	let Some(root) = Some(folder()).filter(|_| disc_tools()) else {
		return;
	};
	let iso = synthetic(root.path()).unwrap();
	let one = root.path().join("one.tar");
	let two = root.path().join("two.tar");
	build(&root.path().join("work"), &iso, &one, &Options::default()).unwrap();
	build(
		&root.path().join("other-work"),
		&iso,
		&two,
		&Options::default(),
	)
	.unwrap();
	let bytes = std::fs::read(&one).unwrap();
	assert!(bytes == std::fs::read(&two).unwrap());
	let mut archive = tar::Archive::new(bytes.as_slice());
	let mut names = Vec::new();
	for entry in archive.entries().unwrap() {
		let entry = entry.unwrap();
		let header = entry.header();
		assert_eq!(
			(
				header.uid().unwrap(),
				header.gid().unwrap(),
				header.mtime().unwrap()
			),
			(0, 0, 0)
		);
		assert_eq!(header.username().unwrap(), Some(""));
		assert_eq!(header.groupname().unwrap(), Some(""));
		let expected = if header.entry_type().is_dir() {
			0o755
		} else {
			0o644
		};
		assert_eq!(header.mode().unwrap(), expected);
		names.push(
			entry
				.path()
				.unwrap()
				.to_string_lossy()
				.trim_end_matches('/')
				.to_string(),
		);
	}
	let mut sorted = names.clone();
	sorted.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
	assert_eq!(names, sorted);
	assert!(&bytes[257..263] == b"ustar\0" && bytes[..2] != [0x1f, 0x8b]);
	assert_eq!(bytes.len() % 10240, 0);
}

#[test]
fn sha256sums_match_the_files() {
	let Some(root) = Some(folder()).filter(|_| disc_tools()) else {
		return;
	};
	let iso = synthetic(root.path()).unwrap();
	let out = root.path().join("kit.tar");
	build(&root.path().join("work"), &iso, &out, &Options::default()).unwrap();
	let files = tar_files(&out);
	let sums = String::from_utf8(files["SHA256SUMS"].clone()).unwrap();
	let lines: Vec<&str> = sums.lines().collect();
	let mut sorted = lines.clone();
	sorted.sort_by_key(|line| line.split_once("  ").unwrap().1.as_bytes().to_vec());
	assert_eq!(lines, sorted);
	let listed: BTreeMap<&str, &str> = lines
		.iter()
		.map(|line| {
			let (digest, name) = line.split_once("  ").unwrap();
			(name, digest)
		})
		.collect();
	for (name, data) in &files {
		if name != "SHA256SUMS" {
			assert_eq!(listed[name.as_str()], sha256(data));
		}
	}
	assert!(!sums.contains("SHA256SUMS"));
}

fn opened_synthetic(root: &Path) -> Option<(Kit, PathBuf, PathBuf)> {
	let iso = synthetic(root)?;
	let out = root.join("kit.tar");
	build(&root.join("work"), &iso, &out, &Options::default()).unwrap();
	Some((Kit::open(&out).unwrap(), out, iso))
}

#[test]
fn open_gives_typed_access() {
	let root = folder();
	let Some((opened, path, iso)) = opened_synthetic(root.path()) else {
		return;
	};
	assert_eq!(
		opened.sha256,
		remix_engine::core::hashing::sha256_file(&path).unwrap()
	);
	assert_eq!(opened.json["kind"], "afterglow-fork");
	assert_eq!(
		opened.json["iso"]["sha256"],
		remix_engine::core::hashing::sha256_file(&iso).unwrap()
	);
	assert_eq!(opened.json["iso"]["file_name"], "fork.iso");
	assert_eq!(opened.json["iso"]["volume"], "Afterglow");
	assert_eq!(
		opened.json["fork"],
		json!({"repository": "liminal-hq-labs/afterglow-for-reactos", "commit": null, "checked": "none"})
	);
	assert_eq!(
		opened.json["reactos"],
		json!({"tag": "0.4.16-release", "commit": "822e8647792a2c43f033e3e00ed273d59f163c7b"})
	);
	assert_eq!(opened.json["tools"]["cab_read_with"], "cabextract");
	assert!(opened.json["tools"]["xorriso"].is_string());
	assert_eq!(
		opened.json["engine"],
		json!({"name": "remix-engine", "version": "0.1.0"})
	);
	let listed: Vec<String> = opened.disc_tree["files"]
		.as_array()
		.unwrap()
		.iter()
		.map(|entry| text(&entry["path"]))
		.collect();
	let mut sorted = listed.clone();
	sorted.sort();
	assert_eq!(listed, sorted);
	assert!(listed.contains(&"i386/reactos.cab".to_string()));
	assert_eq!(opened.inventory["from"], "table");
	assert_eq!(opened.sources["schema"], 1);
	assert_eq!(
		opened.notice("README-AFTERGLOW.txt").unwrap(),
		tar_files(&path)["notices/README-AFTERGLOW.txt"].as_slice()
	);
	assert!(opened.notice("LICENSES/COPYING").is_ok());
	assert_eq!(opened.notice("nope.txt").unwrap_err().code, "file.missing");
}

#[test]
fn the_cab_tree_lists_the_source_files_with_their_directories() {
	let root = folder();
	let Some((opened, _, _)) = opened_synthetic(root.path()) else {
		return;
	};
	let cabinet = &opened.cab_tree;
	let disc_sha = opened.disc_tree["files"]
		.as_array()
		.unwrap()
		.iter()
		.find(|entry| entry["path"] == "i386/reactos.cab")
		.unwrap()["sha256"]
		.clone();
	assert_eq!(cabinet["cabinet"], "i386/reactos.cab");
	assert_eq!(cabinet["sha256"], disc_sha);
	assert_eq!(
		cabinet["files"],
		json!([
			{"name": "hello.txt", "dir_id": 1, "dir": "", "size": 6, "sha256": sha256(b"hello\n")},
			{"name": "world.txt", "dir_id": 1, "dir": "", "size": 6, "sha256": sha256(b"world\n")},
		])
	);
}

#[test]
fn open_refuses_one_changed_byte() {
	let root = folder();
	let Some((_, path, _)) = opened_synthetic(root.path()) else {
		return;
	};
	let data = std::fs::read(&path).unwrap();
	let needle = b"\"afterglow-fork\"";
	let at = data
		.windows(needle.len())
		.position(|window| window == needle)
		.unwrap();
	let mut broken = data.clone();
	broken[at + 14] = b'j';
	let target = root.path().join("broken.tar");
	std::fs::write(&target, broken).unwrap();
	let error = Kit::open(&target).unwrap_err();
	assert_eq!(error.code, "kit.mismatch");
	assert!(["kit.json", "inventory.json"].contains(&error.subject.as_deref().unwrap()));
}

#[test]
fn open_refuses_a_missing_file_a_wrong_schema_and_a_tar_that_is_not_one() {
	let root = folder();
	let Some((opened, path, _)) = opened_synthetic(root.path()) else {
		return;
	};
	let mut info = opened.json.clone();
	info["schema"] = json!(2);
	let wrong = rewrite(
		&path,
		&root.path().join("wrong.tar"),
		&[("kit.json", Some(canonical::dumps_bytes(&info, false)))],
	);
	let error = Kit::open(&wrong).unwrap_err();
	assert_eq!(error.code, "kit.mismatch");
	assert!(
		error.message.contains("has schema 2, not 1"),
		"{}",
		error.message
	);
	let without = rewrite(
		&path,
		&root.path().join("without.tar"),
		&[("base.json", None)],
	);
	assert!(
		Kit::open(&without)
			.unwrap_err()
			.message
			.contains("base.json")
	);
	let mut files = tar_files(&path);
	files.remove("SHA256SUMS");
	let nosums = root.path().join("nosums.tar");
	let mut writer = tar::Builder::new(std::fs::File::create(&nosums).unwrap());
	for (name, data) in &files {
		let mut header = tar::Header::new_ustar();
		header.set_size(data.len() as u64);
		header.set_cksum();
		writer
			.append_data(&mut header, name, data.as_slice())
			.unwrap();
	}
	writer.finish().unwrap();
	drop(writer);
	let error = Kit::open(&nosums).unwrap_err();
	assert_eq!(error.code, "kit.mismatch");
	assert!(error.message.contains("SHA256SUMS"));
	let notes = root.path().join("text.tar");
	std::fs::write(&notes, "not a tar").unwrap();
	assert_eq!(Kit::open(&notes).unwrap_err().code, "kit.mismatch");
	assert_eq!(
		Kit::open(&root.path().join("absent.tar")).unwrap_err().code,
		"file.missing"
	);
}

#[test]
fn an_rl_disc_is_refused_with_base_kind() {
	let root = folder();
	if !disc_tools() {
		return;
	}
	let iso = synthetic_disc(
		root.path(),
		"rl",
		&Tree {
			rl: true,
			..Tree::default()
		},
		PUBLISHER,
	);
	let out = root.path().join("rl.tar");
	let error = engine_error(
		build(&root.path().join("work"), &iso, &out, &Options::default()).unwrap_err(),
	);
	assert_eq!(error.code, "base.kind");
	assert!(!out.exists());
}

#[test]
fn a_listed_file_that_is_not_in_the_cabinet_fails_the_kit() {
	let root = folder();
	if !disc_tools() {
		return;
	}
	let mut inf = std::fs::read(fixtures().join("synthetic-fork/i386/reactos.inf")).unwrap();
	inf.extend(b"ghost.txt=1\r\n");
	let iso = disc_with(root.path(), &[("i386/reactos.inf", &inf)], "edited");
	let error = engine_error(
		build(
			&root.path().join("work"),
			&iso,
			&root.path().join("kit.tar"),
			&Options::default(),
		)
		.unwrap_err(),
	);
	assert_eq!(error.code, "kit.mismatch");
	for word in ["ghost.txt", "reactos.inf", "reactos.cab"] {
		assert!(error.message.contains(word), "{}", error.message);
	}
}

#[test]
fn a_cabinet_file_that_is_not_listed_fails_the_kit() {
	let root = folder();
	if !disc_tools() {
		return;
	}
	let inf = std::fs::read(fixtures().join("synthetic-fork/i386/reactos.inf")).unwrap();
	let inf = String::from_utf8(inf)
		.unwrap()
		.replace("world.txt=1\r\n", "");
	let iso = disc_with(
		root.path(),
		&[("i386/reactos.inf", inf.as_bytes())],
		"edited",
	);
	let error = engine_error(
		build(
			&root.path().join("work"),
			&iso,
			&root.path().join("kit.tar"),
			&Options::default(),
		)
		.unwrap_err(),
	);
	assert_eq!(error.code, "kit.mismatch");
	for word in ["world.txt", "reactos.inf", "reactos.cab"] {
		assert!(error.message.contains(word), "{}", error.message);
	}
}

#[test]
fn base_json_reads_the_themes_wallpapers_boot_links_and_registry() {
	let root = folder();
	let Some((opened, _, _)) = opened_synthetic(root.path()) else {
		return;
	};
	let base = &opened.base;
	let ids: Vec<String> = base["themes"]
		.as_array()
		.unwrap()
		.iter()
		.map(|t| text(&t["id"]))
		.collect();
	assert_eq!(ids, ["dusk", "ember"]);
	let dusk = &base["themes"][0];
	assert_eq!(
		dusk["file"],
		"reactos/Resources/Themes/Afterglow/dusk.theme"
	);
	assert_eq!(
		dusk["install_path"],
		"%WINDIR%\\Resources\\Themes\\Afterglow\\dusk.theme"
	);
	assert_eq!(
		(&dusk["color_style"], &dusk["wallpaper"]),
		(&json!("Dusk"), &json!("Dusk.bmp"))
	);
	assert_eq!(base["default_theme"], Value::Null);
	assert_eq!(
		base["wallpapers"],
		json!([{
			"name": "Dusk",
			"file": "Dusk.bmp",
			"live_path": "reactos/Web/Wallpaper/Dusk.bmp",
			"sha256": base["wallpapers"][0]["sha256"],
		}])
	);
	assert_eq!(
		base["boot"],
		json!({
			"title": "ReactOS (Afterglow) Boot Media",
			"entries": {
				"Setup": "ReactOS (Afterglow) Setup (Text Mode)",
				"LiveImg": "ReactOS (Afterglow) Live Environment (Graphics Mode)",
				"LiveImg_RamDisk": "ReactOS (Afterglow) Live Environment - RamDisk",
			},
			"installed_entry": "ReactOS (Afterglow)",
		})
	);
	assert_eq!(base["live_links"], json!([]));
	assert_eq!(
		base["dir_ids"],
		json!({"1": "", "2": "system32", "4": "Fonts", "82": "Resources/Themes/Afterglow"})
	);
	assert_eq!(
		base["registry"],
		json!([
			{"root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothing", "type": "REG_SZ", "data": "2"},
			{"root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothingGamma", "type": "REG_DWORD", "data": "1400"},
		])
	);
}

#[test]
fn base_json_stops_at_the_debug_entries_and_reads_links_and_a_style_path() {
	let root = folder();
	if !disc_tools() {
		return;
	}
	let freeldr = b"[Display]\r\nTitleText=T\r\n\r\n[Operating Systems]\r\nSetup=\"S\"\r\n==\r\n;; debug\r\nSetup_Debug=\"D\"\r\n";
	let theme = b"[Control Panel\\Desktop]\r\nWallpaper=%SystemRoot%\\Web\\Wallpaper\\Dusk.bmp\r\n[VisualStyles]\r\nPath=%WINDIR%\\x.msstyles\r\nColorStyle=Dusk\r\n";
	let registry = "[AddReg]\r\nHKCU,\"Control Panel\\Desktop\",\"FontSmoothingType\",0x00010003,0x00000001\r\nhkcu,\"control panel\\desktop\",\"FontSmoothingType\",0x00010003,2\r\n";
	let mut utf16 = vec![0xffu8, 0xfe];
	utf16.extend(registry.encode_utf16().flat_map(u16::to_le_bytes));
	let iso = disc_with(
		root.path(),
		&[
			("freeldr.ini", freeldr),
			("reactos/Resources/Themes/Afterglow/dusk.theme", theme),
			("i386/registry.inf", &utf16),
			("Profiles/All Users/Desktop/Command Prompt.lnk", b"lnk"),
			("Profiles/All Users/Desktop/notes.txt", b"x"),
		],
		"links",
	);
	let out = root.path().join("k.tar");
	build(&root.path().join("work"), &iso, &out, &Options::default()).unwrap();
	let opened = Kit::open(&out).unwrap();
	assert_eq!(opened.base["boot"]["entries"], json!({"Setup": "S"}));
	assert_eq!(opened.base["boot"]["title"], "T");
	assert_eq!(opened.base["default_theme"], "%WINDIR%\\x.msstyles");
	assert_eq!(
		opened.base["live_links"][0]["path"],
		"Profiles/All Users/Desktop/Command Prompt.lnk"
	);
	assert_eq!(opened.base["live_links"].as_array().unwrap().len(), 1);
	assert_eq!(
		opened.base["registry"],
		json!([{"root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothingType", "type": "REG_DWORD", "data": "1"}])
	);
}

#[test]
fn the_readme_is_checked_against_the_fork() {
	let root = folder();
	if !disc_tools() || !have_git() {
		return;
	}
	let iso = synthetic(root.path()).unwrap();
	let readme = std::fs::read(fixtures().join("synthetic-fork/README-AFTERGLOW.txt")).unwrap();
	let (repository, commit) =
		remix_engine_testkit::checkout::fork_checkout(&root.path().join("equal"), &readme);
	let out = root.path().join("equal.tar");
	let options = Options {
		fork: Some(repository),
		fork_commit: Some(commit.clone()),
		..Options::default()
	};
	build(&root.path().join("work"), &iso, &out, &options).unwrap();
	let made = Kit::open(&out).unwrap();
	assert_eq!(
		made.json["fork"],
		json!({"repository": "liminal-hq-labs/afterglow-for-reactos", "commit": commit, "checked": "readme"})
	);
	assert_eq!(made.inventory["from"], "checkout");
	assert!(
		made.sources["sources"]
			.as_array()
			.unwrap()
			.iter()
			.any(|source| {
				source["id"] == "afterglow-for-reactos" && text(&source["url"]).contains(&commit)
			})
	);
	let mut other = readme.clone();
	other.extend(b"more\r\n");
	let (repository, commit) =
		remix_engine_testkit::checkout::fork_checkout(&root.path().join("different"), &other);
	let different = root.path().join("different.tar");
	let options = Options {
		fork: Some(repository.clone()),
		fork_commit: Some(commit),
		..Options::default()
	};
	let error =
		engine_error(build(&root.path().join("work"), &iso, &different, &options).unwrap_err());
	assert_eq!(error.code, "kit.mismatch");
	assert_eq!(
		error.subject.as_deref(),
		Some("docs/disc/README-AFTERGLOW.txt")
	);
	assert!(!different.exists());
	let options = Options {
		fork: Some(repository),
		..Options::default()
	};
	let error = engine_error(
		build(
			&root.path().join("work"),
			&iso,
			&root.path().join("nocommit.tar"),
			&options,
		)
		.unwrap_err(),
	);
	assert!(error.message.contains("--fork-commit"));
}

#[test]
fn a_commit_without_a_checkout_is_recorded_but_not_checked() {
	let root = folder();
	let Some(iso) = synthetic(root.path()) else {
		return;
	};
	let out = root.path().join("k.tar");
	let options = Options {
		fork_commit: Some("ab".repeat(20)),
		..Options::default()
	};
	build(&root.path().join("work"), &iso, &out, &options).unwrap();
	let made = Kit::open(&out).unwrap();
	assert_eq!(made.json["fork"]["commit"], "ab".repeat(20));
	assert_eq!(made.json["fork"]["checked"], "none");
}

#[test]
fn the_sources_catalogue_lists_nothing_it_has_not_pinned() {
	let root = folder();
	let Some((opened, _, _)) = opened_synthetic(root.path()) else {
		return;
	};
	let sources = opened.sources["sources"].as_array().unwrap();
	let ids: Vec<String> = sources.iter().map(|source| text(&source["id"])).collect();
	assert_eq!(ids, ["reactos", "remix-folder"]);
	let reactos = &sources[0];
	assert_eq!(
		reactos["url"],
		"https://github.com/reactos/reactos/archive/822e8647792a2c43f033e3e00ed273d59f163c7b.tar.gz"
	);
	assert_eq!(
		(
			&reactos["sha256"],
			&reactos["size"],
			&reactos["fetchable"],
			&reactos["covers"]
		),
		(
			&Value::Null,
			&Value::Null,
			&json!(true),
			&json!(["reactos"])
		)
	);
	assert_eq!(sources[1]["fetchable"], false);
	assert_eq!(sources[1]["url"], Value::Null);
}

#[test]
fn the_catalogue_of_a_disc_with_the_optional_files() {
	let component = |id: &str, name: &str, licence: &str, source: String| json!({"id": id, "name": name, "licence": licence, "source": source});
	let document = json!({"components": [
		component("reactos", "ReactOS", "GPL", format!("https://github.com/reactos/reactos/tree/{}", "a".repeat(40))),
		component("wine-gecko", "Gecko", "MPL", "https://dl.winehq.org/g/wine-mozilla-2.40-src.tar.bz2".into()),
		component("winevdm", "WineVDM", "GPL-2.0", "https://github.com/otya128/winevdm".into()),
		component("afterfetch", "Afterfetch", "MIT", "https://github.com/liminal-hq-labs/afterfetch".into()),
		component("afterglow-fork", "Fork", "GPL", format!("https://github.com/x/y/tree/{}", "b".repeat(40))),
	]});
	let without = kitmod::sources_document(&document, None);
	let by_id: BTreeMap<String, &Value> = without["sources"]
		.as_array()
		.unwrap()
		.iter()
		.map(|source| (text(&source["id"]), source))
		.collect();
	let ids: Vec<String> = without["sources"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| text(&s["id"]))
		.collect();
	assert_eq!(
		ids,
		[
			"reactos",
			"afterfetch",
			"wine-gecko",
			"winevdm",
			"remix-folder"
		]
	);
	assert_eq!(by_id["wine-gecko"]["fetchable"], true);
	assert_eq!(by_id["winevdm"]["fetchable"], false);
	assert_eq!(
		by_id["winevdm"]["url"],
		"https://github.com/otya128/winevdm"
	);
	assert_eq!(by_id["afterfetch"]["fetchable"], false);
	let with = kitmod::sources_document(&document, Some(&"b".repeat(40)));
	let first: Vec<String> = with["sources"]
		.as_array()
		.unwrap()
		.iter()
		.take(2)
		.map(|s| text(&s["id"]))
		.collect();
	assert_eq!(first, ["reactos", "afterglow-for-reactos"]);
}

#[test]
fn measuring_sources_asks_first_and_fills_the_digest_and_size() {
	let root = folder();
	let mut document = json!({"sources": [
		{"id": "a", "url": "https://example.invalid/a.tar", "sha256": null, "size": null, "fetchable": true},
		{"id": "b", "url": null, "fetchable": false},
	]});
	let opener = Table(
		vec![(
			"https://example.invalid/a.tar".into(),
			b"archive bytes".to_vec(),
		)],
		Default::default(),
	);
	// Not a terminal and no --yes: it stops with exit 2 and has fetched nothing.
	let mut silent = Script::new(false, &[]);
	match kitmod::measure_sources(&mut document, root.path(), false, &opener, &mut silent) {
		Err(KitFailure::Stop(2, message)) => assert!(message.contains("--yes"), "{message}"),
		other => panic!("{other:?}"),
	}
	assert!(opener.1.borrow().is_empty());
	// A terminal that says no.
	let mut no = Script::new(true, &["n\n"]);
	match kitmod::measure_sources(&mut document, root.path(), false, &opener, &mut no) {
		Err(KitFailure::Stop(1, message)) => assert!(message.contains("nothing downloaded")),
		other => panic!("{other:?}"),
	}
	assert_eq!(
		no.asked,
		["Download 1 source(s) from the addresses above? [y/N] "]
	);
	assert!(opener.1.borrow().is_empty());
	// A terminal that says yes, and --yes.
	let mut yes = Script::new(true, &["Yes\n"]);
	kitmod::measure_sources(&mut document, root.path(), false, &opener, &mut yes).unwrap();
	assert_eq!(*opener.1.borrow(), ["https://example.invalid/a.tar"]);
	assert_eq!(document["sources"][0]["size"], 13);
	let digest = sha256(b"archive bytes");
	assert_eq!(document["sources"][0]["sha256"], digest);
	assert_eq!(
		std::fs::read(root.path().join("sources").join(&digest)).unwrap(),
		b"archive bytes"
	);
	assert_eq!(document["sources"][1].get("sha256"), None);
	let mut again = json!({"sources": [{"id": "a", "url": "https://example.invalid/a.tar", "fetchable": true}]});
	kitmod::measure_sources(&mut again, root.path(), true, &opener, &mut silent).unwrap();
	assert_eq!(opener.1.borrow().len(), 2);
}

#[test]
fn the_command_writes_the_kit_and_refuses_bad_arguments() {
	let root = folder();
	let Some(iso) = synthetic(root.path()) else {
		return;
	};
	let work = root.path().join("work");
	let out = root.path().join("out/kit.tar");
	let (iso_arg, out_arg) = (iso.to_str().unwrap(), out.to_str().unwrap());
	let ran = run(&work, &["kit", "--iso", iso_arg, "--out", out_arg]);
	assert_eq!(
		ran.status.code(),
		Some(0),
		"{}",
		String::from_utf8_lossy(&ran.stderr)
	);
	assert_eq!(Kit::open(&out).unwrap().json["kind"], "afterglow-fork");
	let fork = root.path().to_str().unwrap();
	let ran = run(
		&work,
		&["kit", "--iso", iso_arg, "--out", out_arg, "--fork", fork],
	);
	assert_eq!(ran.status.code(), Some(2));
	assert_eq!(
		String::from_utf8_lossy(&ran.stderr),
		"remix-engine kit: --fork needs --fork-commit\n"
	);
	let ran = run(&work, &["kit", "--iso", iso_arg, "--out", out_arg, "--yes"]);
	assert_eq!(ran.status.code(), Some(2));
	let ran = run(
		&work,
		&[
			"kit",
			"--iso",
			root.path().join("none.iso").to_str().unwrap(),
			"--out",
			out_arg,
		],
	);
	assert_eq!(ran.status.code(), Some(1));
	assert!(String::from_utf8_lossy(&ran.stderr).contains("base.missing"));
	let ran = run(
		&work,
		&[
			"kit",
			"--iso",
			iso_arg,
			"--out",
			out_arg,
			"--measure-sources",
		],
	);
	assert_eq!(ran.status.code(), Some(2));
	assert!(
		String::from_utf8_lossy(&ran.stderr).contains("pass --yes to agree when not on a terminal")
	);
}

#[test]
fn a_second_run_reuses_the_extraction() {
	let root = folder();
	let Some(iso) = synthetic(root.path()) else {
		return;
	};
	let work = root.path().join("work");
	let args = |out: &str| {
		vec![
			"kit".to_string(),
			"--iso".into(),
			iso.display().to_string(),
			"--out".into(),
			root.path().join(out).display().to_string(),
		]
	};
	let go = |out: &str| {
		let argv = args(out);
		let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
		run(&work, &refs)
	};
	let first = go("one.tar");
	assert_eq!(first.status.code(), Some(0));
	let second = go("two.tar");
	assert!(!String::from_utf8_lossy(&second.stderr).contains("extracting"));
	let tree = std::fs::read_dir(work.join("extract"))
		.unwrap()
		.flatten()
		.map(|entry| entry.path())
		.find(|path| path.is_dir())
		.unwrap();
	let name = tree.file_name().unwrap().to_string_lossy().into_owned();
	assert!(tree.with_file_name(format!("{name}.complete")).is_file());
	assert!(!tree.join("probe").exists());
	std::fs::write(tree.join("freeldr.ini"), b"changed").unwrap();
	let third = go("three.tar");
	assert_eq!(
		std::fs::read(root.path().join("three.tar")).unwrap(),
		std::fs::read(root.path().join("one.tar")).unwrap()
	);
	assert!(String::from_utf8_lossy(&third.stderr).contains("extracting"));
}

#[test]
fn the_recipe_loads_the_kit_and_resolves_a_remix_on_it() {
	let root = folder();
	let Some((opened, path, _)) = opened_synthetic(root.path()) else {
		return;
	};
	let loaded = recipe::load_kit(&path).unwrap();
	assert_eq!(loaded.kind, "afterglow-fork");
	assert_eq!(loaded.iso["sha256"], opened.json["iso"]["sha256"]);
	assert_eq!(loaded.sha256, opened.sha256);
	let sources: Vec<&String> = loaded.sources.as_ref().unwrap().keys().collect();
	assert_eq!(sources, ["reactos", "remix-folder"]);
	let folder_path = root.path().join("remix");
	std::fs::create_dir_all(folder_path.join(".remix")).unwrap();
	std::fs::write(folder_path.join(".remix/owned"), "owned\n").unwrap();
	std::fs::write(
		folder_path.join("remix.toml"),
		format!(
			"[recipe]\nextends = \"base:afterglow\"\n[base]\nkind = \"afterglow-fork\"\niso_sha256 = \"{}\"\n[remix]\ntitle = \"Test\"\n",
			text(&loaded.iso["sha256"])
		),
	)
	.unwrap();
	let resolved = recipe::load(&folder_path, Some(&loaded), true).unwrap();
	assert_eq!(resolved.value("remix.title"), "Test");
}

// ---- the inventory -----------------------------------------------------------------------------------------------------------------

fn ids(result: &Value) -> Vec<String> {
	result["components"]
		.as_array()
		.unwrap()
		.iter()
		.map(|c| text(&c["id"]))
		.collect()
}

fn base_of(kit: &Path) -> Value {
	let tools = Tools::process();
	let runner = remix_engine::host::process::SystemRunner::default();
	inventory::base(
		kit,
		None,
		None,
		None,
		None,
		&Git {
			tools: &tools,
			runner: &runner,
		},
	)
	.unwrap()
}

fn base_with(
	kit: &Path,
	fork: Option<&Path>,
	table: Option<Value>,
	disc: Option<Value>,
	cabinet: Option<Value>,
) -> Result<Value, remix_engine::core::errors::EngineError> {
	let tools = Tools::process();
	let runner = remix_engine::host::process::SystemRunner::default();
	inventory::base(
		kit,
		fork,
		disc,
		cabinet,
		table,
		&Git {
			tools: &tools,
			runner: &runner,
		},
	)
}

#[test]
fn golden_inventory_of_the_synthetic_kit() {
	let root = folder();
	let kit = make_kit(root.path(), &[], &[]);
	let result = base_of(&kit);
	assert!(canonical::dumps_bytes(&result, false) == golden("inventory-synthetic.json"));
}

#[test]
fn coverage_of_the_synthetic_kit_is_empty() {
	let root = folder();
	let kit = make_kit(root.path(), &[], &[]);
	let (disc, cabinet) = trees(&kit);
	let result = base_of(&kit);
	assert!(inventory::coverage(&result, &disc, &cabinet).is_empty());
	assert_eq!(
		inventory::missing_texts(&result, &disc),
		[
			"reactos: COPYING.ARM",
			"reactos: COPYING.LIB",
			"reactos: COPYING3",
			"reactos: COPYING3.LIB",
			"wine-gecko: COPYING.LIB",
		]
	);
	assert_eq!(result["from"], "table");
	let listed = ids(&result);
	for id in ["afterglow-porchlight", "afterfetch"] {
		assert!(!listed.contains(&id.to_string()));
	}
	for id in [
		"reactos",
		"afterglow-fork",
		"wine-gecko",
		"winevdm",
		"droid",
		"afterglow-savers",
		"afterglow-ui-font",
	] {
		assert!(listed.contains(&id.to_string()), "{id}");
	}
}

/// The committed table with its components replaced, each given the fields a test does not care about.
fn table(components: &[Value]) -> Value {
	let mut result = inventory::load_table();
	result["component"] = Value::Array(
		components
			.iter()
			.map(|component| {
				let mut merged = json!({"name": component["id"], "origin": "reactos", "licence": "MIT", "licence_texts": [], "copyright": "", "paths": []});
				for (key, value) in component.as_object().unwrap() {
					merged[key] = value.clone();
				}
				merged
			})
			.collect(),
	);
	result
}

#[test]
fn a_file_with_no_component_is_in_coverage() {
	let root = folder();
	let kit = make_kit(root.path(), &[], &[]);
	let (mut disc, mut cabinet) = trees(&kit);
	let result = base_of(&kit);
	disc["files"]
		.as_array_mut()
		.unwrap()
		.push(json!({"path": "extras/mystery.bin", "size": 1, "sha256": "0".repeat(64)}));
	cabinet["files"].as_array_mut().unwrap().push(
		json!({"name": "mystery.dll", "dir_id": 1, "dir": "", "size": 1, "sha256": "0".repeat(64)}),
	);
	let narrow = base_with(
		&kit,
		None,
		Some(table(&[
			json!({"id": "only-i386", "paths": ["i386/**"], "always": true}),
		])),
		Some(disc.clone()),
		Some(cabinet.clone()),
	)
	.unwrap();
	let problems = inventory::coverage(&narrow, &disc, &cabinet);
	assert!(problems.contains(&"extras/mystery.bin: covered by no component".to_string()));
	assert!(problems.contains(&"C:/ReactOS/mystery.dll: covered by no component".to_string()));
	assert_eq!(
		inventory::coverage(&result, &disc, &cabinet),
		["extras/mystery.bin: covered by no component"]
	);
}

#[test]
fn a_new_cabinet_file_is_covered_by_reactos() {
	let root = folder();
	let kit = make_kit(root.path(), &[], &[]);
	let (disc, mut cabinet) = trees(&kit);
	cabinet["files"].as_array_mut().unwrap().push(json!({"name": "mystery.dll", "dir_id": 1, "dir": "system32", "size": 1, "sha256": "0".repeat(64)}));
	assert!(inventory::coverage(&base_of(&kit), &disc, &cabinet).is_empty());
}

/// Two components over the same paths, both `always`, on a disc that holds only those paths.
fn overlap(folder: &Path, first: Value, second: Value, paths: &[&str]) -> (Value, Value, Value) {
	let extra: Vec<(&str, &[u8])> = paths.iter().map(|path| (*path, &b"x\n"[..])).collect();
	let kit = make_kit(folder, &extra, &[]);
	let (mut disc, mut cabinet) = trees(&kit);
	disc["files"] = Value::Array(
		disc["files"]
			.as_array()
			.unwrap()
			.iter()
			.filter(|entry| paths.contains(&entry["path"].as_str().unwrap()))
			.cloned()
			.collect(),
	);
	cabinet["files"] = json!([]);
	let mut a = first;
	a["always"] = json!(true);
	let mut b = second;
	b["always"] = json!(true);
	let result = base_with(
		&kit,
		None,
		Some(table(&[a, b])),
		Some(disc.clone()),
		Some(cabinet.clone()),
	)
	.unwrap();
	(result, disc, cabinet)
}

#[test]
fn no_wildcard_beats_a_single_star() {
	let root = folder();
	let (result, disc, cabinet) = overlap(
		root.path(),
		json!({"id": "a", "paths": ["reactos/*.ini"]}),
		json!({"id": "b", "paths": ["reactos/b.ini"]}),
		&["reactos/b.ini"],
	);
	assert_eq!(
		result["files"],
		json!([{"path": "reactos/b.ini", "component": "b"}])
	);
	assert!(inventory::coverage(&result, &disc, &cabinet).is_empty());
}

#[test]
fn a_single_star_beats_a_double_star() {
	let root = folder();
	let (result, disc, cabinet) = overlap(
		root.path(),
		json!({"id": "a", "paths": ["reactos/**"]}),
		json!({"id": "b", "paths": ["reactos/*.ini"]}),
		&["reactos/b.ini"],
	);
	assert_eq!(
		result["files"],
		json!([{"path": "reactos/b.ini", "component": "b"}])
	);
	assert!(inventory::coverage(&result, &disc, &cabinet).is_empty());
}

#[test]
fn the_longer_literal_text_wins_between_equal_wildcards() {
	let root = folder();
	let (result, _, _) = overlap(
		root.path(),
		json!({"id": "a", "paths": ["reactos/**"]}),
		json!({"id": "b", "paths": ["reactos/system32/**"]}),
		&["reactos/system32/b.dll"],
	);
	assert_eq!(
		result["files"],
		json!([{"path": "reactos/system32/b.dll", "component": "b"}])
	);
}

#[test]
fn a_file_found_by_hash_beats_a_literal_path_of_another_component() {
	let root = folder();
	let (result, disc, cabinet) = overlap(
		root.path(),
		json!({"id": "a", "paths": ["reactos/b.ini"]}),
		json!({"id": "b", "paths": [], "match_sha256": [sha256(b"x\n")]}),
		&["reactos/b.ini"],
	);
	assert_eq!(
		result["files"],
		json!([{"path": "reactos/b.ini", "component": "b"}])
	);
	assert!(inventory::coverage(&result, &disc, &cabinet).is_empty());
}

#[test]
fn a_file_found_by_name_is_matched_without_case() {
	let root = folder();
	let (result, _, _) = overlap(
		root.path(),
		json!({"id": "a", "paths": ["reactos/**"]}),
		json!({"id": "b", "paths": [], "match_names": ["B.INI"]}),
		&["reactos/b.ini"],
	);
	assert_eq!(
		result["files"],
		json!([{"path": "reactos/b.ini", "component": "b"}])
	);
	let b = result["components"]
		.as_array()
		.unwrap()
		.iter()
		.find(|c| c["id"] == "b")
		.unwrap();
	assert_eq!(b["paths"], json!(["reactos/b.ini"]));
}

#[test]
fn two_equally_specific_components_are_a_coverage_problem() {
	let root = folder();
	let (result, disc, cabinet) = overlap(
		root.path(),
		json!({"id": "a", "paths": ["reactos/*.ini"]}),
		json!({"id": "b", "paths": ["reactos/?.ini"]}),
		&["reactos/b.ini"],
	);
	assert_eq!(result["files"], json!([]));
	let problems = inventory::coverage(&result, &disc, &cabinet);
	assert_eq!(problems.len(), 1);
	assert!(problems[0].starts_with("reactos/b.ini: covered by 2 components (a, b)"));
}

#[test]
fn order_in_the_table_never_decides() {
	let (one, two) = (folder(), folder());
	let (first, _, _) = overlap(
		one.path(),
		json!({"id": "a", "paths": ["reactos/**"]}),
		json!({"id": "b", "paths": ["reactos/b.ini"]}),
		&["reactos/b.ini"],
	);
	let (second, _, _) = overlap(
		two.path(),
		json!({"id": "b", "paths": ["reactos/b.ini"]}),
		json!({"id": "a", "paths": ["reactos/**"]}),
		&["reactos/b.ini"],
	);
	assert_eq!(first["files"], second["files"]);
	assert_eq!(
		first["files"],
		json!([{"path": "reactos/b.ini", "component": "b"}])
	);
}

#[test]
fn globs() {
	assert!(inventory::matches("reactos/**", "reactos/system32/x.dll"));
	assert!(!inventory::matches("reactos/*", "reactos/system32/x.dll"));
	assert!(inventory::matches(
		"reactos/system32/AG*.SCR",
		"reactos/system32/aglogon.scr"
	));
	assert!(inventory::matches(
		"C:/ReactOS/**",
		"C:/ReactOS/Fonts/x.ttf"
	));
	assert!(!inventory::matches("i386/**", "i386"));
	assert!(inventory::matches("a*b*c", "aXXbYYc") && !inventory::matches("a*b*c", "aXXbYY"));
	assert!(inventory::matches("**/x", "a/b/x") && inventory::matches("a?c", "abc"));
	assert!(!inventory::matches("a?c", "a/c") && inventory::matches("a**", "a"));
}

// ---- the fork's checkout -----------------------------------------------------------------------------------------------------------

#[test]
fn the_checkout_gives_the_pins_and_the_art_files() {
	let root = folder();
	if !have_git() {
		return;
	}
	let dusk = sha256(
		&std::fs::read(fixtures().join("synthetic-fork/reactos/Web/Wallpaper/Dusk.bmp")).unwrap(),
	);
	let (repository, commit) = fork_checkout(root.path(), &dusk);
	let kit = make_kit(
		root.path(),
		&[("reactos/system32/AGPORCH.EXE", b"tour\n")],
		&[],
	);
	with_commit(&kit, Some(&commit));
	let result = base_with(&kit, Some(&repository), None, None, None).unwrap();
	let by_id: BTreeMap<String, &Value> = result["components"]
		.as_array()
		.unwrap()
		.iter()
		.map(|c| (text(&c["id"]), c))
		.collect();
	assert_eq!(result["from"], "checkout");
	assert_eq!(by_id["afterglow-themes"]["version"], "e".repeat(40));
	assert_eq!(
		by_id["afterglow-themes"]["paths"],
		json!(["reactos/Web/Wallpaper/Dusk.bmp"])
	);
	assert!(
		text(
			&by_id["afterglow-themes"]["credits"]
				.as_array()
				.unwrap()
				.last()
				.unwrap()
				.clone()
		)
		.ends_with("licence: GPL-2.0-or-later.")
	);
	assert_eq!(by_id["afterglow-savers"]["version"], "5".repeat(40));
	assert_eq!(
		by_id["afterglow-porchlight"]["paths"],
		json!(["reactos/system32/AGPORCH.EXE"])
	);
	assert_eq!(
		by_id["afterglow-porchlight"]["source"],
		format!(
			"https://github.com/liminal-hq-labs/afterglow-porchlight/tree/{}",
			"7".repeat(40)
		)
	);
	assert_eq!(
		by_id["afterglow-ui-font"]["source"],
		"https://example.invalid/Selawik.zip"
	);
	assert_eq!(by_id["winevdm"]["source"], "https://example.invalid/otvdm");
	assert_eq!(by_id["afterglow-fork"]["version"], commit);
	assert!(result["files"].as_array().unwrap().contains(
		&json!({"path": "reactos/Web/Wallpaper/Dusk.bmp", "component": "afterglow-themes"})
	));
	let (disc, cabinet) = trees(&kit);
	assert!(inventory::coverage(&result, &disc, &cabinet).is_empty());
}

#[test]
fn a_checkout_without_the_commit_is_refused() {
	let root = folder();
	if !have_git() {
		return;
	}
	let (repository, _) = fork_checkout(root.path(), &"0".repeat(64));
	let kit = make_kit(root.path(), &[], &[]);
	with_commit(&kit, Some(&"0".repeat(40)));
	let error = base_with(&kit, Some(&repository), None, None, None).unwrap_err();
	assert_eq!(error.code, "kit.mismatch");
}

#[test]
fn a_kit_with_no_fork_commit_uses_the_table_even_with_a_checkout() {
	let root = folder();
	if !have_git() {
		return;
	}
	let (repository, _) = fork_checkout(root.path(), &"0".repeat(64));
	let kit = make_kit(root.path(), &[], &[]);
	with_commit(&kit, None);
	assert_eq!(
		base_with(&kit, Some(&repository), None, None, None).unwrap()["from"],
		"table"
	);
}

#[test]
fn reading_the_checkout_changes_nothing_in_it() {
	let root = folder();
	if !have_git() {
		return;
	}
	let (repository, commit) = fork_checkout(root.path(), &"0".repeat(64));
	let kit = make_kit(root.path(), &[], &[]);
	with_commit(&kit, Some(&commit));
	let before = porcelain(&repository);
	base_with(&kit, Some(&repository), None, None, None).unwrap();
	assert_eq!(porcelain(&repository), before);
	assert_eq!(before, "");
}

// ---- the remix's part --------------------------------------------------------------------------------------------------------------

fn resolve(kit: &Path, folder: &Path) -> Resolved {
	let loaded = recipe::load_kit(kit).unwrap();
	recipe::load(folder, Some(&loaded), true).unwrap()
}

#[test]
fn a_declared_component_and_an_undeclared_file() {
	let root = folder();
	let kit = make_kit(&root.path().join("k"), &[], &[]);
	let sunset = remix(root.path(), "sunset");
	let mut body = std::fs::read_to_string(sunset.join("remix.toml")).unwrap();
	body.push_str(
		"\n[[files]]\nsource = \"files/Quill/QUILL32.EXE\"\ndestination = \"C:\\\\Notes\\\\notes.exe\"\n",
	);
	std::fs::write(sunset.join("remix.toml"), body).unwrap();
	let resolved = resolve(&kit, &sunset);
	let result = inventory::with_remix(&base_of(&kit), &resolved).unwrap();
	let quill = result["components"]
		.as_array()
		.unwrap()
		.iter()
		.find(|c| c["id"] == "quill")
		.unwrap();
	assert_eq!(
		(&quill["origin"], &quill["licence"]),
		(&json!("remix"), &json!("MIT"))
	);
	assert_eq!(quill["licence_texts"], json!(["quill-LICENSE-MIT"]));
	assert_eq!(quill["paths"], json!(["C:/Quill/QUILL32.EXE"]));
	assert!(
		result["files"]
			.as_array()
			.unwrap()
			.contains(&json!({"path": "C:/Quill/QUILL32.EXE", "component": "quill"}))
	);
	let undeclared: Vec<String> = result["undeclared"]
		.as_array()
		.unwrap()
		.iter()
		.filter(|entry| text(&entry["source"]).starts_with("files/"))
		.map(|entry| text(&entry["path"]))
		.collect();
	assert_eq!(undeclared, ["C:/Notes/notes.exe"]);
	let warnings: Vec<(String, String)> = inventory::warnings(&result)
		.iter()
		.map(|w| (text(&w["code"]), text(&w["subject"])))
		.collect();
	assert_eq!(
		warnings,
		[
			(
				"WARN-UNDECLARED".to_string(),
				"files/Quill/QUILL32.EXE".to_string()
			),
			(
				"WARN-UNDECLARED".to_string(),
				"wallpapers/lake.bmp".to_string()
			),
		]
	);
	assert!(inventory::warnings(&base_of(&kit)).is_empty());
}

#[test]
fn extra_wallpapers_are_listed_as_files() {
	let root = folder();
	let kit = make_kit(&root.path().join("k"), &[], &[]);
	let resolved = resolve(&kit, &remix(root.path(), "sunset"));
	let result = inventory::with_remix(&base_of(&kit), &resolved).unwrap();
	let paths: Vec<String> = result["undeclared"]
		.as_array()
		.unwrap()
		.iter()
		.map(|e| text(&e["path"]))
		.collect();
	assert!(paths.contains(&"reactos/Web/Wallpaper/Lake.bmp".to_string()));
	assert!(paths.contains(&"C:/ReactOS/Web/Wallpaper/Lake.bmp".to_string()));
	assert_eq!(
		result["undeclared"]
			.as_array()
			.unwrap()
			.iter()
			.filter(|e| e["path"].as_str().unwrap().contains("Lake"))
			.count(),
		2
	);
}

#[test]
fn a_remix_component_may_not_reuse_a_base_id() {
	let root = folder();
	let kit = make_kit(&root.path().join("k"), &[], &[]);
	let folder_path = remix(root.path(), "minimal");
	let mut body = std::fs::read_to_string(folder_path.join("remix.toml")).unwrap();
	body.push_str("\n[[components]]\nid = \"reactos\"\nlicence = \"MIT\"\n");
	std::fs::write(folder_path.join("remix.toml"), body).unwrap();
	let resolved = resolve(&kit, &folder_path);
	let error = inventory::with_remix(&base_of(&kit), &resolved).unwrap_err();
	assert_eq!(error.code, "key.invalid");
}

#[test]
fn the_command_writes_the_inventory() {
	let root = folder();
	let kit = make_kit(&root.path().join("k"), &[], &[]);
	let out = root.path().join("inventory.json");
	let sunset = remix(root.path(), "sunset");
	let ran = run(
		&root.path().join("work"),
		&[
			"inventory",
			"--kit",
			kit.to_str().unwrap(),
			"--dir",
			sunset.to_str().unwrap(),
			"--out",
			out.to_str().unwrap(),
		],
	);
	assert_eq!(
		ran.status.code(),
		Some(0),
		"{}",
		String::from_utf8_lossy(&ran.stderr)
	);
	let written: Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
	assert_eq!(written["schema"], 1);
	assert!(ids(&written).contains(&"quill".to_string()));
	assert!(!written["undeclared"].as_array().unwrap().is_empty());
	assert_eq!(
		std::fs::read(&out).unwrap(),
		canonical::dumps_bytes(&written, false)
	);
	assert!(String::from_utf8_lossy(&ran.stderr).contains("WARN-UNDECLARED"));
	let ran = run(
		&root.path().join("work"),
		&[
			"inventory",
			"--kit",
			kit.to_str().unwrap(),
			"--out",
			out.to_str().unwrap(),
			"--fork",
			root.path().to_str().unwrap(),
		],
	);
	assert_eq!(ran.status.code(), Some(1));
	assert!(String::from_utf8_lossy(&ran.stderr).contains("is not a git checkout"));
}

#[test]
fn the_cabinet_listing_and_its_cache() {
	let root = folder();
	if !disc_tools() {
		return;
	}
	let cabinet = root.path().join("reactos.cab");
	remix_engine_testkit::disc::make_cabinet(
		&cabinet,
		root.path(),
		&[("hello.txt", b"hello\n"), ("world.txt", b"world\n")],
	);
	let data = std::fs::read(fixtures().join("synthetic-fork/i386/reactos.inf")).unwrap();
	let tools = Tools::process();
	let runner = remix_engine::host::process::SystemRunner::default();
	let reader = remix_engine::disc::cab::Reader {
		tools: &tools,
		runner: &runner,
		flavour: Default::default(),
	};
	let work = root.path().join("work");
	let document = inventory::cab_tree(&reader, &cabinet, &data, &work).unwrap();
	let rows: Vec<(String, String, u64, String)> = document["files"]
		.as_array()
		.unwrap()
		.iter()
		.map(|f| {
			(
				text(&f["name"]),
				text(&f["dir"]),
				f["size"].as_u64().unwrap(),
				text(&f["sha256"]),
			)
		})
		.collect();
	assert_eq!(
		rows,
		[
			(
				"hello.txt".to_string(),
				String::new(),
				6,
				sha256(b"hello\n")
			),
			(
				"world.txt".to_string(),
				String::new(),
				6,
				sha256(b"world\n")
			),
		]
	);
	let cached = work
		.join("extract")
		.join(text(&document["sha256"]))
		.join("cab-tree.json");
	assert!(cached.is_file());
	assert_eq!(
		inventory::cab_tree(&reader, &cabinet, b"", &work).unwrap(),
		document
	);
}

// ---- the notices -------------------------------------------------------------------------------------------------------------------

struct Notice {
	_root: tempfile::TempDir,
	kit: PathBuf,
	info: Value,
	base_info: Value,
	root_path: PathBuf,
}

fn notice_kit() -> Notice {
	let root = folder();
	let kit = make_kit(&root.path().join("k"), &[], &[]);
	let info: Value =
		serde_json::from_slice(&std::fs::read(kit.join("kit.json")).unwrap()).unwrap();
	let base_info: Value =
		serde_json::from_slice(&std::fs::read(kit.join("base.json")).unwrap()).unwrap();
	let root_path = root.path().to_path_buf();
	Notice {
		_root: root,
		kit,
		info,
		base_info,
		root_path,
	}
}

fn remix_of(notice: &Notice, name: &str, include: Option<&[&str]>) -> Resolved {
	let target = notice
		.root_path
		.join(format!("remix-{name}-{}", include.map_or(0, <[&str]>::len)));
	copy_tree(&fixtures().join("remixes").join(name), &target);
	if let Some(include) = include {
		let mut body = std::fs::read_to_string(target.join("remix.toml")).unwrap();
		body.push_str(&format!("\n[sources]\ninclude = {}\n", json!(include)));
		std::fs::write(target.join("remix.toml"), body).unwrap();
	}
	resolve(&notice.kit, &target)
}

fn check_text(data: &[u8]) {
	assert!(data.is_ascii());
	assert!(data.ends_with(b"\r\n"));
	assert!(
		!String::from_utf8_lossy(data)
			.replace("\r\n", "")
			.contains('\n')
	);
}

fn flat(data: &[u8]) -> String {
	String::from_utf8_lossy(data)
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
}

#[test]
fn the_readme_is_unofficial_and_not_legal_advice() {
	let n = notice_kit();
	let data = notices::render_readme(&remix_of(&n, "sunset", None), &n.info).unwrap();
	check_text(&data);
	let flat = flat(&data);
	assert!(flat.contains("It is not made, endorsed or supported by the ReactOS Project."));
	assert!(flat.contains("This remix is unofficial."));
	assert!(flat.contains("It is not legal advice."));
	assert!(data == golden("readme-sunset.txt"));
}

#[test]
fn the_changes_come_from_explain() {
	let n = notice_kit();
	let resolved = remix_of(&n, "sunset", None);
	let data = notices::render_changes(&resolved).unwrap();
	check_text(&data);
	let flat = flat(&data);
	for change in resolved.changed() {
		assert!(flat.contains(change.words.trim_end_matches('.')));
	}
	assert!(data == golden("changes-sunset.txt"));
}

#[test]
fn a_plain_remix_changes_only_its_title() {
	let n = notice_kit();
	let data = notices::render_changes(&remix_of(&n, "minimal", None)).unwrap();
	assert!(
		String::from_utf8_lossy(&data).contains("The remix is titled \"Plain\" in its notices.")
	);
	assert!(data == golden("changes-minimal.txt"));
}

#[test]
fn a_remix_with_no_changes_says_so() {
	let schema = remix_engine::recipe::schema::schema();
	let mut values: BTreeMap<String, Value> = schema
		.scalars
		.iter()
		.map(|spec| (spec.key.clone(), spec.default.clone()))
		.collect();
	values.insert("remix.title".into(), json!("Same"));
	let nothing = Resolved {
		folder: PathBuf::new(),
		kit: None,
		defaults: values.clone(),
		values,
		present: Default::default(),
		rows: Default::default(),
		refused: Vec::new(),
		unchecked_needs: Vec::new(),
	};
	let data = notices::render_changes(&nothing).unwrap();
	assert!(
		String::from_utf8_lossy(&data)
			.contains("This remix changes nothing: the disc is the base as it is.")
	);
}

fn source_of(n: &Notice, resolved: &Resolved, catalogue: &[Value]) -> Vec<u8> {
	let result = inventory::with_remix(&base_of(&n.kit), resolved).unwrap();
	notices::render_source(resolved, &n.info, &result, catalogue)
}

#[test]
fn source_in_its_three_variants() {
	let n = notice_kit();
	for (variant, include) in [
		("none", &[][..]),
		("some", &["reactos"][..]),
		("all", &["reactos", "winevdm", "wine-gecko"][..]),
	] {
		let resolved = remix_of(&n, "sunset", Some(include));
		assert_eq!(notices::packaging(&resolved, &catalogue()), variant);
		let data = source_of(&n, &resolved, &catalogue());
		check_text(&data);
		assert!(String::from_utf8_lossy(&data).contains("Written offer"));
		let squashed = flat(&data);
		if variant == "none" {
			assert!(squashed.contains("No source archives are packaged"));
		} else {
			assert!(String::from_utf8_lossy(&data).contains("source/reactos-abababab.tar"));
			assert_eq!(
				squashed.contains("The rest are not packaged"),
				variant == "some"
			);
		}
		assert!(
			data == golden(&format!("source-{variant}-sunset.txt")),
			"{variant}"
		);
	}
}

#[test]
fn every_file_source_txt_names_is_one_remix_sources_writes() {
	let n = notice_kit();
	for include in [&["reactos", "winevdm", "wine-gecko"][..], &["reactos"][..]] {
		let resolved = remix_of(&n, "sunset", Some(include));
		let data = String::from_utf8(source_of(&n, &resolved, &catalogue())).unwrap();
		let mut named: Vec<String> = Vec::new();
		let mut rest = data.as_str();
		while let Some(at) = rest.find("source/") {
			let tail = &rest[at + 7..];
			let end = tail.find(char::is_whitespace).unwrap();
			named.push(tail[..end].to_string());
			rest = &tail[end..];
		}
		named.sort();
		named.dedup();
		let mut written: Vec<String> = catalogue()
			.iter()
			.filter(|entry| include.contains(&entry["id"].as_str().unwrap()))
			.filter_map(notices::packaged_name)
			.collect();
		written.sort();
		assert_eq!(named, written);
	}
}

#[test]
fn a_source_not_yet_measured_is_not_given_a_file_name() {
	let n = notice_kit();
	let resolved = remix_of(&n, "sunset", Some(&["winevdm"]));
	let data = source_of(&n, &resolved, &catalogue());
	assert!(flat(&data).contains("named once its SHA-256 is measured"));
	assert!(!String::from_utf8_lossy(&data).contains("source/winevdm"));
}

#[test]
fn the_source_carries_the_remixers_contact() {
	let n = notice_kit();
	let result = base_of(&n.kit);
	let sunset = notices::render_source(&remix_of(&n, "sunset", None), &n.info, &result, &[]);
	assert!(String::from_utf8_lossy(&sunset).contains("scott@example.invalid"));
	let minimal = notices::render_source(&remix_of(&n, "minimal", None), &n.info, &result, &[]);
	assert!(!String::from_utf8_lossy(&minimal).contains("contact"));
}

#[test]
fn credits_name_every_wallpaper() {
	let n = notice_kit();
	let resolved = remix_of(&n, "sunset", None);
	let result = inventory::with_remix(&base_of(&n.kit), &resolved).unwrap();
	let data = notices::render_credits(&resolved, &result, Some(&n.base_info));
	check_text(&data);
	for name in ["Dusk", "Ember", "Lake"] {
		assert!(
			String::from_utf8_lossy(&data).contains(&format!("* {name}:")),
			"{name}"
		);
	}
	assert!(
		flat(&data).contains(
			"Lake: added by Scott Morris, licence not declared, from wallpapers/lake.jpg"
		)
	);
	assert!(data == golden("credits-sunset.txt"));
}

#[test]
fn non_ascii_text_becomes_ascii() {
	let n = notice_kit();
	assert_eq!(
		notices::ascii_text("Caf\u{e9} \u{2014} \u{65e5}\u{672c}"),
		"Cafe - ??"
	);
	let target = n.root_path.join("accent");
	copy_tree(&fixtures().join("remixes/minimal"), &target);
	let body = std::fs::read_to_string(target.join("remix.toml"))
		.unwrap()
		.replace("Plain", "Caf\u{e9}");
	std::fs::write(target.join("remix.toml"), body).unwrap();
	let data = notices::render_readme(&resolve(&n.kit, &target), &n.info).unwrap();
	assert!(data.is_ascii());
	assert!(String::from_utf8_lossy(&data).contains("Cafe"));
}

#[test]
fn the_tar_of_the_kit_min_files_is_the_one_python_wrote() {
	// `tests/r4-golden/kit-min.tar` was written by `tarfile` in USTAR format from these members.
	let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
	for name in ["kit.json", "base.json"] {
		files.insert(
			name.into(),
			std::fs::read(fixtures().join("kit-min").join(name)).unwrap(),
		);
	}
	files.insert("notices/LICENSES/COPYING".into(), b"copying\n".to_vec());
	files.insert("notices/README-AFTERGLOW.txt".into(), Vec::new());
	files.insert(
		format!("{}/{}", "d".repeat(120), "f".repeat(60)),
		b"long name\n".to_vec(),
	);
	files.insert("n\u{e9}.txt".into(), "caf\u{e9}\n".as_bytes().to_vec());
	files.insert("x".repeat(100), vec![b'x'; 513]);
	let golden = repo().join("crates/remix-engine/tests/r4-golden/ustar.tar");
	let made = kitmod::tar_bytes(&files).unwrap();
	if let Some(dir) = std::env::var_os("R4_DUMP") {
		std::fs::write(std::path::Path::new(&dir).join("ustar-rs.tar"), &made).unwrap();
	}
	assert!(
		made == std::fs::read(&golden).expect("the golden is committed"),
		"the tar differs from {}",
		golden.display()
	);
}

// ---- the proxy disc (local only) ---------------------------------------------------------------------------------------------------

/// The kit of the 65534646 proxy disc (`REMIX_PROXY_KIT`), whose trees the goldens were made from.
fn proxy_kit() -> PathBuf {
	std::env::var_os("REMIX_PROXY_KIT")
		.map(PathBuf::from)
		.filter(|path| path.is_file())
		.expect("REMIX_PROXY_KIT names the kit of the proxy disc")
}

#[test]
#[ignore = "needs the proxy disc's kit (REMIX_PROXY_KIT)"]
fn the_proxy_inventory_has_empty_coverage_problems() {
	let opened = Kit::open(&proxy_kit()).unwrap();
	let started = std::time::Instant::now();
	let result = base_with(&opened.path, None, None, None, None).unwrap();
	assert!(started.elapsed().as_secs() < 30);
	assert!(inventory::coverage(&result, &opened.disc_tree, &opened.cab_tree).is_empty());
	assert!(inventory::missing_texts(&result, &opened.disc_tree).is_empty());
	assert_eq!(result["from"], "table");
	let listed = ids(&result);
	for id in [
		"reactos",
		"afterglow-fork",
		"afterglow-themes",
		"afterglow-savers",
		"afterglow-ui-font",
		"wine-gecko",
		"winevdm",
		"droid",
	] {
		assert!(listed.contains(&id.to_string()), "{id}");
	}
	for id in ["afterglow-porchlight", "afterfetch"] {
		assert!(!listed.contains(&id.to_string()), "{id}");
	}
	assert_eq!(opened.disc_tree["files"].as_array().unwrap().len(), 1320);
	assert_eq!(opened.cab_tree["files"].as_array().unwrap().len(), 1108);
	let by_id: BTreeMap<String, &Value> = result["components"]
		.as_array()
		.unwrap()
		.iter()
		.map(|c| (text(&c["id"]), c))
		.collect();
	let has = |id: &str, path: &str| list_has(&by_id[id]["paths"], path);
	assert!(has("winevdm", "C:/ReactOS/winevdm_setup.exe"));
	assert!(has("wine-gecko", "C:/ReactOS/wine_gecko-2.40-x86.msi"));
	assert_eq!(
		by_id["afterglow-ui-font"]["licence_texts"],
		json!(["OFL.txt"])
	);
	assert_eq!(
		by_id["afterglow-themes"]["version"],
		"e87157bfa56d8283baca9d34903506257d372501"
	);
	assert!(by_id["afterglow-themes"]["paths"].as_array().unwrap().len() > 100);
}

fn list_has(list: &Value, item: &str) -> bool {
	list.as_array().unwrap().iter().any(|entry| entry == item)
}

#[test]
#[ignore = "needs the proxy disc's kit (REMIX_PROXY_KIT)"]
fn the_notices_for_the_proxy_kit() {
	let root = folder();
	let kit = proxy_kit();
	let opened = Kit::open(&kit).unwrap();
	let target = remix(root.path(), "sunset");
	let resolved = resolve(&kit, &target);
	let mut stems: Vec<String> = opened.disc_tree["files"]
		.as_array()
		.unwrap()
		.iter()
		.map(|entry| text(&entry["path"]))
		.filter(|path| path.starts_with("reactos/Web/Wallpaper/"))
		.map(|path| {
			let leaf = path.rsplit('/').next().unwrap().to_string();
			leaf.rsplit_once('.')
				.map_or(leaf.clone(), |(stem, _)| stem.to_string())
		})
		.collect();
	stems.sort();
	let names: Vec<Value> = stems.iter().map(|name| json!({"name": name})).collect();
	assert_eq!(names.len(), 20);
	let result =
		inventory::with_remix(&base_with(&kit, None, None, None, None).unwrap(), &resolved)
			.unwrap();
	assert!(canonical::dumps_bytes(&result, false) == golden("inventory-proxy.json"));
	let credits = notices::render_credits(&resolved, &result, Some(&json!({"wallpapers": names})));
	assert!(credits == golden("credits-proxy.txt"));
	// The golden was made with the fixture's `kit.json`, which names the fork's commit.
	let info: Value =
		serde_json::from_slice(&std::fs::read(fixtures().join("kit-min/kit.json")).unwrap())
			.unwrap();
	let source = notices::render_source(&resolved, &info, &result, &catalogue());
	assert!(source == golden("source-none-proxy.txt"));
}

#[test]
#[ignore = "needs the proxy disc's kit (REMIX_PROXY_KIT) and the fork's clone (REMIX_FORK_CHECKOUT)"]
fn the_checkout_and_the_table_agree_on_the_proxy_disc() {
	let kit = proxy_kit();
	let fork = PathBuf::from(std::env::var_os("REMIX_FORK_CHECKOUT").expect("REMIX_FORK_CHECKOUT"));
	let commit = "65534646eb6cc9f537c4d5b64d4a4278086bc17d";
	let root = folder();
	// A kit folder with the same trees whose fork commit is the disc's.
	let folder_kit = root.path().join("kit");
	std::fs::create_dir_all(&folder_kit).unwrap();
	for (name, data) in tar_files(&kit) {
		if ["kit.json", "disc-tree.json", "cab-tree.json", "base.json"].contains(&name.as_str()) {
			std::fs::write(folder_kit.join(name), data).unwrap();
		}
	}
	with_commit(&folder_kit, Some(commit));
	let from_table = base_with(&kit, None, None, None, None).unwrap();
	let from_checkout = base_with(&folder_kit, Some(&fork), None, None, None).unwrap();
	assert_eq!(from_checkout["from"], "checkout");
	let mut same = from_checkout.clone();
	same["from"] = json!("table");
	assert_eq!(same, from_table);
}
