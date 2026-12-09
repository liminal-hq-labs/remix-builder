# Documentation

[SPEC.md](../SPEC.md) is the source of truth for behaviour; these pages hold the detail it points to.

| Page | What it holds |
|---|---|
| [remix-model.md](remix-model.md) | What a remix is, the base kit, how the delta is applied, what a remix can never change, the remix folder, the preview, safety |
| [recipe-keys.md](recipe-keys.md) | Every recipe key a remix can set, the configuration patterns, Quill as a recipe |
| [registry-values.md](registry-values.md) | How a remix reaches the registry, and the typography and Porchlight keys for the Afterglow fork's settings (adopted behind kit features, RMX-66) |
| [cli.md](cli.md) | The `remix` command line: the seam with the engine, every command, the contract |
| [engine.md](engine.md) | `remix-engine`: how to run it, its commands today, the work folder, the tools, developing it |
| [iso.md](iso.md) | The disc writer: how the remix disc is written the way the fork's build does, and read back |
| [trim.md](trim.md) | Trim on the disc: how groups are left off the installed system, the keys, the add-on rule, the audit, what was measured and booted |
| [v86.md](v86.md) | The `v86` image: `remix-image`, its two machines, COM1, the normal form, the parts and their size |
| [quill.md](quill.md) | `quill-contract/1`: what Quill runs, what it gets in `out/v86/`, the measured end-to-end run, the trim and the state size |
| [release-kit.md](release-kit.md) | How a fork release would carry the base kit |
| [events.md](events.md) | The JSON-lines event protocol between the engine, `remix` and the app, and the error codes |
| [briefs/engine/INTERFACES.md](briefs/engine/INTERFACES.md) | The contract between the engine, `remix`, the app and Quill: commands, events, the kit, the inventory, the lock, the payload manifest, the licence package, the `v86` output |
| [licences.md](licences.md) | The licence package, the checks that fail a build, the warnings that never do, the licence manager |
| [app-screens.md](app-screens.md) | The app's behaviour, then every screen and dialog with its strings |
| [app-glossary.md](app-glossary.md) | The words the app uses and the internal words it does not |
| [lintel.md](lintel.md) | Lintel's real state, how the app depends on it, and its gaps |
| [packaging.md](packaging.md) | Hosts, the CLI bundle, the Linux app packages and the AppImage, the Windows descriptor, and the plan's reconciliation with the toolkit plan |
| [testing.md](testing.md) | The CI gates the plan sets, and where each runs today |
| [ci-image.md](ci-image.md) | The repository's own CI image: what is in it, how it is published, how to bump and roll back the pin |
| [work-packages.md](work-packages.md) | WP-RMX-0 to WP-RMX-20: order, waves, status, the first demo and the Quill demo |
| [briefs/](briefs/RECONCILIATION.md) | Each package's whole brief, engine and Rust, and how the two sides' contracts were reconciled |
| [decisions.md](decisions.md) | Every `RMX-n` decision and proposal, with defaults and where to swap |
| [progress.md](progress.md) | Phase log, newest first |
| [new-project.md](new-project.md) | The Labs template's checklist for a new project |

## Where the plan's sections went

These pages were written from the remix builder plan of 2026-12-03, which stays outside the repository in `~/Documents/Liminal HQ/Remix builder/` with `OWNER DECISIONS.md` and `SCREENS.md`. Numbers such as 3.3 or §2.1 in these pages are the plan's sections:

| Plan section | Now in |
|---|---|
| §1.1 to §1.3, §1.5 (the model, the kit, the delta, what cannot change) | [remix-model.md](remix-model.md) |
| §1.4 (what a user can change) | [recipe-keys.md](recipe-keys.md) |
| §2.1, §2.2 (where the CLI lives, its commands) | [cli.md](cli.md) |
| §2.3 (patterns) | [recipe-keys.md](recipe-keys.md) |
| §2.4 (the remix folder) | [remix-model.md](remix-model.md) |
| §3 (licences) | [licences.md](licences.md) |
| §4 and `SCREENS.md` (the app) | [app-screens.md](app-screens.md) |
| §5, §6 (preview, safety) | [remix-model.md](remix-model.md) |
| §7, §7a (packaging, the toolkit plan) | [packaging.md](packaging.md), and Lintel's real state in [lintel.md](lintel.md) |
| §8 (CI gates) | [testing.md](testing.md) |
| §9, §11 (work packages, the first demo) | [work-packages.md](work-packages.md) |
| §10 (Quill) | [recipe-keys.md](recipe-keys.md); superseded by WP-RMX-19 ([briefs/engine/WP-RMX-19.md](briefs/engine/WP-RMX-19.md)) |
| §12 (what the plan does not verify) | [progress.md](progress.md) |
| `OWNER DECISIONS.md` | [decisions.md](decisions.md), RMX-1 to RMX-44 |
