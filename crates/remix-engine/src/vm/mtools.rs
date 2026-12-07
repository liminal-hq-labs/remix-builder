// Reads the FAT32 partition of a raw disk image with mtools, without mounting it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Reading only: the test boot never writes the installed disk. Every call runs `TOOL -i IMAGE@@OFFSET ...` with
//! `MTOOLS_SKIP_CHECK=1` (which only turns off mtools' own geometry comparison, which is why [`fatcheck`](super::fatcheck) runs
//! first) and `TZ=UTC`, on a standard input that is the null device so mtools cannot ask. A call has a time limit, since a tool that
//! asks on the terminal (which a process group alone does not hide) would otherwise wait for ever.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::fatcheck;
use crate::host::process::{ToolCall, ToolOutput, ToolRunner};
use crate::host::tools::Tools;

/// Setup puts the one partition at 1 MiB.
pub const PARTITION_OFFSET: u64 = 1_048_576;

/// How long one mtools call may take.
const LIMIT: Duration = Duration::from_secs(600);

/// An mtools command that failed, or an image that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MtoolsError(pub String);

impl fmt::Display for MtoolsError {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str(&self.0)
	}
}

impl std::error::Error for MtoolsError {}

/// The first partition of a raw disk image. Paths are inside the partition, with forward slashes: `ReactOS/system32/user32.dll`.
pub struct FatImage {
	/// The image.
	pub image: PathBuf,
	/// The `-i` argument.
	pub spec: String,
	offset: u64,
	runner: Arc<dyn ToolRunner>,
	tools: Tools,
	validated: AtomicBool,
	check: bool,
}

impl FatImage {
	/// The partition at `offset` of `image`, read with the tools `tools` finds through `runner`.
	pub fn new(image: &Path, offset: u64, runner: Arc<dyn ToolRunner>, tools: Tools) -> Self {
		Self {
			image: image.to_path_buf(),
			spec: format!("{}@@{offset}", image.display()),
			offset,
			runner,
			tools,
			validated: AtomicBool::new(false),
			check: true,
		}
	}

	/// The same, without the geometry check, for a test whose runner answers for an image that is not a file.
	pub fn unchecked(image: &Path, offset: u64, runner: Arc<dyn ToolRunner>, tools: Tools) -> Self {
		let mut fat = Self::new(image, offset, runner, tools);
		fat.check = false;
		fat
	}

	/// Checks the image and the partition offset against the MBR and the FAT32 geometry, once.
	pub fn validate(&self) -> Result<(), MtoolsError> {
		if !self.check || self.validated.load(Ordering::Relaxed) {
			return Ok(());
		}
		fatcheck::validate_image(&self.image, self.offset)
			.map_err(|error| MtoolsError(format!("{}: {error}", self.image.display())))?;
		self.validated.store(true, Ordering::Relaxed);
		Ok(())
	}

	/// Runs one mtools command. With `check`, a non-zero exit is an error carrying the tool's own words.
	pub fn run(&self, tool: &str, args: &[String], check: bool) -> Result<ToolOutput, MtoolsError> {
		self.validate()?;
		let found = self.tools.find(tool).ok_or_else(|| {
			MtoolsError(format!("{tool} is not installed (it is part of mtools)"))
		})?;
		let mut full: Vec<String> = vec!["-i".into(), self.spec.clone()];
		full.extend(args.iter().cloned());
		let mut call = ToolCall::new(&found.path, full);
		call.env = vec![
			("MTOOLS_SKIP_CHECK".into(), "1".into()),
			("TZ".into(), "UTC".into()),
		];
		call.timeout = Some(LIMIT);
		let output = self
			.runner
			.run(&call)
			.map_err(|error| MtoolsError(format!("{tool} {}: {error}", args.join(" "))))?;
		if check && output.code != Some(0) {
			let text = if output.stderr.is_empty() {
				output.stdout_text()
			} else {
				output.stderr_text()
			};
			return Err(MtoolsError(format!(
				"{tool} {}: {}",
				args.join(" "),
				text.trim()
			)));
		}
		Ok(output)
	}

	fn strings(args: &[&str]) -> Vec<String> {
		args.iter().map(|arg| arg.to_string()).collect()
	}

	/// Whether `path` (a file or a folder) exists.
	pub fn exists(&self, path: &str) -> Result<bool, MtoolsError> {
		let args = Self::strings(&["-a", &format!("::/{path}")]);
		Ok(self.run("mdir", &args, false)?.code == Some(0))
	}

	fn listing(&self) -> Result<String, MtoolsError> {
		Ok(self
			.run("mdir", &Self::strings(&["-s", "-b", "::/"]), true)?
			.stdout_text())
	}

	/// Every file on the partition, as paths with forward slashes and no leading slash (mdir lists a folder with a trailing slash).
	pub fn list_files(&self) -> Result<Vec<String>, MtoolsError> {
		Ok(self
			.listing()?
			.lines()
			.filter(|line| line.starts_with("::/") && !line.ends_with('/'))
			.map(|line| line[3..].to_string())
			.collect())
	}

	/// Every folder on the partition, as paths with forward slashes, no leading slash and no trailing one.
	pub fn list_dirs(&self) -> Result<Vec<String>, MtoolsError> {
		Ok(self
			.listing()?
			.lines()
			.filter(|line| line.starts_with("::/") && line.ends_with('/') && line.len() > 4)
			.map(|line| line[3..line.len() - 1].to_string())
			.collect())
	}

	/// The bytes of a file.
	pub fn read(&self, path: &str) -> Result<Vec<u8>, MtoolsError> {
		Ok(self
			.run("mtype", &Self::strings(&[&format!("::/{path}")]), true)?
			.stdout)
	}

	/// Copies a file out of the image.
	pub fn copy_out(&self, path: &str, destination: &Path) -> Result<(), MtoolsError> {
		let args = Self::strings(&[
			"-n",
			&format!("::/{path}"),
			&destination.display().to_string(),
		]);
		self.run("mcopy", &args, true).map(|_| ())
	}
}

#[cfg(test)]
mod tests {
	use remix_engine_testkit::fat::{fat_image, put};
	use remix_engine_testkit::tools_or_skip;

	use super::*;
	use crate::host::process::SystemRunner;

	fn fat(dir: &Path) -> FatImage {
		let image = dir.join("disk.img");
		fat_image(&image, 8);
		FatImage::new(
			&image,
			PARTITION_OFFSET,
			Arc::new(SystemRunner::default()),
			Tools::process(),
		)
	}

	#[test]
	fn files_are_listed_read_and_found_without_regard_to_case() {
		if !tools_or_skip(&["mformat", "mcopy", "mmd", "mdir", "mtype"]) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let fat = fat(dir.path());
		put(
			&fat.image,
			"ReactOS/system32/config/SOFTWARE",
			b"hive",
			dir.path(),
		);
		put(
			&fat.image,
			"Documents and Settings/Default User/NTUSER.DAT",
			b"user",
			dir.path(),
		);
		let listing = fat.list_files().unwrap();
		assert!(listing.contains(&"Documents and Settings/Default User/NTUSER.DAT".to_string()));
		assert!(listing.contains(&"ReactOS/system32/config/SOFTWARE".to_string()));
		// Folders are not files.
		assert!(
			!listing
				.iter()
				.any(|path| path.starts_with("ReactOS/system32/") && path.ends_with('/'))
		);
		assert!(!listing.contains(&"ReactOS/system32".to_string()));
		assert_eq!(
			fat.read("reactos/SYSTEM32/config/software").unwrap(),
			b"hive"
		);
		assert!(fat.exists("ReactOS/system32").unwrap() && !fat.exists("ReactOS/nothing").unwrap());
		assert!(
			fat.list_dirs()
				.unwrap()
				.contains(&"ReactOS/system32".to_string())
		);
		let destination = dir.path().join("copy.bin");
		fat.copy_out(
			"Documents and Settings/Default User/NTUSER.DAT",
			&destination,
		)
		.unwrap();
		assert_eq!(std::fs::read(destination).unwrap(), b"user");
	}

	#[test]
	fn reading_never_changes_the_image() {
		if !tools_or_skip(&["mformat", "mcopy", "mmd", "mdir", "mtype"]) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let fat = fat(dir.path());
		put(&fat.image, "a.txt", &vec![b'x'; 5000], dir.path());
		let before = std::fs::read(&fat.image).unwrap();
		fat.list_files().unwrap();
		fat.read("a.txt").unwrap();
		assert_eq!(std::fs::read(&fat.image).unwrap(), before);
	}

	#[test]
	fn a_contradictory_image_is_refused_before_mtools_runs() {
		if !tools_or_skip(&["mformat", "mcopy", "mmd"]) {
			return;
		}
		let dir = tempfile::tempdir().unwrap();
		let fat = fat(dir.path());
		// Entry 9 of the second FAT, written the way fatcheck's own test does.
		let boot = std::fs::read(&fat.image).unwrap()[PARTITION_OFFSET as usize..][..512].to_vec();
		let reserved = u64::from(u16::from_le_bytes([boot[14], boot[15]]));
		let per_fat = u64::from(u32::from_le_bytes([boot[36], boot[37], boot[38], boot[39]]));
		let at = PARTITION_OFFSET + (reserved + per_fat) * 512 + 9 * 4;
		let mut bytes = std::fs::read(&fat.image).unwrap();
		bytes[at as usize..at as usize + 4].copy_from_slice(&0x0FFF_FFFFu32.to_le_bytes());
		std::fs::write(&fat.image, bytes).unwrap();
		let error = fat.list_files().unwrap_err();
		assert!(error.0.contains("FAT mirror"), "{error}");
	}
}
