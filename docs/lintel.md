# Lintel

The app is built on Lintel, Liminal HQ's Rust UI toolkit (Lintel's own decisions are `UIK-n`). This page records what Lintel actually is today, how the app depends on it, and where it falls short of the screens. Read on 2026-12-05 from the local clone at `~/source/liminal-hq-labs/lintel`, `main` at `b166a4c`.

## How the app depends on it

- **Local only.** Lintel has no remote and nothing is published (its UIK-2: "local on `main` only, no remote"). The app takes it as a path dependency on a clone beside this repository: `~/source/liminal-hq-labs/lintel` next to `~/source/liminal-hq-labs/remix-builder`, so `apps/remix-app/Cargo.toml` names `../../../lintel/crates/…`.
- **Its own workspace.** `apps/remix-app` is excluded from the root workspace (RMX-1.2), because Cargo loads every member's manifest and CI has no Lintel clone, and because Lintel's `[patch.crates-io] winit` (its UIK-202, a small Wayland patch) applies only at a workspace root; the app's root repeats the patch against `lintel/third_party/winit`.
- **CPU only for now.** The app turns off `lintel-shell`'s and `lintel-render`'s default `gpu` feature, so a build needs no wgpu or vello. The GPU backend is one feature away when the app wants it.
- **Not in CI.** CI builds the root workspace only. The app is checked locally with `cargo check --manifest-path apps/remix-app/Cargo.toml`.
- **When Lintel gets a remote,** the path becomes a git dependency at a pinned commit, the app can rejoin the root workspace, and CI builds it (a swap noted in RMX-1.2).
- **If Lintel stalls,** RMX-27 holds: there is no interim GUI, the CLI path to the first demo does not wait, and only the app's screens are re-cut on the fallback.

## Where Lintel really is

The brief for this repository described Lintel as mostly stubs, and Lintel's own README still says so ("Every other crate is a stub … the gallery prints its version"). Its `docs/progress.md` and code say otherwise: the spike, the scaffold and waves 3 to 7 are built, plus later packages (gallery chrome and fixes, popups on Wayland, X11 and Windows, the ribbon, tooltips and the About window). The crates hold a retained widget tree with taffy layout and an AccessKit tree, text through parley, a CPU and a GPU renderer, Linux and Windows shells, window chrome, form controls, menus, lists, tabs, a sidebar, a tree, a scroll view, progress, a log view, toasts, dialogs and a file picker, and a headless test harness with PNG and accessibility goldens.

So the plan's gates for the app — WP-RMX-10 after Lintel's wave 5, WP-RMX-11 after its wave 6 (PLAN §7a) — are met as far as the waves go. The window in `apps/remix-app` opens with Lintel's title bar and status bar today (evidence: `~/Documents/Liminal HQ/Remix builder/Scaffold/01-remix-app-window-xvfb.png`, Xvfb, CPU renderer).

## Gaps for the app

What the screens need ([app-screens.md](app-screens.md), "What the screens need from the toolkit") against what Lintel has. The first three were found while building the window skeleton and are new; the rest restate RMX-37 against Lintel's code.

| Gap | Effect on the app | What the app does (WP-RMX-10) |
|---|---|---|
| **No app catalogue.** Lintel's message catalogue is generated at build time from Lintel's own `messages/*.toml`; an app cannot add its keys | The app's strings cannot be `t(msg::…)` | The app compiles `apps/remix-app/messages/en-CA/*.toml` itself (`build.rs`) with a marked copy of Lintel's `shared/catalogue.rs`, generating `en-XA` and `ar-XB`; strings reach widgets as `UiText::data`, resolved when the view is built. Goes when `lintel-i18n` has an app hook |
| **No exported text adapter.** The `TextMeasure` over `lintel-text` lives in the gallery and the test harness | Each app copies about 100 lines | `apps/remix-app/src/text.rs` is a marked copy; it goes when `lintel-text` exports one |
| **The winit patch is per workspace** | Every app on Lintel must repeat `[patch.crates-io]` | Repeated in `apps/remix-app/Cargo.toml` |
| **No way to draw a picture from a widget.** `PaintCx` has fills, strokes, clips and text; `DisplayList::image` is not reachable. Nor can a widget fill with a gradient (`Brush::Gradient` exists in the scene but `PaintCx::fill` takes a colour), and `WindowConfig` has no icon | The desktop previews, the pattern cards' pictures, the test-boot pictures and the window's own icon | `widgets/image.rs` is the one place a picture is drawn: it averages the picture onto a grid of whole logical pixels, merges equal cells into rectangles (a flat desktop is about 420 rectangles a card) and keeps them. `art/logo.rs` draws the logo from paths, with the gradient as clipped bands. The window has no icon of its own. Wanted: `PaintCx::image(Image, Rect)`, a gradient fill, a window icon and a picture slot on `DialogSpec`, all in the request at `~/Documents/Liminal HQ/Remix builder/Lintel request - draw pictures.md` |
| Tables with columns | S4's tables | `widgets/table.rs`: Lintel's rows and columns, a header, separators and a root widget with the `Table` role. Wanted: a table widget with sortable columns and row selection |
| Find in the log view | S8's Find | WP-RMX-11: filter only |

The tree view the plan listed as a gap exists now (`Tree`, `TreeItem` in Lintel's `docs/lists.md`), so S9's "Show changes" can use it; whether it shows sizes in a second column is not checked.

## Fixes wanted from Lintel

Nothing in Lintel was patched from here; each item has a workaround in the app, named with its decision.

1. **`PaintCx::image(Image, Rect)`**, so a widget can draw a picture; the card pictures, the preview and the test-boot pictures are merged rectangle grids meanwhile, one cell to a logical pixel (RMX-205, RMX-271). With it `widgets/image.rs` shrinks to one call. Also a gradient fill from a widget (the logo's sky is clipped bands, RMX-274), a window icon on `WindowConfig` (RMX-277) and a picture slot on `DialogSpec` (the About window is a custom dialog, RMX-276). All four are in the request for Lintel's lead at `~/Documents/Liminal HQ/Remix builder/Lintel request - draw pictures.md`, with the numbers and the swap point; it waits to be handed over.
2. **An app hook in `lintel-i18n`** and an exported `TextMeasure` adapter, so the app's catalogue and `text.rs` copies can go (RMX-60, RMX-204).
3. **A focus request that names a widget or region from `update`** (a `Command::Focus` taking a name or a region id), so `F6` and `Shift+F6` can cycle the sidebar, the content and the status bar, `Ctrl+L` can focus the log and `Ctrl+F` a filter field (RMX-223, RMX-224).
4. **Find in the log view**; the app has the filter only (RMX-37, RMX-216).
5. **A table widget** with columns, sorting, keyboard row selection and a per-row action whose accessible name includes the row (S4's "Remove" on every row, S7's "Declare…") (RMX-205).
6. **A `Button` with an accessible name apart from its visible label**, so S7's "Declare… {path}" can show a short label at 200% (RMX-230).
7. **A child window that can be sent messages from the main window**, so D6 can show its own progress (RMX-218), and one that resizes when the text scale changes while it is open.
8. **Text fields:** a message when a field loses focus (the app commits drafts on Enter and when a screen is left, RMX-206) and a drawn `description` (it is read by assistive technology only).
9. **Sidebar:** a badge, and a row that grows with or wraps its text instead of a fixed 40 px row, so a long label at 200% does not overlap its neighbour (RMX-226).
10. **Dialogs and messages:** a dialog whose content is wider than its window should clip or wrap, not widen its layout and push its buttons off the edge (a 640 px `Label` in a 560 px `Dialog`); `MessageDialog` should wrap its message and note, which today run past the window and, under right to left, start left of it (the app widens the window, RMX-226).
11. **A scroll view that scrolls sideways** when its content is wider than the window, so a wide table is reachable at 200% in a small window.
12. **Menu items' accessibility nodes should carry their shortcut** (AccessKit `keyboard_shortcut`); the key is drawn but not in the tree, so a screen reader does not say "Ctrl+B".

## Not verified

- The app on Wayland, on a real GNOME or KDE session, on Windows, with the GPU backend or with a screen reader. Only an Xvfb run with the CPU renderer was looked at.
- Lintel's widget behaviour beyond what its own `docs/progress.md` claims; this page did not re-run Lintel's tests.
- Budgets: measured on Xvfb with the CPU renderer only (first frame under 100 ms, 37 MB resident, a 16.6 MB binary); not on a desktop session.
