# Engine work packages: overview

The briefs for the remix engine now that it lives in this repository and starts from the source-built Afterglow Remaster. Each `WP-RMX-n.md` is self-contained: a builder (Sonnet) gets one brief and the repository. Read with [FORK-DISC.md](FORK-DISC.md) (the facts every brief rests on), [INTERFACES.md](INTERFACES.md) (the JSON and command-line contracts), [DOC-ERRATA.md](DOC-ERRATA.md) (what the older docs now say wrongly) and [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) (the owner's calls, each with a default).

## What changed

The owner's directives of 2026-12-05 override the docs where they conflict:

1. **This repository holds the whole builder, Python and Rust.** `rl` (reactos-liminal) is retired as the engine. A new engine, `remix-engine`, is a standard-library Python package in `engine/`, with its own `pyproject.toml`, ruff and pytest. It copies `rl`'s leaf modules where they fit (safe paths, hashing, the ISO writer and reader, the `.lnk` writer, `.reg` to INF, the QEMU driver, the hive reader, the FAT walker, the normal form and the parts writer) and nothing tied to `afterglow.cab`, `AGSETUP.CMD`, the patchers or `rl`'s recipe system.
2. **The base is the fork's disc.** RMX-58 is resolved to the Afterglow Remaster built from `liminal-hq-labs/afterglow-for-reactos`. No release exists, so the proxy is a local fork disc (FORK-DISC.md, "Which local discs are which"). WP-RMX-18 moves first.
3. **The finish line is Quill.** Quill's Try ReactOS page runs a remix of the Afterglow Remaster tailored to show Quill off, built by this repository and consumed through a stable contract (WP-RMX-15, WP-RMX-19).
4. **Heavy scratch** goes under `/mnt/games/scratch/remix-builder` on this machine (`REMIX_WORK=/mnt/games/scratch/remix-builder/work`).

## How a fork-base remix is built

A remix is still a delta on a published disc: extract, guard every file by the kit's SHA-256, add, rewrite, read back. `reactos.cab` is never changed. What changes from the plan is how the delta reaches Setup (FORK-DISC.md, "the three hooks"):

| Stage (`id`) | What it does on the fork disc |
|---|---|
| `folder` | Read `remix.toml` and `remix.lock.json`, resolve against the kit and the schema, refuse keys the base cannot apply |
| `base` | Check the ISO's SHA-256 and size against `kit.json`, and the kit against its `SHA256SUMS` |
| `extract` | `xorriso -osirrox` into the work folder; every file checked against `disc-tree.json` |
| `cabinet` | Write `i386/remix.cab` (gcab, MSZIP, fixed times) and `i386/remix.inf`; write `i386/remixreg.inf` (the hive INF: default-user and machine values, `Run` entries, the first-logon `RunOnce`); add `Cabinet = remix.cab` and `AddReg = remixreg.inf,AddReg` to `txtsetup.sif`; set `[Shell] CustomDefaultThemeFile` in `i386/unattend.inf` |
| `live` | The live environment: the same `[Shell]` line in `reactos/unattend.inf`, the remix's wallpapers in `reactos/Web/Wallpaper/`, its desktop links in `Profiles/All Users/Desktop/`. Its binary registry is not changed |
| `iso` | Boot names in `freeldr.ini`, `check_no_answers`, write the disc reproducibly (mkisofs with the fork's flags, fixed dates, a hybrid MBR), read it back |
| `licences` | `REMIX-README.txt` and `REMIX-CHANGES.txt` on the disc and in the cabinet, the payload manifest, `inventory.json` |
| `boot_install`, `boot_logon` | The test boot (`remix-verify`): install from the test CD under KVM, wait for the first logon's nonce on COM1, screenshots, check the installed disk |
| `image_install`, `image_logon`, `image_normal`, `image_parts` | The `v86` target (`remix-image`): the same install with the remix's `[install]` answers, then the normal form and the zstd parts Quill's page reads |

The CLI and event contracts in `docs/cli.md` and `docs/events.md` stay as they are on the Rust side; the engine replaces `rl` behind them (INTERFACES.md lists the four changes: the engine's name, `source: engine`, `kind_of` on `artefact`, and new error codes and stage ids).

## Package layout

```text
engine/
  pyproject.toml            remix-engine; requires-python >=3.12; no dependencies; dev extras ruff and pytest
  src/remix_engine/
    __main__.py cli.py      the command table; one module per command under commands/
    commands/               probe, doctor, schema, explain, lock, inventory, kit, remix_iso, remix_verify, remix_image
    events.py errors.py     the event writer and EngineError(code, message, detail, subject)
    work.py locks.py        the work folder, flock locks (from rl's paths.py and vmlock.py)
    safepaths.py hashing.py canonical.py   from rl; canonical JSON
    isoread.py isowrite.py  xorriso extraction and the PVD and El Torito reader; the reproducible writer (from rl's isobuild.py)
    disctree.py probe.py    tree listing, base-kind detection
    inf.py cab.py           INF reading and writing, txtsetup edits; gcab cabinets and cabextract listing
    recipe.py schema.py lockfile.py         WP-RMX-1
    inventory.py            WP-RMX-4a
    kit.py                  WP-RMX-2
    delta/                  WP-RMX-3: plan.py, cabinet.py, hiveinf.py, regtoinf.py, firstlogon.py, lnk.py, live.py, notices.py, payload.py
    vm/                     WP-RMX-9: vm.py, ppm.py, procinfo.py, testcd.py, verify.py, fat.py (mtools), hive.py
    image/                  WP-RMX-15: install.py, fatwalk.py, fatcheck.py, hivenormal.py, normalform.py, zerofree.py, parts.py, manifest.py
  tests/                    pytest; fixtures/ holds a synthetic fork disc tree (no ReactOS binaries)
patterns/                   the remix patterns (TOML), including quill-tryme (WP-RMX-19)
```

## Order and dependencies

```text
WP-RMX-18  Engine package and fork base probe
   ├──> WP-RMX-1   Recipe keys, schema, explain, lock        ┐ run side by side:
   └──> WP-RMX-4a  Licence inventory for the fork disc       ┘ separate modules and command files
             └──> WP-RMX-2  Base kit  (needs 1 for base.json's registry list, 4a for inventory.json)
                     └──> WP-RMX-3  Delta assembler remix-iso
                             └──> WP-RMX-9  Test boot remix-verify
                                     └──> WP-RMX-15  v86 image remix-image
                                             └──> WP-RMX-19  Quill try-me remix and contract
                                                     └──> WP-RMX-20  Engine packaging
```

| Wave | Engine (Python, one builder unless noted) | Beside it (Rust, from `docs/work-packages.md`) | Estimate |
|---|---|---|---|
| E0 | WP-RMX-18 | WP-RMX-5 (folder model), WP-RMX-8 (preview) | 2 builder-days |
| E1 | WP-RMX-1 and WP-RMX-4a (two builders) | WP-RMX-4b (licence checker) | 2 and 1.5 days |
| E2 | WP-RMX-2 | WP-RMX-17 (licence manager), WP-RMX-6 (patterns, now against `remix-engine schema`) | 1.5 days |
| E3 | WP-RMX-3 | WP-RMX-7 (build driver, spawning `remix-engine`) | 3.5 days |
| E4 | WP-RMX-9; WP-RMX-19 part A (the contract doc and the pattern) can start | — | 2.5 days |
| E5 | WP-RMX-15 | — | 3 days |
| E6 | WP-RMX-19 part B (end to end with Quill), WP-RMX-20 | WP-RMX-13 (app packaging) | 2 and 1 days |

About 19 builder-days of engine work, plus lead review. The CLI path to Quill's image does not wait for the app.

**Shared files.** WP-RMX-18 writes `cli.py` with every command stubbed, each in its own `commands/NAME.py`, so later packages own only their command module and never edit `cli.py`. `pyproject.toml` and `.github/workflows/ci.yml` belong to WP-RMX-18 and WP-RMX-20; any other package that needs a change there asks the lead. `canonical.py`, `errors.py` and `events.py` are WP-RMX-18's; a new error code is a one-line addition the lead merges.

## Rules every brief shares

- **Writing.** Canadian English, real em dashes, sentence case, no hard-wrapped markdown, SPDX headers on every Python, TOML, YAML and shell file (`AGENTS.md`). Tabs in Python (ruff `indent-style = "tab"`, line length 140, rules `E F W I B UP SIM`, `W191` ignored), as `rl` did.
- **Tests run under limits:** `cd engine && ulimit -v 4000000 && timeout 600 python3 -m pytest -q` (a test that needs QEMU or a real disc is marked `qemu` or `disc` and skipped by default; `-m disc` runs them with `REMIX_TEST_ISO` set). `ruff check engine && ruff format --check engine`. Never run two QEMU guests at once on this machine; take `$REMIX_WORK/locks/qemu.lock`.
- **Real-disc runs** use the proxy `/mnt/games/scratch/remix-builder/base/afterglow-65534646.iso` (SHA-256 `832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde`) and `REMIX_WORK=/mnt/games/scratch/remix-builder/work`. Check `df -h /mnt/games` first and keep 20 GB free. Nothing large in `/tmp` or `/home`.
- **Evidence** goes to `~/Documents/Liminal HQ/Remix builder/<package>/` with a `NOTES.md` saying what each capture shows and does not verify.
- **Docs.** A package that changes behaviour updates the topic page it names; `SPEC.md`, `docs/decisions.md` and `docs/work-packages.md` are the lead's, so a builder writes the rows it wants into its pull request description under "Decision rows for the lead".
- **Git.** One branch per package (`feat/engine-<topic>`), explicit `git add` paths, Conventional Commits written to a file, never push or merge unless asked.
- **Never** edit `~/source/liminal-hq-labs/reactos-liminal` or `/mnt/games/afterglow-for-reactos`; read and copy only. A copied file keeps a first-line summary and gains the house header, with a comment naming the `rl` module and commit it came from.

## The briefs

| Brief | Plain name |
|---|---|
| [WP-RMX-18](WP-RMX-18.md) | Engine package and fork base probe |
| [WP-RMX-1](WP-RMX-1.md) | Recipe keys, schema, explain and lock |
| [WP-RMX-4a](WP-RMX-4a.md) | Licence inventory for the fork disc |
| [WP-RMX-2](WP-RMX-2.md) | Base kit |
| [WP-RMX-3](WP-RMX-3.md) | Delta assembler `remix-iso` |
| [WP-RMX-9](WP-RMX-9.md) | Test boot `remix-verify` |
| [WP-RMX-15](WP-RMX-15.md) | The `v86` image `remix-image` |
| [WP-RMX-19](WP-RMX-19.md) | Quill try-me remix and its contract |
| [WP-RMX-20](WP-RMX-20.md) | Engine packaging |
