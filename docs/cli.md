# The command line

The `remix` binary: where it sits against the engine (`remix-engine`, [briefs/engine/INTERFACES.md](briefs/engine/INTERFACES.md)), its commands and its contract. Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

## Where it lives: the options, judged

Superseded on 2026-12-05 (RMX-61): `rl` is retired, and the engine is a new standard-library Python package, `remix-engine`, in this repository's `engine/`, copying `rl`'s leaf modules where they fit. Rust stays the front end and still never re-implements the engine. The table and the migration path below are kept as the reasoning of 2026-12-03.

| Option | What it means | Honest cost | Verdict |
|---|---|---|---|
| A. `rl` stays the engine; a Rust `remix` front end drives it | New Rust code for everything new; `rl` gains `rl remix-iso`, `rl kit`, `rl schema`, an event stream and an inventory writer, in Python, next to the code it reuses | Two languages at one seam; the seam must be a versioned contract (schema JSON, event JSON lines, inventory JSON) with drift checks. No existing test is touched | **Recommended** |
| B. Port `rl` to Rust over time | Rewrite the recipe loader, lock, cabinet, ISO, first logon, then the patchers | 14,200 lines and 824 test functions to re-earn; the patchers are pinned by output SHA-256, so any port must reproduce them byte for byte against real ReactOS files the CI cannot hold. The review advises against it. Months before the first remix | Rejected as a plan; allowed leaf by leaf (below) |
| C. A Rust core reads recipes and shells out to `rl` only for QEMU and ISO steps | Re-implement the recipe loader, `extends` merge, files merge by destination, `reg_files` rules and lock in Rust | Two recipe loaders that must agree forever; every recipe key lands twice; the first divergence is a silent wrong build. The merge rules are subtle (`recipe._resolve`: lists replace, except `trim.extra`, `reg_files` paths and `[[files]]` by destination) | Rejected |

**Recommendation: A, with a migration path.** Rust owns what is new and has no Python twin: the remix folder, patterns, `set` and `add` editing (with `toml_edit`, so comments and order survive), image conversion for wallpapers, the preview, the licence-package checker (deliberately a second, independent implementation of the rules, so the generator cannot mark its own homework), the build driver, and the app. Python owns what it already does: resolving recipes, locks, cabinets, the first-logon script, ISO writing and every guard.

The seam, all versioned and drift-checked:

- `remix-engine schema --json`: the recipe schema (keys, types, choices, defaults, the base kinds and kit features each needs). Rust validates edits against it and never re-implements resolution. The committed copy is `engine/schema/recipe-schema.json`, embedded in `remix-model`; the engine's own test fails on drift (RMX-71).
- `remix-engine explain --dir DIR --json`: the resolved recipe, each change in words and where it lands, and the refused keys.
- `remix-engine remix-iso … --events -`: one JSON object per line on standard output ([events.md](events.md)); the same on `remix-verify` and `remix-image`.
- `inventory.json`, the kit's files and the payload manifest (`remix-payload/1`), as INTERFACES.md gives them.
- How `remix` runs the engine: `python3 -P -m remix_engine` with `PYTHONPATH` set to `engine/src` or `remix-engine.pyz`, found through `$REMIX_ENGINE`, beside the binary, `../share/remix-builder/`, or a checkout (RMX-68).

**Migration path (2026-12-03, not applicable while the engine is new).** Port a Python leaf to Rust only when all three hold: it has no hash-pinned output against ReactOS files, its tests can be mirrored as golden cross-tests (Python and Rust give the same bytes for the same inputs in CI), and it removes a seam. In order of likely value: the payload manifest reader (Rust needs it anyway), the `.inf` and `.reg` parsers, the `.lnk` writer (`lnk.py`, 138 lines), the cabinet `.inf` writer. The patchers, the PE resource writer, the ISO name checks and the QEMU stages stay Python unless a ReactOS release forces a rewrite anyway. Re-judge after the first public remix.

## Commands

The binary is `remix` (RMX-3). Every command takes `--dir DIR` (default: the current folder), `--json` for machine output, `--work DIR` (default `$REMIX_WORK`, else `~/.cache/remix-builder`) and `--offline`; the app spawns `build`, `verify`, `check`, `doctor` and `licences fetch` as subprocesses (RMX-73).

```text
remix doctor                              # host check: Python 3.12+, the engine (where it was found), xorriso, mkisofs or genisoimage, gcab, cabextract, mtools, QEMU, zstd, KVM, free disk, memory
remix patterns                            # list the configuration patterns with a one-line summary each
remix init DIR --pattern NAME --base-iso FILE [--kit KIT] [--title T]   # a new remix folder from a pattern; --base-release waits for a fork release
remix set KEY VALUE                       # one recipe key, checked against the engine's schema (remix set appearance.scheme ember)
remix unset KEY                           # back to the inherited value
remix add file SRC DEST [--component ID]  # copy SRC into files/ and add a [[files]] entry; the licence can be declared now or later
remix add component ID [--name N] [--licence SPDX|TEXT] [--copyright TEXT] [--licence-file F] [--source URL|included] [--source-note TEXT]
remix add wallpaper IMAGE --name "List name" [--component ID] [--default]   # converted to a 24-bit BMP now; the original is kept
remix add shortcut NAME TARGET [--arguments A] [--icon ICO] [--working-dir D]
remix add startup NAME COMMAND            # a program that starts at logon (a Run line in remixreg.inf)
remix remove file|wallpaper|shortcut|startup|component NAME
remix explain                             # the resolved recipe, and in plain words what the remix changes on the disc
remix diff [--against base|DIR]           # the disc's file tree, base against remix: added, changed, removed, with sizes; and the recipe diff
remix preview [--out DIR]                 # PNGs: the desktop mock in the chosen scheme and wallpaper, each wallpaper, each shortcut icon
remix licences list [--files] [--json]    # the licence manager: every component and file, its licence, where its source lives
remix licences declare PATH... [--component ID] [--licence L] [--copyright C] [--licence-file F] [--source URL|included] [--source-note T]
remix licences undeclare PATH...          # back to "licence not declared"
remix licences warnings [--json]          # the warnings of section 3.4; never an error exit
remix licences sources                    # the packageable sources: id, size, URL, SHA-256, fetched or not, included or not
remix licences include ID...|--all        # sets [sources] include; `exclude ID...` removes
remix licences fetch [ID...|--all]        # download into the cache after showing sizes; SHA-256 checked; resumable
remix licences check [DIR]                # the section 3.3 checks on out/licences/ or a package folder
remix check                               # everything that can fail before a build (schema, lock, files present, included sources fetched, disk space, tools), then the warnings
remix lock                                # write remix.lock.json
remix build [--test-boot] [--events]      # check, then remix-engine remix-iso, the licence package, (with --test-boot) the QEMU test, and for remix.target = "v86" remix-image into out/v86/
remix verify [--events]                   # the QEMU test boot of the last build: install from the test CD, first logon, screenshots, payload check
remix journal                             # print the commands that recreate this folder from its pattern
```

`remix build` is the only command that writes `out/`. `remix verify` is separate so a build on a host without KVM still finishes.

## The contract today

The folder commands and `licences` work; the rest are in the dispatch table (`crates/remix-cli/src/cmd/mod.rs`) and answer "not built yet":

- **Arguments.** `remix [--dir DIR] [--json] [--work DIR] [--offline] COMMAND [ARGS...]`; the global flags may come before or after the command. A `clap` parser (RMX-79). `--version` prints `remix 0.1.0`. The summaries in `remix --help` are the help text, with the line that says the tool is unofficial.
- **Exit codes.** 0 success; 1 the command failed, including "not built yet"; 2 the command line was wrong (an unknown command or option, a missing argument, no command); 3 `doctor` or `check` found a host problem a person must fix; 130 cancelled (RMX-70). With `--json` a usage error is an `error` object with code `usage` on standard output.
- **`--json`.** A one-shot command prints zero or more `warning` lines, then one `result` line (`{"v":1,"kind":"result","command":NAME,"data":{…}}`) or one `error` line, and nothing else on standard output; people's text goes to standard error. The `data` of each result is in [briefs/rust/README.md](briefs/rust/README.md) "The `--json` output"; the goldens are under `crates/remix-cli/tests/golden/`.
- **The folder commands.** `init DIR --pattern NAME --base-iso FILE [--kit KIT] [--title T]` makes the folder; `set`, `unset`, `add` and `remove` edit it in one transaction and append the command, in canonical form, to `.remix/journal.toml` (the folder's name for `init` is `.`, source paths are absolute, only the options given appear, in a fixed order). `journal` prints each entry as a shell-quoted `remix …` line; running them in order, `init` inside an empty folder and the rest with `--dir`, makes the same folder byte for byte. An edit is refused with `schema.drift` when the folder was written against another schema than the one embedded; `remix lock` brings it up to date.
- **Keys.** `set KEY VALUE` looks the key up in the schema (`key.unknown`), checks its `bases` against the folder's base kind and its `needs` against the kit's features when the kit is known (`key.unsupported`), and parses the value by the key's type: `string` and `enum` literally (an enum value must be listed; a string must fit `max` and match `pattern`), `int` in decimal within `min` and `max`, `bool` as `true` or `false`, `list` as a TOML array or a comma-separated list, `path` as a path that exists inside the folder, `sha256` as 64 hex digits (`key.invalid` otherwise). Comments, key order and whitespace of `remix.toml` survive; a new table goes at its place in the order of the schema's keys.
- **`add`.** `add file SRC DEST` keeps the file in `files/<DEST>` and adds a `[[files]]` entry; DEST is a path below the system drive with `/` or `\` (no `..`, no drive letter, nothing at the root of the drive). `add wallpaper` keeps the picture in `wallpapers/` and writes the 24-bit BMP beside it; until `remix-preview` converts other formats only a 24-bit BMP is accepted (`image.unreadable` otherwise). `remove KIND NAME` removes the entry by its schema `identity` field and deletes the files it brought when nothing else refers to them. A name already there is `item.exists`, one that is not `item.missing`.
- **The engine.** `explain` and `lock` (and `init`, to probe the disc) run `remix-engine` as `python3 -P -m remix_engine --work W --memory-max B COMMAND …` with `PYTHONPATH` at its root and `PYTHONNOUSERSITE`, `PYTHONDONTWRITEBYTECODE` and `PYTHONUTF8` set. It is found, first match wins, at `$REMIX_ENGINE` (a `.pyz` or a folder holding `remix_engine/`), `remix-engine.pyz` beside the binary, `../share/remix-builder/remix-engine.pyz`, then `engine/src` up the tree from the binary; `--version` must name `remix-engine` (`engine.protocol` otherwise). With none found `explain` and `lock` exit 1 with `engine.missing` naming the places tried. The engine's own `[code]` on its error line is kept when `errors/catalogue.toml` knows it.
- **`licences`.** `list [--files]` shows the base's components (from the kit's inventory, when there is a kit) and the remix's own, then with `--files` each file with its component, licence and source note. `declare PATH... [--component ID] [--licence L] [--copyright C] [--licence-file F] [--source URL|included] [--source-note T]` names files (a destination such as `Sunset/TOOL.EXE`, optionally behind `files/`), a folder of them, or a wallpaper by name; it creates or changes the component (`upsert_component`) and sets it on each path (`set_component_of`) in one transaction. With no `--component` it uses the one the paths already share, else an id made from the first path's first folder (or file stem); the journal always spells the id out. `undeclare PATH...` clears the component. `warnings` prints the `WARN-*` set and the not-legal-advice line and always exits 0. `sources` lists each source with its size, URL, SHA-256, state (`fetched`, `partial`, `missing`, `not-available`, or `local` for the remix folder) and whether it is included, then the total, what is left to download and the free space (the catalogue needs a kit: without one it is `kit.missing`, "run `remix build` once"). `include ID...|--all` and `exclude ID...` set `[sources] include`. `fetch [ID...|--all] [--yes]` is a streaming command (see [briefs/rust/README.md](briefs/rust/README.md) "The `--json` output"): it asks for consent on a terminal after listing every URL and size, refuses with `download.refused` under `--offline`, under `--json` without `--yes`, and with no terminal to ask on, and with `--json` ends with exactly one `done` (`built`, `failed` after an `error`, or `cancelled` with exit 130). `check [DIR]` runs the `LIC-*` checks on `DIR` (default `out/licences/`) with the kit's file listings when there is a kit, exits 1 when a check fails, and answers `licence.package` for a folder that is not a package.
- **`doctor`.** The engine and its `doctor --json` merged with the tools `engine.toml` pins (a newer version only warns), `/dev/kvm`, free space on the work folder's and the current folder's file systems against 18 GB (RMX-32), total memory and how a cap can be applied (`systemd-run`, else `prlimit`, else `none`). Exit 0 when ready, 3 when not.
- **Patterns.** `remix patterns` and `init` read the patterns embedded from `patterns/` at build time; `REMIX_PATTERNS` names a folder to read instead, for development and tests.
- **No `remix kit`.** Building a kit is `remix-engine kit`, an engine command (WP-RMX-2); `remix build` runs it when no kit is cached, and the CLI otherwise only consumes kits.

| Command | Built by |
|---|---|
| `doctor`, `patterns`, `init`, `set`, `unset`, `add`, `remove`, `explain`, `diff`, `lock`, `journal` | WP-RMX-5 (Rust workspace and the remix folder); the pattern files are WP-RMX-6's |
| `preview` | WP-RMX-8 (Preview and wallpaper conversion) |
| `licences` | WP-RMX-17 (Licence manager and packaged sources), over WP-RMX-4b's checker |
| `check`, `build`, `verify` | WP-RMX-7 (Build driver), over `remix-engine remix-iso` (WP-RMX-3), `remix-verify` (WP-RMX-9) and `remix-image` (WP-RMX-15) |

Tests in `crates/remix-cli/tests/` run the built binary: `cli.rs` holds the version line, every command in `--help`, the "not built yet" answers and the usage errors; `commands.rs` the commands that work, against the fake engine in `tests/fake-engine/` (a small `remix_engine` package that answers `--version`, `schema`, `probe`, `explain`, `lock` and `doctor` from fixtures, so the tests need `python3` and no real engine); `folder.rs` `init` plus 20 edits, the journal and its byte-identical replay.
