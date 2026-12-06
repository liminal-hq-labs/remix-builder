#!/usr/bin/env bash
# Shared helpers for the packaging scripts: the reproducible tarball and the commit time.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Sourced, never run. `SOURCE_DATE_EPOCH` is the commit time unless the caller sets it.

# The repository root, from this file's place.
pkg_root() {
	cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd
}

# The date every entry gets: $SOURCE_DATE_EPOCH, else the time of the commit at HEAD.
pkg_epoch() {
	if [ -n "${SOURCE_DATE_EPOCH:-}" ]; then
		echo "$SOURCE_DATE_EPOCH"
	else
		git -C "$(pkg_root)" log -1 --format=%ct
	fi
}

# The flags that keep the host's checkout and cargo folders out of the binary's strings.
pkg_rustflags() {
	local root
	root="$(pkg_root)"
	echo "--remap-path-prefix=${root}=/src --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=${RUSTUP_HOME:-$HOME/.rustup}=/rustup"
}

# pkg_tarball STAGE_DIR NAME OUT_FILE EPOCH
# Packs STAGE_DIR/NAME as OUT_FILE: sorted entries, every date EPOCH, owner and group 0, modes 755 or 644, `gzip -n`. Two runs on one tree
# give the same bytes.
pkg_tarball() {
	local stage="$1" name="$2" out="$3" epoch="$4"
	find "$stage/$name" -type d -exec chmod 755 {} +
	find "$stage/$name" -type f ! -perm -u+x -exec chmod 644 {} +
	find "$stage/$name" -type f -perm -u+x -exec chmod 755 {} +
	TZ=UTC find "$stage/$name" -exec touch -h -d "@${epoch}" {} +
	rm -f "$out"
	(
		cd "$stage" || exit 1
		LC_ALL=C tar --create --format=gnu --sort=name --mtime="@${epoch}" --owner=0 --group=0 --numeric-owner "$name" | gzip -n -9 >"$out"
	)
}
