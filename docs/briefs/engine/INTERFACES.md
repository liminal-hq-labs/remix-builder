# Engine interfaces

The contracts between the engine (`remix-engine`, Python, `engine/`), the Rust `remix` command line, the app, and Quill. Each brief that exposes one of these copies it in full; this page is the canonical copy, and a change goes here and in a decision row before either side ships it. All JSON the engine writes is **canonical**: UTF-8 (ASCII only where noted), keys sorted, two-space indent, one trailing newline, no timestamps unless a field says so. Paths inside JSON use `/`, relative to the named root, never absolute unless the field ends in `_path`.

## Command line

```text
remix-engine [--work DIR] [--memory-max BYTES] COMMAND [ARGS...]
remix-engine --version                                             # remix-engine 0.1.0 (COMMIT)

remix-engine probe ISO [--json]                                    # what disc this is (WP-RMX-18)
remix-engine schema --json                                         # the recipe schema (WP-RMX-1)
remix-engine explain --dir REMIX [--kit KIT] [--json]              # the resolved recipe and what it changes (WP-RMX-1)
remix-engine lock --dir REMIX [--kit KIT] [--check]                # write or check remix.lock.json (WP-RMX-1)
remix-engine inventory --kit KIT [--dir REMIX] --out FILE          # inventory.json (WP-RMX-4a)
remix-engine kit --iso ISO [--fork DIR --fork-commit SHA] --out KIT.tar   # the base kit (WP-RMX-2)
remix-engine remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd] [--events FD]   # the remix disc (WP-RMX-3)
remix-engine remix-verify --dir REMIX --kit KIT --build STAGE --out DIR [--events FD]   # the test boot (WP-RMX-9)
remix-engine remix-image --dir REMIX --kit KIT --build STAGE --out DIR [--extra K=V]... [--events FD]   # the v86 image (WP-RMX-15)
remix-engine doctor [--json]                                       # tools, versions, KVM, disk (WP-RMX-18)
```

- **Runs as** `python3 -P -m remix_engine` with `PYTHONPATH` set to the engine root: `engine/src` in a checkout, or the zipapp `remix-engine.pyz` itself (WP-RMX-20), so one form serves both. The caller also sets `PYTHONNOUSERSITE=1`, `PYTHONDONTWRITEBYTECODE=1` and `PYTHONUTF8=1`. Not `-I`: isolated mode ignores `PYTHONPATH` and the current folder, so `-I -m remix_engine` cannot find the package. Standard library only; Python 3.12 or later.
- **Finding it** (WP-RMX-20 documents it, WP-RMX-5 implements it in `remix`), first match wins: `$REMIX_ENGINE` (a path to a `.pyz` or to a folder holding `remix_engine/`; tests point it at a fake), `remix-engine.pyz` beside the `remix` binary, `../share/remix-builder/remix-engine.pyz` relative to it, `engine/src` found by walking up from the binary in a checkout. None found is `engine.missing`, naming the paths tried. `remix` checks what it found once per process with `--version` (the first word must be `remix-engine`).
- **Exit codes:** 0 success, 1 the command failed (an `error` event or a one-line message on standard error), 2 a usage error, 130 after SIGINT or SIGTERM (QEMU stopped by confirmed identity, `done` `cancelled` the last event). A command whose package has not landed exits 1 with `remix-engine NAME: not built yet (WP-RMX-n)`.
- **Standard output** carries only results (`--json` documents); logs go to standard error as `[tag HH:MM:SS] text`; events go only to `--events FD`. `--events -` means standard output: the event lines are then the only thing written there, which is how `remix` reads them (it cannot hand a child a second descriptor without `unsafe`). A command given both `--json` and `--events -` is a usage error.
- **Memory cap:** `--memory-max BYTES` sets the engine's soft `RLIMIT_AS` on itself and its tool children (RMX-33); QEMU is started with the soft limit lifted, because its guest memory is bounded by `-m`. `remix` passes it always and also wraps the engine in a `systemd-run --user --scope` when a user manager answers.
- **Network:** the engine never opens a socket. Downloads (packaged sources) are `remix`'s, behind its consent and `--offline`.
- **Work folder:** `--work`, else `$REMIX_WORK`, else `~/.cache/remix-builder`. Refused when inside a git checkout or a remix folder. Subfolders: `dl/`, `kits/` (a kit `remix` makes is kept as `kits/<iso sha256>.tar`), `extract/<iso sha256>/`, `stage/`, `vm/`, `images/`, `locks/`, `sources/<sha256>` (written by `remix`, WP-RMX-17).

## Events (`--events FD`)

Unchanged from `docs/events.md` version 1: JSON lines, `"v": 1`, kinds `stage`, `progress`, `log`, `warning`, `error`, `artefact`, `done`. `source` in a `log` event is `engine` (was `rl`), `remix` or `qemu`.

```json
{"v":1,"kind":"stage","id":"cabinet","n":4,"of":7,"title":"Write the remix cabinet"}
{"v":1,"kind":"progress","id":"extract","done":1048576,"total":432013312,"unit":"bytes"}
{"v":1,"kind":"log","level":"info","text":"…","source":"engine"}
{"v":1,"kind":"warning","code":"WARN-UNDECLARED","text":"…","subject":"files/Quill/QUILL32.EXE"}
{"v":1,"kind":"error","code":"guard.mismatch","message":"…","detail":"…","subject":"i386/txtsetup.sif"}
{"v":1,"kind":"artefact","kind_of":"iso","path":"afterglow-remix.iso","sha256":"…"}
{"v":1,"kind":"done","outcome":"built","receipt":null}
```

`artefact` carries its file kind in `kind_of` (`iso`, `payload`, `package`, `log`, `screenshot`, `parts`, `image`), because `kind` is the event kind; `docs/events.md`'s table names that field `kind` twice and is corrected by this page. `remix` relays the engine's lines unchanged and adds, on its own output only: `kind_of` `receipt` for `out/receipt.json`; extra fields on its own `error` objects (`command` and `package` on `not-built`, `args` holding a catalogue entry's placeholders), which readers ignore when they do not know them; and a `result` kind (`{"v":1,"kind":"result","command":…,"data":…}`) that ends a one-shot `remix --json` command. The engine writes none of these.

**Stage ids, in order.** `remix-iso`: `folder`, `base`, `extract`, `cabinet`, `live`, `iso`, `licences` (`of` 7). `remix-verify`: `boot_install`, `boot_logon` (numbered 8 and 9 of 9 when `remix build --test-boot` relays both runs). `remix-image`: `image_install`, `image_logon`, `image_normal`, `image_parts` (`of` 4). The `cabinet` stage now covers `remix.cab`, `remix.inf`, `remixreg.inf` and the `txtsetup.sif` and `unattend.inf` edits.

**Error codes the engine adds** to `docs/events.md`'s table: `base.kind` (the disc is not a fork disc, or the kit names another kind), `kit.mismatch` (the kit's own sums fail, or it names another disc), `key.unsupported` (a key the base kind cannot apply), `engine.missing` (the Rust side cannot find the engine), `image.failed` (the `v86` image could not be made). Kept: `base.mismatch`, `base.missing`, `guard.mismatch`, `tool.missing`, `tool.version`, `boot.timeout`, `logon.failed`, `kvm.absent`, `file.missing`, `build.locked`, `folder.unsafe`, `memory.cap`, `not-built`.

## `probe --json`

```json
{
  "schema": 1,
  "iso": {"sha256": "832958e5…", "size": 432013312, "volume": "Afterglow", "publisher": "Liminal HQ Labs (unofficial ReactOS remaster)", "created": "2026120500453670"},
  "kind": "afterglow-fork",
  "boot": {"platform": "x86", "image": "loader/isoboot.bin", "load_size": 4, "emulation": "none", "hybrid_mbr": true},
  "setup": {"cabinets": ["reactos.cab"], "hive_infs": ["caroots.inf", "registry.inf"], "unattended": false},
  "features": ["optional-droid", "optional-gecko", "optional-winevdm", "savers", "themes-10", "typography", "ui-font"],
  "files": 1320
}
```

`kind` is `afterglow-fork`, `rl-disc` (refused everywhere else with `base.kind`) or `unknown`. `features` is detected, sorted: `themes-10` (the ten `.theme` files), `ui-font` (`aglui.ttf`), `typography` (same test as `ui-font` today), `savers`, `porchlight` (`AGPORCH.EXE` in `reactos.inf`), `afterfetch` (`afterfetch.exe`), `optional-gecko`, `optional-winevdm`, `optional-droid`.

## `schema --json`

```json
{
  "schema": 1,
  "engine": {"name": "remix-engine", "version": "0.1.0"},
  "base_kinds": ["afterglow-fork"],
  "keys": [
    {"key": "appearance.scheme", "kind": "value", "type": "enum", "choices": ["dusk", "dusk-light", "ember", "ember-light", "aurora", "aurora-light", "graphite", "graphite-light", "indigo", "indigo-light"], "default": "dusk", "bases": ["afterglow-fork"], "needs": [], "test_only": false, "lock": "keys", "summary": "Colour palette and mode"},
    {"key": "typography.contrast", "kind": "value", "type": "int", "min": 1000, "max": 2200, "default": 1400, "bases": ["afterglow-fork"], "needs": ["typography"], "test_only": false, "lock": "keys", "summary": "Contrast of light-on-dark ClearType text"},
    {"key": "shortcuts", "kind": "array-table", "merge": "replace", "identity": "name", "fields": [
      {"key": "name", "type": "string", "required": true, "max": 64},
      {"key": "target", "type": "string", "required": true},
      {"key": "arguments", "type": "string", "required": false, "default": ""},
      {"key": "place", "type": "enum", "choices": ["desktop", "programs"], "required": false, "default": "desktop"}
    ], "bases": ["afterglow-fork"], "needs": [], "test_only": false, "lock": "shortcuts", "summary": "Shortcuts made at the first logon"}
  ]
}
```

`type` is one of `string` (`max`, optional `pattern`, a regular expression the whole value must match), `bool`, `int` (`min`, `max`), `enum` (`choices`), `path` (relative to the remix folder, must exist), `list` (`of`: an element type), `sha256`. `needs` names `features` from the kit; a key whose need is missing, or whose `bases` lack the folder's base kind, is refused with `key.unsupported`. `test_only` keys (`[install]`) apply to the test install CD and the `v86` image only. An `array-table` key also names its `identity`, the field that names one entry (`name` for `shortcuts`, `startup` and `wallpapers.extra`, `destination` for `files`, `id` for `components`), which `remix remove` uses. The order of `keys` is the canonical table order `remix` writes `remix.toml` in. The full key list is WP-RMX-1's; the committed copy is `engine/schema/recipe-schema.json`, which `remix-model` embeds (RMX-71).

The document also carries a top-level `trim` object for the app (WP-RMX-14a): `profiles` (`id`, `title`, `summary`, `groups`; `full` first, with no groups) and `groups` (the user groups: `id`, `title`, `summary`, `needs`, `addon`, `installed_bytes`, `parts_bytes`). The `trim.profile`, `trim.remove`, `trim.keep` and `trim.files` keys are ordinary scalar keys, so `remix set` needs no code of its own for them; `docs/trim.md` has the rules.

## The kit (`KIT.tar`, WP-RMX-2)

A reproducible tar (sorted names, mode 0644, uid and gid 0, mtime `0`, no compression) holding:

| File | What |
|---|---|
| `kit.json` | identity and pins |
| `disc-tree.json` | every file on the disc, the guard list |
| `cab-tree.json` | every file inside `i386/reactos.cab`, with its directory |
| `base.json` | the base's defaults as data: themes, wallpapers, boot names, desktop links, registry defaults the schema owns |
| `inventory.json` | the base's licence inventory (WP-RMX-4a) |
| `sources.json` | the packageable sources catalogue |
| `notices/` | the disc's `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` and `LICENSES/*` as bytes, for the licence package |
| `SHA256SUMS` | every file above, `sha256sum` format, sorted |

```json
{
  "schema": 1,
  "kind": "afterglow-fork",
  "iso": {"sha256": "832958e5…", "size": 432013312, "volume": "Afterglow", "publisher": "Liminal HQ Labs (unofficial ReactOS remaster)", "file_name": "afterglow-65534646.iso"},
  "fork": {"repository": "liminal-hq-labs/afterglow-for-reactos", "commit": "65534646eb6cc9f537c4d5b64d4a4278086bc17d", "checked": "readme"},
  "reactos": {"tag": "0.4.16-release", "commit": "822e8647792a2c43f033e3e00ed273d59f163c7b"},
  "features": ["optional-gecko", "optional-winevdm", "savers", "themes-10", "ui-font"],
  "engine": {"name": "remix-engine", "version": "0.1.0"},
  "tools": {"xorriso": "1.5.8", "gcab": "1.6", "cabextract": "1.11"}
}
```

`fork.commit` is `null` when no `--fork-commit` was given; `fork.checked` is `readme` when the disc's `README-AFTERGLOW.txt` equals `git show COMMIT:docs/disc/README-AFTERGLOW.txt`, else `none`. A kit with a null commit builds only `private` remixes.

```json
{"schema": 1, "files": [{"path": "i386/txtsetup.sif", "size": 19997, "sha256": "…"}]}
```

(`disc-tree.json`; paths sorted by byte order, case kept.)

```json
{"schema": 1, "cabinet": "i386/reactos.cab", "sha256": "…", "files": [{"name": "explorer.exe", "dir_id": 1, "dir": "", "size": 2221013, "sha256": "…"}]}
```

(`cab-tree.json`; `dir` is the `reactos.inf` `[Directories]` value with `\` turned to `/`, `""` for `"\"`.)

```json
{
  "schema": 1,
  "themes": [{"id": "dusk", "file": "reactos/Resources/Themes/Afterglow/dusk.theme", "install_path": "%WINDIR%\\Resources\\Themes\\Afterglow\\dusk.theme", "color_style": "Dusk", "wallpaper": "Dusk.bmp", "sha256": "…"}],
  "default_theme": "%WINDIR%\\Resources\\Themes\\Afterglow\\afterglow.msstyles",
  "wallpapers": [{"name": "Dusk", "file": "Dusk.bmp", "live_path": "reactos/Web/Wallpaper/Dusk.bmp", "sha256": "…"}],
  "boot": {"title": "ReactOS (Afterglow) Boot Media", "entries": {"Setup": "ReactOS (Afterglow) Setup (Text Mode)", "LiveImg": "ReactOS (Afterglow) Live Environment (Graphics Mode)", "LiveImg_RamDisk": "ReactOS (Afterglow) Live Environment - RamDisk"}, "installed_entry": "ReactOS (Afterglow)"},
  "live_links": [{"path": "Profiles/All Users/Desktop/Command Prompt.lnk", "sha256": "…"}],
  "registry": [{"root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothingGamma", "type": "REG_DWORD", "data": "1400"}],
  "dir_ids": {"1": "", "2": "system32", "4": "Fonts", "82": "Resources/Themes/Afterglow"}
}
```

(`base.json`; `registry` lists only values the schema's keys own, read from `i386/registry.inf`.)

```json
{"schema": 1, "sources": [{"id": "reactos", "name": "ReactOS 0.4.16", "url": "https://github.com/reactos/reactos/archive/822e8647792a2c43f033e3e00ed273d59f163c7b.tar", "sha256": null, "size": null, "licence": "GPL-2.0-or-later AND …", "covers": ["reactos"], "fetchable": true}]}
```

(`sources.json`; `sha256` and `size` are `null` until measured, and a `null` source is listed but never fetched.)

## `inventory.json` (WP-RMX-4a)

The shape in `docs/licences.md`, made exact:

```json
{
  "schema": 1,
  "from": "checkout",
  "components": [
    {"id": "reactos", "name": "ReactOS 0.4.16", "origin": "reactos", "version": "0.4.16-release 822e8647", "licence": "GPL-2.0-or-later", "licence_texts": ["COPYING", "COPYING.LIB", "COPYING3", "COPYING3.LIB", "COPYING.ARM"], "copyright": "ReactOS Team and contributors", "source": "https://github.com/reactos/reactos/tree/822e8647792a2c43f033e3e00ed273d59f163c7b", "paths": ["i386/**", "reactos/**", "loader/**"], "credits": [], "declared": true}
  ],
  "files": [{"path": "reactos/system32/AGLOGON.SCR", "component": "afterglow-savers"}],
  "undeclared": [{"path": "C:/Sam/readme.txt", "source": "files/Sam/readme.txt", "group": "Your files (licence not declared)"}]
}
```

`undeclared` lists the user's files with no licence declared; `remix-licence` reads each entry's `source` (a bare string is read too). `from` is `checkout` (read from the fork at the kit's commit) or `table` (the engine's committed table). `origin` is one of `reactos`, `wine`, `winevdm`, `wine-gecko`, `droid`, `afterglow-fork`, `afterglow-themes`, `afterglow-savers`, `afterglow-porchlight`, `afterfetch`, `afterglow-ui-font`, `remix`. `paths` are globs over disc paths and installed paths (`C:/ReactOS/...`); `files` lists only paths that more than one glob would match, to say which wins. Every disc file and every `cab-tree.json` file must resolve to exactly one component (the `LIC-UNKNOWN` rule).

## `remix.lock.json` (WP-RMX-1)

```json
{
  "schema": 1,
  "engine": {"name": "remix-engine", "version": "0.1.0"},
  "base": {"kind": "afterglow-fork", "iso_sha256": "…", "iso_size": 432013312, "kit_sha256": "…", "fork_commit": "…"},
  "remix": {"sha256": "…"},
  "keys": {"appearance.scheme": "ember", "typography.smoothing": "cleartype"},
  "files": [{"source": "files/Quill/QUILL32.EXE", "sha256": "…", "size": 1234}],
  "wallpapers": [{"source": "wallpapers/lake.bmp", "original": "wallpapers/lake.jpg", "sha256": "…", "original_sha256": "…"}],
  "reg_files": [{"source": "reg/quill-errors.reg", "sha256": "…"}],
  "components": [{"id": "quill", "licence_files": [{"source": "licences/quill/LICENSE-MIT", "sha256": "…"}]}],
  "sources": [{"id": "reactos", "url": "…", "sha256": "…", "size": 0}]
}
```

`remix.sha256` is the SHA-256 of the canonical JSON of the resolved recipe minus `[base]`, leaving out the `trim.*` keys while they are at their defaults. `keys` holds every scalar key whose resolved value differs from its default.

A remix that trims something adds a `trim` block: `{"data_sha256": "…", "groups": ["droid", "games"], "removed": [{"name": "sol.exe", "dir_id": 2, "sha256": "…"}]}`, the engine's trim data file's hash (so a change to the data shows as `lock.drift`), the groups left off and the `[SourceFiles]` entries each takes, with the SHA-256 the kit lists for them. A remix that trims nothing has no `trim` block.

## The remix payload manifest (`NAME.payload.json`, WP-RMX-3)

```json
{
  "schema": "remix-payload/1",
  "base": {"kind": "afterglow-fork", "iso_sha256": "…", "kit_sha256": "…"},
  "remix": {"title": "Sunset", "sha256": "…"},
  "lock": {"sha256": "…"},
  "disc": {
    "added": [{"path": "i386/remix.cab", "sha256": "…", "size": 0}],
    "changed": [{"path": "i386/txtsetup.sif", "sha256": "…", "size": 0, "base_sha256": "…"}],
    "removed": []
  },
  "install": {
    "files": [{"path": "ReactOS/Web/Wallpaper/Lake.bmp", "sha256": "…", "size": 2359350, "how": "cabinet", "component": "my-photos"}],
    "registry": [{"hive": "default-user", "root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothingType", "type": "REG_DWORD", "data": "2", "source": "typography.smoothing"}],
    "first_logon": {"script": "ReactOS/Remix/REMIX.CMD", "nonce_file": "ReactOS/Remix/remix.nonce", "actions": [{"id": "shortcut-01", "what": "copy LNK01.LNK to the All Users desktop as Quill.lnk"}]},
    "theme": "%WINDIR%\\Resources\\Themes\\Afterglow\\ember.theme",
    "testcd_only": []
  },
  "live": {"files": [{"path": "reactos/Web/Wallpaper/Lake.bmp", "sha256": "…"}], "theme": "%WINDIR%\\Resources\\Themes\\Afterglow\\ember.theme"}
}
```

`first_logon.actions[].id` is `file-NN`, `shortcut-NN`, `remove-link-NN` or `registry-NN` (one `reg add` or `reg delete` for each write or value deletion of `[registry] logon_files`, which `install.registry` also lists). `install.files[].how` is `cabinet` (copied by text-mode Setup) or `first-logon` (copied by `REMIX.CMD`). `hive` is `default-user` (`HKCU` lines, which reach every new user; a row from `[registry] logon_files` also carries `"at_logon": true` and is checked in the first user's hive only), `machine` (`HKLM`) or `classes` (`HKCR`). `first_logon` is `null` when the remix needs none; `testcd_only` lists cabinet files only the test install CD carries (the reporting `REMIX.CMD` of a remix that needs no script). Installed paths are relative to the system drive's root (`ReactOS/...`, `Quill/...`).

A remix that trims adds `install.trim` (the key is absent otherwise; a reader takes a missing key as `null`): `{"profile": "compact", "groups": […], "kept_addons": […], "removed": [{"path": "ReactOS/system32/sol.exe", "sha256": "…", "size": 0, "component": "reactos"}], "absent": ["ReactOS/Installer"], "replaced": [{"path": "ReactOS/inf/shortcuts.inf", "sha256": "…"}], "shortcuts_removed": [{"inf": "shortcuts.inf", "line": "…"}], "registry_removed": [{"hive": "machine", "key": "SOFTWARE\\…", "name": ""}]}`. `removed` are files the installed system must not hold, `absent` folders the install must not make (nothing may be under them), `replaced` the filtered INFs of `reactos.cab` that `remix.cab` carries instead (they are also in `install.files`, so their bytes are checked like any other), `kept_addons` groups the profile names that the `iso` target keeps. `disc.changed` lists `i386/reactos.inf` and `i386/registry.inf`; `reactos.cab` is never in it.

## The licence package (`out/licences/`)

Who writes which file (RMX-74). The engine's `remix-iso` writes into `STAGE` (WP-RMX-3): `inventory.json`, `REMIX-README.txt`, `REMIX-CHANGES.txt`, `SOURCE.txt`, `CREDITS.txt` and `LICENSES/`. `remix` (WP-RMX-7, with WP-RMX-17 for sources) moves them into `out/licences/` and adds `README-AFTERGLOW.txt` and `AFTERGLOW-CHANGES.txt` copied from the kit's `notices/`, `INVENTORY.txt` (a plain rendering of `inventory.json`), `WARNINGS.txt`, `source/` with `source/manifest.json` when sources are included, and `SHA256SUMS` last. There is no `NOTICE.txt`, `CHANGES.txt` or `README.txt`: `REMIX-README.txt` carries the unofficial sentence and "not legal advice" that `LIC-UNOFFICIAL` looks for. `remix-licence` checks the result without sharing the engine's code (RMX-35).

## The first-logon log (`C:\ReactOS\Remix\remix.log`)

ASCII lines, CRLF: `remix: start NONCE`, `remix: status ACTION NONCE RC` (one per action, `RC` the decimal exit code), `remix: done NONCE`. `remix.done` beside it holds `NONCE` alone. On the test install CD (`[Env] REMIX_TESTBOOT=1`) each line is also written to `COM1`, and the script ends with `shutdown -s -t 20` followed by `timeout /t 120 /nobreak`, which holds the explorer in `RunOnce` so the `Run` programs (the host link) start only at the next boot, not during the shutdown.

## The test-boot report (`test-boot/report.json`, WP-RMX-9)

```json
{
  "schema": 1,
  "outcome": "verified",
  "nonce": "3f9c…",
  "iso_sha256": "…",
  "stages": [{"id": "boot_install", "seconds": 412, "outcome": "ok"}, {"id": "boot_logon", "seconds": 95, "outcome": "ok"}],
  "first_logon": {"done": true, "actions": [{"id": "shortcut-01", "rc": 0}]},
  "files": {"checked": 42, "missing": [], "different": []},
  "registry": {"checked": 17, "different": [{"hive": "default-user", "key": "Control Panel\\Desktop", "name": "FontSmoothingType", "expected": "2", "found": "1"}]},
  "screenshots": [{"path": "screenshots/desktop.png", "sha256": "…", "stage": "boot_logon"}],
  "qemu": {"version": "11.1.3", "accel": "kvm", "machine": "pc", "memory_mb": 768}
}
```

`outcome` is `verified` or `failed`; a failure also names its `error` code at the top level (`"error": "logon.failed"`).

When the payload has `install.trim`, the report adds `trim`: `{"removed_present": [], "absent_present": [], "registry_present": [], "dangling_links": [{"link": "…", "target": "…"}], "empty_folders": [], "links_checked": 97}`. Every list should be empty; the first entry that is not makes the run `failed` with `logon.failed`. A shortcut is checked when it is under `Documents and Settings/*/` in `Desktop`, `Start Menu` or the Quick Launch folder and its target is a path on the system drive; an empty `Startup` or `Administrative Tools` folder is how Setup leaves them and is not counted.

## The `v86` script's options (`quill-contract/2`)

`scripts/build-v86.sh --remix DIR --iso ISO --out DIST [--kit KIT.tar] [--fork-commit SHA] [--notices DIR] [--work DIR] [--extra K=V]... [--events FILE] [--shots DIR] [--keep-image]` runs `kit` (when no kit is cached), `lock`, `remix-iso --install-cd` and `remix-image`. `--fork-commit` is the kit's `--fork-commit` (with no `--fork` checkout) and is checked against the kit that is used: exit 2 when it records another commit. `--notices DIR` copies the stage's `SOURCE.txt`, `REMIX-README.txt`, `REMIX-CHANGES.txt`, `CREDITS.txt`, `inventory.json` and `LICENSES/` to `DIR` after `remix-image` succeeds; the engine's commands are unchanged. What Quill sees is in `docs/quill.md` "What changed in `quill-contract/2`" (RMX-377, RMX-378).

The image of `remix build --target v86` is written to `STAGE/v86` inside the build's stage, which sits in the remix folder; `remix-image` accepts an output there and refuses one that is, or holds, the remix folder or the stage (RMX-380).

## The `v86` output (`out/v86/`, WP-RMX-15) — what Quill consumes

```text
out/v86/
  parts/0-8388608.img.zst … parts/4286578688-4294967296.img.zst   every chunk, zero ones included
  parts/manifest.json                                              the parts manifest
  build-manifest.json                                              what was built from what
  image.json                                                       the image's own facts
```

`parts/manifest.json`, byte-compatible with `rl parts` (Quill's `stage-web.py` and its page read it; `JSON.dumps(indent=1)`, key order as shown, no trailing newline, the one exception to the canonical rule):

```json
{
 "image": "remix.img",
 "size": 4294967296,
 "chunk": 8388608,
 "level": 19,
 "parts": 512,
 "zeroParts": 466,
 "compressedBytes": 53000000,
 "sha256": "…",
 "normalForm": 1
}
```

`build-manifest.json` (canonical JSON; Quill reads `built` and `pinned.extra`):

```json
{
  "schema": 1,
  "built": "2026-12-20T18:04:11Z",
  "pinned": {
    "base": {"kind": "afterglow-fork", "iso_sha256": "…", "kit_sha256": "…", "fork_commit": "…"},
    "remix": {"title": "Quill try-me", "sha256": "…", "lock_sha256": "…", "pattern": "quill-tryme"},
    "engine": {"name": "remix-engine", "version": "0.1.0", "commit": "…"},
    "chunk_size": 8388608,
    "extra": {"quill_commit": "…"}
  },
  "outputs": {"parts/manifest.json": {"bytes": 0, "sha256": "…"}},
  "parts": {"files": 512, "bytes": 53000000},
  "timings_seconds": {"image_install": 0, "image_logon": 0, "image_normal": 0, "image_parts": 0}
}
```

`image.json`:

```json
{"schema": 1, "size": 4294967296, "partition_offset": 1048576, "filesystem": "FAT32", "sha256": "…", "normal_form": 1, "machine": {"install": "qemu pc pentium3 vga std ac97 no-nic", "target": "v86"}, "first_logon": {"done": true, "nonce": "…"}}
```

`built` is the one wall-clock field; everything else is a function of the inputs. The state file (`state.l22.bin.zst`, `state.audio.json`) is **not** the engine's: Quill's harness makes it from these parts.
