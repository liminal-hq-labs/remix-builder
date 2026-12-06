# Schema swap decision rows

Integrated into docs/decisions.md as RMX-147 to RMX-150.

Rows for the lead to append to `docs/decisions.md` once ids are reserved (`scripts/next-id.sh RMX 4 SCHEMA-SWAP`). The ids are left as `RMX-?`. This builder was told not to touch `docs/decisions.md` or `SPEC.md`.

| Id | Decision | Default taken | Why |
|---|---|---|---|
| RMX-? | Where `remix-model` embeds the schema from (amends RMX-71) | `Schema::embedded` reads `engine/schema/recipe-schema.json` by `include_str!("../../../engine/schema/recipe-schema.json")`; there is no copy under the crate | The workspace is `publish = false` and `build.rs` already reads `patterns/` from outside the crate, so a copy would only add a second file to keep equal. Swap: the `include_str!` path in `crates/remix-model/src/schema.rs`, plus a copy and a test that compares it |
| RMX-? | The Rust drift check | `the_embedded_schema_is_what_the_engine_prints` in `remix-model` runs `python3 -P -m remix_engine schema --json` with `PYTHONPATH=engine/src` and compares it, as JSON, with the embedded file; it passes without Python 3 on the path. The engine's own `test_recipe_schema.py` compares bytes | The check runs in `cargo test` on every pull request wherever Python 3.12 is present, and does not depend on the engine's CLI flags |
| RMX-? | `identity` is missing from the schema document | `KeySpec::identity_field` returns the schema's `identity` when it has one, else `destination` for `files`, `id` for `components` and `name` for the rest | INTERFACES.md says each array-table key names its `identity`, but the committed schema carries none. OWNER DECISION: add `identity` to the engine's schema, or keep the Rust fallback; default: keep the fallback; swap: `KeySpec::identity_field` |
| RMX-? | Schema fields the model now reads | `under` (a `path` must be written `<under>/name`), `unavailable` (an enum value the engine does not offer yet is `key.unsupported`) and `needs_by_value` (a value that needs a kit feature, checked only when the kit's features are known). `when` is left to the engine | The editing screens and the CLI refuse early what the engine would refuse later, with the engine's own reason |
