# The Quill contract

`quill-contract/1`. What Quill supplies to this repository, what it takes back, and how its Try ReactOS page and harness call the builder. Quill (`liminal-hq-labs/quill`, its page in `site/try-reactos/`) depends on this document and on `docs/briefs/engine/INTERFACES.md` ("The `v86` output"), never on a Rust crate or a Python module here (RMX-151). A change to anything below is a new contract number with a section that says what changed (see [Changing the contract](#changing-the-contract)).

## Table of contents

- [Status](#status)
- [Who supplies what](#who-supplies-what)
- [Pin](#pin)
- [Input: the remix folder](#input-the-remix-folder)
- [Command](#command)
- [Events and exit codes](#events-and-exit-codes)
- [Output: the v86 folder](#output-the-v86-folder)
- [Versions](#versions)
- [Guarantees](#guarantees)
- [How Quill's harness calls us](#how-quills-harness-calls-us)
- [What Quill changes to adopt it](#what-quill-changes-to-adopt-it)
- [What the v86 target still needs](#what-the-v86-target-still-needs)
- [Changing the contract](#changing-the-contract)

## Status

Part A of WP-RMX-19 is written: the pattern `patterns/quill-tryme.toml` resolves under `remix-engine explain` and `remix init --pattern quill-tryme` makes the folder. **The image itself is not built yet.** `remix-engine remix-image` answers "not built yet (WP-RMX-15)", so no `DIST` exists and the harness has not run against one. Everything under [Output](#output-the-v86-folder) is the target shape from INTERFACES.md, not something measured. [What the v86 target still needs](#what-the-v86-target-still-needs) lists what is missing.

## Who supplies what

| Quill supplies | This repository supplies |
|---|---|
| Quill's programs and documents, built by Quill (RMX-24): `QUILL32.EXE`, `QUILLPIC.DLL`, `QUILLPDF.DLL`, `QUILL.EXE`, `DEMO.QLD`, `DEMO.RTF`, `DEMO16.QLD`, `DEMO16.RTF`, `QUILL.HLP` | The base: the Afterglow Remaster disc and its kit |
| The vendored host-link helpers from `site/try-reactos/vendor/v86-host-link/guest/`: `HOSTLINK.EXE`, `HLAUDIO.DLL`, `HLSYS.DLL`, `HLPOWER.DLL`, `HLLOG.DLL`, `HLTIME.DLL`, `HLTRAY.EXE` | The recipe schema, the pattern `quill-tryme` and the engine that builds it |
| `QUILLDESK.ICO`, `QUILL31DESK.ICO`, the 1024 × 768 24-bit wallpaper from `guest/quillify.py`, `AGQUILL.SCR` (Ghostwriter, built from afterglow-savers) | The unattended install, the first-logon script, the normal form and the zstd parts |
| The base disc's SHA-256 in the remix folder's `[base]` | `parts/` and the two manifests |
| The saved machine state (`state.l22.bin.zst`, `state.audio.json`), made by Quill's `build-state.sh` | Nothing about the state: it is Quill's |
| The page, v86 and the host link's page module | The guest side of the host link only as files on the disk |

The builder never builds Quill and never makes the state.

## Pin

Quill pins this repository by tag and commit in `site/try-reactos/remix-builder.pin`, two lines in the way `qagrr/reactos-liminal.pin` is today: the first non-comment line the tag, the second the full 40-digit commit. The base disc is pinned by SHA-256 in the remix folder's `remix.toml`, `[base] iso_sha256`, and recorded again in the lock and in `build-manifest.json` (`pinned.base.iso_sha256`). Moving either is a Quill pull request.

The base is the fork's disc, `kind = "afterglow-fork"`. Until the fork has a release it is the local fork disc named in `docs/briefs/engine/FORK-DISC.md`; a public build needs a released disc and a `fork_commit` in its kit (`remix.distribution = "public"`).

## Input: the remix folder

A folder Quill owns (default `site/try-reactos/remix/`), made once with `remix init --pattern quill-tryme DIR --base-iso ISO`, or by copying the pattern's `quill-tryme.toml` and its `patterns/quill-tryme/` folder. The pattern's tables become `remix.toml` and `remix.pattern = "quill-tryme"` is recorded, so a later edit of the pattern file never changes the folder.

Quill's own script fills three folders from its build before each build:

| Folder | What goes in it | Named by |
|---|---|---|
| `files/Quill/` | The 11 Quill files and 7 host-link files above, under exactly these names | `files` entries, destination `C:\Quill\NAME` |
| `files/system32/` | `AGQUILL.SCR` | `files` entry, destination `C:\ReactOS\system32\AGQUILL.SCR` |
| `wallpapers/` | `quill-afterglow.bmp`, an uncompressed 24-bit BMP | `[[wallpapers.extra]]` "Quill Afterglow", also `wallpapers.default` |
| `reg/` | `quill-errors.reg`, which turns error reporting off | `[registry] files` |
| `licences/<id>/` | `LICENSE-APACHE` and `LICENSE-MIT` for `quill`, `v86-host-link` and `ghostwriter` | `[[components]]` |

The pattern ships placeholder text in each so it resolves before Quill's script runs; `remix check` and the lock hash whatever is there. The three components are `quill` (`Apache-2.0 OR MIT`, `https://github.com/liminal-hq-labs/quill`), `v86-host-link` (`Apache-2.0 OR MIT`, the licence files in that repository) and `ghostwriter` (`Apache-2.0 OR MIT`, `https://github.com/liminal-hq-labs/afterglow-savers`, at the commit Quill's build pins).

What the recipe sets, in the words of `remix explain`: `remix.target = "v86"`, `remix.distribution = "public"`, `[image]` `size_mib = 4096`, `chunk = 8388608`, `level = 19`, `audio = "ac97"`, `memory_mb = 256`; `desktop.icon_size = 32`, `desktop.hide_icons = true`, `desktop.remove_links` the fork's three stock links; `mouse.linear = true`; `welcome.tour = "menu"`; three `[[startup]]` entries (`Quill` opening `C:\Quill\DEMO.QLD`, `HostLink`, `HostLinkTray`); a desktop shortcut "Quill" with `QUILLDESK.ICO`. The recipe leaves English (Canada) to the fork's defaults.

Three things the pattern holds back, each with its reason:

- **`[install]`** (`computer_name = "QUILLDEMO"`, `owner_name = "Quill demo"`) is a comment. The schema marks these keys test-only and refuses them on a `public` remix, and the `v86` target is `public`. The engine has to let the `v86` target set them.
- **The Windows 3.x shortcut** ("Quill (Windows 3.x, slow)", through `otvdmw.exe`) waits until the installed path of `otvdmw.exe` is read from an installed disk. The kit has the `optional-winevdm` feature.
- **`welcome.tour = "menu"`** is refused by a kit without the `porchlight` feature (the proxy disc has none), with `key.unsupported`. The owner's default is that the engine accepts it as a no-op with a warning on such a base; that change is the recipe's owner's.

## Command

Today, the engine, run as `python3 -P -m remix_engine` with `PYTHONPATH` at `engine/src` (or the zipapp):

```text
remix-engine kit --iso ISO --fork DIR --fork-commit SHA --out KIT.tar          # once per base disc; cached under $REMIX_WORK/kits/
remix-engine lock --dir REMIX --kit KIT.tar                                     # writes remix.lock.json
remix-engine remix-iso --dir REMIX --kit KIT.tar --out STAGE --install-cd       # the remix's install CD
remix-engine remix-image --dir REMIX --kit KIT.tar --build STAGE --out DIST [--extra KEY=VALUE]... [--events FD]
```

`remix-image` is WP-RMX-15's and does not exist yet. The stable entry point for Quill is a thin script that runs these four in order and writes nothing outside `--out` and the work folder:

```text
scripts/build-v86.sh --remix DIR --iso ISO --out DIST [--work DIR] [--extra quill_commit=SHA] [--events FILE]
```

| Option | Meaning |
|---|---|
| `--remix DIR` | The remix folder above. |
| `--iso ISO` | The base disc; its SHA-256 must equal the folder's `[base] iso_sha256`. |
| `--out DIST` | The output folder, outside both repositories. |
| `--work DIR` | The engine's work folder (default `$REMIX_WORK`). Heavy scratch: 8 GiB of sparse images and the parts. |
| `--extra KEY=VALUE` | Recorded in `build-manifest.json` `pinned.extra`. Keys `[a-z0-9_]+`, values printable ASCII up to 200 characters. Quill passes `quill_commit`. |
| `--events FILE` | Keep the event stream (below) in a file. |

Later the same build is `remix build --target v86` (WP-RMX-7), with the script left as an alias. Quill is told when that changes by a new contract number.

The script, when it exists, returns:

| Exit code | Meaning |
|---|---|
| 0 | `DIST` is complete and verified. |
| 1 | A build failure. The last `error` event is on standard error. |
| 2 | A usage error: a missing option, an unreadable folder, an `--out` inside a repository. |
| 130 | Interrupted. QEMU was stopped, `DIST` is not complete. |

The engine's own commands follow INTERFACES.md: 0, 1, 2 and 130, standard output for results only, no network, no write outside the work folder and `--out`.

## Events and exit codes

`remix-image` writes JSON lines to `--events FD` (version 1, `docs/events.md`): `stage` events `image_install`, `image_logon`, `image_normal`, `image_parts` (`of` 4), `progress`, `log`, `warning`, `artefact` (`kind_of` `parts` and `image`), `error` and a final `done`. Quill need not read them; it may show them. The failures it can see are `image.failed`, `logon.failed`, `boot.timeout`, `kvm.absent`, `tool.missing`, `tool.version`, `guard.mismatch`, `key.unsupported`, `base.mismatch`, `kit.mismatch`, `folder.unsafe`, `file.missing`, `build.locked` and `memory.cap`. A `warning` never fails a build.

There is no `receipt.json` for the `v86` target. The receipt Quill reads is `build-manifest.json`, below. `remix build` writes `out/receipt.json` for the ISO.

## Output: the v86 folder

```text
DIST/
  parts/0-8388608.img.zst … parts/4286578688-4294967296.img.zst   every chunk, zero ones included
  parts/manifest.json                                              the parts manifest
  build-manifest.json                                              what was built from what
  image.json                                                       the image's own facts
```

`parts/manifest.json` is byte-compatible with what `rl parts` wrote: `json.dumps(indent=1)`, this key order, no trailing newline.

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

`build-manifest.json` is canonical JSON (keys sorted, two-space indent, one trailing newline):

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

`built` is the one wall-clock field. Everything else is a function of the inputs, except that the install itself is not reproducible; the normal form makes two images from one installed disk agree. `image.json` holds the image's size, partition offset, file system, SHA-256, normal form number and the machine it was installed on.

What Quill reads, from `tools/stage-web.py`:

| File | Fields read | Used for |
|---|---|---|
| `parts/manifest.json` | `sha256`, `size`, `chunk` | The `data/parts-<12 hex of sha256>/` name, `imageSize` and `chunk` in `web-manifest.json` |
| `parts/` (every file in it) | name and SHA-256 | `partsDigest`; nothing else may sit in `parts/` |
| `build-manifest.json` | `built`, `pinned.extra.quill_commit`, `pinned.extra.reactos_liminal_commit` | `built`, `quill` and `reactosLiminal` in the page's manifest. The second key is empty from this builder on (see [What Quill changes](#what-quill-changes-to-adopt-it)). |
| `state.l22.bin.zst`, `state.audio.json` | Quill's own | Not ours |

Quill's `build-state.sh`, `check-state.sh` and `stage-web.py` check for `DIST/parts/manifest.json` and refuse a `DIST` inside their repository; they add `state.l22.bin.zst`, `state.audio.json` and their own logs to `DIST`, which this repository never touches.

The target size is the same as QAGRR's: a 4 GiB image in 512 parts of 8 MiB, zstd level 19. QAGRR's were 51 to 55 MB of parts and a 13 to 14 MB state. The fork image is a full install, so expect more: the budget is parts under 80 MB, to be measured.

## Versions

| What | Version | Where it is fixed |
|---|---|---|
| Contract | `quill-contract/1` | this page |
| `parts/manifest.json` | `normalForm` 1 | INTERFACES.md; moves only with the contract |
| `build-manifest.json` | `schema` 1 | INTERFACES.md; moves only with the contract |
| `image.json` | `schema` 1, `normal_form` 1 | INTERFACES.md |
| Engine | `remix-engine` 0.1.0 | `engine.toml`, `build-manifest.json` `pinned.engine` |
| Quill's page | v86 0.5.473, 256 MB guest, 4 GiB disk in 8 MiB zstd parts | Quill's `tools/fetch-v86.sh` and `site/try-reactos/README.md` |
| Host link | the commit in Quill's `vendor/v86-host-link/PROVENANCE.md` (`04aba020` today), licence `Apache-2.0 OR MIT` | Quill |
| Disc tools | `engine.toml` `[tools]` (xorriso, mkisofs, gcab, cabextract, qemu-system-i386, zstd) | `engine.toml` |

Quill's saved state is tied to its parts: a state restored over a different disk may find files moved under it. A new `DIST` means a new state.

## Guarantees

Under `quill-contract/1` the guest on `DIST`:

- Boots to the desktop with no logon prompt, and starts `Quill`, `HostLink` and `HostLinkTray` from the `Run` key, in that order of listing (the host link does not depend on the order).
- Has `serial.sys` on the disk and COM1 free for the host link: nothing else owns the port.
- Needs no network card, and the AC'97 driver is installed because the install saw the card (`[image] audio = "ac97"`).
- Has a linear mouse, the desktop icons hidden, the stock desktop links removed, no crash or error-reporting prompts, and a tour that does not start.
- Shows the wallpaper "Quill Afterglow" and the desktop icon size of 32.
- Has `C:\Quill\` with exactly the files Quill supplied, each hashed in `remix.lock.json`.
- Fits the 256 MB the page gives it, or says it does not (below).

Not guaranteed: byte-identical `parts/` between two installs; a state that restores over a different `DIST`; sound beyond a driver that loads. The state is Quill's, and so are the claims about what it shows.

## How Quill's harness calls us

In order, from Quill's checkout; each step is Quill's own script or a command in this repository, and Quill's scripts stay as they are:

1. Quill's script fills `site/try-reactos/remix/files/`, `wallpapers/` and `reg/` from its build output and the vendored helpers, and refreshes the licence files.
2. `scripts/build-v86.sh --remix site/try-reactos/remix --iso BASE.iso --out DIST --extra quill_commit=SHA` from the pinned checkout. Exit 0 or the build stops.
3. `site/try-reactos/qagrr/build-state.sh DIST` serves `DIST/parts/` on 127.0.0.1, boots it in v86 in headless Chromium, waits for Quill's window with the demo letter, saves the state and writes `DIST/state.l22.bin.zst` and `DIST/state.audio.json`.
4. `site/try-reactos/qagrr/check-state.sh DIST` restores the state and checks the desktop, Quill's window and a File > Open dialog from the guest's own pixels.
5. `python3 -I site/try-reactos/tools/stage-web.py DIST` stages `data/parts-<hash>/`, `data/state-<hash>.l22.bin.zst` and `web-manifest.json`, then `--check`.

## What Quill changes to adopt it

Quill's own pull requests; none is made from this repository.

- A `build-with-remix.sh` beside `build-with-rl.sh`: fill the remix folder, then call `build-v86.sh`, and fail on a non-zero exit. It keeps the `--quill-dir` and `--build-quill` options and the host-link hash check.
- The remix folder `site/try-reactos/remix/` and `remix-builder.pin`.
- `.github/workflows/reactos-qagrr.yml`'s image job switched over: it pins this repository and the base disc instead of `reactos-liminal.pin`.
- `stage-web.py` and the page's manifest: `reactosLiminal` becomes empty from this builder on. Quill either drops the field or reads a new `pinned.extra` key (for example `remix_builder_commit`) the workflow passes with `--extra`.

QAGRR is not retired by this contract; the old chain and its state stay until Quill's owner moves them.

## What the v86 target still needs

The pattern resolves and a folder can be made. The image does not exist. Specifically, from WP-RMX-15 and the other briefs:

1. **`remix-engine remix-image`** itself (`engine/src/remix_engine/commands/remix_image.py`, `engine/src/remix_engine/image/`): today `cli.py` answers "not built yet (WP-RMX-15)". It needs `--dir`, `--kit`, `--build`, `--out`, repeatable `--extra`, `--events` and `--keep-image`, and must refuse a recipe whose `remix.target` is not `v86`.
2. **`vm.install` from WP-RMX-9**, which does not exist yet: the unattended install of the remix's install CD (`remix-iso --install-cd`) onto a sparse 4096 MiB raw disk at `-m 768` with `-device AC97` and no network card, ending in the first-logon nonce on COM1 and a power-off.
3. **A first-logon check on the finished disk.** The fork's unattended install may not leave automatic logon on. If it does not, a `test_only` key `install.auto_logon` (default true on the `v86` target) and the `Winlogon` values through `remixreg.inf` are WP-RMX-1's and WP-RMX-3's; the image is proved only by one more QEMU boot to the desktop.
4. **The `[install]` answers on a `public` remix.** The schema refuses `install.computer_name` and `install.owner_name` there, so the pattern leaves them out. Either `remix.target = "v86"` exempts them, or the pattern's `remix.distribution` drops to `private`, which also changes the licence package's warnings. This is a WP-RMX-1 change.
5. **The normal form and the parts writer**, ported from `rl` (`normalform.py`, `fatwalk.py`, `fatcheck.py`, `hivenormal.py`, `zerofree.py`, the parts half of `mtools.py`, `parts.py`), with the partition offset read from the MBR, `parts/manifest.json` written the `rl` way and every part read back and its image checksum compared.
6. **`build-manifest.json` and `image.json`** as above, with `--extra` validated.
7. **The `welcome.tour = "menu"` no-op** on a base without Porchlight, and a disc that carries Porchlight to test the real thing.
8. **Registry values for the sound card.** QAGRR set `ac97-record-mic` and `ac97-volume-control`; whether the fork needs them as a `reg/` file is read from an installed disk, which needs item 2.
9. **The installed desktop's link names and the installed path of `otvdmw.exe`**, read from an installed disk, to confirm `desktop.remove_links` (which today names the three links in the kit's `base.json`) and add the Windows 3.x shortcut.
10. **A real wallpaper, programs and licence texts** in Quill's remix folder, and its `HOSTLINK` and other hashes checked, which Quill's script does (part B).
11. **`scripts/build-v86.sh`** and its shellcheck, the Quill reader fixture in `engine/tests/fixtures/quill-reader/` (the parsing rules `stage-web.py` applies to the two manifests, copied with its commit named), and `docs/v86.md`.
12. **Part B**: a run of Quill's own harness on a real `DIST` (`build-state.sh`, `check-state.sh`, `stage-web.py`), the page restored, Quill's demo letter shown on the Afterglow desktop and the host link's clipboard working, with sizes measured against QAGRR's. If the guest does not reach the desktop in 256 MB, it is retried at 384 MB and raised as an owner decision; Quill's default is not changed from here.

None of this has been run. What is checked: under `remix-engine explain` against the proxy kit the pattern resolves with one refusal, `welcome.tour` (`key.unsupported`, no Porchlight), so `remix-engine lock` also stops there until item 7 lands; against a kit that has the `porchlight` feature it resolves and locks cleanly; and `remix init --pattern quill-tryme` makes the folder.

## Changing the contract

A change that Quill can see (a command line, an exit code, a file name, a field in either manifest, the guarantees, the version table) is `quill-contract/2` with a section here saying what changed and why, a decision row, and the same change in INTERFACES.md. `normalForm` and `build-manifest.json` `schema` move only with a new contract number. A change that Quill cannot see (the engine's internals, the install's timing, the order of events) is not a contract change.
