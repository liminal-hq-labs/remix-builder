#!/usr/bin/env bash
# Builds the Remix Builder AppImage from the app tarball, inside the pinned Arch container Liminal HQ uses for AppImages.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
#   bash packaging/app/build-appimage.sh VERSION OUTDIR [APP_TARBALL]
#
# APP_TARBALL defaults to OUTDIR/remix-builder-VERSION-x86_64-linux.tar.gz, the file `packaging/app/build.sh` writes. Writes
# OUTDIR/Remix_Builder-VERSION-x86_64.AppImage and its SHA-256 beside it. Needs Docker (it pulls the container) and network access.
#
# The container and the setup are what liminal-hq/.github's `package-arch-appimage.yml` uses: the same image digest, and the
# `pkgforge-dev/anylinux-setup-action` commit's steps repeated as they are written there (packaging packages, then `quick-sharun`
# and its two sister scripts). `quick-sharun` is fetched from pkgforge's `main`, as the action does, so only the image and the setup commit are
# pinned; the rest is current at the time of the run, as in the shared workflow.
#
# Inside the AppImage: the app, `remix` and the engine zipapp, with the libraries they need. The engine's own tools (python3 3.12 or
# later, xorriso, QEMU and the rest of `engine.toml`) are host requirements and are never bundled; the AppImage says so at start-up
# when python3 or the engine is missing.

set -euo pipefail

# The pinned image: the digest in liminal-hq/.github's package-arch-appimage.yml. Bump it there first, then here.
image="ghcr.io/pkgforge-dev/archlinux@sha256:f6fc7e14b0612a355d7ab50efb3cc40010ba28e4766860bd238d313b308f190b"
# pkgforge-dev/anylinux-setup-action v1, the commit the shared workflow pins.
setup_commit="8872fabe63f9a00b35e25b2f46da62a05afc9a7d"
# What that commit's action.yml does inline: the packages below, then the three tools from pkgforge's `main`.
tools_url="https://raw.githubusercontent.com/pkgforge-dev/Anylinux-AppImages/refs/heads/main/useful-tools"
tools=/usr/local/bin
appid="hq.liminal.RemixBuilder"

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

log() {
	printf '\033[1;36m==> %s\033[0m\n' "$1" >&2
}

# Inside the container: everything from the setup to the tested AppImage.
inside() {
	local version="$1" tarball="$2" out="$3"
	log "Installing the AnyLinux tools (what the setup action at ${setup_commit:0:12} runs)"
	pacman -Syu --noconfirm curl wget >&2
	pacman-key --init >&2
	pacman -Syy --noconfirm archlinux-keyring >&2
	pacman -Syu --noconfirm base-devel git libx11 libxrandr libxss pulseaudio pulseaudio-alsa xorg-server-xvfb zsync >&2
	mkdir -p "$tools"
	local tool
	for tool in quick-sharun get-debloated-pkgs make-aur-package; do
		wget --retry-connrefused --tries=30 -q -O "$tools/$tool" "$tools_url/$tool.sh"
		chmod +x "$tools/$tool"
	done
	sha256sum "$tools"/* >&2
	# patchelf is in the image; the action's later versions install it by name, so this does too.
	pacman -S --noconfirm --needed patchelf >&2
	# -S --needed, never a second -Syu: it knocks patchelf out of the container (see the shared workflow's notes).
	# shellcheck disable=SC2086 # a space-separated package list
	pacman -S --noconfirm --needed libxcursor libxi libxkbcommon libxkbcommon-x11 libxcb libxrandr wayland ${EXTRA_PACMAN_PACKAGES:-} >&2
	# Mesa for the software renderer and the window-system libraries, as the shared workflow asks for them; glycin-mini stays out.
	get-debloated-pkgs --add-mesa --prefer-nano >&2

	log "Assembling the AppDir from the app tarball"
	local work=/tmp/remix-appimage
	rm -rf "$work"
	mkdir -p "$work/src"
	tar -xzf "$tarball" -C "$work/src" --strip-components=1
	local app="$work/AppDir"
	mkdir -p "$app/bin" "$app/share/remix-builder"
	install -m 755 "$work/src/libexec/remix-builder/remix-builder" "$app/bin/remix-builder"
	install -m 755 "$work/src/bin/remix" "$app/bin/remix"
	install -m 644 "$work/src/share/remix-builder/remix-engine.pyz" "$app/share/remix-builder/remix-engine.pyz"
	install -m 644 "$work/src/share/applications/$appid.desktop" "$work/$appid.desktop"
	install -m 644 "$work/src/share/icons/hicolor/256x256/apps/remix-builder.png" "$work/remix-builder.png"
	mkdir -p "$app/share/metainfo"
	install -m 644 "$work/src/share/metainfo/$appid.metainfo.xml" "$app/share/metainfo/$appid.metainfo.xml"

	cd "$work"
	# quick-sharun maps /usr paths to random names under /tmp, and writes them into the binaries; fixed names, derived from the
	# version, keep the files the same on every run and still differ between versions (two versions run side by side must not share
	# a link). The image is still not byte for byte the same: appimagetool rewrites `.env` and the desktop file as it builds, and
	# the time it gives them lands in the image's metadata.
	local id
	id="$(printf '%s' "$version" | sha256sum | tr -dc '[:lower:]' | head -c 11)"
	export _tmp_bin="${id:0:3}" _tmp_lib="${id:3:3}" _tmp_share="${id:6:5}"
	export APPDIR="$app" OUTPATH="$work/dist" VERSION="$version" MAIN_BIN=remix-builder
	export DESKTOP="$work/$appid.desktop" ICON="$work/remix-builder.png"
	# The windowing libraries are loaded at run time (winit uses dlopen), so ldd cannot see them: they are passed by name.
	local lib libs=()
	for lib in libX11.so.6 libX11-xcb.so.1 libXcursor.so.1 libXi.so.6 libXrandr.so.2 libxcb.so.1 libxkbcommon.so.0 \
		libxkbcommon-x11.so.0 libwayland-client.so.0 libwayland-cursor.so.0; do
		libs+=("/usr/lib/$lib")
	done
	log "Deploying the libraries with quick-sharun"
	quick-sharun "$app/bin/remix-builder" "$app/bin/remix" "${libs[@]}" >&2
	# The AppImage's own hook: points the app at the bundled `remix` and engine and says what the host must supply. quick-sharun
	# sources every bin/*.hook from its AppRun.
	install -m 644 "$here/remix.hook" "$app/bin/10-remix.hook"
	log "Building the AppImage"
	quick-sharun --make-appimage >&2
	local built
	built="$(find "$work/dist" -maxdepth 1 -name '*.AppImage' | head -1)"
	[ -n "$built" ] || {
		echo "build-appimage.sh: quick-sharun made no AppImage" >&2
		exit 1
	}
	log "Testing the AppImage"
	quick-sharun --test "$built" >&2
	install -m 755 "$built" "$out/Remix_Builder-${version}-x86_64.AppImage"
	if [ -n "${HOST_UID:-}" ]; then
		chown "$HOST_UID:${HOST_GID:-$HOST_UID}" "$out/Remix_Builder-${version}-x86_64.AppImage"
	fi
}

if [ "${1:-}" = "--inside" ]; then
	shift
	inside "$@"
	exit 0
fi

if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
	echo "usage: build-appimage.sh VERSION OUTDIR [APP_TARBALL]" >&2
	exit 2
fi
version="$1"
mkdir -p "$2"
outdir="$(cd "$2" && pwd)"
tarball="${3:-$outdir/remix-builder-${version}-x86_64-linux.tar.gz}"
[ -f "$tarball" ] || {
	echo "build-appimage.sh: no app tarball at $tarball (packaging/app/build.sh writes it)" >&2
	exit 1
}
tarball="$(cd "$(dirname "$tarball")" && pwd)/$(basename "$tarball")"
command -v docker >/dev/null || {
	echo "build-appimage.sh: Docker is needed" >&2
	exit 1
}

log "Pulling $image"
docker pull "$image" >&2

# The script and the tarball go in read-only; only OUTDIR is writable.
log "Running the build in the container"
docker run --rm \
	-e "HOST_UID=$(id -u)" -e "HOST_GID=$(id -g)" -e EXTRA_PACMAN_PACKAGES \
	-e "SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(git -C "$here" log -1 --format=%ct 2>/dev/null || echo 1)}" \
	-v "$here:/pkg:ro" -v "$tarball:/in/app.tar.gz:ro" -v "$outdir:/out" \
	"$image" bash /pkg/build-appimage.sh --inside "$version" /in/app.tar.gz /out

appimage="$outdir/Remix_Builder-${version}-x86_64.AppImage"
(cd "$outdir" && sha256sum "$(basename "$appimage")" >"$(basename "$appimage").sha256")
echo "built $appimage ($(wc -c <"$appimage") bytes)"
cat "$appimage.sha256"
