# WP-RMX-R13 — Bundles and installers with sidecars

Ship each host's `remix`, `remix-engine` and tool bundle together: the CLI bundles, the Linux AppImage, the macOS tarballs and the Windows installer descriptor, assembled and checked in CI. Needs R10, R11 and R12 merged. Read [README.md](README.md) ("Packaging changes"), `docs/packaging.md`, `packaging/**`, `/home/scott/source/liminal-hq-labs/liminal-installer/SPEC.md` §4 (components: `files`, `required`, `default`, `path`) and §8 (plan operations), and `packaging/windows/installer/`.

## Finish line

1. **CLI bundles with sidecars** for the four platforms: `share/remix-builder/tools/` holds the host's tool bundle (unpacked), and `SHA256SUMS` covers every file; a `-notools` variant keeps today's layout for distribution packages. `packaging/cli/test.sh` checks the tools against `tools.json` and runs `remix --json doctor` with an empty `PATH`, requiring every tool's `source` to be `sidecar`.
2. **Receipts:** `remix build`'s `out/receipt.json` gains `tools` (`{name: {version, sha256, source}}`) from `remix-engine doctor --json` (additive under RMX-70); `docs/cli.md` documents it. This is the only `crates/remix-cli` change.
3. **AppImage:** the tool bundle under `usr/share/remix-builder/tools/`; `bin/10-remix.hook` sets nothing for the tools (the engine finds them beside itself through `../share`); size against RMX-267's budget, which the lead raises from the measurement.
4. **Windows installer** (`packaging/windows/installer/`): `components.toml` adds `remix-engine.exe` to `cli`; a required `tools-disc` component (`dist/{target}/tools/bin/*` minus QEMU, `tools.json`, `{install}/share/remix-builder/tools/`), an optional `tools-qemu` (`default = true`; QEMU, its DLLs and firmware), and `tools-licences` in `docs` (`tools/licences/**`, `tools/inventory.json`); `installer.toml` comment updated (the engine now ships); `liminst check -C packaging/windows` clean. When Liminal Installer can build an MSI on CI, a `Bundle (Windows)` job builds it, installs it silently on the runner (`liminal-engine install --headless` or `msiexec /qn`, whichever Liminal Installer documents then) and runs the smoke build from the installed copy.
5. **macOS:** a `.tar.gz` per architecture with the tools under `share/remix-builder/tools/`, every Mach-O ad hoc signed; `packaging/macos/README.md` states how to clear quarantine and that Developer ID signing and notarisation wait for the owner's decision (OPEN-QUESTIONS Q-MAC-SIGN).
6. **CI:** `Bundle (PLATFORM)` jobs (in a new `.github/workflows/bundles.yml`, on `workflow_dispatch` and on pull requests touching `packaging/**` or `tools/**`), each building twice and comparing, running `remix-licence` bundle mode, and the smoke build from the unpacked bundle with an empty `PATH`.
7. **Docs:** `docs/packaging.md` (the hosts table: what each host's bundle holds, sizes, what is proven where), `packaging/*/README.md`, `docs/engine.md` (the tools section).

## Owns

`packaging/**`, `.github/workflows/bundles.yml`, the receipt's `tools` field in `crates/remix-cli/src/build/receipt.rs` and its tests, `docs/packaging.md`, `docs/cli.md` (the receipt line).

## Must not touch

`crates/remix-engine/**`, `tools/sidecars.toml`, `crates/remix-licence/**` (R12's), `.github/workflows/ci.yml` (ask the lead to add the jobs to `CI result` once the owner accepts their cost).

## Budget

CLI bundle with the disc tools: under 40 MB compressed per host; QEMU's share and the final numbers set from R10 and R11's measurements. Windows MSI: the lead sets the budget from the measurement.

## Tests

The bundle jobs; `liminst check`; on this machine, the Linux bundle unpacked into an empty folder and a full `remix build --target v86` of `quill-tryme` with an empty `PATH`.

## Evidence

Each bundle's file list, sizes and `doctor` output; the local full build; in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R13/`. Not shown and stated: an MSI installed on a real Windows 10 or 11 machine, SmartScreen and Defender, a quarantined macOS download, a real test boot on either.

## Interfaces

**Exposes:** the bundles and installer descriptor. **Consumes:** R8's bundles, R10 and R11's tool bundles, R12's licence documents and checks.

## Estimate

4 to 6 builder-days.
