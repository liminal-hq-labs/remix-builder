# Recipe keys and patterns

Every change a remix can make is a recipe key, validated against `remix-engine schema --json` (RMX-2). The committed copy is `engine/schema/recipe-schema.json`, and a test fails when it differs from the command's output. The registry values the Afterglow fork reads are in [registry-values.md](registry-values.md). Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository) and rewritten for the fork base by WP-RMX-1; numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

The remix recipe is `remix.toml` and nothing else. It starts with `[recipe] extends = "base:afterglow"`, which means the defaults in the kit's `base.json`; there is no chain of recipes beyond that. Arrays of tables (`[[shortcuts]]`, `[[files]]`, `[[startup]]`, `[[components]]`, `[[wallpapers.extra]]`) replace the base's, and the base has none of its own in the recipe: its desktop links belong to the disc and change only through `desktop.remove_links`. Code: `engine/src/remix_engine/schema.py` (the table), `recipe.py` (load, validate, resolve) and `lockfile.py`.

## What a user can change

Every row is a recipe key. "Needs" names the kit `features` the key requires when it is set to something other than its default; a kit without the feature refuses the key with `key.unsupported`, and with no kit the need is reported as unchecked. The disc column says where WP-RMX-3 applies it, and the lock column says which block of `remix.lock.json` records it.

| User change | Recipe key | Needs | On the disc | Lock entry |
|---|---|---|---|---|
| The recipe it extends | `[recipe] extends`, always `"base:afterglow"` | | nothing | none |
| Which base | `[base] kind` (`afterglow-fork`), `iso_path`, `iso_sha256` (required), `kit_path`, `kit_sha256` | | the input disc and kit; `iso_sha256` must be the kit's disc, `kit_sha256` the kit's own sum | `base` |
| Remix identity | `[remix]` `title` (required, at most 64), `author`, `contact`, `version`, `pattern` (set by `remix init`, recorded only) | | the licence package and notices | `remix.sha256` |
| Who it is for | `remix.distribution`: `private` (default), `public`, `commercial`; only warnings change | `fork-commit` for `public` and `commercial` | nothing on the disc | `keys` |
| Output target | `remix.target`: `iso` (default) or `v86`, which adds `remix-image` | | the `v86` image beside the disc | `keys` |
| Colour palette | `appearance.scheme`: `dusk` (default), `dusk-light`, `ember`, `ember-light`, `aurora`, `aurora-light`, `graphite`, `graphite-light`, `indigo`, `indigo-light` | `themes-10` | `[Shell] CustomDefaultThemeFile` names `<scheme>.theme` in both answer files | `keys` |
| Default wallpaper | `wallpapers.default`: a base wallpaper's name or an extra's name; the theme's own when unset | `themes-10` | a generated `remix.theme` in the cabinet | `keys` |
| Wallpaper fit | `wallpapers.fit`: `fill` (default), `fit`, `stretch`, `centre`, `tile` | | `WallpaperStyle` and `TileWallpaper` in `remix.theme` | `keys` |
| The user's own wallpapers | `[[wallpapers.extra]]` `source` (a 24-bit BMP in `wallpapers/`; the Rust side converts, RMX-34), `name`, `component`, `original` (the picture it came from) | | copied to `Web\Wallpaper` in the cabinet and the live folder | `wallpapers`: both files' SHA-256 |
| Hide the desktop's icons | `desktop.hide_icons` (`false`) | | `HideDesktopIcons` values for the five stock desktop items (the remix's own shortcuts stay), and the first logon deletes the four stock links (see [registry-values.md](registry-values.md)) | `keys` |
| Whose desktop hides them | `desktop.hide_icons_for`: `current_user` (default) or `all_users`; refused unless `desktop.hide_icons` is true | | the same values under `HKCU` or under `HKLM` | `keys` |
| Desktop icon size | `desktop.icon_size`, 16 to 48 (32) | | `Shell Icon Size` | `keys` |
| Remove stock desktop links | `desktop.remove_links`, a list of link names | | the first logon deletes them from the All Users, the user's and the Default User desktops | `keys` |
| Remove stock Start menu and Quick Launch links | `startmenu.remove_links`, a list of link names (`ReactOS Applications Manager`, `Wine Internet Explorer`; Quick Launch holds `Applications Manager` and `Wine Internet Explorer`) | | the first logon deletes each from the All Users, the user's and the Default User Start menu Programs folders and from the user's and the Default User Quick Launch folders; the live environment is left as it is (RMX-382) | `keys` |
| Linear mouse | `mouse.linear` (`false`) | | `MouseSpeed`, `MouseThreshold1` and `MouseThreshold2` set to `0` | `keys` |
| Typography | `typography.ui_face` (`afterglow-ui`; `adwaita-sans` is refused until the disc carries it), `smoothing` (`standard`, `cleartype`, `off`), `orientation` (`rgb`, `bgr`), `hinting` (`light`, `full`, `none`), `stem_darkening` (`true`), `contrast` (1000 to 2200, 1400) | `ui-font` for the face, `typography` for the rest | the registry values in [registry-values.md](registry-values.md), through `i386/remixreg.inf` | `keys` |
| Welcome tour | `welcome.tour`: `autostart` (default), `menu`, `off` (leaves Porchlight off the installed system: its program, images, Start menu entry and `Run` value; see [trim.md](trim.md)) | `porchlight` | `Autostart` = 0 in the machine key | `keys` |
| Trim | `trim.profile` (`full` default, `compact`), `trim.remove` and `trim.keep` (group ids), `trim.files` (installed paths, expert) | a group's own kit feature, for `remove`; `addons-switch` for `gecko` and `winevdm` on the `iso` target | the group's lines taken out of `i386/reactos.inf`, `i386/registry.inf` and filtered copies of `shortcuts.inf`, `rosapps_shortcuts.inf` and `syssetup.inf` in `remix.cab`; with an add-on group off and `addons-switch` in the kit, also `OfferAddons` = 0 in the machine key (see [trim.md](trim.md), "The add-on rule") | `keys`, and a `trim` block with the data file's hash and the files left off |
| Shortcuts | `[[shortcuts]]` `name`, `target`, `arguments`, `working_dir`, `description`, `icon`, `icon_index`, `place` (`desktop` or `programs`), `folder` | | `.lnk` files made at build and copied at the first logon | `shortcuts`: each row |
| Extra files and bundled apps | `[[files]]` `source` (under `files/`), `destination` (a Windows path under `C:\`; `remix add file` stores it for you from `Folder\NAME`), `component` | | in the cabinet when the destination is under `C:\ReactOS\`, else copied at the first logon (a test boot showed Setup creates an absolute directory such as `\Quill` empty and copies none of its files) | `files`: each source's SHA-256 and size |
| Start programs at logon | `[[startup]]` `name`, `command` | | a `Run` value for every new user | `remix.sha256` |
| Your own registry files | `[registry] files`, a list of `.reg` paths under `reg/` | | each converted to `AddReg` lines (RMX-21) | `reg_files`: each file's SHA-256 |
| Your own registry files, again at the first logon | `[registry] logon_files`, a list of `.reg` paths under `reg/` | | the same `AddReg` lines in `remixreg.inf`, and one `reg add` or `reg delete` for each write or value deletion in `REMIX.CMD`, as an action `registry-NN`; for values Setup writes after the INF (services such as `DHCP`, font registrations). Only `REG_DWORD` and `REG_SZ` values and value deletions: any other type, a `%` or a double quote in a name or value is refused with `key.unsupported` | `reg_files`: each file's SHA-256, after `registry.files`' |
| Components (who made it, under what licence; optional) | `[[components]]` `id` (required), `name`, `licence`, `copyright`, `licence_files` (under `licences/`), `source`, `source_note`, `homepage` | | the licence package and notices | `components`: each licence file's SHA-256 |
| Packaged sources | `[sources] include`, a list of source ids from the kit's catalogue | | `out/licences/source/`, not the disc | `sources`: each id's URL, SHA-256 and size |
| Boot menu names | `boot.media_title`, `boot.setup_name`, `boot.live_name`: start `ReactOS (`, close the bracket, printable ASCII, no double quote, at most 64 characters (RMX-9) | | the disc's `freeldr.ini` only; the installed entry stays `ReactOS (Afterglow)` | `keys` |
| Volume label | `iso.volume`, up to 32 of letters, digits, spaces and underscores (`Afterglow`) | | the disc writer | `keys` |
| Test install | `[install]` `computer_name`, `owner_name`, `locale`, `time_zone` | | **test boot only**: the test install CD and the `v86` image, never the published disc | none; they never reach the lock's `keys`, and a `public` or `commercial` remix cannot set them |
| The `v86` image | `[image]` `size_mib` (4096), `chunk` (8388608), `level` (19), `audio` (`ac97`, `none`), `memory_mb` (256), only with `remix.target = "v86"` | | nothing on the disc; the `v86` image only: size, part size, zstd level, sound card and the memory the image's cold boot uses (RMX-175) | `keys` |

**Gone.** Every `rl` key a pattern might still carry is refused with `key.unsupported` and a sentence that says why: `iso.setup_theme`, `wallpapers.scenes`, `wallpapers.replace_stock`, `settings.*` (with `settings.reg_switches`), `sounds.*`, `trim.extra` (use `trim.files`), `iso.live_wallpapers`, `iso.exclude_reg`, `regional.formats` and `boot.entry_name`. A key that is not in the schema at all is refused with `key.invalid`.

**Resolving.** A key left out resolves to its default (the kit's, for the boot names and the volume label). A key set to its default is accepted and writes nothing, so the lock's `keys` holds only the published scalar keys whose value differs from the default. `remix-engine explain` says what each key that is not at its default changes and where, and lists the refused keys. `remix-engine lock` writes `remix.lock.json` in a remix folder that holds `.remix/owned`; `lock --check` exits 1 naming the first thing that drifted.

Lock: a remix writes `remix.lock.json` beside `remix.toml` ([INTERFACES.md](briefs/engine/INTERFACES.md) has its shape): a `base` block (the disc and kit sums and the fork commit), `remix.sha256` (the canonical JSON of the resolved recipe minus `[base]`), the `keys`, the hashed `files`, `wallpapers`, `reg_files` and `components`, the `shortcuts` rows and the pinned `sources`. `remix-engine lock --check` and `remix check` fail on drift.

The colour schemes are not a type in the Rust code: the schema's `choices` for `appearance.scheme` are the list the app and `remix set` offer, and the fork has ten (Indigo and Indigo light besides the eight above, RMX-65). `remix-model` no longer has a `Scheme` enum (WP-RMX-5).

## Configuration patterns

A pattern is a small TOML file in `patterns/` that is a valid recipe extending the base, plus a `[pattern]` table the tool reads and strips:

```toml
# Dark: the Graphite scheme, desktop icons hidden.
[pattern]
id = "dark"
title = "Dark"
summary = "Graphite colours and no desktop icons"
needs = ["themes-10"]  # kit features the pattern needs; it is disabled without them

[recipe]
extends = "base:afterglow"

[appearance]
scheme = "graphite"

[desktop]
hide_icons = true
```

`remix init` copies the pattern's recipe tables into `remix.toml` and records `remix.pattern = "dark"` (RMX-7), so a remix folder never depends on a pattern file's later edits.

| Pattern | What it sets | Builds on the fork disc today |
|---|---|---|
| `afterglow` | nothing: the published disc as it is (the identity remix, used by the CI byte-identity gate) | yes |
| `minimal` | one wallpaper (`Dusk`), the stock desktop links removed and the `compact` trim; `needs = ["trim-on-disc"]`, which the engine meets on any fork base, so `remix init` makes it (the Rust side treats `trim-on-disc` as an engine capability) | **no** |
| `dark` | the `graphite` scheme and hidden desktop icons | yes |
| `retro` | the `dusk-light` scheme, a tiled wallpaper, 16 px desktop icons and a linear mouse; a planner's guess at a stock look, because the fork has no key for the stock style or the screen size (RMX-24) | yes |
| `kiosk` | the `Graphite` wallpaper, desktop icons hidden, the three stock desktop links (`Afterglow Read Me`, `Command Prompt`, `Install ReactOS`) removed, one program started at logon from `[[startup]]` | yes |
| `quill-style` | an app folder in `files/` (placeholder files and a 32 px icon), two shortcuts with icons, a wallpaper of its own, a program started at logon and the app declared as a component (Apache-2.0 OR MIT), on the `iso` target; the starting point for Quill | yes |
| `quill-tryme` | the Quill try-me image: an app folder, its shortcuts with their icons, a program started at logon, `remix.target = "v86"` (WP-RMX-19) | yes, with the `v86` image |

A pattern may carry a folder of the same name (`patterns/quill-style/`); `remix init` copies it into the new remix folder, so the pattern's `source` paths resolve.

## Quill as a recipe

Quill's try-me page is a remix, and the engine builds it with the keys above:

- On the **ISO target**, a Quill-style remix is an app folder (`[[files]]`), its shortcuts with icons (`[[shortcuts]]`), a program started at logon (`[[startup]]`), a wallpaper of its own (`[[wallpapers.extra]]`) and the app's licence declared as a component (`[[components]]`). It needs no trim and no AC'97 file.
- On the **`v86` target** (WP-RMX-15), the same remix with `remix.target = "v86"` and an `[image]` table installs the disc in QEMU and writes the image parts Quill's page reads. The Quill programs still come from Quill's own build; the remix folder names them, it does not build them.
- The saved v86 state stays Quill's harness (the review's advice, section 3 "Snapshot ownership").
