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

The binary exists and every command above is in its table (`crates/remix-cli/src/commands.rs`), but none works yet (RMX-55):

- **Exit codes.** 0 success; 1 the command failed, including "not built yet"; 2 the command line was wrong (an unknown command or option, `--dir` without a folder, no command). When the commands work, 3 means `doctor` or `check` found a host problem a person must fix and 130 means cancelled (RMX-70).
- **Not built yet.** `remix NAME` prints `remix NAME: not built yet. WP-RMX-n (plain name) builds it; see docs/work-packages.md.` on standard error. With `--json` it prints one event-protocol `error` object on standard output instead: `{"v":1,"kind":"error","code":"not-built","command":"NAME","package":"WP-RMX-n","message":"remix NAME is not built yet"}` ([events.md](events.md)).
- **Help.** `remix --help` lists every command with its summary and says the tool is unofficial; `remix help NAME` and `remix NAME --help` give the command's usage and the package that builds it. `remix --version` prints `remix 0.0.0`.
- **Global options.** `--dir DIR` and `--json` may come before or after the command. A command's own arguments are accepted and ignored until its package defines them.
- **No `remix kit`.** Building a kit is `remix-engine kit`, an engine command (WP-RMX-2); `remix build` runs it when no kit is cached, and the CLI otherwise only consumes kits.

| Command | Built by |
|---|---|
| `doctor`, `patterns`, `init`, `set`, `unset`, `add`, `remove`, `explain`, `diff`, `lock`, `journal` | WP-RMX-5 (Rust workspace and the remix folder); the pattern files are WP-RMX-6's |
| `preview` | WP-RMX-8 (Preview and wallpaper conversion) |
| `licences` | WP-RMX-17 (Licence manager and packaged sources), over WP-RMX-4b's checker |
| `check`, `build`, `verify` | WP-RMX-7 (Build driver), over `remix-engine remix-iso` (WP-RMX-3), `remix-verify` (WP-RMX-9) and `remix-image` (WP-RMX-15) |

Tests in `crates/remix-cli/tests/cli.rs` run the built binary and hold this contract: the version line, every command in `--help`, every command's "not built yet" with its package, the JSON error, and the usage errors.
