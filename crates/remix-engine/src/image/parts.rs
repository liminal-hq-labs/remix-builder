// Splits a raw disk image into zstd-compressed parts that v86's chunked async disk reads: `START-END.img.zst`, and `manifest.json`.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `image/parts.py`. The zero-free and normal-form steps are the caller's (they are timed apart), the output folder is staged
//! by the caller, the manifest names the image `remix.img` and every part is read back against the image's sum.
//!
//! Every chunk gets a file, including all-zero ones (a few bytes each), because v86 asks for any chunk the guest reads. A part is named
//! by its byte range, `START-END`, with `END` the start plus the chunk size (the last part is shorter than its name says).
//! `manifest.json` records the sizes and the SHA-256 of the raw image, written the way `json.dumps(indent=1)` writes it (no trailing
//! newline), which is the form Quill's page and `stage-web.py` read. Each chunk is compressed by the `zstd` tool (1.5.7 or later gives
//! the same bytes on every host) on a pool of workers sized by [`workers_for`], and the parts are written in order.

use std::collections::VecDeque;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::core::canonical::dumps_indent1;
use crate::host::process::{Stdin, ToolCall, ToolRunner};
use crate::host::tools::Tools;

/// The suffix of a part's file name.
pub const PART_SUFFIX: &str = ".img.zst";
/// The smallest chunk.
pub const MIN_CHUNK_SIZE: u64 = 64 * 1024;
/// The image's name in the manifest.
pub const IMAGE_NAME: &str = "remix.img";
/// The most chunks compressed side by side.
pub const DEFAULT_WORKERS: usize = 8;
/// The memory `workers_for` plans within.
pub const WORKER_BUDGET: u64 = 1 << 30;

/// A parts folder that cannot be made or does not match its image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartsError(pub String);

impl fmt::Display for PartsError {
	fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
		formatter.write_str(&self.0)
	}
}

impl std::error::Error for PartsError {}

/// What making the parts found and wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartsResult {
	/// The image's size in bytes.
	pub size: u64,
	/// The chunk size.
	pub chunk: u64,
	/// The zstd level.
	pub level: i64,
	/// How many parts (chunks) there are.
	pub parts: u64,
	/// How many chunks are all zeros.
	pub zero_parts: u64,
	/// The parts' bytes, added up (without the manifest).
	pub compressed_bytes: u64,
	/// The SHA-256 of the raw image.
	pub sha256: String,
}

/// The `zstd` tool and how to run it.
#[derive(Clone)]
pub struct Zstd {
	runner: Arc<dyn ToolRunner>,
	program: PathBuf,
}

impl Zstd {
	/// The `zstd` that `tools` finds, run through `runner`.
	pub fn find(tools: &Tools, runner: Arc<dyn ToolRunner>) -> Result<Self, PartsError> {
		let found = tools
			.find("zstd")
			.ok_or_else(|| PartsError("zstd is not installed".into()))?;
		Ok(Self {
			runner,
			program: found.path,
		})
	}

	/// A `zstd` at a known path.
	pub fn at(program: PathBuf, runner: Arc<dyn ToolRunner>) -> Self {
		Self { runner, program }
	}

	/// Compresses one chunk (a single thread: the chunks are compressed side by side instead).
	pub fn compress(&self, data: &[u8], level: i64) -> Result<Vec<u8>, PartsError> {
		let mut args: Vec<String> = vec![format!("-{level}")];
		if level > 19 {
			args.push("--ultra".into());
		}
		args.extend(["-T1", "-q", "-c"].map(String::from));
		let mut call = ToolCall::new(&self.program, args);
		call.stdin = Stdin::Bytes(data.to_vec());
		let done = self
			.runner
			.run(&call)
			.map_err(|error| PartsError(format!("zstd failed: {error}")))?;
		if done.code != Some(0) {
			return Err(PartsError(format!(
				"zstd failed: {}",
				done.stderr_text().trim()
			)));
		}
		Ok(done.stdout)
	}

	/// Decompresses one part; `None` when zstd refuses it.
	pub fn decompress(&self, data: &[u8]) -> Option<Vec<u8>> {
		let mut call = ToolCall::new(&self.program, ["-d", "-q", "-c"]);
		call.stdin = Stdin::Bytes(data.to_vec());
		let done = self.runner.run(&call).ok()?;
		(done.code == Some(0)).then_some(done.stdout)
	}
}

/// A part's file name: `START-END.img.zst`.
pub fn part_name(start: u64, chunk: u64) -> String {
	format!("{start}-{}{PART_SUFFIX}", start + chunk)
}

/// How many chunks to compress side by side: at most eight and the host's CPUs, and few enough that each worker's chunk and zstd's own
/// window (about the chunk size times 24 at level 19, so the estimate is generous) fit the memory `budget`.
pub fn workers_for(chunk: u64, level: i64, budget: u64) -> usize {
	let per_worker = chunk * if level >= 19 { 24 } else { 8 };
	let cpus = std::thread::available_parallelism().map_or(1, usize::from);
	let fit = (budget / per_worker.max(1)) as usize;
	DEFAULT_WORKERS.min(cpus).min(fit).max(1)
}

type Reply = Sender<Result<Vec<u8>, PartsError>>;

enum Waiting {
	Ready(Arc<Vec<u8>>),
	Compressing(std::sync::mpsc::Receiver<Result<Vec<u8>, PartsError>>),
}

fn write_part(out_dir: &Path, chunk: u64, start: u64, waiting: Waiting) -> Result<u64, PartsError> {
	let data = match waiting {
		Waiting::Ready(data) => data.as_ref().clone(),
		Waiting::Compressing(receiver) => receiver
			.recv()
			.map_err(|_| PartsError("a compression worker ended early".into()))??,
	};
	let path = out_dir.join(part_name(start, chunk));
	std::fs::write(&path, &data)
		.map_err(|error| PartsError(format!("{} cannot be written: {error}", path.display())))?;
	Ok(data.len() as u64)
}

fn read_chunk(source: &mut File, chunk: usize) -> Result<Vec<u8>, PartsError> {
	let mut data = Vec::new();
	source
		.take(chunk as u64)
		.read_to_end(&mut data)
		.map_err(|error| PartsError(format!("the image cannot be read: {error}")))?;
	Ok(data)
}

/// Writes every part and `manifest.json` into the existing folder `out_dir`. `normal_form` is the version to record as `normalForm`
/// (`None` leaves the key out). `progress(done, total)` is called as chunks are read.
#[allow(clippy::too_many_arguments)]
pub fn make_parts(
	zstd: &Zstd,
	image: &Path,
	out_dir: &Path,
	chunk: u64,
	level: i64,
	workers: Option<usize>,
	normal_form: Option<i64>,
	mut progress: Option<&mut dyn FnMut(u64, u64)>,
) -> Result<PartsResult, PartsError> {
	if chunk < MIN_CHUNK_SIZE || chunk & (chunk - 1) != 0 {
		return Err(PartsError(format!(
			"the chunk size must be a power of two of at least 64 KiB, not {chunk}"
		)));
	}
	if !(1..=22).contains(&level) {
		return Err(PartsError(format!(
			"the zstd level must be 1 to 22, not {level}"
		)));
	}
	if !image.is_file() {
		return Err(PartsError(format!("no such image: {}", image.display())));
	}
	let workers = workers.unwrap_or_else(|| workers_for(chunk, level, WORKER_BUDGET));
	let size = std::fs::metadata(image)
		.map_err(|error| PartsError(format!("the image cannot be read: {error}")))?
		.len();
	let zero_compressed = Arc::new(zstd.compress(&vec![0u8; chunk as usize], level)?);
	let mut source = File::open(image)
		.map_err(|error| PartsError(format!("the image cannot be read: {error}")))?;
	let mut digest = Sha256::new();
	let (mut zero_parts, mut compressed_bytes) = (0u64, 0u64);
	std::thread::scope(|scope| -> Result<(), PartsError> {
		let (job_sender, job_receiver) = channel::<(Vec<u8>, Reply)>();
		let job_receiver = Arc::new(Mutex::new(job_receiver));
		for _ in 0..workers {
			let receiver = Arc::clone(&job_receiver);
			scope.spawn(move || {
				loop {
					let job = match receiver.lock() {
						Ok(guard) => guard.recv(),
						Err(_) => break,
					};
					let Ok((data, reply)) = job else { break };
					let _ = reply.send(zstd.compress(&data, level));
				}
			});
		}
		let mut pending: VecDeque<(u64, Waiting)> = VecDeque::new();
		let mut start = 0u64;
		while start < size {
			let data = read_chunk(&mut source, chunk as usize)?;
			digest.update(&data);
			let is_zero = data.iter().all(|byte| *byte == 0);
			zero_parts += u64::from(is_zero);
			// A short last chunk is padded with zeros for the all-zero shortcut only; its part holds exactly the bytes it covers.
			if is_zero && data.len() as u64 == chunk {
				pending.push_back((start, Waiting::Ready(Arc::clone(&zero_compressed))));
			} else {
				let (reply, receiver) = channel();
				job_sender
					.send((data, reply))
					.map_err(|_| PartsError("the compression workers ended early".into()))?;
				pending.push_back((start, Waiting::Compressing(receiver)));
			}
			while pending.len() > workers * 2 {
				if let Some((at, waiting)) = pending.pop_front() {
					compressed_bytes += write_part(out_dir, chunk, at, waiting)?;
				}
			}
			if let Some(report) = progress.as_mut() {
				report((start + chunk).min(size), size);
			}
			start += chunk;
		}
		for (at, waiting) in pending {
			compressed_bytes += write_part(out_dir, chunk, at, waiting)?;
		}
		Ok(())
	})?;
	let result = PartsResult {
		size,
		chunk,
		level,
		parts: size.div_ceil(chunk),
		zero_parts,
		compressed_bytes,
		sha256: hex::encode(digest.finalize()),
	};
	let mut pairs: Vec<(&str, Value)> = vec![
		("image", json!(IMAGE_NAME)),
		("size", json!(result.size)),
		("chunk", json!(result.chunk)),
		("level", json!(result.level)),
		("parts", json!(result.parts)),
		("zeroParts", json!(result.zero_parts)),
		("compressedBytes", json!(result.compressed_bytes)),
		("sha256", json!(result.sha256)),
	];
	if let Some(version) = normal_form {
		pairs.push(("normalForm", json!(version)));
	}
	let manifest = out_dir.join("manifest.json");
	std::fs::write(&manifest, dumps_indent1(&pairs)).map_err(|error| {
		PartsError(format!("{} cannot be written: {error}", manifest.display()))
	})?;
	Ok(result)
}

fn read_manifest(parts_dir: &Path) -> Result<(u64, u64), PartsError> {
	let path = parts_dir.join("manifest.json");
	let text = std::fs::read_to_string(&path)
		.map_err(|error| PartsError(format!("{} cannot be read: {error}", path.display())))?;
	let manifest: Value = serde_json::from_str(&text)
		.map_err(|error| PartsError(format!("{} is not JSON: {error}", path.display())))?;
	match (manifest["chunk"].as_u64(), manifest["size"].as_u64()) {
		(Some(chunk), Some(size)) if chunk > 0 => Ok((chunk, size)),
		_ => Err(PartsError(format!(
			"{} has no chunk and size",
			path.display()
		))),
	}
}

/// Decompresses every part in order and returns the SHA-256 of the joined image, one chunk in memory at a time. A part that is missing,
/// will not decompress or has the wrong length, or a file in the folder the manifest does not name, is an error.
pub fn read_back(
	zstd: &Zstd,
	parts_dir: &Path,
	mut progress: Option<&mut dyn FnMut(u64, u64)>,
) -> Result<String, PartsError> {
	let (chunk, size) = read_manifest(parts_dir)?;
	let mut expected: Vec<String> = (0..size)
		.step_by(chunk as usize)
		.map(|start| part_name(start, chunk))
		.collect();
	expected.push("manifest.json".into());
	let listing = std::fs::read_dir(parts_dir)
		.map_err(|error| PartsError(format!("{} cannot be read: {error}", parts_dir.display())))?;
	let mut extra: Vec<String> = listing
		.flatten()
		.map(|entry| entry.file_name().to_string_lossy().into_owned())
		.filter(|name| !expected.contains(name))
		.collect();
	extra.sort();
	if let Some(first) = extra.first() {
		return Err(PartsError(format!(
			"{} holds {first}, which the manifest does not name",
			parts_dir.display()
		)));
	}
	let mut digest = Sha256::new();
	for start in (0..size).step_by(chunk as usize) {
		let name = part_name(start, chunk);
		let compressed = std::fs::read(parts_dir.join(&name))
			.map_err(|error| PartsError(format!("part {name} cannot be read: {error}")))?;
		let data = zstd
			.decompress(&compressed)
			.ok_or_else(|| PartsError(format!("zstd could not read part {name}")))?;
		let wanted = chunk.min(size - start);
		if data.len() as u64 != wanted {
			return Err(PartsError(format!(
				"part {name} holds {} bytes, not {wanted}",
				data.len()
			)));
		}
		digest.update(&data);
		if let Some(report) = progress.as_mut() {
			report((start + chunk).min(size), size);
		}
	}
	Ok(hex::encode(digest.finalize()))
}

/// Decompresses and joins the parts of a folder (for checks; the whole image is held in memory).
pub fn read_parts(zstd: &Zstd, parts_dir: &Path) -> Result<Vec<u8>, PartsError> {
	let (chunk, size) = read_manifest(parts_dir)?;
	let mut image = Vec::new();
	for start in (0..size).step_by(chunk as usize) {
		let path = parts_dir.join(part_name(start, chunk));
		let compressed = std::fs::read(&path).map_err(|error| {
			PartsError(format!("part {} cannot be read: {error}", path.display()))
		})?;
		image.extend(
			zstd.decompress(&compressed)
				.ok_or_else(|| PartsError(format!("zstd could not read part {start}")))?,
		);
	}
	Ok(image)
}
