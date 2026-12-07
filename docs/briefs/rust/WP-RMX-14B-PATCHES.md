# WP-RMX-14b: changes the lead or the engine still has to make

Integrated: `SPEC.md`'s `minimal` line, RMX-14 and RMX-136 are amended and the rows are in docs/decisions.md; the two engine items are follow-ups in docs/progress.md.

## For the lead (files this package did not touch)

- `SPEC.md` line 62 still says `minimal` "needs a trimmed disc, so `init` refuses it with `pattern.needs` today". It is now made by `init`.
- `docs/decisions.md`: append the rows of [WP-RMX-14B-DECISION-ROWS.md](WP-RMX-14B-DECISION-ROWS.md) (reserve ids first). RMX-14's "Swap" and RMX-136's text ("no `trim.*` key until WP-RMX-14, so `init` refuses it") are done and can be marked so.
- `docs/progress.md` and `docs/work-packages.md` are untouched.

## For the engine

- Nothing blocks. Two small things would let the app say less itself: a `reason` field on a schema `trim` group that stays on the `iso` target (the app writes its own short sentence from the add-on rule), and a `trim.files` element check in `remix set` (`remix-model` does not apply a list key's `pattern` or `max` to its elements; the engine refuses at build).
- `kit.features`: the groups' `needs` are `optional-gecko`, `optional-droid` and `optional-winevdm`. With no kit cached the app takes them as met and says they are checked at build; with one, a group the kit lacks is off with the feature's name. Neither case was drawn against a real kit.

## Applied here, because it was needed

- `crates/remix-model/src/value.rs`: a list key's elements were checked without the key's `choices`, so `remix set trim.remove games` was refused ("it must be one of ."). Fixed, with a test.
- `crates/remix-model/tests/fixtures/patterns/trim.toml` and the tests that used it as "a pattern the base cannot meet": `pattern.needs` cannot be raised without a kit any more, so the CLI and folder tests that asserted it were removed; the kit-feature case stays in `patterns.rs`'s unit test.
