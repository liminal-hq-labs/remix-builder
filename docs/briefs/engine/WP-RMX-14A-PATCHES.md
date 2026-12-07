# WP-RMX-14a: changes the lead or WP-RMX-14b still has to make

Integrated: the items for WP-RMX-14b are applied by it (RMX-279 to RMX-285) apart from S9's report reader (RMX-285); the rows are in docs/decisions.md and `SPEC.md` has a trim section.

## Applied here, in `crates/`, because they were trivial

- `crates/remix-events/src/catalogue.rs`: the test's `CODES` list gains `trim.unknown`, `trim.protected`, `trim.needed` and `trim.dangling`, because `errors/catalogue.toml` has four new entries and the test counts them.
- `crates/remix-cli/tests/golden/init.json`: `schema_sha256` follows the regenerated `engine/schema/recipe-schema.json` (rewritten with `RMX_UPDATE_GOLDEN=1`; nothing else in any golden changed).
- `crates/remix-cli/tests/patterns.rs`: `every_key_a_pattern_sets_is_in_the_schema` no longer lists `trim` among the refused keys, because `quill-tryme` now sets `[trim] profile` and `trim.*` is a real key. `trim.extra` is the refused one.

`cargo test -p remix-model`, `-p remix-events` and `-p remix-cli` pass with these (run with `CARGO_TARGET_DIR` under scratch, `ulimit -v 4000000`).

## For WP-RMX-14b

- `crates/remix-model/src/patterns.rs`: `UNSUPPORTED_NEEDS` becomes empty, `trim-on-disc` is met on any `afterglow-fork` base, and `remix init --pattern minimal` works. Then `crates/remix-cli/tests/patterns.rs` (`minimal_is_refused_until_the_disc_can_be_trimmed`, the `minimal` branches of the listing test and `IDS.into_iter().filter(|id| *id != "minimal")`) and `crates/remix-cli/tests/golden/patterns.json` change with it.
- `apps/remix-app/src/screens/trim.rs`, its i18n keys and `docs/app-screens.md` S5: Full and Compact, "Also remove" and "Keep" checklists from the schema's top-level `trim` object (`profiles`, `groups` with `title`, `summary`, `needs`, `addon`, `installed_bytes`, `parts_bytes`), `addon` groups off on the `iso` target with the explain line as the reason, `trim.files` shown as a count. The words for each target come from `remix explain` (`trim.profile`'s sentence); the engine's explain line for the `iso` target is "Browser engine (Wine Gecko) stays on this disc: …".
- `remix verify`'s report has a new `trim` object when the payload has `install.trim` ([INTERFACES.md](INTERFACES.md)); the app can show it.

## For the lead

- `SPEC.md` has no trim section yet: the behaviour is in `docs/trim.md`, `docs/recipe-keys.md`, `docs/iso.md`, `docs/licences.md` and `docs/briefs/engine/INTERFACES.md`. It was left alone on instruction.
- `docs/decisions.md`: append the rows of [WP-RMX-14A-DECISION-ROWS.md](WP-RMX-14A-DECISION-ROWS.md), and flip `docs/ids/RMX-236-249-wp-rmx-14a.toml` to "in use".
- `docs/progress.md` and `docs/work-packages.md` are untouched.
- The fork change (`OfferAddons`) is described in `docs/trim.md` and `TRIM-RESEARCH.md`; nothing was changed in the fork.
