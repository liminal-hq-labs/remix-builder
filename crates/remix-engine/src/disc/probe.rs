// Say what a disc is: read it with xorriso (the volume descriptor, the boot entry and the file list; a handful of small files are
// extracted into the work folder) and classify it by FORK-DISC.md's rules.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `probe`: the disc's kind, boot entry, setup facts and features, as `probe.py` reports them.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use regex_lite::Regex;
use serde_json::{Value, json};

use super::inf::{InfFile, lstrip, py_path, strip};
use super::isoread::{SECTOR, tail_chars, universal_newlines};
use crate::core::errors::EngineError;
use crate::core::hashing::sha256_file;
use crate::core::work::ensure;
use crate::host::process::{ToolCall, ToolRunner};
use crate::host::tools::Tools;

/// The publisher string the fork's discs carry.
pub const PUBLISHER: &str = "Liminal HQ Labs (unofficial ReactOS remaster)";
/// Files only the old pipeline's discs have.
pub const RL_MARKERS: [&str; 3] = ["i386/afterglow.cab", "i386/afterglow.inf", "i386/agreg.inf"];
/// Where the fork's theme files live.
pub const THEMES_FOLDER: &str = "reactos/Resources/Themes/Afterglow/";
/// The small files `probe` extracts into the work folder.
pub const EXTRACTED: [&str; 4] = [
	"i386/txtsetup.sif",
	"i386/unattend.inf",
	"i386/reactos.inf",
	"README-AFTERGLOW.txt",
];
/// The value the fork reads to skip a missing add-on installer without asking (WP-RMX-14); a disc whose README documents it has the feature.
pub const ADDONS_SWITCH_VALUE: &str = "OfferAddons";

/// `xorriso`'s name for a boot platform, and the engine's.
fn platform_name(xorriso: &str) -> String {
	match xorriso {
		"BIOS" => "x86".into(),
		"EFI" => "efi".into(),
		"PPC" => "ppc".into(),
		"Mac" => "mac".into(),
		other => other.to_lowercase(),
	}
}

/// What `probe` needs of the outside world: where `xorriso` is and how to run it.
pub struct Reader<'a> {
	/// Finds `xorriso`.
	pub tools: &'a Tools,
	/// Runs it.
	pub runner: &'a dyn ToolRunner,
}

impl Reader<'_> {
	/// Runs `xorriso` with `args` and returns its text standard output.
	pub fn xorriso(&self, args: &[&std::ffi::OsStr]) -> Result<String, EngineError> {
		let Some(found) = self.tools.find("xorriso") else {
			return Err(EngineError::new(
				"tool.missing",
				"xorriso is not installed; it reads the disc",
			)
			.with_subject("xorriso"));
		};
		let call = ToolCall::new(found.path, args.iter().copied());
		let output = self.runner.run(&call).map_err(|error| {
			EngineError::new(
				"base.missing",
				format!("xorriso could not read the disc: {error}"),
			)
		})?;
		if output.code != Some(0) {
			return Err(EngineError::new(
				"base.missing",
				format!(
					"xorriso could not read the disc: {}",
					tail_chars(strip(&universal_newlines(&output.stderr)), 300)
				),
			));
		}
		Ok(universal_newlines(&output.stdout))
	}
}

fn check_iso(iso: &Path) -> Result<(), EngineError> {
	let subject = py_path(iso);
	if !iso.is_file() {
		return Err(
			EngineError::new("base.missing", format!("{subject} is not a file"))
				.with_subject(subject),
		);
	}
	let mut descriptor = Vec::new();
	let read = std::fs::File::open(iso).and_then(|mut image| {
		use std::io::{Seek, SeekFrom};
		image.seek(SeekFrom::Start(16 * SECTOR))?;
		image.take(SECTOR).read_to_end(&mut descriptor)
	});
	if read.is_err() || descriptor.get(1..6) != Some(b"CD001") {
		return Err(EngineError::new(
			"base.missing",
			format!("{subject} is not an ISO 9660 image"),
		)
		.with_subject(subject));
	}
	Ok(())
}

/// The value of a `-pvd_info` line, read as `probe.py` does (`^LABEL\s*:\s?(.*)$`, first match, stripped), or "".
fn pvd_field(text: &str, label: &str) -> String {
	let pattern = format!(r"(?m)^{}\s*:\s?(.*)$", regex_lite::escape(label));
	Regex::new(&pattern)
		.ok()
		.and_then(|regex| {
			regex
				.captures(text)
				.map(|found| strip(&found[1]).to_string())
		})
		.unwrap_or_default()
}

fn boot(text: &str, iso: &Path) -> Value {
	let image =
		Regex::new(r"(?m)^El Torito boot img :\s+1\s+(\S+)\s+\S+\s+(\S+)\s+\S+\s+\S+\s+(\d+)\s")
			.expect("a valid pattern");
	let path = Regex::new(r"(?m)^El Torito img path :\s+1\s+(\S.*)$").expect("a valid pattern");
	let (Some(image), Some(path)) = (image.captures(text), path.captures(text)) else {
		return Value::Null;
	};
	let mut mbr = Vec::new();
	if let Ok(file) = std::fs::File::open(iso) {
		let _ = file.take(512).read_to_end(&mut mbr);
	}
	json!({
		"platform": platform_name(&image[1]),
		"image": strip(&path[1]).trim_start_matches('/'),
		"load_size": image[3].parse::<i64>().unwrap_or(0),
		"emulation": &image[2],
		"hybrid_mbr": mbr.len() == 512 && mbr[510..512] == [0x55, 0xaa],
	})
}

fn text_of(path: &Path) -> String {
	std::fs::read(path)
		.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
		.unwrap_or_default()
}

fn read_inf(path: &Path) -> Result<Option<InfFile>, EngineError> {
	if !path.is_file() {
		return Ok(None);
	}
	let bytes = std::fs::read(path).map_err(|error| {
		EngineError::new(
			"base.missing",
			format!("{} cannot be read: {error}", path.display()),
		)
	})?;
	InfFile::new(&bytes).map(Some).map_err(|error| {
		EngineError::new(
			"base.missing",
			format!("{} cannot be read: {error}", path.display()),
		)
	})
}

/// `\s*KEY\s*=\s*` at the start of `line`, key compared without case; the rest of the line after it.
fn after_assignment<'a>(line: &'a str, key: &str) -> Option<&'a str> {
	let rest = lstrip(line);
	let head = rest.get(..key.len())?;
	if !head.eq_ignore_ascii_case(key) {
		return None;
	}
	let rest = lstrip(&rest[key.len()..]).strip_prefix('=')?;
	Some(lstrip(rest))
}

/// What `_setup` reads from the extracted INFs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Setup {
	/// The `Cabinet = NAME` lines of `[Cabinets]`.
	pub cabinets: Vec<String>,
	/// The `AddReg = NAME,...` lines of `[HiveInfs.Install]`.
	pub hive_infs: Vec<String>,
	/// Whether `unattend.inf` turns unattended setup on.
	pub unattended: bool,
}

/// Whether `text` holds a line (a line start, then white space which may run over lines) of `UnattendSetupEnabled = yes` and a word end.
fn unattended_in(text: &str) -> bool {
	let chars: Vec<char> = text.chars().collect();
	let key: Vec<char> = "unattendsetupenabled".chars().collect();
	let at_line_starts = std::iter::once(0).chain(
		chars
			.iter()
			.enumerate()
			.filter(|(_, c)| **c == '\n')
			.map(|(at, _)| at + 1),
	);
	for start in at_line_starts {
		let mut at = start;
		let skip = |at: &mut usize| {
			while *at < chars.len() && super::inf::is_space(chars[*at]) {
				*at += 1;
			}
		};
		skip(&mut at);
		if chars.len() < at + key.len()
			|| !chars[at..at + key.len()]
				.iter()
				.zip(&key)
				.all(|(a, b)| a.eq_ignore_ascii_case(b))
		{
			continue;
		}
		at += key.len();
		skip(&mut at);
		if chars.get(at) != Some(&'=') {
			continue;
		}
		at += 1;
		skip(&mut at);
		let word: String = chars[at..].iter().take(3).collect();
		if !word.eq_ignore_ascii_case("yes") || word.chars().count() < 3 {
			continue;
		}
		at += 3;
		if !chars
			.get(at)
			.is_some_and(|c| c.is_alphanumeric() || *c == '_')
		{
			return true;
		}
	}
	false
}

fn setup(folder: &Path) -> Result<Setup, EngineError> {
	let mut found = Setup::default();
	if let Some(txtsetup) = read_inf(&folder.join("i386/txtsetup.sif"))? {
		let mut read = || -> Result<(), super::inf::InfError> {
			for line in txtsetup.section_lines("Cabinets")? {
				if let Some(rest) = after_assignment(&line, "Cabinet") {
					let name: String = rest
						.chars()
						.take_while(|c| !super::inf::is_space(*c))
						.collect();
					if !name.is_empty() {
						found.cabinets.push(name);
					}
				}
			}
			for line in txtsetup.section_lines("HiveInfs.Install")? {
				if let Some(rest) = after_assignment(&line, "AddReg") {
					let name: String = rest
						.chars()
						.take_while(|c| *c != ',' && !super::inf::is_space(*c))
						.collect();
					if !name.is_empty() {
						found.hive_infs.push(name);
					}
				}
			}
			Ok(())
		};
		let _ = read();
	}
	if let Some(unattend) = read_inf(&folder.join("i386/unattend.inf"))? {
		let text = if unattend.sections().iter().any(|name| name == "Unattend") {
			unattend
				.section_lines("Unattend")
				.unwrap_or_default()
				.join("\n")
		} else {
			String::new()
		};
		found.unattended = unattended_in(&text);
	}
	Ok(found)
}

/// Whether `name` (already lower case) is `reactos/system32/ag*.scr` with no `/` in the star.
fn is_saver(name: &str) -> bool {
	name.strip_prefix("reactos/system32/ag")
		.and_then(|rest| rest.strip_suffix(".scr"))
		.is_some_and(|middle| !middle.contains('/'))
}

/// The features a disc has, sorted.
pub fn features(files: &[String], reactos_inf: &str, readme: &str) -> Vec<String> {
	let lower: Vec<String> = files.iter().map(|name| name.to_lowercase()).collect();
	let inf = reactos_inf.to_lowercase();
	let mut found: BTreeSet<&str> = BTreeSet::new();
	let themes_folder = THEMES_FOLDER.to_lowercase();
	let themes = lower
		.iter()
		.filter(|name| name.starts_with(&themes_folder) && name.ends_with(".theme"))
		.count();
	if themes >= 10 {
		found.insert("themes-10");
	}
	if lower.iter().any(|name| name == "reactos/fonts/aglui.ttf") || inf.contains("aglui.ttf") {
		found.insert("ui-font");
		found.insert("typography");
	}
	if lower.iter().any(|name| is_saver(name)) {
		found.insert("savers");
	}
	for (feature, needle) in [
		("porchlight", "agporch.exe"),
		("afterfetch", "afterfetch.exe"),
		("optional-gecko", "wine_gecko"),
		("optional-winevdm", "winevdm_setup.exe"),
		("optional-droid", "droidsansfallback.ttf"),
	] {
		let slash = format!("/{needle}");
		if inf.contains(needle)
			|| lower
				.iter()
				.any(|name| name.ends_with(&slash) || name == needle)
		{
			found.insert(feature);
		}
	}
	if readme.contains(ADDONS_SWITCH_VALUE) {
		found.insert("addons-switch");
	}
	found.into_iter().map(String::from).collect()
}

/// The kind of disc: `rl-disc`, `afterglow-fork` or `unknown`.
pub fn classify(files: &[String], publisher: &str, setup: &Setup) -> &'static str {
	let present: BTreeSet<String> = files.iter().map(|name| name.to_lowercase()).collect();
	if RL_MARKERS.iter().any(|marker| present.contains(*marker)) {
		return "rl-disc";
	}
	let fork =
		present.contains("readme-afterglow.txt") && present.contains("afterglow-changes.txt");
	let cabinets_ok = setup.cabinets.is_empty() || setup.cabinets == ["reactos.cab"];
	if fork && publisher == PUBLISHER && cabinets_ok {
		return "afterglow-fork";
	}
	"unknown"
}

/// Python's `str.splitlines()`.
pub fn splitlines(text: &str) -> Vec<&str> {
	let mut lines = Vec::new();
	let mut start = 0;
	let mut chars = text.char_indices().peekable();
	while let Some((at, c)) = chars.next() {
		let breaks = matches!(
			c,
			'\n' | '\r'
				| '\u{b}' | '\u{c}'
				| '\u{1c}' | '\u{1d}'
				| '\u{1e}' | '\u{85}'
				| '\u{2028}' | '\u{2029}'
		);
		if breaks {
			lines.push(&text[start..at]);
			let mut next = at + c.len_utf8();
			if c == '\r' && chars.peek().is_some_and(|(_, n)| *n == '\n') {
				chars.next();
				next += 1;
			}
			start = next;
		}
	}
	if start < text.len() {
		lines.push(&text[start..]);
	}
	lines
}

/// Python's `shlex.split(line)` (POSIX rules, no comments).
pub fn shlex_split(line: &str) -> Result<Vec<String>, String> {
	#[derive(PartialEq, Clone, Copy)]
	enum State {
		Space,
		Word,
		Quote(char),
		Escape(char),
	}
	let mut tokens = Vec::new();
	let mut token = String::new();
	let mut state = State::Space;
	for c in line.chars() {
		let blank = matches!(c, ' ' | '\t' | '\r' | '\n');
		state = match state {
			State::Space => {
				if blank {
					State::Space
				} else if c == '\\' {
					State::Escape('a')
				} else if c == '\'' || c == '"' {
					State::Quote(c)
				} else {
					token.push(c);
					State::Word
				}
			}
			State::Word => {
				if c == '\'' || c == '"' {
					State::Quote(c)
				} else if c == '\\' {
					State::Escape('a')
				} else if blank {
					tokens.push(std::mem::take(&mut token));
					State::Space
				} else {
					token.push(c);
					State::Word
				}
			}
			State::Quote(quote) => {
				if c == quote {
					State::Word
				} else if c == '\\' && quote == '"' {
					State::Escape(quote)
				} else {
					token.push(c);
					State::Quote(quote)
				}
			}
			State::Escape(back) => {
				if (back == '\'' || back == '"') && c != back && c != '\\' {
					token.push('\\');
				}
				token.push(c);
				if back == 'a' {
					State::Word
				} else {
					State::Quote(back)
				}
			}
		};
	}
	match state {
		State::Quote(_) => return Err("No closing quotation".into()),
		State::Escape(_) => return Err("No escaped character".into()),
		State::Word => tokens.push(token),
		State::Space => {}
	}
	Ok(tokens)
}

/// The first word of an `xorriso -find` line, without its leading slashes.
fn first_path(line: &str) -> Option<String> {
	let words = shlex_split(line).ok()?;
	words
		.into_iter()
		.next()
		.map(|first| first.trim_start_matches('/').to_string())
}

/// The `probe --json` document for `iso`. Extracts three small files into `WORK/extract/<sha256>/probe/`.
pub fn probe(reader: &Reader<'_>, iso: &Path, work: &Path) -> Result<Value, EngineError> {
	check_iso(iso)?;
	let sha = sha256_file(iso).map_err(|error| {
		EngineError::new(
			"base.missing",
			format!("{} cannot be read: {error}", iso.display()),
		)
	})?;
	let text = reader.xorriso(&[
		"-indev".as_ref(),
		iso.as_os_str(),
		"-pvd_info".as_ref(),
		"-report_el_torito".as_ref(),
		"plain".as_ref(),
		"-find".as_ref(),
		"/".as_ref(),
		"-type".as_ref(),
		"f".as_ref(),
	])?;
	let files: Vec<String> = splitlines(&text)
		.into_iter()
		.filter(|line| line.starts_with('\''))
		.filter_map(first_path)
		.collect();
	let folder: PathBuf = ensure(work, &["extract", &sha, "probe"]).map_err(|error| {
		EngineError::new(
			"folder.unsafe",
			format!("the work folder cannot be used: {error}"),
		)
	})?;
	let wanted: Vec<&str> = EXTRACTED
		.iter()
		.copied()
		.filter(|name| files.iter().any(|file| file == name))
		.collect();
	if !wanted.is_empty() {
		let mut args: Vec<std::ffi::OsString> =
			vec!["-osirrox".into(), "on".into(), "-indev".into(), iso.into()];
		for name in &wanted {
			let target = folder.join(name);
			if let Some(parent) = target.parent() {
				let _ = std::fs::create_dir_all(parent);
			}
			let _ = std::fs::remove_file(&target);
			args.push("-extract".into());
			args.push(format!("/{name}").into());
			args.push(target.into());
		}
		let refs: Vec<&std::ffi::OsStr> = args.iter().map(|arg| arg.as_os_str()).collect();
		reader.xorriso(&refs)?;
	}
	let setup = setup(&folder)?;
	let reactos_inf = match read_inf(&folder.join("i386/reactos.inf"))? {
		Some(inf) => inf
			.lines
			.iter()
			.map(|line| line.text.as_str())
			.collect::<Vec<_>>()
			.join("\n"),
		None => String::new(),
	};
	let publisher = pvd_field(&text, "Publisher Id");
	let size = std::fs::metadata(iso).map(|meta| meta.len()).unwrap_or(0);
	Ok(json!({
		"schema": 1,
		"iso": {
			"sha256": sha,
			"size": size,
			"volume": pvd_field(&text, "Volume Id"),
			"publisher": publisher,
			"created": pvd_field(&text, "Creation Time"),
		},
		"kind": classify(&files, &publisher, &setup),
		"boot": boot(&text, iso),
		"setup": {"cabinets": setup.cabinets, "hive_infs": setup.hive_infs, "unattended": setup.unattended},
		"features": features(&files, &reactos_inf, &text_of(&folder.join("README-AFTERGLOW.txt"))),
		"files": files.len(),
	}))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn names(items: &[&str]) -> Vec<String> {
		items.iter().map(|item| item.to_string()).collect()
	}

	#[test]
	fn shlex_reads_what_xorriso_quotes() {
		assert_eq!(shlex_split("'/i386/a b.txt'").unwrap(), ["/i386/a b.txt"]);
		assert_eq!(
			shlex_split("'/it'\"'\"'s.txt' x").unwrap(),
			["/it's.txt", "x"]
		);
		assert_eq!(shlex_split("\"a\\\"b\" c\\ d").unwrap(), ["a\"b", "c d"]);
		assert_eq!(shlex_split("''").unwrap(), [""]);
		assert!(shlex_split("'open").is_err());
	}

	#[test]
	fn splitlines_breaks_where_python_does() {
		assert_eq!(
			splitlines("a\nb\r\nc\rd\u{2028}e\u{85}"),
			["a", "b", "c", "d", "e"]
		);
		assert_eq!(splitlines("a\n\nb\n"), ["a", "", "b"]);
		assert!(splitlines("").is_empty());
	}

	#[test]
	fn the_volume_descriptor_fields_are_read_like_the_python_regex() {
		let text = "Volume Id    : Afterglow\nPublisher Id : Liminal HQ  \nCreation Time: 2026010100000000\n";
		assert_eq!(pvd_field(text, "Volume Id"), "Afterglow");
		assert_eq!(pvd_field(text, "Publisher Id"), "Liminal HQ");
		assert_eq!(pvd_field(text, "Creation Time"), "2026010100000000");
		assert_eq!(pvd_field(text, "Absent"), "");
		// `\s?` may take the line end, as it does in Python: an empty field reads the next line.
		assert_eq!(pvd_field("Volume Id :\nNext\n", "Volume Id"), "Next");
	}

	#[test]
	fn the_boot_lines_are_read() {
		let text = "El Torito boot img :   1  BIOS  y   none  0x0000  0x00  4  1234\nEl Torito img path :   1  /loader/isoboot.bin\n";
		let folder = tempfile::tempdir().unwrap();
		let iso = folder.path().join("x.iso");
		let mut data = vec![0u8; 1024];
		data[510] = 0x55;
		data[511] = 0xaa;
		std::fs::write(&iso, data).unwrap();
		let found = boot(text, &iso);
		assert_eq!(found["platform"], "x86");
		assert_eq!(found["image"], "loader/isoboot.bin");
		assert_eq!(found["load_size"], 4);
		assert_eq!(found["emulation"], "none");
		assert_eq!(found["hybrid_mbr"], true);
		assert!(boot("nothing", &iso).is_null());
	}

	#[test]
	fn classification_follows_the_forks_rules() {
		let setup = Setup {
			cabinets: names(&["reactos.cab"]),
			..Setup::default()
		};
		let fork = names(&[
			"README-AFTERGLOW.txt",
			"AFTERGLOW-CHANGES.txt",
			"i386/reactos.cab",
		]);
		assert_eq!(classify(&fork, PUBLISHER, &setup), "afterglow-fork");
		assert_eq!(classify(&fork, "Someone else", &setup), "unknown");
		assert_eq!(classify(&fork[..1], PUBLISHER, &setup), "unknown");
		let mut old = fork.clone();
		old.push("i386/AFTERGLOW.cab".into());
		assert_eq!(classify(&old, PUBLISHER, &setup), "rl-disc");
		let odd = Setup {
			cabinets: names(&["a.cab"]),
			..Setup::default()
		};
		assert_eq!(classify(&fork, PUBLISHER, &odd), "unknown");
		assert_eq!(
			classify(&fork, PUBLISHER, &Setup::default()),
			"afterglow-fork"
		);
	}

	#[test]
	fn features_come_from_files_the_inf_and_the_readme() {
		let mut files: Vec<String> = (0..10)
			.map(|n| format!("reactos/Resources/Themes/Afterglow/t{n}.theme"))
			.collect();
		files.push("reactos/system32/agstars.scr".into());
		files.push("reactos/fonts/AGLUI.TTF".into());
		files.push("Program Files/Porchlight/AGPORCH.EXE".into());
		let found = features(&files, "wine_gecko=1", "OfferAddons is documented");
		assert_eq!(
			found,
			[
				"addons-switch",
				"optional-gecko",
				"porchlight",
				"savers",
				"themes-10",
				"typography",
				"ui-font"
			]
		);
		assert!(features(&[], "", "").is_empty());
		assert!(!is_saver("reactos/system32/sub/agx.scr"));
	}

	#[test]
	fn unattended_setup_is_read_across_lines_like_the_python_regex() {
		assert!(unattended_in("UnattendSetupEnabled = yes\n"));
		assert!(unattended_in("x=1\n  unattendsetupenabled =\n  YES"));
		assert!(!unattended_in("UnattendSetupEnabled = yesterday"));
		assert!(!unattended_in("UnattendSetupEnabled = no"));
		assert!(!unattended_in("; UnattendSetupEnabled = yes"));
	}

	#[test]
	fn a_text_file_and_a_missing_file_are_base_missing() {
		let folder = tempfile::tempdir().unwrap();
		let text = folder.path().join("notes.txt");
		std::fs::write(&text, "not a disc").unwrap();
		for path in [
			text,
			folder.path().join("gone.iso"),
			folder.path().to_path_buf(),
		] {
			assert_eq!(check_iso(&path).unwrap_err().code, "base.missing");
		}
	}
}
