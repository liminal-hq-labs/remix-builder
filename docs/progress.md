# Progress

A phase log, newest first. Each entry says what is done, what is not verified, the owner decisions waiting, and what is next, so a fresh agent can resume from this file, [work-packages.md](work-packages.md) and [decisions.md](decisions.md).

## 2026-12-06 — Waves 1 to 4 merged: the folder, the engine's recipe and kit, licences, the build driver

### Done

- **Engine.** WP-RMX-18 (package and fork probe), WP-RMX-1 (recipe keys, `schema`, `explain`, `lock`), WP-RMX-4a (licence inventory for the fork disc) and WP-RMX-2 (base kit): `remix-engine` now has `probe`, `doctor`, `schema`, `explain`, `lock`, `inventory` and `kit`, tested on a synthetic disc in CI and on the proxy disc locally (a kit of 620 KiB in 1.6 s; coverage clean on 1,320 disc and 1,108 cabinet files).
- **Rust.** WP-RMX-5 (the workspace, `remix-model`, `remix-events`, the folder commands), WP-RMX-4b (the licence checker), WP-RMX-8 (the preview crate, then `remix preview` and the conversion in `add wallpaper`), WP-RMX-6 (six patterns), WP-RMX-17 (`remix licences` and `remix-sources`) and WP-RMX-7 (`check`, `build`, `verify`). Every `remix` command works and none answers "not built yet". `remix-model` embeds the engine's committed schema, with a drift test on both sides.
- **Decisions.** Every row the packages left in `docs/briefs/*/…-DECISION-ROWS.md` is numbered in [decisions.md](decisions.md): RMX-79 to RMX-90 (WP-RMX-5 and 7, in their own blocks) and RMX-91 to RMX-152 (WP-RMX-18, 1, 4a, 2, 4b, 8, 6, 17, the preview wiring, the schema swap, and two of the orchestrator's calls). `SPEC.md`, `docs/engine.md`, `docs/cli.md`, `docs/README.md`, `README.md` and `AGENTS.md` describe what exists.

### Evidence

Each folder under `~/Documents/Liminal HQ/Remix builder/` has a `NOTES.md` saying what each capture shows and does not verify.

- `WP-RMX-18/`: `probe` on the proxy, the synthetic disc, an old `rl` disc and a text file; `doctor`; the proxy's size budget.
- `WP-RMX-1/`: `explain` of a remix and of one with refused keys, `lock` and `lock --check` with drift, the schema, the pytest run.
- `WP-RMX-4a/`: the inventory on the proxy (from the table and from a fork checkout), coverage, the rendered notices.
- `WP-RMX-2/`: `kit.json`, `base.json`, `sources.json` and the kit tar's listing from the proxy.
- `WP-RMX-4b/`: checker reports for a good package, three failures and the Microsoft warning.
- `WP-RMX-5/`: a transcript of the folder commands against the fake engine, the test patterns and a stand-in disc.
- `WP-RMX-6/`: `remix patterns` and the `remix.toml` that `init` makes from each of the five patterns that resolve (`minimal` waits for trim).
- `WP-RMX-8/`: the mock in all ten schemes, the wallpaper fits; `phase2/` the CLI's `remix preview` output and a converted JPEG.
- `WP-RMX-17/`: a `remix licences` transcript and a 1 GB fetch held in 5.7 MB of memory.
- `WP-RMX-7/`: a `--json` build transcript, the `out/` listing, a receipt, cancel honoured and cancel after the grace.

### Not verified

- **No remix disc exists.** `remix-iso`, `remix-verify` and `remix-image` are stubs; `check`, `build` and `verify` ran only against the fake engine, so no real build, test boot or `v86` image, and the 50 MB resident budget of a build, are measured.
- **`remix` against the real engine fails**: `remix` passes `--memory-max` before the engine command, and the engine does not accept it yet, so `explain`, `lock`, `check` and `build` end with `engine.failed` outside the tests (the fake engine takes the flag). `init` does not hit it.
- **`SOURCE.txt` and `source/` disagree** on packaged file names (RMX-111, RMX-143): `notices.py` names the URL's last part, `remix-sources` writes `<id>-<sha8>.<ext>`.
- **Guesses about the guest**: the registry value types for the desktop and mouse keys (RMX-103), the boot-name rule against FreeLoader (RMX-98), ReactOS's drawing of the converted BMP and the icons; real upstream URLs and HTTPS for `licences fetch`.
- **The app** beyond its window skeleton (WP-RMX-10 is running).

### Owner decisions waiting

New since the last entry; each has a default taken and a one-place swap. The earlier ones below still wait.

- OWNER DECISION: the limits for `image.*` and `install.*` | the engine's own ranges | `engine/src/remix_engine/schema.py` (RMX-97)
- OWNER DECISION: split `afterglow-fork`'s two licences into two components | one component | `engine/src/remix_engine/data/fork-components.toml` (RMX-108)
- OWNER DECISION: keep `kit --measure-sources` as the engine's one network path | keep it, opt-in | `commands/kit.py` and `kit.measure_sources` (RMX-121)
- OWNER DECISION: Microsoft files among the user's only warn | warn | `remix-licence` `warnings` to `checks` (RMX-123)
- OWNER DECISION: the preview's font | Afterglow UI | `FONT_BYTES` in `crates/remix-preview/src/mock.rs` (RMX-131)
- OWNER DECISION: what the `retro` pattern sets | `dusk-light`, tiled, 16 px icons, linear mouse | `patterns/retro.toml` (RMX-134)
- OWNER DECISION: what the `kiosk` pattern drops and shows | the three stock links, `Graphite`, a placeholder startup program | `patterns/kiosk.toml` (RMX-135)
- OWNER DECISION: may a script's `--json` imply download consent | no | `crates/remix-cli/src/cmd/licences/fetch.rs` (RMX-138)
- OWNER DECISION: show shortcuts in the mock when `desktop.hide_icons` is set | yes | `crates/remix-preview/src/mock.rs` (RMX-144)
- OWNER DECISION: convert a wallpaper with the folder's fit | yes | `crates/remix-cli/src/cmd/add/wallpaper.rs` (RMX-145)
- OWNER DECISION: add `identity` to the engine's schema or keep the Rust fallback | keep the fallback | `KeySpec::identity_field` (RMX-149)

### Next

- **The engine's `--memory-max`** as a small branch right after WP-RMX-3 merges (both touch `cli.py`), then a real `remix explain` and `lock` on the proxy.
- **`SOURCE.txt` names** read from `source/manifest.json` (RMX-111), in the same small engine branch or WP-RMX-3.
- **Wave 5:** WP-RMX-3 (Delta assembler `remix-iso`) and WP-RMX-10 (App shell and editing screens) are running; WP-RMX-19 part A (the `quill-tryme` pattern and `docs/quill.md`) can start beside them.
- **Wave 6:** WP-RMX-9 (Test boot `remix-verify`) after WP-RMX-3, with WP-RMX-7's real-engine evidence (an identity build on the proxy disc); WP-RMX-11 after WP-RMX-10.

## 2026-12-05 — Engine in this repository, the fork base and the Quill finish line (planning)

### Done

- **The owner's directives of 2026-12-05 are canonical.** `rl` is retired; the engine is `remix-engine`, standard-library Python in `engine/`, beside the Rust crates (RMX-61, RMX-62). The base is the Afterglow Remaster's disc, with the local proxy `afterglow-65534646.iso` until a fork release (RMX-63, resolving RMX-58). The finish line is packaging, ready for Quill's Try ReactOS page (RMX-75).
- **Two sets of briefs.** [briefs/engine/](briefs/engine/README.md) (WP-RMX-18, 1, 4a, 2, 3, 9, 15, 19, 20, with the fork-disc facts, the contract `INTERFACES.md`, the doc errata and open questions) and [briefs/rust/](briefs/rust/README.md) (WP-RMX-5, 8, 4b, 17, 7, 6, 10, 11, 12, 13). WP-RMX-18 has since merged.
- **Reconciled.** The Rust briefs now copy `INTERFACES.md` exactly; `INTERFACES.md` gained only real gaps (the `-P` invocation, `--events -`, exit 130, `--memory-max`, no network, the kit cache path, `identity` and `pattern`, `remix`'s own protocol additions, who writes the licence package). Every difference is listed in [briefs/RECONCILIATION.md](briefs/RECONCILIATION.md).
- **Decisions.** RMX-61 to RMX-78 reserved and written: the engine, Python here, the fork base, the second-cabinet and hive-INF delta, ten palettes, the typography and Porchlight keys behind kit features, scratch and per-builder target folders, the invocation and lookup, events on standard output, the event and exit contract, the embedded schema, wallpapers converted at `remix add`, the app's extra children, the licence-package split, Quill and the scope of WP-RMX-14, 15, 19 and 20, `[install]` on the `v86` image, the memory cap's method, and the packages now.
- **Plan.** [work-packages.md](work-packages.md) lists all packages with briefs, estimates and dependencies, and nine waves of at most three builders with no shared files. WP-RMX-15, 19 and 20 are in the plan; WP-RMX-14 (trim) is not needed for Quill and stays later.
- **Docs.** `SPEC.md`, `docs/cli.md`, `docs/events.md`, `AGENTS.md`, `CLAUDE.md`, `README.md`, `docs/README.md` and `engine.toml` describe `remix-engine` and the fork base.

### Not verified

- **Everything in the briefs about the fork's Setup:** that `remix.cab`, the hive INF's `HKCU` values, `remix.theme` and `RunOnce` work on a real install (WP-RMX-9 boots them); that the full install reaches the desktop in `v86` at 256 MB and how large its parts are (WP-RMX-19).
- **Every estimate and budget** in the briefs: planners' figures, not measurements.
- **The contract in use.** No Rust code calls the engine yet; `INTERFACES.md` is checked by reading, not by a test.
- **Older topic pages** still describe the `rl` disc in places: `docs/remix-model.md`, `recipe-keys.md`, `registry-values.md` and `licences.md` are rewritten by WP-RMX-1, 2, 3 and 4a; `docs/testing.md`, `packaging.md` and `app-screens.md` keep the corrections listed in [briefs/engine/DOC-ERRATA.md](briefs/engine/DOC-ERRATA.md) until their packages (WP-RMX-20, 13, 10) touch them. `SPEC.md` and `INTERFACES.md` win meanwhile.

### Owner decisions waiting

Each has a default taken and a one-place swap; the full list is in the rows named.

- OWNER DECISION: which disc is the base until a fork release | the proxy `afterglow-65534646.iso` | `[base]` in each folder (RMX-63)
- OWNER DECISION: build a fresh disc of the fork's head now (Porchlight, Afterfetch) | no; `welcome.tour` waits on the `porchlight` feature | the fork's `scripts/ci-build.sh`, then `remix-engine kit` (RMX-63)
- OWNER DECISION: a second cabinet and a hive INF rather than RMX-4's re-cab | yes | WP-RMX-3's `cabinet` stage (RMX-64)
- OWNER DECISION: adopt the typography and `welcome.tour` keys | adopted, behind kit features | WP-RMX-1's schema (RMX-66)
- OWNER DECISION: events on standard output | `--events -` | WP-RMX-7's spawn (RMX-69)
- OWNER DECISION: embed the schema | yes | `remix_model::schema` (RMX-71)
- OWNER DECISION: convert wallpapers at `remix add` in Rust | yes, 1024 × 768 fill | `src/cmd/add/wallpaper.rs` (RMX-72)
- OWNER DECISION: the app spawns `check`, `doctor` and `licences fetch` | yes | `apps/remix-app/src/child.rs` (RMX-73)
- OWNER DECISION: the notices on a remix disc | keep the fork's and add `REMIX-README.txt` and `REMIX-CHANGES.txt` | WP-RMX-4a's renderers (RMX-74)
- OWNER DECISION: trim before Quill | no, later | WP-RMX-14 (RMX-75)
- OWNER DECISION: the `v86` guest's memory | 256 MB | `[image] memory_mb` (RMX-75)
- OWNER DECISION: `[install]` answers on the `v86` image | allowed | WP-RMX-1's `test_only` rule (RMX-76)
- OWNER DECISION: the Windows MSI | a Liminal Installer descriptor only | `packaging/windows/installer/` (RMX-78)
- The open calls in [briefs/engine/OPEN-QUESTIONS.md](briefs/engine/OPEN-QUESTIONS.md) and [briefs/rust/OPEN-QUESTIONS.md](briefs/rust/OPEN-QUESTIONS.md) not named here keep their defaults; WP-RMX-18's requested rows (`briefs/engine/WP-RMX-18-DECISION-ROWS.md`) still need ids.

### Next

- **Wave 2, running:** WP-RMX-1 (Recipe keys, schema, explain and lock) and WP-RMX-8 (Preview and wallpaper conversion); add WP-RMX-5 (Rust workspace and the remix folder) as the third builder.
- **Then** waves 3 to 9 of [work-packages.md](work-packages.md): the licence inventory and checker with the build driver, the kit with the licence manager and patterns, the delta with the app shell and the Quill pattern, the test boot with the build screens, the `v86` image with the accessibility pass, the engine zipapp with the Quill end-to-end run, and packaging.
- **Lead setup:** the Lintel symlink for app worktrees (`briefs/rust/OPEN-QUESTIONS.md`), and ids for WP-RMX-18's rows.

## 2026-12-05 — Scaffold and specification (WP-RMX-0)

### Done

- **The repository.** `liminal-hq-labs/remix-builder`, private, made from `labs-template` and initialized with its script; merge commits only, squash and rebase merging off, branches deleted on merge, auto-merge allowed, issues and projects on, wiki and discussions off, read-only workflow token, topics, and Porchlight's labels plus `cli`, `app`, `licences` and `engine` (the retro-edition labels removed). The hero's flask is Afterglow rose and violet.
- **Three stacked pull requests:** [#1](https://github.com/liminal-hq-labs/remix-builder/pull/1) (template init, id registry, CI), [#2](https://github.com/liminal-hq-labs/remix-builder/pull/2) (Cargo workspace, CLI scaffold, app window) and [#3](https://github.com/liminal-hq-labs/remix-builder/pull/3) (specification and docs). Nothing is merged; the orchestrator merges.
- **Workspace.** `remix-model`, `remix-cli` (binary `remix`), `remix-licence`, `remix-preview` on Rust 1.98.0, holding only types and codes. Every command the plan names answers "not built yet" with its work package; `--json` gives an event-protocol error; tests run the binary.
- **App.** `apps/remix-app`, its own workspace on Lintel by local path, opens a window with Lintel's title bar, a heading, a lede and a status bar (RMX-1.2).
- **Docs.** `SPEC.md`, and the plan split into topic pages with a section map in [README.md](README.md): the model, recipe keys, registry values (with the typography and Porchlight proposals), the CLI, the event protocol, licences, the app's screens and strings, Lintel, packaging, testing and work packages. `docs/decisions.md` holds RMX-1 to RMX-44 from the plan's owner decisions with their defaults, RMX-1.1 and RMX-1.2 (own repository, the app's own workspace), RMX-5.1, RMX-45 to RMX-50 (typography, proposed) and RMX-51 to RMX-60.
- **CI.** Markdown, headers, banner, shell scripts, workflows, decision ids, format, clippy and tests, each its own job, gated by `CI result`. Pull requests are checked whatever their base, so stacked ones are too.

### Evidence

- `~/Documents/Liminal HQ/Remix builder/Scaffold/01-remix-app-window-xvfb.png`: the app's window on a private Xvfb display with the CPU renderer — Lintel's title bar with "Remix Builder" and three window buttons, the heading and lede, and the status bar's unofficial line. It does not show Wayland, a real desktop, the GPU backend, scaling or a screen reader.

### Not verified

- **Nothing works yet.** No command has behaviour; no remix, kit or disc was made. The plan's budgets (2 to 4 minutes a disc, 5 GB scratch, binary sizes) are its estimates.
- **The app** beyond one Xvfb frame: not on Wayland, a real GNOME or KDE session, Windows, the GPU backend or with a screen reader; not in CI (Lintel has no remote).
- **The typography and Porchlight proposals** against a built fork disc: the fork has no release, and how a delta adds registry values to the fork's disc is not designed (RMX-58).
- **Branch protection.** The ruleset that requires `CI result` (the siblings' "Default branch: CI result must pass") could not be created: the organisation's free plan has no rulesets for private repositories (HTTP 403). It is one `gh api -X POST repos/liminal-hq-labs/remix-builder/rulesets` call when the repository is public. Secret scanning is likewise a public-repository feature on this plan.
- **What the plan itself did not verify** still stands (its §12): re-cabbing `afterglow.cab` in a real Setup, `gcab -x` byte-exactness, a non-Dusk scheme applied at the first logon, renamed boot entries in FreeLoader, the WSL 2 and macOS engine paths, the packaged-source sizes, anything legal.

### Conflicts found between the plan, the brief and reality

- **Lintel is not stubs.** The brief and Lintel's own README say "mostly stubs"; its code and progress log show waves 1 to 7 and later packages built (chrome, form controls, menus with popups, lists, tree, progress, log view, dialogs, file picker, ribbon, About, a headless harness). The plan's gates for the app (after Lintel's waves 5 and 6) are met as far as the waves go ([lintel.md](lintel.md)).
- **Lintel has three gaps the plan did not list** (RMX-60): no way for an app to add its own message catalogue, no exported text adapter, and a winit patch every app must repeat. The tree view the plan listed as missing exists.
- **"Non-default workspace member" cannot work** with a path dependency CI does not have: Cargo loads every member's manifest. The app is its own workspace instead (RMX-1.2).
- **Which disc is the base** (RMX-58). The plan's delta is designed for the disc `rl` publishes. Since 2026-12-04 Afterglow's development is the source fork, whose disc has no `afterglow.cab`, `AGSETUP.CMD` or `rl` payload manifest, and the settings this brief asks remixes to write (typography, Porchlight) exist only in the fork.
- **Gamma and contrast are one value** (RMX-50). The brief lists `FontSmoothingGamma` and `FontSmoothingContrast`; the fork, like Windows, stores the contrast in `FontSmoothingGamma` and has no `FontSmoothingContrast`.
- **`AFTERGLOW_PORCHLIGHT` is a build switch**, which a delta cannot set; a remix uses the machine value `Autostart` = 0 the fork documents instead, and `off` waits for trim on the disc (RMX-59).
- **An ISO is released now.** `reactos-liminal` `v0.1.0-rc.3` (pre-release) carries the Afterglow ISO, which the plan assumed did not exist yet; no release carries a remix kit (RMX-5.1).
- **No `remix kit`.** The brief's list of subcommands included `kit`; the plan has `rl kit` in the engine and no `remix kit`, so the CLI has none (RMX-55).

### Owner decisions waiting

Each has a default taken; the owner can swap any of them in one place.

- OWNER DECISION: which Afterglow disc a remix starts from | `rl`'s published disc now; a fork base later as WP-RMX-18 | `[base]` gains a `kind`, and WP-RMX-18 moves ahead of WP-RMX-3 (RMX-58)
- OWNER DECISION: adopt the `[typography]` table | proposed as in [registry-values.md](registry-values.md), fork base only | that page and WP-RMX-1's schema (RMX-45 to RMX-50)
- OWNER DECISION: adopt the `welcome.tour` key | proposed, `menu` through `Autostart` = 0, `off` disabled until trim on the disc | [registry-values.md](registry-values.md) (RMX-59)
- OWNER DECISION: the repository's name | `remix-builder` | `gh repo rename` (RMX-1.1)
- OWNER DECISION: the app's binary name | `remix-builder` | `[[bin]] name` in `apps/remix-app/Cargo.toml` (RMX-54)
- OWNER DECISION: attach the remix kit to the next release once `rl kit` exists | yes | `reactos-liminal` `release.yml`, only on the owner's go (RMX-5.1, RMX-6)
- OWNER DECISION: the `rl` pin | `v0.1.0-rc.3` (`8cf8f62b`) | `engine.toml` (RMX-53)
- OWNER DECISION: making the repository public | private until the owner flips it; then add the ruleset and secret scanning | repository settings (RMX-1.1)
- RMX-2 to RMX-44 keep the defaults the plan's planner took on 2026-12-03 ([decisions.md](decisions.md)).

### Next

- **WP-RMX-5 (Rust workspace and the remix folder)** is the first real package: `remix-model`'s folder layout, ownership marker, safe paths (ported from `rl`'s `safepaths`), staged promotion and journal, `toml_edit` editing against a fixture schema, and the commands `init`, `patterns`, `set`, `unset`, `add`, `remove`, `explain`, `diff` (recipe part), `journal`, `lock` and `doctor`. Estimate: about 3 builder-days for one Sonnet builder, plus half a day of lead review; it does not wait for the engine, because it uses a fixture schema until `rl schema` exists.
- **Beside it:** WP-RMX-1 (Recipe keys for remixes) in `reactos-liminal`, so `rl schema --json` replaces the fixture; and either WP-RMX-8 (Preview and wallpaper conversion) or WP-RMX-4b (Licence package checker), which own separate crates.
- **Before WP-RMX-10 (App shell and editing screens):** raise RMX-60's two gaps with Lintel's lead (an app catalogue hook and an exported text adapter), and get the owner's answer on RMX-58, because a fork base changes what the Appearance and Boot screens offer.
- **When the repository goes public:** create the `CI result` ruleset and turn on secret scanning.
