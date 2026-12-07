#!/usr/bin/env bash
# Renders the window icon from the master SVG: 128 by 128 straight RGBA8, the bytes the app embeds.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Usage: scripts/make-window-icon.sh [--check]
# Needs `rsvg-convert` (librsvg) and ImageMagick's `magick`. Writes apps/remix-app/assets/window-icon.rgba, 65,536 bytes.
# With --check it renders to a temporary file and fails if the checked-in bytes differ (a renderer's rounding can differ
# between librsvg versions, so this is a tool for the person changing the master, not a CI gate).
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(dirname "$here")"
master="$root/packaging/app/remix-builder.svg"
target="$root/apps/remix-app/assets/window-icon.rgba"
size=128

out="$target"
if [[ "${1:-}" == "--check" ]]; then
	out="$(mktemp)"
	trap 'rm -f "$out"' EXIT
fi
rsvg-convert --width "$size" --height "$size" "$master" | magick png:- -depth 8 "RGBA:$out"
bytes="$(wc -c <"$out")"
if [[ "$bytes" -ne $((size * size * 4)) ]]; then
	echo "make-window-icon.sh: $bytes bytes, expected $((size * size * 4))" >&2
	exit 1
fi
if [[ "${1:-}" == "--check" ]]; then
	cmp -s "$out" "$target" || {
		echo "make-window-icon.sh: $target is out of date with $master" >&2
		exit 1
	}
fi
