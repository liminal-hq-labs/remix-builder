# Lintel

The app is built on Lintel, Liminal HQ's Rust UI toolkit (Lintel's own decisions are `UIK-n`). This page records what Lintel actually is today, how the app depends on it, and where it falls short of the screens. Read on 2026-12-05 from the local clone at `~/source/liminal-hq-labs/lintel`, `main` at `b166a4c`.

## How the app depends on it

- **Local only.** Lintel has no remote and nothing is published (its UIK-2: "local on `main` only, no remote"). The app takes it as a path dependency on a clone beside this repository: `~/source/liminal-hq-labs/lintel` next to `~/source/liminal-hq-labs/remix-builder`, so `apps/remix-app/Cargo.toml` names `../../../lintel/crates/…`.
- **Its own workspace.** `apps/remix-app` is excluded from the root workspace (RMX-1.2), because Cargo loads every member's manifest and CI has no Lintel clone, and because Lintel's `[patch.crates-io] winit` (its UIK-202, a small Wayland patch) applies only at a workspace root; the app's root repeats the patch against `lintel/third_party/winit`.
- **Both renderers (RMX-322).** The app keeps `lintel-shell`'s default `gpu` feature, so the binary carries wgpu and vello as well as the CPU rasteriser. The renderer is chosen at run time; see "Renderers" below.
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
| **Pictures, gradients, a window icon and focus regions** (landed in Lintel: `PaintCx::image`, `fill_linear_gradient`, `WindowConfig::icon`, `Element::region`) | The desktop previews, the pattern cards' pictures, the test-boot pictures, the logo's sky, the window's own icon and `F6` | Adopted (ADOPT-DECISION-ROWS). `widgets/image.rs` keeps each picture as a Lintel `Image` built once and draws it with `cx.image_with(.., Smooth)`; `art/logo.rs` fills the tile with one linear gradient; `main.rs` passes the logo as the window icon (`art/logo.rs::window_icon`, from `assets/window-icon.rgba`, made by `scripts/make-window-icon.sh`) and the application id `hq.liminal.RemixBuilder`; `frame.rs` marks the sidebar, content and status bar as regions. Still missing: a picture slot on `DialogSpec` (the About window is a custom dialog), a public parser for the SVG master (the icon is rendered by a script, not at run time), and stroke caps and joins (the arc's round ends are two discs) |
| Tables with columns | S4's tables | `widgets/table.rs`: Lintel's rows and columns, a header, separators and a root widget with the `Table` role. Wanted: a table widget with sortable columns and row selection |
| Find in the log view | S8's Find | WP-RMX-11: filter only |

The tree view the plan listed as a gap exists now (`Tree`, `TreeItem` in Lintel's `docs/lists.md`), so S9's "Show changes" can use it; whether it shows sizes in a second column is not checked.

## Fixes wanted from Lintel

Nothing in Lintel was patched from here; each item has a workaround in the app, named with its decision.

1. ~~`PaintCx::image(Image, Rect)`, a gradient fill, a window icon on `WindowConfig`~~ — landed in Lintel and adopted (RMX-ADOPTa to RMX-ADOPTd). Still wanted: a picture slot on `DialogSpec` (the About window is a custom dialog, RMX-276), a public SVG-master parser so the window icon and the logo need no script and no hand-drawn paths, and stroke caps and joins (the arc's round ends are two small discs).
2. **An app hook in `lintel-i18n`** and an exported `TextMeasure` adapter, so the app's catalogue and `text.rs` copies can go (RMX-60, RMX-204).
3. ~~A focus request that names a region from `update`~~ — landed (`Command::focus_region`, with `F6` and `Shift+F6` in the toolkit) and adopted for `F6` (RMX-ADOPTe). Still open: `Ctrl+L` goes to S8 and `Ctrl+F` opens the filter there, which needs the log and the filter field to be regions or widgets a command can name (RMX-223).
4. **Find in the log view**; the app has the filter only (RMX-37, RMX-216).
5. **A table widget** with columns, sorting, keyboard row selection and a per-row action whose accessible name includes the row (S4's "Remove" on every row, S7's "Declare…") (RMX-205).
6. **A `Button` with an accessible name apart from its visible label**, so S7's "Declare… {path}" can show a short label at 200% (RMX-230).
7. **A child window that can be sent messages from the main window**, so D6 can show its own progress (RMX-218), and one that resizes when the text scale changes while it is open.
8. **Text fields:** a message when a field loses focus (the app commits drafts on Enter and when a screen is left, RMX-206) and a drawn `description` (it is read by assistive technology only).
9. **Sidebar:** a badge, and a row that grows with or wraps its text instead of a fixed 40 px row, so a long label at 200% does not overlap its neighbour (RMX-226).
10. **Dialogs and messages:** a dialog whose content is wider than its window should clip or wrap, not widen its layout and push its buttons off the edge (a 640 px `Label` in a 560 px `Dialog`); `MessageDialog` should wrap its message and note, which today run past the window and, under right to left, start left of it (the app widens the window, RMX-226).
11. **A scroll view that scrolls sideways** when its content is wider than the window, so a wide table is reachable at 200% in a small window.
12. **Menu items' accessibility nodes should carry their shortcut** (AccessKit `keyboard_shortcut`); the key is drawn but not in the tree, so a screen reader does not say "Ctrl+B".

## Renderers

`REMIX_RENDERER=auto|cpu|gpu` picks the renderer for one run (default `auto`); it outranks Lintel's own `LINTEL_RENDERER`. `auto` uses the GPU when a hardware adapter works and can present to the window, and the CPU otherwise (no adapter, a software adapter such as lavapipe, or a window the adapter cannot present to, as on Xvfb). `gpu` insists on the GPU, software adapters included, and still falls back to the CPU, saying why, if it cannot present. `cpu` never touches the GPU. `REMIX_FRAME_STATS=1` prints the renderer in use and the reason on its first line (`frame-stats: renderer: CPU (… cannot present to this window, so the CPU backend)`). Dialog windows draw on the CPU either way, and the golden and screenshot tests are CPU.

The switch works the same in a debug and a release build. When to use which:

| Build | Renderer | Use it for |
|---|---|---|
| Release | GPU (auto) | What people run. Smooth at large windows and 2x scale. |
| Release | CPU | A machine with no usable GPU or a flaky driver; the same pixels as the goldens. |
| Debug | CPU | Developing the app: the app's own crate is at opt-level 0 for the debugger, every dependency (Lintel's crates, the rasteriser, the text shaper) at opt-level 2 (`[profile.dev.package."*"]`), so a frame takes a few milliseconds. The default for work under Xvfb. |
| Debug | GPU | Checking the GPU path while developing; shader and driver work, not app logic. |

Measured on Xvfb, `REMIX_RENDERER=cpu`, `REMIX_FRAME_STATS=1`: the debug build's render step takes 0.8 to 2.6 ms a frame and its slowest redraw is 8.1 ms (the first); the release build's is 0.7 to 2.4 ms and 7.4 ms. Xvfb has no DRI3, so the GPU cannot present there and `auto` falls back to the CPU; the GPU drawing itself was not seen.

## Not verified

- The app on Wayland, on a real GNOME or KDE session, on Windows, with the GPU backend actually drawing (Xvfb cannot present a GPU frame) or with a screen reader. Only Xvfb runs, on the CPU renderer, were looked at.
- Lintel's widget behaviour beyond what its own `docs/progress.md` claims; this page did not re-run Lintel's tests.
- Budgets: measured on Xvfb with the CPU renderer only (first frame under 100 ms, 37 MB resident, a 16.6 MB binary); not on a desktop session.
