# Helpers for the recipe tests: write a remix folder from a few keys, and make a kit folder with the features a test wants.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import shutil
import struct
from pathlib import Path

FIXTURES = Path(__file__).parent / "fixtures"
ISO_SHA = "832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde"
ALL_FEATURES = ["optional-droid", "optional-gecko", "optional-winevdm", "porchlight", "savers", "themes-10", "typography", "ui-font"]


def bmp(width: int = 2, height: int = 2, bits: int = 24) -> bytes:
	row = (width * 3 + 3) // 4 * 4
	pixels = (b"\x10\x20\x30" * width).ljust(row, b"\0") * height
	header = b"BM" + struct.pack("<IHHI", 54 + len(pixels), 0, 0, 54)
	return header + struct.pack("<IiiHHIIiiII", 40, width, height, 1, bits, 0, len(pixels), 2835, 2835, 0, 0) + pixels


def toml_text(sets: dict, tables: dict) -> str:
	"""`remix.toml` text from dotted scalar keys and array tables. JSON strings, ints, booleans and lists are valid TOML."""
	sections: dict[str, dict] = {}
	for key, value in sets.items():
		section, _, name = key.rpartition(".")
		sections.setdefault(section, {})[name] = value
	lines = []
	for section, body in sections.items():
		lines.append(f"[{section}]")
		lines += [f"{name} = {json.dumps(value)}" for name, value in body.items()]
		lines.append("")
	for name, rows in tables.items():
		for row in rows:
			lines.append(f"[[{name}]]")
			lines += [f"{field} = {json.dumps(value)}" for field, value in row.items()]
			lines.append("")
	return "\n".join(lines)


def make_remix(folder: Path, sets: dict | None = None, tables: dict | None = None, files: dict | None = None) -> Path:
	"""A remix folder holding `.remix/owned`, the minimal recipe plus `sets` and `tables`, and `files` (path to bytes)."""
	base = {
		"recipe.extends": "base:afterglow",
		"base.kind": "afterglow-fork",
		"base.iso_sha256": ISO_SHA,
		"remix.title": "Test",
	}
	folder.mkdir(parents=True)
	(folder / ".remix").mkdir()
	(folder / ".remix" / "owned").write_text("owned\n")
	(folder / "disc.iso").write_bytes(b"not a disc")
	(folder / "remix.toml").write_text(toml_text({**base, **(sets or {})}, tables or {}))
	for name, data in (files or {}).items():
		(folder / name).parent.mkdir(parents=True, exist_ok=True)
		(folder / name).write_bytes(data)
	return folder


def make_kit(folder: Path, features: list[str] | None = None, commit: str | None = "65534646eb6c") -> Path:
	"""A copy of the fixture kit with the named features (all of them by default) and fork commit."""
	shutil.copytree(FIXTURES / "kit-min", folder)
	info = json.loads((folder / "kit.json").read_text())
	info["features"] = sorted(ALL_FEATURES if features is None else features)
	info["fork"]["commit"] = commit
	(folder / "kit.json").write_text(json.dumps(info, indent=2, sort_keys=True) + "\n")
	return folder
