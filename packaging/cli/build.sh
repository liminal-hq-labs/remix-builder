#!/usr/bin/env bash
# Builds the CLI bundle: OUTDIR/remix-cli-VERSION-x86_64-linux.tar.gz and a SHA256SUMS beside it.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
#   bash packaging/cli/build.sh VERSION OUTDIR
#
# The tarball holds `bin/remix` (a release build, stripped), the engine zipapp from `scripts/build-engine.sh` with its `.sha256`, the
# error catalogue, `engine.toml` and the documents a licence asks for. It is reproducible: the entries are sorted, every date is the
# commit time (`SOURCE_DATE_EPOCH` overrides), owner and group are 0 and gzip leaves its own date out. `REMIX_BINARY` names a
# release `remix` that was already built (the Linux app package reuses it); otherwise this runs `cargo build --release --locked`.
# Nothing is published or uploaded.

set -euo pipefail

if [ "$#" -ne 2 ]; then
	echo "usage: build.sh VERSION OUTDIR" >&2
	exit 2
fi
version="$1"
mkdir -p "$2"
outdir="$(cd "$2" && pwd)"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=packaging/lib.sh
. "$here/../lib.sh"
root="$(pkg_root)"
epoch="$(pkg_epoch)"
name="remix-cli-${version}-x86_64-linux"
tarball="$name.tar.gz"
binary_budget=$((8 * 1000 * 1000))
tarball_budget=$((12 * 1000 * 1000))

if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
	echo "build.sh: the bundle is x86_64 Linux; this host is $(uname -s)-$(uname -m)" >&2
	exit 1
fi

binary="${REMIX_BINARY:-}"
if [ -z "$binary" ]; then
	(cd "$root" && RUSTFLAGS="$(pkg_rustflags)" cargo build --release --locked -p remix-cli >&2)
	binary="${CARGO_TARGET_DIR:-$root/target}/release/remix"
fi
[ -x "$binary" ] || {
	echo "build.sh: no release binary at $binary" >&2
	exit 1
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tree="$work/$name"
mkdir -p "$tree/bin" "$tree/share/remix-builder/errors" "$tree/share/doc/remix-builder"

install -m 755 "$binary" "$tree/bin/remix"
size="$(wc -c <"$tree/bin/remix")"
if [ "$size" -ge "$binary_budget" ]; then
	echo "build.sh: remix is $size bytes; the budget is under $binary_budget" >&2
	exit 1
fi

# The engine is the zipapp WP-RMX-20's script makes, never a copy of engine/src.
bash "$root/scripts/build-engine.sh" "$work/engine" >&2
install -m 755 "$work/engine/remix-engine.pyz" "$tree/share/remix-builder/remix-engine.pyz"
install -m 644 "$work/engine/remix-engine.pyz.sha256" "$tree/share/remix-builder/remix-engine.pyz.sha256"
install -m 644 "$root/engine.toml" "$tree/share/remix-builder/engine.toml"
install -m 644 "$root/errors/catalogue.toml" "$tree/share/remix-builder/errors/catalogue.toml"

doc="$tree/share/doc/remix-builder"
install -m 644 "$here/README.md" "$here/REQUIREMENTS.md" "$here/QUILL.md" "$doc/"
install -m 644 "$root/LICENSE-APACHE" "$root/LICENSE-MIT" "$doc/"
python3 -I "$here/notice.py" "$root" >"$doc/NOTICE"

pkg_tarball "$work" "$name" "$outdir/$tarball" "$epoch"
(cd "$outdir" && sha256sum "$tarball" >SHA256SUMS)

size="$(wc -c <"$outdir/$tarball")"
if [ "$size" -ge "$tarball_budget" ]; then
	echo "build.sh: $tarball is $size bytes; the budget is under $tarball_budget" >&2
	exit 1
fi
echo "built $outdir/$tarball ($size bytes, remix $(wc -c <"$binary") bytes, date @$epoch)"
cat "$outdir/SHA256SUMS"
