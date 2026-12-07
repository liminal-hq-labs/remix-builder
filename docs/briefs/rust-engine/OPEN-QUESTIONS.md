# Rust engine: open questions

The owner's calls the Rust engine plan needs, each with the default the briefs already take so no package waits, and the places where the plan contradicts today's docs. The owner settled four things up front (the engine is Rust, same contract and tools, Python is the oracle then retired, three hosts proven in CI) and added sidecars; those are not repeated here.

## Owner decisions

Ids in brackets are the short names the briefs use.

- OWNER DECISION: does `remix` keep spawning the engine as a process, or call the library in-process | a process, as today, for the memory cap, cancel by process group, Quill's direct use and the unchanged contract; the library is for tests | `crates/remix-cli/src/engine.rs`; a later change could run `schema`, `explain` and `lock --check` in-process
- OWNER DECISION: one binary or two | two (`remix` and `remix-engine`, side by side in `bin/`) | a multi-call `remix engine …` subcommand would make one binary; `packaging/cli/build.sh` and `engine.rs`'s lookup
- OWNER DECISION: the engine's version during and after the port | `0.1.0` until the Python engine is retired, so locks and build manifests stay byte-identical, then `0.2.0` | `crates/remix-engine/Cargo.toml` and `engine.toml` (WP-RMX-R9)
- OWNER DECISION: does Quill's contract move | no: `quill-contract/1` stays, the outputs are byte-compatible, and the version change at retirement is a note in `docs/quill.md` | `docs/quill.md`; a bump to `quill-contract/2` if Quill wants a signal
- OWNER DECISION: the length of the parity window before retirement | one week of `main` with `Engine parity` green, and the owner's word | WP-RMX-R9's "Needs"
- OWNER DECISION: freezing the Python engine during the port | frozen from wave W1: only fixes, each landing in both engines with a differential case | the rules in README.md
- OWNER DECISION: `kit --measure-sources` (the engine's one network path) | kept in the Rust engine with `ureq` as `remix-sources` configures it, asked first | drop it from the engine and measure in `remix-sources` (`crates/remix-engine/src/kit/kit.rs`)
- OWNER DECISION: the memory cap on macOS and Windows [Q-MEMCAP] | accepted and recorded, not enforced (macOS ignores `RLIMIT_AS`; a Windows job object needs a crate or `unsafe`) | a job-object crate in `host::memory` on Windows, after checking it, or `remix` wrapping the engine in a job
- OWNER DECISION: graceful cancel on Windows | none: `remix` ends the tree with `taskkill /T /F` as today, the exit is not 130, the next run clears the stale `vm/` folder | a console control event needs `unsafe` or a new crate (`crates/remix-cli/src/sys.rs`)
- OWNER DECISION: identifying a stale QEMU from an earlier run on macOS and Windows | not identified: `UNKNOWN`, never signalled, the user is told the folder and pid | the `sysinfo` crate in `vm::procinfo`, after checking it compiles on the three hosts
- OWNER DECISION: the QEMU monitor on Windows [Q-WIN-MONITOR] | HMP over `AF_UNIX` through `uds_windows`, if WP-RMX-R0 shows QEMU's Windows build accepts `unix:` sockets | `-monitor tcp:127.0.0.1:PORT,server=on,wait=off` (a loopback socket to its own child; INTERFACES.md's "never opens a socket" would gain that exception) or a named pipe, in `vm::driver`
- OWNER DECISION: where Windows tools come from [Q-WIN-TOOLS] | WP-RMX-R0's recommendation per tool: an MSYS2 UCRT64 package, else a build under MSYS2, else a Cygwin package (which brings `cygwin1.dll`) | `tools/sidecars.toml` `x86_64-windows` entries
- OWNER DECISION: the ISO writer on Windows if cdrtools will not run there [Q-WRITER-WIN] | `genisoimage` if it runs, else stop and ask; `xorriso -as mkisofs` is a new writer with its own bytes and its own package | `disc::isowrite` writer table, a later package
- OWNER DECISION: shipping cdrtools `mkisofs` as a sidecar [Q-CDRTOOLS] | ship it, with its CDDL and GPL texts and its source, because the goldens and pinned hashes are made with 3.02a09 and some distributions do ship it | ship `genisoimage` (GPL-2.0 only) instead, which changes every ISO's bytes and hash; `tools/sidecars.toml`
- OWNER DECISION: sidecars from source or from packages | from pinned upstream sources on Linux and macOS (relocatable, and the source offer is exactly what was built); on Windows whatever R0 shows works, with the package's own source archive | `tools/sidecars.toml`; Homebrew bottles and distribution packages are the swap, with relocation work and a weaker source story
- OWNER DECISION: the sidecar source offer | the source archives themselves, as `remix-tools-src-VERSION.tar` published beside every bundle, rather than a written offer | a written three-year offer in `tools/licences/README.txt` (WP-RMX-R12)
- OWNER DECISION: QEMU in the Windows installer | an optional `tools-qemu` component, ticked by default | required (larger, simpler) or unticked (smaller; Build offers only the ISO target); `packaging/windows/installer/components.toml`
- OWNER DECISION: a `-notools` CLI bundle | yes, beside the bundle with sidecars, for distribution packages and people with their own tools | drop it; `packaging/cli/build.sh`
- OWNER DECISION: macOS signing [Q-MAC-SIGN] | ad hoc signatures only; the docs say how to clear quarantine | Developer ID signing and notarisation with the owner's Apple account, in `scripts/build-sidecars.sh` and the bundle jobs
- OWNER DECISION: Windows code signing | unsigned | a signing certificate in the bundle and MSI jobs
- OWNER DECISION: the test boot on Apple silicon | allowed under TCG with `--allow-tcg` and longer timeouts; `doctor` says the guest is emulated | refuse the test boot and `v86` target on arm64 macOS (`host::accel`)
- OWNER DECISION: the sidecar and bundle jobs in `CI result` | not required at first (they are slow); required once their run time is known and accepted | `CI result`'s `needs` in `ci.yml`
- OWNER DECISION: `git` as a sidecar | no: only `kit --fork` and the checkout commit use it, both developer paths | add it to `tools/sidecars.toml`
- OWNER DECISION: the TOML dialect | TOML 1.0, as Python's `tomllib`: the engine stays on `toml` 0.9 and a case pins that 1.1-only syntax is refused | `toml` 1.x would accept TOML 1.1 (`crates/remix-engine/Cargo.toml`)

## Contradictions with today's docs

Each is resolved by the package named, in the same change as the behaviour.

| Doc | Says today | Becomes | Package |
|---|---|---|---|
| `AGENTS.md`, `CLAUDE.md` (architecture rules; RMX-2, RMX-61, RMX-71) | "Rust never re-implements recipe resolution, locks, kits, … the engine" | the engine is Rust, in `crates/remix-engine`; the rule becomes "no crate but `remix-engine` re-implements the engine" | R8 |
| `AGENTS.md`, `CLAUDE.md` (status, toolchain, layout, testing) | standard-library Python, Python 3.12, `ruff`, `pytest`, `python3 -P -m remix_engine` | the Rust binary and its commands | R8, R9 |
| RMX-62 | the engine's language is Python | superseded by RMX-293 | R8 |
| RMX-68, INTERFACES.md "Runs as", "Finding it" | `python3 -P -m remix_engine` with `PYTHONPATH`; `.pyz` lookup | the binary; RMX-295's lookup | R2, R8 |
| RMX-69 | `--events FD` for callers that can pass a descriptor | through `/dev/fd/FD` on Unix; `-` only on Windows | R1 |
| RMX-77, RMX-86, RMX-159, INTERFACES.md "Memory cap" | the engine sets its soft `RLIMIT_AS` | on Linux only; recorded elsewhere | R1 |
| INTERFACES.md "Network" | "the engine never opens a socket" | true except `kit --measure-sources`, which `docs/engine.md` already calls the engine's one network path; INTERFACES.md was already wrong about it | R8 |
| INTERFACES.md "Events" | the example lines show `v` and `kind` first | the engine writes keys sorted (`{"code":…,"kind":"error",…,"v":1}`), as the Python engine always has; the example is illustrative and the doc says so | R8 |
| `remix-events::to_line` | writes `v` first and drops null fields | unchanged for `remix`'s own lines; the engine does not use it (RMX-297) | — |
| RMX-268, `docs/packaging.md` | Python and the tools are host requirements, never bundled | sidecars are bundled (RMX-306) | R13 |
| RMX-78, RMX-16, `packaging/windows/README.md` | no Windows engine; a later WSL 2 or container engine (WP-RMX-16) | the native engine and the `tools-*` components; WP-RMX-16 superseded (RMX-311) | R13 |
| RMX-72's reason | "the engine stays standard-library" | the reason no longer holds; the decision (convert wallpapers at add time in Rust) stands | R8 |
| RMX-261, RMX-264, `docs/ci-image.md` | the image carries `python3`, `ruff`, `pytest` for the engine | removed at retirement | R9 |
| `docs/engine.md` "Hosts" | macOS partial, Windows not supported | all three, with what CI proves and what only real machines can | R8 |
| `docs/engine.md` "The work folder" | "Never use a RAM disk" | unchanged; macOS and Windows defaults named | R8 |
| `docs/quill.md` "Command", version table, `packaging/cli/REQUIREMENTS.md` | Python 3.12 or later | the binary; no Python | R8 |
| INTERFACES.md `inventory.json` `origin` | a fixed list | gains `host-tool`, used only in a bundle's `tools/inventory.json` | R12 |
| `engine.toml` | `zipapp`, `requires_python` | `binary = "remix-engine"`; `[tools]` becomes the sidecar pin list too | R9, R10 |
| `docs/engine.md` "The tools" | `qemu-img` is listed | listed only if the engine uses it (today only `doctor` asks for it) | R6 |
| AGENTS.md "Testing" | `ulimit -v 4000000; timeout 600 python3 -m pytest -q` | `cargo test` under `ulimit -v` on Linux | R9 |

## What only real machines can prove

CI on hosted runners proves that the engine builds, that its tests pass, that the tools run and give the same writer-independent bytes as Linux, and that the QEMU driver works against `fake-qemu`. It cannot prove, and each needs a recorded run on the owner's hardware:

- a real test boot and a real `v86` build on macOS (Intel with HVF, Apple silicon under TCG) and on Windows (WHPX or TCG), their times, and whether the normal form gives the same `image.json` there as on Linux;
- Gatekeeper's response to a quarantined download of the macOS bundle; SmartScreen and Defender on the Windows installer and its unsigned tools;
- the MSI installing, upgrading and uninstalling on Windows 10 and 11 desktops (the runner is Windows Server);
- long paths and non-ASCII user names in `%LOCALAPPDATA%` with every tool;
- the memory and disk the full build needs on each host.
