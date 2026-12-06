# Helpers for the inventory and notices tests: a synthetic kit (the synthetic fork's files plus the savers, the font and the optional
# files a fork disc carries), built as a folder of `kit.json`, `disc-tree.json`, `cab-tree.json` and `base.json`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import copy
import hashlib
import json
import os
import re
import shutil
from pathlib import Path

from remix_engine import canonical, disctree

FIXTURES = Path(__file__).parent / "fixtures"
GOLDEN = Path(__file__).parent / "golden" / "notices"
EXTRA_DISC = {
	"reactos/system32/AGLOGON.SCR": b"saver\n",
	"reactos/Fonts/aglui.ttf": b"font\n",
	"reactos/Fonts/DroidSansFallback.ttf": b"droid\n",
	"LICENSES/OFL.txt": b"ofl\n",
	"LICENSES/LICENSE-APACHE": b"apache\n",
	"LICENSES/LICENSE-MIT": b"mit\n",
	"i386/reactos.cab": b"not a real cabinet\n",
}
EXTRA_CAB = {  # (name, dir): bytes
	("winevdm_setup.exe", ""): b"vdm\n",
	("wine_gecko-2.40-x86.msi", ""): b"gecko\n",
	("DroidSansFallback.ttf", "Fonts"): b"droid\n",
	("NOTICE_for_Droid_Font.txt", ""): b"notice\n",
	("AGLOGON.SCR", "system32"): b"saver\n",
}
CATALOGUE = [
	{
		"id": "reactos",
		"name": "ReactOS 0.4.16",
		"url": "https://example.invalid/reactos-822e8647.tar",
		"sha256": "ab" * 32,
		"size": 100,
		"fetchable": True,
	},
	{
		"id": "winevdm",
		"name": "WineVDM",
		"url": "https://example.invalid/winevdm-bc73d62b.tar",
		"sha256": None,
		"size": None,
		"fetchable": True,
	},
	{
		"id": "wine-gecko",
		"name": "Wine Gecko 2.40",
		"url": "https://example.invalid/wine-mozilla-2.40-src.tar.bz2",
		"sha256": "cd" * 32,
		"size": 2048,
		"fetchable": True,
	},
]


def golden(name: str, data: bytes) -> bytes:
	"""The committed golden `name`; with `REMIX_UPDATE_GOLDEN=1` the file is rewritten from `data` first. A text golden is returned with
	CRLF line ends whatever git's `text=auto` made of the file, because the notices are CRLF."""
	path = GOLDEN / name
	if os.environ.get("REMIX_UPDATE_GOLDEN") == "1":
		path.parent.mkdir(parents=True, exist_ok=True)
		path.write_bytes(data)
	text = path.read_bytes()
	return re.sub(rb"\r?\n", b"\r\n", text) if path.suffix == ".txt" else text


def _entry(path: str, data: bytes) -> dict:
	return {"path": path, "size": len(data), "sha256": hashlib.sha256(data).hexdigest()}


def make_kit(folder: Path, extra_disc: dict | None = None, extra_cab: dict | None = None) -> Path:
	"""A kit folder for the synthetic fork: the fixture's tree, `EXTRA_DISC`, and a cabinet listing of `EXTRA_CAB` and two files."""
	tree = folder / "tree"
	shutil.copytree(FIXTURES / "synthetic-fork", tree)
	for path, data in {**EXTRA_DISC, **(extra_disc or {})}.items():
		(tree / path).parent.mkdir(parents=True, exist_ok=True)
		(tree / path).write_bytes(data)
	kit = folder / "kit"
	kit.mkdir()
	for name in ("kit.json", "base.json"):
		shutil.copy(FIXTURES / "kit-min" / name, kit / name)
	members = {("hello.txt", ""): b"hello\n", ("world.txt", ""): b"world\n", **EXTRA_CAB, **(extra_cab or {})}
	files = [{**_entry(name, data), "name": name, "dir_id": 1, "dir": directory} for (name, directory), data in sorted(members.items())]
	for entry in files:
		del entry["path"]
	canonical.write(kit / "disc-tree.json", disctree.document(tree))
	canonical.write(kit / "cab-tree.json", {"schema": 1, "cabinet": "i386/reactos.cab", "sha256": "0" * 64, "files": files})
	return kit


def trees(kit: Path) -> tuple[dict, dict]:
	return json.loads((kit / "disc-tree.json").read_text()), json.loads((kit / "cab-tree.json").read_text())


def table(*components: dict) -> dict:
	"""The committed table with its components replaced by `components`, each given the fields a test does not care about."""
	from remix_engine import inventory

	result = copy.deepcopy(inventory.load_table())
	result["component"] = [
		{"name": c["id"], "origin": "reactos", "licence": "MIT", "licence_texts": [], "copyright": "", "paths": [], **c} for c in components
	]
	return result
