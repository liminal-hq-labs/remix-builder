// Reads a cabinet through `cabextract`: list its members and hash what is in them, for `cab-tree.json`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The reading half of `cab.py`. `reactos.cab` holds the same name more than once (`notepad.exe` is in two folders), so it cannot be
//! extracted into one folder. Its files are read as one stream (`cabextract -p`), which writes them back to back in the order
//! `cabextract -l` lists them, and split by size; nothing reaches the disk. `gcab` refuses a cabinet with a repeated name, so it is not
//! the reader. The writing half is in `cab_write.rs`.
//!
//! The tools spell paths in their own way on Windows (a UCRT64 `cabextract` wants `/` separators, and `gcab` fails past 260
//! characters), so the spelling a path gets on its way to a tool is a parameter, [`PathFlavour`].

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ffi::OsString;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use regex_lite::Regex;
use serde_json::{Value, json};

use super::inf::{InfFile, py_path, strip};
use super::isoread::{tail_chars, universal_newlines};
use crate::core::errors::EngineError;
use crate::core::hashing::sha256_file;
use crate::host::process::{ToolCall, ToolRunner};
use crate::host::tools::Tools;

/// The tool that reads the cabinet.
pub const READER: &str = "cabextract";
const BLOCK: usize = 1 << 20;

/// How a path is spelled when it is handed to a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PathFlavour {
	/// As the host spells it.
	#[default]
	Native,
	/// With `/` for every `\`, which a MinGW or Cygwin tool reads on Windows.
	Forward,
}

impl PathFlavour {
	/// `path` as the tool is to be given it.
	pub fn arg(self, path: &Path) -> OsString {
		match self {
			Self::Native => path.as_os_str().to_owned(),
			Self::Forward => path.to_string_lossy().replace('\\', "/").into(),
		}
	}
}

/// What reading a cabinet needs of the outside world.
pub struct Reader<'a> {
	/// Finds `cabextract`.
	pub tools: &'a Tools,
	/// Runs it for its listing.
	pub runner: &'a dyn ToolRunner,
	/// How paths are spelled to it.
	pub flavour: PathFlavour,
}

fn missing() -> EngineError {
	EngineError::new(
		"tool.missing",
		format!("{READER} is not installed; it reads the cabinet"),
	)
	.with_subject(READER)
}

/// The first dotted number a tool prints for its version flag, or `None` when it is not installed.
pub fn tool_version(
	tools: &Tools,
	runner: &dyn ToolRunner,
	name: &str,
	flag: &str,
) -> Option<String> {
	let found = tools.find(name)?;
	let output = runner.run(&ToolCall::new(found.path, [flag])).ok()?;
	let text = format!(
		"{}{}",
		universal_newlines(&output.stdout),
		universal_newlines(&output.stderr)
	);
	let pattern = Regex::new(r"\d+(?:\.\d+)+").expect("a valid pattern");
	pattern.find(&text).map(|found| found.as_str().to_string())
}

fn is_digits(text: &str) -> bool {
	!text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// `(name, size)` for each file in the cabinet, in the order they are stored.
pub fn members(reader: &Reader<'_>, cabinet: &Path) -> Result<Vec<(String, u64)>, EngineError> {
	let Some(found) = reader.tools.find(READER) else {
		return Err(missing());
	};
	let subject = py_path(cabinet);
	let name = cabinet
		.file_name()
		.map(|name| name.to_string_lossy().into_owned())
		.unwrap_or_default();
	let call = ToolCall::new(
		found.path,
		[OsString::from("-l"), reader.flavour.arg(cabinet)],
	);
	let output = reader.runner.run(&call).map_err(|error| {
		EngineError::new(
			"kit.mismatch",
			format!("{READER} could not list {name}: {error}"),
		)
		.with_subject(subject.clone())
	})?;
	if output.code != Some(0) {
		let said = universal_newlines(&output.stderr);
		return Err(EngineError::new(
			"kit.mismatch",
			format!(
				"{READER} could not list {name}: {}",
				tail_chars(strip(&said), 200)
			),
		)
		.with_subject(subject));
	}
	let text = universal_newlines(&output.stdout);
	let mut found = Vec::new();
	for line in super::probe::splitlines(&text) {
		let parts: Vec<&str> = line.split('|').map(strip).collect();
		if parts.len() == 3
			&& is_digits(parts[0])
			&& let Ok(size) = parts[0].parse::<u64>()
		{
			found.push((parts[2].to_string(), size));
		}
	}
	Ok(found)
}

/// `reactos.inf`'s `[SourceFiles]` as `(name, directory id)` rows, and its `[Directories]` as `{id: path}` with `/` separators.
#[allow(clippy::type_complexity)]
pub fn inf_rows(inf: &[u8]) -> Result<(Vec<(String, i64)>, BTreeMap<i64, String>), EngineError> {
	let fail = |error: String| {
		EngineError::new("kit.mismatch", format!("reactos.inf: {error}"))
			.with_subject("i386/reactos.inf")
	};
	let file = InfFile::new(inf).map_err(|error| fail(error.to_string()))?;
	let source_lines = file
		.section_lines("SourceFiles")
		.map_err(|error| fail(error.to_string()))?;
	let directory_lines = file
		.section_lines("Directories")
		.map_err(|error| fail(error.to_string()))?;
	let mut directories = BTreeMap::new();
	for line in directory_lines {
		let (number, _, value) = partition(&line);
		if is_digits(strip(number))
			&& let Ok(number) = strip(number).parse::<i64>()
		{
			directories.insert(
				number,
				strip(value)
					.trim_matches('"')
					.replace('\\', "/")
					.trim_matches('/')
					.to_string(),
			);
		}
	}
	let mut rows = Vec::new();
	for line in source_lines {
		let (name, _, number) = partition(&line);
		if !strip(name).is_empty()
			&& is_digits(strip(number))
			&& let Ok(number) = strip(number).parse::<i64>()
		{
			rows.push((strip(name).to_string(), number));
		}
	}
	Ok((rows, directories))
}

/// Python's `str.partition("=")`: the text before the first `=`, whether there was one, and the text after it.
fn partition(line: &str) -> (&str, bool, &str) {
	match line.split_once('=') {
		Some((before, after)) => (before, true, after),
		None => (line, false, ""),
	}
}

/// For each stored member, the index of the `[SourceFiles]` row it belongs to: a name that is repeated pairs in order. Raises
/// `kit.mismatch` naming the file in each list when the two disagree.
pub fn pair(
	cabinet_name: &str,
	listed: &[(String, i64)],
	stored: &[(String, u64)],
) -> Result<Vec<usize>, EngineError> {
	let mut waiting: HashMap<String, VecDeque<usize>> = HashMap::new();
	let mut first_seen: Vec<String> = Vec::new();
	for (index, (name, _)) in listed.iter().enumerate() {
		let key = name.to_lowercase();
		if !waiting.contains_key(&key) {
			first_seen.push(key.clone());
		}
		waiting.entry(key).or_default().push_back(index);
	}
	let mut order = Vec::new();
	let mut unlisted: Vec<&str> = Vec::new();
	for (name, _) in stored {
		match waiting
			.get_mut(&name.to_lowercase())
			.and_then(VecDeque::pop_front)
		{
			Some(index) => order.push(index),
			None => unlisted.push(name),
		}
	}
	let mut absent: Vec<&str> = Vec::new();
	for key in &first_seen {
		for index in &waiting[key] {
			absent.push(&listed[*index].0);
		}
	}
	if !absent.is_empty() || !unlisted.is_empty() {
		let mut problems = Vec::new();
		if !absent.is_empty() {
			absent.sort_unstable();
			problems.push(format!(
				"reactos.inf lists {} file(s) that {cabinet_name} does not hold, such as {}",
				absent.len(),
				absent[0]
			));
		}
		if !unlisted.is_empty() {
			unlisted.sort_unstable();
			problems.push(format!(
				"{cabinet_name} holds {} file(s) that reactos.inf does not list, such as {}",
				unlisted.len(),
				unlisted[0]
			));
		}
		return Err(
			EngineError::new("kit.mismatch", problems.join("; ")).with_subject("i386/reactos.inf")
		);
	}
	Ok(order)
}

/// The `cab-tree.json` document: every `[SourceFiles]` entry with its directory and the size and SHA-256 of what the cabinet holds.
/// `digest` is the cabinet's SHA-256 when the caller has it.
pub fn tree_document(
	reader: &Reader<'_>,
	cabinet: &Path,
	inf: &[u8],
	folder: &str,
	digest: Option<&str>,
) -> Result<Value, EngineError> {
	let Some(found) = reader.tools.find(READER) else {
		return Err(missing());
	};
	let (listed, directories) = inf_rows(inf)?;
	let stored = members(reader, cabinet)?;
	let name = cabinet
		.file_name()
		.map(|name| name.to_string_lossy().into_owned())
		.unwrap_or_default();
	let order = pair(&name, &listed, &stored)?;
	let mut hashes: BTreeMap<usize, (u64, String)> = BTreeMap::new();
	let mut child = Command::new(&found.path)
		.args(["-q", "-p"])
		.arg(reader.flavour.arg(cabinet))
		.stdout(Stdio::piped())
		.spawn()
		.map_err(|error| {
			EngineError::new(
				"kit.mismatch",
				format!("{READER} could not read {name}: {error}"),
			)
			.with_subject(py_path(cabinet))
		})?;
	let mut stream = child.stdout.take().expect("the stream is piped");
	let mut buffer = vec![0u8; BLOCK];
	let mut outcome = Ok(());
	'members: for ((member, size), row) in stored.iter().zip(&order) {
		let mut hasher = <sha2::Sha256 as sha2::Digest>::new();
		let mut left = *size;
		while left > 0 {
			let want = left.min(BLOCK as u64) as usize;
			let got = match stream.read(&mut buffer[..want]) {
				Ok(0) | Err(_) => {
					outcome = Err(EngineError::new(
						"kit.mismatch",
						format!("{name} ended inside {member}"),
					)
					.with_subject(py_path(cabinet)));
					break 'members;
				}
				Ok(got) => got,
			};
			sha2::Digest::update(&mut hasher, &buffer[..got]);
			left -= got as u64;
		}
		hashes.insert(*row, (*size, hex::encode(sha2::Digest::finalize(hasher))));
	}
	drop(stream);
	let _ = child.wait();
	outcome?;
	let files: Vec<Value> = listed
		.iter()
		.enumerate()
		.map(|(index, (member, dir_id))| {
			let (size, sha256) = &hashes[&index];
			json!({
				"name": member,
				"dir_id": dir_id,
				"dir": directories.get(dir_id).cloned().unwrap_or_default(),
				"size": size,
				"sha256": sha256,
			})
		})
		.collect();
	let sha256 = match digest {
		Some(digest) => digest.to_string(),
		None => sha256_file(cabinet).map_err(|error| {
			EngineError::new("kit.mismatch", format!("{name} cannot be read: {error}"))
				.with_subject(py_path(cabinet))
		})?,
	};
	Ok(json!({"schema": 1, "cabinet": folder, "sha256": sha256, "files": files}))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn row(name: &str, id: i64) -> (String, i64) {
		(name.to_string(), id)
	}

	#[test]
	fn a_name_listed_twice_pairs_with_the_cabinets_copies_in_order() {
		let listed = [row("a.exe", 1), row("b.dll", 1), row("a.exe", 2)];
		let stored = [
			("a.exe".to_string(), 10),
			("A.EXE".to_string(), 10),
			("b.dll".to_string(), 5),
		];
		assert_eq!(pair("x.cab", &listed, &stored).unwrap(), [0, 2, 1]);
	}

	#[test]
	fn a_disagreement_names_a_file_in_each_list() {
		let listed = [row("a.exe", 1), row("ghost.txt", 1)];
		let stored = [("a.exe".to_string(), 1), ("extra.txt".to_string(), 1)];
		let error = pair("reactos.cab", &listed, &stored).unwrap_err();
		assert_eq!(error.code, "kit.mismatch");
		assert_eq!(
			error.message,
			"reactos.inf lists 1 file(s) that reactos.cab does not hold, such as ghost.txt; \
			 reactos.cab holds 1 file(s) that reactos.inf does not list, such as extra.txt"
		);
		assert_eq!(error.subject.as_deref(), Some("i386/reactos.inf"));
	}

	#[test]
	fn the_inf_gives_its_rows_and_its_directories() {
		let inf =
			b"[Directories]\r\n1 = \"\\\"\r\n2=system32\r\n82 = \"Resources\\Themes\"\r\nx=3\r\n\
			[SourceFiles]\r\nhello.txt=1\r\nodd = 2\r\nbad=x\r\n=4\r\n";
		let (rows, directories) = inf_rows(inf).unwrap();
		assert_eq!(rows, [row("hello.txt", 1), row("odd", 2)]);
		assert_eq!(directories[&1], "");
		assert_eq!(directories[&2], "system32");
		assert_eq!(directories[&82], "Resources/Themes");
		assert_eq!(
			inf_rows(b"[Version]\r\n").unwrap_err().subject.as_deref(),
			Some("i386/reactos.inf")
		);
	}

	#[test]
	fn a_path_flavour_is_a_parameter() {
		let path = Path::new("C:\\work\\reactos.cab");
		assert_eq!(
			PathFlavour::Native.arg(path),
			OsString::from("C:\\work\\reactos.cab")
		);
		assert_eq!(
			PathFlavour::Forward.arg(path),
			OsString::from("C:/work/reactos.cab")
		);
	}
}
