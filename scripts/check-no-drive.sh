#!/usr/bin/env bash
# Checks that an app binary holds none of Lintel's drive interface (RMX-341).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

set -euo pipefail

# Usage: scripts/check-no-drive.sh BINARY          fails when BINARY holds a drive string (a release or packaged build must not)
#        scripts/check-no-drive.sh --control BINARY  fails when it holds none (a build with the `drive` feature must, or the
#                                                    search proves nothing)
# The strings are what only the interface writes: its start-up line and its switch. Release binaries are stripped, but string
# literals stay, so a build that compiled the interface in is found.

markers=("lintel-drive: listening on" "LINTEL_DRIVE" "model.summary")

control=0
if [ "${1:-}" = "--control" ]; then
	control=1
	shift
fi
if [ "$#" -ne 1 ] || [ ! -f "$1" ]; then
	echo "usage: scripts/check-no-drive.sh [--control] BINARY" >&2
	exit 2
fi

found=()
for marker in "${markers[@]}"; do
	if grep -a -q -F -- "$marker" "$1"; then
		found+=("$marker")
	fi
done

if [ "$control" -eq 1 ]; then
	if [ "${#found[@]}" -eq 0 ]; then
		echo "check-no-drive: the control build holds none of the drive strings, so the search proves nothing" >&2
		exit 1
	fi
	echo "check-no-drive: control ok ($1 holds: ${found[*]})"
else
	if [ "${#found[@]}" -gt 0 ]; then
		echo "check-no-drive: $1 holds the drive interface (${found[*]}); build without the \`drive\` feature" >&2
		exit 1
	fi
	echo "check-no-drive: ok ($1 holds no drive string)"
fi
