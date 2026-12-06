#!/usr/bin/env bash
# Builds the v86 image of a remix folder: the kit (cached), the lock, the install CD and the image, as Quill's Try ReactOS page needs them.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

set -euo pipefail

# Usage: build-v86.sh --remix DIR --iso ISO --out DIST [--kit KIT.tar] [--work DIR] [--extra KEY=VALUE]... [--events FILE] [--shots DIR] [--keep-image]
#   --remix DIR      the remix folder (remix.target = "v86"; its [base] iso_sha256 must be the disc's)
#   --iso ISO        the base disc; the kit is made from it when there is none
#   --out DIST       the output folder (parts/, build-manifest.json, image.json); outside every git repository
#   --kit KIT.tar    the base kit; default $WORK/kits/<disc sha256>.tar, made with `remix-engine kit` when it is not there
#   --work DIR       the engine's work folder (default $REMIX_WORK, else ~/.cache/remix-builder)
#   --extra K=V      recorded in build-manifest.json pinned.extra (Quill passes quill_commit)
#   --events FILE    keep the event stream of the engine's commands in FILE
#   --shots DIR      copy the install's and the cold boot's pictures to DIR
#   --keep-image     keep the installed raw disk under the work folder
# Environment:
#   REMIX_ENGINE     a folder holding remix_engine/ (or a remix-engine.pyz); default engine/src beside this script
# Exit codes: 0 DIST is complete; 1 a build failure (the last `error` event is on standard error); 2 a usage error; 130 interrupted.
# Writes nothing outside --out and the work folder.

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)

usage() {
	echo "usage: build-v86.sh --remix DIR --iso ISO --out DIST [--kit KIT.tar] [--work DIR] [--extra KEY=VALUE]... [--events FILE] [--shots DIR] [--keep-image]" >&2
	exit 2
}
die_usage() {
	echo "build-v86.sh: $1" >&2
	exit 2
}

remix=
iso=
out=
kit=
work=${REMIX_WORK:-$HOME/.cache/remix-builder}
events=
shots=
keep=()
extras=()
while [ $# -gt 0 ]; do
	case $1 in
	--remix | --iso | --out | --kit | --work | --extra | --events | --shots)
		[ $# -ge 2 ] || die_usage "$1 needs a value"
		case $1 in
		--remix) remix=$2 ;;
		--iso) iso=$2 ;;
		--out) out=$2 ;;
		--kit) kit=$2 ;;
		--work) work=$2 ;;
		--extra) extras+=(--extra "$2") ;;
		--events) events=$2 ;;
		--shots) shots=$2 ;;
		esac
		shift 2
		;;
	--keep-image)
		keep=(--keep-image)
		shift
		;;
	-h | --help) usage ;;
	*) die_usage "unknown argument: $1" ;;
	esac
done
[ -n "$remix" ] && [ -n "$iso" ] && [ -n "$out" ] || usage
[ -f "$remix/remix.toml" ] || die_usage "$remix is not a remix folder (no remix.toml)"
[ -r "$iso" ] || die_usage "cannot read the disc $iso"
[ -z "$kit" ] || [ -r "$kit" ] || die_usage "cannot read the kit $kit"

remix=$(cd "$remix" && pwd)
iso=$(cd "$(dirname "$iso")" && pwd)/$(basename "$iso")
mkdir -p "$work"
work=$(cd "$work" && pwd)
mkdir -p "$(dirname "$out")"
out=$(cd "$(dirname "$out")" && pwd)/$(basename "$out")
if parent=$(git -C "$(dirname "$out")" rev-parse --show-toplevel 2>/dev/null); then
	die_usage "--out is inside the git repository $parent: $out"
fi
[ -z "$kit" ] || kit=$(cd "$(dirname "$kit")" && pwd)/$(basename "$kit")

engine=${REMIX_ENGINE:-$here/../engine/src}
[ -e "$engine" ] || die_usage "the engine is not at $engine (set REMIX_ENGINE)"
engine=$(cd "$(dirname "$engine")" && pwd)/$(basename "$engine")
run_engine() {
	PYTHONPATH=$engine PYTHONNOUSERSITE=1 PYTHONDONTWRITEBYTECODE=1 PYTHONUTF8=1 REMIX_WORK=$work python3 -P -m remix_engine --work "$work" "$@"
}

# The event stream of all the commands goes to one file; without --events it is a temporary file in the work folder.
mkdir -p "$work/tmp"
own_events=0
if [ -z "$events" ]; then
	events=$(mktemp "$work/tmp/build-v86-events.XXXXXX")
	own_events=1
fi
: >"$events"
exec 3>>"$events"

last_error() {
	python3 -I -c '
import json, sys
last = None
for line in open(sys.argv[1], encoding="utf-8", errors="replace"):
	try:
		item = json.loads(line)
	except ValueError:
		continue
	if isinstance(item, dict) and item.get("kind") == "error":
		last = item
if last:
	print("error [%s]: %s" % (last.get("code", ""), last.get("message", "")), file=sys.stderr)
	if last.get("detail"):
		print(last["detail"], file=sys.stderr)
' "$events"
}

stage=$work/build-v86/$(basename "$remix")
failed() {
	status=$1
	what=$2
	if [ "$status" = 130 ]; then
		echo "build-v86.sh: interrupted during $what; $out is not complete" >&2
		exit 130
	fi
	last_error
	echo "build-v86.sh: $what failed (exit $status)" >&2
	exit 1
}
trap 'exit 130' INT TERM
step() {
	local what=$1
	shift
	echo "== $what" >&2
	local status=0
	"$@" || status=$?
	[ "$status" = 0 ] || failed "$status" "$what"
}

if [ -z "$kit" ]; then
	sum=$(sha256sum "$iso" | cut -d' ' -f1)
	kit=$work/kits/$sum.tar
	mkdir -p "$work/kits"
	[ -f "$kit" ] || step "remix-engine kit" run_engine kit --iso "$iso" --out "$kit"
fi

rm -rf "$stage"
mkdir -p "$stage"
step "remix-engine lock" run_engine lock --dir "$remix" --kit "$kit"
step "remix-engine remix-iso --install-cd" run_engine remix-iso --dir "$remix" --kit "$kit" --out "$stage" --install-cd --events 3
image_args=(--dir "$remix" --kit "$kit" --build "$stage" --out "$out" --events 3)
[ -z "$shots" ] || image_args+=(--shots "$shots")
step "remix-engine remix-image" run_engine remix-image "${image_args[@]}" "${extras[@]}" "${keep[@]}"

rm -rf "$stage"
[ "$own_events" = 0 ] || rm -f "$events"
echo "done: $out" >&2
