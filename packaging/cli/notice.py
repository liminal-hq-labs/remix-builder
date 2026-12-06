#!/usr/bin/env python3
# Prints the NOTICE text: the licences of the crates compiled into `remix`, from `cargo metadata`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
#   python3 -I packaging/cli/notice.py REPO_ROOT > NOTICE
#
# Lists every crate the `remix-cli` package reaches through normal dependencies for x86_64 Linux, with its version and its SPDX licence
# expression as the crate declares it, sorted so two runs agree. A stand-in for `cargo about`, which is not a dependency of the build.

import json
import subprocess
import sys


def main():
	root = sys.argv[1]
	meta = json.loads(
		subprocess.run(
			["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", "x86_64-unknown-linux-gnu"],
			cwd=root,
			check=True,
			capture_output=True,
			text=True,
		).stdout
	)
	packages = {p["id"]: p for p in meta["packages"]}
	nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
	start = next(p["id"] for p in meta["packages"] if p["name"] == "remix-cli")
	seen, todo = set(), [start]
	while todo:
		current = todo.pop()
		if current in seen:
			continue
		seen.add(current)
		for dep in nodes[current]["deps"]:
			if any(kind["kind"] is None for kind in dep["dep_kinds"]):
				todo.append(dep["pkg"])
	own = [packages[i] for i in seen if packages[i]["source"] is None]
	outside = [packages[i] for i in seen if packages[i]["source"] is not None]
	print("Remix Builder's command line, `remix`, is licensed Apache-2.0 OR MIT (LICENSE-APACHE, LICENSE-MIT).")
	print("It is built from the crates below. Each is under the licence its own manifest declares; the full texts are in each crate's")
	print("source package.")
	print()
	print("This repository's own crates")
	for p in sorted(own, key=lambda p: p["name"]):
		print(f"  {p['name']} {p['version']}: {p['license']}")
	print()
	print(f"Other crates ({len(outside)})")
	for p in sorted(outside, key=lambda p: (p["name"], p["version"])):
		print(f"  {p['name']} {p['version']}: {p.get('license') or 'see the crate'}")
	print()
	print("The engine, remix-engine.pyz, is Python source in a zip archive under the same licence as the command line, and needs only the")
	print("Python standard library.")


if __name__ == "__main__":
	sys.exit(main())
