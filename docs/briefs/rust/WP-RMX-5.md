# WP-RMX-5 — Rust workspace and the remix folder

**Builder:** one Sonnet. **Estimate:** 3.5 builder-days. **Branch:** `feat/wp-rmx-5-remix-folder`. **Runs beside:** WP-RMX-8 (crate only) and WP-RMX-4b. Read [README.md](README.md) first: its rules, "The engine boundary", "The schema document", "Crate APIs", "Error codes", "Exit codes" and "The `--json` output" are binding.

## Finish line

- `remix-model` holds the folder model: layout (exists), the schema reader, safe paths, the ownership marker, staged promotion of `out/`, the build lock, `toml_edit` editing in transactions, the journal, the embedded patterns, and `snapshot`/`restore` for the app's undo — with the API in README "Crate APIs".
- `remix-events` exists with the types in README (the event and result objects, `parse_line`, `to_line`, `LineReader`, the catalogue module) and `errors/catalogue.toml` with every code in README "Error codes". From the merge on, WP-RMX-7 owns both.
- `remix-sources` exists as an empty stub crate (`lib.rs` with its doc comment only) so WP-RMX-17 never touches the root `Cargo.toml`.
- `remix` has a real argument parser and these commands work, human and `--json`: `doctor`, `patterns`, `init`, `set`, `unset`, `add` (`file`, `component`, `wallpaper`, `shortcut`, `startup`), `remove`, `explain`, `diff` (recipe part; the file part when the engine's `explain` returns `payload`), `journal`, `lock`. `preview`, `licences`, `check`, `build` and `verify` still answer `not-built` through the dispatch table.
- `crates/remix-cli/src/engine.rs` finds and runs the engine as README "The engine boundary" says, including the handshake, the controlled environment and `REMIX_ENGINE` for fakes.
- `schema/recipe-schema.json` is committed; until the engine has `schema --json` it is a hand-written fixture in the proposed shape, marked as such in a `schema/README.md`.
- `SPEC.md` "Command line" and "Status", `docs/cli.md`, `docs/remix-model.md` "Safety" and `docs/events.md` "Error codes" describe what now works; decision rows for the parser, the exit code 3, the `result` object and the engine resolution order.

## Owns

- The root `Cargo.toml` (members, `[workspace.dependencies]`), `Cargo.lock`, `engine.toml` only if the orchestrator has not already rewritten it (read it; if it still names `rl`, leave it and read engine settings from code defaults).
- `crates/remix-model/**`, `crates/remix-events/**` (until merge), `crates/remix-sources/Cargo.toml` and `src/lib.rs` (stub only).
- `crates/remix-cli/**` except the command files other packages own later (`src/cmd/preview.rs`, `src/cmd/licences*.rs`, `src/cmd/{check,build,verify}.rs`, `src/build/`): create none of those.
- `errors/catalogue.toml`, `schema/`.

## Must not touch

`engine/` (the engine planner's), `patterns/` (WP-RMX-6), `crates/remix-licence`, `crates/remix-preview`, `apps/remix-app`, `.github/workflows/` (CI already builds every workspace member).

## Shared dependencies

Add these to `[workspace.dependencies]` now, so later packages add none to the root: `serde` (derive), `serde_json`, `toml_edit` (serde), `toml`, `thiserror`, `sha2`, `hex`, `clap` (derive; replaces the hand parser, RMX-55 said "until WP-RMX-5 picks a parser"), `tempfile` (dev), `shell-words` (journal quoting), `nix` (features `signal`, `process`), `signal-hook`, `fs4` only if `std::fs::File::try_lock` proves insufficient. Do not add HTTP, image or tar crates; their packages do.

## Behaviour to build

**Arguments.** `remix [--dir DIR] [--json] [--allow-proposed] [--work DIR] [--offline] COMMAND [ARGS...]`; global flags before or after the command, as today. Keep every help string and the "unofficial" line; `--version` prints `remix 0.1.0` once the workspace version moves to `0.1.0`. Usage errors exit 2; with `--json` they print an `error` object with code `usage`.

**`init DIR --pattern NAME (--base-iso FILE | --base-release TAG)`.** Refuse unsafe targets (below). Create the folders in `layout::INIT_FOLDERS`, `.remix/owned`, `remix.toml` from the pattern's recipe tables with `[pattern]` stripped and `remix.pattern` set (RMX-7), `[base]` with `kind = "remaster"` and either `iso_path` plus its measured `iso_sha256` (streamed, never read whole) or `release`. Write `.remix/schema.sha256` and the first journal entry. A pattern whose `needs` this base lacks is `pattern.needs`. `--base-iso` is the proxy for an unreleased Remaster disc (directive 2): the path is stored as given, absolute.

**`set KEY VALUE` and `unset KEY`.** Look the key up in the schema (`key.unknown`), check `bases` against the folder's base kind (`key.base`) and `status` (`key.proposed` unless `--allow-proposed`). Parse VALUE by the key's type: `string` and `choice` literally (a choice must be listed, a string must match `pattern`); `int` as a decimal; `bool` as `true` or `false`; `list` as a TOML array literal (`'["a","b"]'`) or a comma-separated list; `path` must exist inside the folder under `under`. Write with `toml_edit` so comments, key order and whitespace survive; a new table goes at its place in the schema's `tables` order (before the first existing table that comes later). `unset` removes the key and drops a table left empty.

**`add` and `remove`.** `add file SRC DEST` copies SRC to `files/<DEST as a relative path>` (refuse `..`, absolute or drive-root destinations, RMX "Root of the drive") and adds a `[[files]]` entry; `add wallpaper` copies to `wallpapers/` and adds `[[wallpapers.extra]]` (and `settings.wallpaper` with `--default`); `add shortcut` adds `[[shortcuts]]` (an `--icon` is copied to `icons/`); `add startup` adds `[[startup]]`; `add component` adds or updates `[[components]]`. `remove KIND NAME` removes the entry by its schema `identity` and the copied file when nothing else refers to it. Names already present are `item.exists`; absent ones `item.missing`.

**Transactions and the journal.** Every edit runs inside `RemixFolder::transaction(argv, …)`: changes are written to temporary files and renamed into place only when the closure succeeds, then one `[[edit]]` is appended to `.remix/journal.toml`:

```toml
# The commands that made this folder, in order. Written by remix; edit with remix, not by hand.
v = 1

[[edit]]
argv = ["init", ".", "--pattern", "dark", "--base-iso", "/mnt/games/afterglow-build/new/build/bootcd.iso"]

[[edit]]
argv = ["add", "wallpaper", "/home/scott/Pictures/lake.jpg", "--name", "Lake", "--default"]
sha256 = { "wallpapers/lake.jpg" = "<hex>" }
```

The argv is the canonical form (global flags dropped, `--dir` dropped, options in a fixed order), so the app and the CLI write the same journal for the same edit. `remix journal` prints each entry as a shell-quoted `remix …` line.

**Safety (`remix-model::safe`).** Port `validate_output`'s rules from reactos-liminal's `reactos_liminal/safepaths.py` and its tests from `tests/test_safe_outputs.py` (read them at `~/source/liminal-hq-labs/reactos-liminal`; that engine is retired but the rules stand). Refuse, with `folder.unsafe` and the reason: the home folder itself, `/`, the repository the binary runs from, the work folder or any folder holding it, a folder holding the base ISO, a non-empty folder with no `.remix/owned`, and symlinks or hard links (same device and inode) into any of those. Canonicalize before comparing.

**Staged promotion (`remix-model::stage`).** `StagedOut::begin` makes `.out.rmx-stage-<random>` beside `out/`; `promote` renames `out/` to `.out.rmx-previous`, the stage to `out/`, then removes the previous; `recover` on open restores `.out.rmx-previous` when `out/` is missing (an interrupted promotion) and removes stale stages older than a day. Only WP-RMX-7 calls `promote`.

**The build lock.** `.remix/build.lock`, held with `File::try_lock` for the life of a build and holding the PID; a second `acquire` is `build.locked` with the first PID.

**Patterns.** `crates/remix-model/build.rs` embeds every `patterns/*.toml` at build time, and the files under `patterns/<id>/` beside it (copied into the new folder by `init`, keeping their relative paths, so a pattern can bring placeholder files), with an empty list when the folder is absent, and re-runs when the folder changes, so WP-RMX-6 adds files without touching code. Tests use `crates/remix-model/tests/fixtures/patterns/`.

**`Scheme`.** The fork has ten schemes (Indigo and Indigo light besides RMX-19's eight); the schema is the source of choices. Keep the `Scheme` enum only if something needs it at compile time; otherwise replace it by the schema's `choices` and note the change in `docs/recipe-keys.md`.

**`explain`, `diff`, `lock`.** Spawn the engine (`explain --folder`, `lock --folder`) and relay its JSON (`--json`) or a plain rendering. `diff` computes the recipe diff in Rust from `remix.toml` against the pattern-free base (the keys the folder sets) and adds the engine's `payload` when present. With no engine, these exit 1 with `engine.missing`; every other command works without an engine.

**`doctor`.** Engine found, its `version` and `doctor` output merged, `/dev/kvm` readable and writable, free space on the work folder's and the current folder's file systems against 18 GB (RMX-32), total memory and the cap method (`systemd-run --user` answering, else `prlimit`, else `none`). Exit 0 ready, 3 not.

## Tests

- Unit tests per module; the safety refusals ported one for one from `test_safe_outputs.py`, each asserting the reason.
- `crates/remix-cli/tests/folder.rs`: `init` plus 20 edits through the binary, then `journal`, then a replay of the journal into a fresh folder gives byte-identical folders (excluding `out/`), using `REMIX_ENGINE` pointed at `crates/remix-cli/tests/fake-engine.py` (a small Python script with an SPDX header that answers `version`, `schema`, `explain` and `lock` from fixtures) — so the test needs `python3` but no real engine.
- Comment and order preservation: a hand-commented `remix.toml` keeps every comment through `set`, `unset`, `add`, `remove`.
- JSON goldens for every `result` in README "The `--json` output" that this package makes, under `crates/remix-cli/tests/golden/`, updated with `RMX_UPDATE_GOLDEN=1`.
- `remix-events`: round-trip every kind; a larger `v` is refused; unknown fields ignored; a bad line does not stop `LineReader`.
- The existing `tests/cli.rs` loses the commands this package makes work.

## Budgets

`remix` release binary under 8 MB stripped (`cargo build --release -p remix-cli` once at the end, measured with `ls -l`); `init` plus 20 edits under 1 s on this machine (a test with a generous 3 s ceiling and the measured figure in the report).

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-5/`: a terminal transcript of `init`, five edits, `journal`, `explain --json` with the fake engine; the replayed folder's `diff -r` output (empty); the release binary's size. Note that the real engine was not run if it was not available.

## Not in this package

The real `schema --json` drift job in CI (added by whichever of this package and the engine's lands second; if the engine is there first, add the job here as `schema-drift` and list it in `CI result`'s `needs`).
