#!/usr/bin/env bash
# Fills a quill-tryme remix folder from a Quill checkout's build outputs and builds its v86 image: the reference for Quill's own build-with-remix.sh.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

set -euo pipefail

# Usage: build-with-remix.sh --quill DIR --remix DIR --iso ISO --out DIST [--programs DIR] [--win16 DIR] [--ghostwriter FILE] [--afterglow-svg FILE]
#                            [--ghostwriter-sha256 SUM] [--fork-commit SHA] [--notices DIR]
#                            [--kit KIT.tar] [--work DIR] [--events FILE] [--shots DIR] [--keep-image] [--allow-stale-quill]
#   --quill DIR         a Quill checkout, used read-only (the vendored host-link helpers, the demo documents, the icon and wallpaper tools)
#   --remix DIR         a remix folder made from the pattern (`remix init --pattern quill-tryme DIR --base-iso ISO`); its files/, wallpapers/ are filled here
#   --programs DIR      holds QUILL32.EXE, QUILLPIC.DLL and QUILLPDF.DLL (default QUILL/win9x/dist; win9x/build.sh makes them)
#   --win16 DIR         holds QUILL.EXE (default QUILL/win16/out; win16/build.sh makes it)
#   --ghostwriter FILE  AGQUILL.SCR, built from afterglow-savers; its SHA-256 must be the one in the Quill checkout's qagrr/qagrr.toml
#   --ghostwriter-sha256 SUM  the SHA-256 AGQUILL.SCR must have; without it the sum is read from the Quill checkout's
#                       site/try-reactos/vendor/afterglow-savers/SHA256SUMS (the file's own line), else from qagrr/qagrr.toml
#   --fork-commit SHA, --notices DIR  passed to build-v86.sh (the commit the kit records; where the licence package is kept)
#   --afterglow-svg FILE  the Afterglow dusk-dark-smooth wallpaper's SVG master the wallpaper is made from
#   --allow-stale-quill accept programs older than the last commit that touched the sources
#                       The wallpaper is Quill's own: `quillify.py --dither 1`, as Quill's prepare-afterglow.sh makes it. There is no dither option.
# The rest is build-v86.sh's. Needs python3 with Pillow and numpy, rsvg-convert and ImageMagick 7 (the wallpaper and icon tools' own needs).
# The Quill checkout is never written to: the tools run from it, their outputs go to the remix folder.

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export PYTHONDONTWRITEBYTECODE=1   # the tools run from the read-only Quill checkout

die() {
	echo "build-with-remix.sh: $1" >&2
	exit "${2:-2}"
}

quill=
remix=
iso=
out=
programs=
win16=
ghostwriter=
svg=
want_sum=
allow_stale=0
pass=()
while [ $# -gt 0 ]; do
	case $1 in
	--allow-stale-quill)
		allow_stale=1
		shift
		;;
	--keep-image)
		pass+=("$1")
		shift
		;;
	--quill | --remix | --iso | --out | --programs | --win16 | --ghostwriter | --ghostwriter-sha256 | --afterglow-svg | --kit | --fork-commit | --notices | --work | --events | --shots | --extra)
		[ $# -ge 2 ] || die "$1 needs a value"
		case $1 in
		--quill) quill=$2 ;;
		--remix) remix=$2 ;;
		--iso) iso=$2 ;;
		--out) out=$2 ;;
		--programs) programs=$2 ;;
		--win16) win16=$2 ;;
		--ghostwriter) ghostwriter=$2 ;;
		--ghostwriter-sha256) want_sum=$2 ;;
		--afterglow-svg) svg=$2 ;;
		*) pass+=("$1" "$2") ;;
		esac
		shift 2
		;;
	*) die "unknown argument: $1" ;;
	esac
done
[ -n "$quill" ] && [ -n "$remix" ] && [ -n "$iso" ] && [ -n "$out" ] || die "usage: build-with-remix.sh --quill DIR --remix DIR --iso ISO --out DIST [options]; see the script's header"
[ -d "$quill/site/try-reactos" ] || die "$quill is not a Quill checkout"
quill=$(cd "$quill" && pwd)
[ -f "$remix/remix.toml" ] || die "$remix is not a remix folder: run \`remix init --pattern quill-tryme $remix --base-iso ISO\` first"
remix=$(cd "$remix" && pwd)
programs=${programs:-$quill/win9x/dist}
win16=${win16:-$quill/win16/out}
for name in QUILL32.EXE QUILLPIC.DLL QUILLPDF.DLL; do
	[ -f "$programs/$name" ] || die "$programs/$name is missing (win9x/build.sh makes it)" 1
done
[ -f "$win16/QUILL.EXE" ] || die "$win16/QUILL.EXE is missing (win16/build.sh makes it)" 1
[ -f "$ghostwriter" ] || die "--ghostwriter needs AGQUILL.SCR" 1
[ -f "$svg" ] || die "--afterglow-svg needs the dusk-dark-smooth SVG" 1

# A program older than its sources is the mistake to avoid: Quill's own script guards the same way.
if [ "$allow_stale" = 0 ]; then
	newest=$(git -C "$quill" log -1 --format=%ct -- win16 win9x crates assets Cargo.lock 2>/dev/null || echo 0)
	for file in "$programs/QUILL32.EXE" "$win16/QUILL.EXE"; do
		[ "$(stat -c %Y "$file")" -ge "${newest:-0}" ] || die "$file is older than the last commit that touched the sources; rebuild it or pass --allow-stale-quill" 1
	done
fi

# The pinned guest helpers, checked against their hashes first.
bash "$quill/tools/check-v86-host-link.sh"
# The sum AGQUILL.SCR must have: the option, else Quill's vendored copy's SHA256SUMS, else qagrr.toml.
try=$quill/site/try-reactos
if [ -z "$want_sum" ] && [ -f "$try/vendor/afterglow-savers/SHA256SUMS" ]; then
	want_sum=$(grep -E '(^|[ *])AGQUILL\.SCR$' "$try/vendor/afterglow-savers/SHA256SUMS" | head -n 1 | cut -d' ' -f1 || true)
fi
if [ -z "$want_sum" ] && [ -f "$try/qagrr/qagrr.toml" ]; then
	want_sum=$(grep -E '"AGQUILL.SCR"' "$try/qagrr/qagrr.toml" | sed -E 's/.*= "([0-9a-f]{64})".*/\1/' || true)
fi
[ -z "$want_sum" ] || [[ $want_sum =~ ^[0-9a-f]{64}$ ]] || die "the AGQUILL.SCR sum '$want_sum' is not a SHA-256"
[ -z "$want_sum" ] || [ "$(sha256sum "$ghostwriter" | cut -d' ' -f1)" = "$want_sum" ] || die "$ghostwriter is not the AGQUILL.SCR Quill pins ($want_sum)" 1

files=$remix/files/Quill
mkdir -p "$files" "$remix/files/system32" "$remix/wallpapers"
cp "$win16/QUILL.EXE" "$programs/QUILL32.EXE" "$programs/QUILLPIC.DLL" "$programs/QUILLPDF.DLL" "$files/"
cp "$try"/vendor/v86-host-link/guest/*.EXE "$try"/vendor/v86-host-link/guest/*.DLL "$files/"
cp "$try/demo/demo.qld" "$files/DEMO.QLD"
cp "$try/demo/demo.rtf" "$files/DEMO.RTF"
cp "$try/demo/demo16.qld" "$files/DEMO16.QLD"
cp "$try/demo/demo16.rtf" "$files/DEMO16.RTF"
cp "$try/demo/QUILL.HLP" "$files/QUILL.HLP"
cp "$ghostwriter" "$remix/files/system32/AGQUILL.SCR"
python3 -I "$try/guest/make_desk_icon.py" "$files/QUILLDESK.ICO"
python3 -I "$try/guest/make_desk_icon.py" --win31 "$files/QUILL31DESK.ICO"
python3 -I "$try/guest/quillify.py" "$svg" "$remix/wallpapers/quill-afterglow.bmp" --dither 1

exec bash "$here/build-v86.sh" --remix "$remix" --iso "$iso" --out "$out" "${pass[@]}"
