// The guarded edits to the disc's own text files: `txtsetup.sif`, both `unattend.inf` files, `freeldr.ini`, the test install CD's answers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/edits.py`. Every edit reads the file through [`read_guarded`], which checks its SHA-256 against the kit's, and leaves
//! every byte it does not mean to change as it was (`disc::inf`).

use std::path::Path;

use sha2::{Digest, Sha256};

use crate::core::errors::EngineError;
use crate::disc::inf::{InfError, InfFile, Line, strip};

/// `txtsetup.sif`.
pub const TXTSETUP: &str = "i386/txtsetup.sif";
/// The setup answers.
pub const UNATTEND: &str = "i386/unattend.inf";
/// The live environment's answers.
pub const LIVE_UNATTEND: &str = "reactos/unattend.inf";
/// The boot menu.
pub const FREELDR: &str = "freeldr.ini";
const CABINET_LINE: &str = "Cabinet = remix.cab";
const AFTER_LINE: &str = "Cabinet = reactos.cab";
const HIVE_LINE: &str = "AddReg = remixreg.inf,AddReg";
const THEME_KEY: &str = "CustomDefaultThemeFile";
const THEME_FOLDER: &str = "%WINDIR%\\Resources\\Themes\\Afterglow\\";
const NO_DEBUG: &str = "\"/NODEBUG\"";
/// Sections that make Setup run something unattended.
const PUBLISHED_FORBIDDEN: [&str; 3] = ["guirunonce", "env", "setupparams"];

fn guard(message: String, subject: &str) -> EngineError {
	EngineError::new("guard.mismatch", message).with_subject(subject)
}

fn read_error(path: &str, error: std::io::Error) -> EngineError {
	EngineError::new("file.missing", format!("{path} cannot be read: {error}")).with_subject(path)
}

/// The file's bytes, after checking that its SHA-256 is the one the kit lists for the disc's copy (`guard.mismatch` otherwise).
pub fn read_guarded(tree: &Path, path: &str, expected: &str) -> Result<Vec<u8>, EngineError> {
	let data = std::fs::read(tree.join(path)).map_err(|error| read_error(path, error))?;
	if hex::encode(Sha256::digest(&data)) != expected {
		return Err(guard(
			format!(
				"{path} is not the file the base kit lists, so the edit to it would not be safe"
			),
			path,
		));
	}
	Ok(data)
}

/// Writes `data` as the file, as a new file: the extracted tree may hold hard links, and a write in place would change both names.
pub fn replace_file(tree: &Path, path: &str, data: &[u8]) -> Result<(), EngineError> {
	let target = tree.join(path);
	let failed = |error: std::io::Error| {
		EngineError::new(
			"folder.unsafe",
			format!("{path} cannot be written: {error}"),
		)
		.with_subject(path)
	};
	if let Some(parent) = target.parent() {
		std::fs::create_dir_all(parent).map_err(failed)?;
	}
	if std::fs::symlink_metadata(&target).is_ok() {
		std::fs::remove_file(&target).map_err(failed)?;
	}
	std::fs::write(&target, data).map_err(failed)
}

fn inf_of(data: &[u8], path: &str) -> Result<InfFile, EngineError> {
	InfFile::new(data).map_err(|error| guard(format!("{path} cannot be read: {error}"), path))
}

fn section(inf: &InfFile, name: &str, path: &str) -> Result<(usize, usize), EngineError> {
	inf.section_span(name)
		.map_err(|_| guard(format!("{path} has no [{name}] section"), path))
}

fn key_of(line: &str) -> String {
	let text = strip(line);
	if text.starts_with([';', '#']) {
		return String::new();
	}
	strip(text.split('=').next().unwrap_or("")).to_lowercase()
}

/// Replaces the first line of `section` whose key is `key` by `text`, keeping its line end; or, with `add`, puts `text` at the end of the
/// section when there is no such line.
pub fn set_line(
	inf: &mut InfFile,
	section_name: &str,
	key: &str,
	text: &str,
	path: &str,
	add: bool,
) -> Result<(), EngineError> {
	let (start, end) = section(inf, section_name, path)?;
	let wanted = key.to_lowercase();
	for index in start + 1..end {
		if key_of(&inf.lines[index].text) == wanted {
			inf.lines[index].text = text.to_string();
			return Ok(());
		}
	}
	if !add {
		return Err(guard(
			format!("{path} has no {key} line in [{section_name}]"),
			path,
		));
	}
	inf.insert_at_end(section_name, text)
		.map_err(|error| guard(format!("{path}: {error}"), path))
}

/// Appends a section at the end of the file.
pub fn add_section(inf: &mut InfFile, header: &str, lines: &[&str]) {
	let eol = inf.eol.clone();
	if let Some(last) = inf.lines.last_mut()
		&& last.eol.is_empty()
	{
		last.eol = eol.clone();
	}
	inf.lines.push(Line {
		text: String::new(),
		eol: eol.clone(),
	});
	inf.lines.push(Line {
		text: format!("[{header}]"),
		eol: eol.clone(),
	});
	for line in lines {
		inf.lines.push(Line {
			text: (*line).to_string(),
			eol: eol.clone(),
		});
	}
}

/// `Cabinet = remix.cab` after `Cabinet = reactos.cab` in `[Cabinets]`, and `AddReg = remixreg.inf,AddReg` at the end of
/// `[HiveInfs.Install]` (not `[HiveInfs.Upgrade]`, which also lists `registry.inf`).
pub fn add_remix_cabinet(txtsetup: &[u8]) -> Result<Vec<u8>, EngineError> {
	let mut inf = inf_of(txtsetup, TXTSETUP)?;
	let failed = |error: InfError| guard(format!("{TXTSETUP}: {error}"), TXTSETUP);
	inf.insert_after("Cabinets", AFTER_LINE, CABINET_LINE)
		.map_err(failed)?;
	inf.insert_at_end("HiveInfs.Install", HIVE_LINE)
		.map_err(failed)?;
	Ok(inf.to_bytes())
}

/// The theme's path as the answer files spell it: `%WINDIR%\Resources\Themes\Afterglow\NAME`.
pub fn theme_path(theme_file: &str) -> String {
	format!("{THEME_FOLDER}{theme_file}")
}

/// `[Shell] CustomDefaultThemeFile` set to `theme` (a [`theme_path`]), in an `unattend.inf` of the disc.
pub fn set_theme(unattend: &[u8], theme: &str, path: &str) -> Result<Vec<u8>, EngineError> {
	let mut inf = inf_of(unattend, path)?;
	set_line(
		&mut inf,
		"Shell",
		THEME_KEY,
		&format!("{THEME_KEY} = \"{theme}\""),
		path,
		true,
	)?;
	Ok(inf.to_bytes())
}

/// The disc's boot menu names: `[Display] TitleText` and the `Setup` and `LiveImg` lines of `[Operating Systems]`. A name that is `None` is
/// left as it is.
pub fn rename_boot(
	freeldr: &[u8],
	title: Option<&str>,
	setup: Option<&str>,
	live: Option<&str>,
) -> Result<Vec<u8>, EngineError> {
	let mut inf = inf_of(freeldr, FREELDR)?;
	if let Some(title) = title {
		set_line(
			&mut inf,
			"Display",
			"TitleText",
			&format!("TitleText={title}"),
			FREELDR,
			false,
		)?;
	}
	if let Some(setup) = setup {
		set_line(
			&mut inf,
			"Operating Systems",
			"Setup",
			&format!("Setup=\"{setup}\""),
			FREELDR,
			false,
		)?;
	}
	if let Some(live) = live {
		set_line(
			&mut inf,
			"Operating Systems",
			"LiveImg",
			&format!("LiveImg=\"{live}\""),
			FREELDR,
			false,
		)?;
	}
	Ok(inf.to_bytes())
}

fn values(inf: &InfFile, section_name: &str, key: &str) -> Result<Vec<String>, InfError> {
	let wanted = key.to_lowercase();
	Ok(inf
		.section_lines(section_name)?
		.iter()
		.filter(|line| key_of(line) == wanted)
		.map(|line| {
			let value = strip(line.split_once('=').map_or("", |(_, value)| value));
			value.trim_matches('"').to_lowercase()
		})
		.collect())
}

/// Refuses a tree that would put the unattended answers on a disc people receive: both `unattend.inf` files must keep
/// `UnattendSetupEnabled = no` and carry no `[GuiRunOnce]`, `[Env]` or `[SetupParams]` section, and Setup must not be the default entry.
pub fn check_no_answers(tree: &Path) -> Result<(), EngineError> {
	for path in [UNATTEND, LIVE_UNATTEND] {
		let file = tree.join(path);
		if !file.is_file() {
			continue;
		}
		let data = std::fs::read(&file).map_err(|error| read_error(path, error))?;
		let inf = inf_of(&data, path)?;
		let enabled = values(&inf, "Unattend", "UnattendSetupEnabled")
			.map_err(|_| guard(format!("{path} has no [Unattend] section"), path))?;
		if enabled != ["no"] {
			return Err(guard(
				format!(
					"{path} does not set UnattendSetupEnabled = no: the unattended answers format disk 0 and are never on a published disc"
				),
				path,
			));
		}
		for header in inf.sections() {
			if PUBLISHED_FORBIDDEN.contains(&header.to_lowercase().as_str()) {
				return Err(guard(
					format!("{path} has a [{header}] section, which runs commands unattended"),
					path,
				));
			}
		}
	}
	let freeldr = tree.join(FREELDR);
	if freeldr.is_file() {
		let data = std::fs::read(&freeldr).map_err(|error| read_error(FREELDR, error))?;
		let text: String = data.iter().map(|&byte| char::from(byte)).collect();
		if crate::disc::probe::splitlines(&text)
			.iter()
			.any(|line| strip(line).to_lowercase().replace(' ', "") == "defaultos=setup")
		{
			return Err(guard(
				format!(
					"{FREELDR} makes Setup the default entry: that is the install CD, not the published disc"
				),
				FREELDR,
			));
		}
	}
	Ok(())
}

/// What the test install CD's answers take from the recipe's `[install]` keys.
#[derive(Debug, Clone, Default)]
pub struct Install {
	/// `install.computer_name`.
	pub computer_name: String,
	/// `install.owner_name`.
	pub owner_name: String,
	/// `install.locale`.
	pub locale: String,
	/// `install.time_zone`.
	pub time_zone: String,
}

/// The test install CD's `unattend.inf`: unattended setup on, the disk partitioned and formatted, the boot loader on the system partition,
/// the `[install]` keys that are set, and `[Env] REMIX_TESTBOOT = 1` so the first-logon script knows it is a test.
pub fn install_answers(unattend: &[u8], install: &Install) -> Result<Vec<u8>, EngineError> {
	let mut inf = inf_of(unattend, UNATTEND)?;
	for (key, text) in [
		("UnattendSetupEnabled", "UnattendSetupEnabled = yes"),
		("BootLoaderLocation", "BootLoaderLocation=2"),
		("FormatPartition", "FormatPartition=1"),
		("AutoPartition", "AutoPartition = 1"),
		("FsType", "FsType = 0"),
	] {
		set_line(&mut inf, "Unattend", key, text, UNATTEND, true)?;
	}
	for (key, value, template) in [
		(
			"ComputerName",
			&install.computer_name,
			"ComputerName=\"{}\"",
		),
		("FullName", &install.owner_name, "FullName=\"{}\""),
		("LocaleID", &install.locale, "LocaleID = {}"),
		("TimeZoneIndex", &install.time_zone, "TimeZoneIndex={}"),
	] {
		if !value.is_empty() {
			set_line(
				&mut inf,
				"Unattend",
				key,
				&template.replace("{}", value),
				UNATTEND,
				true,
			)?;
		}
	}
	add_section(&mut inf, "Env", &["REMIX_TESTBOOT = 1"]);
	Ok(inf.to_bytes())
}

/// Setup as the default entry of the test install CD.
pub fn install_freeldr(freeldr: &[u8]) -> Result<Vec<u8>, EngineError> {
	let mut inf = inf_of(freeldr, FREELDR)?;
	let (start, end) = section(&inf, "FREELOADER", FREELDR)?;
	for index in start + 1..end {
		if key_of(&inf.lines[index].text) == "defaultos" {
			inf.lines[index].text = "DefaultOS=Setup".to_string();
			return Ok(inf.to_bytes());
		}
	}
	Err(guard(format!("{FREELDR} has no DefaultOS line"), FREELDR))
}

/// Setup started without the kernel debugger on the test install CD: its serial port hangs an unattended run.
pub fn install_txtsetup(txtsetup: &[u8]) -> Result<Vec<u8>, EngineError> {
	let mut inf = inf_of(txtsetup, TXTSETUP)?;
	set_line(
		&mut inf,
		"SetupData",
		"SetupDebugOptions",
		&format!("SetupDebugOptions = {NO_DEBUG}"),
		TXTSETUP,
		true,
	)?;
	Ok(inf.to_bytes())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn text(bytes: Vec<u8>) -> String {
		String::from_utf8(bytes).unwrap()
	}

	#[test]
	fn the_cabinet_and_the_hive_inf_go_in_the_right_sections() {
		let sif = b"[Cabinets]\r\nCabinet = reactos.cab\r\n\r\n[HiveInfs.Install]\r\nAddReg = a.inf,AddReg\r\n\r\n[HiveInfs.Upgrade]\r\nAddReg = registry.inf,AddReg\r\n";
		assert_eq!(
			text(add_remix_cabinet(sif).unwrap()),
			"[Cabinets]\r\nCabinet = reactos.cab\r\nCabinet = remix.cab\r\n\r\n[HiveInfs.Install]\r\nAddReg = a.inf,AddReg\r\nAddReg = remixreg.inf,AddReg\r\n\r\n[HiveInfs.Upgrade]\r\nAddReg = registry.inf,AddReg\r\n"
		);
		assert_eq!(
			add_remix_cabinet(b"[Other]\r\n").unwrap_err().code,
			"guard.mismatch"
		);
	}

	#[test]
	fn a_line_is_replaced_in_place_or_added_at_the_end_of_its_section() {
		let mut inf = InfFile::new(b"[Shell]\r\nOther = 1\r\n\r\n[Next]\r\n").unwrap();
		set_line(
			&mut inf,
			"Shell",
			"CustomDefaultThemeFile",
			"CustomDefaultThemeFile = \"x\"",
			"u",
			true,
		)
		.unwrap();
		assert_eq!(
			text(inf.to_bytes()),
			"[Shell]\r\nOther = 1\r\nCustomDefaultThemeFile = \"x\"\r\n\r\n[Next]\r\n"
		);
		set_line(&mut inf, "Shell", "other", "Other = 2", "u", false).unwrap();
		assert!(text(inf.to_bytes()).contains("Other = 2"));
		assert_eq!(
			set_line(&mut inf, "Shell", "missing", "x", "u", false)
				.unwrap_err()
				.code,
			"guard.mismatch"
		);
	}

	#[test]
	fn the_install_cd_makes_setup_the_default_and_asks_no_debugger() {
		let freeldr = b"[FREELOADER]\r\nDefaultOS=LiveImg\r\n[Display]\r\nTitleText=T\r\n";
		assert_eq!(
			text(install_freeldr(freeldr).unwrap()),
			"[FREELOADER]\r\nDefaultOS=Setup\r\n[Display]\r\nTitleText=T\r\n"
		);
		let sif = b"[SetupData]\r\nSetupDebugOptions = \"/DEBUG\"\r\n";
		assert_eq!(
			text(install_txtsetup(sif).unwrap()),
			"[SetupData]\r\nSetupDebugOptions = \"/NODEBUG\"\r\n"
		);
	}

	#[test]
	fn a_published_tree_with_answers_is_refused_and_one_without_is_not() {
		let folder = tempfile::tempdir().unwrap();
		let tree = folder.path();
		std::fs::create_dir_all(tree.join("i386")).unwrap();
		std::fs::write(
			tree.join(UNATTEND),
			"[Unattend]\r\nUnattendSetupEnabled = no\r\n",
		)
		.unwrap();
		std::fs::write(tree.join(FREELDR), "[FREELOADER]\r\nDefaultOS=LiveImg\r\n").unwrap();
		check_no_answers(tree).unwrap();
		std::fs::write(
			tree.join(UNATTEND),
			"[Unattend]\r\nUnattendSetupEnabled = yes\r\n",
		)
		.unwrap();
		assert_eq!(check_no_answers(tree).unwrap_err().code, "guard.mismatch");
		std::fs::write(
			tree.join(UNATTEND),
			"[Unattend]\r\nUnattendSetupEnabled = no\r\n[GuiRunOnce]\r\n",
		)
		.unwrap();
		assert!(
			check_no_answers(tree)
				.unwrap_err()
				.message
				.contains("[GuiRunOnce]")
		);
		std::fs::write(
			tree.join(UNATTEND),
			"[Unattend]\r\nUnattendSetupEnabled = no\r\n",
		)
		.unwrap();
		std::fs::write(tree.join(FREELDR), "[FREELOADER]\r\nDefaultOS = Setup\r\n").unwrap();
		assert!(
			check_no_answers(tree)
				.unwrap_err()
				.message
				.contains("default entry")
		);
	}

	#[test]
	fn the_answers_turn_unattended_setup_on_and_mark_the_test_boot() {
		let unattend = b"[Unattend]\r\nUnattendSetupEnabled = no\r\nFsType = 1\r\n";
		let install = Install {
			computer_name: "TEST".into(),
			..Install::default()
		};
		let made = text(install_answers(unattend, &install).unwrap());
		assert!(made.contains("UnattendSetupEnabled = yes\r\n"));
		assert!(made.contains("FsType = 0\r\n"));
		assert!(made.contains("ComputerName=\"TEST\"\r\n"));
		assert!(made.ends_with("\r\n\r\n[Env]\r\nREMIX_TESTBOOT = 1\r\n"));
	}
}
