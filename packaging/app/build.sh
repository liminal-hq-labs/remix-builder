#!/usr/bin/env bash
# Builds the Linux app packages locally: the tarball, and an AppDir ready for appimagetool.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
#   bash packaging/app/build.sh VERSION OUTDIR
#
# Writes OUTDIR/remix-builder-VERSION-x86_64-linux.tar.gz (the CLI bundle's tree plus `bin/remix-builder`, a desktop file, the icon in
# hicolor sizes and AppStream metadata), OUTDIR/remix-cli-VERSION-x86_64-linux.tar.gz, `SHA256SUMS` for both, and
# OUTDIR/Remix_Builder-VERSION-x86_64.AppDir. Local only: the app depends on Lintel by a path CI does not have (RMX-1.2), so it
# needs a Lintel clone beside this repository. If `appimagetool` is on the path a plain AppImage is made too; the real one is made by `build-appimage.sh`, and `README.md`
# here says how. Needs `rsvg-convert` for the icon sizes. Nothing is published.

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
name="remix-builder-${version}-x86_64-linux"
appdir_name="Remix_Builder-${version}-x86_64"
app_budget=$((25 * 1000 * 1000))
tarball_budget=$((40 * 1000 * 1000))
appimage_budget=$((45 * 1000 * 1000))
sizes="16 32 48 64 128 256 512"
appid="hq.liminal.RemixBuilder"

command -v rsvg-convert >/dev/null || {
	echo "build.sh: rsvg-convert is needed for the icon sizes" >&2
	exit 1
}

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

# The CLI bundle first: the app package is its tree plus the app.
target="${CARGO_TARGET_DIR:-$root/target}"
# The app reports the packaged version (`--version`, the About window), not the crate's.
REMIX_BUILDER_VERSION="$version" RUSTFLAGS="$(pkg_rustflags)" cargo build --release --locked --manifest-path "$root/apps/remix-app/Cargo.toml" >&2
app="$target/release/remix-builder"
[ -x "$app" ] || {
	echo "build.sh: no release binary at $app" >&2
	exit 1
}
# A packaged build never carries the drive interface (RMX-341).
bash "$root/scripts/check-no-drive.sh" "$app" >&2
if [ "$(wc -c <"$app")" -ge "$app_budget" ]; then
	echo "build.sh: remix-builder is $(wc -c <"$app") bytes; the budget is under $app_budget" >&2
	exit 1
fi
bash "$here/../cli/build.sh" "$version" "$work/cli" >&2
tar -xzf "$work/cli/remix-cli-${version}-x86_64-linux.tar.gz" -C "$work"
mkdir "$work/stage"
mv "$work/remix-cli-${version}-x86_64-linux" "$work/stage/$name"
tree="$work/stage/$name"

# The app: the real binary under libexec, the launcher that points it at the bundled `remix` as bin/remix-builder.
mkdir -p "$tree/libexec/remix-builder"
install -m 755 "$app" "$tree/libexec/remix-builder/remix-builder"
install -m 755 "$here/launcher.sh" "$tree/bin/remix-builder"

# The desktop file, AppStream metadata and icons.
date="$(date -u -d "@$epoch" +%Y-%m-%d)"
share="$tree/share"
mkdir -p "$share/applications" "$share/metainfo"
install -m 644 "$here/$appid.desktop" "$share/applications/$appid.desktop"
sed -e "s/@VERSION@/$version/" -e "s/@DATE@/$date/" "$here/$appid.metainfo.xml" >"$share/metainfo/$appid.metainfo.xml"
for size in $sizes; do
	mkdir -p "$share/icons/hicolor/${size}x${size}/apps"
	rsvg-convert --width "$size" --height "$size" "$here/remix-builder.svg" -o "$share/icons/hicolor/${size}x${size}/apps/remix-builder.png"
done
mkdir -p "$share/icons/hicolor/scalable/apps"
install -m 644 "$here/remix-builder.svg" "$share/icons/hicolor/scalable/apps/remix-builder.svg"

# The AppDir is the same tree under usr/, with the files appimagetool wants at its root. Made before the tree is packed so both hold
# the same bytes.
appdir="$work/$appdir_name.AppDir"
mkdir -p "$appdir/usr"
cp -a "$tree/bin" "$tree/libexec" "$tree/share" "$appdir/usr/"
install -m 755 "$here/AppRun" "$appdir/AppRun"
install -m 644 "$share/applications/$appid.desktop" "$appdir/$appid.desktop"
install -m 644 "$share/icons/hicolor/256x256/apps/remix-builder.png" "$appdir/remix-builder.png"
cp "$appdir/remix-builder.png" "$appdir/.DirIcon"

pkg_tarball "$work/stage" "$name" "$outdir/$name.tar.gz" "$epoch"
cp "$work/cli/remix-cli-${version}-x86_64-linux.tar.gz" "$outdir/"
rm -rf "$outdir/$appdir_name.AppDir"
cp -a "$appdir" "$outdir/$appdir_name.AppDir"

size="$(wc -c <"$outdir/$name.tar.gz")"
if [ "$size" -ge "$tarball_budget" ]; then
	echo "build.sh: $name.tar.gz is $size bytes; the budget is under $tarball_budget" >&2
	exit 1
fi

if command -v appimagetool >/dev/null; then
	rm -f "$outdir/$appdir_name.AppImage"
	ARCH=x86_64 SOURCE_DATE_EPOCH="$epoch" appimagetool "$outdir/$appdir_name.AppDir" "$outdir/$appdir_name.AppImage" >&2
	if [ "$(wc -c <"$outdir/$appdir_name.AppImage")" -ge "$appimage_budget" ]; then
		echo "build.sh: the AppImage is over $appimage_budget bytes" >&2
		exit 1
	fi
else
	echo "build.sh: no AppImage here; packaging/app/build-appimage.sh makes it from the tarball (see packaging/app/README.md)" >&2
fi

(cd "$outdir" && sha256sum "$name.tar.gz" "remix-cli-${version}-x86_64-linux.tar.gz" >SHA256SUMS)
echo "built $outdir/$name.tar.gz ($size bytes; remix-builder $(wc -c <"$app") bytes)"
cat "$outdir/SHA256SUMS"
