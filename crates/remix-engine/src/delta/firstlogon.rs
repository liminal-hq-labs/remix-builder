// `REMIX.CMD`: the script the `RunOnce` value starts at the first logon, for the few things a text-mode Setup cabinet cannot do.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/firstlogon.py`. The script copies each shortcut made at build time into `All Users`, deletes the stock links the remix
//! removes, and copies the remix's files to their folders. It writes `remix.log` and `remix.done` (INTERFACES.md's format) with the build's
//! nonce. On the test install CD (`REMIX_TESTBOOT=1`) it also echoes each line to `COM1`, removes the test marker from the environment key
//! so a `v86` image does not keep it, and shuts the machine down, holding the explorer so the `Run` programs wait for the next boot.
//!
//! ASCII, CRLF, no line over 1,000 characters, every path quoted. A status line is `remix: status ACTION NONCE RC` where `RC` is 0, or 1 for
//! any command that set an error level.

use sha2::{Digest, Sha256};

use crate::core::errors::EngineError;
use crate::disc::inf::py_repr;

/// The script's line prefix.
pub const PREFIX: &str = "remix";
/// The script's name.
pub const SCRIPT: &str = "REMIX.CMD";
/// The nonce file's name.
pub const NONCE_FILE: &str = "remix.nonce";
/// Under the Windows folder, so `%SystemRoot%\Remix`.
pub const FOLDER: &str = "Remix";
const ENVIRONMENT_KEY: &str =
	"HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Environment";
const MAX_LINE: usize = 1000;
/// How long the test boot holds the explorer in `RunOnce` while the machine shuts down (the shutdown ends it sooner).
const HOLD_SECONDS: u32 = 120;

/// Sixteen hex digits from the lock's SHA-256 and the kit's, so two builds of one remix folder give the same disc and a changed file
/// changes it.
pub fn nonce(lock_sha256: &str, kit_sha256: &str) -> String {
	let digest = hex::encode(Sha256::digest(
		format!("{lock_sha256}\n{kit_sha256}\n").as_bytes(),
	));
	digest[..16].to_string()
}

/// One thing the script does: its id (`shortcut-01`), what it does in words and the command lines that do it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
	/// `shortcut-01`.
	pub id: String,
	/// What it does, in words.
	pub what: String,
	/// The command lines.
	pub lines: Vec<String>,
}

/// `text` if the script can carry it inside a quoted path: printable ASCII with no `%` and no quote.
pub fn check_text(text: &str, what: &str) -> Result<String, EngineError> {
	let printable = !text.is_empty() && text.bytes().all(|byte| (0x20..=0x7e).contains(&byte));
	if !printable || text.contains('%') || text.contains('"') {
		return Err(EngineError::new(
			"key.unsupported",
			format!(
				"{what} {} holds a character the first-logon script cannot carry (use plain printable ASCII, no %)",
				py_repr(text)
			),
		)
		.with_subject(text));
	}
	Ok(text.to_string())
}

fn report(text: &str) -> [String; 2] {
	[
		format!("echo {text} >> \"%LOG%\""),
		format!("if \"%REMIX_TESTBOOT%\"==\"1\" echo {text} >> COM1"),
	]
}

/// The bytes of `REMIX.CMD` for `actions`. On the test install CD the script ends by shutting the machine down and then holding the
/// `RunOnce` (the explorer starts the `Run` programs, the host link among them, only when it returns) until the shutdown takes the session.
pub fn render(token: &str, actions: &[Action]) -> Result<Vec<u8>, EngineError> {
	let mut lines: Vec<String> = vec![
		"@echo off".into(),
		"rem First-logon script of a remix made with Remix Builder. The RunOnce value in remixreg.inf starts it.".into(),
		format!("set RX=%SystemRoot%\\{FOLDER}"),
		"set LOG=%RX%\\remix.log".into(),
		"if exist \"%RX%\\remix.done\" exit".into(),
		"set FAILED=".into(),
	];
	lines.extend(report(&format!("{PREFIX}: start {token}")));
	for action in actions {
		lines.push(format!("rem {}", action.id));
		lines.push("set RC=0".into());
		lines.extend(action.lines.iter().cloned());
		lines.push("if errorlevel 1 set RC=1".into());
		lines.push("if not \"%RC%\"==\"0\" set FAILED=1".into());
		lines.extend(report(&format!(
			"{PREFIX}: status {} {token} %RC%",
			action.id
		)));
	}
	lines.extend([
		format!("if not defined FAILED echo {PREFIX}: done {token} >> \"%LOG%\""),
		format!("if not defined FAILED echo {token} > \"%RX%\\remix.done\""),
		format!(
			"if not defined FAILED if \"%REMIX_TESTBOOT%\"==\"1\" echo {PREFIX}: done {token} >> COM1"
		),
		format!(
			"if \"%REMIX_TESTBOOT%\"==\"1\" reg delete \"{ENVIRONMENT_KEY}\" /v REMIX_TESTBOOT /f"
		),
		"if \"%REMIX_TESTBOOT%\"==\"1\" shutdown -s -t 20".into(),
		format!("if \"%REMIX_TESTBOOT%\"==\"1\" timeout /t {HOLD_SECONDS} /nobreak > nul"),
		"exit".into(),
	]);
	for line in &lines {
		let length = line.chars().count();
		if length > MAX_LINE {
			return Err(EngineError::new(
				"key.unsupported",
				format!("a line of the first-logon script is {length} characters, over {MAX_LINE}"),
			));
		}
	}
	let text = format!("{}\r\n", lines.join("\r\n"));
	if !text.is_ascii() {
		return Err(EngineError::new(
			"key.unsupported",
			"the first-logon script holds a character that is not ASCII",
		));
	}
	Ok(text.into_bytes())
}

/// `if not exist` and `mkdir` lines for each folder in a path such as `C:\Quill\Sub`, outermost first, every path quoted.
pub fn mkdir_chain(path: &str) -> Vec<String> {
	let parts: Vec<&str> = path.split('\\').collect();
	(2..=parts.len())
		.map(|count| {
			let folder = parts[..count].join("\\");
			format!("if not exist \"{folder}\" mkdir \"{folder}\"")
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn golden() -> Vec<u8> {
		let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../engine/tests/fixtures/delta/REMIX.CMD.golden");
		let bytes = std::fs::read(path).unwrap();
		// git's `text=auto` may have made the checkout's line ends `\n`; the script is CRLF.
		String::from_utf8(bytes)
			.unwrap()
			.replace("\r\n", "\n")
			.replace('\n', "\r\n")
			.into_bytes()
	}

	#[test]
	fn the_nonce_is_sixteen_hex_digits_of_the_two_hashes() {
		let one = nonce("aa", "bb");
		assert_eq!(one.len(), 16);
		assert_eq!(one, nonce("aa", "bb"));
		assert_ne!(one, nonce("aa", "bc"));
		assert_eq!(
			one,
			hex::encode(Sha256::digest(b"aa\nbb\n"))[..16].to_string()
		);
	}

	#[test]
	fn a_text_the_script_cannot_carry_is_refused() {
		assert!(check_text("Quill", "the name").is_ok());
		for bad in ["", "a%b", "a\"b", "caf\u{e9}", "tab\there"] {
			let error = check_text(bad, "the name").unwrap_err();
			assert_eq!(error.code, "key.unsupported", "{bad:?}");
		}
	}

	#[test]
	fn the_chain_makes_each_folder_outermost_first() {
		assert_eq!(
			mkdir_chain("C:\\Quill\\Sub"),
			[
				"if not exist \"C:\\Quill\" mkdir \"C:\\Quill\"",
				"if not exist \"C:\\Quill\\Sub\" mkdir \"C:\\Quill\\Sub\"",
			]
		);
	}

	#[test]
	fn a_script_without_actions_ends_with_the_test_boot_shutdown() {
		let text = String::from_utf8(render("0123456789abcdef", &[]).unwrap()).unwrap();
		assert!(text.starts_with("@echo off\r\n"));
		assert!(text.ends_with("timeout /t 120 /nobreak > nul\r\nexit\r\n"));
	}

	#[test]
	fn the_golden_script_is_the_same_bytes() {
		let all = "%ALLUSERSPROFILE%";
		let copy = |from: &str, to: &str| format!("copy /y \"{from}\" \"{to}\" > nul");
		let mut file = mkdir_chain("C:\\Quill");
		file.push(copy(
			"%RX%\\payload\\Quill\\QUILL32.EXE",
			"C:\\Quill\\QUILL32.EXE",
		));
		let mut desktop = mkdir_chain(&format!("{all}\\Desktop"));
		desktop.push(copy(
			"%RX%\\LNK01.LNK",
			&format!("{all}\\Desktop\\Quill.lnk"),
		));
		let programs = format!("{all}\\Start Menu\\Programs\\Quill");
		let mut menu = mkdir_chain(&programs);
		menu.push(copy(
			"%RX%\\LNK02.LNK",
			&format!("{programs}\\Quill help.lnk"),
		));
		let places = [
			format!("{all}\\Desktop"),
			"%USERPROFILE%\\Desktop".to_string(),
			format!("{all}\\..\\Default User\\Desktop"),
		];
		let remove: Vec<String> = places
			.iter()
			.map(|place| {
				format!(
					"if exist \"{place}\\Command Prompt.lnk\" del /f /q \"{place}\\Command Prompt.lnk\""
				)
			})
			.collect();
		let actions = [
			Action {
				id: "file-01".into(),
				what: String::new(),
				lines: file,
			},
			Action {
				id: "shortcut-01".into(),
				what: String::new(),
				lines: desktop,
			},
			Action {
				id: "shortcut-02".into(),
				what: String::new(),
				lines: menu,
			},
			Action {
				id: "remove-link-01".into(),
				what: String::new(),
				lines: remove,
			},
		];
		let made = render("@NONCE@", &actions).unwrap();
		assert_eq!(
			String::from_utf8(made).unwrap(),
			String::from_utf8(golden()).unwrap()
		);
	}
}
