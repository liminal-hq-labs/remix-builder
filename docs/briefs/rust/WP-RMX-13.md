# WP-RMX-13 — Packaging

**Builder:** one Sonnet. **Estimate:** 2.5 builder-days (1 for the CLI bundle, 1.5 for the app packages). **Branch:** `build/wp-rmx-13-packaging`. **Starts after:** WP-RMX-7 and WP-RMX-20 (the engine zipapp) are merged for the CLI bundle; the app packages wait for WP-RMX-11 (and run after WP-RMX-12, which shares no file with them). **Runs beside:** WP-RMX-12. Read [README.md](README.md) first ("The engine boundary" and "The Quill contract" are binding), then [docs/packaging.md](../../packaging.md) and `AGENTS.md` "Shared CI images".

**Nothing is published.** Every package is a CI artefact (kept 7 days) or a local file under `/mnt/games/scratch/remix-builder/wp-rmx-13/`; no release, tag, upload or dispatch without the owner (RMX-17, RMX-26).

## Finish line

- **The CLI bundle** (the Quill-facing artefact), built in CI and locally by `packaging/cli/build.sh VERSION OUTDIR`: `remix-cli-<version>-x86_64-linux.tar.gz` holding
  - `bin/remix` (release, stripped, under 8 MB),
  - `share/remix-builder/remix-engine.pyz` and `remix-engine.pyz.sha256`, made by WP-RMX-20's `scripts/build-engine.sh` (never a copy of `engine/src`),
  - `share/remix-builder/errors/catalogue.toml` (the schema is embedded in `remix`, RMX-71),
  - `share/doc/remix-builder/` (`README.md`, `LICENSE-APACHE`, `LICENSE-MIT`, a `NOTICE` listing the bundled crates' licences from `cargo about` or an equivalent generated list, and `REQUIREMENTS.md`: Python 3.12 or later and the engine's apt packages on Ubuntu 24.04, from the engine's `doctor` list),
  - reproducible: sorted entries, `mtime` from `SOURCE_DATE_EPOCH` (the commit time), owner and group 0, `gzip -n`; two builds of one commit give the same SHA-256.
  - A `SHA256SUMS` beside the tarball.
- **The engine bundle check:** `remix doctor` verifies the bundled `remix-engine.pyz` against its `.sha256` and reports a mismatch as `tool.version` with the file named. This is the one change this package makes in a crate: a function at the end of `crates/remix-cli/src/engine.rs`, agreed with the lead (nobody else owns that file by then).
- **A CI job `bundle`** in `.github/workflows/ci.yml` (in the shared `ci-rust` image, pinned by digest like the others) that builds the CLI bundle, extracts it into a clean folder, runs `bin/remix --version`, `bin/remix --json doctor` (exit 0 or 3 both pass; the JSON must name the bundled engine root), and uploads the tarball as an artefact. Add it to `CI result`'s `needs` and keep the test that checks `needs` is complete passing.
- **The Linux app tarball and AppImage**, built **locally only** by `packaging/app/build.sh VERSION OUTDIR` (CI has no Lintel, RMX-1.2): `remix-builder-<version>-x86_64-linux.tar.gz` (the CLI bundle's tree plus `bin/remix-builder`, a `.desktop` file, the icon in hicolor sizes, an AppStream metainfo file) and `Remix_Builder-<version>-x86_64.AppImage` made with `appimagetool` (not installed: download a pinned release into `~/.cache/remix-builder/tools/` with its SHA-256 checked, never into the repository). The AppImage's `AppRun` sets `REMIX_ENGINE` to its bundled `remix-engine.pyz`.
- **The Windows MSI through Liminal Installer** (RMX-17, RMX-78): an `installer/` descriptor in `packaging/windows/installer/` checked with `liminst check` built from the local clone at `~/source/liminal-hq-labs/liminal-installer` (`cargo build --release -p li-cli` into this package's target folder). No MSI is built yet: Lintel's Windows app path and a Windows build engine (WP-RMX-16) do not exist; the descriptor installs the CLI and the app with Build disabled (RMX-78).
- **macOS:** nothing built. Lintel puts macOS out of scope (its UIK-5); a `.dmg` waits. `packaging/macos/README.md` says so in two lines.
- `docs/packaging.md` rewritten to what exists; `SPEC.md` "Hosts" updated; a decision row for the bundle layout (the local-only app packages and the MSI descriptor are RMX-78). `engine.toml` is WP-RMX-20's.

## Owns

`packaging/**`, the `bundle` job and its `needs` line in `.github/workflows/ci.yml`, the bundle check at the end of `crates/remix-cli/src/engine.rs`, `docs/packaging.md`.

## Must not touch

`engine/` and `engine.toml` (bundle WP-RMX-20's zipapp, never edit them), other crate code, `apps/remix-app/src` (if the app needs a change to find its bundled `remix` or engine, ask the lead), other CI jobs, any release or publish setting.

## Interfaces

- Install layout, which `remix` already searches (README "The engine boundary"): `<prefix>/bin/remix`, `<prefix>/bin/remix-builder`, `<prefix>/share/remix-builder/remix-engine.pyz`. The app finds `remix` beside its own executable.
- For Quill: the bundle's file name, its `SHA256SUMS` line, and `REQUIREMENTS.md` are the documented interface (README "The Quill contract"). Write a short `packaging/cli/QUILL.md` showing the workflow steps Quill would use (download by pinned SHA-256, extract, `remix --json doctor`, `remix --dir site/try-reactos/remix build --json` with `remix.target = "v86"`, then Quill's own `build-state.sh` on `out/v86/`), clearly marked as an example until the owner publishes a bundle, and pointing at `docs/quill.md` (WP-RMX-19) for the contract.

## Tests

- `packaging/cli/test.sh TARBALL`: extract into a temporary folder, run `--version` and `--json doctor`, check `remix-engine.pyz` against its `.sha256`, check the tarball's entries are sorted with `mtime` equal to `SOURCE_DATE_EPOCH`; build twice and compare SHA-256. Run in the `bundle` CI job and locally.
- `shellcheck` passes on every new script (CI's shell job covers `scripts/*.sh`; extend its glob to `packaging/**/*.sh` in the same job, the one other CI edit this package may make).
- Locally: the AppImage starts on Xvfb to the S1 frame and its `remix --json doctor` names the bundled engine.

## Budgets

CLI tarball under 12 MB; app tarball under 40 MB; AppImage under 45 MB. `remix` under 8 MB and `remix-builder` under 25 MB stripped (SPEC "Limits").

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-13/`: the bundles' listings and SHA-256 from two builds, the `doctor` JSON from the extracted bundle, a PNG of the AppImage's first frame, the `liminst check` output. Not verified: any Windows or macOS install, a real CI artefact download by Quill, a publish of anything.
