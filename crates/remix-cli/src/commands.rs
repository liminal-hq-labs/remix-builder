// The commands the plan names, each with the work package that builds it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The command table (SPEC "Command line", `docs/cli.md`). One row per command the plan names
//! (PLAN §2.2), with its one-line summary and the work package that builds it.

/// A command of the `remix` binary.
#[derive(Debug, PartialEq, Eq)]
pub struct Command {
	/// The name typed after `remix`.
	pub name: &'static str,
	/// The usage line after the name.
	pub usage: &'static str,
	/// What it does, in one line.
	pub summary: &'static str,
	/// The work package that builds it.
	pub package: &'static str,
	/// The work package's plain name.
	pub package_name: &'static str,
}

const FOLDER: (&str, &str) = ("WP-RMX-5", "Rust workspace and the remix folder");
const PREVIEW: (&str, &str) = ("WP-RMX-8", "Preview and wallpaper conversion");
const LICENCES: (&str, &str) = ("WP-RMX-17", "Licence manager and packaged sources");
const DRIVER: (&str, &str) = ("WP-RMX-7", "Build driver");

const fn command(
	name: &'static str,
	usage: &'static str,
	summary: &'static str,
	package: (&'static str, &'static str),
) -> Command {
	Command {
		name,
		usage,
		summary,
		package: package.0,
		package_name: package.1,
	}
}

/// Every command, in the order `remix --help` lists them.
pub const COMMANDS: [Command; 16] = [
	command(
		"doctor",
		"",
		"Check this computer: Python, rl at its pin, the disc tools, QEMU and KVM, disk and memory",
		FOLDER,
	),
	command(
		"patterns",
		"",
		"List the configuration patterns a remix can start from",
		FOLDER,
	),
	command(
		"init",
		"DIR --pattern NAME [--base-iso FILE | --base-release TAG]",
		"Make a new remix folder from a pattern",
		FOLDER,
	),
	command(
		"set",
		"KEY VALUE",
		"Set one recipe key, checked against rl's schema",
		FOLDER,
	),
	command(
		"unset",
		"KEY",
		"Put a recipe key back to the inherited value",
		FOLDER,
	),
	command(
		"add",
		"file|component|wallpaper|shortcut|startup ...",
		"Add a file, component, wallpaper, shortcut or program started at logon",
		FOLDER,
	),
	command(
		"remove",
		"file|wallpaper|shortcut|startup|component NAME",
		"Remove something the remix added",
		FOLDER,
	),
	command(
		"explain",
		"",
		"Show the resolved recipe and, in plain words, what the remix changes on the disc",
		FOLDER,
	),
	command(
		"diff",
		"[--against base|DIR]",
		"Compare the disc's files and the recipe with the base or another remix",
		FOLDER,
	),
	command(
		"preview",
		"[--out DIR]",
		"Draw the desktop mock, each wallpaper and each shortcut icon as PNG files",
		PREVIEW,
	),
	command(
		"licences",
		"list|declare|undeclare|warnings|sources|include|exclude|fetch|check ...",
		"The licence manager: components, declarations, packaged sources and checks",
		LICENCES,
	),
	command(
		"check",
		"",
		"Check everything that can fail before a build, then show the warnings",
		DRIVER,
	),
	command("lock", "", "Write remix.lock.json", FOLDER),
	command(
		"build",
		"[--test-boot] [--events]",
		"Check, build the disc and the licence package, and optionally test-boot it",
		DRIVER,
	),
	command(
		"verify",
		"[--events]",
		"Test-boot the last build in QEMU: install, first logon, pictures, payload check",
		DRIVER,
	),
	command(
		"journal",
		"",
		"Print the commands that recreate this folder from its pattern",
		FOLDER,
	),
];

/// The command called `name`.
pub fn find(name: &str) -> Option<&'static Command> {
	COMMANDS.iter().find(|command| command.name == name)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::collections::BTreeSet;

	#[test]
	fn names_are_unique() {
		let names: BTreeSet<_> = COMMANDS.iter().map(|command| command.name).collect();
		assert_eq!(names.len(), COMMANDS.len());
	}

	#[test]
	fn every_command_names_a_work_package() {
		for command in &COMMANDS {
			assert!(command.package.starts_with("WP-RMX-"), "{}", command.name);
		}
	}
}
