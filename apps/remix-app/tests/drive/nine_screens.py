#!/usr/bin/env python3
# Drives the real Remix Builder through lintel-mcp: the nine screens, a picture of each, and layout assertions.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

"""An agent's recipe as a script: speaks MCP to `lintel-mcp` over its pipes (standard library only), starts the dev app (built with
`--features drive`) headless or on a private Xvfb display, opens a remix, and then

  1. asserts the Start page's cards are equal in height and width, aligned and not overlapping;
  2. clicks through the nine sidebar entries with one batch, asserting a heading on each and one picture each;
  3. reads the model back through the app's actions, sets a scheme through the model and screenshots Appearance.

Usage (docs/drive.md has the setup):

  python3 apps/remix-app/tests/drive/nine_screens.py --remix /tmp/remix-drive-demo --out DIR [--display xvfb|headless]

Exits 0 when every assertion held and 1 otherwise. Pictures go under `--out`; the app never opens a window on the desktop.
"""

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]


class Mcp:
	"""A minimal MCP client: one JSON line per message."""

	def __init__(self, command, env):
		self.process = subprocess.Popen([command], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env, text=True)
		self.next = 0
		reply = self.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "nine-screens", "version": "0"}})
		assert reply["result"]["serverInfo"]["name"] == "lintel-mcp", reply

	def request(self, method, params):
		self.next += 1
		self.process.stdin.write(json.dumps({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}) + "\n")
		self.process.stdin.flush()
		return json.loads(self.process.stdout.readline())

	def tool(self, name, arguments):
		"""Calls a tool; returns (is_error, parsed text, number of images)."""
		result = self.request("tools/call", {"name": name, "arguments": arguments})["result"]
		text = next((block["text"] for block in result["content"] if block["type"] == "text"), "")
		images = sum(1 for block in result["content"] if block["type"] == "image")
		try:
			return result["isError"], json.loads(text), images
		except ValueError:
			return result["isError"], text, images

	def close(self):
		self.process.stdin.close()
		self.process.wait(timeout=30)


failures = []


def check(label, condition, detail=""):
	print(("  ok    " if condition else "  FAIL  ") + label + ("" if condition else f"  {detail}"))
	if not condition:
		failures.append(label)


def main():
	parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
	parser.add_argument("--mcp", default=os.environ.get("LINTEL_MCP_BIN", str(Path.home() / "source/liminal-hq-labs/lintel/target/debug/lintel-mcp")))
	parser.add_argument("--app", default=str(ROOT / "target/debug/remix-builder"), help="the app built with --features drive")
	parser.add_argument("--remix", help="a remix folder under REMIX_WORK or the temporary folder; none leaves the app with no remix open")
	parser.add_argument("--out", required=True, help="where the pictures go (under ~/source, the temporary folder or ~/Documents/Liminal HQ)")
	parser.add_argument("--display", choices=["headless", "xvfb"], default="headless")
	parser.add_argument("--work", help="REMIX_WORK for the app")
	args = parser.parse_args()

	env = dict(os.environ)
	app = Path(args.app).resolve()
	env["LINTEL_MCP_ROOTS"] = os.pathsep.join([str(app.parent), env.get("LINTEL_MCP_ROOTS", str(Path.home() / "source"))])
	mcp = Mcp(args.mcp, env)
	out = Path(args.out).resolve()

	app_env = {"REMIX_WORK": args.work} if args.work else {}
	error, started, _ = mcp.tool("lintel_session", {"action": "start", "command": str(app), "display": args.display, "env": app_env, "ready_timeout_ms": 60000})
	if error:
		print("could not start the app:", started)
		return 1
	try:
		print(f"started on {started['display']}: {started['hello']['title']} (pid {started['hello']['pid']})")
		run(mcp, args, out)
	finally:
		mcp.tool("lintel_session", {"action": "stop"})
		mcp.close()
	print("\n" + ("all assertions held" if not failures else f"{len(failures)} failed: {failures}"))
	return 1 if failures else 0


def run(mcp, args, out):
	def action(name, params=None):
		error, result, _ = mcp.tool("lintel_call_action", {"name": name, "params": params or {}})
		check(f"action {name} {json.dumps(params or {})}", not error, result)
		return result

	if args.remix:
		action("folder.open", {"path": args.remix})
	action("screen.go", {"screen": "start"})
	summary = action("model.summary")
	print(f"  summary: screen={summary.get('screen')} folder={summary.get('folder')} scheme={summary.get('scheme')}")

	print("\nThe Start page's cards")
	error, cards, _ = mcp.tool("lintel_query", {
		"select": {"role": "Group", "within": {"role": "ScrollView", "name": "Start"}, "state": {"visible": True}},
		"sort": "reading", "fields": ["path", "bounds"],
		"expect": [{"count": {"min": 4}}, {"equal": "height"}, {"equal": "width"}, {"aligned": "top", "per_row": True}, {"no_overlap": True}]})
	check("the cards are equal in height and width, aligned and not overlapping", not error and cards["ok"], cards)
	if not error:
		heights = sorted({round(node["bounds"]["h"], 2) for node in cards["nodes"]})
		print(f"  {cards['count']} cards, heights {heights}")
		check("one height across all of them", len(heights) == 1, heights)

	print("\nThe nine screens")
	pages = {"select": {"role": "ListItem", "within": {"role": "List", "name": "Screens"}}, "sort": "tree", "limit": 9}
	sidebar = {"select": {"role": "ListItem", "within": {"landmark": "sidebar"}},
		"expect": [{"count": {"eq": 9}}, {"named": True}, {"no_overlap": True}, {"equal": "height"}, {"all": {"visible": True}}]}
	error, batch, _ = mcp.tool("lintel_batch", {"shots": "named", "shots_dir": str(out), "timeout_ms": 120000, "steps": [
		{"for_each": {"query": pages, "as": "page", "do": [
			{"act": {"action": "click", "target": "$page"}},
			{"wait_for": {"condition": {"settled": True, "quiet_ms": 150}, "timeout_ms": 5000}},
			{"assert": {"query": {"select": {"role": "Heading", "within": {"landmark": "content"}}, "expect": [{"count": {"min": 1}}]}}},
			{"assert": {"query": sidebar}},
			{"screenshot": {"name": "page-{index}-{name}"}}]}}]})
	check("the batch over nine screens held", not error and batch["ok"], batch if error or not batch["ok"] else "")
	if not error:
		shots = batch["shots"]
		check("one picture per screen", len(shots) == 9, len(shots))
		for shot in shots:
			print(f"  {shot['name']}  {shot['width']}x{shot['height']}  {shot.get('path', '')}")

	print("\nThe model, through the app's actions")
	if args.remix:
		action("scheme.set", {"scheme": "ember"})
		check("the scheme is ember in the model", action("model.summary").get("scheme") == "ember")
		action("screen.go", {"screen": "appearance"})
		error, text, _ = mcp.tool("lintel_screenshot", {"file_path": str(out / "appearance-ember.png")})
		check("a picture of Appearance with the new scheme", not error, text)
		error, refused, _ = mcp.tool("lintel_call_action", {"name": "folder.open", "params": {"path": "/etc"}})
		check("a folder outside the allowed roots is refused", error and "must be an existing folder" in str(refused), refused)
		state = action("build.state")
		check("no build is running", state.get("build") is None and state.get("checking") is False, state)


if __name__ == "__main__":
	sys.exit(main())
