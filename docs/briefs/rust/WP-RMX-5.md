# WP-RMX-5 — Rust workspace and the remix folder

**Builder:** one Sonnet. **Estimate:** 3.5 builder-days. **Branch:** `feat/wp-rmx-5-remix-folder`. **Runs beside:** WP-RMX-8 (crate only) and WP-RMX-4b. Read [README.md](README.md) first: its rules, "The engine boundary", "The schema document", "Crate APIs", "Error codes", "Exit codes" and "The `--json` output" are binding.

## Finish line

- `remix-model` holds the folder model: layout (exists), the schema reader (the embedded `engine/schema/recipe-schema.json`), the kit reader (`kit`), safe paths, the ownership marker, staged promotion of `out/`, the build lock, `toml_edit` editing in transactions, the journal, the embedded patterns, and `snapshot`/`restore` for the app's undo — with the API in README "Crate APIs".
- `remix-events` exists with the types in README (the event and result objects, `parse_line`, `to_line`, `LineReader`, the catalogue module) and `errors/catalogue.toml` with every code in README "Error codes". From the merge on, WP-RMX-7 owns both.
- `remix-sources` exists as an empty stub crate (`lib.rs` with its doc comment only) so WP-RMX-17 never touches the root `Cargo.toml`.
- `remix` has a real argument parser and these commands work, human and `--json`: `doctor`, `patterns`, `init`, `set`, `unset`, `add` (`file`, `component`, `wallpaper`, `shortcut`, `startup`), `remove`, `explain`, `diff` (recipe part; the file part from the last build's payload manifest), `journal`, `lock`. `preview`, `licences`, `check`, `build` and `verify` still answer `not-built` through the dispatch table.
- `crates/remix-cli/src/engine.rs` finds and runs the engine as README "The engine boundary" says (INTERFACES.md "Runs as" and "Finding it"), including the `--version` handshake, the controlled environment, `--work`, `--memory-max` and `REMIX_ENGINE` for fakes.
- `remix-model` embeds `engine/schema/recipe-schema.json` (RMX-71). WP-RMX-1 writes that file; until it lands, use a fixture in INTERFACES.md's shape at `crates/remix-model/tests/fixtures/recipe-schema.json` and embed it behind the same function, switching to the real path in one line when WP-RMX-1 merges.
- `SPEC.md` "Command line" and "Status", `docs/cli.md`, `docs/remix-model.md` "Safety" and `docs/events.md` "Error codes" describe what now works; a decision row for the parser (the exit code 3, the `result` object and the engine lookup are RMX-68 and RMX-70 already).

## Owns

- The root `Cargo.toml` (members, `[workspace.dependencies]`), `Cargo.lock`. Not `engine.toml` (WP-RMX-20's); `doctor` reads its `[tools]` table.
- `crates/remix-model/**`, `crates/remix-events/**` (until merge), `crates/remix-sources/Cargo.toml` and `src/lib.rs` (stub only).
- `crates/remix-cli/**` except the command files other packages own later (`src/cmd/preview.rs`, `src/cmd/licences*.rs`, `src/cmd/{check,build,verify}.rs`, `src/build/`): create none of those.
- `errors/catalogue.toml`.

## Must not touch

`engine/` (the engine planner's), `patterns/` (WP-RMX-6), `crates/remix-licence`, `crates/remix-preview`, `apps/remix-app`, `.github/workflows/` (CI already builds every workspace member).

## Shared dependencies

Add these to `[workspace.dependencies]` now, so later packages add none to the root: `serde` (derive), `serde_json`, `toml_edit` (serde), `toml`, `thiserror`, `sha2`, `hex`, `clap` (derive; replaces the hand parser, RMX-55 said "until WP-RMX-5 picks a parser"), `tempfile` (dev), `shell-words` (journal quoting), `nix` (features `signal`, `process`), `signal-hook`, `tar` (reading the kit, RMX-74), `fs4` only if `std::fs::File::try_lock` proves insufficient. Do not add HTTP or image crates; their packages do.

## Behaviour to build

**Arguments.** `remix [--dir DIR] [--json] [--work DIR] [--offline] COMMAND [ARGS...]`; global flags before or after the command, as today. Keep every help string and the "unofficial" line; `--version` prints `remix 0.1.0` once the workspace version moves to `0.1.0`. Usage errors exit 2; with `--json` they print an `error` object with code `usage`.

**`init DIR --pattern NAME --base-iso FILE [--kit KIT] [--title T]`.** Refuse unsafe targets (below). Create the folders in `layout::INIT_FOLDERS`, `.remix/owned`, `remix.toml` from the pattern's recipe tables with `[pattern]` stripped and `remix.pattern` set (RMX-7), `[recipe] extends = "base:afterglow"`, `[base]` with `kind = "afterglow-fork"`, `iso_path` and its measured `iso_sha256` (streamed, never read whole), and `kit_path`/`kit_sha256` when `--kit` is given, and `[remix] title` (`--title`, default the folder's name). When the engine is found, `probe` the disc first and refuse anything but `afterglow-fork` with `base.kind`; without an engine the kind is checked at build. Write `.remix/schema.sha256` and the first journal entry. A pattern whose `needs` this base lacks is `pattern.needs`. `--base-iso` names the proxy fork disc until a release exists (RMX-63); the path is stored as given, absolute. There is no `--base-release` until the fork publishes one.

**`set KEY VALUE` and `unset KEY`.** Look the key up in the schema (`key.unknown`) and check `bases` against the folder's base kind and `needs` against the kit's `features` when the kit is known (`key.unsupported` either way; unknown `needs` are left to the engine). Parse VALUE by the key's type: `string` and `enum` literally (an enum value must be listed, a string must fit `max` and match `pattern` when given); `int` as a decimal within `min` and `max`; `bool` as `true` or `false`; `list` as a TOML array literal (`'["a","b"]'`) or a comma-separated list; `path` must exist inside the folder; `sha256` as 64 hex digits. Write with `toml_edit` so comments, key order and whitespace survive; a new table goes at its place in the order of the schema's `keys` (before the first existing table that comes later). `unset` removes the key and drops a table left empty.

**`add` and `remove`.** `add file SRC DEST` copies SRC to `files/<DEST as a relative path>` (refuse `..`, absolute or drive-root destinations, RMX "Root of the drive") and adds a `[[files]]` entry; `add wallpaper IMAGE --name N` keeps IMAGE as `wallpapers/<file>` (`original`), writes the 24-bit BMP `wallpapers/<stem>.bmp` (`source`) from `remix_preview::convert_wallpaper(…, (1024, 768), Fill)` (RMX-72), and adds `[[wallpapers.extra]]` (and `wallpapers.default` with `--default`); put it in its own file `src/cmd/add/wallpaper.rs` and, until WP-RMX-8's crate merges, accept only a 24-bit BMP (copied as both) and refuse other formats with `image.unreadable`; `add shortcut` adds `[[shortcuts]]` (an `--icon` is copied to `icons/`); `add startup` adds `[[startup]]`; `add component` adds or updates `[[components]]`. `remove KIND NAME` removes the entry by its schema `identity` field and the copied file when nothing else refers to it. Names already present are `item.exists`; absent ones `item.missing`.

**Transactions and the journal.** Every edit runs inside `RemixFolder::transaction(argv, …)`: changes are written to temporary files and renamed into place only when the closure succeeds, then one `[[edit]]` is appended to `.remix/journal.toml`:

```toml
# The commands that made this folder, in order. Written by remix; edit with remix, not by hand.
v = 1

[[edit]]
argv = ["init", ".", "--pattern", "dark", "--base-iso", "/mnt/games/scratch/remix-builder/base/afterglow-65534646.iso"]

[[edit]]
argv = ["add", "wallpaper", "/home/scott/Pictures/lake.jpg", "--name", "Lake", "--default"]
sha256 = { "wallpapers/lake.bmp" = "<hex>", "wallpapers/lake.jpg" = "<hex>" }
```

The argv is the canonical form (global flags dropped, `--dir` dropped, options in a fixed order), so the app and the CLI write the same journal for the same edit. `remix journal` prints each entry as a shell-quoted `remix …` line.

**Safety (`remix-model::safe`).** Port `validate_output`'s rules from reactos-liminal's `reactos_liminal/safepaths.py` and its tests from `tests/test_safe_outputs.py` (read them at `~/source/liminal-hq-labs/reactos-liminal`; that engine is retired but the rules stand). Refuse, with `folder.unsafe` and the reason: the home folder itself, `/`, the repository the binary runs from, the work folder or any folder holding it, a folder holding the base ISO, a non-empty folder with no `.remix/owned`, and symlinks or hard links (same device and inode) into any of those. Canonicalize before comparing.

**Staged promotion (`remix-model::stage`).** `StagedOut::begin` makes `.out.rmx-stage-<random>` beside `out/`; `promote` renames `out/` to `.out.rmx-previous`, the stage to `out/`, then removes the previous; `recover` on open restores `.out.rmx-previous` when `out/` is missing (an interrupted promotion) and removes stale stages older than a day. Only WP-RMX-7 calls `promote`.

**The build lock.** `.remix/build.lock`, held with `File::try_lock` for the life of a build and holding the PID; a second `acquire` is `build.locked` with the first PID.

**Patterns.** `crates/remix-model/build.rs` embeds every `patterns/*.toml` at build time, and the files under `patterns/<id>/` beside it (copied into the new folder by `init`, keeping their relative paths, so a pattern can bring placeholder files), with an empty list when the folder is absent, and re-runs when the folder changes, so WP-RMX-6 adds files without touching code. Tests use `crates/remix-model/tests/fixtures/patterns/`.

**`Scheme`.** The fork has ten schemes (Indigo and Indigo light besides RMX-19's eight); the schema is the source of choices. Keep the `Scheme` enum only if something needs it at compile time; otherwise replace it by the schema's `choices` and note the change in `docs/recipe-keys.md`.

**`explain`, `diff`, `lock`.** Spawn the engine (`explain --dir D [--kit K] --json`, `lock --dir D [--kit K]`) and relay its JSON (`--json`) or a plain rendering; `lock`'s result hashes the file the engine wrote. `diff` computes the recipe diff in Rust from `remix.toml` against the schema's defaults (the keys the folder sets) and adds the last build's payload manifest `disc` section when `out/` holds one. With no engine, `explain` and `lock` exit 1 with `engine.missing`; every other command works without an engine.

**`doctor`.** Engine found, its `--version` and `doctor --json` output merged (tools compared with `engine.toml` `[tools]`, a newer version only warns), `/dev/kvm` readable and writable, free space on the work folder's and the current folder's file systems against 18 GB (RMX-32), total memory and the cap method (`systemd-run --user` answering, else `prlimit`, else `none`). Exit 0 ready, 3 not.

## Tests

- Unit tests per module; the safety refusals ported one for one from `test_safe_outputs.py`, each asserting the reason.
- `crates/remix-cli/tests/folder.rs`: `init` plus 20 edits through the binary, then `journal`, then a replay of the journal into a fresh folder gives byte-identical folders (excluding `out/`), using `REMIX_ENGINE` pointed at `crates/remix-cli/tests/fake-engine/` (a folder holding a small `remix_engine` package with SPDX headers, run as `python3 -P -m remix_engine` like the real one, that answers `--version`, `schema`, `explain` and `lock` from fixtures) — so the test needs `python3` but no real engine. WP-RMX-7 extends the same fake.
- Comment and order preservation: a hand-commented `remix.toml` keeps every comment through `set`, `unset`, `add`, `remove`.
- JSON goldens for every `result` in README "The `--json` output" that this package makes, under `crates/remix-cli/tests/golden/`, updated with `RMX_UPDATE_GOLDEN=1`.
- `remix-events`: round-trip every kind; a larger `v` is refused; unknown fields ignored; a bad line does not stop `LineReader`.
- The existing `tests/cli.rs` loses the commands this package makes work.

## Budgets

`remix` release binary under 8 MB stripped (`cargo build --release -p remix-cli` once at the end, measured with `ls -l`); `init` plus 20 edits under 1 s on this machine (a test with a generous 3 s ceiling and the measured figure in the report).

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-5/`: a terminal transcript of `init`, five edits, `journal`, `explain --json` with the fake engine; the replayed folder's `diff -r` output (empty); the release binary's size. Note that the real engine was not run if it was not available.

## Not in this package

The schema drift gate: WP-RMX-1's engine test compares `engine/schema/recipe-schema.json` with `schema --json`, and `remix-model` embeds that same file, so no second CI job is needed.
