# UI-FIXES — decision rows to land

The first run of the app on a real GNOME desktop found three problems: a slow window, a bare hamburger button where the app's icon and name belong, and a frame drawn around the whole content area after `F6` or `Tab`. The ids are reserved in `docs/ids/RMX-318-321-builder-uifix.toml`; `docs/decisions.md` is not touched by this change.

## Rows for `docs/decisions.md`

| Id | Decision | Chosen | Why and swap |
|---|---|---|---|
| RMX-318 | A debug build of the app optimises its dependencies | `[profile.dev.package."*"] opt-level = 2` in `apps/remix-app/Cargo.toml`; the app's own crate stays at opt-level 0 | The app draws every frame on the CPU (it builds Lintel without the `gpu` feature), and the raster step took 155 to 220 ms a frame with unoptimised dependencies (1180 by 760, scale 1) and up to 920 ms at scale 2. With them at opt-level 2 it takes 1.5 to 2.5 ms. Swap: the profile table |
| RMX-319 | The app menu button is the app's icon and name | `Menus::app_button_branded` with the window icon's pixels (`art::logo::title_icon`) and "Remix Builder"; the accessible name stays "Application menu"; the window title keeps the folder's name (Lintel UIK-238) | GNOME and Windows apps show their icon and name at the start of the title bar, a hamburger says nothing. Swap: `RemixBuilder::app_button` in `frame.rs` |
| RMX-320 | A region draws no frame; the control shows the focus | `F6` and `Tab` land on controls; the content's scroll view is a stop only when nothing inside takes the focus, and draws no ring; the sidebar rings its highlighted row (Lintel UIK-237) | A frame around the content reads as a web page. OWNER DECISION: whether a page of words, which scrolls by keyboard, should show some cue when focused \| none taken (no frame at all) \| `Widget::focus_fallback` in Lintel's scroll view |
| RMX-321 | `REMIX_FRAME_STATS=1` prints frame statistics | One line a second on standard error: redraws a second, and per redraw view, layout, paint, render and present times; the first line names the renderer (Lintel UIK-239) | A slow window needs numbers before a fix. Swap: `WindowConfig::frame_stats` in `main.rs` |
