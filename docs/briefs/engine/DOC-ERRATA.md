# Doc statements now wrong

Every statement in the repository's docs that the owner's directives of 2026-12-05 (the engine lives here, `rl` is retired, the base is the fork disc, Quill is the finish line) or the facts in [FORK-DISC.md](FORK-DISC.md) make wrong. The lead integrates the corrections; the brief named in the last column rewrites the topic page where it owns one. "Plan" means the remix builder plan of 2026-12-03.

## AGENTS.md and CLAUDE.md

| Where | Says | Now |
|---|---|---|
| AGENTS.md "Local tooling", **The engine** bullet | "The engine is `rl` from reactos-liminal at the tag and commit in `engine.toml`. Never edit `rl` from here: engine changes are that repository's pull requests" | The engine is `remix-engine` in `engine/` (Python, standard library, ruff and pytest); `rl` is read-only reference code to copy from |
| AGENTS.md "Local tooling", **Toolchain** | "the same pin as Lintel and `rl`'s `tools/afterfetch`" | Drop the `rl` reference; add Python 3.12+ and ruff for `engine/` |
| AGENTS.md "Architecture rules", **`rl` is the engine** | "Rust never re-implements recipe resolution… It reads `rl schema --json`, calls `rl explain`, `rl lock` and `rl remix-iso`" | The same rule with `remix-engine schema`, `explain`, `lock`, `remix-iso`, `remix-verify`, `remix-image` |
| AGENTS.md "Architecture rules", **The folder is the interface** | "never runs QEMU or `rl` itself" | "or the engine itself" |
| AGENTS.md "Architecture rules", **The checker is independent** | "checks the package `rl` writes" | "the package the engine writes" |
| AGENTS.md "Testing" | no Python commands | add `cd engine && ruff check . && ruff format --check . && ulimit -v 4000000 && timeout 600 python3 -m pytest -q` |
| AGENTS.md "Repository layout" | no `engine/`, `patterns/` or `docs/briefs/` | add them |
| CLAUDE.md "What this is" | "`rl` (reactos-liminal) is the engine, pinned in `engine.toml`" | the engine is `engine/` |
| CLAUDE.md "Rules to remember", **Architecture** | "`rl` is the engine and Rust never re-implements it" | the engine (`remix-engine`) |

## README.md and docs/README.md

| Where | Says | Now |
|---|---|---|
| README.md, second paragraph | "The heavy lifting is done by `rl`, the reactos-liminal engine; this repository is the front end around it" | This repository holds the engine and the front end |
| docs/README.md, `cli.md` and `events.md` rows | "the seam with `rl`", "between `rl`, `remix` and the app" | the engine |

## SPEC.md

| Where | Says | Now |
|---|---|---|
| Purpose | "Afterglow for ReactOS is an unofficial remaster of ReactOS 0.4.16, published as an installable disc… `rl` from reactos-liminal does the engine work" | The base is the Afterglow Remaster built from the fork; the engine is in this repository |
| Users and scenarios, Quill | "the `quill-style` pattern now; QAGRR on the later `v86` target" | `quill-tryme` on the `v86` target is the finish line (WP-RMX-19) |
| Non-goals | "A second implementation of `rl`'s recipe resolution, locks, cabinets or ISO writing (RMX-2)" | Obsolete: the engine is the one implementation; the rule is that Rust does not re-implement the engine |
| Non-goals, patched binaries | "the icon set, pointers, Start orb, logon banner, cold-boot colours, text-mode palette and boot logo come from the base disc (RMX-20)" | Still unchangeable, but because they are compiled into the fork's ReactOS build, not patched |
| Components, `rl` row | "The engine: resolves recipes, locks, writes cabinets and discs, runs QEMU. Gains `rl schema`, `rl kit`…" | A `remix-engine` row, `engine/` |
| The remix model, base kit | "`afterglow-remix-kit-vX.Y.Z.tar`… `kit.json`, `disc-tree.json`, the payload manifest, the disc's edits as data, the recipe chain…" | The fork kit of INTERFACES.md: `kit.json`, `disc-tree.json`, `cab-tree.json`, `base.json`, `inventory.json`, `sources.json`, `notices/` |
| The remix model, delta | "re-cabs `i386/afterglow.cab` and `afterglow.inf` (RMX-4), regenerates the first-logon files…, the live environment's settings" | Adds `remix.cab`, `remix.inf`, `remixreg.inf` and two `txtsetup.sif` lines, sets the theme in both `unattend.inf` files, a first-logon `REMIX.CMD` only when needed; the live registry is not changed |
| The remix model, which disc | "open (RMX-58)" | Resolved: the fork disc |
| The remix folder | "Large and regenerable files live in `rl`'s work folder (`$RL_WORK`, default `~/.cache/reactos-liminal`)" | `$REMIX_WORK`, default `~/.cache/remix-builder` |
| Recipe keys | "validated against `rl schema --json`"; the new and existing key lists; "`trim.*` (refused on the disc until RL-85.2 lifts)" | WP-RMX-1's table; every `rl` key (`iso.setup_theme`, `wallpapers.scenes`, `settings.*`, `sounds.*`, `trim.*`, `iso.live_wallpapers`, `iso.exclude_reg`, `regional.formats`, `boot.entry_name`) is refused |
| Recipe keys, `appearance.scheme` | "eight schemes, RMX-19" | Ten: Dusk, Ember, Aurora, Graphite, Indigo, each dark and light |
| Recipe keys, patterns | "`quill-style`" | `quill-tryme` (WP-RMX-19); `quill-style` folds into it or stays as the `iso` cousin |
| Registry values | "only through data the base disc already applies — the first logon's settings files and the live environment's `[AfterglowLive]` section"; typography and Porchlight "proposed… apply only to a fork base" | Through the hive INF `remixreg.inf` at install time; the fork is the base, so the proposals become WP-RMX-1's keys once the owner adopts them |
| The licence package | "`NOTICE.txt` and `CHANGES.txt` (byte-identical to the disc's)" | The disc's `README-AFTERGLOW.txt` and `AFTERGLOW-CHANGES.txt`, plus the remix's `REMIX-README.txt` and `REMIX-CHANGES.txt` |
| Event protocol | "`rl … --events FD` emits them" | `remix-engine … --events FD`; `artefact` carries `kind_of` |
| Safety | "refuses… `rl`'s work folder" | the engine's work folder |
| Settings and defaults | Base disc "`rl`'s published Afterglow disc"; Work folder "`$RL_WORK`"; Memory cap "`RLIMIT_AS` on Python" (still right) | Base disc: a fork disc by SHA-256 (the proxy until a release); `$REMIX_WORK` |
| Hosts | engine needs listed in packaging.md | see below |
| Status | "`rl`'s remix stages" do not exist; "The next package is WP-RMX-5" | the engine packages of `docs/briefs/engine/`, WP-RMX-18 first |

## docs/remix-model.md

| Where | Says | Now | Rewritten by |
|---|---|---|---|
| "What a remix is" | "Its recipe extends the recipe the published disc was built from" | The fork disc was built by CMake, not a recipe; a remix extends the kit's `base.json` defaults | WP-RMX-1 |
| "The base kit" | "the patched DLLs, the style, the wallpapers and the first-logon files are all inside `i386/afterglow.cab`"; the table (`afterglow.payload.json`, `disc-changes.json`, `recipes/`); "a developer builds one locally (`rl image`, then `rl iso`, then `rl kit`)" | The fork kit; a local disc from a RosBE build or CI artefact, then `remix-engine kit` | WP-RMX-2 |
| "How the delta is applied", steps 1 to 8 | `gcab -x` of `afterglow.cab`, `firstboot.build_agsetup`, `FLS1.INI` and `FLA1.INI`, `isotree.build_cabinet`, `agreg.inf` runs `AGSETUP.CMD`, `[AfterglowLive]`, `regtoinf`, `CHANGES.txt` section 7, `write_iso` with the pinned writer | WP-RMX-3's seven stages | WP-RMX-3 |
| "What a user cannot change", patched binaries | "Changing them needs the patchers and the golden disk… a non-Dusk scheme still shows Dusk for the half second before the logon and on the logon screen" | Compiled into the fork's build; whether the fork's logon screen follows the chosen palette is for WP-RMX-9 to observe | WP-RMX-3 |
| "What a user cannot change", root of the drive | "as the cabinet split already does" | the remix's own rule in WP-RMX-3 | WP-RMX-3 |
| "The remix folder", `out/` | no `v86/` | `out/v86/` for the `v86` target | lead |
| Preview | "colours of the chosen scheme read from Afterglow's `desktop/schemes/<scheme>.reg`" | from the kit's `.theme` files and the style's schemes | WP-RMX-8 (Rust) |
| Safety, memory | "QEMU's own guest is 768 MB, `install.memory_mb`" | `-m 768` for installs; the `v86` guest is `[image] memory_mb` (256) | WP-RMX-9 |
| Safety, network | "The first build that needs the base ISO and kit (about 455 MB plus the kit), the Afterglow tar or a savers tar" | The base ISO only (no release to download yet); no tar is fetched by a build | lead |

## docs/recipe-keys.md

Rewritten whole by WP-RMX-1. Wrong today: the "Status: exists" column (it means `rl`'s `recipe.py`); `iso.setup_theme`; `wallpapers.scenes` and its scene names (`graphite-dark-smooth`…); `settings.reg_switches` and `guest/reg/`; `regional.formats`; `sounds.*`; `trim.*` and RL-85.2; `boot.entry_name` and `FLA1.INI` (the installed entry is compiled in); `iso.live_wallpapers`; `iso.exclude_reg`; the lock "is `rl lock`'s document"; the pattern example (`scenes`, `reg_switches`); the pattern table's "Builds on the ISO target today" column; "Quill as a recipe" (QAGRR extends the compact recipe, the `v86` target runs `rl install`, `rl image`, `rl parts`, `rl manifest`).

## docs/registry-values.md

| Where | Says | Now |
|---|---|---|
| "How a remix reaches the registry", first bullet | the `rl` disc's `AGSETUP.CMD` and `[AfterglowLive]` | Gone |
| Second bullet | "How a delta remix adds values to that disc… is not designed yet. It is WP-RMX-18, behind the owner decision RMX-58" | Designed: `remixreg.inf` in `[HiveInfs.Install]` (FORK-DISC.md); RMX-58 resolved |
| After the bullets | "`rl schema` would refuse them for an `rl` base" | There is no `rl` base |
| Typography, "Not verified" | "that the default user hive is the right place on the fork's Setup path" | `HKCU` lines of a hive INF go to `.DEFAULT`, saved as the Default User hive (fork SHELL-25); still to be proven on a boot (WP-RMX-9) |
| Porchlight | "any of it on a built fork disc; the fork has no release yet" | Porchlight is on the fork's default branch (`apps.toml`, pin `75bb0765`) but on no local disc; `welcome.tour` needs the kit feature `porchlight` |

## docs/licences.md

| Where | Says | Now |
|---|---|---|
| Contents, `NOTICE.txt`, `CHANGES.txt` | "byte-identical to the disc's", "as `licences.py` writes today" | The fork disc's `README-AFTERGLOW.txt` and `AFTERGLOW-CHANGES.txt` plus the remix's own files |
| Contents, `LICENSES/` | "today's four (`GPL-2.0.txt`, `LGPL-2.1.txt`, `Apache-2.0.txt`, `MIT.txt`…)" | The fork disc's `LICENSES/` (`COPYING`, `COPYING.LIB`, `COPYING3`, `COPYING3.LIB`, `COPYING.ARM`, `CREDITS`, `THIRD-PARTY.txt`, `LICENSE-APACHE`, `LICENSE-MIT`, `OFL.txt`) |
| Contents, `SOURCE.txt` | "the reactos-liminal tag and commit" | the fork's commit |
| Contents, `CREDITS.txt` | "the stock ReactOS wallpapers, which stay on the disc inside `reactos.cab`… including the CC-BY-NC-3.0 ones" | No stock wallpaper is on the fork disc (`ENABLE_WALLPAPERS` off) |
| How it is generated | "`rl remix-iso` writes `inventory.json`… which `rl kit` writes from `licences.COMPONENTS`" | `remix-engine` from the fork's manifests (WP-RMX-4a) |
| Checks, `LIC-UNKNOWN` | "the base payload and `disc-tree.json`" | `disc-tree.json` and `cab-tree.json` |
| Checks, `LIC-CREDIT` | "Afterglow's, or the stock set in `reactos.cab`" | Afterglow's twenty and the user's |
| Warnings, `WARN-NONCOMMERCIAL` | "while non-commercial wallpapers are on the disc (they are inside `reactos.cab`)" | No such wallpaper on the fork disc: the warning can fire only on a user's own NC component |
| Sources table | `reactos-liminal` row; `afterglow` "`inputs.afterglow.tar_sha256` (already pinned)"; `afterglow-savers` "`builds.afterglow-savers.tar_sha256`" | `afterglow-for-reactos` at the kit's commit; the themes and savers pins from the fork's `art.toml` and `savers.toml`; add Porchlight and Afterfetch when present |
| The MinGW DLLs paragraph | "until reactos-liminal pins one" | until the fork pins a WineVDM commit |

## docs/events.md

| Where | Says | Now |
|---|---|---|
| Intro | "How `rl` tells `remix`… `rl` gains `--events` in WP-RMX-3 and WP-RMX-9" | the engine; also WP-RMX-15 |
| Transport | "`rl remix-iso … --events FD`" | `remix-engine remix-iso … --events FD` |
| Kinds, `log` `source` | "`rl`, `remix`, `qemu`" | `engine`, `remix`, `qemu` |
| Kinds, `artefact` | field `kind` (clashes with the event's own `kind`) | `kind_of` |
| Stage ids | nine stages, `of` 7 without the test boot | unchanged ids; plus `image_install`, `image_logon`, `image_normal`, `image_parts` |
| Error codes | `From` column says `rl` | `engine`; add `base.kind`, `kit.mismatch`, `key.unsupported`, `engine.missing`, `image.failed` |
| Cancelling | "`remix` forwards it to `rl`, which stops QEMU by confirmed identity (RL-82)" | forwards it to the engine, which does the same (the copied `vm.py`) |

## docs/cli.md

| Where | Says | Now |
|---|---|---|
| "Where it lives: the options, judged" | Option A "`rl` stays the engine" recommended; B "Port `rl` to Rust" rejected; C rejected | Superseded: a new Python engine in this repository; Rust stays the front end. Keep the table as history with a note |
| The seam | "`rl schema --json`… committed copy in `schema/recipe-schema.json`" | `remix-engine schema --json`; the copy at `engine/schema/recipe-schema.json` |
| Migration path | porting `rl` leaves to Rust | Not applicable while the engine is new |
| `remix doctor` line | "Python 3.12, `rl` at its pin, xorriso, gcab 1.6, the pinned ISO writer" | Python 3.12+, the engine (WP-RMX-20's lookup), xorriso, mkisofs or genisoimage, gcab, cabextract, mtools, QEMU, zstd |
| `remix init` | "`--base-release TAG`" | No release yet; `--base-iso FILE` only until a fork release exists |
| `remix build` | no target option | `--target v86` (or `remix.target`) writes `out/v86/` |
| "No `remix kit`" | "Building a kit is `rl kit`" | `remix-engine kit` |

## docs/packaging.md

| Where | Says | Now |
|---|---|---|
| Hosts table, engine column | "Python 3.12, `xorriso`, `gcab 1.6`, `genisoimage 1.1.11`… (docs/release.md)" | WP-RMX-20's `[tools]` list; `docs/release.md` is reactos-liminal's |
| macOS row | "`genisoimage` 1.1.11 and `gcab` availability unknown… which `rl doctor` reports" | `remix-engine doctor` |

## docs/work-packages.md

| Where | Says | Now |
|---|---|---|
| Intro | "or, for a Python package, to `reactos-liminal`'s `main`" | Every package lands here |
| "Where each package lands now" | the Python packages "change `rl` and land in reactos-liminal… moves its pin (`engine.toml`, RMX-53)" | All here; `engine.toml` describes the engine (WP-RMX-20) |
| Table, homes | WP-RMX-1, 4a, 2, 3, 9 "reactos-liminal (Python)"; WP-RMX-18 "the fork and here", "proposed (RMX-58)", "an owner decision" | All "here (Python)"; WP-RMX-18 first; add WP-RMX-19 and WP-RMX-20; WP-RMX-15 is no longer "later" |
| WP-RMX-1, 4a, 2, 3, 9 briefs | `recipe.py`, `lock.py`, `cli.py`, `iso.py`, `isotree.py`, `firstboot.py`, `licences.py`, `compare.py`, `vm.py`, `docs/release.md`, the trust work WP-RL-TRUST | Replaced by `docs/briefs/engine/` |
| WP-RMX-6 | "each resolving under `rl explain`" | `remix-engine explain` |
| WP-RMX-7 | "spawn `rl` with `--events`" | spawn the engine (WP-RMX-20's lookup) |
| WP-RMX-13 | "the engine bundle (the pinned `rl` source tarball checked by SHA-256)" | `remix-engine.pyz` |
| WP-RMX-15 | "The `v86` target and QAGRR as a remix", "later" | WP-RMX-15 brief and WP-RMX-19 |
| Order and parallelism | "`cli.py` is shared by WP-RMX-1, 2, 3, 4a and 9, so the Python packages run one after another"; the trust-work paragraph | WP-RMX-18 stubs every command so 1 and 4a can run together; no reactos-liminal coordination |
| The first demo | `--base-iso ~/.cache/reactos-liminal/dist/afterglow-remaster.iso` (an old-pipeline disc); `remix licences list` names "ReactOS Liminal"; `C:\ReactOS\notepad.exe` | The proxy fork disc; the fork's component names; Notepad's installed path on the fork to be checked by WP-RMX-9 |

## docs/testing.md

| Where | Says | Now |
|---|---|---|
| Schema drift | "`rl schema --json`", `schema/recipe-schema.json` | `remix-engine schema --json`, `engine/schema/recipe-schema.json` |
| Identity remix | "equal the base's except `CHANGES.txt` section 7 and the regenerated first-logon files" | WP-RMX-3's exact list |
| Python suite | "the 824 existing test functions still pass" | the engine's own suite; nothing of `rl`'s |
| Test boot | "`remix verify` on the `dark` pattern" | plus `quill-tryme` and the `v86` cold-boot check |

## docs/app-screens.md

| Where | Says | Now |
|---|---|---|
| Line 26 | "taken through the QEMU monitor, as `rl` does" | as the engine does |
| Line 35 | "`remix` forwards it to `rl`, whose `PrivateVm`… (RL-82, RL-82.1)… never calls `rl` directly" | the engine |
| Status bar mock (line 74) | "Base: Afterglow for ReactOS v0.2.0 (83e3f9b8…)" — `83e3f9b8` is the old-pipeline disc | a fork disc |
| Lines 563, 773 | "Saved in `~/.cache/reactos-liminal/`" | `~/.cache/remix-builder/` |
| Line 769 | "github.com/liminal-hq-labs/reactos-liminal" (as the source of the engine) | this repository |
| Appearance screen | eight schemes | ten |

## docs/decisions.md

Rows the lead supersedes or amends (new rows appended, old ones kept):

| Row | Says | Now |
|---|---|---|
| RMX-1, RMX-1.1 | "`rl` stays the engine and all new code is Rust" | The engine is new Python in this repository (owner, 2026-12-05) |
| RMX-2 | "`rl` (Python) stays the engine and gains `remix-iso`, `kit`, `schema` and `--events`; everything new is Rust" | The engine is `remix-engine`; Rust still never re-implements it |
| RMX-4 | "replace `afterglow.cab` and `afterglow.inf`; no third cabinet" | The fork disc has no `afterglow.cab`; the remix adds a second cabinet `remix.cab` beside `reactos.cab` (owner confirmation asked) |
| RMX-5, RMX-5.1 | the `rl` release `v0.1.0-rc.3` as the base | The proxy fork disc until a fork release |
| RMX-6 | the kit beside the ISO in reactos-liminal's `release.yml` | beside a fork release (`docs/release-kit.md`, WP-RMX-2) |
| RMX-9 | boot entry names, after "ReactOS's own entry naming" | the disc's names only; the installed entry is compiled in |
| RMX-11 | NC wallpapers "inside `reactos.cab`" | none on the fork disc |
| RMX-14 | trim waits for RL-85.2 | waits for WP-RMX-14 on the fork (the sibling `reactos.inf` makes it possible without touching `reactos.cab`) |
| RMX-19 | eight schemes | ten |
| RMX-20 | "patched DLLs come from the base disc" | compiled into the fork |
| RMX-21 | "`remix-run.reg`" | `[[startup]]` becomes `Run` lines in `remixreg.inf` |
| RMX-25 | `[settings.reg_switches]` over `guest/reg/` | replaced by named keys (WP-RMX-1) |
| RMX-31 | "`extends = "base:afterglow"`, resolved inside the base kit" | still, against `base.json`, with no recipe chain |
| RMX-36 | `[install]` on the test install CD only | also the `v86` image, which is not an installer (owner confirmation asked) |
| RMX-40 | ReactOS source as a commit tar | unchanged |
| RMX-43 | MinGW DLLs "until reactos-liminal pins a source" | until the fork pins WineVDM |
| RMX-53 | `engine.toml` pins `rl` `v0.1.0-rc.3` | obsolete; `engine.toml` describes the engine (WP-RMX-20) |
| RMX-58 | open, default `rl`'s disc | resolved: the fork disc (owner, 2026-12-05) |

## engine.toml and the code

- `engine.toml`: the whole `[rl]` table (WP-RMX-20 rewrites it).
- `crates/remix-cli/src/commands.rs`: `doctor`'s summary "rl at its pin" and `set`'s "checked against rl's schema" (WP-RMX-5 or WP-RMX-7).
