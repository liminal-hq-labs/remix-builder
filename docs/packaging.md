# Packaging and hosts

Which hosts build, run and test-boot a remix, and how the app ships. Lintel's actual state is in [lintel.md](lintel.md). Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

| Host | App | Engine (`remix build`) | Test boot |
|---|---|---|---|
| Linux x86_64 | yes: a tarball (built), and an AppImage (built with Docker from the app tarball, [below](#the-linux-app-packages)): the image holds the app, `remix`, the engine zipapp and their libraries, not the host tools in the next column | **yes**: Python 3.12 or later and the tools in `engine.toml` (`xorriso 1.5.8`, `mkisofs 3.02a09` or `genisoimage 1.1.11`, `gcab 1.6`, `cabextract 1.11`, `mtools 4`, `qemu-system-i386 11`, `zstd 1.5`), all apt packages on Ubuntu 24.04: `apt install xorriso genisoimage gcab cabextract mtools qemu-system-x86 qemu-utils zstd` (bundled as `REQUIREMENTS.md`) | yes with KVM; without KVM the install takes hours (Quill's QAGRR workflow note), so the app offers build without test boot |
| Windows 10 and 11 | after the toolkit's Windows platform package (Lintel WP-UIK-15, its wave 7): an MSI through Liminal Installer; the descriptor is checked, no MSI is built (RMX-78) | **`remix` builds, lints and tests** on `windows-latest` (CI, a 7-day `remix-windows-x86_64` artefact): the editing, licence, preview and check commands. `remix build` does not run: the Python engine imports POSIX-only modules (`fcntl`, `resource`) and the build driver signals process groups. Later, through WSL 2: the app runs `wsl.exe --exec remix build --events` in a pinned distribution. Not verified | only where WSL 2 exposes KVM (nested virtualisation on Windows 11); not verified |
| macOS (Apple silicon and Intel) | later: the toolkit plan puts macOS out of scope for v0 (Lintel UIK-5), so an unsigned `.app` in a `.dmg` waits for it | **`remix` builds, lints and tests** on `macos-latest` (arm64, reported but not required) and `macos-15-intel` (x86_64, required) (CI, 7-day `remix-macos-aarch64` and `remix-macos-x86_64` artefacts), including the cancel tests against the fake engine. The engine is **partly** supported: with Homebrew `xorriso cdrtools gcab cabextract mtools zstd`, about 530 of its roughly 650 tests pass on macOS (probe, schema, recipe, kit, inventory, hashing and the ISO reader and writer) and CI runs those. `remix build`, trim, image and the test boot do not work yet: the engine calls GNU `cp` flags, Linux-only `fcntl.F_OFD_SETLK`, `RLIMIT_AS` (which macOS rejects) and GNU tools in `scripts/build-engine.sh`. Otherwise, a pinned Linux container (RMX-16) | QEMU without KVM: x86 is emulated on Apple silicon and slow; Intel Macs could use HVF; not verified |

What works only on Linux first: everything that builds, and the app itself while the toolkit is Linux-only. Once the app runs on Windows (and later macOS) it opens, edits, checks the licence package and previews there, because those are Rust and need no engine; Build is disabled with the reason until the WSL or container engine package lands. The `remix` CLI's editing, licence and preview commands build for all three today, since they need no toolkit.

## What exists

Everything lives in `packaging/`. Nothing is published, tagged, released or uploaded; every package is a seven-day CI artefact or a local file (RMX-17, RMX-26).

| Package | Made by | Where | Budget |
|---|---|---|---|
| CLI bundle `remix-cli-VERSION-x86_64-linux.tar.gz` with `SHA256SUMS` | `packaging/cli/build.sh VERSION OUTDIR` | CI job `CLI bundle`, and locally | tarball under 12 MB, `remix` under 8 MB |
| Linux app tarball `remix-builder-VERSION-x86_64-linux.tar.gz` and the AppDir | `packaging/app/build.sh VERSION OUTDIR` | locally only: the app needs Lintel by path, which CI does not have (RMX-1.2) | tarball under 40 MB, `remix-builder` under 25 MB |
| AppImage `Remix_Builder-VERSION-x86_64.AppImage` with its `.sha256` | `packaging/app/build-appimage.sh VERSION OUTDIR`: `quick-sharun` in Liminal HQ's pinned Arch container, run with Docker | locally (13 MB measured); `appimage.yml` runs the same script on dispatch from a given tarball, never on its own (RMX-1.2, RMX-267 to RMX-270) | under 45 MB |
| Windows MSI | Liminal Installer, on `packaging/windows/installer/` | not built; `liminst check` passes the descriptor | none |
| macOS `.dmg` | nothing | not built (Lintel's UIK-5) | none |

## The CLI bundle

The Quill-facing artefact. Its layout is the one `remix` already searches:

```text
remix-cli-VERSION-x86_64-linux/
  bin/remix
  share/remix-builder/remix-engine.pyz        (+ .sha256)
  share/remix-builder/engine.toml
  share/remix-builder/errors/catalogue.toml
  share/doc/remix-builder/                    README.md, REQUIREMENTS.md, QUILL.md, NOTICE, LICENSE-APACHE, LICENSE-MIT
```

- **The engine is the zipapp** `scripts/build-engine.sh` makes, never a copy of `engine/src` ([engine.md](engine.md#packaging)). It is its own source: unzip it to read the Python. The repository tag the commit in `remix-engine --version` names is the corresponding source, along with `engine.toml` and the script, which rebuild the same bytes.
- **Reproducible.** Entries sorted, every date the commit time (`SOURCE_DATE_EPOCH` overrides), owner and group 0, modes 755 or 644, `gzip -n`. `remix` is built with `--locked` and with the checkout and cargo folders remapped out of its strings, so two builds of one commit give one SHA-256, from any checkout path. `packaging/cli/test.sh --twice VERSION` builds twice and compares; CI runs it.
- **`NOTICE`** lists every crate compiled into `remix` with its declared licence, from `cargo metadata` (`packaging/cli/notice.py`); `cargo about` is not used.
- **Checked on every build.** `packaging/cli/test.sh TARBALL` checks the tarball's form, unpacks it in a clean folder, checks the engine against its `.sha256`, runs `bin/remix --version` and `bin/remix --json doctor` (exit 0 or 3) with `REMIX_ENGINE` unset, and requires the JSON to name the bundle's own engine.
- **Damage shows in `remix doctor`.** When the engine found is a `.pyz` with a `.sha256` beside it and the bytes do not match, `doctor` marks the engine a problem and warns `tool.version`, naming the file with both hashes. A checkout or a hand-placed engine with no `.sha256` is not checked.
- **For Quill** the bundle's file name, its `SHA256SUMS` line and `REQUIREMENTS.md` are the interface ([quill.md](quill.md)); `packaging/cli/QUILL.md` is an example workflow, marked as one until the owner publishes a bundle. The bundle is pinned by SHA-256, never by name.
- **Needs on the host:** Python 3.12 or later and the disc tools of `REQUIREMENTS.md`; the bundle carries no interpreter and no tool.

## The Linux app packages

`packaging/app/build.sh VERSION OUTDIR` (details in `packaging/app/README.md`). The app tarball is the CLI bundle's tree plus `libexec/remix-builder/remix-builder` (the app), `bin/remix-builder`, a desktop file, hicolor icons from `packaging/app/remix-builder.svg` and AppStream metadata (`hq.liminal.RemixBuilder`). The app runs `remix` from `$REMIX_BIN` or the path, so `bin/remix-builder` is a short launcher that points `REMIX_BIN` at the `remix` beside it; `remix` then finds the engine relative to itself. The AppDir is the same tree under `usr/` with an `AppRun` that sets `REMIX_ENGINE` and `REMIX_BIN` to its bundled files. The AppImage is made by `packaging/app/build-appimage.sh VERSION OUTDIR`, which runs `quick-sharun` inside the pinned `ghcr.io/pkgforge-dev/archlinux` container, the route `liminal-hq/.github` uses (Tauri's own AppImage tooling does not bundle properly, and this is not a Tauri app). The image carries the app, `remix`, `remix-engine.pyz`, the windowing libraries and the AppStream data, and its `AppRun` hook sets `REMIX_BIN` and `REMIX_ENGINE` to the bundled files. It does not carry Python, `xorriso`, QEMU or the other tools in `engine.toml`: they are host requirements, and the hook says so on stderr when `python3` or the engine is missing. `appimage.yml` runs the same script on `workflow_dispatch` from a tarball URL or an earlier run's artifact, because CI cannot build the app. The binary links only the C library; the window system libraries load at run time from the host.

## Windows and macOS

CI builds the root workspace (`crates/*`) on both: `Clippy`, `Tests` and `Build` jobs per host (`Clippy (macOS x86_64)`, `Tests (Windows)`, `Build (macOS x86_64)` and so on) and `Engine tests (macOS x86_64)`, all required through `CI result`. The Apple silicon jobs (`Clippy (macOS arm64)`, `Tests (macOS arm64)`, `Build (macOS arm64)` and `Engine tests (macOS arm64)`) run on every pull request and show their result, but `CI result` does not need them: the hosted arm64 runners often drop a job ("job was not acquired by Runner of type hosted"), and a dropped job would block every merge (`docs/briefs/rust-engine/ARM64-NONGATING-DECISION-ROWS.md`). Each `Build` job makes `remix` in release mode, runs `--version` and `--help`, and uploads the binary with a `SHA256SUMS` file for seven days (`remix-macos-aarch64`, `remix-macos-x86_64`, `remix-windows-x86_64`). The binaries are not signed or notarised, and nothing is published. What is compiled out, and printed, on a host that lacks it:

- **Windows:** the two test files that drive the fake engine (`tests/build.rs`, `tests/verify.rs`: Python, signals and process groups) are Unix-only, and `tests/hosts.rs` prints why; the symlink, hard-link and file-mode tests are Unix-only; the schema test, which runs the engine, says it is skipped. The safe-path check cannot see a hard link to the base disc there (the standard library has no file identity), so that one rule is Unix-only; the path and symlink-resolution rules apply everywhere. The work folder defaults to `%LOCALAPPDATA%\remix-builder`, the home folder to `%USERPROFILE%`, and `remix` stops a child with `TerminateProcess` and `taskkill /T`.
- **macOS:** everything in the crates runs. Without `waitid` and `WNOWAIT` the build driver reaps the engine before it ends the group, which is safe because a group id stays valid while any member runs.

`packaging/windows/installer/` is a Liminal Installer project for a per-user MSI (app, `remix.exe` on the path, licence texts, a Start menu shortcut). `liminst check -C packaging/windows` passes with two warnings for the payload the Windows build has not produced. It installs no engine, so Build is disabled with the reason (RMX-78). `packaging/macos/README.md` says nothing is built.

## The engine package

The engine ships as `remix-engine.pyz`, one reproducible zipapp made by `scripts/build-engine.sh` ([engine.md](engine.md#packaging)); its `.sha256` sits beside it. It needs Python 3.12 or later and nothing else of its own. The CLI bundle and the Linux app packages carry it at `share/remix-builder/remix-engine.pyz`, which is where `remix` looks after `$REMIX_ENGINE` and the file beside its own binary; Quill and the app's packages pin it by its SHA-256, the value in `remix-engine.pyz.sha256`.

## Against the toolkit plan

The sibling plan (`~/Documents/Liminal HQ/Rust UI toolkit/PLAN.md`, read after this plan was drafted) names the toolkit **Lintel** (`~/source/liminal-hq-labs/lintel`, local first), builds it on winit, parley, AccessKit and vello_cpu with softbuffer, falls back to egui and eframe 0.38, and says the remix builder can start against it after its wave 5 (window chrome, form controls, menus) with rough screens until wave 6 (lists, progress and log view, dialogs and file picker). Its spike is WP-UIK-0, about 2 builder-days; the widget set about 25 to 35 more. Consequences here:

- WP-RMX-10 starts after Lintel wave 5, WP-RMX-11 after wave 6 (the log view is WP-UIK-12). The CLI path to the first demo does not wait for either.
- Lintel v0 is Linux (Wayland and X11), Windows in its wave 7, macOS out of scope (its UIK-5), so the app ships on Linux first (section 7).
- Its first widget set covers most of [app-screens.md](app-screens.md)'s list. Gaps to raise with the toolkit lead: a **tree view with sizes** (the "Show changes" file diff), **tables with columns** (its List is virtualised and multi-select, columns not stated), an **image view** with scaling and alt text (thumbnails, preview, screenshots), and **find in the log view** (its plan says "later"; this plan needs it in WP-RMX-11). Until they land, the diff shows as an indented list, tables as lists with fixed columns, and find waits.
- Its harness (`lintel-test`: scripted input, PNG goldens at 1× and 2×, accessibility dump goldens, `LINTEL_UPDATE_GOLDEN=1`) is the one the screenshot gates in section 8 use; its `Proxy<Msg>` is how the app streams `remix build` events to the UI thread.
- If the owner takes the toolkit's egui fallback, the app's screens are re-cut on it; `remix-model`, the CLI, the checker and the preview are unaffected.
