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
| **No way to draw a picture from a widget.** `PaintCx` has fills, strokes, clips and text; `DisplayList::image` is not reachable | Thumbnails and the desktop preview | `widgets/image.rs` paints runs of equal-coloured rectangles on a coarse grid (at most 9,000 cells, 36,000 for the preview). Wanted: `PaintCx::image(Image, Rect)` |
| Tables with columns | S4's tables | `widgets/table.rs`: Lintel's rows and columns, a header, separators and a root widget with the `Table` role. Wanted: a table widget with sortable columns and row selection |
| Find in the log view | S8's Find | WP-RMX-11: filter only |

Smaller things found while building the screens, for Lintel's lead: a text field has `on_submit` but no message when it loses focus, so the app commits drafts on Enter and when a screen is left; `TextField::description` is read by assistive technology but not drawn, so the app draws its own hints; a sidebar row has no badge; a dialog whose content is wider than its window widens the whole window layout and pushes its buttons off the edge, so every dialog gives its text a width.

The tree view the plan listed as a gap exists now (`Tree`, `TreeItem` in Lintel's `docs/lists.md`), so S9's "Show changes" can use it; whether it shows sizes in a second column is not checked.

## Not verified

- The app on Wayland, on a real GNOME or KDE session, on Windows, with the GPU backend or with a screen reader. Only an Xvfb run with the CPU renderer was looked at.
- Lintel's widget behaviour beyond what its own `docs/progress.md` claims; this page did not re-run Lintel's tests.
- Budgets: the plan's 500 ms cold start, 200 MB resident and 25 MB binary for the app were not measured.
