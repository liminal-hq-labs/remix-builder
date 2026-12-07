// `remix-engine explain --dir REMIX [--kit KIT] [--json]`: the resolved recipe and what it changes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine explain --dir REMIX [--kit KIT] [--json]`: the resolved recipe and what it changes.

use std::path::PathBuf;

use std::io::Write as _;

use serde_json::{Value, json};

use super::Context;
use crate::core::canonical;
use crate::core::errors::Failure;
use crate::disc::inf::py_path;
use crate::recipe::recipe::{self, Resolved};
use crate::recipe::schema::py_str;

/// The command's name on the command line.
pub const NAME: &str = "explain";
/// One line of help.
pub const HELP: &str = "say what a remix's recipe resolves to and what each setting changes";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R3";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The remix folder.
	#[arg(long, value_name = "REMIX", required = true)]
	pub dir: PathBuf,
	/// The base kit (a KIT.tar or an unpacked folder), to check each key's needs.
	#[arg(long, value_name = "KIT")]
	pub kit: Option<PathBuf>,
	/// Print the explanation as JSON.
	#[arg(long)]
	pub json: bool,
}

/// The explanation document's version.
pub const SCHEMA_VERSION: i64 = 1;

/// The `explain --json` document for a resolved recipe.
pub fn document(resolved: &Resolved) -> Value {
	json!({
		"schema": SCHEMA_VERSION,
		"resolved": resolved.document(true),
		"changes": resolved.changed().iter().map(recipe::Change::as_dict).collect::<Vec<_>>(),
		"refused": resolved.refused.iter().map(recipe::Refusal::as_dict).collect::<Vec<_>>(),
		"unchecked_needs": resolved.unchecked_needs,
	})
}

/// Runs the command.
pub fn run(args: &Args, _context: &Context) -> Result<i32, Failure> {
	let kit = args.kit.as_deref().map(recipe::load_kit).transpose()?;
	let resolved = recipe::load(&args.dir, kit.as_ref(), false)?;
	let explained = document(&resolved);
	let mut out = std::io::stdout().lock();
	if args.json {
		out.write_all(canonical::dumps(&explained, false).as_bytes())?;
	} else {
		let title = resolved.text("remix.title");
		let name = if title.is_empty() {
			py_path(&args.dir)
		} else {
			title
		};
		let changes = resolved.changed();
		let mut text = format!(
			"{name}: {} remix of {}\n",
			py_str(&resolved.value("remix.target")),
			py_str(&resolved.value("base.kind"))
		);
		if changes.is_empty() {
			text.push_str("It changes nothing: the disc is the base as it is.\n");
		} else {
			text.push_str("What it changes:\n");
		}
		for change in &changes {
			text.push_str(&format!(
				"  {} ({}): {}\n",
				change.key, change.where_, change.words
			));
		}
		if !resolved.refused.is_empty() {
			text.push_str("Refused:\n");
			for item in &resolved.refused {
				text.push_str(&format!(
					"  {} [{}]: {}\n",
					item.key, item.code, item.message
				));
			}
		}
		for item in &resolved.unchecked_needs {
			let needs: Vec<&str> = item["needs"]
				.as_array()
				.into_iter()
				.flatten()
				.filter_map(Value::as_str)
				.collect();
			text.push_str(&format!(
				"Not checked, no kit given: {} needs {}\n",
				item["key"].as_str().unwrap_or(""),
				needs.join(", ")
			));
		}
		out.write_all(text.as_bytes())?;
	}
	out.flush()?;
	if !resolved.refused.is_empty() {
		let _ = writeln!(
			std::io::stderr(),
			"remix-engine explain: {} key(s) refused",
			resolved.refused.len()
		);
	}
	Ok(0)
}
