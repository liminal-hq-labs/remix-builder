# WP-RMX-R4 — Kit, inventory, notices and trim data

Port `kit` and `inventory` with everything they write, so a kit made by Rust has the same SHA-256 as one made by Python. Needs WP-RMX-R3 merged. Read [INTERFACES.md](../engine/INTERFACES.md) ("The kit", `inventory.json`, "The licence package"), `docs/licences.md`, and `kit.py`, `cab.py` (the reading half and `tool_version`), `inventory.py`, `notices.py`, `trim/data.py`, `data/fork-components.toml`, `data/trim/*.toml`, `commands/kit.py`, `commands/inventory.py`.

## Finish line

1. `kit::ustar`: a hand-written USTAR writer that reproduces Python's `tarfile` (`format=USTAR_FORMAT`): name and prefix split, mode `0644` files and `0755` directories as octal `"%07o\0"`, uid, gid and mtime `0`, empty uname and gname, size and mtime as Python writes them, checksum as six octal digits, NUL and a space, `ustar\0` and `00`, device fields as Python writes them, two zero blocks and padding to a 10,240-byte record. The `tar` crate is used only to read. A test builds the `kit-min` members with both and compares bytes.
2. `disc::cab` (reading): `cabextract -l`/`-p` parsing, pairing with `[SourceFiles]`, `cab-tree.json`; `tool_version` for `doctor` and `kit.json`.
3. `kit::kit`: every file of the kit (`kit.json`, `disc-tree.json`, `cab-tree.json`, `base.json`, `inventory.json`, `sources.json`, `notices/`, `SHA256SUMS`), `--fork` and `--fork-commit` with `git show` (`fork.checked`), reading a kit back with its sums checked (`kit.mismatch`), and `--measure-sources` (the engine's one network path, asked first; `ureq` as `remix-sources` configures it, and `--yes`; reading the answer from standard input).
4. `kit::inventory` and `kit::notices`: `inventory.json` (`from` `checkout` or `table`, the globs, `files` only for overlaps, `undeclared`), the `LIC-UNKNOWN` rule, and `REMIX-README.txt`, `REMIX-CHANGES.txt`, `SOURCE.txt`, `CREDITS.txt` with Python's wrapping (`textwrap` rules ported, not approximated), CRLF and `NFKD` folding through `unicode-normalization`.
5. `recipe::trim_data`: the trim data files read with `include_str!` from `engine/src/remix_engine/data/trim/` (moved in R9), the `data_sha256` exactly as Python computes it, `fnmatch` semantics ported.
6. The `kit` and `inventory` commands, replacing their stubs. Differential cases `r4-*.toml`: kits with and without `--fork`, a bad commit, a damaged kit, inventory of the kit alone and with `sunset`, and the golden `inventory-synthetic.json`.

## Owns

`src/kit/{ustar,kit,inventory,notices}.rs`, `src/disc/cab.rs` (the reading functions; R5 adds the writing half in a separate file `src/disc/cab_write.rs`), `src/recipe/trim_data.rs`, `src/commands/{kit,inventory}.rs`, `tests/diff/r4-*.toml`.

## Must not touch

`lib.rs`, `cli.rs`, `Cargo.toml`, R3's and R5's files, `engine/`, `crates/remix-model`, `crates/remix-licence`.

## Budget

About 2,500 lines. `kit` on the proxy disc within 10 % of Python's time; memory under the 3 GiB cap.

## Tests

Ported: `test_kit.py` (the standard-input patch becomes an injected reader), `test_kit_support.py`'s helpers into the testkit, `test_inventory.py`, `test_inventory_notices.py` (the byte goldens read in place), `test_trim_data.py`. As `#[ignore]` with the proxy disc: `test_kit_disc.py`, `test_inventory_disc.py`, plus a check that the Rust kit of the proxy disc has the SHA-256 of `/mnt/games/scratch/remix-builder/kits/afterglow-65534646-kit.tar` when made with the same tools and flags.

## Evidence

The two kits' SHA-256s from each engine on this machine in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R4/`.

## Interfaces

**Exposes:** `Kit` (read and write), `Inventory`, the notice renderers, `TrimData`. **Consumes:** R3's recipe and INF reader.

## Estimate

4 to 5 builder-days.
