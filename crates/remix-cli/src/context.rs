// What every command knows: the folder, the flags, the work folder and where the binary runs from.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The command's context: global flags resolved once.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use remix_model::kit::KitFiles;
use remix_model::safe::{SafetyContext, resolve};
use remix_model::{RemixFolder, Schema, layout};

use crate::error::CliError;

/// The memory the engine may use: 3 GiB (RMX-77).
pub const MEMORY_CAP_BYTES: u64 = 3 * 1024 * 1024 * 1024;

/// The global flags and what is derived from them.
#[derive(Debug)]
pub struct Ctx {
	/// The remix folder (`--dir`, default the current folder).
	pub dir: PathBuf,
	/// `--json`.
	pub json: bool,
	/// The work folder (`--work`, else `$REMIX_WORK`, else `~/.cache/remix-builder`).
	pub work: PathBuf,
	/// `--offline`; nothing connects yet.
	#[allow(dead_code)]
	pub offline: bool,
	/// This binary.
	pub exe: PathBuf,
}

impl Ctx {
	/// Resolves the flags.
	pub fn new(dir: Option<PathBuf>, json: bool, work: Option<PathBuf>, offline: bool) -> Ctx {
		let home = std::env::var_os("HOME").map(PathBuf::from);
		let work = work
			.or_else(|| std::env::var_os("REMIX_WORK").map(PathBuf::from))
			.or_else(|| home.map(|home| home.join(".cache/remix-builder")))
			.unwrap_or_else(|| PathBuf::from(".remix-work"));
		Ctx {
			dir: dir.unwrap_or_else(|| PathBuf::from(".")),
			json,
			work: std::path::absolute(&work).unwrap_or(work),
			offline,
			exe: std::env::current_exe().unwrap_or_else(|_| PathBuf::from("remix")),
		}
	}

	/// The folder a checkout of this repository would be, when the binary runs from one.
	pub fn repository(&self) -> Option<PathBuf> {
		let exe = resolve(&self.exe);
		exe.ancestors()
			.skip(1)
			.find(|dir| dir.join("engine.toml").is_file() && dir.join("Cargo.toml").is_file())
			.map(Path::to_path_buf)
	}

	/// What `remix` must never write in.
	pub fn safety(&self, base_isos: Vec<PathBuf>) -> SafetyContext {
		SafetyContext {
			home: std::env::var_os("HOME").map(PathBuf::from),
			work: self.work.clone(),
			repository: self.repository(),
			base_isos,
		}
	}

	/// Opens the remix folder, refusing one written against another schema.
	pub fn open_folder(&self, allow_drift: bool) -> Result<RemixFolder, CliError> {
		let schema = Arc::new(Schema::embedded());
		let mut folder = RemixFolder::open_with(&self.dir, Arc::clone(&schema))?;
		if !allow_drift && folder.schema_drift(&schema) {
			return Err(CliError::new(
				"schema.drift",
				"the folder was written against another recipe schema",
			));
		}
		folder.set_kit_features(self.kit_features(&folder));
		Ok(folder)
	}

	/// The kit the folder names, or the one `remix` made in the work folder for its disc.
	pub fn kit_path(&self, folder: &RemixFolder) -> Option<PathBuf> {
		let base = folder.base();
		if let Some(kit) = base.kit_path
			&& kit.is_file()
		{
			return Some(kit);
		}
		let cached = self
			.work
			.join("kits")
			.join(format!("{}.tar", base.iso_sha256));
		cached.is_file().then_some(cached)
	}

	fn kit_features(&self, folder: &RemixFolder) -> Option<BTreeSet<String>> {
		let path = self.kit_path(folder)?;
		KitFiles::open(&path).ok().map(|kit| kit.features())
	}

	/// The folder's lock file.
	pub fn lock_path(folder: &RemixFolder) -> PathBuf {
		folder.root().join(layout::LOCK)
	}
}
