# WP-RMX-R7 — `remix-image`: the `v86` image

Port the `v86` image build so `remix-image` writes what Quill consumes, byte-compatible. Needs WP-RMX-R6 merged; uses R5's stage when it has landed, else the oracle's. Read `docs/v86.md`, `docs/quill.md` (the contract), [INTERFACES.md](../engine/INTERFACES.md) ("The `v86` output"), and `image/*.py`, `commands/remix_image.py`, `engine/tests/fixtures/quill-reader/quill_reader.py`.

## Finish line

1. `image::fatwalk`, `image::hivenormal`, `image::normalform` (normal form 1, the fixed epoch, the FAT dates), `image::partition`, `image::zerofree` (zeroing free clusters; then making the image sparse by rewriting it with holes in Rust instead of `fallocate --dig-holes`, so it works on every host; on Windows the file is not sparse, which costs disk, not bytes), `image::coldboot` (the frame comparison and power-off wait, injected timing), `image::build` (install through R6's stages, cold boot, normal form, parts; `copy_sparse` in Rust; `engine_commit` from `build.rs`).
2. `image::parts`: chunks read in order, the all-zero shortcut, each chunk compressed by the `zstd` tool (`-LEVEL [--ultra] -T1 -q -c`) on a scoped worker pool sized as `workers_for` does, parts written in order, `parts/manifest.json` with `indent=1`, key order as INTERFACES shows and no trailing newline; the parts digest check.
3. `remix-image --dir --kit --build --out [--extra K=V]... [--keep-image] [--allow-tcg] [--timeout] [--shots DIR] [--events FD]`: the four stages, `build-manifest.json` (canonical; `built` the one wall-clock field), `image.json`, the `--extra` rules (`[a-z0-9_]+`, printable ASCII up to 200 characters, no repeats, `key.invalid`).
4. Differential cases `r7-*.toml` against `fake-qemu` and a prepared FAT image: everything but `built` and timings equal; `quill_reader.py` run on the Rust output passes (Linux job).
5. One real build of `quill-tryme` on this machine with KVM from each engine: `image.json` `sha256` and `parts/manifest.json` equal (the normal form makes the install's timing irrelevant; if they differ, the lead is told with the first differing cluster before anything else is done).

## Owns

`src/image/*.rs`, `src/commands/remix_image.rs`, `tests/diff/r7-*.toml`.

## Must not touch

`lib.rs`, `cli.rs`, `Cargo.toml`, `src/vm/*` (R6's), `engine/`, `scripts/build-v86.sh` (R8's).

## Budget

About 1,800 lines. Parts writing at least as fast as Python's on this machine; memory under the cap with eight workers at level 19 (the `workers_for` estimate kept).

## Tests

Ported: `test_image_normal.py`, `test_image_parts.py`, `test_image_build.py` (the `cold_boot`, `install`, `choose_accel`, `locate` and `POWER_OFF_WAIT` patches become injected collaborators), `test_image_support.py`'s helpers into the testkit. `#[ignore = "boots QEMU"]`: `test_image_qemu.py`.

## Evidence

Both engines' `image.json`, `parts/manifest.json` and build manifests from the real build, and their wall times, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R7/`; not shown: a TCG build on macOS or Windows.

## Interfaces

**Exposes:** the `v86` output, unchanged. **Consumes:** R6's driver and stages, R5's stage, R1's tools (`zstd`).

## Estimate

4 to 5 builder-days.
