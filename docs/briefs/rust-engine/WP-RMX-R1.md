# WP-RMX-R1 — Engine foundations

Create `crates/remix-engine` (library and the `remix-engine` binary) with the full command table stubbed, the core modules every command uses, the host layer (tools, processes, locks, memory) and a working `doctor`. Read [README.md](README.md) whole, [INTERFACES.md](../engine/INTERFACES.md) ("Command line", "Events"), and in `engine/src/remix_engine`: `cli.py`, `__main__.py`, `__init__.py`, `errors.py`, `events.py`, `canonical.py`, `log.py`, `work.py`, `memory.py`, `locks.py`, `hashing.py`, `safepaths.py`, `commands/doctor.py`, `commands/__init__.py`.

## Finish line

1. **The crate.** `crates/remix-engine/Cargo.toml` (workspace member, lints from the workspace, `[[bin]] name = "remix-engine"`), with every dependency the port needs added once to the root `[workspace.dependencies]`: `uds_windows = "1.2"` (Windows target only), `unicode-normalization`, `nix` gaining the `resource` feature, plus the already-locked `clap`, `serde`, `serde_json`, `sha2`, `hex`, `tar`, `toml` (0.9), `regex-lite`, `tempfile`, `filetime`, `crc32fast`, `flate2`, `ureq` (as `remix-sources` configures it), `shell-words`, `signal-hook` (Unix). Each new crate checked with `cargo info` and `cargo tree --target all -e normal` on 1.98.0; the result pasted in the pull request. `Cargo.lock` updated with `--locked` passing afterwards.
2. **Module skeleton.** `src/lib.rs` declares every module in README's layout; each module file exists with its header and a one-line module comment. `src/commands/<name>.rs` exists for every command and returns the stub: exit 1, `remix-engine NAME: not built yet (WP-RMX-R<n>)` on standard error, matching Python's stub form.
3. **The command line.** `clap` derive, matching `cli.py` exactly: `--version` (`remix-engine 0.1.0 (COMMIT)`, answered before anything else is set up), global `--work DIR` and `--memory-max BYTES` (a whole number above zero, else exit 2), the ten subcommands with every flag of the Python parser (`--json`, `--events FD|-`, `--extra K=V` repeated, and the rest), `infer_long_args(true)` because `argparse` accepts unique prefixes, usage errors exit 2, a command given both `--json` and `--events -` exits 2. Unknown arguments exit 2. `EngineError { code, message, detail, subject }` prints `remix-engine COMMAND: MESSAGE [CODE]` and, with a detail, a second line indented two spaces; exit 1. A broken pipe exits 1.
4. **Core.** `core::canonical` (the writer in README's reproducibility table: sorted keys by code point with explicit sorting, two-space indent, `": "`, trailing newline, Python's escapes, an ASCII mode with surrogate pairs; a function for `indent=1` insertion-order output with no newline), `core::events` (sorted keys, `","`/`":"`, `null` kept, flushed per line; writes to standard output for `-` and to `/dev/fd/N` on Unix; a number on Windows is a usage error), `core::errors`, `core::log` (`[tag HH:MM:SS] text` on standard error, local time), `core::work` (`--work`, `REMIX_WORK`, `~/.cache/remix-builder`, `%LOCALAPPDATA%\remix-builder` on Windows; refused inside a git checkout or a remix folder with `folder.unsafe`), `core::hashing`, `core::safepaths` (every rule of `safepaths.py`).
5. **Host layer.** `host::tools` (the discovery order of README: `REMIX_TOOL_<NAME>`, the sidecar folder beside the binary or `../share/remix-builder/tools/` or `REMIX_TOOLS_DIR`, then `PATH` with `PATHEXT`; reads `tools.json` and checks a sidecar's SHA-256 when asked), `host::process` (spawn with a captured or null standard input, `process_group(0)` on Unix and `CREATE_NEW_PROCESS_GROUP` on Windows, a `ToolRunner` trait so tests inject fakes), `host::locks` (`PathLock` on std `File::try_lock`, holder JSON beside the lock on Windows, `build.locked` message as Python's, `/proc` start time on Linux only), `host::memory` (Linux: `setrlimit(RLIMIT_AS)` soft, never above hard, `with_lifted(|| spawn)` that raises the soft limit back for one spawn; macOS and Windows: recorded, a log line says it is not enforced), `host::signals` (SIGINT and SIGTERM to a flag on Unix; nothing on Windows), `host::accel` (KVM, HVF on Intel macOS, WHPX if QEMU lists it, else TCG).
6. **`doctor [--json]`** ported: every field of today's document, `engine.mode` = `binary`, each tool's `path`, `version` and new `source` (`env`, `sidecar`, `path`), KVM or the host's accelerator, free space (`fs4::available_space`, already in the workspace, on every host), memory; exits 1 when `xorriso`, an ISO writer, `gcab` or `cabextract` is missing, as today. The tested-with table comes from `engine.toml` `[tools]`, embedded with `include_str!`.
7. **`build.rs`** sets the commit (`REMIX_ENGINE_COMMIT`, else `git rev-parse HEAD`, else `unknown`) with `rerun-if-env-changed`.
8. **CI:** nothing new in `ci.yml` is needed for the crate (the existing `Tests` and host jobs build it); add `REMIX_REQUIRE_TOOLS: "1"` to the Linux `Tests` job's environment.

## Owns

`crates/remix-engine/**` (all of it, creating every stub other packages will fill), the root `Cargo.toml` (members and dependencies), `Cargo.lock`, the one `ci.yml` line above.

## Must not touch

`engine/` (the oracle), `crates/remix-cli` and the other crates, `packaging/`, `docker/`, `SPEC.md`, `docs/decisions.md`.

## Budget

About 2,000 lines of Rust with tests. `remix-engine --version` under 20 ms; release binary under 6 MB at this stage. No `unsafe`, no new crate beyond the three named without the lead.

## Tests

Ported as Rust tests: `test_canonical.py`, `test_events.py`, `test_hashing.py`, `test_safepaths.py` (the `os.rename` patch becomes an injected renamer), `test_locks.py` (`FakeProcs` becomes an injected `ProcTable`), `test_work.py`, `test_cli.py` (the parser and doctor parts; the `RLIMIT_AS` tests on Linux only, restoring the soft limit they found, RMX-260). Golden bytes for the canonical writer: every document under `engine/tests/golden/` and `engine/schema/recipe-schema.json` parsed and rewritten must equal its file. Hosts: the tool resolver's order tested with temporary folders on all three.

## Evidence

`remix-engine doctor` output from this machine and from the three host jobs' logs, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R1/`.

## Interfaces

**Exposes:** the crate skeleton, `core::*`, `host::*`, `EngineError`, the `ToolRunner`, `Clock` and `ProcTable` traits later packages inject, the stub table. **Consumes:** `engine.toml`.

## Estimate

3 to 4 builder-days.
