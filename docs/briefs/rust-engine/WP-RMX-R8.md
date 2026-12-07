# WP-RMX-R8 — Switch-over: the Rust engine is the default

Make `remix-engine` (Rust) the engine `remix`, the bundles, `scripts/build-v86.sh` and CI use, prove it on all five host jobs, and update the docs. Needs R3 to R7 merged and the `Engine parity` job green on `main`. Read [README.md](README.md) ("Coexistence", "CI changes", "Packaging changes", "What Quill and its harness change", "Docs and decisions to amend"), `crates/remix-cli/src/engine.rs`, `packaging/cli/*`, `packaging/app/*`, `scripts/build-v86.sh`, `.github/workflows/ci.yml`, `docs/packaging.md`, `docs/engine.md`, `docs/quill.md`.

## Finish line

1. **Lookup flips** in `engine.rs`: `REMIX_ENGINE`, then `remix-engine[.exe]` beside `remix`, then `target/{release,debug}/remix-engine[.exe]` from a checkout, then the Python candidates. `remix doctor` checks the engine against the bundle's `SHA256SUMS` when one is there. The `memory.cap` reading of exit 137 stays Linux-only; on macOS and Windows `doctor` says the cap is not enforced.
2. **CLI bundle** (`packaging/cli/build.sh`, `test.sh`, `README.md`, `REQUIREMENTS.md`): `bin/remix` and `bin/remix-engine`, no `.pyz`, no Python; reproducible (`--locked`, path remapping, `REMIX_ENGINE_COMMIT` set); `test.sh` runs `remix --json doctor` with `REMIX_ENGINE` unset and requires the bundled binary. Per host: `x86_64-linux` (in the image), `aarch64-macos`, `x86_64-macos`, `x86_64-windows` (`.zip`), each built twice and compared in CI. `packaging/cli/test.sh` loses its Python parts (rewritten in bash or as a Rust test).
3. **AppImage and app tarball:** `bin/10-remix.hook` and `AppRun` point at the binary and stop checking `python3`; `packaging/app/build.sh` copies `remix-engine`.
4. **`scripts/build-v86.sh`** runs the binary as README says (`REMIX_ENGINE` a binary, else the bundle's, else `target/release/remix-engine`, building it with `cargo build --release -p remix-engine` when absent and `cargo` exists); a folder holding `remix_engine/` still works until R9. `scripts/build-with-remix.sh` unchanged except its comment.
5. **CI:** the macOS and Windows `Tests` jobs install the tools (Homebrew on macOS; WP-RMX-R0's source on Windows) and set `REMIX_REQUIRE_TOOLS=1`; `Remix build smoke (HOST)` on all five (Linux image, `macos-latest`, `macos-15-intel`, `windows-latest`, and Linux on the runner without the image, as a no-image check), each uploading the lock, payload manifest, `remix.cab`, the ISO tree listing and its writer identity; `Engine across hosts` compares the writer-independent files; `Engine tests (macOS)` deleted; every new job in `CI result`'s `needs` and the gate test.
6. **Docs:** `docs/engine.md` (rewritten for the binary, hosts table with evidence), `docs/packaging.md`, `docs/quill.md` ("Command", the engine row of the version table, the move away from Python on Quill's machine), `docs/cli.md` (`doctor`), `docs/testing.md`, `packaging/windows/README.md`, `packaging/macos/README.md`, `AGENTS.md` and `CLAUDE.md` (status, toolchain, architecture rule, testing commands, layout) — the lead writes RMX-293 to RMX-305 and RMX-310 and RMX-311 into `docs/decisions.md` and `SPEC.md`'s engine and hosts sections in the same pull request.

## Owns

`crates/remix-cli/src/engine.rs` and its tests, `packaging/cli/**`, `packaging/app/{AppRun,remix.hook,build.sh,build-appimage.sh}`, `scripts/build-v86.sh`, `.github/workflows/ci.yml`, the docs listed above.

## Must not touch

`crates/remix-engine/src/**` (a bug found here is fixed in a separate branch by the owning package's files, with a differential case), `engine/` (retired in R9), `docker/` (R9), `packaging/windows/installer/` (R13).

## Budget

About 600 lines of Rust and scripts. The CLI bundle under 16 MB per host without sidecars; each smoke job under 20 minutes.

## Tests

`cargo test --workspace` on all hosts; `packaging/cli/test.sh` twice; the smoke and cross-host jobs; `scripts/build-v86.sh` end to end on this machine with KVM on `quill-tryme`, its outputs equal to R7's real build.

## Evidence

The five smoke jobs' artefacts and the cross-host comparison report, the local `build-v86.sh` run, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R8/`, saying that a real test boot on macOS and Windows is not shown.

## Interfaces

**Exposes:** the bundles, the new lookup, `build-v86.sh`'s new form (Quill's input unchanged). **Consumes:** the whole Rust engine.

## Estimate

3 to 4 builder-days.
