# WP-RMX-14 — Trim on the disc

Let a remix say what to leave off, and leave it off **at the disc stage**: the removed programs and everything that goes with them (shortcuts, Start menu entries, registry values, file associations, protocol handlers, uninstall records, DLL registrations) are never installed, so every output is clean from the start. Read first: [TRIM-RESEARCH.md](TRIM-RESEARCH.md) (the facts, with file and line references and the measured sizes), [FORK-DISC.md](FORK-DISC.md), [INTERFACES.md](INTERFACES.md), `docs/iso.md`, `docs/v86.md`, `docs/quill.md` ("Measured part B"), `docs/licences.md`, and `engine/src/remix_engine/delta/` (`plan.py`, `build.py`, `edits.py`, `payload.py`). The owner's calls are in [WP-RMX-14-OPEN-QUESTIONS.md](WP-RMX-14-OPEN-QUESTIONS.md); each has a default, and a builder takes the default and does not stall.

Split into two builder packages: **WP-RMX-14a** (engine, about 5 builder-days) and **WP-RMX-14b** (Rust and the app, about 2 builder-days), 14b after 14a's schema is merged.

## Why

The remixer's product is a real installable disc (`remix.target = "iso"`: the published disc, its licence package, payload manifest and `SHA256SUMS`), with the test install CD and the `v86` browser image derived from the same remix. Today none of them can leave anything out: the `quill-tryme` image is 109.8 MB of parts against an 80 MB planning default, and a first visit to Quill's page moves 41.1 MB (16.1 MB of state, 22.2 MB of parts, the page) where the old compact remix's moved about 16 MB. Gecko alone (the msi and what it installs) is about 50 MB of the parts. `minimal` waits on `trim-on-disc` (RMX-136), and `welcome.tour = "off"` waits on trim (RMX-59).

## How it works (the design)

1. **Leave the line out, not the bytes.** Setup installs exactly what `i386/reactos.inf` `[SourceFiles]` lists; a cabinet entry with no line is never copied (TRIM-RESEARCH, "How Setup decides"). The trim takes lines out of `reactos.inf` (a guarded edit), and **`reactos.cab` is never changed**, so guards, `cab-tree.json` and `LIC-UNKNOWN` coverage stay as they are. A `[Directories]` line whose every file is gone is dropped too (Setup makes empty folders otherwise), unless it was empty in the base.
2. **Clean the things that point at what is gone, at the source.** `shortcuts.inf`, `rosapps_shortcuts.inf` and `syssetup.inf` live in `reactos.cab`: the engine extracts the base's copy (checked against `cab-tree.json`), filters it, takes the original's line out of `reactos.inf` and puts the filtered copy in `remix.cab` under the same name and dir id. `afterglow_shortcuts.inf` is simply not installed when Porchlight goes. `i386/registry.inf` is a loose disc file and is edited in place through the guard. Every edit keeps every byte it does not mean to change (`inf.py`, UTF-16LE with BOM, CRLF).
3. **Named groups, curated.** A group is a set of `[SourceFiles]` entries plus the exact shortcut lines, registry lines and registration lines that go with them. Profiles are lists of groups. Both live in the engine's data (`engine/src/remix_engine/data/trim/afterglow-fork.toml`), because the fork ships no trim data and the knowledge is about the fork's disc.
4. **An audit makes "clean" a check, not a hope.** After filtering, no remaining line of `registry.inf`, the three shortcut INFs, `syssetup.inf`, the ten `.theme` files, `remix.inf` or `remixreg.inf` may name a removed file. A miss is `trim.dangling` and the build stops.
5. **The outputs inherit it.** The test install CD is the published tree plus answers, and the `v86` image is installed from it, so both carry the same trim. The live environment is left as it is (owner decision 2).

## Recipe keys (exact)

Added to `schema.py` as four `Spec`s, section `trim`, `lock = "keys"`, `where = "disc"`, no `needs` (trim is an engine capability on any `afterglow-fork` base). The `trim.` prefix leaves `RL_PREFIXES` (`schema.py:625`), and `trim.extra` (the `rl` key) moves to `RL_KEYS` with "use trim.files".

```toml
[trim]
profile = "compact"        # "full" (default: nothing removed) or a profile id from the engine's data
remove = ["charmap"]       # group ids removed on top of the profile; choices = the data's user groups
keep = ["droid"]           # group ids the profile removes that this remix keeps
files = []                 # expert: installed paths, "C:\\ReactOS\\system32\\telnet.exe"; each must be a [SourceFiles] entry
```

| Key | Type | Default | Rules |
|---|---|---|---|
| `trim.profile` | string, choices from the data (`full`, `compact`) | `full` | unknown is `key.invalid` |
| `trim.remove` | list of string, choices = user group ids, max 64 | `[]` | a group whose kit feature (`needs`) is missing is `key.unsupported` with the reason; a duplicate of the profile's group is not an error |
| `trim.keep` | list of string, same choices | `[]` | a group the profile does not remove is `key.invalid` ("compact does not remove charmap") |
| `trim.files` | list of string, max 256, a Windows path under `C:\ReactOS\` or `C:\Program Files\` | `[]` | not a `[SourceFiles]` entry of this base is `trim.unknown`; each raises `WARN-TRIM-PATH` ("a removal outside the named groups is not tested; boot it") |

Resolution order: profile groups, minus `keep`, plus `remove`, plus the internal groups other keys imply (`welcome.tour = "off"` adds `porchlight`), then `files`. Sorted, de-duplicated, stable. **On the `iso` target without the kit feature `addons-switch`, the `gecko` and `winevdm` groups are kept** even when a profile names them, with an explain line saying why (Setup would ask to download them; TRIM-RESEARCH, "The fork change"); naming one of them in `trim.remove` on that target is `key.unsupported`. The `v86` target and the test install CD install unattended and never ask, so the groups apply there.

`welcome.tour = "off"` stops being `unavailable` (`schema.py:382`): it writes nothing to the hive INF and adds the internal `porchlight` group.

## The data file (exact format)

`engine/src/remix_engine/data/trim/afterglow-fork.toml`, SPDX header, read with `importlib.resources` like `fork-components.toml`. Its SHA-256 goes in the lock (below).

```toml
[data]
base_kind = "afterglow-fork"
measured_on = "9a914c74bd012ea1dd0d1b3308b8c99c0e66b2cdc511282ff3bfcaf70941c094"  # the disc the sizes were measured on

[[profile]]
id = "compact"
title = "Compact"
summary = "No browser engine, games, extra fonts, DirectX helpers or unused styles"
groups = ["gecko", "droid", "games", "directx-helpers", "fonts-extra", "wallpapers-stepped", "styles-other"]

[[group]]
id = "games"
title = "Games"
summary = "Solitaire, Spider Solitaire and WineMine"
user = true                           # false for internal groups (porchlight)
needs = []                            # kit features, e.g. ["optional-gecko"]
addon = false                         # true for gecko and winevdm (the iso rule above)
component = "reactos"                 # the inventory component the files belong to
files = ["sol.exe=2", "spider.exe=2", "winmine.exe=2", "cards.dll=2"]   # [SourceFiles] name=dir id
absent_after_install = []             # installed paths the group's files would have made (gecko: "ReactOS/system32/gecko", "ReactOS/Installer")
shortcuts = [                         # file, section, exact line (after decoding), or a whole [ShortcutFolders] line
	{ inf = "shortcuts.inf", section = "GamesShortcuts", line = "%SystemRoot%\\system32\\sol.exe, %SOL_TITLE%, %SOL_DESC%, 0" },
]
shortcut_folders = [{ inf = "shortcuts.inf", line = "GamesShortcuts=2, %GAMES%" }]
registry = []                         # exact lines of i386/registry.inf
syssetup = []                         # exact lines of syssetup.inf
installed_bytes = 3330000             # for explain and the app: installed size
parts_bytes = 1050000                 # for explain and the app: v86 parts, measured
disc_bytes = 0                        # what the published disc loses (0: reactos.cab is unchanged)
```

Groups in the first data file (sizes in TRIM-RESEARCH, "Sizes"): `gecko`, `winevdm`, `droid`, `games`, `directx-helpers`, `fonts-extra`, `wallpapers-stepped`, `styles-other`, `charmap`, `accessories`, `net-tools`, `fs-extra`, and internal `porchlight`. The builder writes each group's lines from the real INFs of the base disc (the `disc` test proves every listed line exists exactly once). `fs-extra` must not include `shellbtrfs.dll` unless it also filters `syssetup.inf` `[OleControlDlls]`; `accessories` carries many `registry.inf` lines (associations, App Paths, Open With) and the audit will list any it misses.

## Protections and refusals (error codes)

New codes, added to `errors.py` `CODES` and `errors/catalogue.toml` (title, what to do, exit 1):

| Code | When | Subject |
|---|---|---|
| `trim.unknown` | a `trim.files` path is not a `[SourceFiles]` entry of the base (including `txtsetup.sif` boot files such as `btrfs.sys`), or a group's line is not in the base exactly once | the path or the line |
| `trim.protected` | a removal reaches a protected file: `COPYING`, `COPYING.LIB`, `COPYING3`, `COPYING3.LIB`, `COPYING.ARM`, `CREDITS`, `THIRD-PARTY.txt`, `LICENSE-APACHE`, `LICENSE-MIT`, `OFL.txt`, `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt`, `readme.txt` (dir 1), and the data file's `protected` list (at least `iexplore.exe`, `explorer.exe`, `cmd.exe`, `notepad.exe`, `rapps.exe`, `regedit.exe`, `AGLOGON.SCR`, `aglui*.ttf`, `tahoma*.ttf`, `Marlett.ttf`, `micross.ttf`, `symbol.ttf`, `wingding.ttf`, the INFs the trim filters) | the file |
| `trim.needed` | a removal reaches something the remix uses: a `[[shortcuts]]` target or icon, a `[[startup]]` program, a `[[files]]` destination folder made only by a trimmed group, `wallpapers.default`, the `.theme` and wallpaper of `appearance.scheme`, a font `typography.*` names, or Porchlight when `welcome.tour` is not `off` | the key and the file |
| `trim.dangling` | after filtering, a remaining line names a removed file (the audit) | the file and `inf:line` |

All are raised in the `folder` or `cabinet` stage, before anything is written. The audit matches a removed file's **name with its extension**, case-insensitively, bounded by a character that cannot be in a file name or by `\`, `"`, `,`, `=` or space (`georgia.ttf`, not `Georgia`, which is a country in `registry.inf`). A group may carry `allow = ["inf:exact line"]` for a reference proven harmless; the first data file should need none.

## Files owned and must not touch

**WP-RMX-14a owns (new files):** `engine/src/remix_engine/trim/__init__.py`, `trim/data.py` (load and check the data), `trim/resolve.py` (keys to groups to entries; protections; needs), `trim/filter.py` (the INF filters and the `[Directories]` pruning), `trim/audit.py`, `engine/src/remix_engine/data/trim/afterglow-fork.toml`, `engine/tests/test_trim_*.py`, `engine/tests/fixtures/trim/`, and a new section in `docs/iso.md` ("Trim").

**WP-RMX-14a edits shared files additively** (each edit is new code at a named place; no existing behaviour changes for a remix without `[trim]`, and the identity disc's bytes do not change):

| File | Exact edit |
|---|---|
| `schema.py` | four `Spec`s for `trim.*`; remove `"trim."` from `RL_PREFIXES`; drop `unavailable["off"]` of `welcome.tour`; `document()` gains an additive top-level `trim` object (profiles and user groups with `title`, `summary`, `needs`, `addon`, `installed_bytes`, `parts_bytes`) for the app; regenerate `engine/schema/recipe-schema.json` |
| `recipe.py` | none expected (the keys are ordinary scalars); if the target-dependent addon rule needs the target, it lives in `trim/resolve.py` |
| `lockfile.py` | `document()` adds a `trim` block **only when the resolved trim removes something**: `{"data_sha256": …, "groups": [...], "removed": [{"name", "dir_id", "sha256"}...]}`; an existing lock without trim is unchanged |
| `delta/plan.py` | `Plan` gains a `trim` field (`trim.Resolved` or `None`); `build()` calls `trim.resolve` after `_removals` and before `_cabinet_collisions`; `_cabinet_collisions` (line 232) skips a `(name, dir_id)` the trim took out of `reactos.inf` (the filtered INFs) |
| `delta/build.py` | in `_cabinet` (line 167): after `remix.cab` members are planned, `tree.put("i386/reactos.inf", …)` and `tree.put("i386/registry.inf", …)` with the filtered bytes (each read through `tree.need`); log one line with the counts; nothing else moves |
| `delta/payload.py` | `install` gains `"trim": null` or `{"profile", "groups", "removed": [{"path", "sha256", "size", "component"}], "absent": [paths], "shortcuts_removed": [{"inf", "line"}], "registry_removed": [{"hive", "key", "name"}]}` (additive; `remix-payload/1` stays, since readers ignore unknown fields) |
| `inventory.py` | `with_remix` (line 370) marks a component whose every installed path is trimmed with `"installed": false`, and attributes the filtered INFs in `remix.cab` to `reactos` |
| `notices.py` | `REMIX-CHANGES.txt` gains a section "Left off the installed system" (groups, files, the modified INFs); `REMIX-README.txt` one sentence; `SOURCE.txt` and `CREDITS.txt` keep every component the disc carries and say "on the disc, not installed by this remix" for `installed: false` |
| `vm/verify.py` | a new `check_trim(fat, listing, hives, trim)`: every `removed` and `absent` path is absent; every `registry_removed` value is absent from the installed hives; every `.lnk` under `Documents and Settings/*/{Desktop,Start Menu,Application Data/Microsoft/Internet Explorer/Quick Launch}` resolves to a file on the disk; no Start menu folder is empty. `check_disk` (line 171) calls it when `payload["install"]["trim"]` is set |
| `commands/remix_verify.py` | `_problems` (line 95) reports the first trim problem |
| `probe.py` | `_features` (line 91) adds `addons-switch` when the fork documents the value (TRIM-RESEARCH, "The fork change"); nothing else |
| `errors.py`, `errors/catalogue.toml` | the four codes |
| `patterns/minimal.toml`, `patterns/quill-tryme.toml`, `patterns/kiosk.toml` | `[trim]` as below; `minimal` keeps `needs = ["trim-on-disc"]` |
| `SPEC.md`, `docs/recipe-keys.md`, `docs/v86.md`, `docs/quill.md`, `docs/licences.md`, `docs/decisions.md` (rows reserved with `scripts/next-id.sh RMX COUNT OWNER`, fetched first, appended at the end) | the behaviour, in the same change |

A `.lnk` reader is needed for the link scan: put a minimal one (LinkInfo `LocalBasePath`, else the relative path in `StringData`) in `trim/lnk_read.py`; do not change `delta/lnk.py`.

**WP-RMX-14a must not touch:** `crates/`, `apps/`, `reactos.cab` (never rewritten), the fork, `reactos-liminal`, Quill's checkout (run Quill's harness from a clone, as WP-RMX-19 part B did), `docs/app-screens.md`, the live environment's files, any other package's tests except to add cases.

**WP-RMX-14b owns:** `crates/remix-model/src/patterns.rs` (`UNSUPPORTED_NEEDS` becomes empty; `trim-on-disc` is satisfied by any `afterglow-fork` base, as an engine capability), the Rust golden `crates/remix-cli/tests/golden/patterns.json` and the tests that assert the old reason, `apps/remix-app/src/screens/trim.rs` and its i18n keys, `docs/app-screens.md` (S5). **Must not touch:** `engine/`, `patterns/`, `errors/catalogue.toml`.

## Interfaces with the Rust side

- **Schema.** `remix-model` reads the committed `engine/schema/recipe-schema.json` generically; the `trim.*` keys need no Rust code to edit (`remix set trim.profile compact`). The new top-level `trim` object gives the app titles and sizes.
- **Patterns.** `needs = ["trim-on-disc"]` is now met on any fork base, so `remix init --pattern minimal` works; the error `pattern.needs` stays for kit features.
- **explain.** The words for `trim.profile` (and the list keys): "Leaves 7 groups (66 files) off the installed system: about 145 MB less installed; the published disc keeps its size because reactos.cab is unchanged; the v86 image's parts are about 60 MB smaller." On the `iso` target without `addons-switch`, a second line: "Gecko and WineVDM stay on this disc: without them Setup would ask to download them (needs the fork's switch)." Sizes come from the data's `installed_bytes`, `parts_bytes` and `disc_bytes`.
- **diff.** Nothing new: `remix diff` already shows the key changes and the payload's `disc` section, where `i386/reactos.inf`, `i386/registry.inf` and `i386/remix.cab` appear as changed.
- **App S5 (14b).** Profile: Full and Compact, enabled. Below, "Also remove" and "Keep" as checklists of the user groups from the schema's `trim` object, a group whose `needs` the kit lacks off with the reason, `addon` groups off on the `iso` target with the explain line as the reason. `trim.files` is not edited here: a note "N paths set in remix.toml" when it is not empty. "Add list…" is removed. The summary line per target: `iso` "Disc: same size · Installed: about {installed} smaller"; `v86` "Image parts: about {parts} smaller". Strings in sentence case, Canadian English, from the catalogue. Every edit is one `remix-model` transaction.

## Patterns

- `minimal`: `[trim] profile = "compact"`.
- `quill-tryme`: `[trim] profile = "compact"` (keeps WineVDM, which compact does not remove; the Windows 3.x shortcut would refuse it anyway). Nothing else changes in the pattern.
- `kiosk`: unchanged; a commented `[trim]` block shows the trimmed variant (`profile = "compact"`, `remove = ["accessories", "charmap"]`), per owner decision 9.

## Finish line (WP-RMX-14a)

0. **Step zero, before any code: measure the first visit of today's image.** Without it nobody knows how much trim is needed.
   1. Build the untrimmed `quill-tryme` `v86` image with `--keep-image` into `/mnt/games/scratch/remix-builder/quill/dist-untrimmed` (Quill's `build-with-remix.sh` or `scripts/build-v86.sh`, about 11 minutes), then Quill's `site/try-reactos/qagrr/build-state.sh DIST` and `tools/stage-web.py DIST --out WEB`, `--check`. Use a clone of Quill at its pinned commit with `v86/` and `harness/node_modules` copied in after comparing their SHA-256 sums with `tools/fetch-v86.sh` (as part B did); no network.
   2. Serve `WEB` on 127.0.0.1 with `harness/serve.ts` and `LOG_FILE=…/requests.json`, then run `BASE=http://127.0.0.1:PORT node harness/chunk-session.ts --name untrimmed --param disk=DISKFIELD --param state=STATEFIELD` three times (the two fields as `check-clean.ts` prints them, `/try-reactos/data/parts-<sha12>/.img.zst` and `/try-reactos/data/state-<sha12>.l22.bin.zst`). Take the median.
   3. **The first-visit transfer** is every byte served from the page load until the restored desktop is live (`afterRestore` in `chunk-session.ts`: page, emulator, state, sound registers and disk parts), with its parts: state bytes, disk bytes and requests, page and emulator bytes. Also record the session total.
   4. From the request log, list the parts fetched before the desktop; with `engine/src/remix_engine/image/fatwalk.py` on the kept raw image, map each touched 8 MiB chunk to the files with clusters in it (a throwaway script in scratch, not shipped). The table "chunk, compressed size, files" says whether Gecko or the msi cache share chunks with the hot files.
   5. Write the numbers into `~/Documents/Liminal HQ/Remix builder/WP-RMX-14/step-zero/NOTES.md` before starting the code.
1. The keys, the data file, the resolver, the protections and the four error codes as above; `remix-engine schema --json` regenerated; an `rl`-era `trim.extra` key is still `key.unsupported` ("use trim.files").
2. The filtered `reactos.inf`, `registry.inf`, `shortcuts.inf`, `rosapps_shortcuts.inf` and `syssetup.inf` (only those a resolved group touches), `[Directories]` pruning, the relaxed collision check, the audit.
3. The payload's `install.trim`, the lock's `trim` block, the inventory's `installed`, the notices' section, `remix-verify`'s `check_trim`.
4. `welcome.tour = "off"` works through the `porchlight` group.
5. The patterns updated; `remix-engine explain` prints the words above.
6. A remix without `[trim]` builds byte-identical discs, payload manifests, locks and inventories to `main` (the existing goldens pass unchanged).
7. Evidence (below) and the after-trim measurement of step zero.

**WP-RMX-14b's finish line:** `minimal` can be made with `remix init`; S5 edits `[trim]` as described, with its summary line; the Rust tests and goldens updated; `docs/app-screens.md` S5 and the "What `apps/remix-app` draws today" bullet rewritten.

## Budgets

| Budget | Value | How it is checked |
|---|---|---|
| **First-visit transfer** (the metric to measure) | a planning default of under 20 MB for the trimmed `quill-tryme`, not an owner limit (the old compact remix was about 16 MB, a comparison; owner decision 11) | step zero's procedure on the trimmed image, median of three |
| State | no larger than 16.1 MB; expected 14.5 to 16 MB | `build-state.sh` output |
| `v86` parts (hosting, secondary) | a planning default of under 80 MB; expected about 49 MB | `parts/manifest.json` `compressedBytes` |
| Trim stage on the identity disc | adds under 5 s to `remix-iso` (expected under 0.5 s: nothing to resolve) | a `disc` test timing `build()` with and without the trim code path |
| Trim stage with `compact` | under 10 s on this machine (cabinet extraction of three INFs, parsing the 1.9 MB `registry.inf`, the audit) | the same test |
| Published disc size with `compact` | within 1 MB of the base's 434.1 MB | the `disc` test |
| Engine code | about 1,200 lines of Python plus tests; the data file about 400 lines | review |

If the first-visit transfer is still over the 20 MB planning default after trim, do not trim further: record the touched-chunk table, and make one measured comparison with `[image] chunk = 2097152` (2,048 parts) on the trimmed image, reported and not switched (owner decision 12).

## Tests

- **Synthetic (default `pytest`, CI):** `fakedisc.py` gains, additively, a cabinet with a small `shortcuts.inf`, `syssetup.inf` and a `registry.inf` (UTF-16LE with BOM, CRLF) and a test data file under `tests/fixtures/trim/`. Cases: data parse and refusal of a bad file; resolution order with `profile`, `keep`, `remove`, `files` and `welcome.tour = "off"`; the `iso` addon rule and its explain line; each error code; the audit's word boundary (`Georgia` versus `georgia.ttf`); byte preservation of every filtered INF (only the named lines differ); `[Directories]` pruning keeping ids that were empty in the base; `_cabinet_collisions` relaxed only for trimmed entries; the lock block present only when trimming; payload `install.trim`; inventory `installed: false`; `check_trim` on a small FAT32 image with a dangling `.lnk`, an empty Start menu folder and a leftover registry value (the hive fixtures of `test_verify_hive.py`); identity goldens unchanged.
- **`pytest -m disc`** on `afterglow-19688d0.iso` and its kit: every group's `files`, `shortcuts`, `registry` and `syssetup` lines exist in the base exactly once; `compact` and every user group resolve and audit clean; the trimmed disc writes and reads back; the timing budgets; the disc size; `REMIX-CHANGES.txt` lists the groups.
- **`pytest -m qemu`, run by hand:** `remix-verify` of `minimal` on the `iso` target (compact without the addon groups): the unattended install finishes with no dialog, the first logon's nonce arrives, `check_trim` passes. Then `remix-image` of the trimmed `quill-tryme` (compact with Gecko): parts under 80 MB, the cold boot reaches the desktop at 256 MB, and Quill's `build-state.sh`, `check-state.sh` and `check-clean.ts` pass from a clone. Then the first-visit measurement.

## Evidence

In `~/Documents/Liminal HQ/Remix builder/WP-RMX-14/`, each file with a line in `NOTES.md` saying what it shows and what it does not verify:

- `step-zero/`: the untrimmed first-visit numbers, the touched-chunk table, the request log.
- `iso-minimal/`: the install's last frames and the desktop of the trimmed test install (`--shots`), `check_trim`'s report, the payload's `install.trim`, the disc's size and SHA-256. If the VM driver can send keys, a picture of the open Start menu, Programs and Accessories; if not, say so and rely on the link scan.
- `v86-quill/`: `build-manifest.json`, `image.json`, `parts/manifest.json`, the cold-boot desktop, the after-trim first-visit numbers against step zero, state size, parts size.
- `sizes.md`: the "Sizes" table of TRIM-RESEARCH redone from the real builds (installed size from the kept image, parts per group where measurable).

**Not verified by any of this:** a hand install of the published disc (where Setup would ask about the addons if they were removed; the `iso` rule prevents it), real hardware without the trimmed network or file-system drivers, the page on a public host.

## Risks

1. **A missing addon installer makes an attended Setup ask to download it** (`addons.c:86`). Contained by the `iso` rule; lifted only by the fork change. The unattended test install cannot show this, so no test catches a regression of the rule: keep the unit test on it.
2. **A missing registered DLL stalls Setup with an error box** (`syssetup.inf` `[OleControlDlls]`). The audit covers `syssetup.inf`; the unattended test install would time out rather than pass.
3. **Hidden references the audit does not read**: other INFs inside `reactos.cab` (driver INFs, `hdc.inf`, `font.inf`), binaries that load a removed DLL by name, Porchlight applying `.theme` files. Mitigation: groups stay conservative (no plain scheme wallpapers, no registered DLLs, no drivers in `compact`), and the boot is the final check.
4. **Touched parts may not shrink with trim**, if the hot reads land in chunks that hold no Gecko data. Step zero says which; the chunk-size comparison is the fallback, not more trim.
5. **The disc still carries what is not installed**: licence obligations for Gecko, WineVDM and Droid remain on the `iso` output. Notices must keep them; a builder who drops them from `SOURCE.txt` makes the package wrong.
6. **Shared files.** `delta/`, `schema.py`, `recipe.py`, `inventory.py` and the patterns are edited by others too. Keep every edit to the places named above, rebase before the pull request, and run the full engine suite.
7. **Data drift.** A new fork disc moves lines; the `disc` test fails loudly (`trim.unknown` naming the line), and `measured_on` records which disc the sizes belong to. The lock's `data_sha256` makes a data change visible as `lock.drift`.
8. **`[Directories]` pruning** could drop an id another remaining line still uses; only prune ids with no remaining `[SourceFiles]` line, and test it.
9. **The first-visit figure is not a CI gate** (it needs Quill's harness and a browser): record it as evidence and in `docs/quill.md`.

## Estimate

WP-RMX-14a: about 5 builder-days (step zero half a day, keys and data 1, filters and audit 1.5, payload, inventory, notices and verify 1, the boots and measurements 1). WP-RMX-14b: about 2 builder-days. Plus half a day of lead review each.
