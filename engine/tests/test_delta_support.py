# Helpers for the delta tests: a synthetic fork disc with the files a remix edits, its kit with every feature, remix folders with a lock,
# and a way to read the files of a built disc.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
from pathlib import Path

import fakedisc
from remix_engine import isoread, kit, lockfile, recipe
from remix_engine.hashing import sha256_file
from test_kit_support import rewrite
from test_recipe_support import ALL_FEATURES, bmp, make_remix

DEBUG_LINE = b'SetupDebugOptions = "/DEBUG /KDSERIAL /DEBUGPORT=COM1 /FIRSTCHANCE"\r\n'
REACTOS_INF = (
	b'[Version]\r\nSignature = "$Windows NT$"\r\n\r\n[Directories]\r\n1 = "\\"\r\n2 = system32\r\n4 = Fonts\r\n'
	b"5 = Web\\Wallpaper\r\n82 = Resources\\Themes\\Afterglow\r\n\r\n[SourceFiles]\r\nhello.txt=1\r\nworld.txt=1\r\n"
)
THEME = (
	b"; generated\r\n\r\n[Theme]\r\nDisplayName=Afterglow {name}\r\n\r\n[Control Panel\\Desktop]\r\n"
	b"Wallpaper=%SystemRoot%\\Web\\Wallpaper\\{name}.bmp\r\nTileWallpaper=0\r\nWallpaperStyle=10\r\n\r\n"
	b"[VisualStyles]\r\nPath=%WINDIR%\\Resources\\Themes\\Afterglow\\afterglow.msstyles\r\nColorStyle={name}\r\nSize=Normal\r\n"
)


def disc_tree(tmp_path: Path, name: str = "delta", edits: dict | None = None) -> Path:
	"""The synthetic fork's tree with a debug line in `txtsetup.sif`, `Web\\Wallpaper` in `reactos.inf`, two wallpapers and two links."""
	tree = fakedisc.build_tree(tmp_path / f"tree-{name}", tmp_path / f"cab-{name}")
	txtsetup = tree / "i386" / "txtsetup.sif"
	txtsetup.write_bytes(txtsetup.read_bytes() + b"\r\n[SetupData]\r\n" + DEBUG_LINE + b";" + DEBUG_LINE)
	(tree / "i386" / "reactos.inf").write_bytes(REACTOS_INF)
	themes = tree / "reactos" / "Resources" / "Themes" / "Afterglow"
	for stem in ("Dusk", "Ember"):
		(themes / f"{stem.lower()}.theme").write_bytes(THEME.replace(b"{name}", stem.encode()))
	(tree / "reactos" / "Web" / "Wallpaper" / "Ember.bmp").write_bytes(bmp())
	desktop = tree / "Profiles" / "All Users" / "Desktop"
	desktop.mkdir(parents=True)
	(desktop / "Command Prompt.lnk").write_bytes(b"cmd link")
	(desktop / "Afterglow Read Me.lnk").write_bytes(b"readme link")
	for path, data in (edits or {}).items():
		(tree / path).write_bytes(data)
	return tree


class Base:
	"""A built base: the disc, the kit (every feature) and a work folder."""

	def __init__(self, folder: Path, edits: dict | None = None):
		self.folder = folder
		tree = disc_tree(folder, edits=edits)
		(folder / "work").mkdir()
		self.iso = fakedisc.write_iso(tree, folder / "delta.iso")
		plain = folder / "plain-kit.tar"
		kit.build(self.iso, plain, folder / "work")
		info = json.loads(rewrite_free(plain)["kit.json"])
		info["features"] = sorted(ALL_FEATURES)
		self.kit = rewrite(plain, folder / "kit.tar", {"kit.json": (json.dumps(info, indent=2, sort_keys=True) + "\n").encode()})
		self.sha = sha256_file(self.iso)
		self.work = folder / "work"
		self.count = 0

	def remix(self, sets: dict | None = None, tables: dict | None = None, files: dict | None = None, lock: bool = True) -> Path:
		"""A remix folder on this base with a lock beside it."""
		self.count += 1
		folder = self.folder / f"remix-{self.count}"
		base = {"base.iso_sha256": self.sha, "base.iso_path": str(self.iso), "remix.title": "Test"}
		make_remix(folder, {**base, **(sets or {})}, tables, files)
		if lock:
			lockfile.write(folder, recipe.load_kit(self.kit), self.work)
		return folder

	def stage(self) -> Path:
		self.count += 1
		return self.folder / f"stage-{self.count}"


def rewrite_free(path: Path) -> dict[str, bytes]:
	from test_kit_support import tar_files

	return tar_files(path)


def disc_files(iso: Path) -> dict[str, bytes]:
	"""Every file of a disc, read from its Primary Volume Descriptor's tree."""
	files = {}
	with open(iso, "rb") as image:
		for path, record in isoread.read_primary_tree(iso).items():
			if not record.is_folder:
				image.seek(record.extent * isoread.SECTOR)
				files[path] = image.read(record.size)
	return files
