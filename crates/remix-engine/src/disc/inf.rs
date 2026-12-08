// Read and edit an INF or SIF file without disturbing what it does not touch: ANSI or UTF-16LE with a BOM, the original line ends,
// and every line the edit leaves alone come back byte for byte.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! INF and SIF files, as `inf.py` reads them. An ANSI file is decoded as Latin-1, which maps every byte to one character and back,
//! so an edit never changes a byte it did not mean to. Sections and keys are compared without case, as Setup does.
//!
//! This module also holds the small Python string rules the other modules share ([`is_space`], [`strip`], [`casefold`]).

use std::fmt;

/// The byte order mark of a UTF-16LE file.
pub const BOM: [u8; 2] = [0xff, 0xfe];

/// Whether `c` is whitespace to Python's `str.isspace`, `str.strip` and the `\s` of `re` (Unicode white space and `\x1c` to `\x1f`).
pub fn is_space(c: char) -> bool {
	c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Python's `str.strip()`.
pub fn strip(text: &str) -> &str {
	text.trim_matches(is_space)
}

/// Python's `str.lstrip()`.
pub fn lstrip(text: &str) -> &str {
	text.trim_start_matches(is_space)
}

/// Python's `str.casefold()` for the characters a name realistically holds: the lower case of every character, and the few that fold to
/// more than that (`ß` to `ss`, final sigma, the long s and the micro sign).
pub fn casefold(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		match c {
			'ß' | 'ẞ' => out.push_str("ss"),
			'ς' => out.push('σ'),
			'ſ' => out.push('s'),
			'µ' => out.push('μ'),
			'ŉ' => out.push_str("ʼn"),
			_ => out.extend(c.to_lowercase()),
		}
	}
	out
}

/// Python's `str(Path(text))`: repeated and trailing separators and `.` parts dropped, `.` for an empty path.
pub fn py_path(path: &std::path::Path) -> String {
	use std::path::Component;
	let mut root = String::new();
	let mut parts: Vec<String> = Vec::new();
	for component in path.components() {
		match component {
			Component::CurDir => {}
			Component::RootDir => root.push_str(std::path::MAIN_SEPARATOR_STR),
			Component::Prefix(prefix) => root.push_str(&prefix.as_os_str().to_string_lossy()),
			other => parts.push(other.as_os_str().to_string_lossy().into_owned()),
		}
	}
	let joined = parts.join(std::path::MAIN_SEPARATOR_STR);
	if root.is_empty() && joined.is_empty() {
		".".to_string()
	} else {
		format!("{root}{joined}")
	}
}

/// A section or line the edit named is not in the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfError(pub String);

impl fmt::Display for InfError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for InfError {}

/// One line of the file and its line end (empty for a last line without one).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
	/// The text without its line end.
	pub text: String,
	/// `\r\n`, `\n`, `\r` or nothing.
	pub eol: String,
}

/// An INF file as lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfFile {
	/// Whether the file was UTF-16LE with a BOM.
	pub utf16: bool,
	/// Every line, with its own line end.
	pub lines: Vec<Line>,
	/// The line end an inserted line gets: the one most lines use.
	pub eol: String,
}

/// The text of a section header line (`  [Name] trailing`), or `None` when the line is not a header: `^\s*\[([^\]]*)\]`.
fn header(line: &str) -> Option<&str> {
	let rest = lstrip(line).strip_prefix('[')?;
	let end = rest.find(']')?;
	Some(&rest[..end])
}

impl InfFile {
	/// Reads `data`. A UTF-16LE file that does not decode is an error (Python raises `UnicodeDecodeError`).
	pub fn new(data: &[u8]) -> Result<Self, InfError> {
		let utf16 = data.starts_with(&BOM);
		let text: String = if utf16 {
			let body = &data[BOM.len()..];
			if !body.len().is_multiple_of(2) {
				return Err(InfError(
					"the UTF-16 file ends in the middle of a character".into(),
				));
			}
			let units: Vec<u16> = body
				.as_chunks::<2>()
				.0
				.iter()
				.map(|pair| u16::from_le_bytes(*pair))
				.collect();
			String::from_utf16(&units)
				.map_err(|_| InfError("the UTF-16 file holds an unpaired surrogate".into()))?
		} else {
			data.iter().map(|&byte| char::from(byte)).collect()
		};
		let mut lines = Vec::new();
		let mut rest = text.as_str();
		while !rest.is_empty() {
			let end = rest.find(['\r', '\n']).unwrap_or(rest.len());
			let (line, tail) = rest.split_at(end);
			let eol = if tail.starts_with("\r\n") {
				"\r\n"
			} else if tail.starts_with('\n') {
				"\n"
			} else if tail.starts_with('\r') {
				"\r"
			} else {
				""
			};
			lines.push(Line {
				text: line.to_string(),
				eol: eol.to_string(),
			});
			rest = &tail[eol.len()..];
		}
		// The most common line end; a tie goes to the one seen first (Python's `max` over a set leaves a tie to the hash order).
		let mut counts: Vec<(&str, usize)> = Vec::new();
		for line in lines.iter().filter(|line| !line.eol.is_empty()) {
			match counts.iter_mut().find(|(kind, _)| *kind == line.eol) {
				Some((_, count)) => *count += 1,
				None => counts.push((line.eol.as_str(), 1)),
			}
		}
		let mut eol = "\r\n".to_string();
		let mut best = 0;
		for (kind, count) in counts {
			if count > best {
				best = count;
				eol = kind.to_string();
			}
		}
		Ok(Self { utf16, lines, eol })
	}

	/// The file as bytes, every untouched line as it came.
	pub fn to_bytes(&self) -> Vec<u8> {
		let text: String = self
			.lines
			.iter()
			.flat_map(|line| [line.text.as_str(), line.eol.as_str()])
			.collect();
		if self.utf16 {
			let mut out = BOM.to_vec();
			out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
			out
		} else {
			// Latin-1 text came from single bytes, and an inserted line is written the same way.
			text.chars()
				.map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
				.collect()
		}
	}

	/// The names of the sections, trimmed.
	pub fn sections(&self) -> Vec<String> {
		self.lines
			.iter()
			.filter_map(|line| header(&line.text).map(|name| strip(name).to_string()))
			.collect()
	}

	/// The line index of a section's header and the index after its last line (the next header, or the end of the file).
	pub fn section_span(&self, name: &str) -> Result<(usize, usize), InfError> {
		let wanted = name.to_lowercase();
		let mut start = None;
		for (index, line) in self.lines.iter().enumerate() {
			let Some(found) = header(&line.text) else {
				continue;
			};
			if let Some(start) = start {
				return Ok((start, index));
			}
			if strip(found).to_lowercase() == wanted {
				start = Some(index);
			}
		}
		match start {
			Some(start) => Ok((start, self.lines.len())),
			None => Err(InfError(format!("no section [{name}]"))),
		}
	}

	/// The lines of a section, without their line ends.
	pub fn section_lines(&self, name: &str) -> Result<Vec<String>, InfError> {
		let (start, end) = self.section_span(name)?;
		Ok(self.lines[start + 1..end]
			.iter()
			.map(|line| line.text.clone())
			.collect())
	}

	/// The index of the first line in the section whose text, trimmed, equals `text` trimmed (without case).
	pub fn find_line(&self, section: &str, text: &str) -> Result<usize, InfError> {
		let (start, end) = self.section_span(section)?;
		let wanted = strip(text).to_lowercase();
		(start + 1..end)
			.find(|&index| strip(&self.lines[index].text).to_lowercase() == wanted)
			.ok_or_else(|| InfError(format!("no line {} in [{section}]", py_repr(text))))
	}

	fn insert(&mut self, index: usize, text: &str) {
		if index > 0 && self.lines[index - 1].eol.is_empty() {
			self.lines[index - 1].eol = self.eol.clone(); // the file's last line had no line end
		}
		self.lines.insert(
			index,
			Line {
				text: text.to_string(),
				eol: self.eol.clone(),
			},
		);
	}

	/// Inserts `text` on the line after the first line of `section` that equals `after`.
	pub fn insert_after(&mut self, section: &str, after: &str, text: &str) -> Result<(), InfError> {
		let index = self.find_line(section, after)?;
		self.insert(index + 1, text);
		Ok(())
	}

	/// Inserts `text` after the last non-blank line of `section`, so blank lines before the next header stay where they were.
	pub fn insert_at_end(&mut self, section: &str, text: &str) -> Result<(), InfError> {
		let (start, end) = self.section_span(section)?;
		let mut index = end;
		while index > start + 1 && strip(&self.lines[index - 1].text).is_empty() {
			index -= 1;
		}
		self.insert(index, text);
		Ok(())
	}
}

/// Python's `repr` of a string, for the messages that quote one.
pub fn py_repr(text: &str) -> String {
	let quote = if text.contains('\'') && !text.contains('"') {
		'"'
	} else {
		'\''
	};
	let mut out = String::new();
	out.push(quote);
	for c in text.chars() {
		match c {
			'\\' => out.push_str("\\\\"),
			'\n' => out.push_str("\\n"),
			'\r' => out.push_str("\\r"),
			'\t' => out.push_str("\\t"),
			c if c == quote => {
				out.push('\\');
				out.push(c);
			}
			c if (c as u32) < 0x20 || c as u32 == 0x7f => {
				out.push_str(&format!("\\x{:02x}", c as u32));
			}
			c if (c as u32) < 0x7f => out.push(c),
			c if is_printable(c) => out.push(c),
			c if (c as u32) <= 0xff => out.push_str(&format!("\\x{:02x}", c as u32)),
			c if (c as u32) <= 0xffff => out.push_str(&format!("\\u{:04x}", c as u32)),
			c => out.push_str(&format!("\\U{:08x}", c as u32)),
		}
	}
	out.push(quote);
	out
}

/// Python's `repr` of a JSON value read as Python reads it (`None`, `True`, `'text'`, `[1, 2]`, `{'a': 1}`).
pub fn py_repr_value(value: &serde_json::Value) -> String {
	use serde_json::Value;
	match value {
		Value::Null => "None".into(),
		Value::Bool(true) => "True".into(),
		Value::Bool(false) => "False".into(),
		Value::Number(number) => match number.as_f64() {
			Some(float) if number.is_f64() => crate::core::canonical::python_float(float),
			_ => number.to_string(),
		},
		Value::String(text) => py_repr(text),
		Value::Array(items) => format!(
			"[{}]",
			items
				.iter()
				.map(py_repr_value)
				.collect::<Vec<_>>()
				.join(", ")
		),
		Value::Object(map) => format!(
			"{{{}}}",
			map.iter()
				.map(|(key, item)| format!("{}: {}", py_repr(key), py_repr_value(item)))
				.collect::<Vec<_>>()
				.join(", ")
		),
	}
}

/// An approximation of Python's `str.isprintable` for one non-ASCII character: not a control, format, separator or unassigned one.
fn is_printable(c: char) -> bool {
	!(c.is_control()
		|| is_space(c)
		|| matches!(c as u32, 0xad | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0xfeff | 0xe000..=0xf8ff))
}

#[cfg(test)]
mod tests {
	use super::*;

	const TXTSETUP: &[u8] = b"[Version]\r\nSignature = \"$Windows NT$\"\r\n\r\n[Cabinets]\r\nCabinet = reactos.cab\r\n\r\n[HiveInfs.Install]\r\nAddReg = caroots.inf,AddReg\r\nAddReg = registry.inf,AddReg\r\n\r\n[HiveInfs.Upgrade]\r\nDelReg = registry.inf,DelReg\r\nAddReg = registry.inf,AddReg\r\n\r\n[Strings]\r\ncdname = \"Caf\xe9\"\r\n";

	fn utf16(text: &str) -> Vec<u8> {
		let mut out = BOM.to_vec();
		out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
		out
	}

	fn inf(data: &[u8]) -> InfFile {
		InfFile::new(data).unwrap()
	}

	#[test]
	fn an_ansi_file_round_trips_byte_for_byte_including_high_bytes_and_mixed_line_ends() {
		let cases: [&[u8]; 5] = [
			TXTSETUP,
			b"[A]\nx=1\r\ny=2\rz=\xff",
			b"",
			b"no sections\n",
			b"[A]\r\nlast line has no end",
		];
		for data in cases {
			assert_eq!(inf(data).to_bytes(), data);
		}
	}

	#[test]
	fn a_utf16_file_round_trips_byte_for_byte() {
		let data = utf16(
			"[Version]\r\nSignature = \"$Windows NT$\"\r\n\r\n[AddReg]\r\nHKCU,\"Software\\Café\",\"x\",0x10001,1\r\n",
		);
		let file = inf(&data);
		assert!(file.utf16);
		assert_eq!(file.to_bytes(), data);
		assert!(file.sections().contains(&"AddReg".to_string()));
	}

	#[test]
	fn insert_after_a_line_keeps_everything_else_and_uses_the_files_line_end() {
		let mut file = inf(TXTSETUP);
		file.insert_after("Cabinets", "Cabinet = reactos.cab", "Cabinet = remix.cab")
			.unwrap();
		assert_eq!(
			file.section_lines("Cabinets").unwrap(),
			["Cabinet = reactos.cab", "Cabinet = remix.cab", ""]
		);
		let old = b"Cabinet = reactos.cab\r\n";
		let at = TXTSETUP
			.windows(old.len())
			.position(|window| window == old)
			.unwrap() + old.len();
		let mut wanted = TXTSETUP[..at].to_vec();
		wanted.extend_from_slice(b"Cabinet = remix.cab\r\n");
		wanted.extend_from_slice(&TXTSETUP[at..]);
		assert_eq!(file.to_bytes(), wanted);
	}

	#[test]
	fn insert_at_a_sections_end_when_the_same_line_sits_in_another_section_too() {
		let mut file = inf(TXTSETUP);
		file.insert_at_end("HiveInfs.Install", "AddReg = remixreg.inf,AddReg")
			.unwrap();
		assert_eq!(
			file.section_lines("HiveInfs.Install").unwrap(),
			[
				"AddReg = caroots.inf,AddReg",
				"AddReg = registry.inf,AddReg",
				"AddReg = remixreg.inf,AddReg",
				""
			]
		);
		assert_eq!(
			file.section_lines("HiveInfs.Upgrade").unwrap(),
			[
				"DelReg = registry.inf,DelReg",
				"AddReg = registry.inf,AddReg",
				""
			]
		);
		// `AddReg = registry.inf,AddReg` is in both sections; an insert after it lands only in the section asked for.
		let mut file = inf(TXTSETUP);
		file.insert_after(
			"HiveInfs.Upgrade",
			"AddReg = registry.inf,AddReg",
			"AddReg = remixreg.inf,AddReg",
		)
		.unwrap();
		let upgrade = file.section_lines("HiveInfs.Upgrade").unwrap();
		assert_eq!(upgrade[upgrade.len() - 2], "AddReg = remixreg.inf,AddReg");
		let install = file.section_lines("HiveInfs.Install").unwrap();
		assert_eq!(install[install.len() - 2], "AddReg = registry.inf,AddReg");
	}

	#[test]
	fn a_utf16_file_keeps_its_encoding_and_line_ends_after_an_edit() {
		let mut file = inf(&utf16(
			"[HiveInfs.Install]\r\nAddReg = a.inf,AddReg\r\n[X]\r\n",
		));
		file.insert_at_end("HiveInfs.Install", "AddReg = b.inf,AddReg")
			.unwrap();
		assert_eq!(
			file.to_bytes(),
			utf16(
				"[HiveInfs.Install]\r\nAddReg = a.inf,AddReg\r\nAddReg = b.inf,AddReg\r\n[X]\r\n"
			)
		);
	}

	#[test]
	fn insert_into_the_last_section_of_a_file_with_no_final_line_end() {
		let mut file = inf(b"[A]\nx=1");
		file.insert_at_end("A", "y=2").unwrap();
		assert_eq!(file.to_bytes(), b"[A]\nx=1\ny=2\n");
	}

	#[test]
	fn names_are_compared_without_case_and_missing_ones_are_errors() {
		let mut file = inf(TXTSETUP);
		assert_eq!(
			file.section_lines("cabinets").unwrap()[0],
			"Cabinet = reactos.cab"
		);
		file.insert_after("CABINETS", "cabinet = REACTOS.CAB", "Cabinet = x.cab")
			.unwrap();
		assert!(
			file.section_span("Nope")
				.unwrap_err()
				.0
				.contains("no section")
		);
		assert!(
			file.find_line("Cabinets", "Cabinet = other.cab")
				.unwrap_err()
				.0
				.contains("no line")
		);
	}

	#[test]
	fn the_python_string_rules_hold() {
		assert_eq!(strip("\u{1c} a b\u{a0}\u{85}"), "a b");
		assert_eq!(casefold("Straße ΟΔΟΣ"), "strasse οδοσ");
		assert_eq!(py_repr("a'b"), "\"a'b\"");
		assert_eq!(py_repr("a'b\"c"), "'a\\'b\"c'");
		assert_eq!(py_repr("tab\there\u{7f}"), "'tab\\there\\x7f'");
	}
}
