# Remix Builder app packages (Linux)

Built locally, never in CI: the app depends on Lintel by a path CI does not have (RMX-1.2). Nothing here is published or uploaded.

```sh
bash packaging/app/build.sh VERSION OUTDIR
```

needs the repository beside a Lintel clone, `rsvg-convert` and the Rust toolchain in `rust-toolchain.toml`. It writes into `OUTDIR`:

- `remix-builder-VERSION-x86_64-linux.tar.gz` — the CLI bundle's tree plus `bin/remix-builder`, `libexec/remix-builder/remix-builder` (the app itself), `share/applications/hq.liminal.RemixBuilder.desktop`, `share/metainfo/hq.liminal.RemixBuilder.metainfo.xml` and the icon in hicolor sizes (16 to 512 and scalable). Under 40 MB.
- `remix-cli-VERSION-x86_64-linux.tar.gz` — the CLI bundle (see `packaging/cli`).
- `SHA256SUMS` for both.
- `Remix_Builder-VERSION-x86_64.AppDir` — the same files under `usr/`, with `AppRun`, the desktop file and the icon at the root.

`bin/remix-builder` is a short script: the app runs `remix` from `$REMIX_BIN` or the path, so the script points `REMIX_BIN` at the `remix` beside it, then starts the real binary. `remix` finds `share/remix-builder/remix-engine.pyz` relative to itself.

## The AppImage

`appimagetool` is not part of the build and nothing downloads it. If it is on the path, `build.sh` makes `Remix_Builder-VERSION-x86_64.AppImage` (under 45 MB). Otherwise, to make it by hand:

1. Download a release of `appimagetool-x86_64.AppImage` from `https://github.com/AppImage/appimagetool/releases` into `~/.cache/remix-builder/tools/`, check its SHA-256 against the value the release publishes, and `chmod +x` it. Never put it in the repository.
2. Run it on the AppDir `build.sh` wrote. Add `--appimage-extract-and-run` if FUSE is not available:

   ```sh
   ARCH=x86_64 ~/.cache/remix-builder/tools/appimagetool-x86_64.AppImage OUTDIR/Remix_Builder-VERSION-x86_64.AppDir OUTDIR/Remix_Builder-VERSION-x86_64.AppImage
   ```

3. The image's `AppRun` sets `REMIX_ENGINE` to the bundled `remix-engine.pyz` and `REMIX_BIN` to the bundled `remix`. Check it with `./Remix_Builder-VERSION-x86_64.AppImage --version`.

The AppDir carries only the app's own files: it relies on the host's C library and graphics libraries (what `ldd usr/libexec/remix-builder/remix-builder` lists), and on the host's Python 3.12 and disc tools for builds. `linuxdeploy` would bundle the libraries; it is not used.
