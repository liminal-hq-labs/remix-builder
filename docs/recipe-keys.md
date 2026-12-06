# Recipe keys and patterns

Every change a remix can make is a recipe key, validated against `rl schema --json` (RMX-2). The registry values the Afterglow fork reads are proposals in [registry-values.md](registry-values.md). Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

## What a user can change

Every row is a recipe key. "Exists" means `recipe.py`'s `SCHEMA` has it today; "new" means it must be added, with the lock entry named. The disc column says how the delta applies it.

| User change | Recipe key | Status | On the disc | Lock entry |
|---|---|---|---|---|
| Which published disc | `[base]` `release`, `url` or `iso_path`, `iso_sha256`, `kit_sha256` | new | the input | `base`: all four keys |
| Remix identity | `[remix]` `title`, `author`, `contact`, `version`, `pattern`, `distribution` (`private`, `public` or `commercial`; it only shapes warnings, 3.4) | new | `NOTICE.txt`, `CHANGES.txt`, the package's `SOURCE.txt` | `remix`: the table's canonical JSON SHA-256 |
| Colour scheme (palette) | `appearance.scheme`: `dusk` (default), `dusk-light`, `ember`, `ember-light`, `aurora`, `aurora-light`, `graphite`, `graphite-light` | new | Afterglow's `desktop/schemes/<scheme>.reg` added to the settings files after `apply_reg` (first logon and live registry). The eight are the schemes the pinned style holds (Afterglow `desktop/README.md`, `desktop/schemes/` at `fd023f4f`) | `appearance.scheme` and the `.reg` file's SHA-256 inside the pinned Afterglow tar |
| Visual style on or off | `iso.setup_theme` (`afterglow` or `stock`) | exists | `[Shell]` of `unattend.inf` (RL-85.3) | `iso` (exists) |
| Wallpaper list | `wallpapers.scenes` (`"all"`, a list, `[]`), `wallpapers.replace_stock` | exists | the BMPs in the cabinet (`ReactOS\Web\Wallpaper`) and the live folder | `wallpapers.scenes` (exists) |
| The user's own wallpapers | `[[wallpapers.extra]]` `source`, `name` (the list name), `component` | new | a 24-bit BMP at the display size, made by the Rust front end (fill crop, as RL-58), in the cabinet and live folder | `wallpapers.extra`: the source's and the rendered BMP's SHA-256 |
| Default wallpaper and its fit | `settings.wallpaper`, `settings.wallpaper_style` | exists | the `display` settings file | via `settings` (lock v2, WP-RL-TRUST-2) |
| Desktop icon size, display size | `settings.icon_size`, `settings.display_width`, `settings.display_height` | exists | the `display` settings file | via `settings` |
| Small switches (hide desktop icons, linear mouse, Canadian formats, pointer defaults, quiet) | `[settings.reg_switches]` a table of named settings file to `true` or `false` | new | resolved onto `settings.reg_files`: the inherited list, minus the names switched off, plus the names switched on in the order `guest/reg/` defines | the resolved list and each named file's SHA-256 |
| Regional formats | `regional.formats`: `canada` or `none` | new (sugar over `regional-canada`, so the app does not have to repeat the base's whole `reg_files` list, which a child list replaces) | the first logon runs it only for locales 0409 and 1009, as today | the resolved list |
| Shortcuts | `[[shortcuts]]` (all keys exist: `name`, `target`, `arguments`, `working_dir`, `description`, `icon`, `icon_index`, `show`) and `settings.remove_desktop_shortcuts` | exists | `LNKnn.LNK` in the cabinet, copied at the first logon (RL-81.6); live desktop links (RL-84.7) | new in lock v2: each shortcut's canonical JSON |
| Shortcut icons | `shortcuts[].icon` pointing at an `.ico` the remix adds | exists | the `.ico` in the cabinet | the file's SHA-256 (exists for `[[files]]`) |
| Extra files and bundled apps | `[[files]]` `source`, `destination` (exist) plus `component` (new, optional) | partly new | in the cabinet; a folder outside the system folder goes through the first logon (RL-85.9) | `files` (exists) plus `component` |
| Components (who made it, under what licence; optional) | `[[components]]` `id` (required), `name`, `licence` (SPDX expression or free text), `copyright`, `licence_files`, `source` (URL, or `included`), `source_note`, `homepage` | new | listed in `NOTICE.txt`; texts in `LICENSES/` | `components`: each licence file's SHA-256 |
| Apps built from source | `[builds.NAME]` (exists), plus a `component` key (new) | partly new | outputs written by `[[files]]` `built:NAME/FILE` | `builds` (exists) |
| Sound scheme and samples | `sounds.scheme`, `sounds.samples` | exists | files in the cabinet and the generated settings file | `sounds` (exists) |
| Start programs at logon | `.reg` paths in `settings.reg_files` (exists, as `quill-run.reg` does) and, for the app's form, `[[startup]]` `name`, `command` (new) which `rl` turns into a generated `remix-run.reg` | partly new | a settings file applied at the first logon | the generated file's SHA-256 |
| System trim | `trim.profile`, `trim.extra` | exists | **not on the ISO yet**: `rl iso` refuses a trim (RL-85.2). Planned mechanism: `reactos.inf` `[SourceFiles]` removals (`isotree.remove_source_files`, already used for the stock wallpapers) plus the shortcut removals. The app shows the choice, disabled, with the reason | `trim_lists` (exists) |
| Boot menu names | `boot.entry_name` (default `ReactOS (Afterglow)`, from `patch_boot.ENTRY_NAME`), `boot.media_title` (default `ReactOS (Afterglow) Boot Media`) | new | the disc's `freeldr.ini` (`MENU_EDITS`) and the installed menu `FLA1.INI` regenerated by `patch_boot.afterglow_menu` with the new name; its pinned result SHA-256 becomes a computed and recorded one | `boot`: both strings and the resulting `FLA1.INI` SHA-256 |
| Volume label | `iso.volume` (up to 32 letters, digits, spaces and underscores) | exists | `write_iso` | `iso` (exists) |
| Live environment wallpapers | `iso.live_wallpapers` | exists | the live folder | `iso` (exists) |
| Settings left out of the disc | `iso.exclude_reg` | exists | first logon and live registry | `iso` (exists) |
| Packaged sources | `[sources] include` (source ids from the kit's catalogue, 3.5) | new | `out/licences/source/`, not the disc; `SOURCE.txt` and `NOTICE.txt` say what is included | each included id's URL, SHA-256 and size |
| Output target | `remix.target`: `iso` (default) or `v86` (later, the QAGRR path) | new | `iso` is this plan; `v86` runs the full `rl install`, `rl image`, `rl parts` path | `remix.target` |

The colour schemes are not a type in the Rust code: the schema's `choices` for `appearance.scheme` are the list the app and `remix set` offer, and the fork has ten (Indigo and Indigo light besides the eight above, RMX-65). `remix-model` no longer has a `Scheme` enum (WP-RMX-5).

Lock: a remix writes `remix.lock.json` beside `remix.toml`. It is `rl lock`'s document (with the lock v2 work in WP-RL-TRUST-2 when that lands) plus a `base` block (ISO and kit sums), a `remix` block and the `components` block. `rl verify` and `remix check` fail on drift, as for any recipe.

## Configuration patterns

A pattern is a small TOML file in `patterns/` that is a valid recipe extending the base, plus a `[pattern]` table the tool reads and strips:

```toml
# Dark: the Graphite scheme, the dark scenes only, desktop icons hidden.
[pattern]
id = "dark"
title = "Dark"
summary = "Graphite colours and the dark wallpapers only"
needs = []            # features the pattern needs; "trim-on-disc" disables it until RL-85.2 lifts

[recipe]
extends = "base:afterglow"

[appearance]
scheme = "graphite"

[wallpapers]
scenes = ["graphite-dark-smooth", "dusk-dark-smooth", "ember-dark-smooth", "aurora-dark-smooth", "indigo-dark-smooth"]

[settings]
wallpaper = "C:\\ReactOS\\Web\\Wallpaper\\Graphite.bmp"

[settings.reg_switches]
hide-desktop-icons = true
```

`remix init` copies the pattern's recipe tables into `remix.toml` and records `remix.pattern = "dark"` (RMX-7), so a remix folder never depends on a pattern file's later edits.

| Pattern | What it sets | Builds on the ISO target today |
|---|---|---|
| `afterglow` | nothing: the published disc as it is (the identity remix, used by the CI byte-identity gate) | yes |
| `minimal` | `trim.profile = "base"`, one wallpaper, no samples | **no**: needs a trim on the disc (RL-85.2) |
| `dark` | Graphite scheme, dark scenes, hidden desktop icons | yes |
| `retro` | `setup_theme = "stock"` with the Afterglow wallpapers kept, 800 × 600, 16 px desktop icons… | yes (only settings files and wallpapers change); the exact list is an owner call (RMX-24) |
| `kiosk` | one wallpaper, desktop icons hidden, stock desktop links removed, one app started at logon from `[[startup]]` | yes without trim; the trimmed version waits for RL-85.2 |
| `quill-style` | Quill-like: an app folder, its shortcuts with their icons, a wallpaper of its own, a program started at logon, the `Sound test` link repeated (a child `[[shortcuts]]` list replaces the base's) | yes, with placeholder files the user replaces; it is a template, not QAGRR |

## Quill as a recipe

QAGRR is already a recipe, so the builder expresses it with what it has plus one target:

- On the **ISO target** today, QAGRR as written does not fit: it extends the compact recipe (a trim, refused on the disc by RL-85.2), adds `trim-extra.txt`, and needs `ac97-preinstall`, which the disc leaves out by default (`iso.exclude_reg`, RL-81.3). The `quill-style` pattern is the ISO-shaped cousin: the same kinds of changes (an app folder, shortcuts with icons, a wallpaper, a Run entry, the sixth saver as a declared component) without the trim and the AC'97 file.
- On the **`v86` target** (WP-RMX-15), a remix runs `rl install`, `rl image`, `rl parts` and `rl manifest`, exactly as `build-with-rl.sh` does, and QAGRR becomes a remix folder: `qagrr.toml` as `remix.toml` with `remix.target = "v86"`, `[[components]]` for Quill (Apache-2.0 OR MIT), the host-link helpers and Ghostwriter, and the payload files that `build-with-rl.sh` stages today. The Quill programs still come from Quill's own build (`--build-quill`); the remix folder names them, it does not build them, unless `[builds.quill]` with a remote `script` is adopted (RMX-24).
- The saved v86 state stays Quill's harness (the review's advice, section 3 "Snapshot ownership").
