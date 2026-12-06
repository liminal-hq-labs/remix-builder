# WP-RMX-18 — Engine package and fork base probe

**Moves first.** Every other engine package builds on what this one lays down: the Python package, its CI, the copied leaf modules, the event writer, and `remix-engine probe`, which says what a disc is and lists it. Read `docs/briefs/engine/FORK-DISC.md` and `docs/briefs/engine/INTERFACES.md` before starting.

## Why

The owner retired `rl` (reactos-liminal) as the engine and made this repository the home of the whole builder. The remix base is now the Afterglow Remaster built from the fork, whose disc has no `afterglow.cab`, `AGSETUP.CMD` or payload manifest. Before anything can be remixed, the engine has to exist and has to recognize, list and guard that disc.

## Finish line

1. `engine/` is a Python package, `remix-engine`, standard library only, `requires-python = ">=3.12"`, layout `engine/src/remix_engine/`, tests in `engine/tests/`, dev extras `ruff` and `pytest`, a console script `remix-engine = "remix_engine.cli:main"`, and `PYTHONPATH=engine/src python3 -P -m remix_engine` working (INTERFACES.md "Runs as"; `-I` would ignore `PYTHONPATH`).
2. `cli.py` holds the whole command table of INTERFACES.md (`probe`, `doctor`, `schema`, `explain`, `lock`, `inventory`, `kit`, `remix-iso`, `remix-verify`, `remix-image`), each command in `commands/NAME.py`; every command but `probe` and `doctor` exits 1 with `remix-engine NAME: not built yet (WP-RMX-n)`. Usage errors exit 2. `--version` prints `remix-engine 0.1.0`. `--work DIR` and `$REMIX_WORK` choose the work folder (default `~/.cache/remix-builder`), refused inside a git checkout.
3. Copied from `~/source/liminal-hq-labs/reactos-liminal/reactos_liminal/` (read-only source; note the module and commit in each file's header): `safepaths.py`, `hashing.py`, `paths.py` (as `work.py`, with `REMIX_WORK`), `vmlock.py` (as `locks.py`), `log.py`, and the reading half of `isobuild.py` (`extract_tree`, `read_primary_tree`, `boot_entry`) as `isoread.py`. Rename `rl` in messages, keep behaviour, keep their tests (port the matching `tests/test_*.py` cases).
4. New modules: `canonical.py` (canonical JSON, INTERFACES.md's rule), `errors.py` (`EngineError(code, message, detail=None, subject=None)` and the code list of INTERFACES.md plus `docs/events.md`), `events.py` (an `Events` writer on a file descriptor: `stage`, `progress`, `log`, `warning`, `error`, `artefact`, `done`, each object `"v": 1`, one line, flushed; `None` writer when no `--events`), `inf.py` (read an INF in ANSI or UTF-16LE with BOM; find sections, insert a line after a line or at a section's end, return bytes in the original encoding and line ends), `disctree.py` (list an extracted tree as `disc-tree.json` entries), `probe.py`.
5. `remix-engine probe ISO [--json]` reads a disc with `xorriso` (no extraction of the whole disc: `-find`, `-lsdl`, and `-extract` of single small files) and prints INTERFACES.md's `probe` document. It classifies the disc as `afterglow-fork`, `rl-disc` or `unknown` by FORK-DISC.md's rules, and detects `features`. Exit 0 for any readable disc; exit 1 with `base.missing` when the file is not there or not an ISO.
6. `remix-engine doctor [--json]` reports each tool's path and version (`python3`, `xorriso`, `mkisofs` or `genisoimage`, `gcab`, `cabextract`, `mcopy`, `qemu-system-i386`, `qemu-img`, `zstd`), whether `/dev/kvm` is usable, free space on the work folder's file system, and memory. JSON: `{"schema":1,"tools":[{"name":"gcab","path":"/usr/bin/gcab","version":"1.6","ok":true}],"kvm":true,"work":{"path":"…","free_bytes":0},"memory":{"total_bytes":0,"available_bytes":0}}`. Exit 1 when a tool every build needs (`xorriso`, an ISO writer, `gcab`, `cabextract`) is missing.
7. **The synthetic fork disc fixture.** `engine/tests/fixtures/synthetic-fork/` holds a small tree shaped like the fork disc: `freeldr.ini`, `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt`, `LICENSES/COPYING`, `i386/txtsetup.sif` (only the sections the engine edits, plus `[Version]`, `[SourceDisksNames]`, `[Cabinets]`, `[HiveInfs.Install]`, `[HiveInfs.Upgrade]`), `i386/reactos.inf` (`[Directories]` with ids 1, 2, 4 and 82, a short `[SourceFiles]`), `i386/registry.inf` (UTF-16LE with BOM, a few `HKCU` and `HKLM` lines), `i386/unattend.inf` and `reactos/unattend.inf` (the fork's text with `UnattendSetupEnabled = no`), `reactos/Resources/Themes/Afterglow/{dusk,ember}.theme`, `reactos/Web/Wallpaper/Dusk.bmp` (a 4 × 4 24-bit BMP), `loader/isoboot.bin` (2,048 zero bytes) and `loader/isombr.bin` (432 zero bytes). No ReactOS binary. `i386/reactos.cab` is made by the test with `gcab` from two tiny text files. A helper `tests/fakedisc.py` writes the tree into an ISO with `mkisofs` using the fork's flags (FORK-DISC.md), so every later package tests against a real ISO file without ReactOS.
8. CI: two jobs added to `.github/workflows/ci.yml` — `Engine lint` (`ruff check` and `ruff format --check`) and `Engine tests` (`apt-get install -y xorriso genisoimage gcab cabextract mtools zstd` then `ulimit -v 4000000; timeout 600 python3 -m pytest -q` in `engine/`) — both in `CI result`'s `needs`, and `scripts/tests` updated so the test that keeps `needs` complete passes. Use the shared `ci-rust` image only if it has Python 3.12; otherwise `ubuntu-24.04` with `actions/setup-python` pinned by commit.
9. Evidence: `probe --json` on the proxy disc, on the old-pipeline disc `~/.cache/reactos-liminal/dist/afterglow-remaster.iso` (must say `rl-disc`), and on the synthetic disc, saved to `~/Documents/Liminal HQ/Remix builder/WP-RMX-18/`, with `NOTES.md`.

## Owns

`engine/` (all of it at this stage), `engine/tests/fixtures/synthetic-fork/`, the two CI jobs, `docs/engine.md` (new: how to run the engine, the work folder, the tools; one page).

## Must not touch

`crates/`, `apps/`, `SPEC.md`, `docs/decisions.md`, `docs/work-packages.md` (write wanted rows in the pull request under "Decision rows for the lead"), `~/source/liminal-hq-labs/reactos-liminal`, `/mnt/games/afterglow-for-reactos`, any disc under `/mnt/games/scratch` other than reading the proxy.

## Budget

- `probe` on the proxy disc in under 10 s and under 200 MB resident; it extracts at most 10 small files, into the work folder, never `/tmp`.
- The whole test suite under 60 s without the `disc` marker. The package stays standard library only.
- About 1,500 lines of Python including the copies.

## Tests

Run as `cd engine && ulimit -v 4000000 && timeout 600 python3 -m pytest -q`, plus `ruff check . && ruff format --check .`.

- The ported `safepaths`, `hashing` and lock cases.
- `inf.py`: round trip of an ANSI and a UTF-16LE INF byte for byte; insert after a line; insert at a section's end when the same line also sits in another section (`[HiveInfs.Upgrade]`).
- `canonical.py`: key order, indent, ASCII escaping, trailing newline.
- `events.py`: each kind's shape, one object a line, `"v": 1`, writing to a pipe.
- `probe`: the synthetic disc is `afterglow-fork` with `themes-10` absent (only two themes) and its tree listed; a synthetic tree with `i386/afterglow.cab` is `rl-disc`; a text file is `base.missing`. Marked `disc`: the proxy is `afterglow-fork` with features `optional-droid`, `optional-gecko`, `optional-winevdm`, `savers`, `themes-10`, `ui-font`, `typography`, and 1,320 files.
- The command table: every stub exits 1 with its package; `--help` lists every command; usage error exits 2.

## Interfaces

**Exposes:** the command line and work folder of INTERFACES.md; the `probe` JSON (copied here):

```json
{
  "schema": 1,
  "iso": {"sha256": "…", "size": 432013312, "volume": "Afterglow", "publisher": "Liminal HQ Labs (unofficial ReactOS remaster)", "created": "2026120500453670"},
  "kind": "afterglow-fork",
  "boot": {"platform": "x86", "image": "loader/isoboot.bin", "load_size": 4, "emulation": "none", "hybrid_mbr": true},
  "setup": {"cabinets": ["reactos.cab"], "hive_infs": ["caroots.inf", "registry.inf"], "unattended": false},
  "features": ["optional-droid", "optional-gecko", "optional-winevdm", "savers", "themes-10", "typography", "ui-font"],
  "files": 1320
}
```

the `disc-tree.json` entry `{"path": "i386/txtsetup.sif", "size": 19997, "sha256": "…"}`; the event objects of INTERFACES.md; `EngineError` codes.

**Consumes:** nothing but the disc and the tools.

## Estimate

2 builder-days, plus half a day of lead review.
