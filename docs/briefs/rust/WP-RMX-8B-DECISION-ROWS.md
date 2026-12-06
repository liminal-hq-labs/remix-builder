# WP-RMX-8B — wanted edits for `SPEC.md`, `docs/decisions.md` and `docs/progress.md`

Integrated into docs/decisions.md as RMX-144 to RMX-146 (RMX-?a to RMX-?c in order).

The builder of this change may not edit those files. Whoever merges it applies the text below (reserve ids with `scripts/next-id.sh RMX 3 WP-RMX-8B` first, then replace `RMX-?a` to `RMX-?c`), and then deletes this file.

## `SPEC.md`

**"Command line" paragraph** (the one that lists the commands): add after the sentence on `remix build`: `remix preview [--out DIR]` writes the desktop mock at 1× and 2×, each extra wallpaper and each shortcut icon as PNG files, by default into `out-preview/` in the folder, without the engine or the network (RMX-?a). `remix add wallpaper` converts a PNG, JPEG or BMP to the 24-bit 1024 × 768 BMP the disc carries (RMX-?b).

**"Preview" section** (or the row of the crate table for `remix-preview`): the preview is `remix preview`, and `remix-preview` draws it; the mock's colours are the ten Remaster schemes' (RMX-18), labelled "Preview, not a screenshot".

**"What exists"** (line 118 area): every `remix` command now works; none answers "not built yet". `remix build` packages sources through `remix-sources` and never downloads.

## `docs/remix-model.md`

Already updated in this change: "Preview without a full build" (the desktop mock, wallpaper and shortcut icon rows).

## `docs/decisions.md` rows

| RMX-?a | Where `remix preview` writes (WP-RMX-8) | `remix preview [--out DIR]` writes `desktop@1x.png`, `desktop@2x.png`, `wallpaper-<name>.png` and `icon-<name>-32.png` and `-16.png` into `DIR`, default `out-preview/` in the folder, never `out/`. A `DIR` outside the folder must be new or empty, or one `remix preview` made, and gets a `.remix/owned` marker; any other folder with files is `folder.unsafe`. The desktop shows the recipe's scheme (`dusk` when unset), the default wallpaper when it is one of the folder's own `[[wallpapers.extra]]` (a base wallpaper's name has no file here, so the desktop shows its plain colour and the command says so), and the desktop-place shortcuts as icons. `desktop.hide_icons` is not honoured by the mock: `DesktopSpec` has no way to say "no icons" (an empty list shows two stand-ins), so a folder that hides its icons still shows its shortcuts | The command is read-only on the recipe, so it needs no transaction or journal entry; the owned-folder rule (SPEC "Safety") covers a `DIR` elsewhere. OWNER DECISION: show the shortcuts when `desktop.hide_icons` is set; default: yes, because the mock cannot draw an empty desktop; swap: `crates/remix-preview/src/mock.rs` (an explicit empty-icons flag) and the icon list in `crates/remix-cli/src/cmd/preview.rs` |
| RMX-?b | The fit `remix add wallpaper` converts with (amends RMX-72) | The conversion uses the folder's `wallpapers.fit` (`fill` when unset) and the scheme's desktop colour for any bars, so a `fit` or `centre` wallpaper's bars match the preview. `wallpapers.fit` is read from the recipe, with `settings.wallpaper_style` as a fall-back while the schema `remix-model` embeds still names it so (the engine's committed schema says `wallpapers.fit`). The BMP is made once, at add time: changing `wallpapers.fit` or the scheme afterwards does not redo it (remove and add the wallpaper again) | RMX-72 says "fill crop"; a `fit` recipe would otherwise show bars the preview does not draw, and the BMP is already the display size, so the guest's own placement does nothing to it. OWNER DECISION: convert with the folder's fit; default: yes; swap: the `preview::fit_of(recipe)` argument in `crates/remix-cli/src/cmd/add/wallpaper.rs` (pass `Fit::Fill` to follow RMX-72 to the letter) |
| RMX-?c | The build reads packaged sources through `remix-sources` (amends RMX-38) | `remix build` finds the catalogue with `remix_sources::Catalogue`, tests the cache with `Cache::state` and writes `licences/source/` with `write_package_sources`; it still never downloads. A cache file counts as fetched only when `fetchable` is true and the pin is a 64-digit lower-case SHA-256, and the package's manifest has the crate's shape (`<id>-<8 hex>.<ext>`, licence, covers). A kit whose `sources.json` cannot be read lists no sources, so an included id is `sources.unfetched` | One reader of `sources.json` and of the cache, so the build and `remix licences` agree on what is fetched. Swap: `crates/remix-cli/src/build/sources.rs` |

## `docs/progress.md`

WP-RMX-8 phase 2 and the WP-RMX-7 `sources.rs` follow-up are done: `remix preview`, the wallpaper conversion, no commands left in the "not built yet" list (`crates/remix-cli/src/commands.rs` is gone, with the `not_built` helper and the `Anything` argument type), and the build over `remix-sources`. Evidence: `~/Documents/Liminal HQ/Remix builder/WP-RMX-8/phase2/`. Not verified: ReactOS's own drawing of the BMP or the icons; the mock with a real kit and the real engine (the evidence folder was made with the fake engine and the test patterns).
