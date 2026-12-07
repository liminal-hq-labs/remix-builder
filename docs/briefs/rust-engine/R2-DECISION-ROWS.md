# WP-RMX-R2 decision rows

For the lead to append to `docs/decisions.md` (ids are for the lead to reserve with `scripts/next-id.sh`; none is used here, and RMX-293 to RMX-316 are untouched). Columns follow the table in `docs/decisions.md`.

## Decision rows

| Id | Decision | Choice | Why |
|---|---|---|---|
| RMX-n1 | The fake engine for `remix`'s tests is a Rust binary in the test kit | `remix-engine-testkit` builds `fake-engine` (the scenario format of `tests/fake-engine/remix_engine/__main__.py`, unchanged) and `fake-qemu`. `remix`'s tests copy `fake-engine` to `remix-engine[.exe]` once per build folder and name it in `REMIX_ENGINE`, so it goes through the native lookup. `REMIX_FAKE_ENGINE=python` runs the Python fake instead, which stays until WP-RMX-R9. Another package's tests are not handed a binary by Cargo, so `testkit::bin_path` looks beside the test executable and runs `cargo build -p remix-engine-testkit --bins` once when the binary is not there | `build.rs` and `verify.rs` then run on Windows, and no test needs Python; an artifact dependency is unstable |
| RMX-n2 | `remix`'s engine lookup | `REMIX_ENGINE` names either kind: a file called `remix-engine` or `remix-engine.exe` runs directly with no interpreter and with every `PYTHON*` variable removed; a `.pyz` or a folder holding `remix_engine/` runs through `python3` as before. Unset, the Python candidates come first and the native binary beside `remix` is the last candidate (WP-RMX-R8 flips this). `remix doctor` reports `engine.kind` (`python` or `native`) and `engine.argv` for the kind it found. A native engine under any other file name is not an engine, so a mistyped path cannot run an arbitrary program. OWNER DECISION: accept any executable named in `REMIX_ENGINE` \| not accepted \| `kind_of` in `crates/remix-cli/src/engine.rs` | One name to look for on every host, and the same contract either way |
| RMX-n3 | The synthetic disc is reproducible | The kit's `synthetic_disc` fixes every file time and then sets the writer's dates (volume descriptors, directory records) and blanks cdrtools' `MKI` sector, as `isowrite.py` does for a real build, so two builds are byte for byte the same. `fakedisc.py` is not reproducible (the writer's clock dates and the cabinet's member times differ run to run), so the parity test compares what the two discs hold: the size, the volume identifiers, the boot signature and every file, a cabinet by its members | The brief asks for both properties; they cannot both be byte equality, and a Python change to make them so is outside this package |
| RMX-n4 | The differential harness's case format | `tests/diff/*.toml`, `[[case]]` with `argv` (with `{iso}`, `{kit}`, `{in}`, `{work}`, `{out}`), `inputs`, `requires`, `env`, `expect_exit`, `stderr` (`code`, `text` or `none`), `mask_progress`, `outputs` and `[[case.mask]]` (a regular expression, or a JSON path with `to` or `drop`). A `stub = "WP-RMX-Rn"` case runs the Rust engine only and retires itself once the command is built, so the package that builds it adds its own case file and edits none of R2's. `REMIX_DIFF_CASES` names another folder (used to show a broken case's output). The oracle is never updated by the harness | Cases are data, so packages add files and no shared code; the oracle is the truth |
| RMX-n5 | Cancel tests stay Unix tests | The two cancel tests of `build.rs` and the one of `verify.rs` send `remix` SIGTERM and stay `#[cfg(unix)]`; every other test of both files runs on every host, and the protocol test (a hung engine that must be ended, which is `taskkill /T /F` on Windows) covers the Windows kill. A Windows cancel (a console control event) is not tested. OWNER DECISION: test Windows cancellation with `GenerateConsoleCtrlEvent` \| not tested \| `crates/remix-cli/tests/build.rs` | Windows has no SIGTERM, a Ctrl+C test needs `unsafe` or a helper process, and Windows runs `remix build` against the fake only |

## Not in this package's list, edited because the work needs it

- `crates/remix-engine/Cargo.toml` and `crates/remix-cli/Cargo.toml`: the kit as a dev-dependency (one line each).
- `crates/remix-cli/src/cmd/doctor.rs`: `engine.kind`, the engine's real `argv`, and the kind in the human line.
- `crates/remix-cli/tests/commands.rs`: the `doctor` test's argv assertion follows the fake's kind.

## Found on Windows, not fixed here

- `remix build` ends by renaming the stage folder to `out/` (`remix-model`'s `StagedOut::promote`), and on the Windows CI runner that rename fails with "Access is denied" (os error 5, reported as `folder.unsafe`). The engine had finished and the relay's files were closed, so a handle held by another process (the fake engine's working folder is the remix folder) or by `remix` itself is the suspect; it was not diagnosed. Seventeen tests in `build.rs` and `verify.rs` that complete a build skip on Windows with a printed reason until it is fixed. `StagedOut::promote` belongs to `remix-model`, outside this package.

## Differences found between the Python and the Rust engine

- `doctor --json`: the Rust document has `accel`, `tools[].source` and no `python3` tool entry, and `engine.mode` and `engine.commit` differ (all by RMX-313; the case masks them). No other byte differs on the host tested (Linux, every tool present).
- Nothing else in what R1 built differs: `--version` (after the commit), every usage error's exit code, and the work-folder refusal's message and exit code are equal.
