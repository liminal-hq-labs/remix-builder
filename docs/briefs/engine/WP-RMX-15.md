# WP-RMX-15 — The `v86` image `remix-image`

`remix-engine remix-image` turns a remix into what a browser page running v86 needs: an installed 4 GiB disk in a normal form, split into zstd parts with the manifest Quill's Try ReactOS page already reads. Needs WP-RMX-9 merged. Read `docs/briefs/engine/INTERFACES.md` ("The `v86` output"), `docs/briefs/engine/FORK-DISC.md` and, read-only, Quill's `site/try-reactos/README.md` and `tools/stage-web.py` in `/home/scott/source/experiments/quill16`.

## Why

The plan's `v86` target ran `rl install`, `rl image`, `rl parts` and `rl manifest`. With `rl` retired and the fork disc as the base, the remix builder makes the image itself: the same unattended install the test boot uses, with the remix's `[install]` answers, then `rl`'s normal form and parts writer, copied. Quill's page and harness stay unchanged and consume the result (WP-RMX-19).

## Finish line

1. `remix-engine remix-image --dir REMIX --kit KIT --build STAGE --out DIR [--extra KEY=VALUE]... [--events FD] [--keep-image]` requires `remix.target = "v86"` and writes `DIR/parts/` (every chunk as `START-END.img.zst`, zero chunks included), `DIR/parts/manifest.json`, `DIR/build-manifest.json` and `DIR/image.json`, exactly as INTERFACES.md. The raw image is kept at `$REMIX_WORK/images/<lock sha256>.img` with `--keep-image`, else deleted after the parts are verified.
2. **`image_install` and `image_logon`**: `vm.install` (WP-RMX-9) on the remix's install CD (`remix_iso.build(..., install_cd=True)`), with `[install]` answers, a sparse raw disk of `[image] size_mib` (default 4096), `-m 768` for the install, and the sound device of `[image] audio` (`-device AC97` for `ac97`) so Setup's second stage installs its driver while the hardware is present. No network card. The first logon runs `REMIX.CMD`, reports its nonce, removes `REMIX_TESTBOOT` and powers off; `image_logon` fails with `logon.failed` otherwise.
3. **Boots to the desktop.** The image must cold-boot to the desktop with no logon prompt and start the remix's `[[startup]]` programs, because Quill's harness waits for exactly that. If the fork's unattended install does not leave automatic logon on, add a `test_only` key `install.auto_logon` (default `true` on the `v86` target) that writes `HKLM\Software\Microsoft\Windows NT\CurrentVersion\Winlogon` `AutoAdminLogon` `"1"`, `DefaultUserName` and `DefaultPassword` through the install CD's `remixreg.inf` — a change to WP-RMX-1's schema and WP-RMX-3's hive INF that goes through their owners — and prove it with one more QEMU boot from the finished disk (`image_logon`'s second half: boot, wait for the desktop frame, power off with the QEMU monitor's `system_powerdown`).
4. **`image_normal`**: copy `rl`'s `normalform.py`, `fatwalk.py`, `fatcheck.py`, `hivenormal.py`, `zerofree.py` and the parts half of `mtools.py`; apply the normal form version 1 to a scratch copy (directory entry times, deleted entries, hive base-block and key times, free cells, checksums, profile load times set to the remix epoch; never `MountedDevices`, `.LOG` bodies or event logs). Find the partition offset from the MBR instead of a constant.
5. **`image_parts`**: copy `rl`'s `parts.py`: chunk `[image] chunk` (8 MiB), zstd level `[image] level` (19, `--ultra` above 19, `-T1` per chunk, chunks side by side within the memory budget), names `START-END.img.zst`, `manifest.json` written with `json.dumps(manifest, indent=1)` and the key order of INTERFACES.md (no trailing newline, as `rl` wrote it and Quill reads it). Then read every part back, decompress, and check the image's SHA-256 against `manifest.json` `sha256`.
6. `build-manifest.json` (canonical JSON): `built` is the UTC wall clock (the one non-reproducible field); `pinned.base`, `pinned.remix`, `pinned.engine` (with the repository commit from `git rev-parse HEAD` when the engine runs from a checkout, else the zipapp's recorded commit), `pinned.chunk_size`, `pinned.extra` from `--extra KEY=VALUE` (keys `[a-z0-9_]+`, values printable ASCII up to 200 characters); `outputs` for every file in `DIR` but itself; `parts`; `timings_seconds` per stage.
7. **Fit check against Quill's reader:** a test runs Quill's `stage-web.py --check` logic on a fixture (copy only the parsing rules it applies to `parts/manifest.json` and `build-manifest.json` into the test as a reader, with a comment naming the Quill file and commit) and passes.
8. `docs/v86.md` (new): what the target makes, the machine the image is installed on and the machine it runs on, what is and is not reproducible (the install itself is not; the normal form makes two images from one installed disk agree), and the hand-off to Quill. `docs/recipe-keys.md` gains the `[image]` keys' "On the disc" column (WP-RMX-1 owns the table; add only the rows' text through its owner if it has not landed them).
9. Evidence: the parts of the `quill-tryme` remix (WP-RMX-19) and of the identity remix, their manifests, the desktop frame from the cold-boot check, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-15/`, with `NOTES.md` (shows a QEMU cold boot of the finished disk; does not show v86, which WP-RMX-19 proves).

## Owns

`engine/src/remix_engine/image/` (all), `engine/src/remix_engine/commands/remix_image.py`, `engine/tests/test_image*.py`, `engine/tests/fixtures/quill-reader/`, `docs/v86.md`.

## Must not touch

`vm/` (call `vm.install`; changes through WP-RMX-9's owner), `delta/`, `recipe.py`, `schema.py` (the `install.auto_logon` key goes through WP-RMX-1's owner), `cli.py`, `crates/`, Quill's repository (read only), `SPEC.md`, `docs/decisions.md`.

## Budget

- Under 25 minutes end to end with KVM (install about 15, cold-boot check 3, normal form 1, parts 3 with 8 workers).
- Parts of a fresh fork install under 80 MB in total (QAGRR's were 51 to 55 MB on the compact `rl` image; the fork image is a full install, so expect more; report the number). Quill's page downloads only the chunks a restore touches.
- Scratch: two 4 GiB sparse images (golden and normalised copy, about 3 GB used) plus the parts, under `$REMIX_WORK`; engine resident memory under 1 GB with the compression workers.
- About 1,400 lines including the copies (`normalform.py` 118, `fatwalk.py` 151, `fatcheck.py` 301, `hivenormal.py` 135, `parts.py` 176, `zerofree.py` in `rl`).

## Tests

`cd engine && ulimit -v 4000000 && timeout 900 python3 -m pytest -q tests/test_image*.py`, ruff clean; QEMU runs marked `qemu`, by hand.

- The ported normal-form and parts tests on a small FAT32 image made with `mformat` (64 MiB, chunk 1 MiB): normal form is idempotent; two images differing only in times and a deleted entry normalise to the same bytes; parts round-trip; zero chunks are written; `manifest.json` bytes match a golden written the `rl` way.
- `build-manifest.json` golden with `built` fixed by a test hook; `--extra` validation.
- The Quill reader fixture accepts the output and rejects a manifest with a wrong `sha256`.
- Marked `qemu`: the identity remix on the proxy disc makes parts whose image cold-boots to the desktop in QEMU.

## Interfaces

**Exposes:** `out/v86/` exactly as INTERFACES.md (copied):

```json
{
 "image": "remix.img",
 "size": 4294967296,
 "chunk": 8388608,
 "level": 19,
 "parts": 512,
 "zeroParts": 466,
 "compressedBytes": 53000000,
 "sha256": "…",
 "normalForm": 1
}
```

```json
{
  "schema": 1,
  "built": "2026-12-20T18:04:11Z",
  "pinned": {
    "base": {"kind": "afterglow-fork", "iso_sha256": "…", "kit_sha256": "…", "fork_commit": "…"},
    "remix": {"title": "Quill try-me", "sha256": "…", "lock_sha256": "…", "pattern": "quill-tryme"},
    "engine": {"name": "remix-engine", "version": "0.1.0", "commit": "…"},
    "chunk_size": 8388608,
    "extra": {"quill_commit": "…"}
  },
  "outputs": {"parts/manifest.json": {"bytes": 0, "sha256": "…"}},
  "parts": {"files": 512, "bytes": 53000000},
  "timings_seconds": {"image_install": 0, "image_logon": 0, "image_normal": 0, "image_parts": 0}
}
```

`image.json` as INTERFACES.md; events `image_install`, `image_logon`, `image_normal`, `image_parts` (`of` 4); error `image.failed`.

**Consumes:** `vm.install`, `verify.check_disk` (WP-RMX-9), `remix_iso.build` (WP-RMX-3), `recipe.load` (WP-RMX-1), `kit.open` (WP-RMX-2).

## Estimate

3 builder-days, plus the hand runs.
