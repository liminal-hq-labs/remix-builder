# WP-RMX-12 — decision rows and the SPEC text to land

Integrated into docs/decisions.md as RMX-222 to RMX-230 (RMX-12a to RMX-12i in order), with the owner decisions in RMX-224 and RMX-226; the SPEC text is in SPEC.md and the Lintel fixes in docs/lintel.md.

WP-RMX-12 did not touch `SPEC.md` or `docs/decisions.md`. Reserve ids with `scripts/next-id.sh RMX 9 WP-RMX-12`; the rows are written as `RMX-12a` to `RMX-12i` until then (earlier packages used `RMX-A` to `RMX-R`).

## Rows for `docs/decisions.md`

| Id | Decision | Chosen | Why and swap |
|---|---|---|---|
| RMX-12a | One keyboard map | `apps/remix-app/src/keys.rs` is a table of rows (action, key, description, who handles it: a menu item, the window, the toolkit, or "not built"). The menus take their key from it (`keys::shortcut`), the window binds the rows no menu shows (`keys::window_shortcuts`: `Ctrl+1` to `Ctrl+9`, `Ctrl+L`, `Ctrl+F`), and the Keyboard shortcuts window lists it (`keys::help`). A test presses every row and checks the message it sends; another fails if a key is written anywhere else in `src/` | The key that runs a command, the text beside it in a menu and the help cannot drift. Swap: add a row in `keys::table` |
| RMX-12b | `Ctrl+F` without log find, and `Ctrl+L` | `Ctrl+F` opens the log's filter drop-down on S8 once a run has made a log, and does nothing elsewhere (no other screen has a list with a filter); `Ctrl+L` goes to S8, where the log is. Neither moves the keyboard focus into the log | The toolkit has no find in the log view (RMX-N) and no way to focus a named widget from a message. Swap: `Msg::FindInList` in `app.rs`, `keys::message` |
| RMX-12c | `F6` and `Shift+F6` are not built | The map lists them as "not built" (`keys::How::Pending`); the shortcuts window leaves them out; a test asserts they send nothing. Tab already reaches the sidebar, then the content, in that order (the committed tab-order list, `tests/golden/keyboard/tab-order.a11y.txt`) | Moving focus to the sidebar, the content or the status bar needs a focus request that names a region (see "Lintel fixes wanted"). Swap: set the two rows' `how` to `Window` and add the messages in `keys::message` |
| RMX-12d | Live regions | Progress is `Stage {n} of {of}, {stage}` (the catalogue's name for a known stage id, else the engine's title; `Stage {n}, {stage}` before the total is known), polite, at most every ten seconds by the engine's clock. The first `error` event of a run is one assertive alert, `{title}. {what to do}` from the error catalogue; later errors go to the log only | `docs/app-screens.md` "Accessibility and keyboard". Swap: `announce.stage` and `announce.stage_open` in `messages/en-CA/keys.toml`, `BuildRun::apply` in `run.rs` |
| RMX-12e | Large text | The sidebar is 220 px wide at 100% text and grows by 0.8 of the text scale above 1, to 396 px at 200%; a dialog's window grows with the text scale, up to double; table columns and the status word column are a least width and grow with their text; a message window (About, Commands) is widened to hold its longest line at about nine logical pixels a character. The large-text tests run in a 1920 px wide window | A sidebar row is one line of fixed height, so a longer label overlaps its neighbour; the dialogs lay out at one size. Swap: `RemixBuilder::sidebar_width` in `frame.rs`, `dialogs::scaled` and `dialogs::widened` |
| RMX-12f | How clipping is checked | `tests/common/mod.rs::overflow` walks the display list and reports a text run whose first or last glyph origin lies outside the window, an enclosing clip, or the box of the labelled node it starts in, to within a pixel. It looks at horizontal spill only, and takes the last glyph's origin as the run's end, so it never blames a run for room it has | The harness has no glyph advance. Vertical overlap (a fixed-height row with two lines of text) is not found by it; the goldens are the check for that |
| RMX-12g | The catalogue rule | `tests/a11y.rs::no_user_visible_string_is_outside_the_catalogue` scans `src/` for a string literal passed to a text widget or text helper (`Label::new`, `Button::new`, `note`, `section` and the others it names), with the marks drawn beside a word (`✓ ✕ ! ● ○ … · — ▸ ☰ ▾ ×`) allowed. `build.rs` is unchanged | A test, not a build step, so a new widget name is one line in the test's list. Swap: `TEXT_CALLS` and `MARKS` in `tests/a11y.rs` |
| RMX-12h | Dark pattern wording | `pattern.dark.summary` is "Graphite colours and no desktop icons", the pattern's own summary (`patterns/dark.toml`); the Start goldens are regenerated | The card said "the dark wallpapers only", which the pattern does not do (it sets the Graphite scheme and hides desktop icons). Swap: `messages/en-CA/s1-start.toml` |
| RMX-12i | One known spill at 200% | S7's "Declare… {path}" button (Your files tab) runs about 250 px past the right edge at 200% text in a 1920 px window; the locale test lists it by name and expects nothing else | The button carries the file's whole path as its label so a screen reader can tell the rows apart, and a `Button` has one text for both. Swap: give the button a short visible label and a separate accessible name when Lintel's `Button` can take one, then delete the `retain` in `tests/locales.rs` |

## OWNER DECISIONs

- OWNER DECISION: Does text at 200% have to fit the default 1180 px window | no: at 1180 px the wide tables (S4 files and shortcuts, S7 files) and S8's stage-plus-picture row clip on the right at 200%; the large-text goldens are drawn at 1920 px, where nothing spills | `Variant` in `tests/locales.rs` (`width`), then the table and S8 layouts: each screen lays out for a 960 px content column (`ui::CONTENT_WIDTH`), so the fix is wrapping rows or a horizontal scroll, not a width tweak
- OWNER DECISION: Is `F6` region cycling worth waiting for Lintel | yes, left out; Tab order does the job meanwhile | `keys::table` (`How::Pending`)

## SPEC.md "The app", text to add after WP-RMX-11's paragraph

The app's keys are one table (`keys.rs`) that the menus, the window and the shortcuts window read. Every control has a name and a role in the accessibility tree and is reached by Tab in the order it is laid out (title bar, sidebar, content), with the focus ring showing; the build's progress is a polite live region at most every ten seconds and its first error is one assertive alert. Text at 200% widens the sidebar and the dialogs. `en-XA` and `ar-XB` draw every screen and dialog, mirrored under `ar-XB`, and tests check that no text runs past its box. `F6` between regions, focusing the log with `Ctrl+L` and find in the log are not built.

## Lintel fixes wanted (nothing was patched)

1. A focus request that names a widget or landmark from `update` (a `Command::Focus` taking a name or a region id), so `F6` and `Shift+F6` can cycle the regions, `Ctrl+L` can focus the log and `Ctrl+F` a filter field. Same wish as the app-fix note.
2. `MessageDialog` does not wrap its message or its note: a longer line runs past the window, and under right-to-left it starts left of it. The app widens the window to cover it (RMX-12e).
3. A sidebar row that grows with its text (or wraps) instead of a fixed 40 px row, so a long label does not overlap its neighbour.
4. A scroll view that scrolls sideways when its content is wider than the window, so a wide table is reachable at 200% in a small window.
5. The accessibility node of a menu item should carry its shortcut (AccessKit `keyboard_shortcut`): today the key is drawn but not in the tree, so a screen reader does not say "Ctrl+B".
6. A text-scale-aware child window: the shell opens a dialog at the size the app asked for and cannot resize it when the text scale changes while it is open.
7. Table rows with the same action name ("Remove" on each row of S4) should be named with the row (a per-row accessible name). The table here is the app's own; it needs the row's name passed to the button, which `Button` cannot take apart from its visible label.

## Not verified

A real screen reader (Orca) and Narrator were not run. The tree is checked as text and for names; how it is spoken is not.
