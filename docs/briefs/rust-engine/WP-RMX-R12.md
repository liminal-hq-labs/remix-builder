# WP-RMX-R12 — Sidecar licensing

Make every shipped tool and library a licence-inventory component with its texts and pinned sources, check the result with `remix-licence`, and show it in the app. Needs R10 merged (R11's entries are added as they land). Read [README.md](README.md) ("Licensing the sidecars"), `docs/licences.md`, [INTERFACES.md](../engine/INTERFACES.md) (`inventory.json`, `sources.json`), `crates/remix-licence/src/`, `crates/remix-sources/src/`, `tools/sidecars.toml`.

## Finish line

1. **Generated documents** in each tool bundle, written by `scripts/build-sidecars.sh` from `tools/sidecars.toml` (a small addition to R10's script, coordinated with the lead): `tools/inventory.json` in the `inventory.json` shape (`from: "table"`, one component per tool and per bundled library, `origin: "host-tool"`, `licence` as SPDX, `licence_texts`, `copyright`, `source` the upstream URL, `paths` globs over `tools/bin/**` and `tools/lib/**`, `declared: true`), `tools/sources.json` in the `sources.json` shape (every archive with `sha256` and `size`, `fetchable: true`), and `tools/licences/<component>/` with the texts copied from each source archive.
2. **The source tarball** `remix-tools-src-VERSION.tar`: every source archive the bundles were built from, `tools/sidecars.toml`, `scripts/build-sidecars.sh` and its helpers, assembled with `remix-sources`' `folder_tar` (reproducible ustar); a CI artefact beside the bundles, and published with them whenever they are (never without the owner).
3. **`remix-licence` bundle mode:** `remix_licence::check_tools(dir)` (and `remix licences check --tools DIR`): every file under `tools/` belongs to exactly one component; every component has its licence texts present; every component's source is in `sources.json` with a SHA-256; GPL and LGPL components have their source in the source tarball when it is given (`--sources TAR`). Codes `LIC-TEXT`, `LIC-UNKNOWN`, `LIC-SOURCE` reused. `remix-licence` still depends on no engine code (the `cargo metadata` test from the README).
4. **INTERFACES.md:** `origin` gains `host-tool`, with a sentence that it appears only in a bundle's `tools/inventory.json`, never in a remix's.
5. **The app:** the licence screens (`apps/remix-app`, local build only) list the sidecars from `tools/inventory.json` under "Bundled tools", with each licence and source link; a one-line catalogue string per heading. `remix licences` prints the same with `--tools`.
6. **The cdrtools question** answered by the owner before `mkisofs` is listed (OPEN-QUESTIONS Q-CDRTOOLS); until then the bundle uses the default the owner took.

## Owns

`crates/remix-licence/src/tools.rs` (new) and its tests, the `--tools` option in `crates/remix-cli/src/cmd/licences/`, the inventory and sources generation in `scripts/sidecars/`, `apps/remix-app` licence screen code for the bundled tools, `docs/licences.md` (a "Bundled tools" section), the `origin` line of INTERFACES.md.

## Must not touch

`crates/remix-engine/**`, `tools/sidecars.toml` pins (R10, R11), `packaging/**` (R13).

## Budget

About 800 lines of Rust. The check under one second on a bundle.

## Tests

Unit tests for `check_tools` on a fixture bundle (good, a stray file, a missing text, an unpinned source); CI runs it on each host's bundle; the app's screen checked by a Lintel golden locally.

## Evidence

A bundle's check output and a screenshot of the app's list, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R12/`; not shown: legal review (this is not legal advice, and the owner decides whether one is needed).

## Interfaces

**Exposes:** `tools/inventory.json`, `tools/sources.json`, `check_tools`, the source tarball. **Consumes:** R10 and R11's pins.

## Estimate

3 to 4 builder-days.
