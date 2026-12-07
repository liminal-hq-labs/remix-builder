# Runs the fake engine's command line.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time
import tomllib
from pathlib import Path

SCHEMA = Path(__file__).resolve().parents[5] / "engine" / "schema" / "recipe-schema.json"


def canonical(document) -> str:
	return json.dumps(document, indent=2, sort_keys=True) + "\n"


def take(args: list[str], flag: str) -> str | None:
	"""Remove `flag VALUE` from `args` and return VALUE."""
	if flag in args:
		index = args.index(flag)
		value = args[index + 1]
		del args[index : index + 2]
		return value
	return None


def fail(command: str, message: str, code: str | None = None) -> int:
	suffix = f" [{code}]" if code else ""
	print(f"remix-engine {command}: {message}{suffix}", file=sys.stderr)
	return 1


def resolved(folder: Path) -> dict:
	return tomllib.loads((folder / "remix.toml").read_text(encoding="utf-8"))


BUILD_COMMANDS = ("remix-iso", "remix-verify", "remix-image")

ISO_STAGES = [("folder", "Read the remix folder"), ("base", "Check the base disc"), ("extract", "Read the disc"), ("cabinet", "Write the remix cabinet"), ("live", "Prepare the live files"), ("iso", "Write the disc"), ("licences", "Write the licence texts")]
VERIFY_STAGES = [("boot_install", "Install in the test machine"), ("boot_logon", "Wait for the first logon")]
IMAGE_STAGES = [("image_install", "Install for the image"), ("image_logon", "First logon for the image"), ("image_normal", "Settle the image"), ("image_parts", "Cut the image into parts")]

SPAWNED: list[int] = []


def scenario() -> dict:
	"""The scenario named by FAKE_ENGINE_SCENARIO: what each build command does (see the steps in `run_steps`)."""
	path = os.environ.get("FAKE_ENGINE_SCENARIO")
	if not path:
		return {}
	return json.loads(Path(path).read_text(encoding="utf-8"))


def emit(event: dict, stamp: bool = False) -> None:
	line = {"v": 1, **event}
	if stamp:
		line["t"] = time.time()
	sys.stdout.write(json.dumps(line, separators=(",", ":")) + "\n")
	sys.stdout.flush()


def file_sha(path: Path) -> str:
	return hashlib.sha256(path.read_bytes()).hexdigest()


def slug(folder: Path) -> str:
	title = resolved(folder).get("remix", {}).get("title", "remix")
	return re.sub(r"[^a-z0-9]+", "-", title.lower()).strip("-") or "remix"


def default_steps(command: str, name: str, install_cd: bool) -> list[dict]:
	"""What a clean run of each build command does."""
	if command == "remix-iso":
		steps: list[dict] = []
		for index, (stage_id, title) in enumerate(ISO_STAGES, start=1):
			steps.append({"op": "event", "event": {"kind": "stage", "id": stage_id, "n": index, "of": len(ISO_STAGES), "title": title}, "delay": 0.01})
			if stage_id == "extract":
				for done in (1024, 2048):
					steps.append({"op": "event", "event": {"kind": "progress", "id": "extract", "done": done, "total": 2048, "unit": "bytes"}, "stamp": True, "delay": 0.01})
		steps.append({"op": "event", "event": {"kind": "log", "level": "info", "text": "writing the disc", "source": "engine"}, "stamp": True})
		steps.append({"op": "write", "path": f"{name}.iso", "text": f"a pretend disc for {name}\n"})
		steps.append({"op": "write", "path": f"{name}.payload.json", "text": json.dumps({"schema": "remix-payload/1"}, indent=2, sort_keys=True) + "\n"})
		if install_cd:
			steps.append({"op": "write", "path": f"{name}.install-cd.iso", "text": f"a pretend install CD for {name}\n"})
		steps.append({"op": "fixture"})
		steps.append({"op": "artefact", "kind_of": "iso", "path": f"{name}.iso"})
		steps.append({"op": "artefact", "kind_of": "payload", "path": f"{name}.payload.json"})
		steps.append({"op": "done", "outcome": "built"})
		return steps
	if command == "remix-verify":
		steps = []
		for index, (stage_id, title) in enumerate(VERIFY_STAGES, start=1):
			steps.append({"op": "event", "event": {"kind": "stage", "id": stage_id, "n": index, "of": len(VERIFY_STAGES), "title": title}, "delay": 0.01})
		steps.append({"op": "write", "path": "report.json", "text": json.dumps({"schema": 1, "outcome": "verified"}, indent=2, sort_keys=True) + "\n"})
		steps.append({"op": "write", "path": "screenshots/desktop.png", "text": "a pretend picture\n"})
		steps.append({"op": "artefact", "kind_of": "screenshot", "path": "screenshots/desktop.png"})
		steps.append({"op": "done", "outcome": "verified"})
		return steps
	steps = []
	for index, (stage_id, title) in enumerate(IMAGE_STAGES, start=1):
		steps.append({"op": "event", "event": {"kind": "stage", "id": stage_id, "n": index, "of": len(IMAGE_STAGES), "title": title}, "delay": 0.01})
	steps.append({"op": "write", "path": "parts/manifest.json", "text": json.dumps({"image": "remix.img", "parts": 2}, indent=1) + "\n"})
	steps.append({"op": "write", "path": "parts/0-8388608.img.zst", "text": "zst one\n"})
	steps.append({"op": "write", "path": "build-manifest.json", "text": json.dumps({"schema": 1}, indent=2) + "\n"})
	steps.append({"op": "write", "path": "image.json", "text": json.dumps({"schema": 1}, indent=2) + "\n"})
	steps.append({"op": "artefact", "kind_of": "parts", "path": "parts/manifest.json"})
	steps.append({"op": "artefact", "kind_of": "image", "path": "image.json"})
	steps.append({"op": "done", "outcome": "built"})
	return steps


def terminate(signum, frame) -> None:
	"""Honouring SIGTERM: stop what was started, say so, exit 130."""
	for pid in SPAWNED:
		try:
			os.kill(pid, signal.SIGKILL)
		except OSError:
			pass
	emit({"kind": "done", "outcome": "cancelled", "receipt": None})
	os._exit(130)


def run_steps(steps: list[dict], out: Path, command: str, flags: list[str], name: str = "remix") -> int | None:
	"""Runs a scenario's steps. `exit` ends the process with that code; otherwise it returns None."""
	prefix = out.name
	for step in steps:
		op = step["op"]
		if op == "default":
			skip = step.get("skip", [])
			inner = [s for s in default_steps(command, name, "--install-cd" in flags) if s["op"] not in skip]
			result = run_steps(inner, out, command, flags, name)
			if result is not None:
				return result
		elif op == "event":
			emit(step["event"], step.get("stamp", False))
		elif op == "raw":
			sys.stdout.write(step["text"] + "\n")
			sys.stdout.flush()
		elif op == "write":
			target = out / step["path"]
			target.parent.mkdir(parents=True, exist_ok=True)
			if "copy_from" in step:
				shutil.copyfile(step["copy_from"], target)
			else:
				target.write_text(step["text"], encoding="utf-8", newline="")
		elif op == "fixture":
			package = Path(scenario()["fixture"])
			for item in ("inventory.json", "REMIX-README.txt", "REMIX-CHANGES.txt", "SOURCE.txt", "CREDITS.txt"):
				if (package / item).is_file() and item not in step.get("omit", []):
					shutil.copyfile(package / item, out / item)
					if item == "SOURCE.txt" and not step.get("source_names"):
						# The fixture's SOURCE.txt names a packaged source; a build that packages none must not.
						text = (out / item).read_bytes().replace(b"source/reactos-synthetic.tar", b"the base repository")
						(out / item).write_bytes(text)
			if "LICENSES" not in step.get("omit", []):
				shutil.copytree(package / "LICENSES", out / "LICENSES", dirs_exist_ok=True)
		elif op == "artefact":
			event = {"kind": "artefact", "kind_of": step["kind_of"], "path": step["path"] if command == "remix-iso" else f"{prefix}/{step['path']}"}
			target = out / step["path"]
			if target.is_file():
				event["sha256"] = file_sha(target)
			emit(event)
		elif op == "done":
			emit({"kind": "done", "outcome": step["outcome"], "receipt": None})
		elif op == "sleep":
			time.sleep(step["seconds"])
		elif op == "term":
			mode = step["mode"]
			signal.signal(signal.SIGTERM, signal.SIG_IGN if mode == "ignore" else terminate if mode == "honour" else signal.SIG_DFL)
		elif op == "spawn":
			child = subprocess.Popen(["sleep", "60"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
			SPAWNED.append(child.pid)
			Path(step["pidfile"]).write_text(str(child.pid), encoding="utf-8")
		elif op == "touch":
			Path(step["path"]).write_text("ready", encoding="utf-8")
		elif op == "stderr":
			print(step["text"], file=sys.stderr, flush=True)
		elif op == "hang":
			while True:
				time.sleep(1)
		elif op == "exit":
			return step["code"]
		if step.get("delay"):
			time.sleep(step["delay"])
	return None


def build_command(command: str, rest: list[str]) -> int:
	folder = Path(take(rest, "--dir") or ".")
	take(rest, "--kit")
	out = Path(take(rest, "--out"))
	take(rest, "--build")
	take(rest, "--events")
	flags = [arg for arg in rest if arg.startswith("--")]
	out.mkdir(parents=True, exist_ok=True)
	steps = scenario().get("commands", {}).get(command)
	if steps is None:
		steps = [{"op": "default"}]
	code = run_steps(steps, out, command, flags, slug(folder))
	return 0 if code is None else code


def main(argv: list[str]) -> int:
	args = list(argv)
	if args == ["--version"]:
		print("remix-engine 0.1.0 (fa4e000)")
		return 0
	take(args, "--work")
	take(args, "--memory-max")
	command, rest = args[0], args[1:]
	if command == "schema":
		sys.stdout.write(canonical(json.loads(SCHEMA.read_text(encoding="utf-8"))))
		return 0
	if command == "probe":
		disc = Path(rest[0])
		if not disc.is_file():
			return fail("probe", "the disc is not here", "base.missing")
		head = disc.read_bytes()[:2]
		kind = "rl-disc" if head == b"RL" else "afterglow-fork"
		print(canonical({"schema": 1, "kind": kind, "features": ["savers", "themes-10", "typography", "ui-font"], "files": 3}), end="")
		return 0
	if command == "doctor":
		settings = scenario().get("doctor", {})
		missing = settings.get("missing", [])
		tools = []
		for name, version in (("xorriso", "1.5.8"), ("gcab", "1.6")):
			gone = name in missing
			tools.append({"name": name, "path": None if gone else f"/usr/bin/{name}", "version": None if gone else version, "ok": not gone})
		print(canonical({"schema": 1, "tools": tools, "kvm": settings.get("kvm", True), "work": {"path": "", "free_bytes": 0}, "memory": {"total_bytes": 0, "available_bytes": 0}}), end="")
		return 1 if missing else 0
	if command in BUILD_COMMANDS:
		return build_command(command, rest)
	if command == "kit":
		out = Path(take(rest, "--out"))
		take(rest, "--iso")
		kit = scenario().get("kit")
		steps = scenario().get("commands", {}).get("kit")
		if steps is not None:
			run_steps(steps, out, "kit", [])
		out.parent.mkdir(parents=True, exist_ok=True)
		shutil.copyfile(kit, out)
		return 0
	folder = Path(take(rest, "--dir") or ".")
	take(rest, "--kit")
	if command == "explain":
		recipe = resolved(folder)
		changes = []
		for table, values in recipe.items():
			if table in ("recipe", "base", "remix") or not isinstance(values, dict):
				continue
			for key, value in values.items():
				changes.append({"key": f"{table}.{key}", "value": str(value), "words": f"Sets {table}.{key} to {value}", "where": "i386/unattend.inf [Shell]"})
		print(canonical({"schema": 1, "resolved": recipe, "changes": changes, "refused": [], "unchecked_needs": []}), end="")
		return 0
	if command == "lock" and "--check" in rest:
		lock = folder / "remix.lock.json"
		wanted = hashlib.sha256((folder / "remix.toml").read_bytes()).hexdigest()
		if not lock.is_file() or json.loads(lock.read_text(encoding="utf-8")).get("remix", {}).get("sha256") != wanted:
			print("the recipe has changed since remix.lock.json was written", file=sys.stderr)
			return 1
		return 0
	if command == "lock":
		text = (folder / "remix.toml").read_bytes()
		lock = {"schema": 1, "remix": {"sha256": hashlib.sha256(text).hexdigest()}}
		(folder / "remix.lock.json").write_text(canonical(lock), encoding="utf-8")
		return 0
	return fail(command, "not built yet (the fake engine)")


if __name__ == "__main__":
	sys.exit(main(sys.argv[1:]))
