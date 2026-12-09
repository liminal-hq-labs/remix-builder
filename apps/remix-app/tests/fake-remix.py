#!/usr/bin/env python3
# A fake `remix` for the app's tests: replays a recorded `--json` stream, with modes for a hang and a cancel.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""`REMIX_BIN` points at this script. It understands what the app starts: `check`, `lock`, `build [--test-boot]` and
`licences fetch --yes ID…`, each as `--json`.

Environment:
  FAKE_REMIX_STREAM   the JSON lines `build` replays (default: build-ok.jsonl beside this file)
  FAKE_REMIX_FETCH    the lines `licences fetch` replays
  FAKE_REMIX_CHECK    the file `check` prints
  FAKE_REMIX_CHECK_STALE  the file `check` prints until `lock` has run in the folder
  FAKE_REMIX_LOCK     ok | fail: whether `lock` writes its marker or fails
  FAKE_REMIX_MODE     normal | hang | cancel
                      hang   prints the first half of the stream, starts a grandchild in the same group, ignores SIGTERM and waits;
                      cancel prints the first half, waits, and on SIGTERM prints `done` cancelled and exits 130
  FAKE_REMIX_DELAY    seconds between lines (default 0)
  FAKE_REMIX_LOG      a file that gets `pid N`, `grandchild N` and `sigterm` lines
  FAKE_REMIX_OUT      a folder copied to <dir>/out before the stream's `done`
"""
import json
import os
import shutil
import signal
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
args = sys.argv[1:]
mode = os.environ.get("FAKE_REMIX_MODE", "normal")
delay = float(os.environ.get("FAKE_REMIX_DELAY", "0"))
log_path = os.environ.get("FAKE_REMIX_LOG")


def note(text):
	if log_path:
		with open(log_path, "a", encoding="utf-8") as handle:
			handle.write(text + "\n")


def take(flag):
	if flag in args:
		index = args.index(flag)
		value = args[index + 1]
		del args[index : index + 2]
		return value
	return None


folder = take("--dir")
take("--work")
for flag in ("--json", "--offline"):
	while flag in args:
		args.remove(flag)
note(f"pid {os.getpid()} pgid {os.getpgrp()} args {' '.join(args)}")


def emit(line):
	sys.stdout.write(line.rstrip("\n") + "\n")
	sys.stdout.flush()
	if delay:
		time.sleep(delay)


def install_out():
	source = os.environ.get("FAKE_REMIX_OUT")
	if source and folder:
		shutil.copytree(source, Path(folder) / "out", dirs_exist_ok=True)


def replay(path, build):
	lines = Path(path).read_text(encoding="utf-8").splitlines()
	half = len(lines) // 2
	for index, line in enumerate(lines):
		if build and mode in ("hang", "cancel") and index == half:
			wait_for_signal()
		if build and json.loads(line).get("kind") == "done":
			install_out()
		emit(line)


def wait_for_signal():
	if mode == "hang":
		signal.signal(signal.SIGTERM, lambda *_: note("sigterm"))
		child = subprocess.Popen(["sleep", "300"])
		note(f"grandchild {child.pid}")
		while True:
			time.sleep(0.1)
	def on_term(*_):
		note("sigterm")
		emit(json.dumps({"v": 1, "kind": "done", "outcome": "cancelled", "receipt": None}, separators=(",", ":")))
		sys.exit(130)
	signal.signal(signal.SIGTERM, on_term)
	while True:
		time.sleep(0.1)


if args[:1] == ["check"]:
	stale = os.environ.get("FAKE_REMIX_CHECK_STALE")
	if stale and not (Path(folder) / ".fake-locked").exists():
		emit(Path(stale).read_text(encoding="utf-8"))
	else:
		emit(Path(os.environ.get("FAKE_REMIX_CHECK", HERE / "streams" / "check-ok.json")).read_text(encoding="utf-8"))
elif args[:1] == ["lock"]:
	if os.environ.get("FAKE_REMIX_LOCK") == "fail":
		emit(json.dumps({"v": 1, "kind": "error", "code": "engine.failed", "message": "the engine stopped", "detail": None, "subject": None, "args": {"detail": "The engine stopped."}}, separators=(",", ":")))
		sys.exit(1)
	(Path(folder) / ".fake-locked").write_text("locked\n", encoding="utf-8")
	emit(json.dumps({"v": 1, "kind": "result", "command": "lock", "data": {"lock": "remix.lock.json", "sha256": "0" * 64, "changed": True}}, separators=(",", ":")))
elif args[:1] == ["build"]:
	replay(os.environ.get("FAKE_REMIX_STREAM", HERE / "streams" / "build-ok.jsonl"), True)
elif args[:2] == ["licences", "fetch"]:
	replay(os.environ.get("FAKE_REMIX_FETCH", HERE / "streams" / "fetch-ok.jsonl"), False)
else:
	print(json.dumps({"v": 1, "kind": "error", "code": "usage", "message": f"fake remix: {args}"}))
	sys.exit(2)
