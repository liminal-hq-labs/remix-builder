// `remix-engine remix-image --dir REMIX --kit KIT --build STAGE --out DIR [--extra K=V]... [--events FD]`: the `v86` image.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine remix-image --dir REMIX --kit KIT --build STAGE --out DIR [--extra K=V]... [--events FD]`: the `v86` image.

use std::path::PathBuf;

use super::Context;
use crate::core::errors::Failure;
use crate::core::events::Events;
use crate::core::log::log;
use crate::image::build::{Built, ImageOptions, build};
use crate::vm::stages::Timeouts;

/// The command's name on the command line.
pub const NAME: &str = "remix-image";
/// One line of help.
pub const HELP: &str =
	"make the v86 image: install the remix under QEMU, normalise it and write the parts";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R7";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The remix folder (remix.target must be v86).
	#[arg(long, value_name = "REMIX", required = true)]
	pub dir: PathBuf,
	/// The base kit (a KIT.tar).
	#[arg(long, value_name = "KIT", required = true)]
	pub kit: PathBuf,
	/// The folder `remix-iso --install-cd` wrote into.
	#[arg(long, value_name = "STAGE", required = true)]
	pub build: PathBuf,
	/// The folder parts/, build-manifest.json and image.json go into.
	#[arg(long, value_name = "DIR", required = true)]
	pub out: PathBuf,
	/// A fact to pin in build-manifest.json.
	#[arg(long, value_name = "KEY=VALUE", value_parser = parse_extra)]
	pub extra: Vec<String>,
	/// Write event lines to this file descriptor; - is standard output.
	#[arg(long, value_name = "FD")]
	pub events: Option<String>,
	/// Keep the installed raw disk at $REMIX_WORK/images/<lock sha256>.img.
	#[arg(long)]
	pub keep_image: bool,
	/// Run without KVM, which is very slow, instead of failing with kvm.absent.
	#[arg(long)]
	pub allow_tcg: bool,
	/// How long each install stage may run (default 1,800 with KVM).
	#[arg(long, value_name = "SECONDS", value_parser = crate::cli::parse_int, allow_negative_numbers = true)]
	pub timeout: Option<i64>,
	/// Copy the install's and the cold boot's pictures here.
	#[arg(long, value_name = "DIR")]
	pub shots: Option<PathBuf>,
}

/// `--extra KEY=VALUE`: a key of lower-case letters, digits and underscores, a value of printable ASCII up to 200 characters.
fn parse_extra(text: &str) -> Result<String, String> {
	let (key, value) = text.split_once('=').ok_or_else(|| {
		format!(
			"--extra wants KEY=VALUE with a key of lower-case letters, digits and underscores, not {text:?}"
		)
	})?;
	if key.is_empty()
		|| !key
			.bytes()
			.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
	{
		return Err(format!(
			"--extra wants KEY=VALUE with a key of lower-case letters, digits and underscores, not {key:?}"
		));
	}
	if value.len() > 200 || !value.bytes().all(|byte| (0x20..=0x7e).contains(&byte)) {
		return Err(format!(
			"--extra {key}: the value must be printable ASCII of at most 200 characters"
		));
	}
	Ok(text.to_string())
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let mut events = Events::open(args.events.as_deref())?;
	context.signals.install();
	let mut options = ImageOptions::new(&args.dir, &args.kit, &args.build, &args.out);
	options.extra = args.extra.clone();
	options.keep_image = args.keep_image;
	options.allow_tcg = args.allow_tcg;
	if let Some(seconds) = args.timeout.filter(|seconds| *seconds != 0) {
		options.timeouts = Timeouts::all(seconds);
	}
	options.shots = args.shots.clone();
	options.qemu = std::env::var("REMIX_QEMU")
		.ok()
		.filter(|name| !name.is_empty());
	if context.memory.applied().is_some()
		&& !crate::host::memory::Memory::enforced()
		&& let Some(events) = events.as_mut()
	{
		let _ = events.log(
			"warn",
			"the memory limit is recorded and not enforced on this host",
		);
	}
	match build(context, &options, events.as_mut()) {
		Ok(Built::Done(result)) => {
			log(
				"remix-image",
				&format!(
					"wrote {} ({} parts, {} bytes compressed)",
					crate::disc::inf::py_path(&result.out),
					result.manifest["parts"],
					result.build_manifest["parts"]["bytes"]
				),
			);
			Ok(0)
		}
		Ok(Built::Cancelled) => {
			if let Some(events) = events.as_mut() {
				let _ = events.done("cancelled", None);
			}
			Ok(130)
		}
		Err(error) => {
			if let Some(events) = events.as_mut() {
				let _ = events.engine_error(&error);
				let _ = events.done("failed", None);
			}
			Err(error.into())
		}
	}
}
