# Driving the app

An agent or a test can look at the Remix Builder app and use it through Lintel's drive interface: the widget tree, queries with built-in layout checks, typed batches, screenshots, input and a few named actions the app registers. It exists only in a dev build, runs only when asked for and never touches the desktop. How the interface works is Lintel's `docs/drive.md` and `docs/drive-mcp.md`; this page is what the app adds (RMX-347 to RMX-349).

## What is compiled in

The `drive` Cargo feature of `apps/remix-app` (`lintel-shell/drive` and `lintel-drive`) adds the interface and the app's actions. It is off in a default or release build, and nothing in packaging turns it on: `packaging/app/build.sh` runs `scripts/check-no-drive.sh` on the release binary and stops if it holds a drive string (`scripts/check-no-drive.sh --control BINARY` is the inverse, for a dev build, so the search can fail). Even in a drive build nothing starts unless `LINTEL_DRIVE=1`: no thread and no socket.

```sh
cargo build --manifest-path apps/remix-app/Cargo.toml --features drive     # target/debug/remix-builder
cargo build -p lintel-mcp                                                    # in the Lintel clone beside this repository
```

## The actions

Registered in `apps/remix-app/src/drive.rs` (`remix_app::drive::actions()`), read with `lintel_list_actions` and called with `lintel_call_action`. A query reads through `&RemixBuilder`, and the recipe only through `Session` (`remix-model`). A command is one of the app's own messages, so it goes through `update` like a click and the model's rules and journal apply.

| Action | Kind | Does |
| --- | --- | --- |
| `model.summary` | query | the open folder, screen, theme, scheme, counts of wallpapers, apps (files, shortcuts, startup, components) and trims, undo depth, the licence state (kit, components, files, sources, warnings, bytes to fetch) and the notice |
| `build.state` | query | the build and the licence fetch (running, stage, warnings, errors, last error, outcome, exit) and whether a check runs |
| `screen.go {screen}` | command | `Msg::Go`: one of the nine screens by its word (`start`, `appearance`, … `result`) |
| `scheme.set {scheme}` | command | `Msg::Set("appearance.scheme", …)`: one of the ten schemes, a journalled and undoable `remix set` |
| `folder.open {path}` | command | `Msg::Open`: a folder under `REMIX_WORK`, `REMIX_TEST_TMP` or the temporary folder; anything else is refused before the app sees it |

No action starts a build, a check or a download, and none writes outside a folder the app already owns. The build's own lines (what `remix` printed, as the Check and build screen shows them) are also in the interface's log ring under the source `remix`, so `lintel_read_logs` and `lintel_wait_for` with a `log` condition can follow a build.

## Registering `lintel-mcp`

`.mcp.json` at the repository root registers Lintel's MCP server for agents working here. It names the binary in the Lintel clone beside this repository (`~/source/liminal-hq-labs/lintel/target/debug/lintel-mcp`, built with `cargo build -p lintel-mcp` there; `LINTEL_MCP_BIN` overrides the path). The server launches only binaries under `~/source` (`LINTEL_MCP_ROOTS` widens that), so the shared `target/` of this repository is covered and a scratch target folder elsewhere needs its root added.

The recipe for an agent:

1. `lintel_session {"action": "start", "command": "<repo>/target/debug/remix-builder", "display": "xvfb", "env": {"REMIX_WORK": "…"}}`. Headless (the default) draws nothing and needs no X server; `xvfb` runs the real window shell on a private display, which the owner never sees. Either way the app's display variables are removed and its config, data and drive socket are private to the session.
2. `lintel_call_action folder.open` for a remix under the temporary folder or `REMIX_WORK` (`remix init --pattern … --base-iso … DIR`), or leave none open.
3. Look with `lintel_tree` and `lintel_screenshot`; act with `lintel_interact` or the actions; check with `lintel_query` and `lintel_batch`.
4. `lintel_session {"action": "stop"}`.

`apps/remix-app/tests/drive/nine_screens.py` is that recipe as a script: it opens a remix, asserts the Start page's cards are equal in height and width, aligned and not overlapping, clicks through the nine sidebar entries with one batch (a heading on each, nothing unnamed or overlapping in the sidebar, one picture each), sets a scheme through the model and checks a refused folder.

```sh
python3 apps/remix-app/tests/drive/nine_screens.py --remix /tmp/remix-drive-demo --out ~/Documents/"Liminal HQ"/"Remix builder"/WP-RMX-10/drive --display xvfb
```

`apps/remix-app/tests/drive/qa_a.py` drives the first-use fixes against a real `remix`, the engine and a base disc, on a private Xvfb display: Create with no base disc, a new remix that prepares itself, Tab and Ctrl+S keeping typed text with the close question, and Ctrl+B after a failed check. It runs locally only.

`apps/remix-app/tests/drive/qa_b.py` does the same for the second batch: Preferences' theme changing the open window, Add files keeping its buttons on screen with a source address, Add shortcut's inline messages and the Appearance preview hiding the stock icons.

`apps/remix-app/tests/drive/qa_c.py` does the same for the plain-language pass: the nine pages with a check that no internal word is on screen, Appearance's "whose desktop" choice (against a schema that has `desktop.hide_icons_for`), a refused disc label, Add files with nothing chosen, the warnings naming a file as Your files does, the check list, and the Keyboard shortcuts, Preferences and About windows. It needs the same real `remix`, engine and base disc.

`apps/remix-app/tests/drive/qa_d.py` does the same for small windows and layout: every page, with each tab of Apps and files and of Licences and sources, at 1180 by 760 and at 2x on Xvfb and at 900 by 600 and the smallest size headless (Lintel resizes only a headless window), checking that nothing reaches past the window's edge, no control overlaps another and every control is named; then the Keyboard shortcuts window's OK button, the Add licence buttons, the Check button while a check runs, a page opening at its top, the Folder field's label and default, an empty remix title and the labels on Start at logon. It needs the same real `remix`, engine and base disc.

In the harness the same JSON runs with no process at all: `apps/remix-app/tests/drive_actions.rs` (needs `--features drive`) calls each action through `Harness::with_actions` and runs the card check as a drive query.

## Not covered

Popups and menus under the headless runner (they draw inside the window), a real window manager's decorations (Xvfb has none), the GPU renderer on a driven run (the driven runs use what `LINTEL_RENDERER=auto` picks), and Windows and macOS.
