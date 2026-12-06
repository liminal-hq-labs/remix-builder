# WP-RMX-19 — Quill try-me remix and its contract

The remix of the Afterglow Remaster that Quill's Try ReactOS page runs, expressed as a pattern any Quill checkout can build, and the stable contract between this repository and Quill. Part A (the contract and the pattern) needs WP-RMX-1; part B (end to end, through Quill's own harness) needs WP-RMX-15. Read `docs/briefs/engine/INTERFACES.md` ("The `v86` output"), `docs/briefs/engine/WP-RMX-15.md` and, read-only, Quill at `/home/scott/source/experiments/quill16` (`site/try-reactos/README.md`, `site/try-reactos/qagrr/`, `tools/stage-web.py`, `.github/workflows/reactos-qagrr.yml`, `docs/plans/web-demo.md`), and `/home/scott/source/liminal-hq-labs/v86-host-link/SPEC.md`.

## Why

The end goal: Quill's page (`site/try-reactos/`, v86 0.5.473, 256 MB guest, 4 GiB disk in 8 MiB zstd parts, a saved state) shows Quill on the Afterglow Remaster. Today it runs QAGRR, built with `rl` from the old pipeline's compact recipe. With `rl` retired, Quill needs the same thing from this repository, on the fork base, through an interface that will not move under it.

## What QAGRR does today, and where each piece goes

| QAGRR (`site/try-reactos/qagrr/qagrr.toml`) | `quill-tryme` on the fork base |
|---|---|
| `extends = "rl:recipes/afterglow-compact.toml"` (a trim) | `extends = "base:afterglow"`; a full install, no trim (none on the fork yet, WP-RMX-14); the network drivers stay but the page has no network card |
| `[install] computer_name = "QUILLDEMO"`, `owner_name = "Quill demo"` | the same `[install]` keys (`v86` target only) |
| `settings.icon_size = 32`, `hide-desktop-icons`, `mouse-linear`, `regional-canada` | `desktop.icon_size = 32`, `desktop.hide_icons = true`, `mouse.linear = true`; English (Canada) is already the fork's default (fork SETUP-27, SETUP-28) |
| `settings.wallpaper = "C:\ReactOS\Quill Afterglow.bmp"` | `[[wallpapers.extra]]` "Quill Afterglow" (a 1024 × 768 24-bit BMP Quill's `quillify.py` makes) and `wallpapers.default = "Quill Afterglow"` |
| `ac97-preinstall`, `ac97-record-mic`, `ac97-volume-control` (`rl` settings files) | `[image] audio = "ac97"` (the install sees an AC'97 card, so Setup installs its driver); the record and volume values as a `[registry] files` `.reg` once WP-RMX-15 shows which the fork needs |
| `quill-run.reg`: `Run` values `Quill`, `HostLink`, `HostLinkTray`, and error reporting off | three `[[startup]]` entries; the error-reporting values in `reg/quill-errors.reg` |
| `remove_desktop_shortcuts = ["Applications Manager", "Command Prompt", "Read Me"]` | `desktop.remove_links` with the fork's link names (read them from the kit's `base.json` `live_links` and the installed desktop in WP-RMX-9's frames) |
| `[[files]]` to `C:\Quill\`: `QUILL32.EXE`, `QUILLPIC.DLL`, `QUILLPDF.DLL`, `QUILL.EXE`, the host-link helpers `HOSTLINK.EXE`, `HLAUDIO.DLL`, `HLSYS.DLL`, `HLPOWER.DLL`, `HLLOG.DLL`, `HLTIME.DLL`, `HLTRAY.EXE`, icons `QUILLDESK.ICO`, `QUILL31DESK.ICO`, documents `DEMO.QLD`, `DEMO.RTF`, `DEMO16.QLD`, `DEMO16.RTF`, `QUILL.HLP` | the same `[[files]]`, each with a `component` |
| `AGQUILL.SCR` (Ghostwriter) built from afterglow-savers to `ReactOS/system32/` | a `[[files]]` entry to `C:\ReactOS\system32\AGQUILL.SCR`, component `ghostwriter` (the fork does not ship it, fork SHELL-100) |
| Shortcuts "Quill", "Quill (Windows 3.x, slow)" (through `C:\Program Files\otvdm\otvdmw.exe`), "Sound test" | `[[shortcuts]]` "Quill" and, when the kit has `optional-winevdm` and WP-RMX-9 confirms the installed path of `otvdmw.exe`, the Windows 3.x one; "Sound test" dropped (owner may restore) |
| Porchlight did not exist | `welcome.tour = "menu"` so the tour never covers Quill on a cold boot (needs WP-RMX-1 to accept `menu` as a no-op with a warning on a base without Porchlight; see OPEN-QUESTIONS) |
| `build-with-rl.sh`: `rl install`, `rl image`, `rl parts`, `rl manifest` | `scripts/build-v86.sh` (below): `remix-engine kit` (cached), `lock`, `remix-iso --install-cd`, `remix-image` |

## Finish line

**Part A — contract and pattern (after WP-RMX-1).**

1. `patterns/quill-tryme.toml`, a valid pattern (a `[pattern]` table plus the recipe, under 120 lines) with every row above, placeholder `source` paths for Quill's files under `files/Quill/`, `wallpapers/quill-afterglow.bmp`, `reg/quill-errors.reg`, and `[[components]]` `quill` (`Apache-2.0 OR MIT`, source `https://github.com/liminal-hq-labs/quill`), `v86-host-link` (the licence in that repository's `LICENSE*` files; read it, do not assume) and `ghostwriter` (`Apache-2.0 OR MIT`, afterglow-savers at the pinned commit). `remix.target = "v86"`, `remix.distribution = "public"`, `[image]` with `size_mib = 4096`, `chunk = 8388608`, `level = 19`, `audio = "ac97"`, `memory_mb = 256`. It resolves under `remix-engine explain` against the proxy kit with only the expected refusals.
2. `docs/quill.md`: **the contract**, versioned `quill-contract/1`:
   - **Pin.** Quill pins this repository by tag and commit in `site/try-reactos/remix-builder.pin` (two lines, as `reactos-liminal.pin` is today) and the base disc by SHA-256 in its remix folder's `[base]`.
   - **Input.** A remix folder Quill owns (default `site/try-reactos/remix/`), made once with `remix init --pattern quill-tryme` (or by copying the pattern), whose `files/`, `wallpapers/` and `reg/` Quill's own script fills from its build and the vendored host-link helpers before each build. The remix builder never builds Quill (RMX-24).
   - **Command.** `scripts/build-v86.sh --remix DIR --iso ISO --out DIST [--work DIR] [--extra quill_commit=SHA]` — exit 0 with `DIST` complete, 1 on a build failure (the last `error` event on standard error), 2 on a usage error; `--events FILE` keeps the event stream. Later the same through `remix build --target v86` (WP-RMX-7); the script stays as a thin alias.
   - **Output.** `DIST/parts/` and `DIST/build-manifest.json` exactly as INTERFACES.md, which is what Quill's `build-state.sh DIST`, `check-state.sh DIST` and `tools/stage-web.py DIST` read today; the state files (`state.l22.bin.zst`, `state.audio.json`) stay Quill's (its harness makes them).
   - **Guarantees.** The guest boots to the desktop with no logon prompt, starts `Quill`, `HostLink` and `HostLinkTray` from `Run`, has `serial.sys` and COM1 free for the host link, no network card is needed, the mouse is linear, the desktop icons are hidden, and the tour does not start. A contract change is a new `quill-contract/N` with a section saying what changed; `normalForm` and `build-manifest.json` `schema` move only with it.
   - **What Quill changes to adopt it** (Quill's own pull requests, listed, not made here): a `build-with-remix.sh` beside `build-with-rl.sh`, the remix folder, the pin file, and the workflow's image job switched over.
3. `scripts/build-v86.sh` (with header and shellcheck clean): checks its arguments, runs the four engine commands with `--events` into one file, and writes nothing outside `--out` and the work folder.

**Part B — end to end (after WP-RMX-15).**

1. On this machine: a remix folder made from the pattern in `/mnt/games/scratch/remix-builder/quill/remix/`, filled with Quill's built programs and documents (from a Quill checkout's existing build output or `--build-quill` there; read-only use of the Quill repository, outputs copied out), the vendored host-link helpers from Quill's `site/try-reactos/vendor/v86-host-link/`, and the wallpaper from Quill's `quillify.py`; then `scripts/build-v86.sh` against the proxy disc into `/mnt/games/scratch/remix-builder/quill/dist/`.
2. Quill's own harness, run from its checkout without changing it, against that `DIST`: `site/try-reactos/qagrr/build-state.sh DIST`, `check-state.sh DIST`, `tools/stage-web.py DIST --out /mnt/games/scratch/remix-builder/quill/site`. All three succeed; the page, served locally, restores the state and shows Quill's demo letter on the Afterglow desktop, and the host link's clipboard works (Quill's existing checks `check-host-link.ts` and `check-clipboard.ts` where they run headless).
3. Evidence in `~/Documents/Liminal HQ/Remix builder/WP-RMX-19/`: the page's screenshot after restore, the cold-boot frame, `build-manifest.json`, `parts/manifest.json`, the parts' total size and the state's size against QAGRR's (about 51 to 55 MB and 13 to 14 MB), the harness logs, and `NOTES.md` (what is shown; not shown: Pages deployment, mobile browsers, a public URL).

## Owns

`patterns/quill-tryme.toml`, `docs/quill.md`, `scripts/build-v86.sh`, `engine/tests/test_pattern_quill.py`, the evidence folder.

## Must not touch

Quill's repository and v86-host-link (read and run only; every output goes under `/mnt/games/scratch/remix-builder/quill/`), `engine/src/` (a missing capability goes to its package's owner through the lead), `crates/`, `SPEC.md`, `docs/decisions.md`, `docs/work-packages.md`.

## Budget

- Part B's build under 30 minutes; Quill's state harness as long as it takes today (it is Quill's).
- Parts under 80 MB and a state under 25 MB compressed, or a note in the evidence on why not and what would cut it (trim on the disc, WP-RMX-14).
- The guest fits in 256 MB: if the fork's full install does not reach the desktop in v86 at 256 MB, record it, retry at 384 MB, and raise it as an owner decision rather than changing Quill's default.

## Tests

`cd engine && ulimit -v 4000000 && timeout 600 python3 -m pytest -q tests/test_pattern_quill.py` — the pattern resolves against the synthetic kit and the expected keys reach the lock; `shellcheck scripts/build-v86.sh`; markdownlint on `docs/quill.md`. Part B is a recorded hand run.

## Interfaces

**Exposes:** the contract `quill-contract/1` in `docs/quill.md`; `scripts/build-v86.sh`'s command line and exit codes; `DIST/` as INTERFACES.md (copied in WP-RMX-15's brief).

**Consumes:** `remix-engine kit`, `lock`, `remix-iso --install-cd`, `remix-image` (WP-RMX-2, 1, 3, 15); Quill's `build-state.sh`, `check-state.sh`, `stage-web.py` and its page (unchanged).

## Estimate

Part A 1 builder-day; part B 1.5 builder-days plus the harness runs.
