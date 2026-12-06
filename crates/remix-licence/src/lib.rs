// The independent licence-package checker: the checks that fail a build and the warnings that never do.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The licence-package checker (SPEC "The licence package", `docs/licences.md`).
//!
//! It checks the package and the disc that `rl` wrote without sharing `rl`'s code, so the
//! generator cannot mark its own homework (RMX-35). A [`Check`] fails the build and always means
//! the tool's own part is incomplete; a [`Warning`] is the user's to read and ignore (owner,
//! 2026-12-03). It depends on no other workspace crate and reads only the files it is given.
//!
//! [`check`] runs the `LIC-*` checks over a package folder; [`warnings`] gives the `WARN-*` set from
//! the recipe's facts and an [`inventory::Inventory`], and works before a build.

mod checks;
pub mod facts;
pub mod inventory;
pub mod licence;
pub mod pe;
mod warn;

use std::fmt;
use std::fs;
use std::path::PathBuf;

use serde::Serialize;

pub use facts::{Distribution, PackageInput, RecipeFacts, UserComponent, UserFile};
pub use inventory::Inventory;
pub use warn::{is_microsoft_name, warnings};

/// The line every licence surface carries (RMX-42).
pub const NOT_LEGAL_ADVICE: &str =
	"This package lists what the remix contains and where its source is. It is not legal advice.";

/// A check that fails the build: what the tool ships is incomplete (PLAN §3.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
	/// A licence text the tool ships is missing or not its recorded SHA-256.
	Text,
	/// A file the tool ships is covered by no component, or by two, or is missing from the inventory.
	Unknown,
	/// A wallpaper the tool ships has no line in `CREDITS.txt`.
	Credit,
	/// `SOURCE.txt` is missing, or a component the tool ships has no source pointer.
	Source,
	/// A source the user asked to package is missing, not its pin, or disagrees with the manifest.
	Packaged,
	/// The disc's notices differ from the package's, or `SHA256SUMS` fails.
	Match,
	/// The unofficial statement is missing or changed.
	Unofficial,
}

impl Check {
	/// Every check, in the order the licence screen lists them.
	pub const ALL: [Check; 7] = [
		Check::Text,
		Check::Unknown,
		Check::Credit,
		Check::Source,
		Check::Packaged,
		Check::Match,
		Check::Unofficial,
	];

	/// The stable code the CLI prints and the receipt records.
	pub fn code(self) -> &'static str {
		match self {
			Check::Text => "LIC-TEXT",
			Check::Unknown => "LIC-UNKNOWN",
			Check::Credit => "LIC-CREDIT",
			Check::Source => "LIC-SOURCE",
			Check::Packaged => "LIC-PACKAGED",
			Check::Match => "LIC-MATCH",
			Check::Unofficial => "LIC-UNOFFICIAL",
		}
	}
}

/// A warning about the user's own choices. Never blocks a build (PLAN §3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
	/// A file the user added has no licence declared (RMX-29).
	Undeclared,
	/// A user component under a copyleft licence has no source note.
	NoSource,
	/// A public remix with no contact (RMX-10).
	Contact,
	/// A commercial remix while non-commercial wallpapers are on the disc (RMX-11).
	NonCommercial,
	/// A declared licence the tool has no text for (RMX-12).
	LicenceUnknown,
	/// A user file that looks like a Microsoft file (RMX-13).
	Microsoft,
}

impl Warning {
	/// Every warning, in the order the licence screen lists them.
	pub const ALL: [Warning; 6] = [
		Warning::Undeclared,
		Warning::NoSource,
		Warning::Contact,
		Warning::NonCommercial,
		Warning::LicenceUnknown,
		Warning::Microsoft,
	];

	/// The stable code the CLI prints and `WARNINGS.txt` records.
	pub fn code(self) -> &'static str {
		match self {
			Warning::Undeclared => "WARN-UNDECLARED",
			Warning::NoSource => "WARN-NO-SOURCE",
			Warning::Contact => "WARN-CONTACT",
			Warning::NonCommercial => "WARN-NONCOMMERCIAL",
			Warning::LicenceUnknown => "WARN-LICENCE-UNKNOWN",
			Warning::Microsoft => "WARN-MICROSOFT",
		}
	}
}

/// One failure or warning: a stable code, what it is about, and a sentence for people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Finding {
	/// `LIC-*` or `WARN-*`.
	pub code: &'static str,
	/// The file, component or key it names.
	pub subject: String,
	/// What is wrong, for people.
	pub text: String,
}

/// What a check found: failures stop a build, warnings never do.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Report {
	/// The `LIC-*` findings.
	pub failures: Vec<Finding>,
	/// The `WARN-*` findings.
	pub warnings: Vec<Finding>,
}

impl Report {
	/// Whether nothing failed (warnings do not count).
	pub fn is_ok(&self) -> bool {
		self.failures.is_empty()
	}
}

/// The folder is not a licence package.
#[derive(Debug)]
pub struct NotAPackage {
	/// The folder.
	pub path: PathBuf,
	/// Why.
	pub reason: String,
}

impl fmt::Display for NotAPackage {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		write!(
			f,
			"{} is not a licence package: {}",
			self.path.display(),
			self.reason
		)
	}
}

impl std::error::Error for NotAPackage {}

/// Reads the package's `inventory.json`, or says it is not a package (the CLI's `licence.package`).
pub fn read_inventory(package: &std::path::Path) -> Result<Inventory, NotAPackage> {
	let not = |reason: String| NotAPackage {
		path: package.to_path_buf(),
		reason,
	};
	let text = fs::read_to_string(package.join("inventory.json"))
		.map_err(|error| not(format!("inventory.json cannot be read ({error})")))?;
	Inventory::from_json(&text).map_err(|error| not(error.to_string()))
}

/// Runs the `LIC-*` checks and the `WARN-*` set, or says the folder is not a package.
pub fn try_check(input: &PackageInput<'_>) -> Result<Report, NotAPackage> {
	let inventory = read_inventory(input.package)?;
	Ok(Report {
		failures: checks::run(input, &inventory),
		warnings: warnings(input.facts, &inventory),
	})
}

/// The `LIC-*` checks over a package folder. A folder with no readable `inventory.json` fails
/// `LIC-UNKNOWN` naming it; [`try_check`] tells that apart as [`NotAPackage`].
pub fn check(input: &PackageInput<'_>) -> Report {
	match try_check(input) {
		Ok(report) => report,
		Err(error) => Report {
			failures: vec![Finding {
				code: Check::Unknown.code(),
				subject: "inventory.json".to_string(),
				text: error.to_string(),
			}],
			warnings: Vec::new(),
		},
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::collections::BTreeSet;

	#[test]
	fn codes_are_unique_and_prefixed() {
		let checks: BTreeSet<_> = Check::ALL.iter().map(|check| check.code()).collect();
		let warnings: BTreeSet<_> = Warning::ALL.iter().map(|warning| warning.code()).collect();
		assert_eq!(checks.len(), Check::ALL.len());
		assert_eq!(warnings.len(), Warning::ALL.len());
		assert!(checks.iter().all(|code| code.starts_with("LIC-")));
		assert!(warnings.iter().all(|code| code.starts_with("WARN-")));
	}

	#[test]
	fn the_line_says_it_is_not_legal_advice() {
		assert!(NOT_LEGAL_ADVICE.ends_with("It is not legal advice."));
	}
}
