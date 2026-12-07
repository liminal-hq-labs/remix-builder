# Remix Builder app packages (Linux)

Built locally, never in CI: the app depends on Lintel by a path CI does not have (RMX-1.2). Nothing here is published or uploaded.

```sh
bash packaging/app/build.sh VERSION OUTDIR
```

needs the repository beside a Lintel clone, `rsvg-convert` and the Rust toolchain in `rust-toolchain.toml`. It writes into `OUTDIR`:

- `remix-builder-VERSION-x86_64-linux.tar.gz` — the CLI bundle's tree plus `bin/remix-builder`, `libexec/remix-builder/remix-builder` (the app itself), `share/applications/hq.liminal.RemixBuilder.desktop`, `share/metainfo/hq.liminal.RemixBuilder.metainfo.xml` and the icon in hicolor sizes (16 to 512 and scalable). Under 40 MB.
- `remix-cli-VERSION-x86_64-linux.tar.gz` — the CLI bundle (see `packaging/cli`).
- `SHA256SUMS` for both.
- `Remix_Builder-VERSION-x86_64.AppDir` — the same files under `usr/`, with `AppRun`, the desktop file and the icon at the root (the plain AppDir; the AppImage is made by `build-appimage.sh`, below).

The window's application id is `hq.liminal.RemixBuilder`, the desktop file's name without `.desktop`: Wayland compositors match the window to the file (and so to its icon) by it, and `StartupWMClass` in the file carries the same id for X11 and the AppImage. The window also sets its own 128 pixel icon (`scripts/make-window-icon.sh` renders it from `remix-builder.svg`).

`bin/remix-builder` is a short script: the app runs `remix` from `$REMIX_BIN` or the path, so the script points `REMIX_BIN` at the `remix` beside it, then starts the real binary. `remix` finds `share/remix-builder/remix-engine.pyz` relative to itself.

## The AppImage

```sh
bash packaging/app/build-appimage.sh VERSION OUTDIR [APP_TARBALL]
```

takes the app tarball `build.sh` wrote (`OUTDIR/remix-builder-VERSION-x86_64-linux.tar.gz` unless a path is given) and writes `OUTDIR/Remix_Builder-VERSION-x86_64.AppImage` and its `.sha256` (about 13 MB, under the 45 MB budget). It needs Docker and network access; nothing else is installed on the host and nothing is published.

It follows Liminal HQ's AppImage route (`package-arch-appimage.yml` in `liminal-hq/.github`), because Tauri's own AppImage tooling does not bundle properly and the app is not a Tauri app anyway. `docker run` starts the pinned Arch container, `ghcr.io/pkgforge-dev/archlinux@sha256:f6fc7e14…` (the digest the shared workflow pins), and inside it the script:

1. does what `pkgforge-dev/anylinux-setup-action` (pinned by commit) does: installs `base-devel`, `git`, `xorg-server-xvfb`, `zsync` and friends, then fetches `quick-sharun`, `get-debloated-pkgs` and `make-aur-package` from pkgforge's `main`; adds Mesa with `get-debloated-pkgs --add-mesa --prefer-nano` as the shared workflow does;
2. assembles an AppDir from the tarball: the real `remix-builder` binary, `remix`, `share/remix-builder/remix-engine.pyz`, the desktop file, the icon and the AppStream metadata;
3. runs `quick-sharun` on the two binaries and on the windowing libraries the toolkit loads with `dlopen` (`libX11`, `libXcursor`, `libXi`, `libXrandr`, `libxcb`, `libxkbcommon`, the Wayland client libraries), which `ldd` cannot see;
4. adds `bin/10-remix.hook` (`remix.hook`), which `AppRun` sources: it sets `REMIX_BIN` and `REMIX_ENGINE` to the bundled copies unless the caller set them, as `launcher.sh` does for the tarball;
5. runs `quick-sharun --make-appimage` and `quick-sharun --test` (a start under Xvfb), and copies the image out.

**Host requirements, never bundled.** The engine and its tools are not in the image: Python 3.12 or later and the tools in `engine.toml` (`xorriso`, `mkisofs` or `genisoimage`, `gcab`, `cabextract`, `mtools`, `qemu-system-i386`, `zstd`) come from the host, and a test boot wants KVM. The app opens without them. If `python3` or the engine file is missing at start-up the hook prints a message on stderr saying so, and `remix doctor` lists what is missing. `remix` inside the image: `./Remix_Builder-VERSION-x86_64.AppImage remix --json doctor`.

**What is pinned.** The image digest and the setup action's commit are pinned. Arch's rolling repositories, pkgforge's debloated packages and `quick-sharun` itself are current at the time of the run, so a run can change without a change here. To bump the image, change it in `liminal-hq/.github` first and then in `build-appimage.sh`.

**Not byte for byte the same twice.** `quick-sharun` maps `/usr` paths to random names under `/tmp` and writes them into the binaries; the script fixes those names from the version (`_tmp_bin`, `_tmp_lib`, `_tmp_share`), so the files inside two images are the same (`diff -r` of the two extracted images finds nothing). The images themselves still differ by a few kilobytes at the end: `appimagetool` rewrites `.env` and the desktop file as it builds, and their modification time reaches the DwarFS metadata. A reproducible image would need that tool to honour `SOURCE_DATE_EPOCH`. Compare the extracted trees, not the image hashes.

**In CI.** `.github/workflows/appimage.yml` runs the same script on `workflow_dispatch`, taking the tarball from a release asset URL or an artifact of an earlier run, and uploads the AppImage for seven days. It cannot build the app (Lintel has no remote, RMX-1.2), it is not in `ci.yml` and `CI result` does not need it.

Run it by hand under a window system without FUSE with `--appimage-extract-and-run`, and with `LINTEL_RENDERER=cpu` where there is no GPU. The AppDir that `build.sh` writes is kept for inspection and for `appimagetool` users; the Docker route does not use it.
