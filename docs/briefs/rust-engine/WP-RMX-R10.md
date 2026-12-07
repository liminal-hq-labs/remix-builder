# WP-RMX-R10 — Sidecar tools for Linux and macOS

Build the engine's external tools from pinned sources into a relocatable, checked tool bundle per host, so a Linux or macOS user installs nothing by hand. Needs R8 merged (the engine runs natively and finds `tools/`, R1). Read [README.md](README.md) ("Tool discovery and sidecars", "Where each sidecar comes from", "macOS specifics", "Honest limits of QEMU off Linux"), WP-RMX-R0's `TOOL-SURVEY.md` and `engine.toml`.

## Finish line

1. **`tools/sidecars.toml`**: one table per tool (`xorriso`, `mkisofs` from cdrtools or the owner's chosen writer, `gcab` with GLib, `cabextract` with libmspack, `mtools`, `zstd`, `qemu-system-i386`, and `qemu-img` only if R6 kept it): upstream source URL, version, SHA-256, licence (SPDX), copyright line, licence-file paths inside the archive, configure flags per platform, and the libraries it brings (each with its own URL, version, SHA-256 and licence). Versions equal `engine.toml` `[tools]`.
2. **`scripts/build-sidecars.sh PLATFORM OUT`** for `x86_64-linux`, `aarch64-macos`, `x86_64-macos`: downloads and checks every archive (only here, in CI or by a developer, never at run time), builds into a fixed prefix with `SOURCE_DATE_EPOCH`, links small tools statically where the build supports it, strips, on macOS rewrites install names to `@executable_path/../lib` with `install_name_tool` and re-signs ad hoc (QEMU with the `com.apple.security.hypervisor` entitlement on `x86_64-macos`), copies only the firmware the `pc` machine with `-vga std`, `-nic none` and AC'97 loads, writes `tools.json` (README's shape) and packs `remix-tools-VERSION-PLATFORM.tar.gz` reproducibly (sorted, owner 0, fixed times, `gzip -n`).
3. **QEMU minimal build:** `--target-list=i386-softmmu`, without the features the engine does not use (GUI back ends, network back ends, USB, audio back ends other than a null one if AC'97 emulation allows it, tools other than `qemu-img` if kept); the engine's real command line (`vm.py`'s) boots the synthetic test with `fake` replaced by the real binary to the point of the monitor answering, and `remix-verify` on the proxy disc passes with it on this machine (KVM).
4. **CI:** `Sidecars (PLATFORM)` jobs on `ubuntu-24.04` (in a plain container, not the CI image, so nothing leaks from it), `macos-latest`, `macos-15-intel`, building twice and comparing; then running `remix-engine doctor --json` with `PATH` emptied of the tools and `REMIX_TOOLS_DIR` unset (the bundle placed beside the binary) and the synthetic `remix build` smoke. Uploaded as seven-day artefacts. Not added to `CI result`'s `needs` until the owner accepts the build time; they run on pull requests that touch `tools/**` and on `workflow_dispatch`.
5. **Measured sizes** per tool and platform (installed and compressed) written into `tools/README.md`, with the budget the lead sets from them.

## Owns

`tools/sidecars.toml`, `tools/README.md`, `scripts/build-sidecars.sh` and any helper under `scripts/sidecars/`, the `Sidecars` jobs (a new workflow file `.github/workflows/sidecars.yml`, so `ci.yml` is not touched), `engine.toml` `[tools]` (versions only).

## Must not touch

`crates/**` (discovery is R1's; a change is asked of the lead), `packaging/**` (R13), the licence documents (R12), Windows (R11).

## Budget

Each job under 60 minutes with a cache of the downloaded archives (keyed by `sidecars.toml`'s hash). The disc tools under 25 MB installed per platform; QEMU's budget set from the measurement, target under 60 MB installed.

## Tests

`shellcheck`; the twice-and-compare step; `doctor` naming `source: sidecar` for every tool; the smoke build; on this machine, `remix-verify` and `remix-image` on `quill-tryme` with only sidecars on the path, outputs equal to R7's.

## Evidence

Sizes, `doctor` output and the local KVM run, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R10/`; not shown: a quarantined download on a Mac (Gatekeeper), HVF speed, TCG speed on Apple silicon (the owner's machines).

## Interfaces

**Exposes:** `remix-tools-VERSION-PLATFORM.tar.gz` with `tools.json`, the pins R12 turns into an inventory. **Consumes:** R0's findings, R1's discovery order.

## Estimate

5 to 7 builder-days.
