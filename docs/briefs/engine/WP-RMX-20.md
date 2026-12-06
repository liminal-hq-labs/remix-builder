# WP-RMX-20 — Engine packaging

Ship the engine as one file a user or Quill can run, pinned and checked, and make the Rust `remix` find it. Needs WP-RMX-15 merged (so the package holds every command). Read `docs/briefs/engine/INTERFACES.md` ("Command line"), `docs/packaging.md` and `engine.toml`.

## Why

The engine is standard-library Python, so it can ship as a single zipapp that runs on any Python 3.12 or later, with no install step and no network. `engine.toml` pinned `rl` by tag and commit; with the engine in this repository the pin becomes the engine's own build identity, and the app's packages (WP-RMX-13) and Quill's pin (WP-RMX-19) both point at the same file.

## Finish line

1. `scripts/build-engine.sh OUT_DIR` makes `OUT_DIR/remix-engine.pyz` with `python3 -m zipapp` from `engine/src` (interpreter `/usr/bin/env python3`, `remix_engine.__main__:main`), reproducibly: files sorted, every zip entry dated 1980-01-01, no `__pycache__`, and a generated `remix_engine/_build.py` holding `VERSION` and `COMMIT` (from `git rev-parse HEAD`, `unknown` outside git). Two runs give the same bytes. It also writes `OUT_DIR/remix-engine.pyz.sha256`.
2. `remix-engine --version` prints `remix-engine 0.1.0 (COMMIT)`; `doctor` reports whether it runs from a checkout or a zipapp.
3. `engine.toml` is rewritten: no `[rl]` table; an `[engine]` table with `version`, `zipapp = "remix-engine.pyz"` and `requires_python = ">=3.12"`, and a `[tools]` table listing the host tools and the versions tested (`xorriso 1.5.8`, `mkisofs 3.02a09` or `genisoimage 1.1.11`, `gcab 1.6`, `cabextract 1.11`, `mtools 4`, `qemu-system-i386 11`, `zstd 1.5`), which `doctor` compares and warns on (never fails on a newer version).
4. **How `remix` finds the engine** (documented here; WP-RMX-5 implements it in Rust): `$REMIX_ENGINE` (a path to the `.pyz` or to `engine/src`), else `remix-engine.pyz` beside the `remix` binary, else `../share/remix-builder/remix-engine.pyz` relative to it, else `engine/src` when run from a checkout; it runs `python3 -P -m remix_engine …` with `PYTHONPATH=PATH` (INTERFACES.md "Runs as"). Missing: error `engine.missing` with the paths tried. Written into `docs/engine.md` and `docs/cli.md`'s `doctor` line.
5. CI: an `Engine package` job builds the zipapp twice, compares the bytes, runs `remix-engine.pyz --version` and `probe` on the synthetic disc, and uploads the `.pyz` as an artefact (7 days); added to `CI result`'s `needs`. Nothing is published or released.
6. `docs/packaging.md` updated: the engine row of the hosts table (Python 3.12+, the tools above, `apt install xorriso genisoimage gcab cabextract mtools qemu-system-x86 zstd` on Ubuntu 24.04), the zipapp in the Linux tarball and AppImage (WP-RMX-13 bundles it; this package only makes it), and the source offer (the zipapp is its own source; the repository tag is the corresponding source).

## Owns

`scripts/build-engine.sh`, `engine/src/remix_engine/_build.py` (generated, ignored by git, with a committed fallback), `engine.toml`, the `Engine package` CI job, `docs/engine.md` (the packaging section), `docs/packaging.md` (the engine rows).

## Must not touch

`crates/` (WP-RMX-5 implements the lookup), `apps/`, the engine's behaviour (no command changes), `SPEC.md`, `docs/decisions.md`, `docs/work-packages.md`. Never publish, tag or attach a release asset.

## Budget

- The zipapp under 1 MB; `--version` in under 150 ms.
- About 200 lines of shell and Python.

## Tests

`bash scripts/build-engine.sh /tmp/claude-engine-a && bash scripts/build-engine.sh /tmp/claude-engine-b && cmp …` (small files; `/tmp` is fine here), `shellcheck`, `cd engine && ulimit -v 4000000 && timeout 300 python3 -m pytest -q tests/test_build*.py` (the `_build.py` fallback, `--version`, `doctor`'s mode), and the CI job.

## Interfaces

**Exposes:** `remix-engine.pyz` and its `.sha256`; the lookup order above; `engine.toml`:

```toml
# The engine this repository builds and the host tools it was tested with.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

[engine]
version = "0.1.0"
zipapp = "remix-engine.pyz"
requires_python = ">=3.12"

[tools]
xorriso = "1.5.8"
mkisofs = "3.02a09"
gcab = "1.6"
cabextract = "1.11"
qemu-system-i386 = "11.1.3"
zstd = "1.5.7"
```

**Consumes:** the whole engine.

## Estimate

1 builder-day.
