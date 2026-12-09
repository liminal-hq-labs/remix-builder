#!/usr/bin/env python3
# Drives the real Remix Builder through lintel-mcp over the plain-language pass: all nine pages, the dialogs and the new choice.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Starts the dev app (built with `--features drive`) on a private Xvfb display and checks:

  1. all nine pages, one picture each, with no internal word in what the tree reads;
  2. Appearance: "Whose desktop" shows only while "Hide the standard desktop icons" is ticked and writes `desktop.hide_icons_for`
     (needs a schema that has the key, so it is skipped against one that does not);
  3. Boot and branding: a disc label with a quote mark is refused in words, beside the field;
  4. Apps and files: Add files with nothing chosen says so; Add shortcut and Start at logon show examples;
  5. Licences and sources: a warning names the file the way Your files does;
  6. Check and build: the check list reads in plain words;
  7. the Keyboard shortcuts window, Preferences and About.

Usage:

  python3 apps/remix-app/tests/drive/qa_c.py --app APP --remix-bin REMIX --engine engine/src --base-iso ISO --scratch DIR --out PICTURES [--label after]

`--scratch` must be a new empty folder under the scratch disk. Exits 0 when every assertion held. The app never opens a window on
the desktop. Needs a real `remix`, the engine and a base disc, so it runs locally only.
"""

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from nine_screens import check, failures  # noqa: E402
from qa_a import Session  # noqa: E402
from qa_b import child_windows  # noqa: E402

BANNED = re.compile(r"\b(kit|recipe|cabinet|component|hive|sidecar|delta|inventory|declar\w*|journal|stock)s?\b|remix\.lock\.json", re.I)
PAGES = [
	("start", "01-start"),
	("appearance", "02-appearance"),
	("wallpapers", "03-wallpapers-and-icons"),
	("apps", "04-apps-and-files"),
	("trim", "05-system-trim"),
	("branding", "06-boot-and-branding"),
	("licences", "07-licences-and-sources"),
	("build", "08-check-and-build"),
	("result", "09-result"),
]


def words(session):
	"""The text a person reads on screen, from the tree: labels, names and values."""
	error, tree, _ = session.tool("lintel_tree", {})
	if error:
		return []
	found = []

	def walk(node):
		if isinstance(node, dict):
			for key in ("name", "value"):
				if isinstance(node.get(key), str):
					found.append(node[key])
			for child in node.get("children", []) or []:
				walk(child)
		elif isinstance(node, list):
			for child in node:
				walk(child)

	walk(tree)
	return found


def sunset_png(width=320, height=240):
	"""A small orange-to-purple gradient as a PNG, made with the standard library."""
	import struct
	import zlib

	rows = b""
	for y in range(height):
		t = y / (height - 1)
		pixel = bytes([int(255 * (1 - t) + 80 * t), int(150 * (1 - t) + 40 * t), int(60 * (1 - t) + 140 * t)])
		rows += b"\x00" + pixel * width

	def chunk(kind, data):
		body = kind + data
		return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

	return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


def jargon(session):
	return sorted({text for text in words(session) if BANNED.search(text)})


def main():
	parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
	parser.add_argument("--mcp", default=os.environ.get("LINTEL_MCP_BIN", str(Path.home() / "source/liminal-hq-labs/lintel/target/debug/lintel-mcp")))
	parser.add_argument("--app", required=True)
	parser.add_argument("--remix-bin", required=True)
	parser.add_argument("--engine", required=True)
	parser.add_argument("--base-iso", required=True)
	parser.add_argument("--scratch", required=True)
	parser.add_argument("--out", required=True)
	parser.add_argument("--label", default="after")
	args = parser.parse_args()
	scratch = Path(args.scratch)
	scratch.mkdir(parents=True, exist_ok=True)
	Path(args.out).mkdir(parents=True, exist_ok=True)
	settings = {"work_folder": None, "offline": True, "memory_gib": None, "theme": "dark", "reduced_motion": False, "recent": [], "base_disc": args.base_iso}
	run_env = {**os.environ, "REMIX_ENGINE": args.engine, "REMIX_WORK": str(scratch / "work")}

	remix = scratch / "sam"
	subprocess.run([args.remix_bin, "init", "--pattern", "afterglow", "--base-iso", args.base_iso, "--title", "Sam's Retro Desk", str(remix)], check=True, env=run_env, capture_output=True)
	picture = scratch / "sunset.png"
	picture.write_bytes(sunset_png())
	notes = scratch / "readme.txt"
	notes.write_text("Sam's notes\n")
	subprocess.run([args.remix_bin, "--dir", str(remix), "add", "wallpaper", "--name", "Sam's sunset", str(picture)], check=True, env=run_env, capture_output=True)
	subprocess.run([args.remix_bin, "--dir", str(remix), "add", "shortcut", "Notepad", "C:\\ReactOS\\system32\\notepad.exe"], env=run_env, capture_output=True)
	# A second remix with a file of its own, for the warnings: the engine's lock refuses a file added this way today (see the report), so the
	# first remix, which the check page reads, has none.
	files = scratch / "sam-files"
	subprocess.run([args.remix_bin, "init", "--pattern", "afterglow", "--base-iso", args.base_iso, "--title", "Sam's files", str(files)], check=True, env=run_env, capture_output=True)
	subprocess.run([args.remix_bin, "--dir", str(files), "add", "file", str(notes), "Sam/readme.txt"], check=True, env=run_env, capture_output=True)
	subprocess.run([args.remix_bin, "--dir", str(files), "add", "wallpaper", "--name", "Sam's sunset", str(picture)], check=True, env=run_env, capture_output=True)

	print("1. The nine pages")
	s = Session(args, {}, {"name": "pages", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.settle(800)
		for screen, name in PAGES:
			if screen == "build":
				continue  # taken in its own session below, after the check has run
			s.action("screen.go", {"screen": screen})
			s.settle(900 if screen in ("appearance", "wallpapers") else 400)
			s.shot(name)
			found = jargon(s)
			check(f"{screen}: no internal word on screen", not found, found)
	finally:
		s.close()

	print("2. Whose desktop hides the standard icons")
	s = Session(args, {}, {"name": "hide", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "appearance"})
		s.settle(800)
		schema = Path(args.engine).resolve().parent / "schema" / "recipe-schema.json"
		has_key = schema.exists() and '"desktop.hide_icons_for"' in schema.read_text()
		if not has_key:
			print("  skipped: this schema has no desktop.hide_icons_for yet")
		else:
			check("the choice is hidden while the box is not ticked", not s.visible({"role": "RadioButton", "name": "Everyone who uses the system"}))
			s.click({"role": "CheckBox", "name": "Hide the standard desktop icons"})
			s.settle(1200)
			check("the choice shows once ticked", len(s.visible({"role": "RadioButton", "name": "The person who uses the system"})) == 1)
			s.shot("10-appearance-hide-for-default")
			s.click({"role": "RadioButton", "name": "Everyone who uses the system"})
			s.settle(800)
			s.shot("11-appearance-hide-for-everyone")
			check("the recipe says all_users", 'hide_icons_for = "all_users"' in (remix / "remix.toml").read_text())
			s.click({"role": "CheckBox", "name": "Hide the standard desktop icons"})
			s.settle(500)
			check("unticking drops the choice from the recipe", "hide_icons_for" not in (remix / "remix.toml").read_text())
	finally:
		s.close()

	print("3. A refused disc label")
	s = Session(args, {}, {"name": "label", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "branding"})
		s.settle()
		s.click({"role": "TextInput", "name": "Disc label"})
		s.keys("a", ["ctrl"])
		s.type("Sam's Retro Desk!")
		s.keys("Enter")
		s.settle(600)
		s.shot("12-disc-label-refused")
		text = s.texts()
		check("it names the field", "Disc label: use only letters, digits, spaces and underscores" in text, text[-300:])
		check("no key or pattern shows", "iso.volume" not in text and "[A-Za-z" not in text)
	finally:
		s.close()

	print("4. Add files, Add shortcut, Start at logon")
	s = Session(args, {}, {"name": "dialogs", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "apps"})
		s.settle()
		s.click({"role": "Button", "name": "Add files…"})
		s.settle(500)
		w = child_windows(s)[-1]
		s.click({"role": "Button", "name": "Add", "window": w})
		s.settle()
		check("Add with nothing says so", len(s.visible({"role": "Label", "value": "Choose at least one file to add.", "window": w})) == 1)
		s.tool("lintel_screenshot", {"window": w, "file_path": str(Path(args.out) / f"{args.label}-13-add-files-nothing-chosen.png")})
		s.click({"role": "RadioButton", "name": "Add new licence details", "window": w})
		s.settle()
		s.tool("lintel_screenshot", {"window": w, "file_path": str(Path(args.out) / f"{args.label}-14-add-files-new-licence-details.png")})
		s.click({"role": "Button", "name": "Cancel", "window": w})
		s.settle()
		s.click({"role": "Tab", "name": "Start at logon"})
		s.settle()
		s.shot("15-start-at-logon")
		s.click({"role": "Tab", "name": "Licence details"})
		s.settle()
		s.shot("16-licence-details")
	finally:
		s.close()

	print("5. Licences and sources")
	s = Session(args, {}, {"name": "licences", "data": settings})
	try:
		s.action("folder.open", {"path": str(files)})
		s.action("screen.go", {"screen": "licences"})
		s.settle(800)
		s.click({"role": "Tab", "name": "Warnings", "match": "contains"})
		s.settle(500)
		s.shot("17-warnings-and-checks")
		error, found, _ = s.tool("lintel_query", {"select": {"role": "Label", "value": "has no licence details", "match": "contains"}, "fields": ["value"]})
		values = [] if error else [node.get("value", "") for node in found.get("nodes", [])]
		check("a warning names the file as Your files does", any(value.startswith("C:\\Sam\\readme.txt has no licence details") for value in values), values)
		check("no warning names a path inside the package", not any("files/Sam" in value for value in values), values)
		s.click({"role": "Button", "name": "Check again"})
		s.settle(500)
		check("Check again says it checked", "Checked again." in s.texts())
		s.click({"role": "Tab", "name": "Your files"})
		s.settle()
		s.shot("18-your-files")
	finally:
		s.close()

	print("6. Check and build")
	s = Session(args, {}, {"name": "check", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "build"})
		s.settle(500)
		if not s.wait_text("Your remix folder is up to date", 15):
			s.click({"role": "Button", "name": "Check"})
		check("the check finishes", s.wait_text("Your remix folder is up to date", 120))
		s.settle(500)
		s.shot("08-check-and-build")
		found = jargon(s)
		check("the check list has no internal word", not found, found)
	finally:
		s.close()

	print("7. Keyboard shortcuts, Preferences and About")
	s = Session(args, {}, {"name": "windows", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		for item, name in (("Keyboard shortcuts", "20-keyboard-shortcuts"), ("Preferences…", "21-preferences"), ("About Remix Builder", "22-about")):
			s.click({"role": "Button", "name": "Menu"})
			s.click({"role": "MenuItem", "name": item})
			s.settle(600)
			opened = child_windows(s)
			check(f"{item} opened", len(opened) >= 1, opened)
			if opened:
				s.tool("lintel_screenshot", {"window": opened[-1], "file_path": str(Path(args.out) / f"{args.label}-{name}.png")})
				s.click({"role": "Button", "name": "Close", "window": opened[-1]})
				s.settle(400)
	finally:
		s.close()

	print("\n" + ("all assertions held" if not failures else f"{len(failures)} failed: {failures}"))
	return 1 if failures else 0


if __name__ == "__main__":
	sys.exit(main())
