// Tests for the installed-disk check and for the whole test boot against the fake QEMU.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `test_verify_disk.py`, `test_trim_verify.py` and the `remix-verify` half of `test_vm_stages.py`. The disks are FAT32
//! images the test kit makes with mtools, so these tests skip where mtools is not installed; the tests of the stages and the
//! driver, which need none, run everywhere.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use remix_engine_testkit::fat::{fat_image, put};
use remix_engine_testkit::regf::{Key as Node, binary, build_hive, dword, expand, key, multi, sz};
use remix_engine_testkit::{bin_path, tools_or_skip};
use serde_json::{Value, json};

use super::mtools::{FatImage, PARTITION_OFFSET};
use super::procinfo::{SystemHost, VmHost};
use super::stages::{HostAccel, Timeouts};
use super::stages_tests::{logon_steps, quick, script};
use super::verify::{check_disk, expected_nonce, link_target, nonce, trim_problem, value_text};
use crate::commands::Context;
use crate::commands::remix_verify::{VerifyOptions, locate, verify};
use crate::core::errors::EngineError;
use crate::core::hashing::{sha256_bytes, sha256_file};
use crate::host::accel::Accel;
use crate::host::locks::PathLock;
use crate::host::memory::Memory;
use crate::host::process::SystemRunner;
use crate::host::tools::Tools;

const MTOOLS: [&str; 5] = ["mformat", "mcopy", "mmd", "mdir", "mtype"];
const LOCK: &str = "a";
const KIT: &str = "b";

fn lock() -> String {
	LOCK.repeat(64)
}
fn kit() -> String {
	KIT.repeat(64)
}
fn nonce_of() -> String {
	nonce(&lock(), &kit())
}

fn fat(image: &Path) -> FatImage {
	FatImage::new(
		image,
		PARTITION_OFFSET,
		Arc::new(SystemRunner::default()),
		Tools::process(),
	)
}

fn record(
	hive: &str,
	root: &str,
	path: &str,
	name: &str,
	kind: &str,
	data: &str,
	source: &str,
) -> Value {
	json!({"hive": hive, "root": root, "key": path, "name": name, "type": kind, "data": data, "source": source})
}

const DESKTOP: &str = "Control Panel\\Desktop";

fn payload() -> Value {
	json!({
		"base": {"kit_sha256": kit()},
		"lock": {"sha256": lock()},
		"install": {
			"files": [
				{"path": "ReactOS/REMIX-README.txt", "sha256": sha256_bytes(b"readme")},
				{"path": "ReactOS/Web/Wallpaper/Lake.bmp", "sha256": sha256_bytes(b"the right bytes")},
				{"path": "Quill/QUILL.EXE", "sha256": sha256_bytes(b"quill")},
			],
			"registry": [
				record("default-user", "HKCU", DESKTOP, "FontSmoothingType", "REG_DWORD", "2", "schema"),
				record("default-user", "HKCU", DESKTOP, "Wallpaper", "REG_SZ", "C:\\Lake.bmp", "schema"),
				record("machine", "HKLM", "Software\\Remix\\Settings", "Path", "REG_EXPAND_SZ", "%SystemRoot%\\Remix", "schema"),
				record("machine", "HKLM", "Software\\Remix\\Settings", "Blob", "REG_BINARY", "0a0b", "schema"),
				record("machine", "HKLM", "Software\\Remix\\Settings", "List", "REG_MULTI_SZ", "one\ntwo", "schema"),
				record("machine", "HKLM", "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce", "RemixSetup", "REG_EXPAND_SZ", "x", "first-logon"),
				record("classes", "HKCR", ".remix", "", "REG_SZ", "remixfile", "schema"),
			],
		},
	})
}

fn desktop_hive(smoothing: u32) -> Vec<u8> {
	build_hive(vec![(
		"Control Panel",
		key(
			vec![],
			vec![(
				"Desktop",
				key(
					vec![
						("FontSmoothingType", dword(smoothing)),
						("Wallpaper", sz("C:\\Lake.bmp")),
					],
					vec![],
				),
			)],
		),
	)])
}

fn machine_hive() -> Vec<u8> {
	build_hive(vec![
		(
			"Remix",
			key(
				vec![],
				vec![(
					"Settings",
					key(
						vec![
							("Path", expand("%SystemRoot%\\Remix")),
							("Blob", binary(&[0x0a, 0x0b])),
							("List", multi(&["one", "two"])),
						],
						vec![],
					),
				)],
			),
		),
		(
			"Classes",
			key(
				vec![],
				vec![(".remix", key(vec![("", sz("remixfile"))], vec![]))],
			),
		),
	])
}

fn disk(
	dir: &Path,
	first_user_hive: Option<Vec<u8>>,
	log: Option<&str>,
	done: Option<&str>,
) -> PathBuf {
	let image = dir.join("disk.img");
	fat_image(&image, 16);
	put(&image, "ReactOS/REMIX-README.txt", b"readme", dir);
	put(
		&image,
		"ReactOS/Web/Wallpaper/Lake.bmp",
		b"the wrong bytes",
		dir,
	);
	put(
		&image,
		"ReactOS/system32/config/SOFTWARE",
		&machine_hive(),
		dir,
	);
	put(
		&image,
		"Documents and Settings/Default User/NTUSER.DAT",
		&desktop_hive(2),
		dir,
	);
	put(
		&image,
		"Documents and Settings/All Users/placeholder.txt",
		b"x",
		dir,
	);
	put(
		&image,
		"Documents and Settings/Administrator/NTUSER.DAT",
		&first_user_hive.unwrap_or_else(|| desktop_hive(1)),
		dir,
	);
	if let Some(log) = log {
		put(&image, "ReactOS/Remix/remix.log", log.as_bytes(), dir);
	}
	if let Some(done) = done {
		put(&image, "ReactOS/Remix/remix.done", done.as_bytes(), dir);
	}
	image
}

fn log_text() -> String {
	let n = nonce_of();
	format!("remix: start {n}\r\nremix: status shortcut-01 {n} 0\r\nremix: done {n}\r\n")
}

#[test]
fn the_nonce_is_the_builds() {
	// The same sixteen digits the Python engine derives from the same two hashes.
	assert_eq!(nonce_of().len(), 16);
	assert_eq!(expected_nonce(&payload()), nonce_of());
	assert_eq!(
		nonce_of(),
		sha256_bytes(format!("{}\n{}\n", lock(), kit()).as_bytes())[..16]
	);
}

#[test]
fn files_and_registry_are_checked_against_the_payload() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = disk(
		dir.path(),
		None,
		Some(&log_text()),
		Some(&format!("{}\r\n", nonce_of())),
	);
	let result = check_disk(&fat(&image), &payload()).unwrap();
	assert_eq!(result.files["checked"], 3);
	assert_eq!(result.files["missing"], json!(["Quill/QUILL.EXE"]));
	assert_eq!(
		result.files["different"],
		json!([{"path": "ReactOS/Web/Wallpaper/Lake.bmp", "expected": sha256_bytes(b"the right bytes"), "found": sha256_bytes(b"the wrong bytes")}])
	);
	// The first-logon RunOnce is consumed by the logon and not checked.
	assert_eq!(result.registry["checked"], 6);
	assert_eq!(
		result.registry["different"],
		json!([{"hive": "first-user", "key": DESKTOP, "name": "FontSmoothingType", "expected": "2", "found": "1"}])
	);
	assert_eq!(result.users, ["Administrator"]);
}

#[test]
fn a_matching_first_user_hive_is_clean() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = disk(dir.path(), Some(desktop_hive(2)), Some(&log_text()), None);
	let result = check_disk(&fat(&image), &payload()).unwrap();
	assert_eq!(result.registry["different"], json!([]));
}

#[test]
fn the_first_logon_log_and_marker_decide_done() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let image = disk(
		dir.path(),
		None,
		Some(&log_text()),
		Some(&format!("{}\r\n", nonce_of())),
	);
	let result = check_disk(&fat(&image), &payload()).unwrap();
	assert_eq!(
		result.first_logon,
		json!({"done": true, "actions": [{"id": "shortcut-01", "rc": 0}]})
	);
	let text = |name: &str| {
		result
			.logs
			.iter()
			.find(|(found, _)| found == name)
			.and_then(|(_, text)| text.clone())
	};
	assert_eq!(text("remix.done").unwrap().trim(), nonce_of());
	assert!(text("remix.log").unwrap().contains("remix: done"));
	for (suffix, done, wanted) in [("b", None, false), ("c", Some("0123456789abcdef"), false)] {
		let folder = dir.path().join(suffix);
		std::fs::create_dir_all(&folder).unwrap();
		let image = disk(&folder, None, Some(&log_text()), done);
		let result = check_disk(&fat(&image), &payload()).unwrap();
		assert_eq!(result.first_logon["done"], json!(wanted));
	}
}

#[test]
fn a_failed_action_keeps_its_code() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let n = nonce_of();
	let log = log_text().replace(&format!("shortcut-01 {n} 0"), &format!("shortcut-01 {n} 1"));
	let image = disk(dir.path(), None, Some(&log), Some(&n));
	let result = check_disk(&fat(&image), &payload()).unwrap();
	assert_eq!(
		result.first_logon["actions"],
		json!([{"id": "shortcut-01", "rc": 1}])
	);
}

#[test]
fn a_value_of_another_type_or_a_missing_hive_is_different() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let mut manifest = payload();
	manifest["install"] = json!({
		"files": [],
		"registry": [
			record("machine", "HKLM", "Software\\Remix\\Settings", "Path", "REG_SZ", "%SystemRoot%\\Remix", "x"),
			record("machine", "HKLM", "System\\CurrentControlSet\\Control", "X", "REG_DWORD", "1", "x"),
			record("machine", "HKLM", "Software\\Remix\\Settings", "Gone", "DELETE", "", "x"),
		],
	});
	let result = check_disk(&fat(&disk(dir.path(), None, None, None)), &manifest).unwrap();
	let different = result.registry["different"].as_array().unwrap();
	assert_eq!(different[0]["type"], "REG_SZ");
	assert_eq!(different[0]["found_type"], "REG_EXPAND_SZ");
	assert_eq!(different[1]["found"], Value::Null);
	assert!(different[1]["detail"].as_str().unwrap().contains("SYSTEM"));
	// The deleted value is absent, as it should be.
	assert_eq!(different.len(), 2);
}

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// Setup left `kbswitch.exe` in the Default User hive after the INF; the first-logon script deleted it from the first user's.
fn run_value_disk(dir: &Path) -> PathBuf {
	let tree = |entries: Vec<(&str, remix_engine_testkit::regf::Value)>| -> Vec<(&str, Node)> {
		vec![(
			"Software",
			key(
				vec![],
				vec![(
					"Microsoft",
					key(
						vec![],
						vec![(
							"Windows",
							key(
								vec![],
								vec![(
									"CurrentVersion",
									key(vec![], vec![("Run", key(entries, vec![]))]),
								)],
							),
						)],
					),
				)],
			),
		)]
	};
	let image = dir.join("disk.img");
	fat_image(&image, 16);
	put(
		&image,
		"Documents and Settings/Default User/NTUSER.DAT",
		&build_hive(tree(vec![("kbswitch.exe", sz("kbswitch.exe"))])),
		dir,
	);
	put(
		&image,
		"Documents and Settings/Administrator/NTUSER.DAT",
		&build_hive(tree(vec![])),
		dir,
	);
	image
}

#[test]
fn a_logon_file_deletion_of_a_run_value_is_checked_in_the_first_users_hive() {
	if !tools_or_skip(&MTOOLS) {
		return;
	}
	for (at_logon, different) in [(true, 0), (false, 1)] {
		let dir = tempfile::tempdir().unwrap();
		let mut row = record(
			"default-user",
			"HKCU",
			RUN,
			"kbswitch.exe",
			"DELETE",
			"",
			"reg/l.reg",
		);
		if at_logon {
			row["at_logon"] = json!(true);
		}
		let mut manifest = payload();
		manifest["install"] = json!({"files": [], "registry": [row]});
		let result = check_disk(&fat(&run_value_disk(dir.path())), &manifest).unwrap();
		assert_eq!(result.registry["checked"], 1);
		let found: Vec<(String, String)> = result.registry["different"]
			.as_array()
			.unwrap()
			.iter()
			.map(|d| {
				(
					d["hive"].as_str().unwrap().into(),
					d["name"].as_str().unwrap().into(),
				)
			})
			.collect();
		assert_eq!(found.len(), different);
		if different == 1 {
			assert_eq!(
				found[0],
				("default-user".to_string(), "kbswitch.exe".to_string())
			);
		}
	}
}

#[test]
fn registry_values_read_as_the_manifest_writes_them() {
	use super::hive::RegistryValue;
	let value = |kind, data: &[u8]| RegistryValue {
		name: String::new(),
		kind,
		data: data.to_vec(),
	};
	assert_eq!(value_text(&value(4, &7u32.to_le_bytes())), "7");
	assert_eq!(value_text(&value(4, &[1, 2])), "0102");
	assert_eq!(value_text(&value(3, &[0x0a, 0x0b])), "0a0b");
	assert_eq!(value_text(&value(0x0b, &[1])), "01");
}

// ---------------------------------------------------------------------------------------------------------------------------
// The trim

const START: &str = "Documents and Settings/Default User/Start Menu/Programs";

fn trim() -> Value {
	json!({
		"profile": "compact",
		"groups": ["games"],
		"removed": [{"path": "ReactOS/system32/sol.exe", "sha256": "0".repeat(64), "size": 1, "component": "reactos"}],
		"absent": ["ReactOS/system32/gecko"],
		"registry_removed": [{"hive": "machine", "key": "SOFTWARE\\Remix\\Old", "name": ""}],
	})
}

fn trim_payload() -> Value {
	json!({"base": {"kit_sha256": kit()}, "lock": {"sha256": lock()}, "install": {"files": [], "registry": [], "trim": trim()}})
}

/// A shortcut whose LinkInfo block names `target` as its local path.
fn link(target: &str) -> Vec<u8> {
	let mut info = Vec::new();
	let base_offset = 28u32;
	let suffix_offset = base_offset + target.len() as u32 + 1;
	let size = suffix_offset + 1;
	for word in [size, 28, 1, 0, base_offset, 0, suffix_offset] {
		info.extend_from_slice(&word.to_le_bytes());
	}
	info.extend_from_slice(target.as_bytes());
	info.extend_from_slice(&[0, 0]);
	let mut data = vec![0u8; 0x4C];
	data[0] = 0x4C;
	data[0x14] = 2;
	data.extend(info);
	data
}

fn trim_disk(dir: &Path, dirty: bool) -> PathBuf {
	let image = dir.join("disk.img");
	fat_image(&image, 16);
	let leaf = |name: &str| key(vec![("", sz(name))], vec![]);
	let software = if dirty {
		build_hive(vec![(
			"Remix",
			key(vec![], vec![("Old", leaf("still here"))]),
		)])
	} else {
		build_hive(vec![("Remix", key(vec![], vec![("New", leaf("x"))]))])
	};
	put(&image, "ReactOS/system32/config/SOFTWARE", &software, dir);
	put(&image, "ReactOS/system32/notepad.exe", b"notepad", dir);
	put(
		&image,
		"Documents and Settings/Default User/NTUSER.DAT",
		&build_hive(vec![("X", key(vec![], vec![]))]),
		dir,
	);
	put(
		&image,
		&format!("{START}/Accessories/Notepad.lnk"),
		&link("C:\\ReactOS\\system32\\notepad.exe"),
		dir,
	);
	put(
		&image,
		"Documents and Settings/All Users/Desktop/Quill.lnk",
		&link("C:\\Quill\\QUILL32.EXE"),
		dir,
	);
	put(&image, "Quill/QUILL32.EXE", b"quill", dir);
	put(&image, &format!("{START}/Startup/.keep"), b"", dir);
	delete(&image, &format!("{START}/Startup/.keep"));
	if dirty {
		put(&image, "ReactOS/system32/sol.exe", b"cards", dir);
		put(&image, "ReactOS/system32/gecko/xul.dll", b"gecko", dir);
		put(
			&image,
			&format!("{START}/Games/Spider.lnk"),
			&link("C:\\ReactOS\\system32\\spider.exe"),
			dir,
		);
		put(&image, &format!("{START}/Communications/x.tmp"), b"x", dir);
		delete(&image, &format!("{START}/Communications/x.tmp"));
	}
	image
}

fn delete(image: &Path, name: &str) {
	let tool = remix_engine_testkit::find_tool("mdel").expect("mdel");
	let output = std::process::Command::new(tool)
		.env("MTOOLS_SKIP_CHECK", "1")
		.args([
			"-i",
			&remix_engine_testkit::fat::spec(image),
			&format!("::/{name}"),
		])
		.output()
		.unwrap();
	assert!(output.status.success());
}

#[test]
fn a_clean_disk_reports_nothing_and_counts_the_links_it_read() {
	if !tools_or_skip(&[&MTOOLS[..], &["mdel"]].concat()) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let found = check_disk(&fat(&trim_disk(dir.path(), false)), &trim_payload()).unwrap();
	let trim = found.trim.unwrap();
	for key in [
		"removed_present",
		"absent_present",
		"registry_present",
		"dangling_links",
		"empty_folders",
	] {
		assert_eq!(trim[key], json!([]), "{key}");
	}
	assert_eq!(trim["links_checked"], 2);
	assert_eq!(trim_problem(Some(&trim)), None);
}

#[test]
fn each_thing_the_trim_promised_is_found_when_it_is_still_there() {
	if !tools_or_skip(&[&MTOOLS[..], &["mdel"]].concat()) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let trim = check_disk(&fat(&trim_disk(dir.path(), true)), &trim_payload())
		.unwrap()
		.trim
		.unwrap();
	assert_eq!(trim["removed_present"], json!(["ReactOS/system32/sol.exe"]));
	assert_eq!(trim["absent_present"], json!(["ReactOS/system32/gecko"]));
	assert_eq!(
		trim["registry_present"],
		json!([{"hive": "machine", "key": "SOFTWARE\\Remix\\Old", "name": ""}])
	);
	assert_eq!(
		trim["dangling_links"],
		json!([{"link": format!("{START}/Games/Spider.lnk"), "target": "C:\\ReactOS\\system32\\spider.exe"}])
	);
	assert_eq!(
		trim["empty_folders"],
		json!([format!("{START}/Communications")])
	);
}

#[test]
fn a_payload_without_a_trim_is_not_checked_for_one() {
	if !tools_or_skip(&[&MTOOLS[..], &["mdel"]].concat()) {
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	let mut plain = trim_payload();
	plain["install"] = json!({"files": [], "registry": []});
	assert!(
		check_disk(&fat(&trim_disk(dir.path(), true)), &plain)
			.unwrap()
			.trim
			.is_none()
	);
}

#[test]
fn the_first_problem_is_said_in_words() {
	let clean = || json!({"removed_present": [], "absent_present": [], "registry_present": [], "dangling_links": [], "empty_folders": []});
	let with = |key: &str, value: Value| {
		let mut trim = clean();
		trim[key] = value;
		trim
	};
	let said = |trim: Value| trim_problem(Some(&trim)).unwrap();
	assert!(
		said(with("removed_present", json!(["a/b"])))
			.contains("1 file(s) the trim leaves off were installed")
	);
	assert!(
		said(with("absent_present", json!(["ReactOS/Installer"])))
			.contains("the install made ReactOS/Installer")
	);
	assert!(
		said(with("registry_present", json!([{"key": "K", "name": "N"}])))
			.contains("registry value")
	);
	assert!(
		said(with(
			"dangling_links",
			json!([{"link": "L", "target": "T"}])
		))
		.contains("point at a missing file")
	);
	assert!(said(with("empty_folders", json!(["F"]))).contains("Start menu folder"));
	assert_eq!(trim_problem(None), None);
}

#[test]
fn a_link_made_by_the_engine_and_one_made_by_reactos_both_give_their_target() {
	assert_eq!(
		link_target(&link("C:\\Quill\\QUILL32.EXE")).as_deref(),
		Some("C:\\Quill\\QUILL32.EXE")
	);
	let fixture = std::fs::read(
		remix_engine_testkit::repo_root().join("engine/tests/fixtures/trim/solitaire.lnk"),
	)
	.unwrap();
	assert_eq!(
		link_target(&fixture).as_deref(),
		Some("C:\\ReactOS\\system32\\sol.exe")
	);
}

#[test]
fn what_is_not_a_link_has_no_target() {
	for data in [
		Vec::new(),
		b"not a link".to_vec(),
		[vec![0x4c, 0, 0, 0], vec![0; 10]].concat(),
	] {
		assert_eq!(link_target(&data), None);
	}
}

// ---------------------------------------------------------------------------------------------------------------------------
// The whole test boot against the fake QEMU

struct Boot {
	_dir: tempfile::TempDir,
	options: VerifyOptions,
	context: Context,
	host: Arc<dyn VmHost>,
	script: PathBuf,
}

fn kvm_host() -> HostAccel {
	HostAccel {
		os: "linux",
		arch: "x86_64",
		available: Accel::Kvm,
	}
}

fn stage_folder(dir: &Path, lock_text: &[u8]) -> (PathBuf, PathBuf, PathBuf) {
	let remix = dir.join("remix");
	std::fs::create_dir_all(&remix).unwrap();
	std::fs::write(remix.join("remix.lock.json"), lock_text).unwrap();
	let stage = dir.join("stage");
	std::fs::create_dir_all(&stage).unwrap();
	std::fs::write(stage.join("x.install-cd.iso"), b"install cd").unwrap();
	std::fs::write(stage.join("x.iso"), b"published").unwrap();
	let lock = sha256_bytes(b"{\"remix\": \"lock\"}\n");
	let manifest = json!({
		"lock": {"sha256": lock},
		"base": {"kit_sha256": kit()},
		"install": {
			"files": [{"path": "ReactOS/REMIX-README.txt", "sha256": sha256_bytes(b"readme text")}],
			"registry": [record("default-user", "HKCU", DESKTOP, "FontSmoothingType", "REG_DWORD", "2", "x")],
			"first_logon": {"actions": [{"id": "shortcut-01", "what": "x"}]},
		},
	});
	std::fs::write(stage.join("x.payload.json"), manifest.to_string()).unwrap();
	(remix, stage, dir.join("out"))
}

/// The nonce of the stage folder's payload.
fn boot_nonce() -> String {
	nonce(&sha256_bytes(b"{\"remix\": \"lock\"}\n"), &kit())
}

fn boot_good() -> String {
	let n = boot_nonce();
	format!("remix: start {n}\r\nremix: status shortcut-01 {n} 0\r\nremix: done {n}\r\n")
}

/// The disk the fake text stage leaves behind: the payload's file, the hives and, optionally, the first-logon log.
fn installed_disk(dir: &Path, with_log: bool) -> PathBuf {
	let image = dir.join("installed.img");
	fat_image(&image, 16);
	let user = build_hive(vec![(
		"Control Panel",
		key(
			vec![],
			vec![(
				"Desktop",
				key(vec![("FontSmoothingType", dword(2))], vec![]),
			)],
		),
	)]);
	put(
		&image,
		"ReactOS/system32/config/SOFTWARE",
		&build_hive(vec![("Remix", key(vec![], vec![]))]),
		dir,
	);
	put(&image, "ReactOS/REMIX-README.txt", b"readme text", dir);
	put(
		&image,
		"Documents and Settings/Default User/NTUSER.DAT",
		&user,
		dir,
	);
	put(
		&image,
		"Documents and Settings/Admin/NTUSER.DAT",
		&user,
		dir,
	);
	if with_log {
		put(
			&image,
			"ReactOS/Remix/remix.log",
			boot_good().as_bytes(),
			dir,
		);
		put(
			&image,
			"ReactOS/Remix/remix.done",
			format!("{}\r\n", boot_nonce()).as_bytes(),
			dir,
		);
	}
	image
}

impl Boot {
	fn new(text: &str, gui: &str, logon: &str) -> Self {
		let dir = tempfile::tempdir().unwrap();
		let script = script(dir.path(), text, gui, logon);
		let (remix, stage, out) = stage_folder(dir.path(), b"{\"remix\": \"lock\"}\n");
		let kit_file = dir.path().join("kit.tar");
		std::fs::write(&kit_file, b"kit").unwrap();
		let mut options = VerifyOptions::new(&remix, &kit_file, &stage, &out);
		options.timing = quick();
		options.host_accel = Some(kvm_host());
		options.qemu = Some(bin_path("fake-qemu").display().to_string());
		let work = dir.path().join("work");
		let context = Context::process(work, Arc::new(Memory::new()));
		let host: Arc<dyn VmHost> = Arc::new(
			SystemHost::new(
				Arc::clone(&context.memory),
				Arc::new(SystemRunner::default()),
			)
			.with_env("FAKE_QEMU_SCRIPT", &script.display().to_string()),
		);
		Self {
			_dir: dir,
			options,
			context,
			host,
			script,
		}
	}

	/// A boot whose text stage leaves `installed` on the disk, and whose logon stage plays `serial`.
	fn installed(installed: &Path, serial: &str) -> Self {
		let text = format!(
			"[[\"disk\", {}], [\"exit\", 0]]",
			serde_json::to_string(&installed.display().to_string()).unwrap()
		);
		Self::new(&text, "[[\"exit\", 0]]", &logon_steps(serial))
	}

	fn run(&self) -> Result<crate::commands::remix_verify::VerifyResult, EngineError> {
		let _ = &self.script;
		verify(&self.options, &self.context, Arc::clone(&self.host), None)
	}

	fn report(&self) -> Value {
		serde_json::from_str(
			&std::fs::read_to_string(self.options.out.join("report.json")).unwrap(),
		)
		.unwrap()
	}
}

fn boot_with_disk(serial: &str, with_log: bool) -> Option<(Boot, PathBuf)> {
	if !tools_or_skip(&MTOOLS) {
		return None;
	}
	let staging = tempfile::tempdir().unwrap().keep();
	let installed = installed_disk(&staging, with_log);
	Some((Boot::installed(&installed, serial), staging))
}

#[test]
fn a_good_boot_verifies_and_writes_the_report_and_logs() {
	let Some((boot, staging)) = boot_with_disk(&boot_good(), true) else {
		return;
	};
	let outcome = boot.run().unwrap();
	let report = boot.report();
	assert!(outcome.error.is_none(), "{:?}", outcome.error);
	assert_eq!(report["outcome"], "verified");
	assert!(report.get("error").is_none());
	assert_eq!(report["nonce"], boot_nonce());
	assert_eq!(
		report["iso_sha256"],
		sha256_file(&boot.options.stage.join("x.iso")).unwrap()
	);
	let ids: Vec<(String, String)> = report["stages"]
		.as_array()
		.unwrap()
		.iter()
		.map(|s| {
			(
				s["id"].as_str().unwrap().into(),
				s["outcome"].as_str().unwrap().into(),
			)
		})
		.collect();
	assert_eq!(
		ids,
		[
			("boot_install".into(), "ok".into()),
			("boot_logon".into(), "ok".into())
		]
	);
	assert_eq!(
		report["first_logon"],
		json!({"done": true, "actions": [{"id": "shortcut-01", "rc": 0}]})
	);
	assert_eq!(
		report["files"],
		json!({"checked": 1, "missing": [], "different": []})
	);
	assert_eq!(report["registry"], json!({"checked": 1, "different": []}));
	assert_eq!(report["qemu"]["version"], "9.9.9");
	let out = &boot.options.out;
	let desktop = report["screenshots"]
		.as_array()
		.unwrap()
		.iter()
		.find(|shot| shot["path"] == "screenshots/desktop.png")
		.unwrap();
	assert_eq!(desktop["stage"], "boot_logon");
	assert_eq!(
		desktop["sha256"],
		sha256_file(&out.join("screenshots/desktop.png")).unwrap()
	);
	assert!(
		std::fs::read_to_string(out.join("serial.txt"))
			.unwrap()
			.contains("remix: done")
	);
	assert!(
		!std::fs::read_to_string(out.join("serial.txt"))
			.unwrap()
			.contains('\r')
	);
	assert!(
		std::fs::read_to_string(out.join("remix.log"))
			.unwrap()
			.contains("remix: done")
	);
	assert!(
		std::fs::read_to_string(out.join("qemu.log"))
			.unwrap()
			.contains("-no-reboot")
	);
	// The disk is deleted unless it is kept.
	assert_eq!(
		std::fs::read_dir(boot.context.work.join("vm"))
			.unwrap()
			.count(),
		0
	);
	let _ = std::fs::remove_dir_all(staging);
}

#[test]
fn the_disk_is_kept_on_request() {
	let Some((mut boot, staging)) = boot_with_disk(&boot_good(), true) else {
		return;
	};
	boot.options.keep_disk = true;
	let outcome = boot.run().unwrap();
	let disk = outcome.disk.unwrap();
	assert!(
		disk.is_file()
			&& disk.parent().unwrap().parent() == Some(boot.context.work.join("vm").as_path())
	);
	let _ = std::fs::remove_dir_all(staging);
}

#[test]
fn a_wrong_nonce_fails_the_run_and_still_writes_the_report() {
	let bad = boot_good().replace(&boot_nonce(), "0123456789abcdef");
	let Some((boot, staging)) = boot_with_disk(&bad, true) else {
		return;
	};
	let outcome = boot.run().unwrap();
	let error = outcome.error.unwrap();
	assert_eq!(error.code, "logon.failed");
	assert!(error.message.contains("0123456789abcdef"));
	let report = boot.report();
	assert_eq!(
		(report["outcome"].as_str(), report["error"].as_str()),
		(Some("failed"), Some("logon.failed"))
	);
	let _ = std::fs::remove_dir_all(staging);
}

#[test]
fn a_missing_done_and_a_nonzero_status_fail_the_run() {
	let n = boot_nonce();
	let Some((boot, staging)) = boot_with_disk(
		&boot_good().replace(&format!("remix: done {n}\r\n"), ""),
		false,
	) else {
		return;
	};
	assert!(
		boot.run()
			.unwrap()
			.error
			.unwrap()
			.message
			.contains("never wrote")
	);
	let _ = std::fs::remove_dir_all(staging);
	let Some((boot, staging)) = boot_with_disk(
		&boot_good().replace(&format!("{n} 0"), &format!("{n} 2")),
		false,
	) else {
		return;
	};
	assert!(
		boot.run()
			.unwrap()
			.error
			.unwrap()
			.message
			.contains("shortcut-01")
	);
	let _ = std::fs::remove_dir_all(staging);
}

#[test]
fn a_disk_that_differs_from_the_payload_fails_with_the_difference_named() {
	let Some((boot, staging)) = boot_with_disk(&boot_good(), true) else {
		return;
	};
	let path = boot.options.stage.join("x.payload.json");
	let mut manifest: Value =
		serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
	manifest["install"]["files"][0]["sha256"] = json!("0".repeat(64));
	std::fs::write(&path, manifest.to_string()).unwrap();
	let outcome = boot.run().unwrap();
	let error = outcome.error.unwrap();
	assert!(error.message.contains("differ") && error.message.contains("REMIX-README"));
	assert_eq!(
		outcome.report["files"]["different"][0]["found"],
		sha256_bytes(b"readme text")
	);
	let _ = std::fs::remove_dir_all(staging);
}

#[test]
fn a_stale_install_cd_is_rebuilt() {
	let dir = tempfile::tempdir().unwrap();
	let (remix, stage, _) = stage_folder(dir.path(), b"{\"changed\": true}\n");
	let kit_file = dir.path().join("kit.tar");
	let mut options = VerifyOptions::new(&remix, &kit_file, &stage, &dir.path().join("out"));
	fn builder(
		_: &Path,
		_: &Path,
		stage: &Path,
		_: &Path,
	) -> Result<(PathBuf, PathBuf), EngineError> {
		Ok((stage.join("x.install-cd.iso"), stage.join("x.payload.json")))
	}
	// A builder that cannot build says so.
	options.build = crate::commands::remix_verify::no_builder;
	let error = locate(&options, dir.path()).unwrap_err();
	assert_eq!(error.code, "not-built");
	options.build = builder;
	let (cd, payload, published) = locate(&options, dir.path()).unwrap();
	assert_eq!(cd, stage.join("x.install-cd.iso"));
	assert_eq!(payload, stage.join("x.payload.json"));
	assert_eq!(published, Some(stage.join("x.iso")));
	// No install CD at all is rebuilt too; one that is current is left.
	std::fs::remove_file(stage.join("x.install-cd.iso")).unwrap();
	options.build = crate::commands::remix_verify::no_builder;
	assert_eq!(locate(&options, dir.path()).unwrap_err().code, "not-built");
	let (remix, stage, _) = stage_folder(&dir.path().join("fresh"), b"{\"remix\": \"lock\"}\n");
	let current = VerifyOptions::new(&remix, &kit_file, &stage, &dir.path().join("out"));
	assert_eq!(
		locate(&current, dir.path()).unwrap().0,
		stage.join("x.install-cd.iso")
	);
}

#[test]
fn a_second_run_is_refused_while_the_first_holds_the_lock() {
	let boot = Boot::new("[]", "[]", "[]");
	let locks = boot.context.work.join("locks");
	let _held = PathLock::new(locks.join("qemu.lock"), "another test boot")
		.acquire()
		.unwrap();
	let error = boot.run().unwrap_err();
	assert_eq!(error.code, "build.locked");
	assert!(error.message.contains("another test boot"));
}

#[test]
fn a_boot_that_cannot_use_hardware_is_refused_before_anything_starts() {
	let mut boot = Boot::new("[]", "[]", "[]");
	boot.options.host_accel = Some(HostAccel {
		os: "linux",
		arch: "x86_64",
		available: Accel::Tcg,
	});
	let error = boot.run().unwrap_err();
	assert_eq!(error.code, "kvm.absent");
	assert_eq!(
		std::fs::read_dir(boot.context.work.join("vm"))
			.unwrap()
			.count(),
		0
	);
}

#[test]
fn a_boot_that_hangs_in_the_first_stage_times_out_without_mtools() {
	let mut boot = Boot::new("[[\"serial\", \"booting\\n\"]]", "[]", "[]");
	boot.options.timeouts = Timeouts::all(1);
	let outcome = boot.run().unwrap();
	let error = outcome.error.unwrap();
	assert_eq!(error.code, "boot.timeout");
	let report = boot.report();
	assert_eq!(report["outcome"], "failed");
	assert_eq!(report["error"], "boot.timeout");
	assert_eq!(
		report["stages"],
		json!([{"id": "boot_install", "seconds": report["stages"][0]["seconds"], "outcome": "timeout"}])
	);
	assert!(
		boot.options
			.out
			.join("screenshots/text/timeout.png")
			.exists()
	);
}

#[test]
fn a_qemu_that_fails_in_the_first_stage_is_a_failed_report_without_mtools() {
	let boot = Boot::new("[[\"exit\", 3]]", "[]", "[]");
	let outcome = boot.run().unwrap();
	assert_eq!(outcome.error.unwrap().code, "logon.failed");
	assert_eq!(boot.report()["stages"][0]["outcome"], "qemu-error");
}

#[test]
fn a_stop_asked_for_ends_qemu_and_writes_no_report() {
	let boot = Boot::new("[[\"serial\", \"booting\\n\"]]", "[]", "[]");
	let signals = boot.context.signals.clone();
	let canceller = std::thread::spawn(move || {
		std::thread::sleep(std::time::Duration::from_millis(1200));
		signals.cancel();
	});
	let outcome = boot.run().unwrap();
	canceller.join().unwrap();
	assert!(outcome.cancelled && outcome.error.is_none());
	assert!(!boot.options.out.join("report.json").exists());
	assert!(boot.options.out.join("serial.txt").exists());
	assert_eq!(
		std::fs::read_dir(boot.context.work.join("vm"))
			.unwrap()
			.count(),
		0
	);
}
