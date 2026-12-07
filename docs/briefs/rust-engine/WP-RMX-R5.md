# WP-RMX-R5 — `remix-iso`: the ISO writer, the remix cabinet, the delta and trim

Port the remix disc build so `remix-iso` writes the same stage, the same `remix.cab`, the same payload manifest and, with the same writer, the same ISO bytes as Python. Needs WP-RMX-R4 merged. Read `docs/iso.md`, `docs/trim.md`, `docs/registry-values.md`, [INTERFACES.md](../engine/INTERFACES.md) (the payload manifest, the first-logon log, the licence package), and `isowrite.py`, `cab.py` (the writing half), `delta/*.py`, `trim/{apply,filter,resolve,lnk_read}.py`, `commands/remix_iso.py`.

## Finish line

1. `disc::isowrite`: writer detection (`mkisofs` 3.x as cdrtools, anything else as `genisoimage`, deduplicated by real path), the exact command line per writer, the path list and sort file in byte order of names with the boot files' pinned weights, `fix_times`, `fix_descriptor_dates`, `fix_record_dates`, the hybrid MBR, `check_tree_names` (FreeLoader's 32-byte limit), the read-back against the plan, and the `.part` file moved into place only after it. `TZ=UTC` in the writer's environment. The path spelling handed to the writer on Windows follows WP-RMX-R0's finding.
2. `disc::cab_write`: `check_members`, `gcab -c -z` with fixed times, `TZ=UTC`, sorted by `str.casefold` (ASCII-checked names, so ASCII folding), and `remix.inf` text with CRLF and its quoting rules.
3. `delta::*`: `plan`, `build` (the stage copied from the cached extraction with hard links and a plain copy where a link cannot be made; no `cp` subprocess), `edits` (`txtsetup.sif`, `unattend.inf`, `freeldr.ini`), `firstlogon` (`REMIX.CMD` byte for byte against `fixtures/delta/REMIX.CMD.golden`), `hiveinf`, `regtoinf` (the `.reg` reader, its unescape done without back-references), `lnk`, `payload` (the manifest), `theme` (`remix.theme` against its golden).
4. `recipe::trim_{resolve,apply,filter}`, `recipe::lnk_read`: the look-behind and look-ahead patterns of `filter.py` and `apply.py` rewritten as explicit, case-insensitive edge checks with the same `_EDGE` set; `csv` lines read by the R4 reader.
5. `remix-iso --dir --kit --out [--install-cd] [--events FD]`: the seven stages with the same ids, numbers, titles, progress and artefact events; the stage folder's every file; refusals with the same codes.
6. Differential cases `r5-*.toml`: `minimal`, `sunset`, a trimmed remix, a remix with every key, each with and without `--install-cd`, each comparing the event lines, the whole stage tree and the ISO's bytes (same host, same writer). Locally with the proxy disc: `quill-tryme` and a `compact` trim.

## Owns

`src/disc/{isowrite,cab_write}.rs`, `src/delta/*.rs`, `src/recipe/{trim_resolve,trim_apply,trim_filter,lnk_read}.rs`, `src/commands/remix_iso.rs`, `tests/diff/r5-*.toml`.

## Must not touch

`lib.rs`, `cli.rs`, `Cargo.toml`, `disc/cab.rs` (R4's; call it), `engine/`, the goldens under `engine/tests/` (read in place).

## Budget

About 3,800 lines. `remix-iso` on the proxy disc within 10 % of Python's wall time and under the 3 GiB cap; the stage uses hard links so it costs no second copy of the disc.

## Tests

Ported: `test_isowrite.py` (argv and version parsing as unit tests, the rest as cases), `test_delta_plan.py` (byte goldens, the `TZ=Asia/Tokyo` case kept: output must not depend on the local zone), `test_delta_build.py` (the `RLIMIT_AS` parts Linux only), `test_trim_build.py`, `test_trim_filter.py`, `test_trim_resolve.py`, the `.lnk` cases of `test_trim_verify.py`. As `#[ignore]` with the proxy disc: `test_delta_disc.py`, `test_trim_disc.py`.

## Evidence

The proxy-disc ISO SHA-256 from both engines with cdrtools `mkisofs` 3.02a09 on this machine, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R5/`; what it does not show (another writer, another host).

## Interfaces

**Exposes:** the stage layout and payload manifest R6 and R7 read. **Consumes:** R3's recipe, R4's kit, cabinet reader and notices.

## Estimate

6 to 8 builder-days. The largest package; if it runs long, the lead splits off trim (`trim_*`, `lnk_read`) as R5b after the plain delta passes.
