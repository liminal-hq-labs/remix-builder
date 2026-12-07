# WP-RMX-R2 — Differential harness, testkit and `remix`'s engine lookup

Build the machinery that proves parity: the Rust testkit (synthetic disc, hive writer, FAT images, fake QEMU, fake engine), the differential harness against the Python oracle and its CI job, and teach `remix` to find and run a native engine. Needs WP-RMX-R1 merged. Read [README.md](README.md) ("Coexistence", "Differential testing"), `engine/tests/conftest.py`, `fakedisc.py`, `hive_fixture.py`, `vm_support.py`, `test_image_support.py`, `crates/remix-cli/src/engine.rs`, `crates/remix-cli/tests/common/mod.rs` and `tests/fake-engine/`.

## Finish line

1. **`crates/remix-engine-testkit`** (`publish = false`, a dev-dependency only): `synthetic_disc(dir, rl: bool)` (a port of `fakedisc.make_fork_disc` with both writers' flags and the `55 AA` byte), `regf` (the hive writer of `hive_fixture.py`: SZ, EXPAND_SZ, BINARY, DWORD, MULTI_SZ, big data), `fat_image` (the `mformat`/`mmd`/`mcopy` maker with the 1 MiB offset and MBR), `fork_checkout` (a `git init` repository with a fixed author and dates), and two bins: `fake-qemu` (answers `-version` with `9.9.9 (fake)`, writes `-pidfile`, serves HMP on the `-monitor unix:` path with `screendump` writing a 4×2 P6 PPM and `quit`, follows the same JSON script as `vm_support.py` via `FAKE_QEMU_SCRIPT`: `serial`, `wait`, `disk-copy`, `exit`) and `fake-engine` (the scenario-driven fake of `crates/remix-cli/tests/fake-engine/remix_engine/__main__.py`, same scenario file format). On Windows `fake-qemu` listens through `uds_windows`.
2. **The harness** `crates/remix-engine/tests/differential.rs`: runs only when `REMIX_ENGINE_ORACLE` names `engine/src` and `python3` 3.12 or later is present (else prints `SKIPPED` and why, and fails when `REMIX_REQUIRE_ORACLE=1`); reads cases from `crates/remix-engine/tests/diff/*.toml` (argv template with `{iso}`, `{kit}`, `{work}`, `{out}`; inputs; outputs to compare; masks; `requires` such as `tools = ["gcab"]` or `disc = true`); runs `python3 -P -m remix_engine` with the environment `remix` sets today and the Rust binary (`CARGO_BIN_EXE_remix-engine`) in separate work folders; compares as README's table says; on a difference prints the first differing path and byte offset and keeps both trees under the target folder. A `--update`-style switch does not exist: the oracle is the truth.
3. **The first cases**, for what R1 built: `--version` (commit masked), every usage error, `doctor --json` (mode and paths masked), every command's stub until it lands. Later packages add their own case files.
4. **`remix`'s lookup** in `crates/remix-cli/src/engine.rs`: `REMIX_ENGINE` may name a `remix-engine[.exe]` binary, run with no interpreter and no `PYTHON*` variables; unset, the Python candidates are tried first and then `remix-engine[.exe]` beside `remix` (the order flips in R8). `remix doctor` says which kind it found. `check_bundle` still checks a `.pyz`.
5. **`remix`'s tests use the Rust fake engine** where they used the Python one, behind the same `REMIX_ENGINE` mechanism, so `tests/build.rs` and `tests/verify.rs` can drop `#![cfg(unix)]` once the Windows cancel path is handled (`taskkill /T /F`, exit not 130 on Windows: the tests assert per host). The Python fake stays until R9 for the Linux job.
6. **CI:** an `Engine parity` job in `ci.yml` (Linux, the CI image, `REMIX_ENGINE_ORACLE=engine/src`, `REMIX_REQUIRE_ORACLE=1`, `REMIX_REQUIRE_TOOLS=1`), added to `CI result`'s `needs` and to the gate test's list.

## Owns

`crates/remix-engine-testkit/**`, `crates/remix-engine/tests/differential.rs`, `crates/remix-engine/tests/diff/` (the first case files; later packages add files, never edit another's), `crates/remix-cli/src/engine.rs`, `crates/remix-cli/tests/common/mod.rs`, `crates/remix-cli/tests/{build,verify,hosts}.rs`, the root `Cargo.toml` members line, the `Engine parity` job in `ci.yml`, `scripts/tests` for the gate.

## Must not touch

`crates/remix-engine/src/**` (R1 and the porting packages own it), `engine/`, `packaging/`, `docker/`.

## Budget

About 1,800 lines. The parity job under 10 minutes; each fake starts in under 50 ms.

## Tests

The testkit's own tests: the synthetic disc built twice is byte-identical, and equals the one `fakedisc.py` builds on the same machine (a differential case); the regf output parses with the engine's hive reader once R6 lands (until then, with a golden from `hive_fixture.py`); the fakes answer as the Python ones do (a differential case drives both through the same script). `remix`'s lookup: unit tests for every order and kind, on three hosts.

## Evidence

A parity run's report (one passing, one deliberately broken case showing the difference output) in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R2/`.

## Interfaces

**Exposes:** the case format (documented at the top of `differential.rs`), the testkit API, `fake-qemu` and `fake-engine`. **Consumes:** R1's binary and `host::tools`.

## Estimate

3 to 4 builder-days.
