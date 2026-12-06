#!/usr/bin/env python3
# Writes the licence-checker fixtures: one passing package and one variant per check and warning code.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Run `python3 tests/fixtures/licences/generate.py` to rewrite every fixture folder beside this file.

Each fixture holds `facts.json`, `disc-tree.json`, `cab-tree.json`, `disc-notices/` and `package/`.
The files are small text stand-ins; no ReactOS binary is committed. The variants are the good
package with exactly one thing changed, and `SHA256SUMS` is recomputed so nothing else fails.
"""

import copy
import hashlib
import json
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent

SENTENCE = "not made, endorsed or supported by the ReactOS Project"

COPYING = "Stand-in for the GNU General Public License, version 2.\n"
MIT = "Stand-in for the MIT licence.\n"
APACHE = "Stand-in for the Apache licence, version 2.0.\n"


def sha(data):
	return hashlib.sha256(data).hexdigest()


def component(cid, name, origin, licence, texts, source, paths, **extra):
	item = {
		"id": cid,
		"name": name,
		"origin": origin,
		"version": "synthetic",
		"licence": licence,
		"licence_texts": texts,
		"copyright": "Synthetic authors",
		"source": source,
		"paths": paths,
		"credits": [],
		"declared": True,
	}
	item.update(extra)
	return item


def base():
	"""The good fixture, as a dictionary of everything a fixture folder holds."""
	disc = {
		"README-AFTERGLOW.txt": b"The Afterglow disc: a stand-in for its readme.\n",
		"AFTERGLOW-CHANGES.txt": b"A stand-in for the disc's list of changes.\n",
		"REMIX-README.txt": (
			"This is a remix of Afterglow for ReactOS.\n"
			f"It is unofficial: it is {SENTENCE}.\n"
			"This package lists what the remix contains and where its source is. It is not legal advice.\n"
		).encode(),
		"REMIX-CHANGES.txt": b"What this remix changed: nothing but the title.\n",
		"LICENSES/COPYING": COPYING.encode(),
		"LICENSES/LICENSE-MIT": MIT.encode(),
		"LICENSES/LICENSE-APACHE": APACHE.encode(),
	}
	archive = b"A stand-in for the ReactOS source archive.\n"
	manifest = {
		"schema": 1,
		"sources": [
			{
				"id": "reactos",
				"file": "reactos-synthetic.tar",
				"url": "https://example.invalid/reactos-synthetic.tar",
				"sha256": sha(archive),
				"size": len(archive),
				"licence": "GPL-2.0-or-later",
				"covers": ["reactos"],
			}
		],
	}
	inventory = {
		"schema": 1,
		"from": "table",
		"components": [
			component(
				"reactos", "ReactOS (synthetic)", "reactos", "GPL-2.0-or-later", ["COPYING"],
				"included:source/reactos-synthetic.tar",
				["i386/**", "loader/**", "reactos/**", "C:/ReactOS/**"],
			),
			component(
				"afterglow-fork", "Afterglow fork (synthetic)", "afterglow-fork", "MIT", ["LICENSE-MIT"],
				"https://example.invalid/afterglow-for-reactos",
				["README-AFTERGLOW.txt", "AFTERGLOW-CHANGES.txt", "autorun.inf", "LICENSES/**"],
			),
			component(
				"afterglow-themes", "Afterglow themes (synthetic)", "afterglow-themes", "Apache-2.0", ["LICENSE-APACHE"],
				"https://example.invalid/afterglow-themes",
				["reactos/Resources/Themes/**", "reactos/Web/Wallpaper/**"],
			),
			component(
				"afterglow-savers", "Afterglow savers (synthetic)", "afterglow-savers", "MIT", ["LICENSE-MIT"],
				"https://example.invalid/afterglow-savers",
				["reactos/system32/*.scr"],
			),
			component(
				"sunset-tools", "Sunset tools", "remix", "MIT", ["LICENSE-MIT"],
				"included in the remix folder", ["files/Sunset/**"],
			),
		],
		"files": [
			{"path": "reactos/Web/Wallpaper/Dusk.bmp", "component": "afterglow-themes"},
			{"path": "reactos/Web/Wallpaper/Ember.bmp", "component": "afterglow-themes"},
			{"path": "reactos/Resources/Themes/Afterglow/dusk.theme", "component": "afterglow-themes"},
			{"path": "reactos/system32/AGLOGON.SCR", "component": "afterglow-savers"},
		],
		"undeclared": [],
	}
	disc_paths = [
		"README-AFTERGLOW.txt", "AFTERGLOW-CHANGES.txt", "autorun.inf", "i386/txtsetup.sif", "i386/reactos.cab",
		"loader/setupldr.sys", "LICENSES/COPYING", "LICENSES/LICENSE-MIT", "LICENSES/LICENSE-APACHE",
		"reactos/Web/Wallpaper/Dusk.bmp", "reactos/Web/Wallpaper/Ember.bmp",
		"reactos/Resources/Themes/Afterglow/dusk.theme", "reactos/system32/AGLOGON.SCR",
		"reactos/system32/ntoskrnl.exe",
	]
	disc_tree = {"schema": 1, "files": []}
	for path in sorted(disc_paths):
		content = disc.get(path) or {
			"LICENSES/COPYING": COPYING.encode(),
			"LICENSES/LICENSE-MIT": MIT.encode(),
			"LICENSES/LICENSE-APACHE": APACHE.encode(),
		}.get(path) or f"A stand-in for {path}.\n".encode()
		disc_tree["files"].append({"path": path, "size": len(content), "sha256": sha(content)})
	cab_tree = {
		"schema": 1,
		"cabinet": "i386/reactos.cab",
		"sha256": sha(b"cabinet"),
		"files": [
			{"name": "explorer.exe", "dir_id": 1, "dir": "", "size": 10, "sha256": sha(b"explorer")},
			{"name": "kernel32.dll", "dir_id": 2, "dir": "system32", "size": 10, "sha256": sha(b"kernel32")},
		],
	}
	facts = {
		"distribution": "public",
		"contact": "sunset@example.invalid",
		"sources_include": ["reactos"],
		"user_components": [
			{
				"id": "sunset-tools",
				"licence": "MIT",
				"source_note": "included in the remix folder",
				"licence_files": ["LICENSE-MIT"],
			}
		],
		"user_files": [{"path": "files/Sunset/NOTES.TXT", "component": "sunset-tools"}],
	}
	package = {
		"inventory.json": inventory,
		"REMIX-README.txt": disc["REMIX-README.txt"],
		"REMIX-CHANGES.txt": disc["REMIX-CHANGES.txt"],
		"README-AFTERGLOW.txt": disc["README-AFTERGLOW.txt"],
		"AFTERGLOW-CHANGES.txt": disc["AFTERGLOW-CHANGES.txt"],
		"SOURCE.txt": b"Source pointers: ReactOS is in source/reactos-synthetic.tar.\nThe Labs' written offer follows.\n",
		"CREDITS.txt": b"Dusk: a wallpaper by the Afterglow project, Apache-2.0.\nEmber: a wallpaper by the Afterglow project, Apache-2.0.\n",
		"INVENTORY.txt": b"A plain rendering of inventory.json.\n",
		"WARNINGS.txt": b"",
		"LICENSES/COPYING": COPYING.encode(),
		"LICENSES/LICENSE-MIT": MIT.encode(),
		"LICENSES/LICENSE-APACHE": APACHE.encode(),
		"source/manifest.json": manifest,
		"source/reactos-synthetic.tar": archive,
	}
	return {
		"facts": facts,
		"disc_tree": disc_tree,
		"cab_tree": cab_tree,
		"notices": {k: v for k, v in disc.items()},
		"package": package,
	}


def encode(value):
	if isinstance(value, (dict, list)):
		return (json.dumps(value, indent="\t", ensure_ascii=True) + "\n").encode()
	return value


def write(name, fixture):
	root = HERE / name
	if root.exists():
		shutil.rmtree(root)
	for relative, value in fixture["package"].items():
		put(root / "package" / relative, encode(value))
	sums = ""
	for path in sorted(p.relative_to(root / "package").as_posix() for p in (root / "package").rglob("*") if p.is_file()):
		sums += f"{sha((root / 'package' / path).read_bytes())}  {path}\n"
	put(root / "package" / "SHA256SUMS", sums.encode())
	for relative, value in fixture["notices"].items():
		put(root / "disc-notices" / relative, encode(value))
	put(root / "facts.json", encode(fixture["facts"]))
	put(root / "disc-tree.json", encode(fixture["disc_tree"]))
	put(root / "cab-tree.json", encode(fixture["cab_tree"]))


def put(path, data):
	path.parent.mkdir(parents=True, exist_ok=True)
	path.write_bytes(data)


def user(fixture):
	return next(c for c in fixture["package"]["inventory.json"]["components"] if c["id"] == "sunset-tools")


def variant(name, change):
	fixture = copy.deepcopy(base())
	change(fixture)
	write(name, fixture)


def lic_text(f):
	del f["package"]["LICENSES/COPYING"]
	del f["notices"]["LICENSES/COPYING"]


def lic_unknown(f):
	f["disc_tree"]["files"].append({"path": "mystery/odd.bin", "size": 1, "sha256": sha(b"x")})


def lic_credit(f):
	f["package"]["CREDITS.txt"] = b"Dusk: a wallpaper by the Afterglow project, Apache-2.0.\n"


def lic_source(f):
	del f["package"]["SOURCE.txt"]


def lic_packaged(f):
	del f["package"]["source/reactos-synthetic.tar"]


def lic_match(f):
	f["notices"]["README-AFTERGLOW.txt"] = b"The disc says something else.\n"


def lic_unofficial(f):
	text = b"This is a remix of Afterglow for ReactOS, made with care.\nIt is not legal advice.\n"
	f["package"]["REMIX-README.txt"] = text
	f["notices"]["REMIX-README.txt"] = text


def warn_undeclared(f):
	f["facts"]["user_files"].append({"path": "files/Sunset/EXTRA.DAT"})


def warn_no_source(f):
	f["facts"]["user_components"][0].update(licence="GPL-3.0", source_note=None)
	user(f).update(licence="GPL-3.0", source=None)


def warn_contact(f):
	f["facts"]["contact"] = None


def warn_noncommercial(f):
	f["facts"]["distribution"] = "commercial"
	f["facts"]["user_components"][0].update(licence="CC-BY-NC-4.0")
	user(f).update(licence="CC-BY-NC-4.0")


def warn_licence_unknown(f):
	f["facts"]["user_components"][0].update(licence="LicenseRef-Sunset", licence_files=[])
	user(f).update(licence="LicenseRef-Sunset", licence_texts=[])


def warn_microsoft(f):
	f["facts"]["user_files"].append({"path": "files/Sunset/MSVCR120.DLL", "component": "sunset-tools"})


def main():
	write("good", base())
	for name, change in [
		("fail-LIC-TEXT", lic_text),
		("fail-LIC-UNKNOWN", lic_unknown),
		("fail-LIC-CREDIT", lic_credit),
		("fail-LIC-SOURCE", lic_source),
		("fail-LIC-PACKAGED", lic_packaged),
		("fail-LIC-MATCH", lic_match),
		("fail-LIC-UNOFFICIAL", lic_unofficial),
		("warn-WARN-UNDECLARED", warn_undeclared),
		("warn-WARN-NO-SOURCE", warn_no_source),
		("warn-WARN-CONTACT", warn_contact),
		("warn-WARN-NONCOMMERCIAL", warn_noncommercial),
		("warn-WARN-LICENCE-UNKNOWN", warn_licence_unknown),
		("warn-WARN-MICROSOFT", warn_microsoft),
	]:
		variant(name, change)
	return 0


if __name__ == "__main__":
	sys.exit(main())
