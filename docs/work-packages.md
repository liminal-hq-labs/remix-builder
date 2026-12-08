# Work packages

Every package has one builder, one branch and one merge to this repository's `main`; engine (Python) and Rust packages alike land here (RMX-61, RMX-62). Each package's whole brief is in [briefs/engine/](briefs/engine/README.md) or [briefs/rust/](briefs/rust/README.md) as `WP-RMX-<n>.md`; the briefs win over any summary on this page, and [briefs/engine/INTERFACES.md](briefs/engine/INTERFACES.md) is the contract between them ([briefs/RECONCILIATION.md](briefs/RECONCILIATION.md) records how the two sides were brought together). Evidence goes to `~/Documents/Liminal HQ/Remix builder/<package>/`, with a note on what each capture shows and does not verify. Always pair a package code with its plain name in reports. Numbers such as 3.3 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

## The goal

Packaging (WP-RMX-13), ready for Quill: Quill's Try ReactOS page runs a remix of the Afterglow Remaster built by this repository from the fork disc, consumed through `out/v86/` and `docs/quill.md` (RMX-75). The CLI path to Quill's image does not wait for the app.

## The packages

| Package | Plain name | Side | Brief | Estimate | Status | Starts after |
|---|---|---|---|---|---|---|
| WP-RMX-0 | Remix specification | docs | — | — | **done** (`SPEC.md`, `docs/`) | — |
| WP-RMX-18 | Engine package and fork base probe | engine | [WP-RMX-18](briefs/engine/WP-RMX-18.md) | 2 days | **done** (RMX-91 to RMX-94) | — |
| WP-RMX-5 | Rust workspace and the remix folder | Rust | [WP-RMX-5](briefs/rust/WP-RMX-5.md) | 3.5 days | **done** (rows RMX-79 to RMX-82) | now |
| WP-RMX-8 | Preview and wallpaper conversion | Rust | [WP-RMX-8](briefs/rust/WP-RMX-8.md) | 2 days | **done** (phase 1 the crate, phase 2 `remix preview` and the conversion in `add wallpaper`; RMX-131, RMX-132, RMX-144, RMX-145) | now (phase 2 after WP-RMX-5) |
| WP-RMX-1 | Recipe keys, schema, explain and lock | engine | [WP-RMX-1](briefs/engine/WP-RMX-1.md) | 2 days | **done** (RMX-95 to RMX-103) | WP-RMX-18 |
| WP-RMX-4a | Licence inventory for the fork disc | engine | [WP-RMX-4a](briefs/engine/WP-RMX-4a.md) | 1.5 days | **done** (RMX-104 to RMX-114) | WP-RMX-18 |
| WP-RMX-4b | Licence package checker | Rust | [WP-RMX-4b](briefs/rust/WP-RMX-4b.md) | 2 days | **done** (RMX-123 to RMX-130) | now |
| WP-RMX-2 | Base kit | engine | [WP-RMX-2](briefs/engine/WP-RMX-2.md) | 1.5 days | **done** (RMX-115 to RMX-122) | WP-RMX-1 and WP-RMX-4a |
| WP-RMX-7 | Build driver | Rust | [WP-RMX-7](briefs/rust/WP-RMX-7.md) | 3.5 days | **done**, and run against the real engine (RMX-83 to RMX-90, RMX-146) | WP-RMX-5 (a fake engine until WP-RMX-3) |
| WP-RMX-17 | Licence manager and packaged sources | Rust | [WP-RMX-17](briefs/rust/WP-RMX-17.md) | 3 days | **done** (RMX-138 to RMX-143) | WP-RMX-5; WP-RMX-4b for `licences check` |
| WP-RMX-3 | Delta assembler `remix-iso` | engine | [WP-RMX-3](briefs/engine/WP-RMX-3.md) | 3.5 days | **done** (RMX-153 to RMX-161) | WP-RMX-2 |
| WP-RMX-6 | Patterns | Rust (TOML) | [WP-RMX-6](briefs/rust/WP-RMX-6.md) | 0.5 day | **done** (RMX-133 to RMX-137) | WP-RMX-5 and WP-RMX-1 |
| WP-RMX-10 | App shell and editing screens | Rust (app) | [WP-RMX-10](briefs/rust/WP-RMX-10.md) | 5 days | **done** (RMX-203 to RMX-212) | WP-RMX-5 and WP-RMX-8 |
| WP-RMX-9 | Test boot `remix-verify` | engine | [WP-RMX-9](briefs/engine/WP-RMX-9.md) | 2.5 days | **done**: the first real boots (RMX-162 to RMX-169) | WP-RMX-3 |
| WP-RMX-11 | Licence manager, build and result screens | Rust (app) | [WP-RMX-11](briefs/rust/WP-RMX-11.md) | 4 days | **done** (RMX-213 to RMX-221) | WP-RMX-10, WP-RMX-7, WP-RMX-17 |
| WP-RMX-19 | Quill try-me remix and its contract | engine | [WP-RMX-19](briefs/engine/WP-RMX-19.md) | 2 days | **done**: part A the pattern and `quill-contract/1`, part B end to end through Quill's harness (RMX-180 to RMX-188) | part A (pattern, `docs/quill.md`): WP-RMX-1; part B (end to end with Quill): WP-RMX-15 |
| WP-RMX-15 | The `v86` image `remix-image` | engine | [WP-RMX-15](briefs/engine/WP-RMX-15.md) | 3 days | **done** (RMX-170 to RMX-179) | WP-RMX-9 |
| WP-RMX-12 | Accessibility, keyboard and locales pass | Rust (app) | [WP-RMX-12](briefs/rust/WP-RMX-12.md) | 2 days | **done** (RMX-222 to RMX-230) | WP-RMX-10 and WP-RMX-11 |
| WP-RMX-20 | Engine packaging | engine | [WP-RMX-20](briefs/engine/WP-RMX-20.md) | 1 day | **done** (RMX-189 to RMX-197) | WP-RMX-15 |
| WP-RMX-13 | Packaging | Rust | [WP-RMX-13](briefs/rust/WP-RMX-13.md) | 2.5 days | **done**, no AppImage or MSI built (RMX-231 to RMX-234) | WP-RMX-7 and WP-RMX-20 (CLI bundle); WP-RMX-11 (app packages) |
| WP-RMX-14a | Trim on the fork disc, the engine | engine | [WP-RMX-14](briefs/engine/WP-RMX-14.md) | 5 days | **done**: `[trim]`, the groups and profiles, the audit, boots of `minimal`, every group and `quill-tryme` (RMX-236 to RMX-249) | the owner's go |
| WP-RMX-14b | Trim on the fork disc, Rust and S5 | Rust (app) | [WP-RMX-14](briefs/engine/WP-RMX-14.md) | 2 days | **done**: `trim-on-disc` an engine capability, `remix init --pattern minimal`, S5 System trim (RMX-279 to RMX-285) | WP-RMX-14a |
| WP-RMX-DRIVE | Drive Remix Builder | Rust (app) | [docs/drive.md](drive.md) | 1 day | **done** (RMX-347 to RMX-349); needs Lintel's WP-UIK-D6 and D9 | WP-RMX-10 and WP-RMX-11 |
| WP-RMX-16 | WSL 2 and container engines | both | none yet | — | **later**: Build on Windows and macOS (RMX-16) | the owner's go |

About 19 builder-days of engine work and 28 of Rust in the plan, plus about half a day of lead review per package, and about 7 more for the trim. Its brief, [briefs/engine/WP-RMX-14.md](briefs/engine/WP-RMX-14.md), was written on the owner's go and split in two; the measurements are [briefs/engine/WP-RMX-14A-MEASURED.md](briefs/engine/WP-RMX-14A-MEASURED.md).

## Work outside the plan

Packages the owner asked for after the plan, each with one branch and one merge; their rows files are in `docs/briefs/`.

| Work | Side | Status |
|---|---|---|
| First CI run fixes | engine, CI | **done**: the fixture disc with either ISO writer, `python3` for the Rust tests, the address-space limit test (RMX-258 to RMX-260) |
| CI image | CI | **done**: `docker/ci/Dockerfile`, `ci-image.yml`, every container job pinned to its digest through a pull request (RMX-261 to RMX-266, [ci-image.md](ci-image.md)) |
| AppImage | Rust (packaging) | **done** locally: `packaging/app/build-appimage.sh` with Docker, and the dispatch-only `appimage.yml`, never run on GitHub (RMX-267 to RMX-270) |
| App artwork | Rust (app) | **done**: the pattern cards' desktop pictures, the logo, the About window; the Lintel request written, not yet handed over (RMX-271 to RMX-278) |
| Quill state size | engine (patterns, scripts) | **done**: services and the quick launch bar off, `logon_files`, Quill's own wallpaper (the ordered dither is measured, not adopted); first visit 17.68 to 16.96 MB (RMX-250 to RMX-257, RMX-290 to RMX-292, [quill.md](quill.md), "State size") |
| Logon registry | engine | **done**: `[registry] logon_files`; first visit 15.94 MB, against about 14 to 16 MB for the old `rl` path (a comparison; RMX-255 to RMX-257, RMX-288) |

## Order and waves

At most three builders at once; packages that write the same file never run together. A package starts when everything in its "Starts after" column has merged.

| Wave | Builders (max 3) | Why they do not collide |
|---|---|---|
| 1 | WP-RMX-18 | **done**: `engine/`, the engine CI jobs |
| 2 | **done**: WP-RMX-1, WP-RMX-8 (phase 1, the crate), WP-RMX-5 | `recipe.py`, `schema.py`, `lockfile.py` and their command files (WP-RMX-18 stubbed every command, so nobody edits `cli.py`); `crates/remix-preview`; the root workspace, `remix-model`, `remix-cli`, `remix-events` |
| 3 | **done**: WP-RMX-4a, WP-RMX-4b, WP-RMX-7 | `inventory.py`; `crates/remix-licence`; `crates/remix-cli/src/build/`, `remix-events`, `errors/catalogue.toml` |
| 4 | **done**: WP-RMX-2, WP-RMX-17, WP-RMX-6 then WP-RMX-8 (phase 2) in one slot | `kit.py`; `crates/remix-sources`, `src/cmd/licences*`; `patterns/`, then `src/cmd/preview.rs` and `src/cmd/add/wallpaper.rs` (each changes only its own row of `src/cmd/mod.rs`) |
| 5 | **done**: WP-RMX-3, WP-RMX-10, WP-RMX-19 (part A) | `engine/src/remix_engine/delta/`; `apps/remix-app/`; `patterns/quill-tryme.toml`, `docs/quill.md` |
| 6 | **done**: WP-RMX-9, WP-RMX-11 | `vm/`; the app's S7 to S9 modules (WP-RMX-10 merged) |
| 7 | **done**: WP-RMX-15, WP-RMX-12 | `image/`; the app's focus, shortcut and catalogue checks |
| 8 | **done**: WP-RMX-20, WP-RMX-19 (part B) | `scripts/build-engine.sh`, `engine.toml`, the `Engine package` job; `scripts/build-v86.sh` and the end-to-end evidence with Quill |
| 9 | **done**: WP-RMX-13 | `packaging/`, the `bundle` job |
| 10 | **done**: WP-RMX-14a, then WP-RMX-14b with the state size, then the logon registry | `engine/src/remix_engine/trim/`, `delta/`; `crates/remix-model`, the app's S5; `patterns/quill-tryme*`; `schema.py`, `delta/plan.py` |

Never together: WP-RMX-10 with WP-RMX-11 or WP-RMX-12 (one app); two packages that both add crates to the root `Cargo.toml`; two engine packages that change `pyproject.toml`, `errors.py`, `events.py` or `canonical.py` (WP-RMX-18's; a new error code is a one-line change the lead merges); two packages that edit `.github/workflows/ci.yml` (WP-RMX-18, WP-RMX-20 and WP-RMX-13 each add jobs, in different waves). WP-RMX-7's real-engine evidence runs after WP-RMX-3 (an `iso` build) and WP-RMX-15 (a `v86` build).

## The first demo

"Pick a pattern, change a wallpaper and a shortcut, see the licence package, build, boot the result." CLI first, after wave 6 (WP-RMX-9 and WP-RMX-7 merged):

```sh
remix init ~/Remixes/sunset --pattern dark --base-iso /mnt/games/scratch/remix-builder/base/afterglow-19688d0.iso
cd ~/Remixes/sunset
remix add component my-photos --name "My photos" --licence CC-BY-4.0 --copyright "2026 Scott Morris"
remix add wallpaper ~/Pictures/lake.jpg --name "Lake" --component my-photos --default
remix add shortcut "Notepad" 'C:\ReactOS\notepad.exe'   # Notepad's installed path on the fork: WP-RMX-9 confirms it
remix licences list      # ReactOS, Wine, WineVDM, Wine Gecko, the Afterglow fork's components, My photos; no warnings
remix licences sources   # sizes of each packageable source, nothing fetched yet
remix licences include reactos remix-folder && remix licences fetch   # optional: package two sources
remix build --test-boot   # the disc, the package, then QEMU: install, first logon, screenshots
```

Then the same in the app: Start → the Dark card → Wallpapers and icons → Add wallpaper (dialog D1 offers a licence, optional) → Apps and files → Add shortcut → Licences and sources shows "My photos", every check passing, and the Sources tab with two sources ticked and fetched → Check and build → Build and test-boot → Result with the desktop screenshot showing Lake as the wallpaper and the Notepad shortcut on the desktop. Evidence goes to `~/Documents/Liminal HQ/Remix builder/first-demo/`: the folder, `out/receipt.json`, the package, the screenshots, and the CLI journal that recreates the folder.

## The Quill demo

The finish line (after wave 9): Quill's remix folder, made from `quill-tryme`, built with `remix build` (`remix.target = "v86"`) from the CLI bundle, then Quill's own `build-state.sh`, `check-state.sh` and `stage-web.py` on `out/v86/`, and the page served locally restoring the state on the Afterglow desktop with Quill's demo letter. Evidence goes to `~/Documents/Liminal HQ/Remix builder/WP-RMX-19/` and `WP-RMX-13/`.
