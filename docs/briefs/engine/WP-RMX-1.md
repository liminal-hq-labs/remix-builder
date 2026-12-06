# WP-RMX-1 — Recipe keys, schema, explain and lock

The remix recipe for a fork base: every key a remix can set, validated, resolved, explained in words and locked. Lands in this repository's engine (`engine/src/remix_engine/`), not in reactos-liminal. Needs WP-RMX-18 merged. Read `docs/briefs/engine/FORK-DISC.md`, `docs/briefs/engine/INTERFACES.md`, `docs/recipe-keys.md` and `docs/registry-values.md` first; where they disagree with this brief, this brief wins (`docs/briefs/engine/DOC-ERRATA.md` lists why).

## Why

The Rust side edits `remix.toml` against the engine's schema and never resolves a recipe itself (RMX-2). `rl`'s recipe system (`extends` over `rl` recipes, `guest/reg/` settings files, trim profiles) does not exist on the fork base, so the remix recipe is new and smaller: a `remix.toml` that extends the kit's base and sets only keys the fork disc can apply.

## Finish line

1. `recipe.py` loads `remix.toml` with `tomllib`, requires `[recipe] extends = "base:afterglow"`, validates every key against `schema.py`'s table (unknown key, wrong type, value out of range, a `test_only` key on a published target, a key whose `needs` the kit's `features` lack — each refused naming the key and the reason), and resolves defaults. With no kit it resolves against the schema's defaults and reports `needs` as unchecked.
2. `remix-engine schema --json` prints the schema in INTERFACES.md's shape. A committed copy lives at `engine/schema/recipe-schema.json`, and a test fails when it differs from the command's output (the drift gate the Rust side also uses).
3. `remix-engine explain --dir REMIX [--kit KIT] [--json]` prints the resolved recipe and, for every key not at its default, one sentence of what it changes and where (`"where": "i386/remixreg.inf"`, `"i386/unattend.inf [Shell]"`, `"remix.cab"`, `"first logon"`, `"freeldr.ini"`), plus the refused keys. Plain text without `--json`.
4. `remix-engine lock --dir REMIX [--kit KIT]` writes `remix.lock.json` (INTERFACES.md); `--check` exits 1 naming the first drift. Hashes every file the recipe names. Writing goes through `safepaths` (the remix folder must hold `.remix/owned`).
5. The key table below, each with its schema entry, validation, resolution, explain sentence and lock entry.
6. `docs/recipe-keys.md` is rewritten for the fork base (keep its structure; replace the table and the pattern example; mark `rl`-only keys as gone). `docs/registry-values.md` loses "proposed" for the keys this brief adopts and records the value each writes.

## The keys

| Key | Type and default | What it does on the fork base (WP-RMX-3 applies it) | `needs` |
|---|---|---|---|
| `[recipe] extends` | `"base:afterglow"`, required | — | |
| `[base] kind` | enum `afterglow-fork`, required | — | |
| `[base] iso_path`, `iso_sha256`, `kit_path`, `kit_sha256` | path, sha256; `iso_sha256` required | the input disc and kit | |
| `[remix] title`, `author`, `contact`, `version` | strings, `title` required, max 64 | notices | |
| `remix.pattern` | string, set by `remix init` | recorded only | |
| `remix.distribution` | `private`, `public`, `commercial`; `private` | warnings only; `public` and `commercial` need a kit with a fork commit | |
| `remix.target` | `iso`, `v86`; `iso` | `v86` adds `remix-image` | |
| `appearance.scheme` | the ten of INTERFACES.md; `dusk` | `[Shell] CustomDefaultThemeFile` names `<scheme>.theme` in both answer files | `themes-10` |
| `wallpapers.default` | a base wallpaper's name or an extra's `name`; the theme's own | written into a generated `remix.theme` (WP-RMX-3) | `themes-10` |
| `wallpapers.fit` | `fill`, `fit`, `stretch`, `centre`, `tile`; `fill` | `WallpaperStyle` and `TileWallpaper` in `remix.theme` | |
| `[[wallpapers.extra]]` `source`, `name`, `component` | `source` a 24-bit BMP in `wallpapers/` (the Rust side converts, RMX-34); `original` optional | copied to `Web\Wallpaper` (cabinet and live) | |
| `desktop.hide_icons` | bool, `false` | `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced` `HideIcons` 1 (`REG_DWORD`), what `rl`'s `hide-desktop-icons` wrote; unproven on the fork until WP-RMX-9 boots it | |
| `desktop.icon_size` | int 16 to 48, 32 | `HKCU\Control Panel\Desktop\WindowMetrics` `Shell Icon Size` | |
| `desktop.remove_links` | list of link names, `[]` | first logon deletes them from `All Users\Desktop` | |
| `mouse.linear` | bool, `false` | `HKCU\Control Panel\Mouse` `MouseSpeed` `"0"`, `MouseThreshold1` `"0"`, `MouseThreshold2` `"0"` | |
| `typography.ui_face` | `afterglow-ui`; `adwaita-sans` refused until the disc carries it | nothing at default (RMX-46) | `ui-font` |
| `typography.smoothing` | `standard`, `cleartype`, `off`; `standard` | `FontSmoothing`, `FontSmoothingType` (RMX-47) | `typography` |
| `typography.orientation` | `rgb`, `bgr`; `rgb` | `FontSmoothingOrientation` 1, 0 (RMX-48) | `typography` |
| `typography.hinting` | `light`, `full`, `none`; `light` | `AfterglowFontHinting` 1, 2, 0 (RMX-49) | `typography` |
| `typography.stem_darkening` | bool, `true` | `AfterglowStemDarkening` (RMX-49) | `typography` |
| `typography.contrast` | int 1000 to 2200, 1400 | `FontSmoothingGamma` (RMX-50) | `typography` |
| `welcome.tour` | `autostart`, `menu`, `off`; `autostart` | `menu`: `HKLM\Software\Liminal HQ\Afterglow Porchlight` `Autostart` 0; `off` refused (needs trim) (RMX-59) | `porchlight` |
| `[[shortcuts]]` `name`, `target`, `arguments`, `working_dir`, `description`, `icon`, `icon_index`, `place` (`desktop`, `programs`), `folder` | as INTERFACES.md | `.lnk` made at build, copied at the first logon | |
| `[[files]]` `source`, `destination`, `component` | `source` under `files/`; `destination` a Windows path under `C:\` | cabinet when under `C:\ReactOS\`, else first logon | |
| `[[startup]]` `name`, `command` | strings | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` `name` = `command` for every new user | |
| `[registry] files` | list of paths under `reg/`; `[]` | each `.reg` converted to INF `AddReg` lines (RMX-21) | |
| `[[components]]` `id` (required), `name`, `licence`, `copyright`, `licence_files`, `source`, `source_note`, `homepage` | as `docs/licences.md` | inventory and notices | |
| `[sources] include` | list of source ids; `[]` | the licence package (RMX-38) | |
| `boot.media_title`, `boot.setup_name`, `boot.live_name` | strings, RMX-9's rule; the base's | the disc's `freeldr.ini` only; the installed entry stays `ReactOS (Afterglow)` | |
| `iso.volume` | up to 32 of `[A-Za-z0-9 _]`; `Afterglow` | the writer | |
| `[install]` `computer_name`, `owner_name`, `locale`, `time_zone` | `test_only` | the test CD and the `v86` image | |
| `[image]` `size_mib` (4096), `chunk` (8388608), `level` (19), `audio` (`ac97`, `none`; `ac97`), `memory_mb` (256) | only with `remix.target = "v86"` | WP-RMX-15 | |

Refused with `key.unsupported` and a sentence naming why: every `rl` key a pattern might still carry (`iso.setup_theme`, `wallpapers.scenes`, `wallpapers.replace_stock`, `settings.*`, `sounds.*`, `trim.*`, `iso.live_wallpapers`, `iso.exclude_reg`, `regional.formats`, `boot.entry_name`).

**Merging.** `remix.toml` is the only recipe; there is no chain beyond the kit's defaults. Arrays of tables replace the base's (the base has no shortcuts of its own in the recipe; its desktop links are the disc's and change only through `desktop.remove_links`).

## Owns

`engine/src/remix_engine/{recipe.py,schema.py,lockfile.py}`, `engine/src/remix_engine/commands/{schema.py,explain.py,lock.py}`, `engine/schema/recipe-schema.json`, `engine/tests/test_recipe*.py`, `engine/tests/fixtures/remixes/`, `docs/recipe-keys.md`, `docs/registry-values.md`.

## Must not touch

`cli.py` (the commands are already in its table), `inventory.py` and anything of WP-RMX-4a, `crates/`, `apps/`, `patterns/` (WP-RMX-6 and WP-RMX-19), `SPEC.md`, `docs/decisions.md`, `docs/work-packages.md`.

## Budget

- `schema --json` under 200 ms; `explain` and `lock` on a remix with 50 files under 2 s.
- No new dependency. About 1,200 lines.

## Tests

`cd engine && ulimit -v 4000000 && timeout 600 python3 -m pytest -q tests/test_recipe*.py`, ruff clean.

- One test per key: a good value resolves; each bad value is refused naming the key; the default writes nothing to the lock's `keys`.
- Every refused `rl` key gives `key.unsupported` with its sentence.
- `needs`: `welcome.tour = "menu"` with a kit lacking `porchlight` is refused; with it, accepted.
- `test_only`: `[install]` with `remix.target = "iso"` explains as "test boot only" and is accepted; it never reaches the lock's published keys.
- Schema drift: the committed `recipe-schema.json` equals the command's output byte for byte.
- Lock: the same folder locks to the same bytes twice; touching one file changes exactly its entry; `--check` names the drift.

## Interfaces

**Exposes:** `schema --json`, `explain --json`, and `remix.lock.json`, each exactly as INTERFACES.md. `explain --json`:

```json
{
  "schema": 1,
  "resolved": {"appearance": {"scheme": "ember"}, "remix": {"title": "Sunset", "target": "iso"}},
  "changes": [{"key": "appearance.scheme", "value": "ember", "words": "Setup and the live disc start in the Ember palette, dark mode, with its wallpaper", "where": "i386/unattend.inf [Shell]"}],
  "refused": [{"key": "trim.profile", "code": "key.unsupported", "message": "Trimming is not available on the fork disc yet (WP-RMX-14)"}],
  "unchecked_needs": []
}
```

A Python API WP-RMX-2, 3, 9 and 15 import: `recipe.load(dir: Path, kit: Kit | None) -> Resolved`, `Resolved.value(key)`, `Resolved.tables(name)`, `Resolved.changed() -> list[Change]`, `lockfile.check(dir, kit) -> None` (raises `EngineError`), and `schema.registry_targets() -> list[tuple[root, key, name]]`, the registry values the schema's keys write, which WP-RMX-2 reads into `base.json`.

**Consumes:** `kit.json`'s `features` and `base.json` (WP-RMX-2). Until WP-RMX-2 lands, a fixture kit folder in `engine/tests/fixtures/kit-min/` holding only `kit.json` and `base.json` in INTERFACES.md's shapes.

## Estimate

2 builder-days.
