// Helpers WP-RMX-R4's integration tests share: the inventory tests' synthetic kit (a port of `inventory_support.py`), a fork checkout,
// the committed goldens, a context to run commands in the test's own process and the answers a person would give.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code, missing_docs)]

#[path = "../r3_common/mod.rs"]
pub mod r3_common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use remix_engine::commands::Context;
use remix_engine::core::canonical;
use remix_engine::disc::disctree;
use remix_engine::host::memory::Memory;
use remix_engine::kit::kit::Prompt;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub use r3_common::{PUBLISHER, Tree, copy_tree, disc_tools, fixtures, repo, synthetic_disc};

/// The goldens of the notices, read in place.
pub fn golden_dir() -> PathBuf {
	repo().join("engine/tests/golden/notices")
}

/// The committed golden `name`. A text golden is returned with CRLF line ends whatever git's `text=auto` made of the file, because
/// the notices are CRLF.
pub fn golden(name: &str) -> Vec<u8> {
	let bytes = std::fs::read(golden_dir().join(name)).expect("the golden is committed");
	if name.ends_with(".txt") {
		let mut out = Vec::with_capacity(bytes.len() + 64);
		let mut at = 0;
		while at < bytes.len() {
			match bytes[at] {
				b'\r' if bytes.get(at + 1) == Some(&b'\n') => {
					out.extend(b"\r\n");
					at += 2;
				}
				b'\n' => {
					out.extend(b"\r\n");
					at += 1;
				}
				other => {
					out.push(other);
					at += 1;
				}
			}
		}
		out
	} else {
		bytes
	}
}

/// A context for running a command in this process, with `work` as its work folder.
pub fn context(work: &Path) -> Context {
	std::fs::create_dir_all(work).unwrap();
	Context::process(work.to_path_buf(), Arc::new(Memory::new()))
}

/// What a person would answer, and whether they are at a terminal.
pub struct Script {
	pub terminal: bool,
	pub answers: Vec<String>,
	pub asked: Vec<String>,
}

impl Script {
	pub fn new(terminal: bool, answers: &[&str]) -> Self {
		Self {
			terminal,
			answers: answers.iter().map(|text| text.to_string()).collect(),
			asked: Vec::new(),
		}
	}
}

impl Prompt for Script {
	fn is_terminal(&self) -> bool {
		self.terminal
	}

	fn ask(&mut self, question: &str) -> Option<String> {
		self.asked.push(question.to_string());
		if self.answers.is_empty() {
			None
		} else {
			Some(self.answers.remove(0))
		}
	}
}

pub fn sha256(data: &[u8]) -> String {
	hex::encode(Sha256::digest(data))
}

/// What a kit's tree has beyond the fixture: savers, a font and the optional files a fork disc carries.
pub const EXTRA_DISC: [(&str, &[u8]); 7] = [
	("reactos/system32/AGLOGON.SCR", b"saver\n"),
	("reactos/Fonts/aglui.ttf", b"font\n"),
	("reactos/Fonts/DroidSansFallback.ttf", b"droid\n"),
	("LICENSES/OFL.txt", b"ofl\n"),
	("LICENSES/LICENSE-APACHE", b"apache\n"),
	("LICENSES/LICENSE-MIT", b"mit\n"),
	("i386/reactos.cab", b"not a real cabinet\n"),
];

/// `(name, directory)` and bytes of the cabinet's extra members.
pub const EXTRA_CAB: [((&str, &str), &[u8]); 5] = [
	(("winevdm_setup.exe", ""), b"vdm\n"),
	(("wine_gecko-2.40-x86.msi", ""), b"gecko\n"),
	(("DroidSansFallback.ttf", "Fonts"), b"droid\n"),
	(("NOTICE_for_Droid_Font.txt", ""), b"notice\n"),
	(("AGLOGON.SCR", "system32"), b"saver\n"),
];

/// The catalogue the notices tests render `SOURCE.txt` from.
pub fn catalogue() -> Vec<Value> {
	vec![
		json!({"id": "reactos", "name": "ReactOS 0.4.16", "url": "https://example.invalid/reactos-822e8647.tar", "sha256": "ab".repeat(32), "size": 100, "fetchable": true}),
		json!({"id": "winevdm", "name": "WineVDM", "url": "https://example.invalid/winevdm-bc73d62b.tar", "sha256": null, "size": null, "fetchable": true}),
		json!({"id": "wine-gecko", "name": "Wine Gecko 2.40", "url": "https://example.invalid/wine-mozilla-2.40-src.tar.bz2", "sha256": "cd".repeat(32), "size": 2048, "fetchable": true}),
	]
}

/// A kit folder for the synthetic fork: the fixture's tree, `EXTRA_DISC` and `extra_disc`, and a cabinet listing of `EXTRA_CAB`,
/// `extra_cab` and two files. The tree is in `folder/tree` and the kit in `folder/kit`.
pub fn make_kit(
	folder: &Path,
	extra_disc: &[(&str, &[u8])],
	extra_cab: &[((&str, &str), &[u8])],
) -> PathBuf {
	let tree = folder.join("tree");
	copy_tree(&fixtures().join("synthetic-fork"), &tree);
	for (path, data) in EXTRA_DISC.iter().chain(extra_disc) {
		let target = tree.join(path);
		std::fs::create_dir_all(target.parent().unwrap()).unwrap();
		std::fs::write(target, data).unwrap();
	}
	let kit = folder.join("kit");
	std::fs::create_dir_all(&kit).unwrap();
	for name in ["kit.json", "base.json"] {
		std::fs::copy(fixtures().join("kit-min").join(name), kit.join(name)).unwrap();
	}
	let mut members: BTreeMap<(String, String), Vec<u8>> = BTreeMap::new();
	members.insert(("hello.txt".into(), String::new()), b"hello\n".to_vec());
	members.insert(("world.txt".into(), String::new()), b"world\n".to_vec());
	for ((name, dir), data) in EXTRA_CAB.iter().chain(extra_cab) {
		members.insert((name.to_string(), dir.to_string()), data.to_vec());
	}
	let files: Vec<Value> = members
		.iter()
		.map(|((name, dir), data)| {
			json!({"name": name, "dir_id": 1, "dir": dir, "size": data.len(), "sha256": sha256(data)})
		})
		.collect();
	let disc = disctree::document(&tree).unwrap();
	std::fs::write(
		kit.join("disc-tree.json"),
		canonical::dumps_bytes(&disc, false),
	)
	.unwrap();
	let cabinet = json!({"schema": 1, "cabinet": "i386/reactos.cab", "sha256": "0".repeat(64), "files": files});
	std::fs::write(
		kit.join("cab-tree.json"),
		canonical::dumps_bytes(&cabinet, false),
	)
	.unwrap();
	kit
}

/// The kit folder's `disc-tree.json` and `cab-tree.json`.
pub fn trees(kit: &Path) -> (Value, Value) {
	let read =
		|name: &str| serde_json::from_slice(&std::fs::read(kit.join(name)).unwrap()).unwrap();
	(read("disc-tree.json"), read("cab-tree.json"))
}

/// Whether `git` is on this host (the tests that make a checkout skip without it).
pub fn have_git() -> bool {
	Command::new("git")
		.arg("--version")
		.output()
		.is_ok_and(|output| output.status.success())
}

fn git(repository: &Path, args: &[&str]) -> String {
	let output = Command::new("git")
		.arg("-C")
		.arg(repository)
		.args(args)
		.env("GIT_AUTHOR_NAME", "t")
		.env("GIT_AUTHOR_EMAIL", "t@example.invalid")
		.env("GIT_COMMITTER_NAME", "t")
		.env("GIT_COMMITTER_EMAIL", "t@example.invalid")
		.env("GIT_AUTHOR_DATE", "2023-11-14T22:13:20+0000")
		.env("GIT_COMMITTER_DATE", "2023-11-14T22:13:20+0000")
		.env(
			"GIT_CONFIG_GLOBAL",
			if cfg!(windows) { "NUL" } else { "/dev/null" },
		)
		.env(
			"GIT_CONFIG_SYSTEM",
			if cfg!(windows) { "NUL" } else { "/dev/null" },
		)
		.output()
		.expect("git runs");
	assert!(
		output.status.success(),
		"git {args:?}: {}",
		String::from_utf8_lossy(&output.stderr)
	);
	String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// The inventory tests' fork checkout: a git repository `folder/fork` with the art provenance (one file of sha `art_sha`), the savers,
/// the font, the optional files and the apps, and its commit.
pub fn fork_checkout(folder: &Path, art_sha: &str) -> (PathBuf, String) {
	let repository = folder.join("fork");
	let assets = repository.join("assets/afterglow");
	std::fs::create_dir_all(&assets).unwrap();
	std::fs::create_dir_all(repository.join("docs/disc")).unwrap();
	std::fs::write(
		repository.join("docs/disc/README-AFTERGLOW.txt"),
		std::fs::read(fixtures().join("synthetic-fork/README-AFTERGLOW.txt")).unwrap(),
	)
	.unwrap();
	let provenance = json!({
		"source": {"repo": "liminal-hq/afterglow-themes", "commit": "e".repeat(40)},
		"files": [{
			"path": "media/wallpapers/Dusk.bmp",
			"sha256": art_sha,
			"licence": "Apache-2.0 OR MIT",
			"module_licence": "GPL-2.0-or-later",
		}],
	});
	std::fs::write(assets.join("art-provenance.json"), provenance.to_string()).unwrap();
	std::fs::write(
		assets.join("savers.toml"),
		format!(
			"[source]\nrepo = \"liminal-hq-labs/afterglow-savers\"\ncommit = \"{}\"\n[[file]]\nname = \"AGLOGON.SCR\"\n",
			"5".repeat(40)
		),
	)
	.unwrap();
	std::fs::write(
		assets.join("fonts.toml"),
		"[source]\nurl = \"https://example.invalid/Selawik.zip\"\nversion = \"9.9\"\n[[font]]\nfile = \"media/fonts/aglui.ttf\"\n",
	)
	.unwrap();
	std::fs::write(
		assets.join("optional.toml"),
		"[[file]]\nname = \"winevdm_setup.exe\"\nsource = \"https://example.invalid/otvdm\"\n",
	)
	.unwrap();
	std::fs::write(
		assets.join("apps.toml"),
		format!(
			"[source.porchlight]\nrepo = \"liminal-hq-labs/afterglow-porchlight\"\ncommit = \"{}\"\n[[file]]\nsource = \"porchlight\"\nname = \"AGPORCH.EXE\"\n",
			"7".repeat(40)
		),
	)
	.unwrap();
	git(&repository, &["init", "-q", "."]);
	git(&repository, &["add", "."]);
	git(&repository, &["commit", "-q", "-m", "fork"]);
	let commit = git(&repository, &["rev-parse", "HEAD"]);
	(repository, commit)
}

/// The `git status --porcelain` of a checkout.
pub fn porcelain(repository: &Path) -> String {
	git(repository, &["status", "--porcelain"])
}

/// Sets `fork.commit` in the kit folder's `kit.json`.
pub fn with_commit(kit: &Path, commit: Option<&str>) {
	let mut info: Value =
		serde_json::from_slice(&std::fs::read(kit.join("kit.json")).unwrap()).unwrap();
	info["fork"]["commit"] = commit.map_or(Value::Null, |text| json!(text));
	std::fs::write(kit.join("kit.json"), info.to_string()).unwrap();
}

/// A copy of a remix fixture in `folder/name`.
pub fn remix(folder: &Path, name: &str) -> PathBuf {
	let target = folder.join(name);
	copy_tree(&fixtures().join("remixes").join(name), &target);
	target
}
