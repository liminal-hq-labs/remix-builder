// `remix-engine schema --json`: the recipe schema.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine schema --json`: the recipe schema.

use std::io::Write as _;

use serde_json::Value;

use super::Context;
use crate::core::canonical;
use crate::core::errors::Failure;
use crate::recipe::schema;

/// The command's name on the command line.
pub const NAME: &str = "schema";
/// One line of help.
pub const HELP: &str = "print the recipe schema: every key a remix can set";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R3";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// Print the schema as JSON (the form the Rust side reads).
	#[arg(long)]
	pub json: bool,
}

/// Runs the command.
pub fn run(args: &Args, _context: &Context) -> Result<i32, Failure> {
	let document = schema::document();
	let mut out = std::io::stdout().lock();
	if args.json {
		out.write_all(canonical::dumps(&document, false).as_bytes())?;
		out.flush()?;
		return Ok(0);
	}
	out.write_all(render(&document).as_bytes())?;
	out.flush()?;
	Ok(0)
}

/// The plain listing: one line per key.
fn render(document: &Value) -> String {
	let mut out = String::new();
	for entry in document["keys"].as_array().into_iter().flatten() {
		let value = entry["kind"] == "value";
		let kind = if value {
			entry["type"].as_str().unwrap_or("").to_string()
		} else {
			"array of tables".to_string()
		};
		let default = if value && !entry["default"].is_null() {
			format!(
				" (default {})",
				crate::disc::inf::py_repr_value(&entry["default"])
			)
		} else {
			String::new()
		};
		out.push_str(&format!(
			"{}: {}{}. {}\n",
			entry["key"].as_str().unwrap_or(""),
			kind,
			default,
			entry["summary"].as_str().unwrap_or("")
		));
	}
	out
}
