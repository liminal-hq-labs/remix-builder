// `remix-engine inventory --kit KIT [--dir REMIX] --out FILE`: `inventory.json`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine inventory --kit KIT [--dir REMIX] --out FILE`: `inventory.json`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::Context;
use crate::core::canonical;
use crate::core::errors::{EngineError, Failure};
use crate::core::hashing::sha256_file;
use crate::core::log::log;
use crate::core::work::ensure;
use crate::disc::cab::{PathFlavour, Reader};
use crate::disc::disctree;
use crate::disc::inf::py_path;
use crate::disc::isoread;
use crate::kit::inventory::{self, Git};
use crate::recipe::recipe;

/// The command's name on the command line.
pub const NAME: &str = "inventory";
/// One line of help.
pub const HELP: &str = "write the licence inventory of the base kit, and of a remix on it";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R4";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The base kit (a KIT.tar or an unpacked folder).
	#[arg(long, value_name = "KIT", required = true)]
	pub kit: PathBuf,
	/// A remix folder, to add its components and files.
	#[arg(long, value_name = "REMIX")]
	pub dir: Option<PathBuf>,
	/// Where to write inventory.json.
	#[arg(long, value_name = "FILE", required = true)]
	pub out: PathBuf,
	/// The fork's checkout, read with git show at the kit's commit (never changed).
	#[arg(long, value_name = "DIR")]
	pub fork: Option<PathBuf>,
	/// The kit's disc, for a kit that has no disc-tree.json or cab-tree.json yet.
	#[arg(long, value_name = "ISO")]
	pub iso: Option<PathBuf>,
}

/// The disc and cabinet listings from the disc itself, for a kit that lacks them.
fn trees(
	context: &Context,
	kit: &Path,
	iso: Option<&Path>,
) -> Result<(Option<Value>, Option<Value>), EngineError> {
	let have = inventory::read_kit(kit)?;
	let Some(iso) = iso else {
		return Ok((None, None));
	};
	if have.contains_key("disc-tree.json") && have.contains_key("cab-tree.json") {
		return Ok((None, None));
	}
	let unusable = |error: std::io::Error| {
		EngineError::new(
			"folder.unsafe",
			format!("the work folder cannot be used: {error}"),
		)
	};
	let digest = sha256_file(iso).map_err(|error| {
		EngineError::new(
			"base.missing",
			format!("{} cannot be read: {error}", py_path(iso)),
		)
	})?;
	let tree = ensure(&context.work, &["extract"])
		.map_err(unusable)?
		.join(digest);
	if !tree.exists() {
		let name = iso
			.file_name()
			.map(|name| name.to_string_lossy().into_owned())
			.unwrap_or_default();
		log(
			"inventory",
			&format!("reading {name} into {}", py_path(&tree)),
		);
		isoread::extract_tree(&context.tools, context.runner.as_ref(), iso, &tree)?;
	}
	let disc = disctree::document(&tree).map_err(unusable)?;
	let inf = std::fs::read(tree.join("i386/reactos.inf")).map_err(|error| {
		EngineError::new(
			"kit.mismatch",
			format!("i386/reactos.inf cannot be read: {error}"),
		)
		.with_subject("i386/reactos.inf")
	})?;
	let reader = Reader {
		tools: &context.tools,
		runner: context.runner.as_ref(),
		flavour: PathFlavour::default(),
	};
	let cabinet =
		inventory::cab_tree(&reader, &tree.join("i386/reactos.cab"), &inf, &context.work)?;
	Ok((Some(disc), Some(cabinet)))
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let (disc, cabinet) = trees(context, &args.kit, args.iso.as_deref())?;
	if let Some(fork) = &args.fork
		&& !inventory::is_checkout(fork)
	{
		return Err(EngineError::new(
			"file.missing",
			format!("{} is not a git checkout", py_path(fork)),
		)
		.with_subject(py_path(fork))
		.into());
	}
	let git = Git {
		tools: &context.tools,
		runner: context.runner.as_ref(),
	};
	let mut result = inventory::base(&args.kit, args.fork.as_deref(), disc, cabinet, None, &git)?;
	if let Some(dir) = &args.dir {
		let kit = recipe::load_kit(&args.kit)?;
		let resolved = recipe::load(dir, Some(&kit), true)?;
		result = inventory::with_remix(&result, &resolved)?;
		for warning in inventory::warnings(&result) {
			log(
				"inventory",
				&format!(
					"{}: {}",
					warning["code"].as_str().unwrap_or(""),
					warning["text"].as_str().unwrap_or("")
				),
			);
		}
	}
	canonical::write(&args.out, &result, false)?;
	let count = result["components"].as_array().map_or(0, Vec::len);
	log(
		"inventory",
		&format!(
			"wrote {} ({count} components, from {})",
			py_path(&args.out),
			result["from"].as_str().unwrap_or("")
		),
	);
	Ok(0)
}
