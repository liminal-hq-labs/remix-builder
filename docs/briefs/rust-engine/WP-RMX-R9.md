# WP-RMX-R9 — Retire the Python engine

Freeze the oracle's outputs as goldens, delete `engine/`, take Python out of the CI image and the docs, and move the engine to version `0.2.0`. Needs R8 merged and at least one week of `main` with `Engine parity` green, and the owner's word that the Python engine can go. Read [README.md](README.md) ("CI changes", "Docs and decisions to amend"), `docs/ci-image.md` ("Bump the pin"), `docker/ci/Dockerfile`.

## Finish line

1. **Goldens from the oracle**, made by the harness's last run on this machine and committed under `crates/remix-engine/tests/golden/`: for every differential case, the writer-independent outputs (JSON documents, event lines, notices, `remix.cab`, `remix.inf`, the stage tree's file list and hashes, `REMIX.CMD`, the kit's members), with the tools' versions recorded beside them. The differential cases become golden tests that run without Python; writer-dependent bytes (ISOs) are checked by structure and read-back, and by SHA-256 only when the writer is cdrtools 3.02a09.
2. **Data and goldens moved:** `engine/src/remix_engine/data/` to `crates/remix-engine/data/`, `engine/tests/golden/` and `engine/tests/fixtures/` to `crates/remix-engine/tests/`, `engine/schema/recipe-schema.json` to `crates/remix-engine/schema/` (and `remix-model`'s `include_str!` path changed with it).
3. **Deleted:** `engine/` (Python), `scripts/build-engine.sh`, the Python fake engine under `crates/remix-cli/tests/fake-engine/`, the Python candidates in `remix`'s lookup, the `Engine lint`, `Engine tests`, `Engine package` and `Engine parity` jobs (and from `CI result`'s `needs`).
4. **The image without Python:** `docker/ci/Dockerfile` drops `python3`, `python3-venv`, `python3-pip`, `ruff` and `pytest` (publish, then a second pull request moves the pin, RMX-262); `quill_reader.py`'s check moves to a job on the runner's own Python, or is ported to a Rust test if Quill's reader has been. `docs/ci-image.md` updated.
5. **Version:** `0.2.0` in `crates/remix-engine/Cargo.toml` and `engine.toml`; `engine.toml` loses `zipapp` and `requires_python`; a note in `docs/quill.md` that `pinned.engine.version` reads `0.2.0` from this commit (RMX-310).
6. **Docs:** every remaining mention of the Python engine (`AGENTS.md`, `CLAUDE.md`, `README.md`, `SPEC.md`, `docs/*.md`, `packaging/**/README.md`) rewritten in the present tense for the Rust engine.

## Owns

`engine/` (to delete), `crates/remix-engine/tests/golden/`, `crates/remix-engine/{data,schema}/`, `crates/remix-model/src/schema.rs` (the path only), `crates/remix-cli/src/engine.rs` (the Python candidates), `crates/remix-cli/tests/fake-engine/`, `scripts/build-engine.sh`, `docker/ci/Dockerfile`, `.github/workflows/ci.yml`, the docs above.

## Must not touch

The engine's behaviour (no output changes besides the version), `packaging/windows/installer/`, sidecar files.

## Budget

A net deletion of about 18,000 lines. The goldens under 2 MB in total.

## Tests

The full suite on all hosts with no `python3` on `PATH` in the image; `rg -n 'python3 -P|remix_engine|\.pyz' --glob '!docs/briefs/**' --glob '!docs/decisions.md' --glob '!docs/progress.md'` finds nothing.

## Evidence

The last parity run's report and the golden manifest, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R9/`.

## Interfaces

**Exposes:** engine `0.2.0`, goldens as the new reference. **Consumes:** R8.

## Estimate

1 to 2 builder-days, after the parity window.
