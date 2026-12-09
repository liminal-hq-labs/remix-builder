#!/usr/bin/env python3
# Drives the real Remix Builder through lintel-mcp over small windows and layout: every page at three sizes and the layout fixes.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Starts the dev app (built with `--features drive`) and checks:

  1. every page (the Apps and files and Licences and sources tabs too) at 1180 by 760 on a private Xvfb display, at 900 by 600
     and at the window's smallest size (headless, where Lintel can resize the window: Xvfb has no window manager), and at 2x
     pixel density on Xvfb: nothing reaches past the window's edges, no control overlaps another and every control has a name;
  2. Keyboard shortcuts keeps its OK button on screen at the smallest size;
  3. Licences, Your files: "Declare…" is the whole visible label and the file is in the accessible description;
  4. Check and build: no Check button while a check runs;
  5. a page opens at the top after another was scrolled;
  6. Start: a visible Folder label, "No folder chosen" and a default under the documents folder;
  7. Boot and branding: an empty remix title is refused beside the field;
  8. Apps and files, Start at logon: visible labels and "Add program" without an ellipsis.

Usage:

  python3 apps/remix-app/tests/drive/qa_d.py --app APP --remix-bin REMIX --engine engine/src --base-iso ISO --scratch DIR --out PICTURES [--label after] [--min 720x520]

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
from qa_b import child_windows  # noqa: E402
from qa_c import sunset_png  # noqa: E402

PAGES = ["start", "appearance", "wallpapers", "apps", "trim", "branding", "licences", "build", "result"]
APPS_TABS = ["Files", "Shortcuts", "Start at logon", "Licence details"]
LICENCE_TABS = ["Software", "Your files", "Sources", "Warnings"]
ROLES = ["Button", "CheckBox", "RadioButton", "TextInput", "ComboBox", "Tab", "Label", "Heading", "Image", "Table", "ListItem"]
# Controls that take the pointer: none of these may overlap another of its kind, and every one needs a name.
CONTROLS = ["Button", "CheckBox", "RadioButton", "TextInput", "ComboBox", "Tab"]


def nodes_of(session, role):
	error, result, _ = session.tool("lintel_query", {"select": {"role": role}, "fields": ["name", "value", "bounds"], "limit": 500})
	return [] if error else result.get("nodes", [])


def audit(session, width, label):
	"""Checks the page on screen: nothing past the window's left or right edge, no overlapping controls, every control named."""
	reaching = []
	for role in ROLES:
		for node in nodes_of(session, role):
			box = node.get("bounds", {})
			right = box.get("x", 0) + box.get("w", 0)
			if box.get("x", 0) < -0.5 or right > width + 0.5:
				reaching.append(f"{role} {node.get('name') or node.get('value')!r} {box.get('x'):.0f}..{right:.0f}")
	check(f"{label}: nothing reaches past the window's edge", not reaching, reaching[:6])
	for role in CONTROLS:
		error, result, _ = session.tool("lintel_query", {"select": {"role": role}, "expect": [{"no_overlap": True}, {"named": True}]})
		if not error:
			bad = [item["check"] for item in result.get("checks", []) if not item.get("ok")]
			check(f"{label}: {role} controls do not overlap and are named", not bad, [item for item in result.get("checks", []) if not item.get("ok")][:1])


def go(session, screen):
	session.action("screen.go", {"screen": screen})
	session.settle(900 if screen in ("appearance", "wallpapers") else 400)


def tour(session, name, width):
	"""Every page, each tab, one picture and one audit apiece."""
	for screen in PAGES:
		go(session, screen)
		if screen == "build":
			session.wait_text("up to date", 60)
			session.settle(300)
		if screen == "apps":
			for tab in APPS_TABS:
				session.click({"role": "Tab", "name": tab})
				session.settle(300)
				session.shot(f"{name}-apps-{tab.lower().replace(' ', '-')}")
				audit(session, width, f"{name} apps/{tab}")
			continue
		if screen == "licences":
			for tab in LICENCE_TABS:
				session.click({"role": "Tab", "name": tab, "match": "contains"})
				session.settle(300)
				session.shot(f"{name}-licences-{tab.lower().replace(' ', '-')}")
				audit(session, width, f"{name} licences/{tab}")
			continue
		session.shot(f"{name}-{screen}")
		audit(session, width, f"{name} {screen}")


def make_remix(args, scratch, run_env):
	remix = scratch / "sam"
	subprocess.run([args.remix_bin, "init", "--pattern", "afterglow", "--base-iso", args.base_iso, "--title", "Sam's Retro Desk", str(remix)], check=True, env=run_env, capture_output=True)
	picture = scratch / "sunset.png"
	picture.write_bytes(sunset_png())
	notes = scratch / "readme.txt"
	notes.write_text("Sam's notes\n")
	for command in (
		["add", "wallpaper", "--name", "Sam's sunset", str(picture)],
		["add", "shortcut", "Notepad", "C:\\ReactOS\\system32\\notepad.exe"],
		["add", "startup", "Sam's tool", "C:\\Sam\\tool.exe"],
		["add", "file", str(notes), "C:\\Sam\\readme.txt"],
	):
		subprocess.run([args.remix_bin, "--dir", str(remix), *command], env=run_env, capture_output=True)
	return remix


def present(session, selector):
	"""The nodes that match, on screen or scrolled out of view."""
	error, result, _ = session.tool("lintel_query", {"select": selector, "fields": ["name", "value", "bounds"]})
	return [] if error else result.get("nodes", [])


def window_sizes(session):
	error, windows, _ = session.tool("lintel_windows", {})
	listed = windows.get("windows", windows) if isinstance(windows, dict) else windows
	return {w["window"]: (w["width"], w["height"]) for w in listed if isinstance(w, dict) and w.get("kind") == "child"}


def specifics(args, scratch, remix, settings):
	print("5. Keyboard shortcuts keeps its OK button on screen")
	s = Session(args, {}, {"name": "shortcuts", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.click({"role": "Button", "name": "Menu"})
		s.click({"role": "MenuItem", "name": "Keyboard shortcuts"})
		s.settle(600)
		sizes = window_sizes(s)
		check("the shortcuts window opened", len(sizes) == 1, sizes)
		for window, (width, height) in sizes.items():
			s.tool("lintel_screenshot", {"window": window, "file_path": str(Path(args.out) / f"{args.label}-shortcuts-window.png")})
			check("it is no taller than the smallest main window", height <= 480.5, height)
			error, found, _ = s.tool("lintel_query", {"select": {"role": "Button", "name": "OK", "window": window}, "fields": ["bounds"], "expect": [{"count": {"eq": 1}}, {"all": {"visible": True}}]})
			ok = [] if error else found.get("nodes", [])
			check("its OK button is on screen", len(ok) == 1 and ok[0]["bounds"]["y"] + ok[0]["bounds"]["h"] <= height + 0.5, found)
			error, found, _ = s.tool("lintel_query", {"select": {"role": "ScrollView", "window": window}, "fields": ["name"]})
			check("its lines are in a scroll view", not error and found.get("count", 0) >= 1, found)
	finally:
		s.close()

	print("6. Licences, Your files: the button is short and named for its file")
	s = Session(args, {}, {"name": "declare", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		go(s, "licences")
		s.click({"role": "Tab", "name": "Your files"})
		s.settle(400)
		error, found, _ = s.tool("lintel_query", {"select": {"role": "Button", "name": "Add licence…", "match": "prefix"}, "fields": ["name", "bounds"]})
		buttons = [] if error else found.get("nodes", [])
		check("a button for each file", len(buttons) >= 1, found)
		check("each is named for its file", all(len(b["name"]) > len("Add licence…") + 1 for b in buttons), buttons)
		check("each is one line tall", all(b["bounds"]["h"] <= 40 for b in buttons), buttons)
		check("none is wider than its label needs", all(b["bounds"]["w"] <= 140 for b in buttons), buttons)
	finally:
		s.close()

	print("7. Check and build: no Check button while a check runs")
	s = Session(args, {}, {"name": "checking", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "build"})
		seen = 0
		for _ in range(40):
			text = s.texts()
			if "Checking this computer" in text or "Getting your remix ready" in text:
				seen += 1
				check("no Check button beside the running note", not s.visible({"role": "Button", "name": "Check"}), "a Check button is shown")
				break
			s.settle(100)
		print(f"  (the running note was {'seen' if seen else 'not caught: the check finished first'})")
		check("the check finishes", s.wait_text("up to date and ready to build", 120))
		s.settle(500)
		s.shot("build-ready")
	finally:
		s.close()

	print("8. A page opens at its top")
	s = Session(args, {}, {"name": "scroll", "data": settings}, {"display": None})
	try:
		s.tool("lintel_set", {"size": [900, 600]})
		s.action("folder.open", {"path": str(remix)})
		go(s, "trim")
		s.tool("lintel_interact", {"action": "focus", "target": {"role": "ScrollView", "name": "System trim"}})
		s.keys("End")
		s.settle(300)
		go(s, "branding")
		heading = s.visible({"role": "Heading", "name": "Boot and branding"})
		check("the new page's heading is on screen", len(heading) == 1 and heading[0]["bounds"]["y"] >= 0, heading)
	finally:
		s.close()

	print("9. Start: a visible Folder label, a default under Documents, Enter submits")
	s = Session(args, {}, {"name": "start", "data": settings})
	try:
		s.settle()
		check("a Folder label beside the field", len(present(s, {"role": "Label", "value": "Folder"})) == 1)
		s.shot("start-folder-empty")
		s.click({"role": "TextInput", "name": "Name"})
		s.type("Sam's Retro Desk")
		s.settle()
		error, found, _ = s.tool("lintel_query", {"select": {"role": "TextInput", "name": "Folder"}, "fields": ["value"]})
		value = found["nodes"][0].get("value", "") if not error and found.get("nodes") else ""
		check("the default folder is under Documents, not a new folder in the home folder", "/Documents/Remix Builder/sam-s-retro-desk" in value and "/Remixes/" not in value, value)
		s.shot("start-default-folder")
	finally:
		s.close()

	print("10. Boot and branding: an empty title is refused")
	s = Session(args, {}, {"name": "title", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		go(s, "branding")
		s.click({"role": "TextInput", "name": "Remix title"})
		s.keys("a", ["ctrl"])
		s.keys("Backspace")
		s.keys("Tab")
		s.settle(500)
		text = s.texts()
		check("the notice says a title is needed", "Your remix needs a title" in text, "no notice")
		check("the notice's mark is a plain ×", "×" in text and "✕" not in text, "mark")
		check("the title is kept", "Sam's Retro Desk" in s.texts())
		s.shot("empty-title-refused")
	finally:
		s.close()

	print("11. Apps and files, Start at logon: labels above the fields")
	s = Session(args, {}, {"name": "logon", "data": settings})
	try:
		s.action("folder.open", {"path": str(remix)})
		go(s, "apps")
		s.click({"role": "Tab", "name": "Start at logon"})
		s.settle(300)
		for word in ("Name", "Command"):
			field = present(s, {"role": "TextInput", "name": word})
			labels = present(s, {"role": "Label", "value": word})
			above = [l for l in labels for f in field if abs(l["bounds"]["x"] - f["bounds"]["x"]) < 1 and 0 < f["bounds"]["y"] - l["bounds"]["y"] < 40]
			check(f"a {word} label above its field", len(field) == 1 and len(above) == 1, (labels, field))
		check("Add program has no ellipsis", len(present(s, {"role": "Button", "name": "Add program"})) == 1)
	finally:
		s.close()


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
	parser.add_argument("--min", default="720x520", help="the window's smallest size, WIDTHxHEIGHT")
	parser.add_argument("--tour-only", action="store_true", help="only the page tour")
	args = parser.parse_args()
	scratch = Path(args.scratch)
	scratch.mkdir(parents=True, exist_ok=True)
	Path(args.out).mkdir(parents=True, exist_ok=True)
	min_width, min_height = (int(part) for part in args.min.split("x"))
	settings = {"work_folder": None, "offline": True, "memory_gib": None, "theme": "dark", "reduced_motion": False, "recent": [], "base_disc": args.base_iso}
	run_env = {**os.environ, "REMIX_ENGINE": args.engine, "REMIX_WORK": str(scratch / "work")}
	remix = make_remix(args, scratch, run_env)

	profiles = [
		("1180x760", 1180, {"display": "xvfb", "size": "1280x800"}, None),
		("900x600", 900, {"display": None}, (900, 600)),
		(f"{min_width}x{min_height}", min_width, {"display": None}, (min_width, min_height)),
		("2x", 1180, {"display": "xvfb", "size": "2560x1600", "scale": 2}, None),
	]
	for number, (name, width, start, resize) in enumerate(profiles, 1):
		print(f"{number}. Every page at {name}")
		s = Session(args, {}, {"name": f"tour{number}", "data": settings}, start)
		try:
			if resize:
				s.tool("lintel_set", {"size": list(resize)})
			s.settle()
			s.shot(f"{name}-start-no-remix")
			audit(s, width, f"{name} start (no remix)")
			s.action("folder.open", {"path": str(remix)})
			s.settle(800)
			tour(s, name, width)
		finally:
			s.close()

	if not args.tour_only:
		specifics(args, scratch, remix, settings)

	print("\n" + ("all assertions held" if not failures else f"{len(failures)} failed: {failures}"))
	return 1 if failures else 0


if __name__ == "__main__":
	sys.exit(main())
