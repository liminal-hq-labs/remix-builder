# WP-RMX-R3 — Disc reading, schema, recipe and lock

Port the modules that read a disc and resolve a recipe, and the commands `probe`, `schema`, `explain` and `lock`, byte for byte. Needs WP-RMX-R1; runs beside R2 (its differential cases land once R2's harness does). Read [INTERFACES.md](../engine/INTERFACES.md) (`probe --json`, `schema --json`, `remix.lock.json`), `docs/recipe-keys.md`, `docs/trim.md`, and in `engine/src/remix_engine`: `inf.py`, `isoread.py`, `disctree.py`, `probe.py`, `schema.py`, `recipe.py`, `lockfile.py`, `commands/probe.py`, `commands/schema.py`, `commands/explain.py`, `commands/lock.py`, and `trim/resolve.py` and `trim/data.py` as far as `explain` needs them (read only; R4 and R5 own them).

## Finish line

1. `disc::inf` (INF reading: sections, lines, comments, quoting, UTF-16 with BOM as Python reads it), `disc::isoread` (`xorriso` extraction and listing, the primary volume descriptor and El Torito readers), `disc::disctree`, `disc::probe` (kind detection `afterglow-fork`, `rl-disc`, `unknown`; features; `shlex` parsing of `xorriso` output through `shell-words`).
2. `recipe::schema`: the key tables of `schema.py` as Rust data, in the same order, producing `schema --json` equal byte for byte to `engine/schema/recipe-schema.json`; `recipe::recipe` (reading `remix.toml` with `toml` 0.9, `extends`, merging, validation, refusals with the same codes and subjects, test-only keys, `needs` and `bases`); `recipe::lockfile` (`remix.sha256` over the canonical JSON of the resolved recipe minus `[base]` and default `trim.*` keys; `lock` and `lock --check` with `lock.drift` naming the first drift).
3. The commands `probe`, `schema`, `explain`, `lock`, replacing their stubs.
4. Differential cases (`crates/remix-engine/tests/diff/r3-*.toml`): every row for these commands in README's input table, on the synthetic and `rl` discs, `remixes/minimal`, `remixes/sunset`, every `patterns/*`, refused keys, a drifted lock, every trim profile, a malformed `remix.toml`, and TOML that is valid 1.1 but not 1.0 (Python refuses it, so Rust must too: pin `toml` 0.9 and check).
5. `remix-model`'s drift test (`the_embedded_schema_is_what_the_engine_prints`) runs the Rust binary when no Python is present, so it stops skipping on Windows (coordinate the one-line change with the lead; R2 owns `remix-cli`, not `remix-model`).

## Owns

`crates/remix-engine/src/disc/{inf,isoread,disctree,probe}.rs`, `src/recipe/{schema,recipe,lockfile}.rs`, `src/commands/{probe,schema,explain,lock}.rs`, `tests/diff/r3-*.toml`, the unit tests beside them.

## Must not touch

`lib.rs`, `cli.rs`, `Cargo.toml` (ask the lead), other packages' modules, `engine/`, `engine/schema/recipe-schema.json` (it is the target, not an output to change).

## Budget

About 2,800 lines. `schema --json` under 20 ms; `explain` on `quill-tryme` under 100 ms.

## Tests

Ported as Rust tests: `test_inf.py`, `test_isoread.py`, `test_probe.py` (the disc-marked one as `#[ignore]`), `test_recipe.py` (all parametrised cases), `test_recipe_lock.py`, `test_recipe_schema.py`, `test_pattern_quill.py`, `test_trim_resolve.py` where it tests `explain`'s output. Differential cases as above, passing in `Engine parity`. Locally: `probe`, `explain` and `lock` on the proxy disc and its kit, compared with the oracle.

## Evidence

The proxy-disc comparison log in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R3/`.

## Interfaces

**Exposes:** `Schema`, `Recipe`, `Resolved`, `Lock` types inside the crate for R4 and R5. **Consumes:** R1's core and host layer.

## Estimate

4 to 5 builder-days.
