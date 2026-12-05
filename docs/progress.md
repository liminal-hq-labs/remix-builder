# Progress

A phase log, newest first. Each entry says what is done, what is not verified, the owner decisions waiting, and what is next, so a fresh agent can resume from this file, [work-packages.md](work-packages.md) and [decisions.md](decisions.md).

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
