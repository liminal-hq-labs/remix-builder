# WP-RMX-8 — Preview and wallpaper conversion

**Builder:** one Sonnet. **Estimate:** 2 builder-days (1.75 for the crate, a quarter for the CLI wiring). **Branch:** `feat/wp-rmx-8-preview`. **Runs beside:** WP-RMX-5 and WP-RMX-4b (phase 1); WP-RMX-7 and WP-RMX-17 (phase 2). Read [README.md](README.md) first; its rules and "Crate APIs → `remix-preview`" are binding.

## Finish line

**Phase 1 (the crate, from now):**

- `remix-preview` converts a PNG, JPEG or BMP into the 24-bit bottom-up BMP the build puts on the disc, at a given size, with the five fits (RMX-34). `remix add wallpaper` calls it at 1024 × 768 with `Fill` and stores the BMP in the folder (RMX-72); the engine never converts. The fits: `Fill` (scale to cover, crop the centre — the default and the rule the Remaster's own wallpapers use: the centre 4:3 crop, scaled to 1024 × 768), `Fit` (scale inside, bars in the scheme's desktop colour), `Stretch`, `Centre` (own size, centred, cropped if larger), `Tile` (from the top left).
- It renders the desktop mock at 1024 × 768 and at 2× (2048 × 1536): the wallpaper as the guest will place it, a taskbar, a Start button, one window frame with a title bar and a button, desktop icons with labels, all in the chosen scheme's colours, and the label "Preview, not a screenshot" (`LABEL`, RMX-18) in a corner on a contrasting plate.
- It reads `.ico` files and returns the 32 and 16 px frames (PNG-compressed and BMP frames both), choosing the best colour depth.
- It encodes PNG deterministically (fixed compression, no time chunks), so goldens compare bytes.
- The scheme colours for all ten Remaster schemes (Dusk, Ember, Aurora, Graphite, Indigo, each dark and light) are a generated table `src/schemes.rs` with its provenance in a comment: extract the colours from the fork's style at `/mnt/games/afterglow-for-reactos/media/themes/Afterglow/afterglow.msstyles` (its colour-scheme text resources; `7z x` into `/mnt/games/scratch/remix-builder/wp-rmx-8/` reads PE resources) at the fork's commit, with `~/source/liminal-hq/afterglow-themes/scripts/palette.mjs` as the cross-check. The generator script goes in `crates/remix-preview/scripts/` with an SPDX header; the table is committed. If the style's text cannot be read, take the palette file's values and record that as an owner decision.
- The mock's label text needs a font: bundle one OFL-1.1 face under 200 KB in `crates/remix-preview/assets/` with its licence file beside it (Selawik is the Remaster's UI face if its files are in the fork; otherwise any OFL face) and say which in the crate docs.

**Phase 2 (after WP-RMX-5 merges, rebase first):**

- `crates/remix-cli/src/cmd/add/wallpaper.rs`'s conversion call (WP-RMX-5 leaves it accepting BMP only), then `crates/remix-cli/src/cmd/preview.rs` and its row in `src/cmd/mod.rs`: `remix preview [--out DIR]` reads the folder through `remix-model`, writes `desktop@1x.png`, `desktop@2x.png`, `wallpaper-<name>.png` for each `[[wallpapers.extra]]` (its `source` BMP shown as PNG), and `icon-<name>-32.png`, `icon-<name>-16.png` for each shortcut icon, into `DIR` (default `out-preview/` inside the folder — not `out/`, which only `remix build` writes). `--json` prints the `result` in README.
- `SPEC.md` and `docs/remix-model.md` "Preview without a full build" updated; a decision row for the font and the ten schemes.

## Owns

`crates/remix-preview/**`; in phase 2, `crates/remix-cli/src/cmd/preview.rs`, its one dispatch row, the conversion call in `crates/remix-cli/src/cmd/add/wallpaper.rs`, and `crates/remix-cli/tests/preview.rs`.

## Must not touch

Other crates, `Cargo.lock` beyond what adding this crate's own dependencies changes, `apps/`, `engine/`.

## Interfaces

As README "Crate APIs → `remix-preview`", plus:

```rust
pub enum Fit { Fill, Fit, Stretch, Centre, Tile }
pub struct DesktopSpec { pub scheme: String, pub size: (u32, u32), pub wallpaper: Option<Vec<u8>> /* source image bytes */, pub fit: Fit, pub icons: Vec<DesktopIcon> }
pub struct DesktopIcon { pub label: String, pub ico: Option<Vec<u8>> }
pub struct IconFrame { pub size: u32, pub rgba: RgbaImage }
pub struct SchemeColours { pub desktop: [u8; 3], pub window: [u8; 3], pub window_text: [u8; 3], pub active_title: [u8; 3], pub active_title_text: [u8; 3], pub button_face: [u8; 3], pub button_text: [u8; 3], pub highlight: [u8; 3], pub highlight_text: [u8; 3], pub taskbar: [u8; 3] }
```

The crate has no dependency on `remix-model` (the CLI maps `wallpapers.fit` to `Fit` for the mock). Dependencies: `image` with only the `png`, `jpeg`, `bmp` and `ico` features; `tiny-skia` for shapes; `ab_glyph` or `fontdue` for the label. Nothing that pulls a GPU or a toolkit.

## Tests

- Goldens for the mock at 1× and 2× for two schemes (one dark, one light), with and without a wallpaper, under `crates/remix-preview/tests/golden/`, updated with `RMX_UPDATE_GOLDEN=1`.
- Fill-crop parity: for fixed source sizes (4000 × 3000, 1920 × 1080, 800 × 1200, 1024 × 768) the crop rectangle equals the rule written out in the test (the centre crop to the target aspect, then scale), and a 1024 × 768 source converts with no resampling at all (bytes equal to a direct BMP write).
- BMP format: header fields, 24 bits, bottom-up rows, rows padded to 4 bytes; decodes back with `image`.
- Every fit on a small synthetic image, checked pixel by pixel at the corners and centre.
- `.ico`: a fixture with 16, 32 and 48 px frames (BMP and PNG kinds) returns the 32 and 16 frames; a truncated file is `image.unreadable`, never a panic.
- Phase 2: `remix preview --json` on a folder made by `remix init` writes the files named in the result.

## Budgets

A 4000 × 3000 JPEG converts to a 1024 × 768 BMP in under 2 s and under 300 MB peak (a release-mode test behind `#[ignore]` that the builder runs with `/usr/bin/time -v` and reports; generate the JPEG in the test, do not commit it). Use a box or triangle filter for the downscale, not Lanczos, unless it fits the budget.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-8/`: the mock for each of the ten schemes at 1×, one at 2×, a converted wallpaper beside its source, the timing and peak-memory line. Not verified: how ReactOS itself draws the BMP or the icons.
