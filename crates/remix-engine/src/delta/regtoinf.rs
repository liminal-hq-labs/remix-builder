// Read `.reg` text into registry operations, and write operations as `AddReg` lines for text-mode Setup.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/regtoinf.py`. An `AddReg` line says what a `.reg` line says with a root, a key, a value name, a flags word and the
//! data: `HKLM,"Software\Key","Name",0x00010001,0x00000001`. The flags are setupapi's (REG_SZ is 0, REG_BINARY 0x1, REG_DWORD 0x10001,
//! REG_MULTI_SZ 0x10000, REG_EXPAND_SZ 0x20000, and 0x4 deletes the value). The reader takes string, dword and `hex(N)` values, a
//! trailing-backslash continuation, and `"name"=-`, which deletes a value. It refuses, with the file and the line, what an INF cannot say:
//! a deleted key, a QWORD or other exotic type, a MULTI_SZ with an empty string, a key with no subkey, and a root text-mode Setup does not
//! write (`HKU`).
//!
//! Unlike the live system's `syssetup.inf`, text-mode Setup does not expand `%` in a value (the disc's own `registry.inf` stores
//! `%SystemRoot%\system32\...` with one `%`), so a `%` is written as it is. A double quote is doubled. The backslash unescape of `"name"` and
//! `"value"` is done by hand (a backslash and the character after it become that character), not with a replacement pattern.

use regex_lite::Regex;

use crate::core::errors::EngineError;
use crate::disc::inf::{casefold, py_repr, strip};
use crate::disc::probe::splitlines;

/// The value types.
pub const REG_SZ: &str = "REG_SZ";
/// A string with `%` expansion.
pub const REG_EXPAND_SZ: &str = "REG_EXPAND_SZ";
/// Bytes.
pub const REG_BINARY: &str = "REG_BINARY";
/// A 32-bit number.
pub const REG_DWORD: &str = "REG_DWORD";
/// A list of strings.
pub const REG_MULTI_SZ: &str = "REG_MULTI_SZ";
/// A value deletion.
pub const DELETE: &str = "DELETE";
const FLAG_DELETE_VALUE: u32 = 0x4;

fn flags(kind: &str) -> u32 {
	match kind {
		REG_BINARY => 0x1,
		REG_DWORD => 0x10001,
		REG_MULTI_SZ => 0x10000,
		REG_EXPAND_SZ => 0x20000,
		_ => 0x0,
	}
}

fn root_of(text: &str) -> Option<&'static str> {
	match text.to_uppercase().as_str() {
		"HKEY_LOCAL_MACHINE" | "HKLM" => Some("HKLM"),
		"HKEY_CURRENT_USER" | "HKCU" => Some("HKCU"),
		"HKEY_CLASSES_ROOT" | "HKCR" => Some("HKCR"),
		_ => None,
	}
}

/// What an operation holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Data {
	/// A deletion.
	None,
	/// A string (SZ, EXPAND_SZ).
	Text(String),
	/// A number (DWORD).
	Number(u64),
	/// Bytes (BINARY).
	Bytes(Vec<u8>),
	/// A list of strings (MULTI_SZ).
	List(Vec<String>),
}

/// One write or one value deletion. `kind` is a `REG_*` name or `DELETE`. `source` names the key or file it came from. `at_logon` marks an
/// operation of `[registry] logon_files`, which the first-logon script does again in the first user's hive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegOp {
	/// `HKLM`, `HKCU` or `HKCR`.
	pub root: String,
	/// The key.
	pub key: String,
	/// The value's name (empty for the default).
	pub name: String,
	/// The type.
	pub kind: String,
	/// The data.
	pub value: Data,
	/// Where it came from.
	pub source: String,
	/// Whether the first logon does it again.
	pub at_logon: bool,
}

impl RegOp {
	/// An operation.
	pub fn new(root: &str, key: &str, name: &str, kind: &str, value: Data, source: &str) -> Self {
		Self {
			root: root.into(),
			key: key.into(),
			name: name.into(),
			kind: kind.into(),
			value,
			source: source.into(),
			at_logon: false,
		}
	}

	/// What the operation is about, without case.
	pub fn identity(&self) -> (String, String, String) {
		(self.root.clone(), casefold(&self.key), casefold(&self.name))
	}

	/// The hive the payload manifest names.
	pub fn hive(&self) -> &'static str {
		match self.root.as_str() {
			"HKLM" => "machine",
			"HKCU" => "default-user",
			_ => "classes",
		}
	}

	/// The value as text for the payload manifest: a number in decimal, bytes as lower-case hex, a list one item to a line.
	pub fn data_text(&self) -> String {
		match &self.value {
			Data::None => String::new(),
			Data::Text(text) => text.clone(),
			Data::Number(number) => number.to_string(),
			Data::Bytes(bytes) => hex::encode(bytes),
			Data::List(items) => items.join("\n"),
		}
	}
}

fn fail(source: &str, line: &str, why: &str) -> EngineError {
	let shown: String = line.chars().take(80).collect();
	let name = if source.is_empty() {
		"registry text"
	} else {
		source
	};
	let error = EngineError::new("key.invalid", format!("{name}: {why}: {}", py_repr(&shown)));
	if source.is_empty() {
		error
	} else {
		error.with_subject(source)
	}
}

/// A `.reg` file's text: UTF-16 with a byte order mark (regedit's own), else UTF-8 (with or without one).
pub fn decode_reg(raw: &[u8], source: &str) -> Result<String, EngineError> {
	let named = if source.is_empty() {
		"the registry file"
	} else {
		source
	};
	let not_text = || {
		let error = EngineError::new(
			"key.invalid",
			format!("{named} is not UTF-8 or UTF-16 text"),
		);
		if source.is_empty() {
			error
		} else {
			error.with_subject(source)
		}
	};
	if raw.starts_with(&[0xff, 0xfe]) || raw.starts_with(&[0xfe, 0xff]) {
		let little = raw[0] == 0xff;
		let body = &raw[2..];
		if !body.len().is_multiple_of(2) {
			return Err(not_text());
		}
		let units: Vec<u16> = body
			.as_chunks::<2>()
			.0
			.iter()
			.map(|pair| {
				if little {
					u16::from_le_bytes(*pair)
				} else {
					u16::from_be_bytes(*pair)
				}
			})
			.collect();
		return String::from_utf16(&units).map_err(|_| not_text());
	}
	let body = raw.strip_prefix(&[0xef, 0xbb, 0xbf][..]).unwrap_or(raw);
	String::from_utf8(body.to_vec()).map_err(|_| not_text())
}

/// The lines of a `.reg` file with a trailing-backslash continuation (used by long `hex:` values) joined to one.
fn join_continuations(text: &str) -> Vec<String> {
	let hex_start = Regex::new(r"=hex(?:\([0-9a-fA-F]+\))?:").expect("a valid pattern");
	let mut lines = Vec::new();
	let mut pending = String::new();
	let mut have_pending = false;
	for raw in splitlines(text.trim_start_matches('\u{feff}')) {
		let mut line = strip(raw).to_string();
		if have_pending {
			line = format!("{pending}{line}");
			pending.clear();
			have_pending = false;
		}
		if line.ends_with('\\') && hex_start.is_match(&line) {
			pending = line[..line.len() - 1].to_string();
			have_pending = true;
			continue;
		}
		lines.push(line);
	}
	if have_pending {
		lines.push(pending);
	}
	lines
}

/// `\x` becomes `x`, for any `x` but a line end; a lone trailing backslash stays.
fn unescape(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut chars = text.chars().peekable();
	while let Some(c) = chars.next() {
		if c == '\\'
			&& let Some(next) = chars.peek().copied()
			&& next != '\n'
		{
			out.push(next);
			chars.next();
		} else {
			out.push(c);
		}
	}
	out
}

fn split_key(text: &str, source: &str, line: &str) -> Result<(String, String), EngineError> {
	let (root, key) = text.split_once('\\').unwrap_or((text, ""));
	let Some(short) = root_of(root) else {
		return Err(fail(
			source,
			line,
			&format!(
				"registry root {} cannot be written by text-mode Setup",
				py_repr(root)
			),
		));
	};
	if key.is_empty() {
		return Err(fail(source, line, "a key with no subkey cannot be written"));
	}
	Ok((short.to_string(), key.to_string()))
}

/// `int(text, 16)` as Python reads it: white space, a sign, an optional `0x`, digits with single underscores. `None` when it is not a
/// number, and a number too big for 128 bits is `Some(u128::MAX)` with the sign kept apart.
fn int16(text: &str) -> Option<(bool, u128)> {
	let text = strip(text);
	let (negative, body) = match text.strip_prefix('-') {
		Some(rest) => (true, rest),
		None => (false, text.strip_prefix('+').unwrap_or(text)),
	};
	let body = body
		.strip_prefix("0x")
		.or_else(|| body.strip_prefix("0X"))
		.map(|rest| rest.strip_prefix('_').unwrap_or(rest))
		.unwrap_or(body);
	if body.is_empty() || body.starts_with('_') || body.ends_with('_') || body.contains("__") {
		return None;
	}
	let clean: String = body.chars().filter(|c| *c != '_').collect();
	if !clean.chars().all(|c| c.is_ascii_hexdigit()) {
		return None;
	}
	Some((
		negative,
		u128::from_str_radix(&clean, 16).unwrap_or(u128::MAX),
	))
}

fn utf16_le(digits: &[u8]) -> Option<String> {
	if !digits.len().is_multiple_of(2) {
		return None;
	}
	let units: Vec<u16> = digits
		.as_chunks::<2>()
		.0
		.iter()
		.map(|pair| u16::from_le_bytes(*pair))
		.collect();
	String::from_utf16(&units).ok()
}

fn hex_value(
	kind: i64,
	digits: &[u8],
	source: &str,
	line: &str,
) -> Result<(&'static str, Data), EngineError> {
	if kind == 1 || kind == 2 {
		if !digits.len().is_multiple_of(2) {
			return Err(fail(
				source,
				line,
				"a string value has an odd number of bytes",
			));
		}
		let Some(text) = utf16_le(digits) else {
			return Err(fail(source, line, "a string value is not UTF-16"));
		};
		let inner = text.strip_suffix('\0');
		if inner.is_none_or(|inner| inner.contains('\0')) {
			return Err(fail(
				source,
				line,
				"a string value must be one string ended by one NUL",
			));
		}
		let kind = if kind == 1 { REG_SZ } else { REG_EXPAND_SZ };
		return Ok((kind, Data::Text(inner.unwrap_or("").to_string())));
	}
	if kind == 7 {
		let Some(text) = utf16_le(digits) else {
			return Err(fail(source, line, "a string value is not UTF-16"));
		};
		let parts: Vec<String> = match text.strip_suffix("\0\0") {
			Some(body) => body.split('\0').map(str::to_string).collect(),
			None => Vec::new(),
		};
		if parts.is_empty() || parts.iter().any(String::is_empty) {
			return Err(fail(
				source,
				line,
				"an INF cannot say an empty MULTI_SZ or an empty string inside one",
			));
		}
		return Ok((REG_MULTI_SZ, Data::List(parts)));
	}
	if kind == 4 {
		if digits.len() != 4 {
			return Err(fail(
				source,
				line,
				"a DWORD written as hex(4) must be four bytes",
			));
		}
		let number = u32::from_le_bytes([digits[0], digits[1], digits[2], digits[3]]);
		return Ok((REG_DWORD, Data::Number(u64::from(number))));
	}
	if kind == 3 {
		return Ok((REG_BINARY, Data::Bytes(digits.to_vec())));
	}
	Err(fail(
		source,
		line,
		&format!("registry type {kind} (hex({kind:x})) cannot be written in an AddReg section"),
	))
}

/// The name and the rest of a `"name"=rest` line, or `None` when the line is not one.
fn named_value(line: &str) -> Option<(String, &str)> {
	let rest = line.strip_prefix('"')?;
	let mut chars = rest.char_indices();
	while let Some((at, c)) = chars.next() {
		match c {
			'\\' => {
				let (_, next) = chars.next()?;
				if next == '\n' {
					return None;
				}
			}
			'"' => {
				let tail = rest[at + 1..].strip_prefix('=')?;
				return Some((rest[..at].to_string(), tail));
			}
			_ => {}
		}
	}
	None
}

/// Every write and value deletion in a `.reg` text, in order. A deleted key, an unreadable line or a type an INF cannot say is an
/// `EngineError` (`key.invalid`) naming the file and the line.
pub fn parse_reg_ops(text: &str, source: &str) -> Result<Vec<RegOp>, EngineError> {
	let hex_value_pattern =
		Regex::new(r"^hex(?:\(([0-9a-fA-F]+)\))?:(.*)$").expect("a valid pattern");
	let mut ops: Vec<RegOp> = Vec::new();
	let mut current: Option<(String, String)> = None;
	for line in join_continuations(text) {
		let line = line.as_str();
		if line.is_empty()
			|| line.starts_with(';')
			|| line.starts_with("Windows Registry Editor")
			|| line.to_uppercase() == "REGEDIT4"
		{
			continue;
		}
		if line.starts_with('[') {
			if !line.ends_with(']') {
				return Err(fail(source, line, "a key header is not closed"));
			}
			if line.starts_with("[-") {
				return Err(fail(
					source,
					line,
					"deleting a key cannot be written as an AddReg line",
				));
			}
			current = Some(split_key(&line[1..line.len() - 1], source, line)?);
			continue;
		}
		let Some((root, key)) = current.clone() else {
			return Err(fail(source, line, "a value before any key"));
		};
		let (name, raw) = if let Some(rest) = line.strip_prefix("@=") {
			(String::new(), strip(rest).to_string())
		} else if let Some((name, rest)) = named_value(line) {
			(unescape(&name), strip(rest).to_string())
		} else {
			return Err(fail(source, line, "cannot read the line"));
		};
		if raw == "-" {
			ops.push(RegOp::new(&root, &key, &name, DELETE, Data::None, source));
		} else if raw.len() >= 2 && raw.starts_with('"') && raw.ends_with('"') {
			ops.push(RegOp::new(
				&root,
				&key,
				&name,
				REG_SZ,
				Data::Text(unescape(&raw[1..raw.len() - 1])),
				source,
			));
		} else if raw.to_lowercase().starts_with("dword:") {
			let Some((negative, number)) = int16(&raw[6..]) else {
				return Err(fail(source, line, "a DWORD is not hexadecimal"));
			};
			if (negative && number != 0) || number > 0xFFFF_FFFF {
				return Err(fail(source, line, "a DWORD does not fit in 32 bits"));
			}
			ops.push(RegOp::new(
				&root,
				&key,
				&name,
				REG_DWORD,
				Data::Number(number as u64),
				source,
			));
		} else if let Some(matched) = hex_value_pattern.captures(&raw) {
			let kind = match matched.get(1) {
				Some(digits) => i64::from_str_radix(digits.as_str(), 16).unwrap_or(i64::MAX),
				None => 3,
			};
			let mut digits: Vec<u8> = Vec::new();
			for part in matched[2]
				.split(',')
				.map(strip)
				.filter(|part| !part.is_empty())
			{
				match int16(part) {
					Some((false, number)) if number <= 255 => digits.push(number as u8),
					Some((true, 0)) => digits.push(0),
					_ => {
						return Err(fail(
							source,
							line,
							"a hex value holds a byte that is not hexadecimal",
						));
					}
				}
			}
			let (kind, data) = hex_value(kind, &digits, source, line)?;
			ops.push(RegOp::new(&root, &key, &name, kind, data, source));
		} else {
			return Err(fail(source, line, "cannot read the value"));
		}
	}
	Ok(ops)
}

/// The operations of several `.reg` texts (`(name, text)` in order) applied in order, where a later write or deletion of the same key and
/// value replaces an earlier one. The first occurrence keeps its place.
pub fn reg_ops(texts: &[(String, String)]) -> Result<Vec<RegOp>, EngineError> {
	let mut ops: Vec<RegOp> = Vec::new();
	let mut at: std::collections::BTreeMap<(String, String, String), usize> = Default::default();
	for (source, text) in texts {
		for op in parse_reg_ops(text, source)? {
			match at.get(&op.identity()) {
				Some(&index) => ops[index] = op,
				None => {
					at.insert(op.identity(), ops.len());
					ops.push(op);
				}
			}
		}
	}
	Ok(ops)
}

/// An INF quoted string: `"` doubled. A control character is refused; the file is UTF-16, so other characters are fine.
fn quote(text: &str, source: &str) -> Result<String, EngineError> {
	if text.chars().any(|c| (c as u32) < 0x20) {
		let shown: String = text.chars().take(60).collect();
		return Err(EngineError::new(
			"key.invalid",
			format!(
				"{}: {} holds a control character an INF string cannot carry",
				if source.is_empty() {
					"registry text"
				} else {
					source
				},
				py_repr(&shown)
			),
		));
	}
	Ok(format!("\"{}\"", text.replace('"', "\"\"")))
}

/// The `AddReg` line for one operation.
pub fn addreg_line(op: &RegOp) -> Result<String, EngineError> {
	let name = if op.name.is_empty() {
		String::new()
	} else {
		quote(&op.name, &op.source)?
	};
	let where_ = format!("{},{},{name}", op.root, quote(&op.key, &op.source)?);
	if op.kind == DELETE {
		return Ok(format!("{where_},0x{FLAG_DELETE_VALUE:08x}"));
	}
	let word = format!("0x{:08x}", flags(&op.kind));
	Ok(match &op.value {
		Data::Text(text) => format!("{where_},{word},{}", quote(text, &op.source)?),
		Data::List(parts) => {
			let quoted: Result<Vec<String>, EngineError> =
				parts.iter().map(|part| quote(part, &op.source)).collect();
			format!("{where_},{word},{}", quoted?.join(","))
		}
		Data::Number(number) => format!("{where_},{word},0x{number:08x}"),
		Data::Bytes(bytes) => {
			let mut line = format!("{where_},{word}");
			for byte in bytes {
				line.push_str(&format!(",{byte:02x}"));
			}
			line
		}
		Data::None => format!("{where_},0x{FLAG_DELETE_VALUE:08x}"),
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	fn one(text: &str) -> RegOp {
		parse_reg_ops(text, "t.reg").unwrap().remove(0)
	}

	#[test]
	fn strings_dwords_and_deletions_read() {
		let ops = parse_reg_ops(
			"Windows Registry Editor Version 5.00\r\n\r\n[HKEY_CURRENT_USER\\Software\\Quill]\r\n\"Mode\"=dword:00000002\r\n\"Na\\\\me\"=\"Qu\\\"ill\"\r\n@=\"d\"\r\n\"Gone\"=-\r\n",
			"q.reg",
		)
		.unwrap();
		assert_eq!(ops.len(), 4);
		assert_eq!(ops[0].kind, REG_DWORD);
		assert_eq!(ops[0].value, Data::Number(2));
		assert_eq!(ops[1].name, "Na\\me");
		assert_eq!(ops[1].value, Data::Text("Qu\"ill".into()));
		assert_eq!(ops[2].name, "");
		assert_eq!(ops[3].kind, DELETE);
		assert_eq!(ops[0].root, "HKCU");
		assert_eq!(ops[0].hive(), "default-user");
	}

	#[test]
	fn hex_values_read_by_type() {
		let op = one("[HKLM\\K]\n\"N\"=hex(2):25,00,41,00,00,00\n");
		assert_eq!(op.kind, REG_EXPAND_SZ);
		assert_eq!(op.value, Data::Text("%A".into()));
		let op = one("[HKLM\\K]\n\"N\"=hex(7):41,00,00,00,42,00,00,00,00,00\n");
		assert_eq!(op.value, Data::List(vec!["A".into(), "B".into()]));
		let op = one("[HKLM\\K]\n\"N\"=hex:01,02\n");
		assert_eq!(
			(op.kind.as_str(), op.value),
			(REG_BINARY, Data::Bytes(vec![1, 2]))
		);
		let op = one("[HKLM\\K]\n\"N\"=hex(4):01,00,00,00\n");
		assert_eq!(op.value, Data::Number(1));
		let op = one("[HKLM\\K]\n\"N\"=hex:01,\\\n  02\n");
		assert_eq!(op.value, Data::Bytes(vec![1, 2]));
	}

	#[test]
	fn what_an_inf_cannot_say_is_refused_with_the_line() {
		for (text, why) in [
			("[-HKLM\\K]\n", "deleting a key"),
			("[HKU\\K]\n", "cannot be written by text-mode Setup"),
			("[HKLM]\n", "a key with no subkey"),
			("\"A\"=\"b\"\n", "a value before any key"),
			(
				"[HKLM\\K]\n\"A\"=dword:100000000\n",
				"does not fit in 32 bits",
			),
			("[HKLM\\K]\n\"A\"=dword:zz\n", "is not hexadecimal"),
			(
				"[HKLM\\K]\n\"A\"=hex(b):01\n",
				"cannot be written in an AddReg section",
			),
			("[HKLM\\K]\n\"A\"=hex(7):00,00\n", "an empty MULTI_SZ"),
			("[HKLM\\K]\n\"A\"=hex:zz\n", "not hexadecimal"),
			("[HKLM\\K]\nnonsense\n", "cannot read the line"),
			("[HKLM\\K\n", "is not closed"),
		] {
			let error = parse_reg_ops(text, "q.reg").unwrap_err();
			assert_eq!(error.code, "key.invalid", "{text:?}");
			assert!(error.message.contains(why), "{text:?}: {}", error.message);
			assert!(error.message.starts_with("q.reg: "));
		}
	}

	#[test]
	fn a_later_write_replaces_an_earlier_one_in_its_place() {
		let ops = reg_ops(&[
			(
				"a.reg".into(),
				"[HKLM\\K]\n\"A\"=\"1\"\n\"B\"=\"1\"\n".into(),
			),
			("b.reg".into(), "[hklm\\k]\n\"a\"=\"2\"\n".into()),
		])
		.unwrap();
		assert_eq!(ops.len(), 2);
		assert_eq!(ops[0].value, Data::Text("2".into()));
		assert_eq!(ops[1].name, "B");
	}

	#[test]
	fn the_addreg_lines_are_setupapis() {
		let line = |op: RegOp| addreg_line(&op).unwrap();
		assert_eq!(
			line(RegOp::new(
				"HKLM",
				"Software\\Liminal HQ\\Afterglow Setup",
				"OfferAddons",
				REG_DWORD,
				Data::Number(0),
				"trim.addons"
			)),
			"HKLM,\"Software\\Liminal HQ\\Afterglow Setup\",\"OfferAddons\",0x00010001,0x00000000"
		);
		assert_eq!(
			line(RegOp::new(
				"HKCU",
				"K",
				"N",
				REG_SZ,
				Data::Text("a\"b".into()),
				""
			)),
			"HKCU,\"K\",\"N\",0x00000000,\"a\"\"b\""
		);
		assert_eq!(
			line(RegOp::new("HKCU", "K", "", DELETE, Data::None, "")),
			"HKCU,\"K\",,0x00000004"
		);
		assert_eq!(
			line(RegOp::new(
				"HKLM",
				"K",
				"N",
				REG_BINARY,
				Data::Bytes(vec![1, 255]),
				""
			)),
			"HKLM,\"K\",\"N\",0x00000001,01,ff"
		);
		assert_eq!(
			line(RegOp::new(
				"HKLM",
				"K",
				"N",
				REG_MULTI_SZ,
				Data::List(vec!["a".into(), "b".into()]),
				""
			)),
			"HKLM,\"K\",\"N\",0x00010000,\"a\",\"b\""
		);
		let bad = RegOp::new("HKLM", "K", "N", REG_SZ, Data::Text("a\nb".into()), "x.reg");
		assert_eq!(addreg_line(&bad).unwrap_err().code, "key.invalid");
	}

	#[test]
	fn a_file_is_utf16_or_utf8_text() {
		assert_eq!(decode_reg(b"\xef\xbb\xbfab", "f").unwrap(), "ab");
		assert_eq!(decode_reg(b"\xff\xfea\0b\0", "f").unwrap(), "ab");
		assert_eq!(decode_reg(b"\xfe\xff\0a\0b", "f").unwrap(), "ab");
		assert_eq!(
			decode_reg(b"\xff\xfe\xc3", "f").unwrap_err().code,
			"key.invalid"
		);
		assert_eq!(
			decode_reg(b"\xff\xff", "f").unwrap_err().code,
			"key.invalid"
		);
	}
}
