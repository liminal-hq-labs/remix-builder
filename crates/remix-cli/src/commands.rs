// The commands no package has built yet, each with the work package that builds it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The commands that still answer "not built yet" (SPEC "Command line", `docs/cli.md`). A package
//! that makes one work deletes its row here and its arm in `cmd::dispatch`.

/// A command that is not built yet.
#[derive(Debug, PartialEq, Eq)]
pub struct NotBuilt {
	/// The name typed after `remix`.
	pub name: &'static str,
	/// The work package that builds it.
	pub package: &'static str,
	/// The work package's plain name.
	pub package_name: &'static str,
}

/// Every command that is not built yet.
pub const NOT_BUILT: [NotBuilt; 5] = [
	NotBuilt {
		name: "preview",
		package: "WP-RMX-8",
		package_name: "Preview and wallpaper conversion",
	},
	NotBuilt {
		name: "licences",
		package: "WP-RMX-17",
		package_name: "Licence manager and packaged sources",
	},
	NotBuilt {
		name: "check",
		package: "WP-RMX-7",
		package_name: "Build driver",
	},
	NotBuilt {
		name: "build",
		package: "WP-RMX-7",
		package_name: "Build driver",
	},
	NotBuilt {
		name: "verify",
		package: "WP-RMX-7",
		package_name: "Build driver",
	},
];

/// The row for `name`.
pub fn find(name: &str) -> Option<&'static NotBuilt> {
	NOT_BUILT.iter().find(|row| row.name == name)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_row_names_a_work_package() {
		for row in &NOT_BUILT {
			assert!(row.package.starts_with("WP-RMX-"), "{}", row.name);
			assert_eq!(find(row.name), Some(row));
		}
	}
}
