# Write a disc from a file tree the way the fork's own build does, and read it back: ISO 9660:1999 names (level 4), no Rock Ridge, no
# Joliet, the no-emulation El Torito entry for `loader/isoboot.bin` and the isohybrid boot record from `loader/isombr.bin`. Adapted from
# reactos-liminal 52b7653 `isobuild.py` (the writer half), reading the disc back with `isoread`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# FreeLoader reads only the Primary Volume Descriptor's directory tree, compares each name with `_stricmp` after cutting at `;`, and
# does not remove the trailing dot that ISO 9660 levels 1 to 3 add to a name with no extension, so a writer's default `SYSTEM.;1` is never
# `system`. The fork's `mkisofs -iso-level 4` stores names exactly as given. FreeLoader also copies a name into a 32-byte buffer with no
# bounds check, so a name of 32 characters or more in a folder it searches overflows its stack. `-boot-info-table` is never used: it
# overwrites boot code in `isoboot.bin`. See `docs/iso.md`.
#
# Two writes of one tree with one writer are byte for byte the same: every file time is the epoch, the volume descriptors' dates and every
# directory record's date are the epoch, cdrtools' "MKI" sector (the build time and the command line) is blanked, files are given to the
# writer in a fixed order with a fixed weight, and the hybrid boot record has a fixed disk id.
import functools
import hashlib
import os
import re
import shutil
import struct
import subprocess
import time
from dataclasses import dataclass
from pathlib import Path

from .errors import EngineError
from .isoread import SECTOR, boot_entry, read_primary_tree, read_records

BOOT_IMAGE = "loader/isoboot.bin"
HYBRID_CODE = "loader/isombr.bin"
BOOT_CATALOG = "boot.catalog"
# The boot sector's own files first on the disc, as the fork's `bootfiles.sort` orders them.
SORT_FILES = ((BOOT_CATALOG, 4), (BOOT_IMAGE, 3), ("loader/isobtrt.bin", 2))
HYBRID_HEADS = 64
HYBRID_SECTORS = 32
HYBRID_PARTITION_TYPE = 0x96
HYBRID_DISK_ID = 0x4C49_4847  # fixed, so the output is reproducible; isohybrid picks a random one
# FreeLoader copies a name into `CHAR Name[32]`, so a name of this many characters or more overflows it.
FREELOADER_NAME_LIMIT = 32
# The folders FreeLoader reads while it boots Setup and the live environment.
FREELOADER_FOLDERS = (
	"",
	"loader",
	"i386",
	"i386/system32",
	"i386/system32/config",
	"i386/system32/drivers",
	"reactos",
	"reactos/system32",
	"reactos/system32/config",
	"reactos/system32/drivers",
)
# The files FreeLoader and Setup open by name; each must be found under FreeLoader's own comparison.
BOOT_PATH = (
	"loader/freeldr.sys",
	"freeldr.ini",
	"i386/txtsetup.sif",
	"i386/unattend.inf",
	"i386/reactos.cab",
	"reactos/system32/config/system",
	"reactos/system32/ntoskrnl.exe",
	"reactos/system32/drivers/cdfs.sys",
)
WRITER_NAMES = ("mkisofs", "genisoimage")
BLOCK = 1 << 20


@dataclass(frozen=True)
class Writer:
	"""The ISO writer program: cdrtools `mkisofs` (version 3) or cdrkit `genisoimage` (1.1.x, also installed as `mkisofs`)."""

	path: str
	name: str
	version: str

	@property
	def identity(self) -> str:
		return f"{self.name} {self.version}"

	@property
	def cdrtools(self) -> bool:
		"""cdrtools has `-duplicates-once` and `-eltorito-boot`; cdrkit has `-b` and `-c`."""
		return self.name == "mkisofs"


def parse_writer_version(text: str) -> tuple[str, str] | None:
	"""The writer's name and version from its `-version` output. cdrkit is `genisoimage` 1.1.x, but the `mkisofs` link it installs
	reports itself as `mkisofs 2.01`; only cdrtools reports 3.x, so anything older is cdrkit and is named `genisoimage`."""
	found = re.match(r"\s*(mkisofs|genisoimage)\s+(\S+)", text)
	if not found:
		return None
	name, version = found.groups()
	if not version.startswith("3."):
		name = "genisoimage"
	return name, version


@functools.cache
def _probe(search_path: str) -> tuple[Writer, ...]:
	found: list[Writer] = []
	seen: set[str] = set()
	for name in WRITER_NAMES:
		located = shutil.which(name)
		if not located:
			continue
		path = os.path.realpath(located)  # Debian's `mkisofs` links to `genisoimage`, and Arch's `genisoimage` to `mkisofs`
		if path in seen:
			continue
		seen.add(path)
		try:
			done = subprocess.run([path, "-version"], capture_output=True, text=True, timeout=20, check=False)
		except (OSError, subprocess.TimeoutExpired):
			continue
		parsed = parse_writer_version(done.stdout + done.stderr)
		if parsed:
			found.append(Writer(path, *parsed))
	return tuple(found)


def detect_writer() -> Writer:
	"""The first ISO writer on the path, cdrtools first."""
	candidates = _probe(os.environ.get("PATH", ""))
	if not candidates:
		raise EngineError(
			"tool.missing", "no ISO writer is installed: install cdrtools (mkisofs) or cdrkit (genisoimage)", subject="mkisofs"
		)
	return candidates[0]


def writer_command(writer: Writer, out: Path, sort_file: Path, path_list: Path, volume: str, publisher: str) -> list[str]:
	"""The writer's command line, with the fork's own flags: level 4 names, the boot catalogue hidden, a 4-sector no-emulation boot
	image, no Rock Ridge, no Joliet and no boot info table, and every file given by a path list in a fixed order."""
	command = [writer.path, "-quiet", "-o", str(out), "-iso-level", "4", "-publisher", publisher, "-preparer", publisher]
	command += ["-volid", volume, "-volset", volume]
	if writer.cdrtools:
		command += ["-eltorito-platform", "x86", "-eltorito-boot", BOOT_IMAGE]
	else:
		command += ["-b", BOOT_IMAGE, "-c", BOOT_CATALOG]
	command += ["-no-emul-boot", "-boot-load-size", "4", "-hide", BOOT_CATALOG, "-sort", str(sort_file)]
	if writer.cdrtools:
		command.append("-duplicates-once")
	command += ["-no-cache-inodes", "-graft-points", "-path-list", str(path_list)]
	return command


def graft_name(text: str) -> str:
	"""A name or path as the writer's graft-point syntax wants it: `\\` and `=` escaped."""
	return text.replace("\\", "\\\\").replace("=", "\\=")


def tree_paths(tree: Path) -> list[str]:
	"""Every file and folder under the tree as a `/` path relative to it, sorted by the bytes of its name."""
	return sorted((path.relative_to(tree).as_posix() for path in tree.rglob("*")), key=lambda name: name.encode("utf-8"))


def path_list_text(tree: Path) -> str:
	"""`-path-list` lines (`disc path=real path`) for every file and every empty folder, in byte order of the names, so a folder's place on
	the disc follows its first name and not the filesystem's read order. A folder with files in it is not listed."""
	names = [
		path.relative_to(tree).as_posix() for path in tree.rglob("*") if not path.is_dir() or path.is_symlink() or not any(path.iterdir())
	]
	names.sort(key=lambda name: name.encode("utf-8"))
	return "".join(f"{graft_name(name)}={graft_name(str(tree / name))}\n" for name in names)


def sort_file_text(tree: Path) -> str:
	"""The writer's `-sort` file: a weight for every file, so the layout depends on the names and nothing else. The boot files keep their
	weights, 4 to 2 (higher is placed first); every other file gets 1, 0, -1 and so on in byte order of its path, so no two files tie."""
	pinned = dict(SORT_FILES)
	others = sorted(
		(path.relative_to(tree).as_posix() for path in tree.rglob("*") if not path.is_dir() or path.is_symlink()),
		key=lambda name: name.encode("utf-8"),
	)
	lines = [f"{tree}/{name} {weight}\n" for name, weight in SORT_FILES]
	lines += [f"{tree}/{name} {1 - rank}\n" for rank, name in enumerate(n for n in others if n not in pinned)]
	return "".join(lines)


def fix_times(tree: Path, epoch: int) -> None:
	for path in [tree, *tree.rglob("*")]:
		os.utime(path, (epoch, epoch), follow_symlinks=False)


def check_tree_names(tree: Path) -> None:
	"""Refuse a tree with a name FreeLoader would overflow its buffer on: 32 characters or more in a folder it searches."""
	problems = []
	for folder in FREELOADER_FOLDERS:
		directory = tree / folder if folder else tree
		if not directory.is_dir():
			continue
		for entry in sorted(directory.iterdir()):
			if len(entry.name.encode("latin-1", "replace")) >= FREELOADER_NAME_LIMIT:
				problems.append(f"{(folder + '/' if folder else '') + entry.name} ({len(entry.name)} characters)")
	if problems:
		raise EngineError(
			"key.unsupported",
			f"FreeLoader copies names into a {FREELOADER_NAME_LIMIT}-byte buffer; these names in a folder it searches are too long: "
			+ ", ".join(problems),
			subject=problems[0].split(" (")[0],
		)


def iso_date(epoch: int) -> bytes:
	"""The 17-byte volume descriptor date for `epoch`, in UTC."""
	return time.strftime("%Y%m%d%H%M%S", time.gmtime(epoch)).encode() + b"00" + b"\x00"


def fix_descriptor_dates(iso: Path, epoch: int) -> None:
	"""Set the creation, modification and effective dates of every volume descriptor to `epoch`, and blank cdrtools' "MKI" sector."""
	stamp = iso_date(epoch)
	with open(iso, "r+b") as image:
		for sector in range(16, 64):
			image.seek(sector * SECTOR)
			descriptor = image.read(7)
			if descriptor[1:6] != b"CD001":
				break
			if descriptor[0] == 255:
				image.seek((sector + 1) * SECTOR)
				if image.read(4) == b"MKI ":
					image.seek((sector + 1) * SECTOR)
					image.write(bytes(SECTOR))
				break
			if descriptor[0] in (1, 2):
				for offset in (813, 830, 864):
					image.seek(sector * SECTOR + offset)
					image.write(stamp)


def record_date(epoch: int) -> bytes:
	"""The 7-byte date of a directory record: years since 1900, month, day, hour, minute, second and the zone offset (UTC)."""
	moment = time.gmtime(epoch)
	return bytes([moment.tm_year - 1900, moment.tm_mon, moment.tm_mday, moment.tm_hour, moment.tm_min, moment.tm_sec, 0])


def fix_record_dates(iso: Path, epoch: int) -> None:
	"""Set the date of every directory record, from the primary descriptor's root record down, to `epoch`: a writer may date the root's own
	and parent records from the clock, so two writes a second apart would differ by that second."""
	stamp = record_date(epoch)
	with open(iso, "r+b") as image:
		image.seek(16 * SECTOR + 156)
		root = image.read(34)
		pending = [(struct.unpack_from("<I", root, 2)[0], struct.unpack_from("<I", root, 10)[0])]
		image.seek(16 * SECTOR + 156 + 18)
		image.write(stamp)
		seen = set()
		while pending:
			extent, size = pending.pop()
			if extent in seen:
				continue
			seen.add(extent)
			image.seek(extent * SECTOR)
			data = bytearray(image.read(size))
			position = 0
			while position < size:
				length = data[position]
				if length == 0:  # records do not cross a sector; the rest of this sector is padding
					position = (position // SECTOR + 1) * SECTOR
					continue
				data[position + 18 : position + 25] = stamp
				name_length = data[position + 32]
				name = bytes(data[position + 33 : position + 33 + name_length])
				if data[position + 25] & 2 and name not in (b"\0", b"\x01"):
					pending.append((struct.unpack_from("<I", data, position + 2)[0], struct.unpack_from("<I", data, position + 10)[0]))
				position += length
			image.seek(extent * SECTOR)
			image.write(bytes(data))


def make_hybrid(iso: Path, mbr_code: Path) -> None:
	"""What the fork's `isohybrid -b isombr.bin -t 0x96` does, with a fixed disk id: the boot record's code, the boot image's LBA in
	512-byte sectors at offset 432, one active partition of type 0x96 over the whole image, and the image padded to a whole cylinder of 64
	heads by 32 sectors."""
	code = mbr_code.read_bytes()[:432]
	cylinder = HYBRID_HEADS * HYBRID_SECTORS * 512
	size = iso.stat().st_size
	padding = (cylinder - size % cylinder) % cylinder
	cylinders = (size + padding) // cylinder
	last_cylinder = min(cylinders, 1024)
	_media, _load, boot_lba, _platform = boot_entry(iso)
	entry = bytes(
		[
			0x80,
			0,
			1,
			0,
			HYBRID_PARTITION_TYPE,
			HYBRID_HEADS - 1,
			HYBRID_SECTORS + (((last_cylinder - 1) & 0x300) >> 2),
			(last_cylinder - 1) & 0xFF,
		]
	) + struct.pack("<II", 0, cylinders * HYBRID_HEADS * HYBRID_SECTORS)
	record = code + struct.pack("<III", boot_lba * 4, 0, HYBRID_DISK_ID) + b"\0\0" + entry + bytes(48) + b"\x55\xaa"
	if len(record) != 512:
		raise EngineError(
			"file.missing", f"{mbr_code} is shorter than the 432 bytes of boot code the hybrid record needs", subject=str(mbr_code)
		)
	with open(iso, "r+b") as image:
		image.write(record)
		if padding:
			image.seek(size + padding - 1)
			image.write(b"\0")


def freeldr_name(raw: bytes) -> str:
	"""A name as FreeLoader sees it: the record's bytes up to `;`, with nothing else removed (the trailing dot stays)."""
	return raw.split(b";", 1)[0].decode("latin-1")


def freeldr_lookup(iso: Path, path: str):
	"""Find a file the way FreeLoader does: each name cut at `;` and compared without case, nothing else removed."""
	with open(iso, "rb") as image:
		image.seek(16 * SECTOR)
		descriptor = image.read(SECTOR)
		extent, length = struct.unpack_from("<I", descriptor, 158)[0], struct.unpack_from("<I", descriptor, 166)[0]
		found = None
		for part in path.split("/"):
			matches = [r for r in read_records(image, extent, length) if freeldr_name(r.raw).lower() == part.lower()]
			if not matches:
				return None
			found = matches[0]
			extent, length = found.extent, found.size
		return found


def _bad(message: str, subject: str | None = None) -> EngineError:
	return EngineError("guard.mismatch", message, subject=subject)


def read_back(iso: Path, planned: dict[str, tuple[int, str]], hybrid: bool = True) -> None:
	"""Read the disc back and refuse one FreeLoader could not read. `planned` maps each file's path to its `(size, sha256)`. Every path in
	the Primary Volume Descriptor's tree must be a planned file or folder under exactly its own name (no upper-casing, no `;1`, no
	trailing dot), every file's bytes must hash to the plan, every file FreeLoader opens must be found by its own comparison, and the boot
	entry and the hybrid boot record must be what the fork's own disc has."""
	on_disc = read_primary_tree(iso)
	folders = {path for path, record in on_disc.items() if record.is_folder}
	files = {path: record for path, record in on_disc.items() if not record.is_folder and path != BOOT_CATALOG}
	wanted_folders = {parent.as_posix() for name in planned for parent in Path(name).parents if parent.as_posix() != "."}
	missing = sorted(path for path in planned if path not in files)
	extra = sorted(path for path in files if path not in planned)
	if missing or extra:
		first = (missing or extra)[0]
		raise _bad(
			f"the disc's names differ from the tree ({len(missing)} missing, {len(extra)} extra), such as "
			f"{'missing' if missing else 'extra'} {first}",
			first,
		)
	for path in sorted(wanted_folders - folders):
		raise _bad(f"the disc has no folder {path}", path)
	with open(iso, "rb") as image:
		for path in sorted(planned, key=lambda name: files[name].extent):
			record = files[path]
			size, digest = planned[path]
			if record.size != size:
				raise _bad(f"{path} is {record.size} bytes on the disc, not {size}", path)
			hasher = hashlib.sha256()
			image.seek(record.extent * SECTOR)
			left = size
			while left:
				block = image.read(min(left, BLOCK))
				if not block:
					raise _bad(f"the disc ends inside {path}", path)
				hasher.update(block)
				left -= len(block)
			if hasher.hexdigest() != digest:
				raise _bad(f"{path} on the disc does not hash to the file in the tree", path)
	for path in BOOT_PATH:
		if path in planned and freeldr_lookup(iso, path) is None:
			raise _bad(f"FreeLoader would not find {path} on the disc", path)
	media, load_size, lba, platform = boot_entry(iso)
	if media != 0 or load_size != 4 or platform != 0:
		raise _bad(
			"the boot entry must be x86 no-emulation with a load size of 4 sectors "
			f"(it is platform {platform}, media {media}, load {load_size})"
		)
	boot = freeldr_lookup(iso, BOOT_IMAGE)
	if boot is None or boot.extent != lba:
		raise _bad(f"the boot entry does not point at /{BOOT_IMAGE}", BOOT_IMAGE)
	if hybrid:
		with open(iso, "rb") as image:
			mbr = image.read(512)
		if mbr[510:512] != b"\x55\xaa" or struct.unpack_from("<I", mbr, 432)[0] != lba * 4 or mbr[446 + 4] != HYBRID_PARTITION_TYPE:
			raise _bad("the hybrid boot record is missing or does not point at the boot image")


def write_iso(
	tree: Path,
	out: Path,
	scratch: Path,
	writer: Writer,
	epoch: int,
	volume: str,
	publisher: str,
	planned: dict[str, tuple[int, str]],
	hybrid: bool = True,
) -> Path:
	"""Write the tree as a disc at `out`. It is written beside `out`, read back against `planned`, and only then moved into place, so a
	disc FreeLoader could not read is never left behind. `scratch` holds the writer's sort file and path list."""
	check_tree_names(tree)
	if not (tree / BOOT_IMAGE).is_file():
		raise EngineError("file.missing", f"the tree has no /{BOOT_IMAGE}", subject=BOOT_IMAGE)
	if hybrid and not (tree / HYBRID_CODE).is_file():
		raise EngineError("file.missing", f"the tree has no /{HYBRID_CODE}", subject=HYBRID_CODE)
	fix_times(tree, epoch)
	scratch.mkdir(parents=True, exist_ok=True)
	sort_file = scratch / "bootfiles.sort"
	sort_file.write_text(sort_file_text(tree))
	path_list = scratch / "files.list"
	path_list.write_text(path_list_text(tree))
	out.parent.mkdir(parents=True, exist_ok=True)
	partial = out.with_name(out.name + ".part")
	partial.unlink(missing_ok=True)
	done = subprocess.run(
		writer_command(writer, partial, sort_file, path_list, volume, publisher),
		env=dict(os.environ, TZ="UTC"),
		capture_output=True,
		text=True,
		check=False,
	)
	if done.returncode != 0:
		partial.unlink(missing_ok=True)
		raise EngineError("tool.missing", f"{writer.identity} failed: {(done.stderr or done.stdout).strip()[-500:]}", subject=writer.path)
	try:
		fix_descriptor_dates(partial, epoch)
		fix_record_dates(partial, epoch)
		if hybrid:
			make_hybrid(partial, tree / HYBRID_CODE)
		read_back(partial, planned, hybrid)
	except EngineError:
		partial.unlink(missing_ok=True)
		raise
	partial.replace(out)
	return out
