# WP-RMX-11 — Licence manager, build and result screens

**Builder:** one Sonnet. **Estimate:** 4 builder-days. **Branch:** `feat/wp-rmx-11-build-screens`. **Starts after:** WP-RMX-10, WP-RMX-7 and WP-RMX-17 are merged. **Runs beside:** nothing in `apps/`; an engine package or WP-RMX-13's CLI half may run beside it. Read [README.md](README.md) first ("The `--json` output", "Error codes", "Exit codes" and the receipt are binding), then [docs/app-screens.md](../../app-screens.md) S7, S8, S9, D4, D5, D6, "During a 10 to 20 minute build", "Errors in plain language", "It never runs QEMU itself", and [WP-RMX-10.md](WP-RMX-10.md) for the app's layout, catalogue and Lintel rules (the same Lintel path and no-patch rule apply).

## Finish line

- **S7 Licences and sources**, four tabs: Components and Your files (from `remix-licence`'s inventory types and the folder, in-process), Sources (from `remix-sources`'s catalogue and cache state, in-process, read-only), Checks and warnings (`remix_licence::warnings` in-process; the last build's `check` result from `out/receipt.json`), with the "not legal advice" line in the header (RMX-42). "Declare…" uses D1's component form and edits through `remix-model` transactions (journalled as `remix licences declare …`).
- **Fetching** after D6 consent (each URL and size, the total, the free space after): the app spawns `remix --json licences fetch --yes ID…` and shows its `progress` events in D6's progress view; cancel signals only that child. The app holds no HTTP code. "Never download" in Preferences passes `--offline`.
- **S8 Check and build:** "Before building" from `remix --json check` (each item's state as mark and word, never colour alone); D2 consent before any download the check lists; Build and "Build and test-boot" (default on Linux with KVM, RMX-15; with no KVM the reason from `build.no_kvm`). The build spawns `remix --json build [--test-boot]` in its own process group (`process_group(0)`), reads its event lines on a thread through `remix_events::LineReader`, and posts them to the UI with `Proxy<Msg>`. The stage list follows `stage` events (catalogue string for a known id, else the event's `title`), elapsed time per stage, the typical time from the last receipt; a determinate bar only where `progress` arrives, indeterminate otherwise; the live log in Lintel's `LogView` (virtualised, filter all, warnings, errors; find is not in Lintel yet — default: no find, the filter only, RMX-37); the latest test-boot screenshot refreshed on each `artefact` event whose `kind_of` is `screenshot`; the polite live region at most every 10 s; "You can keep editing" and the stale mark when the folder changes after the build starts.
- **Cancel (D4):** asks first; SIGTERM to the child's PID only; after 30 s without `done`, `killpg` SIGKILL on the child's group, and the app says so. Never signals by name, never anything it did not spawn.
- **D5 Error:** from an `error` event's `code` through `remix_events::catalogue` (title, what to do with `args`), "Details" folded with a copy button; an unknown code shows `error.unknown` and the engine's message.
- **S9 Result:** from `out/receipt.json` and `out/SHA256SUMS`: disc path, size and SHA-256 with copy; licences line; changes counts with "Show changes" (`List::tree` from the payload manifest the receipt names); test-boot pictures (the app-local image view); open folder; "Show as commands…" (the journal); "Build again"; the share and QEMU-only notes; the stale note.
- The S7 to S9 and D4 to D6 message files filled; the placeholders from WP-RMX-10 replaced.
- `SPEC.md` "The app" and `docs/app-screens.md` updated where the build differs; decision rows for spawning `licences fetch` and `check` (an addition to "the app runs only `build` and `verify`").

## Owns

`apps/remix-app/src/screens/{licences,build,result}.rs`, `apps/remix-app/src/dialogs/{cancel,error,fetch}.rs`, `apps/remix-app/src/child.rs` (spawn, read, cancel), `apps/remix-app/messages/en-CA/{s7-licences,s8-build,s9-result,d4-d6}.toml`, the three rows in `src/screens/mod.rs`, `apps/remix-app/tests/{licences,build,result}.rs` and their goldens.

## Must not touch

S1 to S6, the frame, D1 to D3 and their message files (WP-RMX-10's; ask the lead for a hook), `crates/**`, `errors/catalogue.toml`, Lintel.

## Tests

- Goldens of S7 (each tab), S8 before, during (from a recorded event stream replayed through a fake `remix`) and after, S9, D4, D5 and D6, at 100% and 200%, dark and light.
- A fake `remix` script (`apps/remix-app/tests/fake-remix.py`) pointed at by `REMIX_BIN` that replays a recorded `build --json` stream, with modes for an error, a hang and a cancel; the cancel test asserts the fake's PID got SIGTERM, an unrelated child of the test survives, and the group is killed after the grace period (`REMIX_APP_CANCEL_GRACE` shortens it in tests).
- The log view: a stream of 200,000 lines keeps the newest in view unless scrolled up; a frame-time measurement while scrolling.

## Budgets

The log view keeps 200,000 lines and scrolls at 60 fps (frame time under 16 ms measured in the harness; report the figure). Event-to-screen latency under 100 ms.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-11/`: PNGs of each screen and dialog, a short screen recording of a replayed build with a cancel, the frame-time figure. When a real engine build exists, one run of the first demo through the app. Not verified: a real test boot unless captured; Windows; a screen reader.
