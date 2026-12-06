# WP-RMX-6 — Patterns

**Builder:** one Sonnet. **Estimate:** half a builder-day, plus an hour once the engine's `explain` exists. **Branch:** `feat/wp-rmx-6-patterns`. **Starts after:** WP-RMX-5 is merged (its `build.rs` embeds `patterns/*.toml`). **Runs beside:** WP-RMX-10, or any Rust package that does not touch `patterns/`. Read [README.md](README.md) first, then [docs/recipe-keys.md](../../recipe-keys.md) "Configuration patterns" whole.

## Finish line

- Six pattern files in `patterns/`, each a valid remix recipe plus a `[pattern]` table (`id`, `title`, `summary`, `needs`), each under 60 lines, each with the SPDX header and a one-line summary comment:
  - `afterglow.toml` — the identity remix: nothing set. The CI byte-identity gate uses it.
  - `dark.toml` — the Graphite scheme, the dark scenes only, desktop icons hidden.
  - `retro.toml` — the stock visual style with the Afterglow wallpapers kept, 800 × 600, 16 px desktop icons (contents are a planner's guess, RMX-24: say so in the summary comment).
  - `kiosk.toml` — one wallpaper, desktop icons hidden, stock desktop links removed, one program started at logon from `[[startup]]`; the trimmed variant is not here.
  - `quill-style.toml` — an app folder in `files/` with placeholder files, two shortcuts with icons, a wallpaper of its own, a program started at logon, a declared `[[components]]` entry for the app (Apache-2.0 OR MIT). This is the pattern Quill starts from; keep its keys to ones the `iso` target supports.
  - `minimal.toml` — `trim.profile = "base"`, one wallpaper, no samples, `needs = ["trim-on-disc"]`.
- **Keys from the schema only.** Every key must exist in `schema/recipe-schema.json` for the `remaster` base kind with `status` `stable`; no typography or Porchlight key (they are proposals). Scenes and scheme names are the Remaster's: ten schemes (Dusk, Ember, Aurora, Graphite, Indigo, dark and light) and the twenty wallpapers named in the fork's `SPEC.md` ("Twenty Afterglow wallpapers", `/mnt/games/afterglow-for-reactos/SPEC.md`), not the `rl` disc's list. The `extends` value is whatever the engine's schema names for the Remaster base (`base:remaster` is the proposal); use one constant and note it.
- Placeholder files for `quill-style` live in `patterns/quill-style/` (tiny text stand-ins and a 32 px `.ico`), and `remix init` copies them; if WP-RMX-5's `init` does not copy a pattern's folder, raise it with the lead rather than editing `remix-model`.
- `docs/recipe-keys.md` "Configuration patterns" updated to the Remaster's names; a decision row for the `retro` and `kiosk` contents and the identity pattern.

## Owns

`patterns/**`, `crates/remix-cli/tests/patterns.rs`.

## Must not touch

Any crate's source, `schema/`, `engine/`, `apps/`.

## Tests

- `crates/remix-cli/tests/patterns.rs`: for each pattern, `remix patterns --json` lists it with the right `available` and `reason`; `remix init` into a temporary folder succeeds (or fails with `pattern.needs` for `minimal`); every key in the folder's `remix.toml` is in the schema.
- When the engine's `explain` exists: a resolve test per pattern through the real engine, behind `#[ignore]` with a note that it needs `engine/` and Python 3.12, run once and reported. Goldens of the resolved recipes come with the engine's delta work, not here.

## Budgets

Each file under 60 lines.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-6/`: `remix patterns` output and one `remix.toml` per pattern after `init`. Not verified: any pattern built into a disc.
