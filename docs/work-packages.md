# Work packages

Every package has one builder, one branch and one merge to `main` (or, for a Python package, to `reactos-liminal`'s `main`). Evidence goes to `~/Documents/Liminal HQ/Remix builder/<package>/`, with a note on what each capture shows and does not verify. Always pair a package code with its plain name in reports. Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`); numbers such as 3.3 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

## Where each package lands now

The builder has its own repository (RMX-1.1), so the plan's packages split between two homes. The Rust packages land here, with the plan's `remix/` prefix dropped from every path (the plan's `remix/crates/remix-licence` is `crates/remix-licence`, and its `remix/apps/remix-builder/` is `apps/remix-app/`). The Python packages change `rl` and land in [reactos-liminal](https://github.com/liminal-hq-labs/reactos-liminal) as that repository's pull requests; this repository then moves its pin (`engine.toml`, RMX-53) to the tag that carries them.

| Package | Plain name | Home | Status | Can start |
|---|---|---|---|---|
| WP-RMX-0 | Remix specification | here | **done** (this repository's `SPEC.md` and `docs/`) | — |
| WP-RMX-1 | Recipe keys for remixes | reactos-liminal (Python) | not started | now |
| WP-RMX-5 | Rust workspace and the remix folder | here | scaffolded (workspace, crate stubs, command table, CI); the folder model and the commands are the work | now |
| WP-RMX-8 | Preview and wallpaper conversion | here | crate stub | now |
| WP-RMX-4a | Licence inventory | reactos-liminal (Python) | not started | after WP-RMX-1 |
| WP-RMX-4b | Licence package checker | here | crate stub (the codes only) | now |
| WP-RMX-17 | Licence manager and packaged sources | here | not started | after WP-RMX-5 |
| WP-RMX-2 | Base kit | reactos-liminal (Python) | not started | after WP-RMX-4a |
| WP-RMX-7 | Build driver | here | not started | after WP-RMX-5 |
| WP-RMX-6 | Patterns | here | not started | after WP-RMX-1 |
| WP-RMX-3 | Delta assembler `rl remix-iso` | reactos-liminal (Python) | not started | after WP-RMX-2 |
| WP-RMX-9 | Test boot | reactos-liminal (Python) | not started | after WP-RMX-3 |
| WP-RMX-10 | App shell and editing screens | here | window skeleton only | Lintel is far enough ([lintel.md](lintel.md)); best after WP-RMX-5 |
| WP-RMX-11 | Licence manager, build and result screens | here | not started | after WP-RMX-10 |
| WP-RMX-12 | Accessibility, keyboard and locales pass | here | not started | after WP-RMX-10 and 11 |
| WP-RMX-13 | Packaging | here | not started | after WP-RMX-10 |
| WP-RMX-14 | Trim on the disc | reactos-liminal, then here | later | RL-85.2 |
| WP-RMX-15 | The `v86` target and QAGRR as a remix | both | later | — |
| WP-RMX-16 | WSL 2 and container engines | here | later | — |
| WP-RMX-18 | A base kit for the Afterglow fork's disc | the fork and here | proposed (RMX-58) | an owner decision |

WP-RMX-18 is new, not in the plan: see RMX-58 in [decisions.md](decisions.md) and [registry-values.md](registry-values.md).

## The packages

Each package has one builder (Sonnet), a brief with the finish line, the files it owns, what it must not touch, a budget and tests. All new tests run under `ulimit -v 4000000` and `timeout`. Python packages run `ruff` and `pytest`; Rust packages run `rustfmt` (hard tabs), `clippy -D warnings` and `cargo nextest`. Each updates `SPEC.md` and `docs/decisions.md` (new rows prefixed `RMX-`) in the same change.

### Can start now, without the app or the toolkit

**WP-RMX-0 — Remix specification (Opus lead, docs only). Done.** Finish line, as met here: `SPEC.md` and the topic docs hold the model, the kit, the folder, the event protocol and the licence package, and `docs/decisions.md` holds RMX-1 onward. The kit layout and the inventory schema are described, not yet written as JSON schemas (WP-RMX-2 and WP-RMX-4a write them). Owns: those docs. Must not touch: code. Budget: one session. Tests: markdownlint.

**WP-RMX-1 — Recipe keys for remixes (Python).** Finish line: the new keys in 1.4 (`[base]`, `[remix]`, `appearance.scheme`, `[[wallpapers.extra]]`, `[settings.reg_switches]`, `regional.formats`, `[[components]]` with every key but `id` optional, an optional `component` on `[[files]]`, `[[wallpapers.extra]]` and `[builds]`, `[sources] include`, `[[startup]]`, `[boot]`, `remix.target`) validate in `recipe.py`, resolve (`reg_switches` onto `reg_files`; `base:` extends from a kit folder), appear in `rl explain`, and have lock entries in `lock.py`; `rl schema --json` prints the schema. Owns: `recipe.py`, `lock.py`, `cli.py` (the `schema` subcommand), `docs/recipes.md`, their tests. Must not touch: `iso.py`, `isotree.py`, `firstboot.py`, `licences.py`, the patchers. Budget: no change to an existing recipe's resolved output or lock bytes (a test compares `afterglow` and `afterglow-compact` before and after). Tests: one per key, including refusals naming the key.

**WP-RMX-5 — Rust workspace and the remix folder (Rust).** Finish line: the root workspace (toolchain 1.98.0 like `tools/afterfetch`; the scaffold exists), crates `remix-model` (folder layout, ownership marker, safe paths, staged promotion, `toml_edit` editing against the schema JSON, journal) and `remix-cli` with `init`, `patterns`, `set`, `unset`, `add`, `remove`, `explain` (calls `rl explain`), `diff` (recipe part), `journal`, `lock` (calls `rl lock`), `doctor`; SPDX headers; CI job. Owns: the root workspace except `patterns/`, `crates/remix-licence`, `crates/remix-sources`, `crates/remix-cli/src/licences*`, `crates/remix-preview`. Must not touch: reactos-liminal, `apps/remix-app`. Budget: `remix` release binary under 8 MB stripped; `init` plus 20 edits under 1 s. Tests: unit, the folder-safety refusals ported from `tests/test_safe_outputs.py`, journal replay byte-equality. Uses a fixture schema until WP-RMX-1 lands, then the drift check.

**WP-RMX-8 — Preview and wallpaper conversion (Rust).** Finish line: `remix-preview` renders the desktop mock, converts a user image to the 24-bit BMP the build writes (fill crop, five fits), reads `.ico` frames, and `remix preview` writes the PNGs; PNG goldens at 1× and 2×. Owns: `crates/remix-preview`. Must not touch: other crates. Budget: a 4000 × 3000 JPEG converts in under 2 s and 300 MB. Tests: goldens, a fill-crop parity test against `wallpaper.py`'s rule.

**WP-RMX-4a — Licence inventory (Python).** Finish line: `licences.py` produces `inventory.json` from `COMPONENTS`, `TEXTS`, the recipe and the payload manifest (undeclared user files listed as such), and renders `NOTICE.txt` and `SOURCE.txt` from it with today's bytes unchanged for the base recipes (a test), plus the variants for packaged sources (all, some, none) in 3.5; `rl licences --inventory`. Owns: `licences.py`, its tests, `docs/licences.md`. Must not touch: `recipe.py`, `lock.py`, `iso.py`. Budget: base recipes' `NOTICE.txt` byte-identical. Tests: the inventory golden for `afterglow` and `afterglow-compact`. Coordinates with WP-RL-REL-2 (source checklist), which should consume the same inventory.

**WP-RMX-4b — Licence package checker (Rust).** Finish line: `remix-licence` implements every check in 3.3 and every warning in 3.4 over a package folder and a disc tree listing, as a library (`check()` returning failures and warnings), with the negative fixtures. The `remix licences` commands that call it are WP-RMX-17's. Owns: `crates/remix-licence`, `tests/fixtures/licences/`. Must not touch: other crates, Python. Budget: checking a 1,300-file disc listing in under 1 s. Tests: one fixture per code, the golden for the synthetic kit. Starts from the inventory schema in WP-RMX-0; can run beside WP-RMX-4a.

**WP-RMX-17 — Licence manager and packaged sources (Rust).** Finish line: section 3.5: the `remix licences` command group (`list`, `declare`, `undeclare`, `warnings`, `sources`, `include`, `exclude`, `fetch`, `check`); `remix-sources` (the catalogue reader for the kit's `sources.json`, the resumable fetcher into `$RL_WORK/sources/<sha256>` with the SHA-256 check before rename, the offline mode, the reproducible `remix-folder` tar, and the writer of `out/licences/source/` and `source/manifest.json`); the size and free-space figures the app shows. Owns: `crates/remix-sources`, `crates/remix-cli/src/licences*`, `tests/fixtures/sources/`. Must not touch: `remix-licence` (WP-RMX-4b's), `remix-model` (asks WP-RMX-5's owner), Python. Budget: no network in any test (a local test server); a 1 GB fetch held in under 64 MB of memory; `--offline` opens no socket (a test). Tests: those in section 8's "Packaged sources" row; a fixture catalogue until WP-RMX-2's `sources.json` lands. Runs beside WP-RMX-4b.

**WP-RMX-6 — Patterns (TOML).** Finish line: the six patterns in 2.3 in `patterns/`, each resolving under `rl explain` (after WP-RMX-1) and initialising a folder (after WP-RMX-5); `minimal` and the trimmed `kiosk` marked `needs = ["trim-on-disc"]`. Owns: `patterns/`. Must not touch: code. Budget: each under 60 lines. Tests: a resolve test per pattern; their goldens come with WP-RMX-3.

### Needs the engine work (Python, in order)

**WP-RMX-2 — Base kit (Python).** Finish line: `rl kit RECIPE --iso DISC --image IMAGE --out DIR` writes the kit in 1.2 from a built disc and its image, checked against the disc read back, including `sources.json` (the source catalogue of 3.5, its sizes and SHA-256 measured by a new `rl pin --sources`); `iso.py` records the assembly's edits as `disc-changes.json`; `docs/release.md` lists the kit as the ISO's companion asset when the ISO is released (no workflow change until the owner's go). Owns: new `kit.py`, `iso.py` (the record only), `cli.py` (the `kit` subcommand), `docs/release.md`, tests. Must not touch: `recipe.py`, `licences.py`. Budget: kit under 5 MB. Tests: a kit from the synthetic tree; the real disc in the build lane.

**WP-RMX-3 — Delta assembler `rl remix-iso` (Python).** Finish line: section 1.3 end to end: extract and check the published disc, re-cab, regenerate the first-logon files with the remix recipe, the live registry and folders, the boot names (and the regenerated `FLA1.INI` with its recorded sum), notices with section 7, `check_no_answers`, write with the pinned writer, read back, the remix payload manifest, `--install-cd`, `--events`; refuses a trim (RL-85.2) and any guard mismatch with the file named. Owns: new `remix_iso.py`, `isotree.py` (guards that accept a kit's published hashes; no change to the stock path's behaviour), `firstboot.py` (the remix recipe input only), `cli.py` (`remix-iso`), `docs/iso.md` section "Remixes", tests. Must not touch: `recipe.py`, `lock.py`, `licences.py`, patchers. Budget: under 4 minutes and 3 GB of scratch on a warm cache for the base disc; two runs byte-identical. Tests: the synthetic tree for every step and refusal; the identity remix on the real disc in the build lane.

**WP-RMX-9 — Test boot (Python).** Finish line: `rl remix-verify` installs from the remix's test CD in a private QEMU, waits for the first logon's `agsetup.done` with the build's nonce, takes the screenshots, checks the installed disk against the remix payload manifest (payload hashes, removals, registry values; a manifest-only mode of `rl compare`), writes `test-boot/`, with `--events`. Owns: new `remix_verify.py`, `compare.py` (the manifest-only mode), `cli.py` (`remix-verify`), tests. Must not touch: `vm.py` beyond calling it, `remix_iso.py`. Budget: under 15 minutes with KVM; one QEMU at a time under `rl`'s lock. Tests: report parsing with fakes; the real boot in the build lane.

**WP-RMX-7 — Build driver (Rust).** Finish line: `remix build`, `remix verify`, `remix check` and `remix licences` in `remix-cli`: preflight (disk floor, tools, memory, KVM), spawn `rl` with `--events`, relay and log events, the error-code catalogue, cancel forwarding, staged promotion of `out/`, receipt, `SHA256SUMS`. Owns: `crates/remix-cli/src/build*`, `crates/remix-events` (the event types), `errors/catalogue.toml`. Must not touch: `remix-model` (changes there go through WP-RMX-5's owner), Python. Budget: event relay latency under 100 ms; memory cap applied. Tests: a fake `rl` that emits scripted events, failures and hangs; cancel kills only its own child (a test asserts no other PID is signalled).

### Waits for the toolkit's spike

**WP-RMX-10 — App shell and editing screens (Rust, toolkit).** Finish line: screens 1 to 6 on the toolkit with `remix-model` in-process, the journal, the preview panel, dialogs D1 to D3 as child windows, the message catalogue. Owns: `apps/remix-app/` (except the build, licences and result screens). Must not touch: the crates. Budget: cold start under 500 ms, 200 MB resident, binary under 25 MB. Tests: screenshot goldens, the accessibility tree, folder parity with the CLI.

**WP-RMX-11 — Licence manager, build and result screens (Rust, toolkit).** Finish line: screens 7 to 9 (S7 is the licence manager over WP-RMX-17's library: its four tabs, the optional declarations, source sizes, fetch with dialog D6 and its progress, the warnings with their "not legal advice" line), the live log view, the event-driven stage list, cancel, the error dialog, the test-boot screenshots. Owns: those screen modules in `apps/remix-app/`. Must not touch: screens 1 to 6. Budget: the log view keeps 200,000 lines at 60 fps scrolling. Tests: goldens from a recorded event stream; cancel with the fake `rl`.

**WP-RMX-12 — Accessibility, keyboard and locales pass.** Finish line: 4.5 holds on every screen; `en-XA` and `ar-XB` goldens; the keyboard walk test. Owns: the app's focus and shortcut map, the catalogue checks. Runs after WP-RMX-10 and 11, not beside them.

**WP-RMX-13 — Packaging.** Finish line: Linux tarball and AppImage, Windows MSI through Liminal Installer, unsigned macOS `.dmg`, each built in CI as an artefact (never published without the owner); the engine bundle (the pinned `rl` source tarball checked by SHA-256). Owns: `packaging/`, the workflow. Waits for WP-RMX-10.

### Later

**WP-RMX-14 — Trim on the disc** (with reactos-liminal's compact-disc work that lifts RL-85.2). **WP-RMX-15 — The `v86` target and QAGRR as a remix** (section 10). **WP-RMX-16 — WSL 2 and container engines** (RMX-16).

### Order and parallelism

At most three builders at once; packages that share a file never run together. `cli.py` is shared by WP-RMX-1, 2, 3, 4a (if it adds a subcommand) and 9, so the Python packages run one after another.

| Wave | Builders (max 3) | Waits for |
|---|---|---|
| 0 | WP-RMX-0 (lead, docs) | owner reading this plan |
| 1 | WP-RMX-1 (Python), WP-RMX-5 (Rust), WP-RMX-8 (Rust) | WP-RMX-0 |
| 2 | WP-RMX-4a (Python), WP-RMX-4b (Rust), WP-RMX-17 (Rust, licence manager) | WP-RMX-1 for 4a; WP-RMX-0 for 4b; WP-RMX-5 for 17 |
| 3 | WP-RMX-2 (Python), WP-RMX-7 (Rust), WP-RMX-6 (patterns) | WP-RMX-4a; WP-RMX-5; WP-RMX-1 |
| 4 | WP-RMX-3 (Python) | WP-RMX-2 |
| 5 | WP-RMX-9 (Python), WP-RMX-10 (app, once Lintel's wave 5 has landed) | WP-RMX-3; Lintel wave 5 |
| 6 | WP-RMX-11, then WP-RMX-12, then WP-RMX-13 | WP-RMX-10; Lintel wave 6 for WP-RMX-11 |

The reactos-liminal trust work already queued (WP-RL-TRUST-1, 2 and 4, WP-RL-REL-1 to 3) shares `lock.py`, `recipe.py` and `iso.py`; schedule the Python remix packages between those, never beside them. The CLI path to the first demo (waves 1 to 5 without the app) does not wait for the toolkit.

## The first demo

"Pick a pattern, change a wallpaper and a shortcut, see the licence package, build, boot the result."

CLI first (end of wave 4 plus WP-RMX-9):

```sh
remix init ~/Remixes/sunset --pattern dark --base-iso ~/.cache/reactos-liminal/dist/afterglow-remaster.iso
cd ~/Remixes/sunset
remix add component my-photos --name "My photos" --licence CC-BY-4.0 --copyright "2026 Scott Morris"
remix add wallpaper ~/Pictures/lake.jpg --name "Lake" --component my-photos --default
remix add shortcut "Notepad" 'C:\ReactOS\notepad.exe'
remix licences list      # ReactOS, Wine, WineVDM, Wine Gecko, Afterglow, savers, ReactOS Liminal, My photos; no warnings
remix licences sources   # sizes of each packageable source, nothing fetched yet
remix licences include reactos-liminal remix-folder && remix licences fetch   # optional: package two sources
remix build --test-boot   # the disc, the package, then QEMU: install, first logon, screenshots
```

Then the same in the app: Start → the Dark card → Wallpapers and icons → Add wallpaper (dialog D1 offers a licence, optional) → Apps and files → Add shortcut → Licences and sources shows "My photos", every check passing, and the Sources tab with two sources ticked and fetched → Check and build → Build and test-boot → Result with the desktop screenshot showing Lake as the wallpaper and the Notepad shortcut on the desktop. Evidence goes to `~/Documents/Liminal HQ/Remix builder/first-demo/`: the folder, `out/receipt.json`, the package, the screenshots, and the CLI journal that recreates the folder.
