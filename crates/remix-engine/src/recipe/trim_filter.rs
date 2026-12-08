// The INF filters: take exact lines out of `reactos.inf`, `registry.inf` and the INFs in `reactos.cab`, and drop the `[Directories]` lines
// a removal leaves without a file. Every byte an edit does not mean to change is kept (`disc::inf`: UTF-16LE with a byte order mark, the
// original line ends).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `trim/filter.py`. The audit's name match was a regular expression with a look-behind and a look-ahead; here it is an explicit,
//! case-insensitive check of the character on each side against the same edge set.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::core::errors::EngineError;
use crate::disc::cab::{READER, Reader};
use crate::disc::inf::{InfFile, casefold, lstrip, py_repr, strip};
use crate::disc::isoread::{tail_chars, universal_newlines};
use crate::host::process::ToolCall;
use crate::recipe::schema::trimdata::Entry;

fn unknown(subject: &str, message: impl Into<String>) -> EngineError {
	EngineError::new("trim.unknown", message).with_subject(subject)
}

/// The span of a section of `inf`, `trim.unknown` when it has none.
pub fn section_lines(
	inf: &InfFile,
	name: &str,
	label: &str,
) -> Result<(usize, usize), EngineError> {
	inf.section_span(name)
		.map_err(|_| unknown(label, format!("{label} has no [{name}] section")))
}

fn is_digits(text: &str) -> bool {
	!text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// A line's text split at its last `=`, as Python's `rpartition`: everything before, and everything after (the whole line if no `=`).
fn rpartition(text: &str) -> (&str, &str) {
	match text.rsplit_once('=') {
		Some((name, number)) => (name, number),
		None => ("", text),
	}
}

/// Takes each `name=directory id` entry out of `[SourceFiles]`, which must hold it exactly once (`trim.unknown` otherwise). Returns the
/// ids of the directories that lost a file.
pub fn remove_source_files(
	inf: &mut InfFile,
	entries: &BTreeSet<(String, i64)>,
	label: &str,
) -> Result<Vec<i64>, EngineError> {
	let (start, end) = section_lines(inf, "SourceFiles", label)?;
	let mut found: BTreeMap<(String, i64), Vec<usize>> = entries
		.iter()
		.map(|key| (key.clone(), Vec::new()))
		.collect();
	for index in start + 1..end {
		let text = strip(&inf.lines[index].text);
		let (name, number) = rpartition(text);
		let number = strip(number);
		if is_digits(number)
			&& let Ok(number) = number.parse::<i64>()
			&& let Some(hits) = found.get_mut(&(casefold(strip(name)), number))
		{
			hits.push(index);
		}
	}
	for (key, hits) in &found {
		if hits.len() != 1 {
			let word = if hits.is_empty() {
				"is not in"
			} else {
				"is listed more than once in"
			};
			let shown = format!("{}={}", key.0, key.1);
			return Err(unknown(
				&shown,
				format!("{shown} {word} {label} [SourceFiles]"),
			));
		}
	}
	let mut gone: Vec<usize> = found.values().map(|hits| hits[0]).collect();
	gone.sort_unstable_by(|a, b| b.cmp(a));
	for index in gone {
		inf.lines.remove(index);
	}
	let ids: BTreeSet<i64> = entries.iter().map(|key| key.1).collect();
	Ok(ids.into_iter().collect())
}

/// Drops the `[Directories]` line of each touched directory that no remaining `[SourceFiles]` line uses, so Setup does not make it empty.
/// A directory that no line used before is not touched. Returns the ids dropped.
pub fn prune_directories(
	inf: &mut InfFile,
	touched: &[i64],
	label: &str,
) -> Result<Vec<i64>, EngineError> {
	let (start, end) = section_lines(inf, "SourceFiles", label)?;
	let mut used: BTreeSet<i64> = BTreeSet::new();
	for index in start + 1..end {
		let number = strip(rpartition(strip(&inf.lines[index].text)).1);
		if is_digits(number)
			&& let Ok(number) = number.parse::<i64>()
		{
			used.insert(number);
		}
	}
	let (start, end) = section_lines(inf, "Directories", label)?;
	let mut dropped = Vec::new();
	for index in (start + 1..end).rev() {
		let text = &inf.lines[index].text;
		let number = strip(text.split('=').next().unwrap_or(""));
		if is_digits(number)
			&& let Ok(number) = number.parse::<i64>()
			&& touched.contains(&number)
			&& !used.contains(&number)
		{
			dropped.push(number);
			inf.lines.remove(index);
		}
	}
	dropped.sort_unstable();
	Ok(dropped)
}

/// Takes each of `lines` (the exact text, without the line end) out of the file, or out of `section`; each must be there exactly once.
pub fn remove_exact(
	inf: &mut InfFile,
	lines: &[String],
	label: &str,
	section: Option<&str>,
) -> Result<(), EngineError> {
	let (mut start, mut end) = (0, inf.lines.len());
	if let Some(section) = section {
		let (from, to) = section_lines(inf, section, label)?;
		start = from + 1;
		end = to;
	}
	for text in lines {
		let hits: Vec<usize> = (start..end)
			.filter(|&index| inf.lines[index].text == *text)
			.collect();
		if hits.len() != 1 {
			let where_ = match section {
				None => label.to_string(),
				Some(section) => format!("{label} [{section}]"),
			};
			let word = if hits.is_empty() {
				"is not in"
			} else {
				"is in more than once, so it cannot be told apart in"
			};
			return Err(unknown(
				text,
				format!("the line {} {word} {where_}", py_repr(text)),
			));
		}
		inf.lines.remove(hits[0]);
		end -= 1;
	}
	Ok(())
}

fn is_comment(text: &str) -> bool {
	text.trim_start_matches(['\u{feff}', ' ', '\t'])
		.starts_with(';')
}

/// A section's lines that say something: not blank and not a comment.
pub fn content_lines(inf: &InfFile, section: &str) -> Vec<String> {
	inf.section_lines(section)
		.unwrap_or_default()
		.into_iter()
		.filter(|text| !strip(text).is_empty() && !is_comment(text))
		.collect()
}

/// The `(file, line)` of every `[ShortcutFolders]` line, in any of `infs`, whose section holds no shortcut in any of them: Setup would make
/// a Start menu folder for it and leave it empty.
pub fn empty_folder_lines(infs: &[(String, InfFile)]) -> Vec<(String, String)> {
	let mut filled: BTreeSet<String> = BTreeSet::new();
	for (_, inf) in infs {
		for section in inf.sections() {
			if section != "ShortcutFolders" && !content_lines(inf, &section).is_empty() {
				filled.insert(casefold(&section));
			}
		}
	}
	let mut empty = Vec::new();
	for (name, inf) in infs {
		if !inf
			.sections()
			.iter()
			.any(|section| section == "ShortcutFolders")
		{
			continue;
		}
		for text in inf.section_lines("ShortcutFolders").unwrap_or_default() {
			let section = strip(text.split('=').next().unwrap_or("")).to_string();
			if !section.is_empty()
				&& !lstrip(&text).starts_with(';')
				&& !filled.contains(&casefold(&section))
			{
				empty.push((name.clone(), text));
			}
		}
	}
	empty
}

/// The file `name` of `reactos.cab` (a name it holds once), checked against the kit's size and SHA-256 for it (`guard.mismatch`).
pub fn read_cabinet_file(
	reader: &Reader<'_>,
	cabinet: &Path,
	name: &str,
	row: &Value,
) -> Result<Vec<u8>, EngineError> {
	let Some(found) = reader.tools.find(READER) else {
		return Err(EngineError::new(
			"tool.missing",
			format!("{READER} is not installed; it reads the cabinet"),
		)
		.with_subject(READER));
	};
	let call = ToolCall::new(
		found.path,
		[
			"-q".into(),
			"-p".into(),
			"-F".into(),
			name.into(),
			reader.flavour.arg(cabinet),
		],
	);
	let cabinet_name = cabinet
		.file_name()
		.map(|name| name.to_string_lossy().into_owned())
		.unwrap_or_default();
	let failed = |why: String| {
		unknown(
			name,
			format!("{READER} could not read {name} from {cabinet_name}: {why}"),
		)
	};
	let done = reader
		.runner
		.run(&call)
		.map_err(|error| failed(error.to_string()))?;
	if done.code != Some(0) {
		let stderr = universal_newlines(&done.stderr);
		return Err(failed(tail_chars(strip(&stderr), 200)));
	}
	let data = done.stdout;
	let size = row["size"].as_u64().unwrap_or(u64::MAX);
	if data.len() as u64 != size
		|| hex::encode(Sha256::digest(&data)) != row["sha256"].as_str().unwrap_or("")
	{
		return Err(EngineError::new(
			"guard.mismatch",
			format!("{name} in {cabinet_name} is not the file the base kit lists"),
		)
		.with_subject(name));
	}
	Ok(data)
}

/// The characters a file name cannot hold, and a comma, an equals sign, a space and a tab: the edge of a name in an INF line.
pub const EDGE: &str = "\\/:*?\"<>|,= \t";

fn lower(c: char) -> char {
	let mut folded = c.to_lowercase();
	match (folded.next(), folded.next()) {
		(Some(one), None) => one,
		_ => c,
	}
}

/// A match for a file name with its extension, bounded on both sides by a character that cannot be in a file name, or by a comma, an
/// equals sign, a space or the end of the line: `georgia.ttf` is found in `\Fonts\georgia.ttf,0`, `Georgia` is not. Without case.
#[derive(Debug, Clone)]
pub struct NamePattern {
	name: Vec<char>,
}

impl NamePattern {
	/// A pattern for `name`.
	pub fn new(name: &str) -> Self {
		Self {
			name: name.chars().map(lower).collect(),
		}
	}

	/// Whether `text` holds the name between two edges.
	pub fn is_match(&self, text: &str) -> bool {
		let chars: Vec<char> = text.chars().collect();
		let width = self.name.len();
		if width == 0 || width > chars.len() {
			return width == 0;
		}
		(0..=chars.len() - width).any(|start| {
			(start == 0 || EDGE.contains(chars[start - 1]))
				&& (start + width == chars.len() || EDGE.contains(chars[start + width]))
				&& chars[start..start + width]
					.iter()
					.zip(&self.name)
					.all(|(have, want)| lower(*have) == *want)
		})
	}
}

/// One pattern for each distinct name of `entries`.
pub fn entry_names(entries: &[&Entry]) -> Vec<NamePattern> {
	let mut seen: BTreeSet<&str> = BTreeSet::new();
	entries
		.iter()
		.filter(|entry| seen.insert(entry.name.as_str()))
		.map(|entry| NamePattern::new(&entry.name))
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn inf(text: &str) -> InfFile {
		InfFile::new(text.as_bytes()).unwrap()
	}

	fn set(keys: &[(&str, i64)]) -> BTreeSet<(String, i64)> {
		keys.iter()
			.map(|(name, id)| (name.to_string(), *id))
			.collect()
	}

	const SOURCES: &str = "[Directories]\r\n1 = x\r\n2 = y\r\n3 = z\r\n\r\n[SourceFiles]\r\na.txt=1\r\nb.txt=2\r\nB.TXT=3\r\nc.txt=3\r\n";

	#[test]
	fn a_source_line_comes_out_once_and_every_other_byte_stays() {
		let mut file = inf(SOURCES);
		let ids = remove_source_files(&mut file, &set(&[("a.txt", 1)]), "x").unwrap();
		assert_eq!(ids, [1]);
		assert_eq!(
			String::from_utf8(file.to_bytes()).unwrap(),
			SOURCES.replace("a.txt=1\r\n", "")
		);
	}

	#[test]
	fn a_name_listed_under_two_folders_goes_from_one_only() {
		let mut file = inf(SOURCES);
		remove_source_files(&mut file, &set(&[("b.txt", 3)]), "x").unwrap();
		let text = String::from_utf8(file.to_bytes()).unwrap();
		assert!(text.contains("b.txt=2") && !text.contains("B.TXT=3"));
	}

	#[test]
	fn a_source_line_that_is_not_there_or_is_there_twice_is_refused() {
		let mut file = inf(SOURCES);
		let error = remove_source_files(&mut file, &set(&[("zzz.txt", 1)]), "i386/reactos.inf")
			.unwrap_err();
		assert_eq!(error.code, "trim.unknown");
		assert_eq!(
			error.message,
			"zzz.txt=1 is not in i386/reactos.inf [SourceFiles]"
		);
		let mut twice = inf("[SourceFiles]\r\na.txt=1\r\nA.txt=1\r\n");
		let error = remove_source_files(&mut twice, &set(&[("a.txt", 1)]), "x").unwrap_err();
		assert!(error.message.contains("is listed more than once in"));
	}

	#[test]
	fn a_directory_goes_only_when_its_last_file_does() {
		let mut file = inf(SOURCES);
		let touched =
			remove_source_files(&mut file, &set(&[("a.txt", 1), ("c.txt", 3)]), "x").unwrap();
		let dropped = prune_directories(&mut file, &touched, "x").unwrap();
		assert_eq!(dropped, [1]);
		let text = String::from_utf8(file.to_bytes()).unwrap();
		assert!(text.contains("3 = z") && !text.contains("1 = x") && text.contains("2 = y"));
	}

	#[test]
	fn an_exact_line_must_be_there_exactly_once_and_a_section_scopes_it() {
		let mut file = inf("[A]\r\nx\r\ny\r\n[B]\r\nx\r\nx\r\n");
		remove_exact(&mut file, &["y".to_string()], "f", None).unwrap();
		assert!(remove_exact(&mut file, &["x".to_string()], "f", None).is_err());
		remove_exact(&mut file, &["x".to_string()], "f", Some("A")).unwrap();
		let error = remove_exact(&mut file, &["x".to_string()], "f", Some("B")).unwrap_err();
		assert!(error.message.contains("cannot be told apart in f [B]"));
		let error = remove_exact(&mut file, &["q".to_string()], "f", Some("A")).unwrap_err();
		assert_eq!(error.message, "the line 'q' is not in f [A]");
	}

	#[test]
	fn the_audit_matches_a_file_name_with_its_extension_and_stops_at_its_edge() {
		let pattern = NamePattern::new("georgia.ttf");
		assert!(pattern.is_match("%SystemRoot%\\Fonts\\georgia.ttf,0"));
		assert!(pattern.is_match("GEORGIA.TTF"));
		assert!(pattern.is_match("a=Georgia.ttf"));
		assert!(!pattern.is_match("Georgia"));
		assert!(!pattern.is_match("xgeorgia.ttf"));
		assert!(!pattern.is_match("georgia.ttfx"));
		assert!(!pattern.is_match("georgia.ttf.bak"));
	}

	#[test]
	fn a_shortcut_folder_for_an_empty_section_is_found() {
		let one = (
			"a.inf".to_string(),
			inf(
				"[ShortcutFolders]\r\nGames=2, x\r\nTools=2, y\r\n[Tools]\r\nline\r\n[Games]\r\n; none\r\n",
			),
		);
		let found = empty_folder_lines(&[one]);
		assert_eq!(found, [("a.inf".to_string(), "Games=2, x".to_string())]);
		let other = ("b.inf".to_string(), inf("[Games]\r\nthing\r\n"));
		let one = (
			"a.inf".to_string(),
			inf("[ShortcutFolders]\r\nGames=2, x\r\n[Games]\r\n; none\r\n"),
		);
		assert!(empty_folder_lines(&[one, other]).is_empty());
	}
}
