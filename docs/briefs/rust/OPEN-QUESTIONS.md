# Open questions for the Rust briefs

Owner calls the Rust, app and packaging briefs take a default on, each a one-place swap, then the contradictions found between the owner's directives, the repository's docs and what is on disk. The accepted calls are rows in `docs/decisions.md` (RMX-61 to RMX-78); the contract differences with the engine were settled in the engine's favour, as [../RECONCILIATION.md](../RECONCILIATION.md) lists.

## Owner decisions

- OWNER DECISION: what the engine is called and how it is run | `remix-engine`, package `remix_engine` in `engine/src/`, run as `python3 -P -m remix_engine` with `PYTHONPATH` set to the engine root (or the zipapp) and a controlled environment; `REMIX_ENGINE` (a path) overrides for tests | `crates/remix-cli/src/engine.rs` (WP-RMX-5); RMX-68
- OWNER DECISION: how event lines leave the engine | on standard output with `--events -`, the human log on standard error, because handing a child a second descriptor from Rust needs `unsafe` (forbidden in the workspace) or the `command-fds` crate | INTERFACES.md "Command line"; the swap is `command-fds` and `--events 3`; RMX-69
- OWNER DECISION: where large files go | `REMIX_WORK`, else `~/.cache/remix-builder`; on this machine `REMIX_WORK=/mnt/games/scratch/remix-builder/work` | `crates/remix-cli/src/engine.rs` and `SPEC.md` "Settings and defaults"; RMX-67
- OWNER DECISION: does the app embed the schema or ask the engine | embed the committed `engine/schema/recipe-schema.json` in `remix-model`, drift-checked by the engine's own test, so the app edits without spawning the engine | `remix_model::schema::Schema::embedded` (WP-RMX-5); RMX-71
- OWNER DECISION: how typography and Porchlight keys are reached | as ordinary engine keys behind the kit features they `need`; no "proposed" status and no `--allow-proposed` | the schema's `needs`; RMX-66
- OWNER DECISION: exit codes beyond RMX-55 | add 3 (not ready: a host or tool problem a person must fix) and 130 (cancelled); 0, 1 and 2 unchanged | `remix_events::catalogue` `exit` column and `crates/remix-cli/src/main.rs`; RMX-70
- OWNER DECISION: the shape of `--json` for one-shot commands | zero or more `warning` lines, then one `result` object (`{"v":1,"kind":"result","command":…,"data":…}`) or one `error` | README "The `--json` output"; `remix-events`; RMX-70
- OWNER DECISION: what Quill adopts | the command line, its JSON, the event protocol, `receipt.json`, `out/v86/` and a CLI tarball with `remix-engine.pyz` inside; no library crate is published | README "The Quill contract"; WP-RMX-13's bundle; RMX-75
- OWNER DECISION: who converts the user's wallpapers to BMP | the Rust side, at `remix add wallpaper` (1024 × 768, fill), the BMP kept in the folder as the entry's `source` and the image as given as `original` | `crates/remix-cli/src/cmd/add/wallpaper.rs`; the swap is the engine converting with a parity test; RMX-72
- OWNER DECISION: the colour schemes offered | the Remaster's ten, read from the schema's `choices` | the schema; `remix-preview`'s scheme table (WP-RMX-8); RMX-65
- OWNER DECISION: the preview's font | one OFL-1.1 face bundled in `remix-preview` (Selawik if the fork carries it) for the "Preview, not a screenshot" label | `crates/remix-preview/assets/` (WP-RMX-8)
- OWNER DECISION: `licences fetch --json` without `--yes` | refuse with `download.refused`, so a script consents explicitly; a terminal is asked | `crates/remix-cli/src/cmd/licences*` (WP-RMX-17)
- OWNER DECISION: the app spawns more than `build` and `verify` | also `remix --json check`, `remix --json doctor` and `remix --json licences fetch --yes` | `apps/remix-app/src/child.rs` (WP-RMX-11); RMX-73
- OWNER DECISION: the app's message catalogue | the app's own catalogue in `apps/remix-app/messages/` built by its own `build.rs` with a marked copy of Lintel's pseudo-locale rules, without patching Lintel | WP-RMX-10; swap when Lintel's lead adds an app-catalogue hook to `lintel-i18n` (RMX-60 gap a)
- OWNER DECISION: patching Lintel from the app's packages | never; a blocking gap is reported, and a fix lands on a Lintel branch in `~/source/worktrees/lintel/<topic>` merged by Lintel's lead; image view and column table are app-local widgets meanwhile | WP-RMX-10 "Patching Lintel"
- OWNER DECISION: building the app in a worktree | a one-time symlink `~/source/worktrees/remix-builder/lintel → ~/source/liminal-hq-labs/lintel`, because the app's `../../../lintel` path resolves there from a worktree | the lead's setup step; the swap is an absolute path in `apps/remix-app/Cargo.toml` (machine-specific) or a git dependency once Lintel has a remote
- OWNER DECISION: find in the build log | none until Lintel's `LogView` has it (its UIK-140 says "later"); the filter only, and `Ctrl+F` filters the current list | WP-RMX-11 and WP-RMX-12; RMX-37
- OWNER DECISION: where the app packages are built | locally only (tarball and AppImage) by `packaging/app/build.sh`, because CI has no Lintel; CI builds and smoke-tests only the CLI bundle | WP-RMX-13; RMX-78
- OWNER DECISION: the Windows MSI | a Liminal Installer descriptor checked with `liminst check`, no MSI built, until Lintel's Windows app path and a Windows build engine (WP-RMX-16) exist | `packaging/windows/installer/` (WP-RMX-13); RMX-78
- OWNER DECISION: macOS | nothing built; a `.dmg` waits for Lintel's macOS support | `packaging/macos/` (WP-RMX-13); RMX-78
- OWNER DECISION: per-builder target folders | `CARGO_TARGET_DIR=/mnt/games/scratch/remix-builder/target/wp-rmx-<n>`, deleted on merge | README "Rules for every Rust builder"; RMX-67
- OWNER DECISION: who creates `remix-events` | WP-RMX-5 (types only), because its `--json` output and error objects need them on day one; WP-RMX-7 owns it from then on | WP-RMX-5 and WP-RMX-7 briefs
- OWNER DECISION: the remix's base kind | `[base] kind = "afterglow-fork"` only, with `[recipe] extends = "base:afterglow"` | `remix-model`'s `BaseSpec` and the schema's `base_kinds`; RMX-63
- OWNER DECISION: the memory cap's method | `systemd-run --user --scope -p MemoryMax=3G` when a user manager answers, plus `--memory-max` passed to the engine so it sets its own soft `RLIMIT_AS` | WP-RMX-7's spawn; RMX-77

## Contradictions with the docs

All resolved in this repository's canonical docs (`AGENTS.md`, `SPEC.md`, `docs/`), except where marked.

- **`rl` is the engine everywhere in the docs.** Resolved: the docs name `remix-engine`; `engine.toml` describes it (RMX-61).
- **The base is the Remaster, not `rl`'s disc.** Resolved (RMX-63, RMX-64). `docs/remix-model.md`'s delta section is still the `rl` disc's until WP-RMX-3 rewrites it; SPEC wins meanwhile.
- **Eight schemes against ten.** Resolved: ten (RMX-65); `crates/remix-model/src/recipe.rs` still has eight until WP-RMX-5.
- **`artefact` events cannot have two `kind` fields.** Resolved: `kind_of` (RMX-70).
- **"The app runs only `remix build` and `remix verify`".** Resolved: also `check`, `doctor` and `licences fetch` (RMX-73).
- **`--events FD`** against `unsafe_code = "forbid"`. Resolved: `--events -` (RMX-69).
- **The shared `target/`** against three concurrent builders. Resolved: per-builder target folders (RMX-67); the shared `target/` stays the default for one person.
- **The app's Lintel path breaks in worktrees.** Open: the symlink above is the lead's setup step.
- **"Each package built in CI as an artefact"** is impossible for the app while Lintel has no remote. Resolved: CLI bundle only in CI (RMX-78).
- **`remix-events` belongs to WP-RMX-7** but WP-RMX-5's `--json` needs it first. Resolved in the briefs and `docs/work-packages.md`.
- **The fill-crop parity test "against `wallpaper.py`'s rule"** points at a retired engine. Resolved: the rule is written out in WP-RMX-8's test.
- **Quill's try-me page cannot run an `iso`-target remix.** Resolved: WP-RMX-15 (the `v86` image), WP-RMX-19 (the try-me remix and contract) and WP-RMX-20 (the zipapp) are in the plan, and WP-RMX-7 builds the `v86` target. WP-RMX-14 (trim) is not needed for Quill and stays later (RMX-75).
- **Quill's base today is `rl`'s compact recipe.** Moving Quill to the builder moves it to a full install of the Remaster; its parts will be larger than QAGRR's (WP-RMX-19's budget).
- **No Remaster release exists.** The proxy is `/mnt/games/scratch/remix-builder/base/afterglow-65534646.iso` (RMX-63).
- **Lintel's README says "mostly stubs".** Its code has the widgets the app needs except a column table, an image view and log find (`docs/lintel.md`). None of the three RMX-60 gaps has a Lintel work package.
- **Tools on this machine:** Rust 1.98.0, `gcab` 1.6, `xorriso` 1.5.8, `genisoimage`, QEMU 11.1.3, a usable `/dev/kvm` and `cargo-nextest` are present; `appimagetool`, `linuxdeploy`, `wixl` and `ruff` are not. Python is 3.14.9; the engine's floor is 3.12 (RMX-62).
