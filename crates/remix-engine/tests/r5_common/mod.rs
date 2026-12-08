// Helpers WP-RMX-R5's integration tests share: the synthetic fork discs of the delta and trim tests (ports of `test_delta_support.py` and
// `trim_support.py`), and a remix folder written from a case.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code, missing_docs)]

use std::path::{Path, PathBuf};

use remix_engine::recipe::trim_data;
use remix_engine_testkit::disc::{PUBLISHER, build_tree, make_cabinet, write_iso};

/// The kit features the recipe tests offer.
pub const ALL_FEATURES: [&str; 8] = [
	"optional-droid",
	"optional-gecko",
	"optional-winevdm",
	"porchlight",
	"savers",
	"themes-10",
	"typography",
	"ui-font",
];

const DEBUG_LINE: &[u8] =
	b"SetupDebugOptions = \"/DEBUG /KDSERIAL /DEBUGPORT=COM1 /FIRSTCHANCE\"\r\n";
const REACTOS_INF: &[u8] = b"[Version]\r\nSignature = \"$Windows NT$\"\r\n\r\n[Directories]\r\n1 = \"\\\"\r\n2 = system32\r\n4 = Fonts\r\n5 = Web\\Wallpaper\r\n82 = Resources\\Themes\\Afterglow\r\n\r\n[SourceFiles]\r\nhello.txt=1\r\nworld.txt=1\r\n";
const THEME: &str = "; generated\r\n\r\n[Theme]\r\nDisplayName=Afterglow {name}\r\n\r\n[Control Panel\\Desktop]\r\nWallpaper=%SystemRoot%\\Web\\Wallpaper\\{name}.bmp\r\nTileWallpaper=0\r\nWallpaperStyle=10\r\n\r\n[VisualStyles]\r\nPath=%WINDIR%\\Resources\\Themes\\Afterglow\\afterglow.msstyles\r\nColorStyle={name}\r\nSize=Normal\r\n";

/// A small BMP of the given size.
pub fn bmp(width: u32, height: u32, bits: u16) -> Vec<u8> {
	let row = (width * 3).div_ceil(4) * 4;
	let mut pixels = Vec::new();
	for _ in 0..height {
		let mut line = Vec::new();
		for _ in 0..width {
			line.extend_from_slice(&[0x10, 0x20, 0x30]);
		}
		line.resize(row as usize, 0);
		pixels.extend(line);
	}
	let mut out = b"BM".to_vec();
	out.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
	out.extend_from_slice(&[0, 0, 0, 0]);
	out.extend_from_slice(&54u32.to_le_bytes());
	out.extend_from_slice(&40u32.to_le_bytes());
	out.extend_from_slice(&(width as i32).to_le_bytes());
	out.extend_from_slice(&(height as i32).to_le_bytes());
	out.extend_from_slice(&1u16.to_le_bytes());
	out.extend_from_slice(&bits.to_le_bytes());
	out.extend_from_slice(&0u32.to_le_bytes());
	out.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
	out.extend_from_slice(&2835i32.to_le_bytes());
	out.extend_from_slice(&2835i32.to_le_bytes());
	out.extend_from_slice(&0u32.to_le_bytes());
	out.extend_from_slice(&0u32.to_le_bytes());
	out.extend(pixels);
	out
}

fn write(tree: &Path, path: &str, data: &[u8]) {
	let target = tree.join(path);
	std::fs::create_dir_all(target.parent().unwrap()).unwrap();
	std::fs::write(target, data).unwrap();
}

/// The synthetic fork's tree with a debug line in `txtsetup.sif`, `Web\Wallpaper` in `reactos.inf`, two wallpapers and two links.
pub fn delta_tree(folder: &Path, name: &str) -> PathBuf {
	let work = folder.join(format!("cab-{name}"));
	std::fs::create_dir_all(&work).unwrap();
	let tree = build_tree(&folder.join(format!("tree-{name}")), &work, false, &[]);
	let txtsetup = tree.join("i386/txtsetup.sif");
	let mut data = std::fs::read(&txtsetup).unwrap();
	data.extend_from_slice(b"\r\n[SetupData]\r\n");
	data.extend_from_slice(DEBUG_LINE);
	data.push(b';');
	data.extend_from_slice(DEBUG_LINE);
	std::fs::write(&txtsetup, data).unwrap();
	write(&tree, "i386/reactos.inf", REACTOS_INF);
	for stem in ["Dusk", "Ember"] {
		write(
			&tree,
			&format!(
				"reactos/Resources/Themes/Afterglow/{}.theme",
				stem.to_lowercase()
			),
			THEME.replace("{name}", stem).as_bytes(),
		);
	}
	write(&tree, "reactos/Web/Wallpaper/Ember.bmp", &bmp(2, 2, 24));
	write(
		&tree,
		"Profiles/All Users/Desktop/Command Prompt.lnk",
		b"cmd link",
	);
	write(
		&tree,
		"Profiles/All Users/Desktop/Afterglow Read Me.lnk",
		b"readme link",
	);
	tree
}

// ---- the trim disc -------------------------------------------------------------------------------------------------------------------

const DIRECTORIES: [(i64, &str); 15] = [
	(1, "\"\\\""),
	(2, "system32"),
	(3, "system32\\drivers"),
	(4, "Fonts"),
	(6, "inf"),
	(16, "Resources\\Themes"),
	(18, "Resources\\Themes\\Lautus"),
	(45, "Web\\Wallpaper"),
	(62, "Resources\\Themes\\Modern"),
	(64, "Resources\\Themes\\Lunar"),
	(65, "Resources\\Themes\\Mizu"),
	(82, "Resources\\Themes\\Afterglow"),
	(83, "\"\\Program Files\\Afterglow\\Porchlight\""),
	(84, "\"\\Program Files\\Afterglow\\Porchlight\\images\""),
	(90, "Empty"),
];
const KEPT: [(&str, i64); 7] = [
	("iexplore.exe", 1),
	("explorer.exe", 1),
	("cmd.exe", 2),
	("notepad.exe", 2),
	("afterglow.msstyles", 82),
	("aglui.ttf", 4),
	("Dusk.bmp", 45),
];
const INFS: [(&str, i64); 3] = [
	("shortcuts.inf", 6),
	("rosapps_shortcuts.inf", 6),
	("syssetup.inf", 6),
];
const KEEPER: &str = "%SystemRoot%\\system32\\notepad.exe, %NOTEPAD_TITLE%, %NOTEPAD_DESC%, 0";
const GEORGIA: &str =
	"HKCU,\"Control Panel\\International\\Geo\",\"Nation\",0x00000000,\"Georgia\"";
const EMPTY_AFTER: [&str; 2] = ["GamesShortcuts", "CommunicationsShortcuts"];

fn utf16(lines: &[String]) -> Vec<u8> {
	let mut out = vec![0xff, 0xfe];
	let text = format!("{}\r\n", lines.join("\r\n"));
	out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
	out
}

fn entries() -> Vec<(String, i64)> {
	let data = trim_data::load();
	let mut rows: Vec<(String, i64)> = Vec::new();
	let mut add = |name: &str, id: i64| {
		if !rows.iter().any(|(n, i)| n == name && *i == id) {
			rows.push((name.to_string(), id));
		}
	};
	for group in &data.groups {
		for entry in &group.files {
			add(&entry.name, entry.dir_id);
		}
	}
	for (name, id) in KEPT.iter().chain(INFS.iter()) {
		add(name, *id);
	}
	rows.sort_by_key(|(name, id)| (*id, remix_engine::disc::inf::casefold(name)));
	rows
}

fn trim_reactos_inf() -> Vec<u8> {
	let mut lines: Vec<String> = vec![
		"[Version]".into(),
		"Signature = \"$Windows NT$\"".into(),
		String::new(),
		"[Directories]".into(),
	];
	lines.extend(
		DIRECTORIES
			.iter()
			.map(|(number, text)| format!("{number} = {text}")),
	);
	lines.push(String::new());
	lines.push("[SourceFiles]".into());
	lines.extend(entries().iter().map(|(name, id)| format!("{name}={id}")));
	lines.push(String::new());
	lines.join("\r\n").into_bytes()
}

fn trim_registry_inf() -> Vec<u8> {
	let mut lines: Vec<String> = vec![
		"[Version]".into(),
		"Signature = \"$Windows NT$\"".into(),
		String::new(),
		"[AddReg]".into(),
		GEORGIA.into(),
		"HKLM,\"SOFTWARE\\Keep\",\"Value\",0x00000000,\"kept\"".into(),
	];
	for group in &trim_data::load().groups {
		lines.extend(group.registry.iter().cloned());
	}
	utf16(&lines)
}

fn shortcut_inf(name: &str) -> Vec<u8> {
	let mut sections: Vec<(String, Vec<String>)> = Vec::new();
	let mut folders: Vec<(String, String)> = Vec::new();
	for group in &trim_data::load().groups {
		for item in group.shortcuts.iter().filter(|item| item.inf == name) {
			match sections
				.iter_mut()
				.find(|(section, _)| *section == item.section)
			{
				Some((_, rows)) => rows.push(item.line.clone()),
				None => sections.push((item.section.clone(), vec![item.line.clone()])),
			}
		}
		for folder in group
			.shortcut_folders
			.iter()
			.filter(|folder| folder.inf == name)
		{
			let key = folder.line.split('=').next().unwrap_or("").to_string();
			match folders.iter_mut().find(|(k, _)| *k == key) {
				Some(slot) => slot.1 = folder.line.clone(),
				None => folders.push((key, folder.line.clone())),
			}
		}
	}
	for (section, rows) in &mut sections {
		if !EMPTY_AFTER.contains(&section.as_str()) {
			rows.push(KEEPER.to_string());
			if !folders.iter().any(|(k, _)| k == section) {
				folders.push((section.clone(), format!("{section}=2, %ACCESSORIES%")));
			}
		}
	}
	let mut lines: Vec<String> = vec![
		"[Version]".into(),
		"Signature = $Windows NT$".into(),
		String::new(),
		"[ShortcutFolders]".into(),
	];
	lines.extend(folders.iter().map(|(_, line)| line.clone()));
	lines.push(String::new());
	for (section, rows) in &sections {
		lines.push(format!("[{section}]"));
		lines.extend(rows.iter().cloned());
		lines.push(String::new());
	}
	for line in [
		"[Strings]",
		"ACCESSORIES=Accessories",
		"GAMES=Games",
		"NOTEPAD_TITLE=Notepad",
		"",
		"[Strings.0407]",
		"GAMES=Spiele",
		"",
	] {
		lines.push(line.to_string());
	}
	utf16(&lines)
}

fn syssetup_inf() -> Vec<u8> {
	let mut lines: Vec<String> = vec![
		"[Version]".into(),
		"Signature = $Windows NT$".into(),
		String::new(),
		"[OleControlDlls]".into(),
		"11,,atl.dll,1".into(),
	];
	for group in &trim_data::load().groups {
		lines.extend(group.syssetup.iter().cloned());
	}
	for line in ["11,,zipfldr.dll,1", "", "[Strings]", "X=1", ""] {
		lines.push(line.to_string());
	}
	lines.join("\r\n").into_bytes()
}

fn afterglow_shortcuts_inf() -> Vec<u8> {
	utf16(&[
		"[Version]".into(),
		"Signature = $Windows NT$".into(),
		String::new(),
		"[ShortcutFolders]".into(),
		"ProgramShortcuts=2,".into(),
		String::new(),
		"[ProgramShortcuts]".into(),
		"%SystemDrive%\\Program Files\\Afterglow\\Porchlight\\AGPORCH.EXE, %T%, %D%, 0".into(),
		String::new(),
	])
}

fn cabinet_members() -> Vec<(String, Vec<u8>)> {
	let mut members: Vec<(String, Vec<u8>)> = Vec::new();
	for (name, _) in entries() {
		if !members.iter().any(|(held, _)| *held == name) {
			let body = format!("bytes of {name}\n").into_bytes();
			members.push((name, body));
		}
	}
	let set = |name: &str, data: Vec<u8>, members: &mut Vec<(String, Vec<u8>)>| match members
		.iter_mut()
		.find(|(n, _)| n == name)
	{
		Some(slot) => slot.1 = data,
		None => members.push((name.to_string(), data)),
	};
	set("shortcuts.inf", shortcut_inf("shortcuts.inf"), &mut members);
	set(
		"rosapps_shortcuts.inf",
		shortcut_inf("rosapps_shortcuts.inf"),
		&mut members,
	);
	set("syssetup.inf", syssetup_inf(), &mut members);
	set(
		"afterglow_shortcuts.inf",
		afterglow_shortcuts_inf(),
		&mut members,
	);
	members
}

/// The delta tests' tree with the trim's `reactos.inf`, `registry.inf` and cabinet.
pub fn trim_tree(folder: &Path, name: &str) -> PathBuf {
	let tree = delta_tree(folder, name);
	write(&tree, "i386/reactos.inf", &trim_reactos_inf());
	write(&tree, "i386/registry.inf", &trim_registry_inf());
	std::fs::remove_file(tree.join("i386/reactos.cab")).unwrap();
	let work = folder.join(format!("cab2-{name}"));
	std::fs::create_dir_all(&work).unwrap();
	let members = cabinet_members();
	let borrowed: Vec<(&str, &[u8])> = members
		.iter()
		.map(|(name, data)| (name.as_str(), data.as_slice()))
		.collect();
	make_cabinet(&tree.join("i386/reactos.cab"), &work, &borrowed);
	tree
}

/// A disc of `kind` (`delta` or `trim`), with `edits` written into the tree and `drop` removed from it, in `folder`.
pub fn disc(folder: &Path, kind: &str, edits: &[(String, Vec<u8>)], drop: &[String]) -> PathBuf {
	std::fs::create_dir_all(folder).unwrap();
	let tree = match kind {
		"delta" => delta_tree(folder, kind),
		"trim" => trim_tree(folder, kind),
		other => panic!("unknown disc {other}"),
	};
	for (path, data) in edits {
		write(&tree, path, data);
	}
	for path in drop {
		std::fs::remove_file(tree.join(path)).unwrap();
	}
	write_iso(&tree, &folder.join(format!("{kind}.iso")), PUBLISHER)
}
