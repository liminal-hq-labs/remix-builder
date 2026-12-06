# WP-RMX-4a — Licence inventory for the fork disc

Turn what the fork disc carries into `inventory.json`: every component, its licence, its texts, its source, and the paths it covers, so that every file on the disc and in `reactos.cab` belongs to exactly one component. Needs WP-RMX-18 merged; runs beside WP-RMX-1. Read `docs/briefs/engine/FORK-DISC.md`, `docs/briefs/engine/INTERFACES.md` and `docs/licences.md`.

## Why

The licence package is always written and the tool's own part always checked (`docs/licences.md`; the Rust checker `remix-licence` fails `LIC-UNKNOWN` when a shipped file has no component). `rl`'s inventory came from its own `licences.COMPONENTS`; the fork disc is a different product with different parts: ReactOS, Afterglow art rendered into ReactOS files, built Liminal HQ programs, the UI font, and the optional third-party files. The fork documents all of them (`docs/licences/README.md`, `assets/afterglow/*.toml`); this package turns them into data.

## Finish line

1. `inventory.py` builds the base inventory from: the disc's `disc-tree.json`, the `reactos.cab` listing (`cab-tree.json`; until WP-RMX-2 exists, list it here with `cabextract -l` and hash with `cabextract -p`), the disc's `LICENSES/` and `THIRD-PARTY.txt`, and — when given a fork checkout at the disc's commit (`--fork DIR`, read-only, read with `git -C DIR show COMMIT:PATH`, never a checkout or a write) — `assets/afterglow/art-provenance.json`, `savers.toml`, `apps.toml`, `fonts.toml`, `optional.toml` and `docs/licences/README.md`. Without a checkout it uses a component table committed in `engine/src/remix_engine/data/fork-components.toml`, valid for the proxy disc, and says so in the output (`"from": "table"`).
2. Components, at least: `reactos` (GPL-2.0-or-later and the others in `COPYING*`; texts `COPYING`, `COPYING.LIB`, `COPYING3`, `COPYING3.LIB`, `COPYING.ARM`; source the ReactOS commit `822e8647792a2c43f033e3e00ed273d59f163c7b`), `afterglow-fork` (the fork's own changes to ReactOS files, GPL-2.0-or-later as the module's, source the fork commit), `afterglow-themes` (art in ReactOS files, `Apache-2.0 OR MIT`, pin `09de123aefacfbc386892c415df2dec4f56a5929` or the checkout's), `afterglow-savers` (the six `AG*.SCR`, `Apache-2.0 OR MIT`, pin from `savers.toml`), `afterglow-porchlight` and `afterfetch` (only when the disc has them), `afterglow-ui-font` (`aglui*.ttf`, OFL-1.1, text `OFL.txt`), `wine-gecko` (MPL-2.0 and LGPL-2.1-or-later, the WineHQ source URL), `winevdm` (GPL-2.0, the otvdm repository; MinGW runtime DLLs as "not available to package", RMX-43), `droid` (Apache-2.0, `NOTICE_for_Droid_Font.txt`), `wine` (the Wine-derived DLLs inside ReactOS, LGPL-2.1-or-later, folded into `reactos` with a credit line if the fork does not separate them — say which you chose).
3. Paths: each component's `paths` globs over disc paths (`i386/**`, `reactos/system32/AGLOGON.SCR`) and installed paths (`C:/ReactOS/system32/AGLOGON.SCR`, from `cab-tree.json`'s `dir`). The art components cover the exact files `art-provenance.json` lists (each is also a ReactOS module file, so the art is listed as `afterglow-themes` with a `credits` line naming the module's licence). Overlaps are resolved by the `files` list (most specific wins), never by order.
4. `remix-engine inventory --kit KIT [--dir REMIX] --out FILE` writes INTERFACES.md's `inventory.json`; with `--dir` it adds the remix's `[[components]]` and lists every remix file, undeclared ones under `undeclared` as "Your files (licence not declared)".
5. **Coverage gate:** a function `coverage(inventory, disc_tree, cab_tree) -> list[str]` returns every path covered by none or by two components; the base inventory of the proxy disc returns an empty list.
6. Renderers for the notices WP-RMX-3 writes: `REMIX-README.txt` (what the remix is, "unofficial", "not made, endorsed or supported by the ReactOS Project" word for word, "not legal advice", where the source is), `REMIX-CHANGES.txt` (the remix's changes, from `explain`), and `SOURCE.txt` and `CREDITS.txt` for the package (`docs/licences.md`), with the three packaged-sources variants (all, some, none). ASCII, CRLF. Goldens for the proxy kit and the synthetic kit.
7. `docs/licences.md` updated for the fork base: the component list, `NOTICE.txt` replaced by the disc's `README-AFTERGLOW.txt` plus the remix's `REMIX-README.txt`, `CHANGES.txt` by `AFTERGLOW-CHANGES.txt` plus `REMIX-CHANGES.txt`, the stock NC wallpapers removed (none is on the fork disc), and the sources table's `reactos-liminal` row replaced by `afterglow-for-reactos` at the kit's commit.

## Owns

`engine/src/remix_engine/inventory.py`, `engine/src/remix_engine/notices.py`, `engine/src/remix_engine/data/fork-components.toml`, `engine/src/remix_engine/commands/inventory.py`, `engine/tests/test_inventory*.py`, `engine/tests/golden/notices/`, `docs/licences.md`.

## Must not touch

`recipe.py`, `schema.py`, `lockfile.py` (WP-RMX-1's; import its API), `cli.py`, `crates/` (the checker is WP-RMX-4b's and must stay independent of this code, RMX-35), `SPEC.md`, `docs/decisions.md`, the fork checkout (read with `git show` only).

## Budget

- The proxy disc's inventory in under 30 s, including hashing `reactos.cab`'s files once (cache the listing in the work folder by the cabinet's SHA-256).
- Extraction of `reactos.cab` goes to `$REMIX_WORK/extract/`, never `/tmp`; peak scratch about 400 MB.
- About 900 lines plus data.

## Tests

`cd engine && ulimit -v 4000000 && timeout 600 python3 -m pytest -q tests/test_inventory*.py`, ruff clean.

- Synthetic kit: a golden `inventory.json`; coverage empty; one test per overlap rule.
- A file added to the synthetic disc with no component appears in `coverage()`'s result (the `LIC-UNKNOWN` case the Rust checker will also catch).
- Remix additions: a declared component and an undeclared file; the undeclared one is listed and warns `WARN-UNDECLARED`.
- Notices goldens: byte-equal, CRLF, ASCII, the unofficial line word for word.
- Marked `disc`: the proxy disc's inventory has empty coverage problems and lists `winevdm`, `wine-gecko`, `droid`, `afterglow-savers`, `afterglow-ui-font`.

## Interfaces

**Exposes:** `inventory.json` exactly as INTERFACES.md (copied):

```json
{
  "schema": 1,
  "from": "checkout",
  "components": [{"id": "afterglow-savers", "name": "Afterglow screen savers", "origin": "afterglow-savers", "version": "c4d8a1fe0b6c0a82b0a80e385cab996c0e248fe0", "licence": "Apache-2.0 OR MIT", "licence_texts": ["LICENSE-APACHE", "LICENSE-MIT"], "copyright": "2026 Liminal HQ, Scott Morris", "source": "https://github.com/liminal-hq-labs/afterglow-savers/tree/c4d8a1fe0b6c0a82b0a80e385cab996c0e248fe0", "paths": ["reactos/system32/AG*.SCR", "C:/ReactOS/system32/AG*.SCR"], "credits": [], "declared": true}],
  "files": [{"path": "reactos/system32/AGLOGON.SCR", "component": "afterglow-savers"}],
  "undeclared": []
}
```

(`from` is `checkout` or `table`.) The Python API `inventory.base(kit_dir, fork=None) -> dict`, `inventory.with_remix(base, resolved) -> dict`, `inventory.coverage(...)`, and `notices.render_readme(...)`, `render_changes(...)`, `render_source(...)`, `render_credits(...)` returning `bytes`.

**Consumes:** `disc-tree.json` and the probe (WP-RMX-18); `recipe.load` (WP-RMX-1) for `--dir`.

## Estimate

1.5 builder-days.
