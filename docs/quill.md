# The Quill contract

`quill-contract/2`. What Quill supplies to this repository, what it takes back, and how its Try ReactOS page and harness call the builder. Quill (`liminal-hq-labs/quill`, its page in `site/try-reactos/`) depends on this document and on `docs/briefs/engine/INTERFACES.md` ("The `v86` output"), never on a Rust crate or a Python module here (RMX-151). A change to anything below is a new contract number with a section that says what changed (see [Changing the contract](#changing-the-contract)).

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
- [Measured, part B](#measured-part-b)
- [Measured, trim](#measured-trim)
- [State size](#state-size)
- [Measured, the latest fork disc](#measured-the-latest-fork-disc)
- [What the v86 target still needs](#what-the-v86-target-still-needs)
- [Changing the contract](#changing-the-contract)
- [What changed in `quill-contract/2`](#what-changed-in-quill-contract2)

## Status

Parts A and B of WP-RMX-19 are done on this machine. The pattern `patterns/quill-tryme.toml` resolves and builds, `scripts/build-v86.sh` makes `DIST`, and Quill's own `build-state.sh`, `check-state.sh` and `tools/stage-web.py` ran against it unchanged: all three succeed, and the page, served locally, restores the state and shows Quill's demo letter on the Afterglow desktop. [Measured](#measured-part-b) has the numbers and what did not pass. Not done: Pages deployment, mobile browsers, a public URL, and Quill's own pull requests ([What Quill changes](#what-quill-changes-to-adopt-it)). Since then the full `v86` image has been rebuilt and the harness run on the latest fork disc, `afterglow-00e24ee.iso` ([Measured, the latest fork disc](#measured-the-latest-fork-disc)).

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

The base is the fork's disc, `kind = "afterglow-fork"`. Until the fork has a release it is the local fork disc named in `docs/briefs/engine/FORK-DISC.md`; a public build needs a released disc and a `fork_commit` in its kit (`remix.distribution = "public"`). A remix starts from the latest fork disc (RMX-355). That is now `afterglow-00e24ee.iso`: fork `afterglow/0.4.16` at `00e24ee39e5628460f1f109fb3f0577bd3a022ab`, 434,110,464 bytes, SHA-256 `4b67a156a8148569c13c5966bb10e89b8acab60f5ce40ca0fc586d18d9ad4feb`, kept at `/mnt/games/scratch/remix-builder/base/` (the fork's CI artefact `bootcd.iso.xz` expires after a week). Its kit is made once with `remix-engine kit --iso ISO --fork-commit 00e24ee39e5628460f1f109fb3f0577bd3a022ab --out KIT.tar` and passed to `build-v86.sh` with `--kit`, so `kit.json`, `SOURCE.txt` and `build-manifest.json` `pinned.base.fork_commit` name the commit (`build-v86.sh` makes a kit without a commit when it is left to do it, and has no option for one). The Python and Rust `kit` commands give the same bytes. The disc carries the add-on switch ([trim.md](trim.md), "The add-on rule"), so `quill-tryme` also writes `OfferAddons` = 0 because `compact` leaves Gecko off. Earlier discs are still listed in [FORK-DISC.md](briefs/engine/FORK-DISC.md).

## Input: the remix folder

A folder Quill owns (default `site/try-reactos/remix/`), made once with `remix init --pattern quill-tryme DIR --base-iso ISO`, or by copying the pattern's `quill-tryme.toml` and its `patterns/quill-tryme/` folder. The pattern's tables become `remix.toml` and `remix.pattern = "quill-tryme"` is recorded, so a later edit of the pattern file never changes the folder.

Quill's own script fills three folders from its build before each build:

| Folder | What goes in it | Named by |
|---|---|---|
| `files/Quill/` | The 11 Quill files and 7 host-link files above, under exactly these names | `files` entries, destination `C:\Quill\NAME` |
| `files/system32/` | `AGQUILL.SCR` | `files` entry, destination `C:\ReactOS\system32\AGQUILL.SCR` |
| `wallpapers/` | `quill-afterglow.bmp`, an uncompressed 24-bit BMP, made by Quill's own `quillify.py --dither 1` (`build-with-remix.sh`; [State size](#state-size)) | `[[wallpapers.extra]]` "Quill Afterglow", also `wallpapers.default` |
| `reg/` | `quill-errors.reg`, which turns error reporting off (`quill-state-size.reg` and `quill-state-size-logon.reg` ship in the pattern itself) | `[registry] files` and `[registry] logon_files` |
| `licences/<id>/` | `LICENSE-APACHE` and `LICENSE-MIT` for `quill`, `v86-host-link` and `ghostwriter` | `[[components]]` |

The pattern ships placeholder text in each so it resolves before Quill's script runs; `remix check` and the lock hash whatever is there. The three components are `quill` (`Apache-2.0 OR MIT`, `https://github.com/liminal-hq-labs/quill`), `v86-host-link` (`Apache-2.0 OR MIT`, the licence files in that repository) and `ghostwriter` (`Apache-2.0 OR MIT`, `https://github.com/liminal-hq-labs/afterglow-savers`, at the commit Quill's build pins).

What the recipe sets, in the words of `remix explain`: `remix.target = "v86"`, `remix.distribution = "public"`, `[image]` `size_mib = 4096`, `chunk = 8388608`, `level = 19`, `audio = "ac97"`, `memory_mb = 256`; `desktop.icon_size = 32`, `desktop.hide_icons = true`, `desktop.remove_links` the fork's three stock links; `mouse.linear = true`; `welcome.tour = "menu"`; three `[[startup]]` entries (`Quill` opening `C:\Quill\DEMO.QLD`, `HostLink`, `HostLinkTray`); two desktop shortcuts, "Quill" (`QUILLDESK.ICO`) and "Quill (Windows 3.x, slow)" (through `C:\Program Files\otvdm\otvdmw.exe`, read from an installed disk, `QUILL31DESK.ICO`). With `desktop.hide_icons` the four stock links are removed too, so the desktop shows only the two shortcuts. That held on `19688d0`; on `2db526c` and later the shell honours `HideIcons` and the desktop shows no icons at all (RMX-356, [Measured, the latest fork disc](#measured-the-latest-fork-disc)). The recipe leaves English (Canada) to the fork's defaults.

Two things the pattern holds back, each with its reason:

- **`[install]`** (`computer_name = "QUILLDEMO"`, `owner_name = "Quill demo"`) is a comment. The schema marks these keys test-only and refuses them on a `public` remix, and the `v86` target is `public`. The engine has to let the `v86` target set them.
- **`welcome.tour = "menu"`** is refused by a kit without the `porchlight` feature (the proxy disc has none), with `key.unsupported`. The owner's default is that the engine accepts it as a no-op with a warning on such a base; that change is the recipe's owner's.

## Command

Today, the engine, run as `python3 -P -m remix_engine` with `PYTHONPATH` at `engine/src` (or the zipapp):

```text
remix-engine kit --iso ISO --fork DIR --fork-commit SHA --out KIT.tar          # once per base disc; cached under $REMIX_WORK/kits/
remix-engine lock --dir REMIX --kit KIT.tar                                     # writes remix.lock.json
remix-engine remix-iso --dir REMIX --kit KIT.tar --out STAGE --install-cd       # the remix's install CD
remix-engine remix-image --dir REMIX --kit KIT.tar --build STAGE --out DIST [--extra KEY=VALUE]... [--events FD]
```

The stable entry point for Quill is a thin script that runs these in order (`kit` only when no kit is cached) and writes nothing outside `--out` and the work folder:

```text
scripts/build-v86.sh --remix DIR --iso ISO --out DIST [--kit KIT.tar] [--fork-commit SHA] [--notices DIR] [--work DIR] [--extra quill_commit=SHA] [--events FILE] [--shots DIR] [--keep-image]
```

| Option | Meaning |
|---|---|
| `--remix DIR` | The remix folder above. |
| `--iso ISO` | The base disc; its SHA-256 must equal the folder's `[base] iso_sha256`. |
| `--out DIST` | The output folder, outside both repositories. |
| `--work DIR` | The engine's work folder (default `$REMIX_WORK`). Heavy scratch: 8 GiB of sparse images and the parts. |
| `--extra KEY=VALUE` | Recorded in `build-manifest.json` `pinned.extra`. Keys `[a-z0-9_]+`, values printable ASCII up to 200 characters. Quill passes `quill_commit`. |
| `--events FILE` | Keep the event stream (below) in a file. |
| `--kit KIT.tar` | The base kit; default `WORK/kits/<disc sha256>.tar`, made from `--iso` when it is not there. |
| `--fork-commit SHA` | The fork commit the disc was built from (7 to 40 lowercase hexadecimal digits). Passed to `remix-engine kit` when the script makes the kit, so the kit records it and a `public` remix (which needs it) locks and builds. A kit that is there, cached or given, must record that commit, or the script stops with exit 2. |
| `--notices DIR` | Keep the licence package the build wrote (`SOURCE.txt`, `REMIX-README.txt`, `REMIX-CHANGES.txt`, `CREDITS.txt`, `inventory.json` and `LICENSES/`) in `DIR`, outside every git repository, once the whole build has succeeded. Nothing else is written there. |
| `--shots DIR` | Copy the install's pictures and the cold boot's desktop to a folder to look at. |
| `--keep-image` | Keep the installed raw disk under the work folder (to read it with mtools). |

`scripts/build-with-remix.sh` is the reference for Quill's own `build-with-remix.sh`: it fills the remix folder (step 1 of [How Quill's harness calls us](#how-quills-harness-calls-us)) from a Quill checkout, read-only, and calls `build-v86.sh`. Later the same build is `remix build --target v86` (WP-RMX-7), with the script left as an alias. Quill is told when that changes by a new contract number.

The script returns:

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

The target size is the same as QAGRR's: a 4 GiB image in 512 parts of 8 MiB, zstd level 19. QAGRR's were 51 to 55 MB of parts and a 13 to 14 MB state. The fork image is a full install, so expect more: the planning default was parts under 80 MB, taken from QAGRR's size; measured, it is 109.8 MB ([Measured, part B](#measured-part-b)).

## Versions

| What | Version | Where it is fixed |
|---|---|---|
| Contract | `quill-contract/2` | this page |
| `parts/manifest.json` | `normalForm` 1 | INTERFACES.md; moves only with the contract |
| `build-manifest.json` | `schema` 1 | INTERFACES.md; moves only with the contract |
| `image.json` | `schema` 1, `normal_form` 1 | INTERFACES.md |
| Engine | `remix-engine` 0.1.0 | `engine.toml`, `build-manifest.json` `pinned.engine` |
| Quill's page | v86 0.5.473, 256 MB guest, 4 GiB disk in 8 MiB zstd parts | Quill's `tools/fetch-v86.sh` and `site/try-reactos/README.md` |
| Host link | the commit in Quill's `vendor/v86-host-link/PROVENANCE.md` (`04aba020` today), licence `Apache-2.0 OR MIT` | Quill |
| Disc tools | `engine.toml` `[tools]` (xorriso, mkisofs, gcab, cabextract, qemu-system-i386, zstd) | `engine.toml` |

Quill's saved state is tied to its parts: a state restored over a different disk may find files moved under it. A new `DIST` means a new state.

## Guarantees

Under `quill-contract/2` the guest on `DIST`:

- Boots to the desktop with no logon prompt, and starts `Quill`, `HostLink` and `HostLinkTray` from the `Run` key, in that order of listing (the host link does not depend on the order).
- Has `serial.sys` on the disk and COM1 free for the host link: nothing else owns the port.
- Needs no network card. The AC'97 driver is installed for QEMU's card because the install saw it (`[image] audio = "ac97"`); v86's card is a new device to ReactOS, installed on the first v86 boot after the desktop, so Quill's state build restarts the guest before saving ([v86](v86.md)).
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

## Measured, part B

Run on 2026-12-06 at Quill commit `52874c2c` (programs built from a clone of that commit, the checkout itself untouched), the fork disc `afterglow-19688d0.iso` and its kit, on one machine with KVM. The evidence (pictures, manifests, logs) is in `~/Documents/Liminal HQ/Remix builder/WP-RMX-19/partB/`, with a `NOTES.md` saying what each shows.

| What | Result |
|---|---|
| Build, `build-with-remix.sh` | 11 minutes (install 82 s, logon and cold boot 393 s, normal form 1 s, parts 28 s), under the 30 minute budget. The logon stage was about 85 s with the placeholder files in WP-RMX-15; with Quill's real programs it was five times that, because the host link started during the shutdown countdown and made the guest's shutdown take minutes; the test first logon now holds the `Run` programs until the machine is down and the stage takes 46 s again with the real host-link programs (Quill's own programs were placeholders in that run; [v86.md](v86.md)) |
| `build-state.sh DIST` | passes; state 16,099,862 bytes compressed (108.9 MB raw), under 25 MB, over QAGRR's 13 to 14 MB |
| `check-state.sh DIST` | passes, no failures: desktop in 0.5 s, Quill's window with the demo letter, File > Open dialog |
| `stage-web.py DIST --out`, then `--check` | pass |
| Parts | 512 parts (466 zero), 109,804,406 bytes compressed, over the 80 MB planning default and about twice QAGRR's 51 to 55 MB |
| Page, served locally, `check-clean.ts` | passes: restores the state, Quill's demo letter on the Afterglow desktop, "PC connected", clipboard chip green |
| A restore's cost | 29 requests, 41.1 MB served (18.9 MB of state, 22.2 MB of parts), desktop in 0.36 s unthrottled |
| Guest memory | the cold boot (QEMU) and Quill's v86 harness both reach the desktop at 256 MB; no retry at 384 MB was needed |
| Host link | `HOSTLINK.EXE` runs: COM1 carried 1,578 bytes in the cold boot, the page shows it connected, and the text clipboard works both ways (`check-host-link.ts` 13 of 15, `check-clipboard.ts` 24 of 30; see below) |

`check-host-link.ts` and `check-clipboard.ts` were written for Quill's own test disk and a state saved on it (`hl-e2e.img`, with the test-only `HLCLIP.EXE`), and were pointed here at `DIST` with `--state` and `--disk`. They pass for ASCII and Latin-1 text both ways, the Print Screen picture, recovery after a restart mid-transfer, the power cycle and the toggle. They fail on RTF (it needs `HLCLIP.EXE`, which is never on a product disk), on the 1 MiB round trips (the push did not finish in the check's time; not explained, so not claimed as a defect of the image or of the check), on the button writing to the clipboard, and on a `blob:` request counted as not same-origin. These eight failures are a check meant for another disk, run on this one; they are not shown to be faults of the image.

What dominates the parts (compressed with zstd level 19 per group on the installed disk, about 424 MiB of files in all):

| Group | On disk | Compressed | Note |
|---|---:|---:|---|
| `Installer/3d17.msi` | 26.7 MiB | about 27.8 MB | an installer package (not identified further), already compressed, so it does not shrink; the largest single cost |
| Wine Gecko (`system32/gecko`) | 55 MiB | about 22.1 MB | `xul.dll` alone is 39 MiB |
| WineVDM (`Program Files/otvdm`) | 28 MiB | about 3.8 MB | the Windows 3.x shortcut needs it |
| Wallpapers (`Web/Wallpaper`, 20 bitmaps) | 47 MiB | about 7.1 MB | the page uses one |
| Fonts | 16.5 MiB | about 6.0 MB | |
| The rest (`system32`, drivers, hives, event logs) | about 250 MiB | about 43 MB | |

Without the fork changed, dropping the `.msi`, Gecko and the unused wallpapers would cut about 57 MB, to about 52 MB of parts, under the budget. All three are trim on the disc; [Measured, trim](#measured-trim) has what the `compact` trim did (53.1 MB).

## Measured, trim

Run on 2026-12-06 with the same disc, kit, Quill commit (`52874c2c`, programs built from a clone) and harness as part B, on one machine with KVM; the pattern is `quill-tryme` with `[trim] profile = "compact"` ([trim.md](trim.md)), and the untrimmed image was rebuilt the same day for the comparison. The evidence (the request logs, the chunk-to-file table, the install pictures, `check_trim`'s report) is in `~/Documents/Liminal HQ/Remix builder/WP-RMX-14a/`. A first visit is every byte served from the page load until the restored desktop shows (`afterRestore` of `chunk-session.ts`: page, emulator, BIOS, state; the restore reads no disk), taken three times with the same result; the session total adds the parts the same session fetches when it opens File > Open, the Start menu and Programs, Run and pages through the document.

| What | Untrimmed | Trimmed (`compact`) |
|---|---:|---:|
| Parts (512, zero parts included) | 109,537,395 | 53,134,325 |
| State, `zstd -22` | 16,134,617 | 14,928,897 |
| **First visit, to a live desktop** | **18,903,619** (17 requests) | **17,697,898** (17 requests) |
| of which page, emulator, BIOS | 2,769,002 | 2,769,001 |
| Session total | 41,093,015 (29 requests) | 31,062,089 (28 requests) |
| Parts fetched after the desktop | 22,189,396 (12 parts) | 13,364,191 (11 parts) |
| `check-state.sh`, `check-clean.ts` | pass | pass |
| Installed disk, `check_trim` | (65 left-off files present) | clean: no left-off file or folder or registry value, 97 shortcuts all resolve, no empty Start menu folder |

The planner's default for the first visit (under 20 MB, not an owner limit) holds, and the parts are well under the 80 MB planning default (53.1 MB; the planner's estimate was about 49 MB). The old compact remix's first visit was about 16 MB, which the owner observed and which is used here as a comparison; this visit is 17.7 MB and 14.9 MB of it is the state. Trim moved the state by 1.2 MB (the fonts and the games the running guest had mapped); the rest of the difference from the old remix's 13.2 MB state is Quill's real programs, the host link, the sound card and the newer base, which a trim does not touch. After the desktop is up, a session that opens dialogs and menus fetches 13.4 MB of parts instead of 22.2 MB: the 7.5 MB chunk that held the Gecko installer's cached copy is gone, and the shell libraries are the rest.

## State size

Run on 2026-12-06 with the same disc, kit, Quill commit (`52874c2c`, programs built from a clone) and harness as the trim measurement, on the trimmed image, to find what shrinks the saved state. The state is a snapshot of the guest's memory: it stores 22,660 pages (92.9 MB, the pages that are not zero) of the 256 MB, 104 MB with the devices, and `zstd -22` takes that to 14.9 MB. Matching every page of a variant state to the files on the installed disk shows where the bytes are: pages that hold file content (the code of DLLs, programs and drivers, the registry hives, fonts), 47 MB, cost about 10.6 MB compressed; the rest (heaps, pools, bitmaps), 35 MB, costs 2.6 MB. So the floor is the code the desktop has loaded; the levers below trim what is loaded and what is noise.

The rows measured with the ordered dither are history: the owner chose Quill's own wallpaper (RMX-290), so those rows are not adopted and their baselines (13.2 to 13.9 MB) are 1.02 MB below the landed image's. Each row is a state built from the same parts (or from the same installed disk with one change made to a copy of it) and compressed the way Quill's `build-state.sh` does, `zstd -22 --ultra`. Two builds of the same parts differ by 4 KB, and the unchanged control built with the changed ones was 14,912,721, 14,916,721 and 14,935,940 bytes, so a change under about 0.05 MB is noise.

| Lever | State (bytes) | Change | Landed |
|---|---:|---:|---|
| Control (the trimmed image) | 14,912,721 | | |
| (a) compression: `-19` / `-3` instead of `-22 --ultra` | 17,481,648 / 23,917,515 | +2.6 / +9.0 MB | No: `build-state.sh` already uses `-22 --ultra`, as the old remix did. `--long=27` and the `hlog`, `clog`, `slog`, `mml` settings give the same size (within 0.001 MB) |
| (b) memory-fill step (`--zero`, `MEMFILL.EXE` run before the save) | 15,044,181 | +0.13 MB | No: it makes it larger. Free pages are not the cost |
| (c) guest memory `ram=192` / `ram=128` | 14,865,959 / 14,870,565 | -0.05 MB | No: noise, and the page's default would have to change with it. `vga=4` is the same (-0.03 MB) |
| (d) wallpaper with an ordered dither instead of Quill's random one | 13,912,601 | **-1.02 MB** | No: measured, not adopted: owner decision. The wallpaper is Quill's own, with its seeded random dither |
| (d) wallpaper with no dither (it bands) | 13,814,103 | -1.10 MB | No: measured, not adopted: the gradient bands |
| (d) twelve services off (on top of the ordered wallpaper) | 13,495,308 against 13,912,601 | -0.42 MB | Yes: nine by `.reg` under `files`, the other three (`DHCP`, `Dnscache`, `W32Time`) under `logon_files` |
| (d) `kbswitch.exe` and `AfterglowPorchlight` `Run` values deleted | 13,766,124 against 13,912,601 | -0.15 MB | Yes, under `logon_files` (the engine deletes them in the first user's hive at the first logon and the installed-disk check reads that hive). Measured on the landed image: 14,021,334 against 14,191,407, -0.17 MB. The tray loses the language indicator |
| (e) quick launch bar off (`ShowQuickLaunch` = 0; the target has none) | 13,195,574 against 13,371,402 | -0.18 MB | Yes |
| (d) Source Sans Pro (four fonts, nothing names them) not registered | 13,000,913 against 13,195,574 | -0.20 MB | Yes, under `logon_files` |
| (d) `Fixedsys Excelsior` (two fonts) not registered | 13,138,131 against 13,195,574 | -0.06 MB | No: `Fixedsys` is a font substitute |
| (d) `FreeSans`, `Fixedsys Excelsior` and Source Sans Pro not registered | 12,829,546 against 13,195,574 | -0.37 MB | No: FreeSans is the `System` font substitute |
| (d) print spooler left on instead of off | 13,343,944 against 13,195,574 | +0.15 MB | No: off. Quill's Print dialog still opens |
| (d) `EventLog` off | 12,769,232 against 12,829,546 | -0.06 MB | No: noise |
| (d) `Tcpip`, `Afd`, `Netio`, `Ndisuio` off | 13,288,688 against 13,371,402 | -0.08 MB | No: small, and a network stack nothing was tested without |
| (d) `AudioSrv` off, or `kmixer` off | 13,363,749 / 12,815,511 against 13,371,402 / 12,829,546 | 0 | No: the sound card's drivers load anyway |
| (d) no sound card at all (the page already supports a state made without it) | 13,344,553 against 13,536,659 | -0.19 MB | No: sound stays; not worth losing it |
| (f) pagefile, `PagedPoolSize` | not tried | | There is no paging at 256 MB and the state holds RAM, not the pagefile |

Landed, in `patterns/quill-tryme/reg/quill-state-size.reg` and `patterns/quill-tryme/reg/quill-state-size-logon.reg`: nine services (`Browser`, `Schedule`, `Seclogon`, `Spooler`, `WlanSvc`, `lanmanserver`, `lanmanworkstation`, `winmgmt`, `wuauserv`), the quick launch bar, and, under `[registry] logon_files` (Setup rewrites these after the registry INF: `DHCP`, `Dnscache` and `W32Time` come back as 2, and the fonts' registry values are written later, so the first logon sets them again), those three services and the four Source Sans Pro fonts, and the first user's `kbswitch.exe` (the language indicator) and `AfterglowPorchlight` (the tour's autostart helper) `Run` values. The wallpaper is Quill's own, from `quillify.py --dither 1` as Quill's `prepare-afterglow.sh` makes it: the ordered dither was measured and not adopted (owner decision, RMX-290), and `build-with-remix.sh` has no dither option (its `--wallpaper-dither` flag and `scripts/quill-wallpaper.py` are gone; a breaking change to that script's command line).

| Final configuration | State | First visit to a live desktop (three runs, identical) | Quill's checks |
|---|---:|---:|---|
| Before (trimmed image, Quill's wallpaper) | 14,912,721 | 17,681,780 (17 requests) | `check-state.sh` pass |
| Ordered wallpaper, nine services, no quick launch (measured, not adopted) | 13,536,533 | 16,305,592 | `check-state.sh` pass, `check-clean.ts` pass, `check-host-link.ts` 13 of 15, `check-clipboard.ts` 24 of 30 (as on the untrimmed image), `stage-web.py --check` pass |
| Ordered wallpaper with `logon_files` (measured, not adopted) | 13,167,461 | 15,936,462 | the same checks, `check-state.sh` three runs |
| Quill's own wallpaper with `logon_files` (landed before the `Run` values), built and measured on Quill `fa30e237` | 14,191,407 | 16,960,408 (28 requests) | `check-state.sh` pass (three runs, `failures: []`), `check-clean.ts` pass, `check-host-link.ts` 13 of 15, `check-clipboard.ts` 24 of 30 (the same failures as before), `stage-web.py --check` pass |
| **`Run` values deleted** (landed), built and measured on Quill `fa30e237` | **14,021,334** | **16,790,335** (28 requests) | `check-state.sh` pass (three runs, `failures: []`), `check-clean.ts` pass, `check-host-link.ts` 13 of 15, `check-clipboard.ts` 24 of 30 (the same failures as before), `stage-web.py --check` pass; evidence in `~/Documents/Liminal HQ/Remix builder/Quill state size/run-values/` |

The page, the emulator and the BIOS are 2,769,001 bytes of every first visit and are not the state's. The parts a session fetches after the desktop are unchanged (13.4 MB). The first visit moved from 17.68 MB to 16.96 MB with the `.reg` file, the quick launch bar and `logon_files`. The two `Run` values then took it to 16.79 MB (-0.17 MB). Before them the first visit was 16.96 MB (the old `rl` path's was about 14 to 16 MB, a comparison and not a limit), 1.02 MB more than with the ordered wallpaper, which is what the dither was worth: the owner chose Quill's own wallpaper (RMX-292).

Levers measured above and not used, none touching the wallpaper: FreeSans and `Fixedsys Excelsior` unregistered (about -0.17 MB, but FreeSans is the `System` font substitute), `EventLog` off (-0.06 MB), `Tcpip`, `Afd`, `Netio` and `Ndisuio` off (-0.08 MB, untested without a network stack), and no sound card (-0.19 MB). Together they are at most about 0.5 MB, which gives about 16.3 MB from the landed 16.79 MB. The 2.77 MB of the page, the emulator and the BIOS is the other place to look (a host that compresses the emulator's files would lower it). What it does not show: a real network (the harness is local and unthrottled), and Quill's print path beyond the dialog opening with the spooler off.

## Measured, the latest fork disc

Run on 2026-12-08 with the full `v86` image of `quill-tryme` built on `afterglow-00e24ee.iso` (see [Pin](#pin)) and, as the control, on `afterglow-2db526c.iso` (the disc before it), the same hour, one machine with KVM, the Python engine, `scripts/build-with-remix.sh` on this repository's `main`, Quill `fa30e237` (programs built from a scratch clone) and Quill's own harness, unchanged. The evidence (pictures, manifests, logs, `remix-verify` reports) is in `~/Documents/Liminal HQ/Remix builder/WP-RMX-14/new-disc/`, with a note on what each shows.

| What | 2db526c (control) | 00e24ee |
|---|---:|---:|
| Parts (512, 473 zero) | 53,181,459 | 53,124,505 |
| State, `zstd -22 --ultra` | 13,975,651 | 13,977,856 |
| First visit, to a live desktop (28 requests, three runs identical) | 16,744,652 | 16,746,857 |
| Session total (File > Open, Start menu, Run, paging) | 30,112,351 | 30,103,551 |
| Parts fetched after the desktop | 13,367,939 | 13,356,934 |
| `build-state.sh`, `check-state.sh` (three runs, `failures: []`) | pass | pass |
| `stage-web.py` and `--check`, `check-clean.ts` | not run | pass |
| `remix-verify` | | verified: 25 files, 42 registry values, 33 first-logon actions |

The image on `19688d0` measured 53,173,676 bytes of parts, a 14,021,334 byte state and a first visit of 16,790,335. All three agree within 0.1 MB, which is the noise of a rebuild (about 0.02 to 0.05 MB), so no size change is claimed for any fork change; the first visit is a comparison and not a limit. The new disc's build is 78, 76, 1 and 25 seconds for the install, logon, normal form and parts stages.

What the fork's commits between the two discs (#127 to #133) change for Quill is visible in two pictures: a maximised Quill on `2db526c` shows a second, stale set of caption buttons, and after Restore the window's right edge and menu band are left half repainted; on `00e24ee` the maximised window shows one set and the restored window is whole (#127, #128). The frame clipped to the windows in front (#129), the warning icon's room (#130) and the Porchlight tour fixes (#132, #133) were not exercised: nothing overlaps Quill's window in the saved state, no warning dialog was opened, and the recipe keeps the tour off the desktop. The faster logon saver, savers off by default, Afterfetch and the add-on switch arrived before `2db526c`; the two installed disks list the same 1,690 files by name.

The Rust engine gives the same kit, lock, `explain`, remix disc and install CD as the Python one on this remix (equal bytes), and its `remix-verify` report equals Python's in every field but the screenshots' bytes (RMX-345). The Rust `remix-image` was not run on this disc.

**Finding (RMX-356): the desktop shows no icons at all.** On both `2db526c` and `00e24ee` the shell honours `Advanced\HideIcons = 1` (fork #125), which `desktop.hide_icons = true` writes, and hides every desktop icon, so Quill's two shortcuts are gone as well; the image on `19688d0` showed them. With `desktop.hide_icons = false` and "Applications Manager" added to `desktop.remove_links` the two shortcuts show, with the five stock items (My Documents, My Computer, My Network Places, Internet Browser, Recycle Bin) that the per-item `HideDesktopIcons` values hide; setting `HideIcons` back to 0 from `[registry] logon_files` is refused by the build's installed-disk check. **Resolved (RMX-362, RMX-363):** `desktop.hide_icons` hides through the per-item values only and leaves `HideIcons` out; the same remix then shows Quill's two shortcuts and none of the five stock icons (`WP-RMX-14/hide-stock/`).

Not run on the new disc: `check-host-link.ts`, `check-clipboard.ts`, `check-win16.sh`, Firefox, a real network, the deployed page and mobile browsers. Nothing was published or deployed.

## What the v86 target still needs

Done, since part A listed twelve things: the image (`remix-image`, WP-RMX-15) and the unattended install; automatic logon (the fork leaves it on); the normal form, parts, manifests and the Quill reader fixture; the sound card driver (`ac97` in `[image]`); `desktop.hide_icons` and the four stock links; the installed path of `otvdmw.exe` (`C:\Program Files\otvdm\otvdmw.exe`, read from the installed disk, so the Windows 3.x shortcut is in the pattern); the real wallpaper, programs and host-link helpers; `scripts/build-v86.sh` and its shellcheck; and part B.

Still owed:

1. **`[install]` answers on a `public` remix** (the computer name `QUILLDEMO`, the owner "Quill demo"): the pattern still leaves them out, and the guest shows `MYCOMPUTERNAME` as its domain. A WP-RMX-1 change or an owner decision.
2. **`welcome.tour = "menu"`** is still refused by a kit without Porchlight; on the fork's kit (which has it) the tour does not open, as the cold-boot picture shows.
3. **The sound card's registry values** (`ac97-record-mic`, `ac97-volume-control`): not added. A state saved on the first v86 boot has the card registered and its driver running, but the programs started before plug and play installed v86's card report no sound card (Host Link Status: *No sound card*, *No volume control*); Quill's state build now restarts the guest before saving and checks the guest's own report (Quill SITE-168).
4. **Size.** Done by the trim (WP-RMX-14a) and the [state size](#state-size) work: parts 53.1 MB (the planning default was 80 MB), first visit 16.79 MB with `[registry] logon_files`, the two `Run` values deleted and Quill's own wallpaper (evidence in `~/Documents/Liminal HQ/Remix builder/Quill state size/run-values/`, and `full-quality/` before the `Run` values; 15.94 MB with the ordered dither, not adopted).
5. **Quill's own pull requests** ([What Quill changes](#what-quill-changes-to-adopt-it)).
6. **The four quick-launch icons** the fork's taskbar shows, which the old QAGRR desktop did not.
7. **The two desktop shortcuts were hidden by `hide_icons`** on discs from `2db526c` on; fixed by RMX-362 and RMX-363 (RMX-356, [Measured, the latest fork disc](#measured-the-latest-fork-disc)).

## Changing the contract

A change that Quill can see (a command line, an exit code, a file name, a field in either manifest, the guarantees, the version table) is `quill-contract/2` with a section here saying what changed and why, a decision row, and the same change in INTERFACES.md. `normalForm` and `build-manifest.json` `schema` move only with a new contract number. A change that Quill cannot see (the engine's internals, the install's timing, the order of events) is not a contract change.

## What changed in `quill-contract/2`

Two options on `scripts/build-v86.sh`, passed through by `scripts/build-with-remix.sh`, so a public remix has its source named and its licence package reaches the page that serves its binaries (RMX-377, RMX-378). Nothing else Quill reads moved: `normalForm` is 1, `build-manifest.json` `schema` is 1, `image.json` is unchanged, and the exit codes are the same.

- **`--fork-commit SHA`.** The kit records the fork commit, `SOURCE.txt` names it, and `remix.distribution = "public"` works. A kit with no commit, or another, is refused with exit 2 before any slow step.
- **`--notices DIR`.** The licence package is copied to `DIR` when the build succeeds, instead of being deleted with the stage. Quill packs it with the data.
- **`build-with-remix.sh`** also takes `--ghostwriter-sha256 SUM`. Without it the sum is read from `site/try-reactos/vendor/afterglow-savers/SHA256SUMS` in the Quill checkout, else from `qagrr/qagrr.toml` as before.

A caller that passes neither option runs as under `quill-contract/1`, except that a `public` remix still needs the commit.
