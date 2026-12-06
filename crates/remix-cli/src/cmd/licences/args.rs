// The arguments of `remix licences`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The `licences` subcommands as `clap` derives them (`docs/cli.md`).

use std::path::PathBuf;

use clap::Subcommand;

/// What `remix licences` takes.
#[derive(Debug, Subcommand)]
pub enum LicencesCmd {
	/// List every component and, with --files, every file, with its licence and where its source is
	List {
		/// Also list each file of the remix
		#[arg(long)]
		files: bool,
	},
	/// Declare a licence, copyright, licence text or source note for files, a folder or a component
	Declare {
		/// A file's destination, a folder of them, or a wallpaper's name
		#[arg(required = true, num_args = 1..)]
		paths: Vec<String>,
		/// The component they belong to (default: the one they already have, else one named after the first path)
		#[arg(long, value_name = "ID")]
		component: Option<String>,
		/// The licence: an SPDX expression or text
		#[arg(long, value_name = "L")]
		licence: Option<String>,
		/// The copyright line
		#[arg(long, value_name = "C")]
		copyright: Option<String>,
		/// A licence text to keep with the remix
		#[arg(long, value_name = "F")]
		licence_file: Option<PathBuf>,
		/// Where the source is: a URL, or included
		#[arg(long, value_name = "URL|included")]
		source: Option<String>,
		/// A note about the source
		#[arg(long, value_name = "T")]
		source_note: Option<String>,
	},
	/// Put files back to "licence not declared"
	Undeclare {
		/// A file's destination, a folder of them, or a wallpaper's name
		#[arg(required = true, num_args = 1..)]
		paths: Vec<String>,
	},
	/// Show the warnings about your own files (never an error)
	Warnings,
	/// List the packageable sources: id, size, URL, SHA-256, fetched or not, included or not
	Sources,
	/// Package these sources with the remix
	Include {
		/// The sources' ids
		#[arg(required_unless_present = "all", conflicts_with = "all", num_args = 1..)]
		ids: Vec<String>,
		/// Every source
		#[arg(long)]
		all: bool,
	},
	/// Stop packaging these sources
	Exclude {
		/// The sources' ids
		#[arg(required = true, num_args = 1..)]
		ids: Vec<String>,
	},
	/// Download sources into the cache after showing their sizes (default: the included ones)
	Fetch {
		/// The sources' ids
		#[arg(conflicts_with = "all", num_args = 0..)]
		ids: Vec<String>,
		/// Every fetchable source
		#[arg(long)]
		all: bool,
		/// Do not ask first
		#[arg(long)]
		yes: bool,
	},
	/// Run the licence checks on a package folder (default: out/licences)
	Check {
		/// The package folder
		package: Option<PathBuf>,
	},
}
