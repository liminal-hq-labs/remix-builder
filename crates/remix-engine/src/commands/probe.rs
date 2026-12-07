// `remix-engine probe ISO [--json]`: what disc this is.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine probe ISO [--json]`: what disc this is.

use std::path::PathBuf;

use std::io::Write as _;

use serde_json::Value;

use super::Context;
use crate::core::canonical;
use crate::core::errors::Failure;
use crate::disc::inf::py_path;
use crate::disc::probe::{Reader, probe};

/// The command's name on the command line.
pub const NAME: &str = "probe";
/// One line of help.
pub const HELP: &str = "say what a disc is and list what it holds";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R3";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The disc image to read.
	pub iso: PathBuf,
	/// Print the probe document as JSON.
	#[arg(long)]
	pub json: bool,
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let reader = Reader {
		tools: &context.tools,
		runner: context.runner.as_ref(),
	};
	let document = probe(&reader, &args.iso, &context.work)?;
	let mut out = std::io::stdout().lock();
	if args.json {
		out.write_all(canonical::dumps(&document, false).as_bytes())?;
	} else {
		out.write_all(render(&args.iso, &document).as_bytes())?;
	}
	out.flush()?;
	Ok(0)
}

fn text(value: &Value) -> String {
	value.as_str().unwrap_or("").to_string()
}

/// The plain report: kind, volume, publisher, boot entry, setup facts, features and the file count.
fn render(iso: &std::path::Path, document: &Value) -> String {
	use crate::disc::inf::py_repr;
	let disc = &document["iso"];
	let boot = &document["boot"];
	let mut out = format!("{}: {}\n", py_path(iso), text(&document["kind"]));
	out.push_str(&format!(
		"  volume    {}, {} bytes, sha256 {}\n",
		py_repr(&text(&disc["volume"])),
		disc["size"],
		text(&disc["sha256"])
	));
	out.push_str(&format!(
		"  publisher {}, created {}\n",
		py_repr(&text(&disc["publisher"])),
		text(&disc["created"])
	));
	if !boot.is_null() {
		out.push_str(&format!(
			"  boot      {} {} (load size {}, emulation {})\n",
			text(&boot["platform"]),
			text(&boot["image"]),
			boot["load_size"],
			text(&boot["emulation"])
		));
	}
	let setup = &document["setup"];
	let join = |value: &Value| {
		let items: Vec<String> = value.as_array().into_iter().flatten().map(text).collect();
		if items.is_empty() {
			"none".to_string()
		} else {
			items.join(", ")
		}
	};
	out.push_str(&format!(
		"  setup     cabinets {}; hive INFs {}\n",
		join(&setup["cabinets"]),
		join(&setup["hive_infs"])
	));
	out.push_str(&format!("  features  {}\n", join(&document["features"])));
	out.push_str(&format!("  files     {}\n", document["files"]));
	out
}
