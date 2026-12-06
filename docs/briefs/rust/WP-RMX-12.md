# WP-RMX-12 — Accessibility, keyboard and locales pass

**Builder:** one Sonnet. **Estimate:** 2 builder-days. **Branch:** `feat/wp-rmx-12-a11y-pass`. **Starts after:** WP-RMX-10 and WP-RMX-11 are merged. **Runs beside:** WP-RMX-13 only (it does not touch `apps/remix-app/src`). Read [README.md](README.md) first, then [docs/app-screens.md](../../app-screens.md) "Accessibility and keyboard" and "Keyboard shortcuts", [WP-RMX-10.md](WP-RMX-10.md) for the app's layout and Lintel rules, and Lintel's `docs/i18n.md` and accessibility notes.

## Finish line

- **Every screen and dialog** meets `docs/app-screens.md` "Accessibility and keyboard": an accessible name and role on every control; a visible 2 px accent focus ring; status never by colour alone; text scaling to 200% without clipping; reduced motion honoured; light and dark.
- **Keyboard:** every action reachable without a pointer; `F6` and `Shift+F6` cycle sidebar, content and status bar; `Ctrl+1` to `Ctrl+9` go to the screens; `Ctrl+B`, `Ctrl+Shift+B`, `Ctrl+.` (asks first), `Ctrl+L`, `Ctrl+F` (the current list's filter; the log has no find yet), `Ctrl+O`, `Ctrl+N`, `Ctrl+Z`, `Ctrl+Shift+Z`, `F10` and a lone `Alt`, `Esc` in dialogs; menus show their shortcuts. The map lives in one place, `apps/remix-app/src/keys.rs`, and the menus read it.
- **Live regions:** the build's progress announced politely at most every 10 s ("Stage 4 of 9, writing the cabinet"), errors assertively once.
- **Locales:** `en-XA` (30% longer) and `ar-XB` (right to left) render every screen and dialog without clipping or overlap; layouts mirror under `ar-XB`.
- **Fixes, not new features:** where a screen fails, fix it in that screen's module with the smallest change; a change larger than a few lines in a WP-RMX-10 or WP-RMX-11 module is raised with the lead first.
- `docs/app-screens.md` updated where behaviour differs; a decision row for `Ctrl+F` without log find.

## Owns

`apps/remix-app/src/keys.rs`, `apps/remix-app/src/focus.rs` (region cycling and focus order), `apps/remix-app/tests/{a11y,keyboard,locales}.rs` and their goldens, `apps/remix-app/build.rs`'s catalogue checks (with the lead's agreement, as WP-RMX-10 wrote it), small accessibility fixes in any screen module.

## Must not touch

`crates/**`, Lintel (report a Lintel accessibility gap; do not patch, see WP-RMX-10 "Patching Lintel"), `errors/catalogue.toml`, the app's dependencies.

## Tests

- **Keyboard walk:** a harness test that starts on S1 and reaches every screen, every dialog and every primary action by keys alone, asserting focus order against a committed list per screen, and that every shortcut in the table reaches its target.
- **Accessibility goldens:** the tree dump of every screen and dialog; a check that no interactive node lacks a name.
- **Locale goldens:** every screen and dialog at 100% in `en-XA` and `ar-XB`, and at 200% in `en-CA`, with an automated clipping check (no text run's measured width exceeds its box; use the harness's layout data).
- The catalogue check: no hard-coded user-visible string outside `messages/` and `errors/catalogue.toml` (a test that scans `src/` for string literals passed to text widgets, with an allow-list for symbols such as `✓`).

## Budgets

No change to the app's budgets from WP-RMX-10 (cold start under 500 ms, 200 MB resident, binary under 25 MB); measure again and report.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-12/`: PNGs of three screens in `en-XA` and `ar-XB` and at 200%, the keyboard-walk log, the accessibility dump of S8. Not verified: a real screen reader (Orca) unless captured and said so; Windows Narrator.
