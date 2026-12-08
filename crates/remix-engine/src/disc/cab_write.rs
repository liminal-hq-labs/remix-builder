// Write the remix's own cabinet and the INF beside it (the writing half of `cab.py`).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The remix cabinet: `gcab -c -z` over the members with fixed times and `TZ=UTC`, sorted by name without case, and `remix.inf` beside it
//! with its CRLF text and its quoting rules. `disc::cab` reads cabinets; this writes the one a remix adds.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use super::cab::{PathFlavour, tool_version};
use super::inf::{casefold, py_path, py_repr, strip};
use super::isoread::{tail_chars, universal_newlines};
use crate::core::errors::EngineError;
use crate::host::process::{ToolCall, ToolRunner};
use crate::host::tools::Tools;

/// The cabinet writer.
pub const WRITER: &str = "gcab";
const FORBIDDEN_NAME: &str = "\"\\/:*?<>|\r\n\t\0";

/// A file for the remix cabinet: its name, its bytes and the `[Directories]` id it installs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
	/// The file name.
	pub name: String,
	/// Its bytes.
	pub data: Vec<u8>,
	/// The directory id it installs to.
	pub dir_id: i64,
}

impl Member {
	/// A member.
	pub fn new(name: impl Into<String>, data: impl Into<Vec<u8>>, dir_id: i64) -> Self {
		Self {
			name: name.into(),
			data: data.into(),
			dir_id,
		}
	}
}

/// The installed `gcab` as `gcab VERSION`, or `none`.
pub fn writer_identity(tools: &Tools, runner: &dyn ToolRunner) -> String {
	match tool_version(tools, runner, WRITER, "--version") {
		Some(version) => format!("gcab {version}"),
		None => "none".to_string(),
	}
}

/// A file name for `remix.inf`: quoted when it holds a space, comma, semicolon, equals sign or bracket.
pub fn quote_inf_name(name: &str) -> String {
	if name.chars().any(|c| " ,;=[]".contains(c)) {
		format!("\"{name}\"")
	} else {
		name.to_string()
	}
}

/// A `[Directories]` value as `reactos.inf` spells it: `"\"` for the installation folder, else the path, quoted when it needs it.
fn directory_value(path: &str) -> String {
	if path.is_empty() {
		return "\"\\\"".to_string();
	}
	if path.chars().any(|c| " ,;=".contains(c)) {
		format!("\"{path}\"")
	} else {
		path.to_string()
	}
}

fn unsupported(message: impl Into<String>, subject: Option<&str>) -> EngineError {
	let error = EngineError::new("key.unsupported", message);
	match subject {
		Some(subject) => error.with_subject(subject),
		None => error,
	}
}

/// The members without repeats, or an `EngineError`: a name that is not a plain file name, an id with no directory, the same name twice in
/// one directory, or two different files with one name (a cabinet is flat, and `gcab` holds one file of each name).
pub fn check_members(
	members: &[Member],
	directories: &BTreeMap<i64, String>,
) -> Result<Vec<Member>, EngineError> {
	if members.is_empty() {
		return Err(unsupported("a cabinet needs at least one file", None));
	}
	let mut held: BTreeMap<String, &[u8]> = BTreeMap::new();
	let mut seen: BTreeSet<(String, i64)> = BTreeSet::new();
	for member in members {
		let name = &member.name;
		if name.is_empty()
			|| name.chars().any(|c| FORBIDDEN_NAME.contains(c))
			|| name != strip(name)
			|| name.starts_with(['-', '.'])
			|| name.chars().count() > 255
		{
			return Err(unsupported(
				format!(
					"{} is not a plain file name for the remix cabinet",
					py_repr(name)
				),
				Some(name),
			));
		}
		let Some(directory) = directories.get(&member.dir_id) else {
			return Err(unsupported(
				format!(
					"{name} installs to directory {}, which remix.inf does not list",
					member.dir_id
				),
				Some(name),
			));
		};
		let folded = casefold(name);
		if !seen.insert((folded.clone(), member.dir_id)) {
			let shown = if directory.is_empty() {
				"\\"
			} else {
				directory.as_str()
			};
			return Err(unsupported(
				format!("two files named {name} install to {shown}"),
				Some(name),
			));
		}
		let first = *held.entry(folded).or_insert(member.data.as_slice());
		if first != member.data.as_slice() {
			return Err(unsupported(
				format!(
					"two different files are named {name}: the remix cabinet holds one file of each name, so give one of them another name"
				),
				Some(name),
			));
		}
	}
	Ok(members.to_vec())
}

/// What a cabinet write needs of the host.
pub struct Cabinets<'a> {
	/// Finds `gcab`.
	pub tools: &'a Tools,
	/// Runs it.
	pub runner: &'a dyn ToolRunner,
	/// How paths are spelled to it.
	pub flavour: PathFlavour,
}

/// The remix's cabinet and the `.inf` beside it. `directories` maps each id to its path (`\` separators, `""` for the installation
/// folder). The INF lists each file under every directory id it is wanted in. Setup reads each `[Cabinets]` line in order and the later
/// cabinet's copy of a file wins, so `reactos.cab` stays byte for byte as shipped. `gcab -z` writes MSZIP blocks that each inflate on their
/// own, which is what Setup's decoder needs; file times are fixed and the time zone is UTC, so the cabinet is reproducible.
pub fn build_cabinet(
	host: &Cabinets<'_>,
	members: &[Member],
	directories: &BTreeMap<i64, String>,
	epoch: i64,
	scratch: &Path,
) -> Result<(Vec<u8>, Vec<u8>), EngineError> {
	let entries = check_members(members, directories)?;
	let Some(gcab) = host.tools.find(WRITER) else {
		return Err(EngineError::new(
			"tool.missing",
			format!("{WRITER} is not installed; it reads the cabinet"),
		)
		.with_subject(WRITER));
	};
	let unsafe_folder = |error: std::io::Error| {
		EngineError::new(
			"folder.unsafe",
			format!("{} cannot be written: {error}", py_path(scratch)),
		)
		.with_subject(py_path(scratch))
	};
	let folder = scratch.join("cabinet");
	if folder.exists() {
		std::fs::remove_dir_all(&folder).map_err(unsafe_folder)?;
	}
	std::fs::create_dir_all(&folder).map_err(unsafe_folder)?;
	let time = filetime::FileTime::from_unix_time(epoch, 0);
	let mut names: BTreeMap<String, String> = BTreeMap::new();
	for entry in &entries {
		if let std::collections::btree_map::Entry::Vacant(slot) = names.entry(casefold(&entry.name))
		{
			slot.insert(entry.name.clone());
			let path = folder.join(&entry.name);
			std::fs::write(&path, &entry.data).map_err(unsafe_folder)?;
			filetime::set_file_times(&path, time, time).map_err(unsafe_folder)?;
		}
	}
	let cabinet = scratch.join("remix.cab");
	let _ = std::fs::remove_file(&cabinet);
	let mut sorted: Vec<&String> = names.values().collect();
	sorted.sort_by_key(|name| casefold(name));
	let mut args: Vec<std::ffi::OsString> = vec![
		"-c".into(),
		"-z".into(),
		host.flavour.arg(&cabinet),
		"--".into(),
	];
	args.extend(sorted.iter().map(|name| (*name).into()));
	let mut call = ToolCall::new(gcab.path, args);
	call.cwd = Some(folder);
	call.env.push(("TZ".into(), "UTC".into()));
	let failed = |why: String| {
		EngineError::new("tool.missing", format!("gcab failed: {why}")).with_subject(WRITER)
	};
	let done = host
		.runner
		.run(&call)
		.map_err(|error| failed(error.to_string()))?;
	if done.code != Some(0) {
		let stderr = universal_newlines(&done.stderr);
		let said = if stderr.is_empty() {
			universal_newlines(&done.stdout)
		} else {
			stderr
		};
		return Err(failed(tail_chars(strip(&said), 300)));
	}
	let used: BTreeSet<i64> = entries.iter().map(|entry| entry.dir_id).collect();
	let mut listing: Vec<String> = vec![
		"[Version]".into(),
		"Signature = \"$Windows NT$\"".into(),
		String::new(),
		"[Directories]".into(),
	];
	for number in &used {
		listing.push(format!(
			"{number} = {}",
			directory_value(&directories[number])
		));
	}
	listing.push(String::new());
	listing.push("[SourceFiles]".into());
	let mut rows: Vec<&Member> = entries.iter().collect();
	rows.sort_by_key(|entry| (casefold(&entry.name), entry.dir_id));
	for entry in rows {
		listing.push(format!("{}={}", quote_inf_name(&entry.name), entry.dir_id));
	}
	let text = format!("{}\r\n", listing.join("\r\n"));
	if !text.is_ascii() {
		return Err(unsupported(
			"a file name in the remix cabinet is not ASCII, which remix.inf must be",
			None,
		));
	}
	let bytes = std::fs::read(&cabinet).map_err(unsafe_folder)?;
	Ok((bytes, text.into_bytes()))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn directories() -> BTreeMap<i64, String> {
		BTreeMap::from([
			(1, String::new()),
			(2, "system32".to_string()),
			(3, "Web\\My Papers".to_string()),
		])
	}

	#[test]
	fn names_are_quoted_when_the_inf_would_split_them() {
		assert_eq!(quote_inf_name("a.txt"), "a.txt");
		assert_eq!(quote_inf_name("a b.txt"), "\"a b.txt\"");
		assert_eq!(quote_inf_name("a[1].txt"), "\"a[1].txt\"");
		assert_eq!(directory_value(""), "\"\\\"");
		assert_eq!(directory_value("system32"), "system32");
		assert_eq!(directory_value("Web\\My Papers"), "\"Web\\My Papers\"");
	}

	#[test]
	fn the_same_name_twice_in_one_directory_is_refused() {
		let members = [Member::new("a.txt", "x", 1), Member::new("A.TXT", "x", 1)];
		let error = check_members(&members, &directories()).unwrap_err();
		assert_eq!(error.code, "key.unsupported");
		assert_eq!(error.message, "two files named A.TXT install to \\");
	}

	#[test]
	fn two_different_files_with_one_name_are_refused_and_two_equal_ones_are_not() {
		let different = [Member::new("a.txt", "x", 1), Member::new("a.txt", "y", 2)];
		let error = check_members(&different, &directories()).unwrap_err();
		assert!(
			error
				.message
				.starts_with("two different files are named a.txt")
		);
		let equal = [Member::new("a.txt", "x", 1), Member::new("a.txt", "x", 2)];
		assert_eq!(check_members(&equal, &directories()).unwrap().len(), 2);
	}

	#[test]
	fn a_name_that_is_not_plain_or_has_no_directory_is_refused() {
		for name in ["", " a", "-a", ".a", "a:b", "a/b"] {
			let error = check_members(&[Member::new(name, "x", 1)], &directories()).unwrap_err();
			assert_eq!(error.code, "key.unsupported", "{name:?}");
		}
		let error = check_members(&[Member::new("a", "x", 9)], &directories()).unwrap_err();
		assert_eq!(
			error.message,
			"a installs to directory 9, which remix.inf does not list"
		);
		assert_eq!(
			check_members(&[], &directories()).unwrap_err().message,
			"a cabinet needs at least one file"
		);
	}
}
