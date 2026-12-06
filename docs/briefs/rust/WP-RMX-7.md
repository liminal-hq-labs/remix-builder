# WP-RMX-7 — Build driver

**Builder:** one Sonnet. **Estimate:** 3 builder-days. **Branch:** `feat/wp-rmx-7-build-driver`. **Starts after:** WP-RMX-5 is merged. **Runs beside:** WP-RMX-17 and WP-RMX-8's phase 2. Read [README.md](README.md) first; its rules, "The engine boundary", "Crate APIs → `remix-events`", "Error codes", "Exit codes", "The `--json` output" and "The Quill contract" are binding. Read [docs/events.md](../../events.md) and [docs/remix-model.md](../../remix-model.md) "Safety".

## Finish line

- `remix check`, `remix build [--test-boot] [--events] [--install-cd]` and `remix verify [--events]` work, human and `--json`, against the engine boundary in README, proved against a fake engine; the real engine run is a separate, later evidence step.
- **`check`** runs everything that can fail before a build, in this order, and reports each as an item (README `check` result): the folder is a remix and not schema-drifted; recipe and lock agree (spawn the engine's `lock` into a temporary copy and compare); every file the recipe names exists with its locked SHA-256 (`file.missing`, `lock.drift`); included sources are fetched or downloads are allowed (`sources.unfetched`, through `remix-sources`); the licence warnings (`remix_licence::warnings`, never a failure); the engine's `doctor`; disk space (RMX-32, plus the included sources' sizes); KVM when `--test-boot`; the downloads a build would need (the base kit when not cached), never fetched here. Exit 0 ready, 1 a folder problem, 3 a host problem.
- **`build`** takes the build lock, runs `check`, makes `StagedOut`, fills `STAGE/.prepared/` (wallpapers converted with `remix_preview::convert_wallpaper` at `settings.display_width × display_height` with the folder's fit, plus `prepared.json`), then spawns `remix-iso` with `--events -`, relays every event, then finishes the licence package (WP-RMX-17's `write_package_sources` when `sources.include` is not empty, `WARNINGS.txt` from the warnings, then `SHA256SUMS` last), runs `remix_licence::check` (any failure is `licence.failed`, `out/` untouched), writes `SHA256SUMS` for `out/`, `receipt.json`, `build.log` and `build.events.jsonl`, and promotes the stage. With `--test-boot` it then runs `verify`. The stages it emits itself are `folder` (before the engine) and `licences` (after); the engine's own stage events pass through with their ids and titles; `n` and `of` are renumbered so the whole run counts from 1.
- **`verify`** needs a promoted `out/` (`build.none`), takes the build lock, spawns `remix-verify` writing `out/test-boot/` through its own stage folder, relays, and updates `receipt.json`'s outcome to `verified` or `failed`.
- **Relay.** Each engine line is parsed with `remix_events::parse_line`; a good line is written to standard output (with `--events` or `--json`), appended to `build.events.jsonl` exactly as received, and rendered to `build.log` and, without `--events`, to standard error as plain text. A bad line becomes a `log` line with `source` `remix` saying so, and the run continues (protocol rule). An engine that exits without `done` gets a synthesized `error` `engine.failed` and `done` `failed`.
- **Cancel.** SIGINT or SIGTERM to `remix` (through `signal-hook`) forwards SIGTERM to the engine's PID (`nix::sys::signal::kill`), waits up to 25 s for its `done`, then sends SIGKILL to the engine's process group (spawned with `process_group(0)`), emits `done` `cancelled` if the engine did not, leaves the stage for diagnosis, never touches `out/`, and exits 130. Never signals by name, never any PID it did not spawn.
- **Memory cap (RMX-33).** `systemd-run --user --scope --quiet -p MemoryMax=<cap> --` in front of the engine when `systemd-run --user --version` and a user bus answer, else nothing; `--memory-max` always passed. An engine killed by the cap (exit 137 or the scope's `oom-kill` result) is `memory.cap`. The cap is 3 GiB unless `REMIX_MEMORY_MAX` says otherwise.
- **The catalogue.** `errors/catalogue.toml` complete for every code in README "Error codes", each with `title`, `what_to_do` and `exit`, strings in the voice of `docs/app-screens.md` D5; `remix_events::catalogue` renders them; the human output of any failed command is `title`, then `what_to_do` with its arguments, then "Details:" and the engine's `detail`.
- `SPEC.md` ("Command line", "Event protocol", "Safety", "Settings and defaults"), `docs/events.md` (transport is standard output, the `artefact` field, the `args` object, the new kinds and codes) and `docs/cli.md` updated; decision rows for the transport, the memory-cap method, the exit codes 3 and 130 and the stage renumbering.

## Owns

`crates/remix-events/**` (from WP-RMX-5's merge on), `errors/catalogue.toml`, `crates/remix-cli/src/cmd/{check,build,verify}.rs`, `crates/remix-cli/src/build/**` (spawn, relay, cancel, receipt, sums), their rows in `src/cmd/mod.rs`, `crates/remix-cli/tests/{check,build,verify}.rs`, `crates/remix-cli/tests/fake-engine/**`.

## Must not touch

`crates/remix-model` (WP-RMX-5's API has `StagedOut`, `BuildLock` and the transaction; ask the lead for a change), `crates/remix-licence`, `crates/remix-sources`, `crates/remix-preview` (call them, do not edit them), `src/engine.rs` beyond adding a streaming spawn function at its end (agree it in the pull request), `engine/`, `apps/`.

## Interfaces

- README "The engine boundary" for the spawn, README "Crate APIs → `remix-events`" for the types, README receipt JSON for `receipt.json`.
- The stage ids the build itself emits: `folder` ("Check the folder") and `licences` ("Licence package"). Every other id comes from the engine; the app shows the event's `title` when it has no catalogue string for an id, so a Remaster delta with different stages needs no Rust change.
- `artefact` events use the field `artefact` for the artefact's kind (not `kind`, which is the event's); see OPEN-QUESTIONS.

## Tests

- A scriptable fake engine (`crates/remix-cli/tests/fake-engine/fake_engine.py`, SPDX header, standard library only, run through `REMIX_ENGINE`) that reads a scenario file named by `FAKE_ENGINE_SCENARIO`: emit these lines with these delays, write these files into `--out`, exit with this code, ignore or honour SIGTERM, hang, print a malformed line, print `"v":2`.
- Scenarios: a clean build (the receipt, `SHA256SUMS` and promoted `out/` as goldens with times masked); an engine `error` (`guard.mismatch` rendered from the catalogue, `out/` unchanged, exit 1); an engine that dies without `done` (`engine.failed`); a malformed line (logged, run continues); `"v":2` (`engine.protocol`); a licence failure from a broken package (`licence.failed`, `out/` unchanged); a second build while one holds the lock (`build.locked` with the PID); cancel during a stage (`done` `cancelled`, exit 130, stage kept, `out/` unchanged); an engine that ignores SIGTERM (killed after the grace period; the test uses a 2 s grace through `REMIX_CANCEL_GRACE`).
- **Cancel touches only its own child:** the test starts an unrelated `sleep 60` child of its own, cancels the build, and asserts that process is still alive and that the engine's process group is gone.
- Relay latency: the fake engine timestamps each line; the test reads `remix build --events` and asserts each line arrives within 100 ms (generous ceiling in CI; report the measured figure). Flush after every line; never buffer standard output in blocks.
- `check` with each problem in turn, asserting the exit code (1 or 3) and the item's code.

## Budgets

Event relay latency under 100 ms. The build's own memory under 50 MB resident apart from the engine. No test sleeps more than 3 s; the whole suite under 60 s.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-7/`: a transcript of `remix build --json` with the fake engine, the resulting `out/` listing and `receipt.json`, the cancel test's output. When the engine's `remix-iso` exists, one real build of the identity remix on the local Remaster disc (`REMIX_WORK=/mnt/games/scratch/remix-builder/work`) with its receipt and timings; say plainly if that was not possible.
