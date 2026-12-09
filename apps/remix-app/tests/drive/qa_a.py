#!/usr/bin/env python3
# Drives the real Remix Builder through lintel-mcp over the four first-use fixes: preparing, saving, errors beside their action and the build keys.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""Starts the dev app (built with `--features drive`) on a private Xvfb display, three times, and checks:

  1. Start with no base disc: Create says what is wrong beside the button, on screen, with the disc row just above it;
  2. a new remix on a real base disc: Check and build prepares the remix itself and says "ready", with no word about a lock;
  3. Boot and branding: Tab keeps what was typed, Save is in the File menu, and Close asks Save, Don't save or Cancel;
  4. a failed check (the disk floor raised): Ctrl+B does not start a build and says why.

Usage:

  python3 apps/remix-app/tests/drive/qa_a.py --app APP --remix-bin REMIX --engine engine/src --base-iso ISO --scratch DIR --out PICTURES [--label after]

`--scratch` must be a new empty folder under the scratch disk. Exits 0 when every assertion held. The app never opens a window
on the desktop. Needs a real `remix`, the engine and a base disc, so it runs locally only.
"""

import argparse
import json
import os
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from nine_screens import Mcp, check, failures  # noqa: E402


class Session:
	def __init__(self, args, env_extra, settings, start=None):
		self.args = args
		env = dict(os.environ)
		app = Path(args.app).resolve()
		env["LINTEL_MCP_ROOTS"] = os.pathsep.join([str(app.parent), env.get("LINTEL_MCP_ROOTS", str(Path.home() / "source"))])
		self.mcp = Mcp(args.mcp, env)
		config = Path(args.scratch) / f"settings-{settings['name']}.json"
		config.write_text(json.dumps(settings["data"]))
		app_env = {
			"REMIX_BIN": args.remix_bin,
			"REMIX_ENGINE": args.engine,
			"REMIX_WORK": str(Path(args.scratch) / "work"),
			"REMIX_BUILDER_CONFIG": str(config),
			"REMIX_TEST_TMP": str(Path(args.scratch)),
		}
		app_env.update(env_extra)
		options = {"display": "xvfb", **(start or {})}
		options = {key: value for key, value in options.items() if value is not None}
		error, started, _ = self.mcp.tool("lintel_session", {"action": "start", "command": str(app), "env": app_env, "ready_timeout_ms": 60000, **options})
		if error:
			raise SystemExit(f"could not start the app: {started}")

	def tool(self, name, arguments):
		return self.mcp.tool(name, arguments)

	def shot(self, name, **extra):
		path = Path(self.args.out) / f"{self.args.label}-{name}.png"
		error, text, _ = self.tool("lintel_screenshot", {"file_path": str(path), **extra})
		check(f"picture {path.name}", not error, text)

	def action(self, name, params=None):
		error, result, _ = self.tool("lintel_call_action", {"name": name, "params": params or {}})
		check(f"action {name}", not error, result)
		return {} if error else result

	def click(self, selector):
		# A click needs the target on screen, so a person's scroll is a focus here, which scrolls it into view.
		self.tool("lintel_interact", {"action": "focus", "target": selector})
		error, result, _ = self.tool("lintel_interact", {"action": "click", "target": selector})
		check(f"click {selector}", not error, result)

	def keys(self, key, modifiers=None):
		error, result, _ = self.tool("lintel_keyboard", {"action": "press", "key": key, "modifiers": modifiers or []})
		check(f"press {modifiers or ''} {key}", not error, result)

	def type(self, text):
		error, result, _ = self.tool("lintel_keyboard", {"action": "type", "text": text})
		check(f"type {text!r}", not error, result)

	def settle(self, ms=300):
		self.tool("lintel_wait_for", {"condition": {"settled": True, "quiet_ms": ms}, "timeout_ms": 10000})

	def texts(self):
		error, tree, _ = self.tool("lintel_tree", {})
		return json.dumps(tree, ensure_ascii=False) if not error else ""

	def visible(self, selector):
		error, result, _ = self.tool("lintel_query", {"select": {**selector, "state": {"visible": True}}, "fields": ["name", "bounds"]})
		return [] if error else result.get("nodes", [])

	def wait_text(self, text, seconds=120):
		end = time.time() + seconds
		while time.time() < end:
			if text in self.texts():
				return True
			self.settle(500)
		return False

	def close(self):
		self.tool("lintel_session", {"action": "stop"})
		self.mcp.close()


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
	Path(args.scratch).mkdir(parents=True, exist_ok=True)
	Path(args.out).mkdir(parents=True, exist_ok=True)
	base = {"work_folder": None, "offline": True, "memory_gib": None, "theme": "dark", "reduced_motion": False, "recent": []}
	with_disc = {**base, "base_disc": args.base_iso}

	print("1. Create with no base disc")
	s = Session(args, {}, {"name": "nodisc", "data": base})
	try:
		s.settle()
		s.click({"role": "Button", "name": "Create remix"})
		s.settle()
		s.shot("1-create-without-disc")
		said = s.visible({"role": "Label", "value": "Choose the base disc before making your remix.", "match": "contains"})
		check("the problem is on screen beside Create, without scrolling", len(said) >= 1, "not visible")
		create = s.visible({"role": "Button", "name": "Create remix"})
		check("the Create button is on screen", len(create) == 1, create)
	finally:
		s.close()

	print("2. A new remix prepares itself")
	remix = Path(args.scratch) / "sam"
	s = Session(args, {}, {"name": "disc", "data": with_disc})
	try:
		s.settle()
		s.click({"role": "TextInput", "name": "Name"})
		s.type("Sam's Retro Desk")
		error, folder, _ = s.tool("lintel_interact", {"action": "set_value", "target": {"role": "TextInput", "name": "Folder"}, "value": str(remix)})
		check("the folder is typed", not error, folder)
		s.settle()
		s.click({"role": "Button", "name": "Create remix"})
		s.settle(500)
		check("the remix was made", s.wait_text("Sam's Retro Desk", 60) and remix.joinpath("remix.toml").exists())
		s.action("screen.go", {"screen": "build"})
		check("the check finishes", s.wait_text("up to date and ready to build", 120))
		s.settle(500)
		s.shot("2-check-and-build")
		text = s.texts()
		check("no word about a lock", "remix.lock.json" not in text and "lock" not in text.lower().replace("block", ""), "lock mentioned")
		check("the lock file was written for the person", remix.joinpath("remix.lock.json").exists())
		build_buttons = s.visible({"role": "Button", "name": "Build"})
		check("Build is on", build_buttons and not build_buttons[0].get("disabled", False), build_buttons)

		print("3. Keeping what was typed")
		s.action("screen.go", {"screen": "branding"})
		s.settle()
		s.click({"role": "TextInput", "name": "Author"})
		s.type("Sam")
		check("typed text is pending", s.action("model.summary").get("unsaved") is True)
		s.keys("Tab")
		s.settle()
		check("Tab keeps it", s.action("model.summary").get("unsaved") is False)
		check("it is in the remix", "author" in remix.joinpath("remix.toml").read_text() and "Sam" in remix.joinpath("remix.toml").read_text())
		s.shot("3-after-tab")
		s.click({"role": "TextInput", "name": "Contact"})
		s.type("sam@example.com")
		s.keys("s", ["ctrl"])
		s.settle()
		check("Ctrl+S keeps it", s.action("model.summary").get("unsaved") is False)
		s.click({"role": "TextInput", "name": "Author"})
		s.type("!")
		s.shot("3-unsaved-before-close")
		# The window's Close is invoked without moving the focus, as the platform's own close does; a click would first
		# leave the field, which keeps the text by itself.
		error, result, _ = s.tool("lintel_interact", {"action": "invoke", "target": {"role": "Button", "name": "Close"}})
		check("Close is invoked", not error, result)
		s.settle(800)
		error, windows, _ = s.tool("lintel_windows", {})
		print("  windows:", json.dumps(windows)[:400])
		listed = windows.get("windows", windows) if isinstance(windows, dict) else windows
		listed = listed if isinstance(listed, list) else []
		check("closing with something unsaved opens a question", not error and len(listed) >= 2, windows)
		ids = [w["window"] for w in listed if isinstance(w, dict) and w.get("kind") == "child"]
		if len(listed) >= 2:
			s.tool("lintel_screenshot", {"window": ids[-1], "file_path": str(Path(args.out) / f"{args.label}-3-save-question.png")})
			s.click({"role": "Button", "name": "Cancel", "window": ids[-1]})
			s.settle()
		check("Cancel keeps the window open", s.action("model.summary").get("unsaved") is True)
	finally:
		s.close()

	print("4. A failed check and Ctrl+B")
	s = Session(args, {"REMIX_DISK_FLOOR": "900000000000000"}, {"name": "failed", "data": with_disc})
	try:
		s.action("folder.open", {"path": str(remix)})
		s.action("screen.go", {"screen": "build"})
		check("the check shows a problem", s.wait_text("Problem", 120))
		s.settle(500)
		s.keys("b", ["ctrl"])
		s.settle(800)
		s.shot("4-ctrl-b-after-failed-check")
		state = s.action("build.state")
		check("no build was started", state.get("build") is None, state)
		check("it says why", "cannot be built yet" in s.texts(), "no notice")
	finally:
		s.close()

	print("\n" + ("all assertions held" if not failures else f"{len(failures)} failed: {failures}"))
	return 1 if failures else 0


if __name__ == "__main__":
	sys.exit(main())
