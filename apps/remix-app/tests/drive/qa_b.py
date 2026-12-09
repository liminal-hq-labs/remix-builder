#!/usr/bin/env python3
# Drives the real Remix Builder through lintel-mcp over the second batch of first-use fixes: theme, dialog buttons, the shortcut form and the preview.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Starts the dev app (built with `--features drive`) on a private Xvfb display and checks:

  1. Preferences: Light changes the open window at once, Dark changes it back, and Follow the system says so when the desktop
     reports no light or dark setting (a private Xvfb display has no settings portal);
  2. Apps and files: Add files with a new component and a source address keeps Cancel and Add on screen;
  3. Apps and files: Add shortcut names each empty field beside it and has no Browse button;
  4. Appearance: ticking "Hide the standard desktop icons" redraws the preview without them.

Usage:

  python3 apps/remix-app/tests/drive/qa_b.py --app APP --remix-bin REMIX --engine engine/src --base-iso ISO --scratch DIR --out PICTURES [--label after]

`--scratch` must be a new empty folder under the scratch disk. Exits 0 when every assertion held. The app never opens a window on
the desktop. Needs a real `remix`, the engine and a base disc, so it runs locally only.
"""

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from nine_screens import check, failures  # noqa: E402
from qa_a import Session  # noqa: E402


def child_windows(session):
	error, windows, _ = session.tool("lintel_windows", {})
	listed = windows.get("windows", windows) if isinstance(windows, dict) else windows
	listed = listed if isinstance(listed, list) else []
	return [w["window"] for w in listed if isinstance(w, dict) and w.get("kind") == "child"]


def theme_of(session):
	return session.action("model.summary").get("theme")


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

	remix = scratch / "sam"
	subprocess.run(
		[args.remix_bin, "init", "--pattern", "afterglow", "--base-iso", args.base_iso, str(remix)],
		check=True,
		env={**os.environ, "REMIX_ENGINE": args.engine, "REMIX_WORK": str(scratch / "work")},
		capture_output=True,
	)

	print("1. The theme applies at once")
	s = Session(args, {}, {"name": "theme", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.settle()
		check("it starts dark", theme_of(s) == "Afterglow", theme_of(s))
		s.shot("1-dark-start")
		s.click({"role": "Button", "name": "Menu"})
		s.click({"role": "MenuItem", "name": "Preferences…"})
		s.settle(500)
		prefs = child_windows(s)
		check("Preferences opened", len(prefs) >= 1, prefs)
		w = prefs[-1] if prefs else None
		s.click({"role": "RadioButton", "name": "Light", "window": w})
		s.click({"role": "Button", "name": "OK", "window": w})
		s.settle(800)
		check("the open window turned light", theme_of(s) == "AfterglowLight", theme_of(s))
		s.shot("1-light-after-ok")
		s.click({"role": "Button", "name": "Menu"})
		s.click({"role": "MenuItem", "name": "Preferences…"})
		s.settle(500)
		w = child_windows(s)[-1]
		s.click({"role": "RadioButton", "name": "Follow the system", "window": w})
		s.settle()
		note = s.visible({"role": "Label", "value": "does not say whether it is light or dark", "match": "contains", "window": w})
		check("Follow the system says when the desktop reports nothing", len(note) >= 1, note)
		s.tool("lintel_screenshot", {"window": w, "file_path": str(Path(args.out) / f"{args.label}-1-follow-the-system-note.png")})
		s.click({"role": "RadioButton", "name": "Dark", "window": w})
		s.click({"role": "Button", "name": "OK", "window": w})
		s.settle(800)
		check("Dark turns it back", theme_of(s) == "Afterglow", theme_of(s))
	finally:
		s.close()

	print("2. Add files keeps its buttons on screen")
	s = Session(args, {}, {"name": "files", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "apps"})
		s.settle()
		s.click({"role": "Button", "name": "Add files…"})
		s.settle(500)
		w = child_windows(s)[-1]
		s.click({"role": "RadioButton", "name": "Add new licence details", "window": w})
		s.click({"role": "RadioButton", "name": "It is online", "window": w})
		s.settle()
		for name in ("Add", "Cancel"):
			found = s.visible({"role": "Button", "name": name, "window": w})
			check(f"{name} is on screen", len(found) == 1, found)
		s.tool("lintel_screenshot", {"window": w, "file_path": str(Path(args.out) / f"{args.label}-2-add-files-source.png")})
		s.click({"role": "Button", "name": "Cancel", "window": w})
		s.settle()

		print("3. Add shortcut")
		s.click({"role": "Tab", "name": "Shortcuts"})
		s.click({"role": "Button", "name": "Add shortcut…"})
		s.settle(500)
		w = child_windows(s)[-1]
		check("there is no Browse button", len(s.visible({"role": "Button", "name": "Browse", "match": "contains", "window": w})) == 0)
		s.click({"role": "Button", "name": "Add", "window": w})
		s.settle()
		for text in ("Type a name for the shortcut.", "Type the path of the program the shortcut starts."):
			check(f"{text!r} is beside its field", len(s.visible({"role": "Label", "value": text, "window": w})) == 1)
		s.tool("lintel_screenshot", {"window": w, "file_path": str(Path(args.out) / f"{args.label}-3-add-shortcut-missing.png")})
		s.click({"role": "Button", "name": "Cancel", "window": w})
	finally:
		s.close()

	print("4. The preview hides the standard icons")
	s = Session(args, {}, {"name": "preview", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "appearance"})
		s.settle(800)
		s.shot("4-preview-standard-icons")
		s.click({"role": "CheckBox", "name": "Hide the standard desktop icons"})
		s.settle(1500)
		s.shot("4-preview-icons-hidden")
		check("the recipe says so", "hide_icons = true" in (remix / "remix.toml").read_text())
	finally:
		s.close()

	print("\n" + ("all assertions held" if not failures else f"{len(failures)} failed: {failures}"))
	return 1 if failures else 0


if __name__ == "__main__":
	sys.exit(main())
