# WP-RMX-6 — Patterns

**Builder:** one Sonnet. **Estimate:** half a builder-day. **Branch:** `feat/wp-rmx-6-patterns`. **Starts after:** WP-RMX-5 is merged (its `build.rs` embeds `patterns/*.toml`) and WP-RMX-1 (the engine's keys and `explain`). **Runs beside:** WP-RMX-10, or any Rust package that does not touch `patterns/`. Read [README.md](README.md) first, then [../engine/WP-RMX-1.md](../engine/WP-RMX-1.md) "The keys" (the only keys a pattern may use) and [docs/recipe-keys.md](../../recipe-keys.md) "Configuration patterns".

## Finish line

- Six pattern files in `patterns/` (`quill-tryme.toml` is WP-RMX-19's, not this package's), each a valid remix recipe plus a `[pattern]` table (`id`, `title`, `summary`, `needs`), each under 60 lines, each with the SPDX header and a one-line summary comment:
  - `afterglow.toml` — the identity remix: nothing set. The CI byte-identity gate uses it.
  - `dark.toml` — the Graphite scheme (`graphite`), desktop icons hidden.
  - `retro.toml` — a light palette, a tiled wallpaper fit, 16 px desktop icons, linear mouse (contents are a planner's guess, RMX-24: say so in the summary comment; the fork has no key for the stock style or the screen size).
  - `kiosk.toml` — one wallpaper, desktop icons hidden, stock desktop links removed, one program started at logon from `[[startup]]`; the trimmed variant is not here.
  - `quill-style.toml` — an app folder in `files/` with placeholder files, two shortcuts with icons, a wallpaper of its own, a program started at logon, a declared `[[components]]` entry for the app (Apache-2.0 OR MIT). This is the pattern Quill starts from; keep its keys to ones the `iso` target supports; it is the `iso` cousin of WP-RMX-19's `quill-tryme`.
  - `minimal.toml` — one wallpaper, stock desktop links removed, `needs = ["trim-on-disc"]` in its `[pattern]` table (no `trim.*` key: the engine refuses it until WP-RMX-14).
- **Keys from the schema only.** Every key must exist in `engine/schema/recipe-schema.json` for the `afterglow-fork` base kind; no key with a `needs` the proxy disc lacks (`welcome.tour` needs `porchlight`), and none of the refused `rl` keys (`iso.setup_theme`, `wallpapers.scenes`, `settings.*`, `sounds.*`, `trim.*`, `regional.formats`, `boot.entry_name`). Scheme and wallpaper names are the Remaster's: ten schemes (Dusk, Ember, Aurora, Graphite, Indigo, dark and light) and the twenty wallpapers of the kit's `base.json`. Every pattern has `[recipe] extends = "base:afterglow"` and `[base] kind = "afterglow-fork"`.
- Placeholder files for `quill-style` live in `patterns/quill-style/` (tiny text stand-ins and a 32 px `.ico`), and `remix init` copies them; if WP-RMX-5's `init` does not copy a pattern's folder, raise it with the lead rather than editing `remix-model`.
- `docs/recipe-keys.md` "Configuration patterns" updated to the Remaster's names; a decision row for the `retro` and `kiosk` contents and the identity pattern.

## Owns

`patterns/**`, `crates/remix-cli/tests/patterns.rs`.

## Must not touch

Any crate's source, `engine/`, `patterns/quill-tryme.toml` and `patterns/quill-tryme/` (WP-RMX-19), `apps/`.

## Tests

- `crates/remix-cli/tests/patterns.rs`: for each pattern, `remix patterns --json` lists it with the right `available` and `reason`; `remix init` into a temporary folder succeeds (or fails with `pattern.needs` for `minimal`); every key in the folder's `remix.toml` is in the schema.
- A resolve test per pattern through the real engine (`remix explain --json` with no kit; only `unchecked_needs` allowed), behind `#[ignore]` with a note that it needs `engine/` and Python 3.12, run once and reported. Goldens of the resolved recipes come with the engine's delta work, not here.

## Budgets

Each file under 60 lines.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-6/`: `remix patterns` output and one `remix.toml` per pattern after `init`. Not verified: any pattern built into a disc.
