# WP-RMX-11 — decision rows and the SPEC text to land

Integrated into docs/decisions.md as RMX-213 to RMX-220 (RMX-K to RMX-R in order) and the owner decisions as RMX-221; the SPEC text is in SPEC.md and the Lintel fixes in docs/lintel.md.

WP-RMX-11 did not touch `SPEC.md` or `docs/decisions.md`. Reserve ids with `scripts/next-id.sh RMX 8 WP-RMX-11`; the rows are written as `RMX-K` to `RMX-R` until then (WP-RMX-10 used `RMX-A` to `RMX-H` and the app-fix `RMX-I` and `RMX-J`).

## Rows for `docs/decisions.md`

| Id | Decision | Chosen | Why and swap |
|---|---|---|---|
| RMX-K | What the app may start (extends "the app runs only `build` and `verify`") | `remix --json check [--test-boot]` (one-shot, to fill "Before building"), `remix --json build [--test-boot]` (streaming), `remix --json licences fetch --yes ID…` (streaming, only after D6), and WP-RMX-10's `doctor`. Nothing else; the engine and QEMU are never started by the app. The desktop's opener (`xdg-open`, or `$REMIX_OPEN`) is started for "Open folder", "Open pictures", "Open package" and "Open file" | `check` and `licences fetch` need the same consent and error handling as a build, and the app holds no HTTP code (RMX-23). Swap: `child.rs` (`remix_bin`, `opener`) |
| RMX-L | How the app signals a child | The child is started with `process_group(0)`; Cancel sends SIGTERM to the PID the app holds; after `REMIX_APP_CANCEL_GRACE` seconds (default 30) without `done` the app sends SIGKILL to the child's group and says so; a run that ends with no `done` after Cancel is recorded as `cancelled`. Signals are sent by running `kill -s TERM PID` and `kill -s KILL -- -PGID`, by number, never by name | The app is `unsafe_code = "forbid"` and its manifest has no signal crate. Swap: `rustix` or `nix` in `apps/remix-app/Cargo.toml`, then `ChildHandle::terminate` and `kill_group` in `child.rs` |
| RMX-M | Event delivery and the clock | A reader thread parses stdout with `remix_events::LineReader`, a line that is not an event (and standard error) becomes a `log` line from `remix`, and events are posted in batches of up to 4,000 or 40 ms. Each batch carries the time since the child started, and the screens draw that clock, never the wall clock, so a replayed stream draws the same frame every time. A 500 ms tick keeps the elapsed time moving while the engine is quiet | Event-to-screen latency under 100 ms and a UI thread that is not flooded. Swap: `BATCH_WINDOW` and `BATCH_MAX` in `child.rs` |
| RMX-N | The log view | Lintel's `LogView` over a `LogBuffer` of at most 200,000 lines (past 5% over, the oldest are dropped); a second buffer holds the filtered lines (All, Warnings, Errors); a line is `m:ss source: text`; find is not built (RMX-37: Lintel has none), the filter only | The buffer is the toolkit's and is cheap to append to. Swap: Lintel's find, when it has one, and `Msg::LogFilter` |
| RMX-O | S7 reads in-process and writes through the model | Components, files, sources (`remix-sources` catalogue and cache state, read only) and warnings (`remix_licence::warnings`) are read from the recipe and the kit in the app's process; packaging a source and declaring a file are `remix-model` transactions journalled as `remix licences include ID`, `remix licences exclude ID` and `remix licences declare PATH --component ID` (`Session::package_source`, `Session::declare`). The free space after a fetch is not shown, because the app cannot ask the file system for it without `unsafe` or a new dependency; `remix` refuses with `disk.space` before the first byte. The credits and source statement previews and "Hide" on a warning are not built | The data is the command line's own types. Swap: `licdata.rs`; free space when the manifest may add `rustix` |
| RMX-P | D6 is the consent; the progress is on S7 | D6 lists each file with its size and host and the total and answers yes or no; after a yes the progress (the `progress` events) shows inline on S7's Sources tab with Cancel fetch, which signals only that child | A child window cannot be fed from the main window's messages without a channel Lintel's `open_child` does not give. Swap: `dialogs/fetch.rs` and `screens/licences.rs` (`fetch_progress`) |
| RMX-Q | Stale | A result is stale when `remix.toml` or `remix.lock.json` is newer than `out/receipt.json`, or when the folder was edited while the build ran; S8 marks a running build the same way | The receipt carries digests but the app does not compute them. Swap: `report::changed_since` |
| RMX-R | Test seams | `child::override_bin` and `child::override_grace` replace `REMIX_BIN` and `REMIX_APP_CANCEL_GRACE` in tests (setting the process environment is `unsafe` in edition 2024); `tests/fake-remix.py` replays `tests/streams/*.jsonl` with `FAKE_REMIX_MODE` of `normal`, `hang` or `cancel`; `RemixBuilder::with_run`, `with_check`, `with_fetch` and `refreshed` set a state up | The cancel test asserts the fake's PID got SIGTERM, an unrelated child survives and a stubborn child's group is ended. Swap: none needed |

## OWNER DECISIONs

- OWNER DECISION: Does the app open folders and files with the desktop's opener | yes, `xdg-open` (`$REMIX_OPEN` overrides) | `child::opener`
- OWNER DECISION: Is "Build and test-boot" the default button | yes, when the check finds KVM; otherwise only "Build" is on, with the `build.no_kvm` reason | `screens/build.rs` (`before_view`)
- OWNER DECISION: Does a good build leave S8 for S9 by itself | yes, when the person is on S8 | `flow.rs` (`run_ended`)

## SPEC.md "The app", text to add after WP-RMX-10's paragraph

The app starts `remix` and nothing else of its own accord: `--json check` to fill "Before building", `--json build [--test-boot]` for a build and `--json licences fetch --yes ID…` after the fetch dialog's yes (plus `doctor`). A streaming child gets its own process group; its stdout is read through `remix-events` and posted to the screen in short batches, so the stage list, the determinate bar (only where `progress` arrives), the live log and the newest test-boot picture follow what the engine said and nothing else. Cancel asks first, sends SIGTERM to the child's PID only, and after 30 seconds without `done` ends the child's own group and says so. An `error` event opens a dialog in the catalogue's words with the engine's text folded under "Details". A finished build opens S9 from `out/receipt.json` and `out/SHA256SUMS`.

## Lintel fixes wanted (nothing was patched)

1. Find in the log view (RMX-37). The app has the filter only.
2. A way to draw a picture from a widget (`PaintCx::image`), so the test-boot pictures are drawn as they are and not as rectangles; at 1024 by 768 the rectangle grid is coarse (see WP-RMX-10's row RMX-B).
3. A table widget with a per-row action and keyboard row selection (S7 "Declare…").
4. A child window that can be sent messages from the main window, so D6 can show its own progress.
