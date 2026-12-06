// The command line's shape: global flags, commands and their arguments.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The argument parser (RMX-55's hand parser replaced by `clap`). Global flags may come before or
//! after the command. The summaries are the help text; every command is here, and those no
//! package has built yet take any arguments and answer "not built yet".

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};

/// `remix`.
#[derive(Debug, Parser)]
#[command(
	name = "remix",
	version,
	about = "Make your own remix of Afterglow for ReactOS\n\
	         An unofficial tool by Liminal HQ Labs, not made, endorsed or supported by the ReactOS Project.",
	arg_required_else_help = false,
	subcommand_required = true
)]
pub struct Cli {
	/// The remix folder (default: the current folder)
	#[arg(long, global = true, value_name = "DIR")]
	pub dir: Option<PathBuf>,
	/// Machine-readable output, one JSON object per line
	#[arg(long, global = true)]
	pub json: bool,
	/// The work folder (default: $REMIX_WORK, else ~/.cache/remix-builder)
	#[arg(long, global = true, value_name = "DIR")]
	pub work: Option<PathBuf>,
	/// Never open a network connection
	#[arg(long, global = true)]
	pub offline: bool,
	#[command(subcommand)]
	pub command: Command,
}

/// Arguments of a command no package has built yet.
#[derive(Debug, Args)]
pub struct Anything {
	/// The command's own arguments
	#[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0.., hide = true)]
	pub args: Vec<String>,
}

/// The kinds of thing `remove` takes.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum RemoveKind {
	/// A file added with `add file`
	File,
	/// A wallpaper
	Wallpaper,
	/// A shortcut
	Shortcut,
	/// A program started at logon
	Startup,
	/// A component
	Component,
}

/// The commands.
#[derive(Debug, Subcommand)]
pub enum Command {
	/// Check this computer: Python, the engine, the disc tools, QEMU and KVM, disk and memory
	Doctor,
	/// List the configuration patterns a remix can start from
	Patterns,
	/// Make a new remix folder from a pattern
	Init {
		/// The folder to make
		dir: PathBuf,
		/// The pattern to start from (see `remix patterns`)
		#[arg(long, value_name = "NAME")]
		pattern: String,
		/// The base disc: the Afterglow Remaster's ISO (a release waits for the fork's)
		#[arg(long, value_name = "FILE")]
		base_iso: PathBuf,
		/// The base kit made from that disc
		#[arg(long, value_name = "KIT")]
		kit: Option<PathBuf>,
		/// The remix's title (default: the folder's name)
		#[arg(long, value_name = "T")]
		title: Option<String>,
	},
	/// Set one recipe key, checked against the engine's schema
	Set {
		/// The key, such as appearance.scheme
		key: String,
		/// The value
		#[arg(allow_hyphen_values = true)]
		value: String,
	},
	/// Put a recipe key back to the inherited value
	Unset {
		/// The key
		key: String,
	},
	/// Add a file, component, wallpaper, shortcut or program started at logon
	#[command(subcommand)]
	Add(Add),
	/// Remove something the remix added
	Remove {
		/// What kind of thing
		#[arg(value_enum)]
		kind: RemoveKind,
		/// Its name (a file's destination, a component's id)
		name: String,
	},
	/// Show the resolved recipe and, in plain words, what the remix changes on the disc
	Explain,
	/// Compare the disc's files and the recipe with the base or another remix
	Diff {
		/// What to compare with: base (the default) or another remix folder
		#[arg(long, value_name = "base|DIR")]
		against: Option<String>,
	},
	/// Draw the desktop mock, each wallpaper and each shortcut icon as PNG files
	#[command(after_help = "Not built yet: WP-RMX-8 (Preview and wallpaper conversion) builds it.")]
	Preview(Anything),
	/// The licence manager: components, declarations, packaged sources and checks
	#[command(
		after_help = "Not built yet: WP-RMX-17 (Licence manager and packaged sources) builds it."
	)]
	Licences(Anything),
	/// Check everything that can fail before a build, then show the warnings
	Check {
		/// The run will include a test boot, so check for KVM too
		#[arg(long)]
		test_boot: bool,
	},
	/// Write remix.lock.json
	Lock,
	/// Check, build the disc and the licence package, and optionally test-boot it
	Build {
		/// Test-boot the new disc in QEMU before it replaces out/
		#[arg(long)]
		test_boot: bool,
		/// Write the event lines (JSON, one per line) to standard output
		#[arg(long)]
		events: bool,
	},
	/// Test-boot the last build in QEMU: install, first logon, pictures, payload check
	Verify {
		/// Write the event lines (JSON, one per line) to standard output
		#[arg(long)]
		events: bool,
	},
	/// Print the commands that recreate this folder from its pattern
	Journal,
}

/// What `add` takes.
#[derive(Debug, Subcommand)]
pub enum Add {
	/// Copy a file into files/ and add a [[files]] entry
	File {
		/// The file to copy
		src: PathBuf,
		/// Where it goes on the installed system, below the system drive (Quill/QUILL32.EXE)
		dest: String,
		/// The component that made it
		#[arg(long, value_name = "ID")]
		component: Option<String>,
	},
	/// Add a component, or change the one with this id
	Component {
		/// The component's id
		id: String,
		/// Its name
		#[arg(long, value_name = "N")]
		name: Option<String>,
		/// Its licence: an SPDX expression or text
		#[arg(long, value_name = "SPDX|TEXT")]
		licence: Option<String>,
		/// Its copyright line
		#[arg(long, value_name = "TEXT")]
		copyright: Option<String>,
		/// A licence text to keep with the remix
		#[arg(long, value_name = "F")]
		licence_file: Option<PathBuf>,
		/// Where its source is: a URL, or included
		#[arg(long, value_name = "URL|included")]
		source: Option<String>,
		/// A note about the source
		#[arg(long, value_name = "TEXT")]
		source_note: Option<String>,
		/// Its home page
		#[arg(long, value_name = "URL")]
		homepage: Option<String>,
	},
	/// Keep a picture as a wallpaper, converted to a 24-bit BMP
	Wallpaper {
		/// The picture
		image: PathBuf,
		/// The name in the wallpaper list
		#[arg(long, value_name = "NAME")]
		name: String,
		/// The component that made it
		#[arg(long, value_name = "ID")]
		component: Option<String>,
		/// Make it the default wallpaper
		#[arg(long)]
		default: bool,
	},
	/// Add a shortcut
	Shortcut {
		/// The shortcut's name
		name: String,
		/// What it runs
		target: String,
		/// Arguments to pass
		#[arg(long, value_name = "A", allow_hyphen_values = true)]
		arguments: Option<String>,
		/// An icon (.ico) to keep with the remix
		#[arg(long, value_name = "ICO")]
		icon: Option<PathBuf>,
		/// The folder it starts in
		#[arg(long, value_name = "D")]
		working_dir: Option<String>,
	},
	/// Add a program that starts at logon
	Startup {
		/// Its name
		name: String,
		/// The command to run
		#[arg(allow_hyphen_values = true)]
		command: String,
	},
}
