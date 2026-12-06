# `remix-engine doctor [--json]`: the tools, KVM, free disk and memory a build needs.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path

from .. import canonical

NAME = "doctor"
HELP = "report the tools, KVM, disk space and memory"

# (name, argument that prints the version). Python is the running interpreter, so it is always present.
TOOLS = (
	("python3", None),
	("xorriso", "-version"),
	("mkisofs", "--version"),
	("genisoimage", "--version"),
	("gcab", "--version"),
	("cabextract", "--version"),
	("mcopy", "--version"),
	("qemu-system-i386", "--version"),
	("qemu-img", "--version"),
	("zstd", "--version"),
)
WRITERS = ("mkisofs", "genisoimage")
REQUIRED = ("xorriso", "gcab", "cabextract")


def add_arguments(parser: argparse.ArgumentParser) -> None:
	parser.add_argument("--json", action="store_true", help="print the report as JSON")


def tool_version(path: str, flag: str | None) -> str | None:
	if flag is None:
		return ".".join(str(part) for part in sys.version_info[:3])
	try:
		done = subprocess.run([path, flag], capture_output=True, text=True, timeout=20, check=False)
	except (OSError, subprocess.SubprocessError):
		return None
	match = re.search(r"\d+(?:\.\d+)+(?:[a-z]\d+)?", (done.stdout or done.stderr).splitlines()[0] if (done.stdout or done.stderr) else "")
	return match.group(0) if match else None


def meminfo() -> dict:
	values = {}
	try:
		for line in Path("/proc/meminfo").read_text().splitlines():
			key, _, rest = line.partition(":")
			values[key] = int(rest.split()[0]) * 1024
	except (OSError, ValueError, IndexError):
		pass
	return {"total_bytes": values.get("MemTotal", 0), "available_bytes": values.get("MemAvailable", 0)}


def free_bytes(path) -> int:
	folder = path
	while not folder.exists() and folder != folder.parent:
		folder = folder.parent
	return shutil.disk_usage(folder).free


def report(work) -> dict:
	tools = []
	for name, flag in TOOLS:
		found = sys.executable if name == "python3" else shutil.which(name)
		tools.append({"name": name, "path": found, "version": tool_version(found, flag) if found else None, "ok": found is not None})
	return {
		"schema": 1,
		"tools": tools,
		"kvm": os.access("/dev/kvm", os.R_OK | os.W_OK),
		"work": {"path": str(work), "free_bytes": free_bytes(work)},
		"memory": meminfo(),
	}


def missing(document: dict) -> list[str]:
	"""The tools every build needs that are not here: xorriso, gcab, cabextract and one ISO writer."""
	have = {tool["name"] for tool in document["tools"] if tool["ok"]}
	absent = [name for name in REQUIRED if name not in have]
	if not have & set(WRITERS):
		absent.append("mkisofs or genisoimage")
	return absent


def run(args: argparse.Namespace, context) -> int:
	document = report(context.work)
	absent = missing(document)
	if args.json:
		print(canonical.dumps(document), end="")
	else:
		for tool in document["tools"]:
			state = f"{tool['path']} ({tool['version'] or 'version unknown'})" if tool["ok"] else "missing"
			print(f"{tool['name']:<18}{state}")
		print(f"{'kvm':<18}{'usable' if document['kvm'] else 'not usable'}")
		print(f"{'work folder':<18}{document['work']['path']}, {document['work']['free_bytes'] // 2**30} GiB free")
		memory = document["memory"]
		print(f"{'memory':<18}{memory['available_bytes'] // 2**20} MiB available of {memory['total_bytes'] // 2**20} MiB")
	if absent:
		print(f"remix-engine doctor: missing {', '.join(absent)}", file=sys.stderr)
		return 1
	return 0
