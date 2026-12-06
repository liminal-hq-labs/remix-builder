#!/usr/bin/env bash
# Tests a CLI bundle: unpack it, run it, check the engine's hash and that the tarball is reproducible in form.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
#   bash packaging/cli/test.sh TARBALL        check one tarball
#   bash packaging/cli/test.sh --twice VERSION  build twice with packaging/cli/build.sh and compare the SHA-256
#
# `TARBALL` is checked for sorted entries, one date equal to `SOURCE_DATE_EPOCH` (else the commit time), owner and group 0 and no gzip
# date; then it is unpacked into a clean folder and `bin/remix --version` and `bin/remix --json doctor` run with `REMIX_ENGINE` unset
# and the current folder outside the repository. Doctor exits 0 or 3; its JSON must name the bundle's own engine.

set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=packaging/lib.sh
. "$here/../lib.sh"

if [ "$#" -eq 2 ] && [ "$1" = "--twice" ]; then
	scratch="$(mktemp -d)"
	trap 'rm -rf "$scratch"' EXIT
	bash "$here/build.sh" "$2" "$scratch/a" >/dev/null
	bash "$here/build.sh" "$2" "$scratch/b" >/dev/null
	cmp "$scratch/a/SHA256SUMS" "$scratch/b/SHA256SUMS"
	cmp "$scratch/a/remix-cli-$2-x86_64-linux.tar.gz" "$scratch/b/remix-cli-$2-x86_64-linux.tar.gz"
	echo "test: two builds give $(cut -d' ' -f1 "$scratch/a/SHA256SUMS")"
	exit 0
fi

if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
	echo "usage: test.sh TARBALL | --twice VERSION" >&2
	exit 2
fi
tarball="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
epoch="$(pkg_epoch)"
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT

fail() {
	echo "test: FAIL: $*" >&2
	exit 1
}

# The tarball's form.
python3 -I - "$tarball" "$epoch" <<'PY' || fail "the tarball is not in the reproducible form"
import sys
import tarfile

path, epoch = sys.argv[1], int(sys.argv[2])
with open(path, "rb") as handle:
	header = handle.read(10)
if header[:2] != b"\x1f\x8b" or header[4:8] != b"\0\0\0\0":
	sys.exit("gzip header carries a date or a name")
with tarfile.open(path) as archive:
	members = archive.getmembers()
if not members:
	sys.exit("empty")
keys = [m.name.rstrip("/").split("/") for m in members]
if keys != sorted(keys):
	sys.exit("entries are not sorted")
for m in members:
	if m.mtime != epoch:
		sys.exit(f"{m.name}: mtime {m.mtime}, not {epoch}")
	if (m.uid, m.gid) != (0, 0):
		sys.exit(f"{m.name}: owner {m.uid}:{m.gid}")
	if m.mode not in (0o755, 0o644):
		sys.exit(f"{m.name}: mode {m.mode:o}")
needed = ["bin/remix", "share/remix-builder/remix-engine.pyz", "share/remix-builder/remix-engine.pyz.sha256", "share/remix-builder/errors/catalogue.toml"]
needed += [f"share/doc/remix-builder/{n}" for n in ("README.md", "REQUIREMENTS.md", "QUILL.md", "NOTICE", "LICENSE-APACHE", "LICENSE-MIT")]
have = {"/".join(m.name.split("/")[1:]) for m in members}
for item in needed:
	if item not in have:
		sys.exit(f"missing {item}")
print(f"test: {len(members)} entries, sorted, dated @{epoch}, owner 0:0")
PY

# The SHA256SUMS beside it.
if [ -f "$(dirname "$tarball")/SHA256SUMS" ]; then
	(cd "$(dirname "$tarball")" && sha256sum --check --ignore-missing SHA256SUMS) || fail "SHA256SUMS does not match"
fi

# Unpack into a clean folder and run it from somewhere that is not the repository.
mkdir "$scratch/unpacked" "$scratch/cwd"
tar -xzf "$tarball" -C "$scratch/unpacked"
top="$(find "$scratch/unpacked" -mindepth 1 -maxdepth 1 -type d)"
(cd "$top/share/remix-builder" && sha256sum --check remix-engine.pyz.sha256) || fail "remix-engine.pyz does not match its .sha256"

cd "$scratch/cwd"
export REMIX_WORK="$scratch/work"
unset REMIX_ENGINE REMIX_BIN
"$top/bin/remix" --version | grep -q '^remix ' || fail "remix --version"
echo "test: $("$top/bin/remix" --version)"

status=0
"$top/bin/remix" --json doctor >"$scratch/doctor.json" || status=$?
if [ "$status" -ne 0 ] && [ "$status" -ne 3 ]; then
	fail "remix --json doctor exited $status"
fi
python3 -I - "$scratch/doctor.json" "$top" "$status" <<'PY' || fail "doctor's JSON does not name the bundled engine"
import json
import os
import sys

lines = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]
document = next(line for line in lines if line.get("kind") == "result")
engine = document["data"]["engine"]
expected = os.path.realpath(os.path.join(sys.argv[2], "share/remix-builder/remix-engine.pyz"))
if not engine["found"] or os.path.realpath(engine["root"]) != expected:
	sys.exit(f"engine root {engine['root']!r}, expected {expected}")
print(f"test: doctor exit {sys.argv[3] if len(sys.argv) > 3 else '?'}; engine {engine['version']} at the bundle's own file")
PY
echo "test: ok (doctor exit $status)"
