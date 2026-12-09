// Where a file of the remix's own lands on the installed system: the one stored form and the forms people type.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A `[[files]]` destination.
//!
//! The recipe stores one form, the engine's: `C:\Sunset\TOOL.EXE`, a Windows path on drive C: that
//! is below the drive's root (`remix-engine` refuses anything else). People type the part after
//! `C:\` (`Sunset\TOOL.EXE` or `Sunset/TOOL.EXE`), so [`stored`] takes that, and also the full
//! form with a `C`, and returns the stored one. Recipes written before the stored form was fixed
//! hold the relative form; [`relative`] reads both, and an edit rewrites the old form.

use crate::error::ModelError;

/// The longest destination the schema allows.
const LONGEST: usize = 260;

/// Names Windows keeps for devices, with or without an extension.
const RESERVED: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

fn refuse(reason: &str) -> ModelError {
	ModelError::invalid("files.destination", reason)
}

fn reserved(part: &str) -> bool {
	let stem = part
		.split('.')
		.next()
		.unwrap_or(part)
		.trim_end()
		.to_ascii_uppercase();
	let numbered = |prefix: &str| {
		stem.strip_prefix(prefix)
			.is_some_and(|rest| matches!(rest.as_bytes(), [b'1'..=b'9']))
	};
	RESERVED.contains(&stem.as_str()) || numbered("COM") || numbered("LPT")
}

/// The folders and the file name of a destination, each checked.
fn parts(text: &str) -> Result<Vec<String>, ModelError> {
	let text = text.trim().replace('/', "\\");
	if text.is_empty() {
		return Err(refuse("a destination is needed"));
	}
	let below = match text.as_bytes() {
		[drive, b':', b'\\', ..] if drive.eq_ignore_ascii_case(&b'C') => &text[3..],
		[drive, b':', ..] if drive.is_ascii_alphabetic() => {
			return Err(refuse(
				"files go on drive C: only; give the folder after C:\\, such as Sunset\\TOOL.EXE",
			));
		}
		[b'\\', ..] => {
			return Err(refuse(
				"it must be a path below the system drive, such as Sunset\\TOOL.EXE, not one that starts with a backslash",
			));
		}
		_ => text.as_str(),
	};
	if below
		.chars()
		.any(|c| c.is_control() || "<>:\"|?*".contains(c))
	{
		return Err(refuse(
			"it must not hold control characters or any of < > : \" | ? *",
		));
	}
	let parts: Vec<&str> = below.split('\\').collect();
	for part in &parts {
		if part.is_empty() || *part == "." || *part == ".." {
			return Err(refuse(
				"it must not hold empty, . or .. parts, so it cannot climb out of the system drive",
			));
		}
		if part.trim_end_matches([' ', '.']) != *part {
			return Err(refuse(
				"a folder or file name must not end in a space or a dot",
			));
		}
		if reserved(part) {
			return Err(refuse(&format!(
				"{part} is a name Windows keeps for a device (CON, PRN, AUX, NUL, COM1 to COM9, LPT1 to LPT9); pick another"
			)));
		}
	}
	if parts.len() < 2 {
		return Err(refuse(
			"files cannot go at the root of drive C:; put it in a folder, such as Sunset\\TOOL.EXE",
		));
	}
	let stored_length = 3 + parts.iter().map(|part| part.len()).sum::<usize>() + parts.len() - 1;
	if stored_length > LONGEST {
		return Err(refuse(&format!(
			"it is {stored_length} characters; the limit is {LONGEST}"
		)));
	}
	Ok(parts.into_iter().map(str::to_string).collect())
}

/// The form the recipe stores for what a person typed: `C:\Sunset\TOOL.EXE`.
pub fn stored(text: &str) -> Result<String, ModelError> {
	Ok(format!("C:\\{}", parts(text)?.join("\\")))
}

/// The path below the system drive with `/`, as the folder keeps the file (`Sunset/TOOL.EXE`),
/// from either the stored form or the old relative one. Text that is not a valid destination
/// comes back with only its slashes turned round, so a listing can still show it.
pub fn relative(text: &str) -> String {
	match parts(text) {
		Ok(parts) => parts.join("/"),
		Err(_) => text.trim().replace('\\', "/"),
	}
}

/// Whether `text` is already the stored form.
pub fn is_stored(text: &str) -> bool {
	stored(text).is_ok_and(|form| form == text)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn what_people_type_becomes_the_stored_form() {
		for typed in [
			"Sunset/TOOL.EXE",
			"Sunset\\TOOL.EXE",
			" Sunset\\TOOL.EXE ",
			"C:\\Sunset\\TOOL.EXE",
			"c:/Sunset/TOOL.EXE",
		] {
			assert_eq!(stored(typed).unwrap(), "C:\\Sunset\\TOOL.EXE", "{typed}");
			assert_eq!(relative(typed), "Sunset/TOOL.EXE", "{typed}");
		}
		assert_eq!(
			stored("ReactOS/system32/x.exe").unwrap(),
			"C:\\ReactOS\\system32\\x.exe"
		);
		assert!(is_stored("C:\\Sunset\\TOOL.EXE"));
		assert!(!is_stored("Sunset/TOOL.EXE"));
		assert!(!is_stored("c:\\Sunset\\TOOL.EXE"));
	}

	#[test]
	fn bad_forms_are_refused_in_plain_words() {
		for bad in [
			"",
			"   ",
			"/etc/passwd",
			"\\\\server\\share\\x",
			"D:\\x\\y.txt",
			"D:/x/y.txt",
			"Z:x",
			"../x/y",
			"a/../b",
			"C:\\a\\..\\b.txt",
			"a//b",
			"a/./b",
			"ROOT.TXT",
			"C:\\ROOT.TXT",
			"C:\\",
			"a/b.",
			"a /b.txt",
			"a/CON",
			"a/nul.txt",
			"Com1/x.txt",
			"a/LPT9.log",
			"a/b*.txt",
			"a/b?.txt",
			"a/b:c",
			"a/b\u{1}c",
		] {
			let error = stored(bad).unwrap_err();
			assert_eq!(error.code(), "key.invalid", "{bad:?}");
		}
		let long = format!("Sunset/{}", "x".repeat(260));
		assert!(stored(&long).is_err());
		assert!(stored("COM10/x.txt").is_ok());
		assert!(stored("Console/x.txt").is_ok());
	}

	#[test]
	fn the_relative_form_reads_either_spelling() {
		assert_eq!(relative("C:\\Quill\\QUILL32.EXE"), "Quill/QUILL32.EXE");
		assert_eq!(relative("Quill/QUILL32.EXE"), "Quill/QUILL32.EXE");
		assert_eq!(relative("D:\\x\\y"), "D:/x/y");
	}
}
