# Split a raw disk image into zstd-compressed parts that v86's chunked async disk reads: DIR/START-END.img.zst, and `manifest.json`.
# Adapted from reactos-liminal 52b7653 `parts.py`: the zero-free and normal-form steps are the caller's (they are timed apart), the
# output folder is staged by the caller, the manifest names the image `remix.img` and every part is read back against the image's sum.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Every chunk gets a file, including all-zero ones (a few bytes each), because v86 asks for any chunk the guest reads. A part is named by
# its byte range, START-END, with END the start plus the chunk size (the last part is shorter than its name says). `manifest.json`
# records the sizes and the SHA-256 of the raw image, written the way `rl parts` wrote it (`json.dumps(indent=1)`, no trailing newline),
# which is the form Quill's page and `stage-web.py` read.
import hashlib
import json
import os
import shutil
import subprocess
from collections.abc import Callable
from concurrent.futures import Future, ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

PART_SUFFIX = ".img.zst"
MIN_CHUNK_SIZE = 64 * 1024
IMAGE_NAME = "remix.img"
DEFAULT_WORKERS = 8


class PartsError(Exception):
	"""A parts directory that cannot be made or does not match its image."""


@dataclass(frozen=True)
class PartsResult:
	size: int
	chunk: int
	level: int
	parts: int
	zero_parts: int
	compressed_bytes: int
	sha256: str


def part_name(start: int, chunk: int) -> str:
	return f"{start}-{start + chunk}{PART_SUFFIX}"


def workers_for(chunk: int, level: int, budget: int = 1 << 30) -> int:
	"""How many chunks to compress side by side: at most eight and the host's CPUs, and few enough that each worker's chunk and zstd's
	own window (about the chunk size times 24 at level 19, so the estimate is generous) fit the memory `budget`."""
	per_worker = chunk * (24 if level >= 19 else 8)
	return max(1, min(DEFAULT_WORKERS, os.cpu_count() or 1, budget // per_worker))


def zstd_compress(data: bytes, level: int) -> bytes:
	"""Compress one chunk with the zstd command (a single thread: the chunks are compressed side by side instead)."""
	argv = ["zstd", f"-{level}", *(["--ultra"] if level > 19 else []), "-T1", "-q", "-c"]
	done = subprocess.run(argv, input=data, capture_output=True, check=False)
	if done.returncode != 0:
		raise PartsError(f"zstd failed: {done.stderr.decode(errors='replace').strip()}")
	return done.stdout


def make_parts(
	image: Path,
	out_dir: Path,
	chunk: int,
	level: int = 19,
	workers: int | None = None,
	normal_form: int | None = None,
	progress: Callable[[int, int], None] | None = None,
) -> PartsResult:
	"""Write every part and `manifest.json` into the existing folder `out_dir`. `normal_form` is the version to record as `normalForm`
	(`None` leaves the key out). `progress(done, total)` is called as chunks are read."""
	if chunk < MIN_CHUNK_SIZE or chunk & (chunk - 1):
		raise PartsError(f"the chunk size must be a power of two of at least 64 KiB, not {chunk}")
	if not 1 <= level <= 22:
		raise PartsError(f"the zstd level must be 1 to 22, not {level}")
	if shutil.which("zstd") is None:
		raise PartsError("zstd is not installed")
	if not image.is_file():
		raise PartsError(f"no such image: {image}")
	workers = workers or workers_for(chunk, level)
	size = image.stat().st_size
	zero_compressed = zstd_compress(bytes(chunk), level)
	digest = hashlib.sha256()
	zero_parts = compressed_bytes = 0
	pending: list[tuple[int, bytes | Future]] = []
	with open(image, "rb") as source, ThreadPoolExecutor(max_workers=workers) as pool:
		for start in range(0, size, chunk):
			data = source.read(chunk)
			digest.update(data)
			is_zero = not any(data)
			zero_parts += is_zero
			# A short last chunk is padded with zeros for the all-zero shortcut only; its part holds exactly the bytes it covers.
			if is_zero and len(data) == chunk:
				pending.append((start, zero_compressed))
			else:
				pending.append((start, pool.submit(zstd_compress, data, level)))
			while len(pending) > workers * 2:
				compressed_bytes += _write_part(out_dir, chunk, *pending.pop(0))
			if progress:
				progress(min(start + chunk, size), size)
		for item in pending:
			compressed_bytes += _write_part(out_dir, chunk, *item)
	result = PartsResult(size, chunk, level, -(-size // chunk), zero_parts, compressed_bytes, digest.hexdigest())
	manifest = {
		"image": IMAGE_NAME,
		"size": result.size,
		"chunk": result.chunk,
		"level": result.level,
		"parts": result.parts,
		"zeroParts": result.zero_parts,
		"compressedBytes": result.compressed_bytes,
		"sha256": result.sha256,
	}
	if normal_form is not None:
		manifest["normalForm"] = normal_form
	(out_dir / "manifest.json").write_text(json.dumps(manifest, indent=1))
	return result


def _write_part(out_dir: Path, chunk: int, start: int, compressed: bytes | Future) -> int:
	data = compressed if isinstance(compressed, bytes) else compressed.result()
	(out_dir / part_name(start, chunk)).write_bytes(data)
	return len(data)


def read_back(parts_dir: Path, progress: Callable[[int, int], None] | None = None) -> str:
	"""Decompress every part in order and return the SHA-256 of the joined image, one chunk in memory at a time. Raises `PartsError`
	for a part that is missing, will not decompress or has the wrong length, or for a file in the folder the manifest does not name."""
	manifest = json.loads((parts_dir / "manifest.json").read_text())
	chunk, size = manifest["chunk"], manifest["size"]
	expected = {part_name(start, chunk) for start in range(0, size, chunk)} | {"manifest.json"}
	extra = sorted(path.name for path in parts_dir.iterdir() if path.name not in expected)
	if extra:
		raise PartsError(f"{parts_dir} holds {extra[0]}, which the manifest does not name")
	digest = hashlib.sha256()
	for start in range(0, size, chunk):
		path = parts_dir / part_name(start, chunk)
		try:
			compressed = path.read_bytes()
		except OSError as error:
			raise PartsError(f"part {path.name} cannot be read: {error}") from error
		done = subprocess.run(["zstd", "-d", "-q", "-c"], input=compressed, capture_output=True, check=False)
		if done.returncode != 0:
			raise PartsError(f"zstd could not read part {path.name}")
		if len(done.stdout) != min(chunk, size - start):
			raise PartsError(f"part {path.name} holds {len(done.stdout)} bytes, not {min(chunk, size - start)}")
		digest.update(done.stdout)
		if progress:
			progress(min(start + chunk, size), size)
	return digest.hexdigest()


def read_parts(parts_dir: Path) -> bytes:
	"""Decompress and join the parts of a directory (for checks; the whole image is held in memory)."""
	manifest = json.loads((parts_dir / "manifest.json").read_text())
	chunk = manifest["chunk"]
	image = bytearray()
	for start in range(0, manifest["size"], chunk):
		done = subprocess.run(
			["zstd", "-d", "-q", "-c"], input=(parts_dir / part_name(start, chunk)).read_bytes(), capture_output=True, check=False
		)
		if done.returncode != 0:
			raise PartsError(f"zstd could not read part {start}")
		image += done.stdout
	return bytes(image)
