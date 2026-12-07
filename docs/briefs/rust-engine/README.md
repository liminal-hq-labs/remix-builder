# Rust engine: plan and work packages

The plan for rewriting `remix-engine` (the Python package in `engine/`, about 10,800 lines plus 7,600 lines of tests) in Rust, so the engine is one native binary that runs on Linux, macOS (Apple silicon and Intel) and Windows, and for shipping the external tools beside it as sidecars so a user installs nothing by hand. Each `WP-RMX-R<n>.md` beside this page is a self-contained brief for one Sonnet builder; [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md) holds the owner's calls (each with a default) and the contradictions this plan creates with today's docs. Decision ids RMX-293 to RMX-312 are reserved for it (`docs/ids/RMX-293-312-rust-engine-plan.toml`).

## What the owner settled

1. **Rewrite the engine in Rust**, as one native, cross-platform binary.
2. **Same contract.** The same commands, flags, exit codes, JSON documents, event stream and byte-for-byte outputs as the Python engine today ([INTERFACES.md](../engine/INTERFACES.md) is unchanged), still calling the same external tools (`xorriso`, `mkisofs` or `genisoimage`, `gcab`, `cabextract`, `mtools`, `zstd`, QEMU, `git`), found per host. Replacing a tool with Rust code is not in this plan (see [Later: tools that could become crates](#later-tools-that-could-become-crates)).
3. **The Python engine is the reference oracle** until the Rust engine matches it, then it is retired. The macOS Python port is cancelled.
4. **Goal:** Linux, macOS (Apple silicon and Intel) and Windows run the engine natively, and CI proves it.
5. **Sidecars** (added later the same day): the external tools ship beside the application, pinned and checked, so the user installs nothing; on Windows through Liminal Installer. Bundling is part of the Windows and macOS delivery packages, ordered after the engine runs natively.

## Architecture

```text
crates/
  remix-engine/            NEW: lib + bin `remix-engine` (the engine), no UI, no network except `kit --measure-sources`
    src/main.rs            argument parsing and exit codes only; calls remix_engine::cli::run
    src/lib.rs             every module below is `pub(crate)` except the small API the tests and remix-cli use
    src/cli.rs commands/   the command table, one file per command (probe, doctor, schema, explain, lock, inventory, kit,
                           remix_iso, remix_verify, remix_image), each stubbed until its package lands
    src/core/              canonical JSON, events, errors, log, work folder, hashing, safe paths
    src/host/              tool discovery (sidecars first), process spawning, locks, memory cap, process identity, signals
    src/disc/              inf, isoread, isowrite, disctree, probe, cab (reading), cab_write
    src/recipe/            schema (the key tables), recipe, lockfile, trim_data, trim_resolve, trim_apply, trim_filter,
                           lnk_read
    src/kit/               ustar (a hand-written USTAR writer), kit, inventory, notices
    src/delta/             build, edits, firstlogon, hiveinf, lnk, payload, plan, regtoinf, theme
    src/vm/                driver, monitor, ppm, procinfo, serial, stages, verify, fatcheck, hive, mtools
    src/image/             build, coldboot, fatwalk, hivenormal, normalform, partition, parts, zerofree
    data/                  fork-components.toml, trim/*.toml (moved from engine/src/remix_engine/data at retirement; read
                           with include_str! from there until then)
    tests/                 unit-test helpers, the differential harness, ported end-to-end tests, goldens
  remix-engine-testkit/    NEW (publish = false, dev only): the synthetic fork disc builder, regf hive writer, FAT image
                           maker, and the bins `fake-qemu` and `fake-engine` used by tests on every host
```

- **One crate, not merged into the existing crates.** `remix-model`, `remix-events`, `remix-licence`, `remix-sources` and `remix-preview` keep their roles. The engine does not depend on `remix-licence` and `remix-licence` never depends on the engine, so the checker stays independent (RMX-35, RMX-74); a test in `remix-licence` reads `cargo metadata` and fails if that changes. The engine does **not** reuse `remix-events::to_line` or `remix-model`'s schema types for its output, because neither writes the Python engine's bytes (below); it may reuse `remix-model::kit::KitFiles` for reading a kit only if the differential cases prove the errors and order match, which is the builder's call in WP-RMX-R4.
- **Still a process boundary.** `remix` keeps spawning the engine as a child process (`remix-engine [--work W] [--memory-max B] COMMAND …`), for four reasons: the memory cap and the `systemd-run` scope wrap the engine's process tree; cancel ends a process group, which takes QEMU with it; Quill's `scripts/build-v86.sh` and tests run the engine binary directly; and the event stream, exit codes and `--version` handshake stay the contract. The library exists so tests can call commands in-process and so a later change can run the cheap, pure commands (`schema`, `explain`, `lock --check`) in-process; that is an owner decision, not part of the port ([OPEN-QUESTIONS.md](OPEN-QUESTIONS.md)).
- **Version.** The Rust engine reports `remix-engine 0.1.0 (COMMIT)` and writes `"version": "0.1.0"` in every document while it is matched against the oracle, because the lock file and the `v86` build manifest record it; the version moves to `0.2.0` only at retirement (WP-RMX-R9). `COMMIT` comes from `build.rs` (`REMIX_ENGINE_COMMIT` if set, else `git rev-parse HEAD`, else `unknown`), with `cargo:rerun-if-env-changed` so a release build is reproducible.
- **`doctor`'s `engine.mode`** becomes `binary` (today `zipapp` or `checkout`). This is the one intended difference in output, and the harness masks it.

### Python module to Rust map

Measured from `engine/src/remix_engine` (lines including comments). "Tools" is what the module runs; every one goes through `host::tools` (sidecars first).

| Python module(s) | Lines | Tools | Python-only libraries used | Rust | Package |
|---|---|---|---|---|---|
| `canonical.py` | 19 | — | `json` (`indent=2, sort_keys, ensure_ascii`) | hand-written formatter over `serde_json::Value` with explicit key sorting and an ASCII mode (see reproducibility) | R1 |
| `events.py` | 50 | — | `json` (`sort_keys`, `","`/`":"`, nulls kept) | own writer, keys sorted, `null` for absent `detail`/`subject`/`receipt` | R1 |
| `errors.py`, `log.py`, `work.py`, `__main__.py`, `cli.py`, `memory.py` | 210 | — | `argparse`, `resource` | `clap` 4 derive with `infer_long_args` (argparse accepts abbreviations), `nix` `resource` on Linux | R1 |
| `hashing.py`, `safepaths.py` | 282 | — | `hashlib`, `os`, `shutil`, `tempfile` | `sha2` 0.10, `hex`, `tempfile` 3, std | R1 |
| `locks.py` | 84 | — | `fcntl.flock`, `/proc` | std `File::try_lock` (flock on Unix, `LockFileEx` on Windows; stable since 1.89, already used by `remix-model`) | R1 |
| `commands/doctor.py` | 145 | every tool `--version` | `tomllib`, `shutil.which` | `host::tools`, `toml` | R1 |
| `inf.py`, `disctree.py`, `isoread.py`, `probe.py` | 381 | `xorriso` | `struct`, `shlex` | std byte parsing; `shell-words` (workspace) for `shlex.split` | R3 |
| `schema.py`, `recipe.py`, `lockfile.py` | 1,532 | — | `tomllib`, `copy`, `tarfile` (read), `re` | `toml` 0.9 (see TOML risk), `tar` 0.4 (read only), `regex-lite` | R3 |
| `commands/probe,schema,explain,lock.py` | 142 | — | `argparse` | `clap` | R3 |
| `cab.py` (reading half), `kit.py`, `inventory.py`, `notices.py`, `trim/data.py` | 1,600 | `cabextract`, `xorriso`, `gcab` (version), `git` | `tarfile` (write USTAR), `csv`, `urllib.request`, `importlib.resources`, `unicodedata.normalize("NFKD")`, `textwrap`, `fnmatch` | hand-written USTAR writer, small CSV-line reader, `ureq` 3 (already locked through `remix-sources`) for `--measure-sources`, `include_str!`, `unicode-normalization` (new), own `textwrap` and glob matcher | R4 |
| `commands/kit,inventory.py` | 88 | — | — | — | R4 |
| `isowrite.py`, `cab.py` (writing half) | 434 + 120 | `mkisofs`/`genisoimage`, `gcab` | `struct`, `time.gmtime` | std; civil-from-days date code (no time crate needed) | R5 |
| `delta/*` (9 files) | 1,497 | `cp -a --reflink=auto` (replaced), `os.link` | `struct`, `hashlib`, `re` | std recursive copy with hard links (`std::fs::hard_link`), `regex-lite` | R5 |
| `trim/apply,filter,resolve,lnk_read.py` | 753 | `cabextract` | `re` with look-behind, `csv`, `IGNORECASE` | look-around rewritten as explicit edge checks (neither `regex` nor `regex-lite` has look-around) | R5 |
| `commands/remix_iso.py` | 69 | — | — | — | R5 |
| `vm/*` (9 files), `commands/remix_verify.py` | 1,758 + 248 | QEMU, `mtools` (`mdir`, `mtype`, `mcopy`) | `socket.AF_UNIX`, `signal`, `fcntl.F_OFD_SETLK`, `preexec_fn`, `start_new_session`, `secrets`, `/proc`, `zlib` (PNG) | `std::os::unix::net::UnixStream` / `uds_windows` 1.2 on Windows, `nix` `fcntl` (`F_OFD_SETLK` on Linux, `F_SETLK` on macOS), `CommandExt::process_group(0)` / `creation_flags`, own PNG writer with `crc32fast` and `flate2` (both already locked) | R6 |
| `image/*` (8 files), `commands/remix_image.py` | 1,298 + 69 | QEMU, `zstd`, `git`, `fallocate --dig-holes` (replaced), `cp --sparse=always` (replaced) | `concurrent.futures`, `array`, `struct`, `datetime`, `pkgutil` | `std::thread::scope` worker pool, std sparse copy (seek over zero blocks), commit from `build.rs` | R7 |

New dependencies, all to be added to `[workspace.dependencies]` once by WP-RMX-R1 so no later package edits the root `Cargo.toml`: `uds_windows = "1.2"` (Windows only; in the local registry, checked: `UnixStream::connect`, `set_read_timeout`), `unicode-normalization` (NFKD), and the `resource` feature on the existing `nix` 0.30 (checked in the registry: `getrlimit`, `setrlimit`, `Resource::RLIMIT_AS`, `FcntlArg::F_OFD_SETLK`, `fcntl` over `AsFd`). Already locked and reused: `clap` 4.6, `serde_json` 1.0.154, `sha2` 0.10.9, `hex`, `tar` 0.4.46 (reading only), `toml` 0.9.12, `regex-lite` 0.1.9, `tempfile` 3.27, `filetime` 0.2.30 (directory times on Windows), `crc32fast`, `flate2`, `ureq` 3.6 with `rustls` 0.23 and `ring`, `signal-hook` 0.3 (Unix), `shell-words`. Not used: `zip` (the engine writes no zip; the `.pyz` disappears), the full `regex` crate, `sysinfo`, `interprocess`, a Windows job-object crate (see the memory cap). WP-RMX-R1 confirms each new crate with `cargo info` and `cargo tree --target all` on the pinned toolchain before adding it; no crate API in a brief is to be taken on trust.

The workspace forbids `unsafe` (`unsafe_code = "forbid"`), so every host call above is a safe API: `nix` wraps `setrlimit` and `fcntl`, std wraps `flock`/`LockFileEx` and process groups, `uds_windows` wraps Winsock `AF_UNIX`. `CommandExt::pre_exec` is `unsafe` and is not used (see the memory cap).

## Porting order

By dependency, with the differential harness in place before the first command is ported:

```text
R0 spike: Windows and macOS tool survey (CI only, no engine code)   ─┐
R1 foundations: crate, CLI table with stubs, core, host, doctor      ─┼─> R2 harness, testkit, remix lookup ───────────┐
                                                                      └─> R3 disc reading, schema, recipe, lock ─┐       │
                                                                             R4 kit, inventory, notices, trim data <┘     │
                                                                             R5 remix-iso (isowrite, cab, delta, trim)   │
                                                                             R6 vm driver, remix-verify (stages from the │
                                                                                Python oracle, so it runs beside R5)     │
                                                                             R7 remix-image (needs R6)                   │
R8 switch-over: Rust engine is the default, CI on three hosts, packaging, Quill  <──────────────────────────────────────┘
R9 retirement: freeze goldens, delete engine/, python3 out of the CI image
R10 sidecars Linux and macOS ─┐
R11 sidecars Windows          ├─> R13 bundles and installers (Liminal Installer, macOS, AppImage)
R12 sidecar licensing        ─┘
```

| Wave | Packages (at most three builders, no shared files) | Gate to the next wave |
|---|---|---|
| W0 | R1; R0 beside it (it only adds a `workflow_dispatch` workflow and a doc) | R1 merged: `remix-engine --version`, `doctor` and every command stubbed, on three hosts in CI |
| W1 | R2, R3 | R3's commands pass their differential cases on the synthetic disc |
| W2 | R4, R6 | kit and inventory byte-identical; the vm driver passes against `fake-qemu` on three hosts |
| W3 | R5, R7 (R7 starts on the driver from R6; its install step needs R5's stage only through the oracle) | `remix-iso`, `remix-verify` and `remix-image` match on the synthetic disc and, locally, the proxy disc |
| W4 | R8 | Rust is the default; a synthetic `remix build` passes on the five host jobs |
| W5 | R9; R10 and R12 | a parity window of at least one week of `main` with the oracle job green, then retirement |
| W6 | R11, R13 | the Windows and macOS bundles install and run a synthetic build with no tool on `PATH` |

**Shared files.** WP-RMX-R1 creates the crate's `Cargo.toml` with every dependency, `lib.rs` with every module declared, and an empty stub file (header and a module comment) for every module and command, so a later package owns whole files and never edits `lib.rs`, `cli.rs` or the manifest; a needed change there is asked of the lead. `.github/workflows/ci.yml` belongs to R1 (the engine jobs), R8 (the host matrix) and R13 (bundle jobs) in that order, never two at once. `crates/remix-cli/src/engine.rs` belongs to R2 only, until R8.

## Coexistence during the port

Both engines speak the same contract, so `remix` can run either:

- **`REMIX_ENGINE`** keeps its meaning (when set, nothing else is tried) and widens: a path to a `.pyz` or to a folder holding `remix_engine/` runs Python as today; a path to a file named `remix-engine` or `remix-engine.exe` runs it directly with no interpreter. `remix doctor` names which one it found.
- **Lookup with `REMIX_ENGINE` unset**, until WP-RMX-R8: the Python candidates first (`remix-engine.pyz` beside `remix`, `../share/remix-builder/remix-engine.pyz`, `engine/src` in a checkout), then `remix-engine[.exe]` beside `remix`. From R8: `remix-engine[.exe]` beside `remix` first (the bundles keep both binaries in one folder), then `target/{release,debug}/remix-engine[.exe]` when run from a checkout, then the Python candidates. R9 deletes the Python candidates.
- **The handshake** is unchanged (`--version`, first word `remix-engine`). A native engine gets no `PYTHON*` variables.
- **The oracle** is selected in tests by `REMIX_ENGINE_ORACLE` (a path to `engine/src`); the differential harness runs `python3 -P -m remix_engine` with the same environment `remix` sets today.

## Differential testing

The harness (WP-RMX-R2) runs both engines on the same inputs, in separate work folders, and compares:

| Compared | How |
|---|---|
| exit code | equal |
| standard output | byte for byte (`--json` documents, `--version` after masking the commit) |
| event lines (`--events -`) | byte for byte, after masking `progress` `done` values (chunk boundaries may differ) only where the case says so |
| standard error | the `[code]` token of the last line and the exit code; message text is compared only for `EngineError` messages the engine writes itself, never for tool or TOML-parser text |
| output files | the whole output tree, byte for byte, file by file, with a list of paths each case may mask (the `built` field, run-folder names under `vm/`, `doctor`'s `engine.mode` and tool paths) |

Cases live in `crates/remix-engine/tests/diff/*.toml` (argv template, inputs, outputs, masks). The inputs:

| Command | Synthetic disc (every CI run) | Proxy disc (local, `REMIX_PROXY_ISO`) |
|---|---|---|
| `probe --json` | synthetic and `rl`-kind discs, a missing file, a non-ISO | the proxy and the fresh fork disc |
| `schema --json` | once; also equals `engine/schema/recipe-schema.json` | — |
| `explain --json`, `lock`, `lock --check` | `remixes/minimal`, `remixes/sunset`, every `patterns/*`, a drifted lock, refused keys, every trim profile | `quill-tryme` against the real kit |
| `kit` | with and without `--fork` (a `git init` fixture checkout), a bad `--fork-commit` | both real kits; their SHA-256 must equal the kits Python made |
| `inventory` | kit only, kit and remix, `--fork` | the proxy inventory golden |
| `remix-iso` (with and without `--install-cd`) | `minimal`, `sunset`, a trimmed remix, a remix with every key | `quill-tryme`, a trimmed `compact` remix |
| `remix-verify` | against `fake-qemu`: a good run, a timeout, a failed logon, a cancelled run | one real KVM boot of `quill-tryme`, by hand (`-m qemu` today) |
| `remix-image` | against `fake-qemu` and a prepared FAT image | one real build of `quill-tryme`, by hand; parts equal only after the normal form, so the comparison is `image.json` `sha256` and the parts manifest |

The rule for "matches": on the same host with the same tools, every compared byte is equal. Writer-dependent bytes (the ISO, its SHA-256 and everything that records it) are compared only between the two engines on one host, never across hosts or writers. Goldens shared from `engine/tests` (`golden/notices/*`, `fixtures/delta/*.golden`, `golden/gradient-4x2.png`) are read in place by the Rust tests until R9 moves them.

**How the 7,600 lines of tests are ported.** Of the 41 test files, the pure-logic ones (about 25: canonical, events, hashing, inf, safepaths, recipe, recipe_lock, recipe_schema, trim_data, trim_resolve, trim_filter, verify_serial, verify_hive, vm_ppm, vm_ownership, locks, work, image_normal, image_parts, verify_disk, verify_fatcheck, trim_verify, inventory_notices, isowrite's argv and version parsing, pattern_quill) become Rust `#[test]`s beside the module, case for case, keeping their names as `snake_case` test names so the mapping is checkable. The end-to-end ones (build, delta_build, delta_plan, delta_disc, kit, kit_disc, inventory, inventory_disc, probe, trim_build, trim_disc, image_build, vm_stages, cli) become differential cases first and Rust golden tests at R9. Python monkeypatching (`stages.SETTLE`, `coldboot.POWER_OFF_WAIT`, `shutil.which`, `os.rename`, `os.access`, `sys.stdin`) becomes injection: a `Clock`, a `ProcTable`, a `Tools` resolver, a `Timing` struct and a reader passed in, never globals. `test_build.py` (the zipapp) is replaced by a reproducible-binary test in R8. The `disc` and `qemu` markers become `#[ignore = "needs the proxy disc"]` and `#[ignore = "boots QEMU"]`, run with `cargo test -- --ignored` and the same environment variables.

**Fixtures without Python.** `remix-engine-testkit` ports `fakedisc.py` (the synthetic disc, both writers' flags), `hive_fixture.py` (the regf writer), `vm_support.py`'s FAT image maker (`mformat`, `mmd`, `mcopy`) and its fake QEMU (a Rust bin that answers `-version`, writes the pid file, serves the HMP monitor on the socket path and follows the same JSON script), so every test runs on every host. The `quill_reader.py` contract check stays Python and runs only in the Linux job until Quill's reader has another form.

## Tool discovery and sidecars

One resolver, `host::tools`, in the engine; `remix` (`doctor`, `cap_method`) and the app call `remix-engine doctor --json` rather than a copy of it. Each tool has a logical name (`xorriso`, `mkisofs`, `genisoimage`, `gcab`, `cabextract`, `mdir`, `mtype`, `mcopy`, `mformat` for tests, `zstd`, `qemu-system-i386`, `qemu-img`, `git`). First match wins, the same code on every host:

1. `REMIX_TOOL_<NAME>` (upper case, `-` as `_`): a full path to that one tool. For tests and odd installs.
2. The sidecar folder: `tools/` beside the running `remix-engine` binary, else `../share/remix-builder/tools/` relative to it, else `REMIX_TOOLS_DIR`. Inside it, `bin/<name>[.exe]` with its libraries beside it (`bin/` on Windows, `lib/` on macOS and Linux) and `tools.json` (below).
3. `PATH` (`which`-style search with `PATHEXT` on Windows).

`doctor` reports, per tool, `path`, `version`, `source` (`env`, `sidecar` or `path`) and, for a sidecar, whether its SHA-256 matches `tools.json`; a mismatch is a `tool.version` warning, never silent. The engine records the tools it used in the places it already does (`kit.json` `tools`), and `remix`'s receipt gains a `tools` object (`{name: {version, sha256, source}}`), additive under RMX-70's rule that readers ignore unknown fields. `engine.toml`'s `[tools]` table becomes the pin list for both the "tested with" warning and the sidecar builds.

`tools.json` (written by the sidecar build, one per host bundle):

```json
{
  "schema": 1,
  "platform": "windows-x86_64",
  "tools": [
    {"name": "xorriso", "version": "1.5.8", "path": "bin/xorriso.exe", "sha256": "…", "component": "tool-xorriso"}
  ],
  "files": [{"path": "bin/libisoburn-1.dll", "sha256": "…"}]
}
```

### Where each sidecar comes from

| Tool | Licence (upstream) | Linux x86_64 | macOS arm64 and x86_64 | Windows x86_64 |
|---|---|---|---|---|
| `xorriso` 1.5.8 | GPL-3.0-or-later | built from the GNU tarball in the CI image | built from the tarball, `@executable_path/../lib` install names | MSYS2 or Cygwin package, or built under MSYS2 (R0 decides) |
| `mkisofs` 3.02a09 (cdrtools) | GPL-2.0 and CDDL-1.0 (see the licence risk) | built from source | built from source | Cygwin build or MSYS2 build (R0 decides); fallback `genisoimage` |
| `genisoimage` 1.1.11 (cdrkit) | GPL-2.0 | fallback writer only | not shipped | fallback if cdrtools will not build |
| `gcab` 1.6 | LGPL-2.1-or-later (with GLib LGPL-2.1-or-later) | built from source with Meson | built from source; GLib bundled | MSYS2 package if one exists, else built under MSYS2 |
| `cabextract` 1.11 | GPL-3.0-or-later (libmspack LGPL-2.1) | built from source | built from source | built under MSYS2 or a Cygwin package |
| `mtools` 4.0.x | GPL-3.0-or-later | built from source | built from source | built under MSYS2 or a Cygwin package |
| `zstd` 1.5.7 | BSD-3-Clause OR GPL-2.0 | built from source | built from source | upstream release `zstd-v1.5.7-win64.zip` (pinned SHA-256) |
| `qemu-system-i386` 11.x | GPL-2.0 (with LGPL, BSD and MIT parts; SeaBIOS LGPL-3.0, VGA BIOS LGPL-2.1) | built with `--target-list=i386-softmmu` and only what the `pc` machine with `-vga std`, `-nic none`, `-display none` and AC'97 needs | same, with HVF | MSYS2's `mingw-w64-ucrt-x86_64-qemu` repackaged to the two binaries and their DLL closure, or the same minimal build cross-built under MSYS2 |
| `qemu-img` | GPL-2.0 | only if the engine still needs it (today only `doctor` asks for it; R6 checks and drops the dependency if unused) | same | same |
| `git` | GPL-2.0 | not a sidecar: only `kit --fork` and the checkout commit use it, which are developer paths | not a sidecar | not a sidecar |

Measured on this machine (Arch, dynamically linked, for scale only): `xorriso` 14 KB plus 5.2 MB of libraries, `mkisofs` 0.5 plus 2.4 MB, `gcab` 22 KB plus 9.0 MB (GLib), `cabextract` 78 KB plus 2.4 MB, `mtools` 0.2 plus 2.4 MB, `zstd` 0.2 plus 3.7 MB, `qemu-system-i386` 27.3 MB plus 43.4 MB of libraries and 5.4 MB of firmware (a full-featured distribution build). A minimal i386-only QEMU and statically linked small tools should land near **20 to 30 MB for the disc tools** and **25 to 60 MB for QEMU** per host before compression; WP-RMX-R10 and R11 measure and set the budgets. QEMU is the one large item, so it is its own installer component.

**Building them.** `tools/sidecars.toml` (new, owned by R10) pins each tool: upstream URL, version, SHA-256 of the source archive, licence, configure flags per host and, for prebuilt inputs (MSYS2 packages, the zstd Windows zip), their URL and SHA-256. `scripts/build-sidecars.sh PLATFORM OUT` builds into a fixed prefix with `SOURCE_DATE_EPOCH`, strips, rewrites install names, writes `tools.json` and packs `remix-tools-VERSION-PLATFORM.tar.gz` reproducibly; CI builds it twice and compares, like the CLI bundle. Every source archive it downloads is also the source offer (licensing, below). A sidecar build is never run by the engine or by `remix` at run time; the network rule (RMX-23) is untouched.

**Updating a sidecar** is a pin bump in `tools/sidecars.toml` and `engine.toml` `[tools]`, a rebuild, the differential and smoke jobs on every host, and a decision row when the version changes an output's bytes (a new `mkisofs` changes the ISO's bytes and therefore every SHA-256 that names it). `doctor` and the receipt show the version and SHA-256 actually used.

**macOS specifics.** Homebrew bottles are not used as sidecars: their install names point at `/opt/homebrew` or `/usr/local` and their dependencies are shared, so they are neither relocatable nor pinned. Building from source into a fixed prefix and rewriting install names to `@executable_path/../lib` avoids both. `install_name_tool` invalidates signatures, so every Mach-O is re-signed: ad hoc (`codesign -s -`) is the default, which runs locally but is blocked by Gatekeeper when the download is quarantined; Developer ID signing and notarisation need the owner's Apple account and are an owner decision. QEMU's HVF on Intel needs the `com.apple.security.hypervisor` entitlement in its signature; on Apple silicon HVF cannot run an x86 guest at all.

**Windows specifics.** MSYS2 builds run natively (no POSIX layer at run time) but each carries its DLL closure; Cygwin builds carry `cygwin1.dll` and see paths through Cygwin's translation. Either way the engine hands the tools native paths written with `/`, and the path list and sort file that `mkisofs` reads must use the spelling the tool itself compares against, or the sort weights silently do not apply and the disc's layout changes. R0 proves which form works before anything is built.

### Licensing the sidecars

The sidecars are part of the application's distribution, not of a remix disc, so they are listed with the app's own notices, not in a remix's `out/licences/`. They reuse the same machinery:

- **Inventory.** A `tools/inventory.json` in each bundle in the `inventory.json` shape, one component per tool and per bundled library (GLib, libmspack, libisoburn and libburn, zlib, pixman and the rest of QEMU's closure), with a new `origin` value `host-tool`, licence, copyright, licence texts under `tools/licences/<component>/` and the source URL and SHA-256.
- **Sources.** `tools/sources.json` in the `sources.json` shape, every archive pinned; `remix-sources`' fetcher and `folder_tar` assemble `remix-tools-src-VERSION.tar` (all source archives plus the build script and pins) in CI, published beside the bundle whenever the bundle is, which meets the GPL's "accompany with source" without a written offer.
- **Checks.** `remix-licence` gains a bundle mode that checks `tools/` against its inventory (every file a component, every component a licence text, every source pinned and present), run in CI on each host bundle; it still shares no code with the generator.
- **The app** lists the sidecars on its licence screens from `tools/inventory.json`, beside its own crates' notice.

### Honest limits of QEMU off Linux

| Host | Accelerator for the i386 guest | What it means |
|---|---|---|
| Linux x86_64 | KVM | today's numbers: a test boot of two to nine minutes |
| macOS x86_64 | HVF (`-accel hvf`), needs the hypervisor entitlement | expected to be usable; not measured |
| macOS arm64 | none: HVF runs only arm64 guests, so x86 is TCG | the test boot and the `v86` install run under emulation; expect several times slower (not measured); `--allow-tcg` is required and the timeouts must scale |
| Windows x86_64 | WHPX (`-accel whpx`) when "Windows Hypervisor Platform" is enabled, else TCG | WHPX with an i386 `pc` guest is less proven than KVM; not measured |

The engine's accelerator choice becomes `kvm` when `/dev/kvm` is writable, `hvf` on Intel macOS, `whpx` on Windows when QEMU lists it, else `tcg,thread=multi` (allowed only with `--allow-tcg`, as today). The `v86` image is a function of the install, the cold boot and the normal form, not of timing, so a TCG build should give the same `image.json` `sha256` after the normal form; that is a claim to prove on a real Mac, not a promise. GitHub's hosted macOS and Windows runners have no nested virtualisation, so CI proves the QEMU driver only against `fake-qemu` there; a real test boot on macOS and Windows is proven only by a run on a real machine.

## Locks, memory, processes and QEMU per host

| Concern | Linux | macOS | Windows |
|---|---|---|---|
| Work-folder locks (`locks/*.lock`) | std `File::try_lock` (flock) | same (flock) | same (`LockFileEx`); the holder JSON is written to a separate `.json` file, because a locked byte range cannot be read by the next process |
| Holder's start time | `/proc/PID/stat` and `/proc/stat` `btime` | not available without a new crate: `started_at` is the time the lock was taken | same as macOS |
| Disk-image lock (`fatcheck`) | `nix` `fcntl` `F_OFD_SETLK`, the kind QEMU holds | `F_SETLK` (QEMU on macOS uses process locks or none; documented as weaker) | open with `share_mode(0)` (`OpenOptionsExt`, safe): fails while QEMU has the file open |
| Memory cap (`--memory-max`) | `nix` `setrlimit(RLIMIT_AS)` soft limit; around QEMU's spawn the soft limit is raised back to the original and lowered again after `spawn` returns (`pre_exec` is unsafe and not used), single-threaded at that point | accepted and recorded, not enforced: macOS does not enforce `RLIMIT_AS` | accepted and recorded, not enforced; a job object needs a crate or `unsafe`, so it is an owner decision |
| Process group and cancel | `process_group(0)`, `signal-hook` for SIGINT and SIGTERM, exit 130 | same | `creation_flags(CREATE_NEW_PROCESS_GROUP)`; `remix` ends the tree with `taskkill /T /F` as it does today, so the engine gets no graceful stop and QEMU dies with it; the next run clears the stale `vm/` folder |
| `--events FD` | opened as `/dev/fd/FD` (safe; `File::from_raw_fd` is unsafe) | same | `--events -` only; a number is a usage error |
| QEMU identity before a signal | `/proc` (pid, start ticks, boot id, socket path on the command line), as today | the live `Child` handle; a machine from an earlier run is `UNKNOWN` and never signalled (the Python rule for an unreadable host) | same as macOS; `vmbox` is a copy, not a symlink (symlinks need a privilege) |
| QEMU monitor | HMP over `AF_UNIX` (`-monitor unix:PATH,server,nowait`), std `UnixStream` | same; socket paths stay under 104 bytes (the run folder is kept short) | HMP over `AF_UNIX` through `uds_windows`; QEMU's Windows build accepts `unix:` sockets on recent versions, which R0 confirms on the runner; the fallback is an owner decision |

The monitor is HMP (the human monitor), not QMP: the driver sends `screendump`, `sendkey` and `quit` as text lines, and the fake QEMU serves the same.

## Byte-for-byte reproducibility risks

| Risk | Where | Mitigation |
|---|---|---|
| Canonical JSON form | every document | own writer: keys sorted by code point (sorting `String`s in Rust is the same order), `": "` and `,` with two-space indent, `[]` and `{}` for empty containers, trailing newline, Python's escapes (`\"`, `\\`, `\n`, `\r`, `\t`, `\b`, `\f`, other controls as `\u00xx` in lower case) and, in ASCII mode, `\uXXXX` with surrogate pairs above U+FFFF. Never rely on `serde_json::Map` order: one crate enabling `preserve_order` anywhere in the build flips it for all |
| Floats | none found in canonical documents (durations are whole seconds); the lock holder's `started_at` is a float but is never compared | a test that fails if a canonical document carries a float; if one appears, Python's `repr` rules apply |
| Event lines | every `--events` | keys sorted, compact separators, `null` kept, UTF-8 not escaped; `remix-events::to_line` writes `v` first and drops nulls, so it is not used |
| `parts/manifest.json` | `remix-image` | `indent=1`, insertion order, no trailing newline (the one exception) |
| The kit tar | `kit` | the `tar` crate writes a 7-digit checksum field and ends with 1,024 zero bytes; Python's `tarfile` writes six digits, NUL, space and pads to a 10,240-byte record (checked in `tar` 0.4.46's source). The engine writes USTAR headers by hand (about 80 lines) and reads with the `tar` crate; a golden kit made by Python is the test |
| Number formatting | `explain` text (`f"{round(n/1e6):,} MB"`) | Python's `round` is round-half-even: use `f64::round_ties_even` and a thousands separator by hand |
| Case folding | sorting and comparing names (`str.casefold`, `.lower()`, `re.IGNORECASE`, 129 sites) | ASCII folding where names are ASCII-checked (cabinet and INF names); a differential case with non-ASCII names in `files/` decides whether a full Unicode fold is needed |
| `NFKD` | `notices.py` | `unicode-normalization`; same Unicode version is not guaranteed between Python 3.12 and the crate, so a golden with accented credits pins it |
| Regex dialect | `trim/filter.py`, `trim/apply.py` look-behind and look-ahead; `regtoinf.py` back-references in `re.sub` | rewritten as explicit edge checks and a small unescape loop; tests from the Python cases |
| TOML | `remix.toml`, data files, fork files | `tomllib` is TOML 1.0; `toml` 0.9 parses 1.0 and `toml` 1.x parses 1.1 (more permissive). Stay on 0.9 for the engine and add cases for 1.1-only syntax that Python refuses. Parser error text is not compared |
| Times | `gcab` and the ISO writer run with `TZ=UTC`, file times set to the epoch | the same `TZ=UTC` on every host; on Windows a MinGW or Cygwin tool may read `TZ` differently, so the smoke job compares `remix.cab`'s bytes across hosts |
| ISO writer flags | `isowrite.py` (cdrtools `-eltorito-*`, `-duplicates-once`; cdrkit `-b`/`-c`) | the same writer detection and flags; the path list and sort file use paths the writer compares against (Windows is R0's question) |
| Hard links in the stage | `delta/build.py` `os.link`, `-duplicates-once` | `std::fs::hard_link`; on Windows a Cygwin `mkisofs` may not see NTFS links as one inode, which changes the layout: compared in the smoke job |
| Case-insensitive file systems | extraction on macOS (APFS default) and Windows | checked: the proxy kit's 1,344 disc paths and 1,131 cabinet paths have no names that differ only in case; the engine refuses an extraction with a case collision rather than writing one file over another |
| Long paths on Windows | the work folder under `%LOCALAPPDATA%` plus ReactOS's deep paths | std handles long paths; a tool may not: R0 measures the longest stage path |
| Non-UTF-8 file names | Python carries them through surrogate escapes | the Rust engine refuses them with `folder.unsafe`; a documented difference |
| Version string | lock files and the build manifest record `0.1.0` | unchanged until R9 |

## CI changes

- **R1:** an `Engine (Rust)` job is not needed: `cargo test --workspace` in the existing `Tests`, `Tests (macOS arm64)`, `Tests (macOS x86_64)` and `Tests (Windows)` jobs already runs the new crate. The engine's tests that need a tool skip with a printed reason when it is missing, except when `REMIX_REQUIRE_TOOLS=1`, which CI sets on Linux (the image has every tool) so a missing tool fails instead of skipping.
- **R2:** `Engine parity` (Linux, the CI image, which still has `python3`): the differential harness against `engine/src`; added to `CI result`'s `needs`.
- **R0, then R8:** the macOS and Windows test jobs install the tools (Homebrew on macOS; on Windows the source R0 picks, until R11's sidecars replace both) and run with `REMIX_REQUIRE_TOOLS=1`. A `Remix build smoke (HOST)` job per host builds `remix` and `remix-engine`, makes a synthetic kit, runs `remix init` from a pattern and `remix build` (ISO target, no test boot), and uploads the lock, payload manifest, `remix.cab`, the ISO's file tree and SHA-256. An `Engine across hosts` job compares the writer-independent outputs across the five host jobs. `Engine tests (macOS)` (the Python subset) is deleted.
- **R9:** `Engine lint`, `Engine tests`, `Engine package` and `Engine parity` are deleted; `python3`, `python3-venv`, `ruff` and `pytest` leave `docker/ci/Dockerfile` (publish, then pin, two pull requests, RMX-262); `Decision ids` and `Hero banner` keep using the runner's own Python. The fake engine in `crates/remix-cli/tests/` is the Rust `fake-engine` bin from R2, so `tests/build.rs` and `tests/verify.rs` run on Windows too.
- **R10, R11, R13:** `Sidecars (PLATFORM)` jobs build each host's tool bundle twice and compare; `Bundle (PLATFORM)` jobs assemble the CLI bundle with sidecars, run `remix --json doctor` with an empty `PATH` and the synthetic smoke build; the Windows job runs `liminst check` and, once Liminal Installer builds MSIs on CI, builds and installs the MSI in the runner.
- **Not provable in CI:** a real test boot or `v86` build on macOS or Windows (no nested virtualisation on hosted runners), Gatekeeper's behaviour on a quarantined download, SmartScreen and Defender on an installed MSI, WHPX and HVF speed. Each needs a run on a real machine, recorded under `~/Documents/Liminal HQ/Remix builder/<package>/`.

## Packaging changes

- **CLI bundle:** `bin/remix` and `bin/remix-engine` (one binary folder; `remix` finds the engine beside itself), `share/remix-builder/engine.toml`, `errors/catalogue.toml`; no `remix-engine.pyz`, no `.sha256` beside the engine (the bundle's `SHA256SUMS` covers it), no Python requirement in `REQUIREMENTS.md`. Built with `--locked` and path remapping as `remix` is, so two builds give one SHA-256. Bundles for `x86_64-linux`, `aarch64-macos`, `x86_64-macos` and `x86_64-windows` (a `.zip` on Windows). With sidecars: `share/remix-builder/tools/` holds the host's tool bundle; a `-notools` variant stays for distribution packages and users who prefer their own tools.
- **`remix doctor`** checks the engine binary against `SHA256SUMS` when the bundle has one, instead of the `.pyz` beside its `.sha256`.
- **AppImage:** `bin/10-remix.hook` points `REMIX_ENGINE` at the bundled binary and stops warning about `python3`; the sidecars go under `usr/share/remix-builder/tools/`, so the AppImage carries the disc tools and QEMU (RMX-268 is amended: "never bundled" becomes "bundled as sidecars").
- **Windows installer:** `packaging/windows/installer/components.toml` gains `remix-engine.exe` in the `cli` component, a required `tools-disc` component (`xorriso`, the ISO writer, `gcab`, `cabextract`, `mtools`, `zstd` and their DLLs, with `tools.json`), an optional `tools-qemu` component (`default = true`, since the test boot and the `v86` target need it; unticked, `doctor` says so and Build offers only the ISO target), and `tools-licences` in `docs`. Liminal Installer models these as `[[component]]` entries with `files = [{ from, to }]`, `required` and `default` (its SPEC §4); `liminst check -C packaging/windows` must stay clean.
- **macOS:** a `.tar.gz` of the CLI bundle per architecture, ad hoc signed, until the app's macOS platform exists; the `.dmg` stays later (Lintel's UIK-5).
- **Engine packaging scripts:** `scripts/build-engine.sh` and the `Engine package` job are deleted at R9; `engine.toml` loses `zipapp` and `requires_python` and gains `binary = "remix-engine"`.

## What Quill and its harness change

- **Outputs:** none. `parts/`, `parts/manifest.json`, `build-manifest.json` and `image.json` are byte-compatible, and `pinned.engine.version` stays `0.1.0` until retirement, so `quill-contract/1` stands; the move to `0.2.0` at R9 is announced as a note in [quill.md](../../quill.md), not a contract bump, because no field changes shape (owner decision).
- **Invocation:** `scripts/build-v86.sh` runs `remix-engine` (the binary named by `REMIX_ENGINE`, else the bundle's, else `target/release/remix-engine` built with `cargo build --release -p remix-engine`) instead of `python3 -P -m remix_engine` with `PYTHONPATH`; `REMIX_ENGINE` set to a folder holding `remix_engine/` keeps working until R9. `--events 3` keeps working on Linux and macOS (`/dev/fd/3`).
- **Quill's side:** its harness calls `build-v86.sh` and nothing else of ours, so its scripts do not change; its machine needs either the CLI bundle or a Rust toolchain in place of Python 3.12, and its pin moves to a commit after R8. `docs/quill.md` ("Command", the version table) and `packaging/cli/QUILL.md` are updated in R8.

## Docs and decisions to amend

Rows written into `docs/decisions.md` by the lead as each package merges (ids reserved):

| Id | Row | Amends |
|---|---|---|
| RMX-293 | The engine is Rust: `crates/remix-engine`, a library and the `remix-engine` binary; the Python engine is the oracle until R9, then retired. OWNER DECISION (settled by the owner) | RMX-61 ("Rust still never re-implements the engine"), RMX-62, RMX-2, AGENTS.md's architecture rule |
| RMX-294 | `remix` still spawns the engine as a process; the library is for tests | RMX-68 |
| RMX-295 | Coexistence: `REMIX_ENGINE` accepts a binary; lookup order before and after R8 | RMX-68 |
| RMX-296 | Differential testing is the parity gate; the cases and masks | — |
| RMX-297 | Canonical JSON and event lines come from the engine's own writer, not `serde_json`'s map order or `remix-events` | — |
| RMX-298 | The kit tar is written by hand in Python's USTAR form | — |
| RMX-299 | Tool discovery: `REMIX_TOOL_<NAME>`, the sidecar folder, `PATH`; `doctor` and the receipt name the copy used | — |
| RMX-300 | Locks and the image lock per host | — |
| RMX-301 | The memory cap per host: enforced on Linux, recorded elsewhere | RMX-77, RMX-86, RMX-159 |
| RMX-302 | The QEMU driver per host: HMP over `AF_UNIX` everywhere, the accelerator order, identity only through `/proc` or a live child | — |
| RMX-303 | `--events FD` through `/dev/fd`; `-` only on Windows | RMX-69 |
| RMX-304 | The CLI bundle carries `remix-engine`, not the zipapp; bundles per host | RMX-78, RMX-268 |
| RMX-305 | CI: engine tests on five host jobs with `REMIX_REQUIRE_TOOLS`, the smoke build and the cross-host comparison; Python leaves the image at R9 | RMX-261, RMX-264 |
| RMX-306 | Sidecars: pinned, built from source per host, `tools/sidecars.toml` | RMX-268 |
| RMX-307 | Sidecar licensing: `tools/inventory.json` with origin `host-tool`, the source tarball, `remix-licence` bundle mode | RMX-74 (adds a document, not a rule change) |
| RMX-308 | The Windows installer's `tools-disc` and `tools-qemu` components | RMX-78 |
| RMX-309 | QEMU acceleration per host and what TCG means for Apple silicon | — |
| RMX-310 | Engine version stays `0.1.0` through parity, `0.2.0` at retirement; Quill's contract is not bumped | — |
| RMX-311 | WP-RMX-16 (an engine through WSL 2 or a container) is superseded by the native engine | RMX-16, RMX-78 |
| RMX-312 | Spare, for what R0 finds on Windows | — |

Docs to change, each in the package that changes the behaviour: `AGENTS.md` and `CLAUDE.md` (project status, toolchain, architecture rule, layout, testing commands), `SPEC.md` (engine and hosts), `docs/engine.md` (whole page), `docs/briefs/engine/INTERFACES.md` ("Runs as", "Finding it", "Memory cap", the event example's key order, the `--measure-sources` exception to "never opens a socket"), `docs/packaging.md`, `docs/ci-image.md`, `docs/quill.md`, `docs/cli.md` (`doctor`), `docs/testing.md`, `packaging/cli/README.md` and `REQUIREMENTS.md`, `packaging/windows/README.md`, `packaging/macos/README.md`, `engine.toml`, `docs/work-packages.md` and `docs/progress.md` (the lead's).

## Risks

1. **Windows tools.** Whether `xorriso`, cdrtools `mkisofs`, `gcab`, `cabextract` and `mtools` exist as native builds that accept Windows paths, and whether `mkisofs`'s sort file matches its own path spelling, is unknown until R0 runs. If it fails, the fallback is a different writer on Windows (`xorriso -as mkisofs`), which is a behaviour change with its own bytes and a later package.
2. **Byte parity in corners.** Case folding, NFKD, TOML 1.0 versus 1.1, number formatting and look-around regexes are each small, and each can break a hash; the harness catches what its cases cover, and no more.
3. **cdrtools licensing.** cdrtools combines GPL-2.0 programs with CDDL libraries; some distributions refuse to ship the binaries. Shipping `mkisofs` as a sidecar needs the owner's call (OPEN-QUESTIONS); `genisoimage` (GPL-2.0 only) or `xorriso -as mkisofs` avoids it but changes the ISO's bytes.
4. **QEMU on Windows and macOS.** WHPX and HVF behaviour, `AF_UNIX` monitor sockets on Windows, and TCG speed on Apple silicon are unproven; CI cannot prove them.
5. **Size.** QEMU dominates the bundle; a minimal build is work and must keep AC'97, `std` VGA and the `pc` machine.
6. **Signing.** Unsigned sidecars on macOS are blocked when quarantined; notarisation needs an Apple account; Windows Defender may flag unsigned tools.
7. **Effort concentration.** `schema.py` (812 lines of key tables), `delta/` and `vm/` are where most of the time goes; `schema` must produce exactly the committed JSON.
8. **Two engines drifting.** Any Python change during the port must land in both or be frozen; the rule is that `engine/` is frozen to fixes from W1 until R9, each fix landing in both with a differential case.

## Effort

| Package | What | Rust lines (estimate) | Builder-days |
|---|---|---|---|
| [R0](WP-RMX-R0.md) | Windows and macOS tool survey (spike) | 0 (a workflow and a doc) | 1 to 2 |
| [R1](WP-RMX-R1.md) | Foundations: crate, CLI table, core, host, doctor | 2,000 | 3 to 4 |
| [R2](WP-RMX-R2.md) | Differential harness, testkit, `remix` lookup | 1,800 | 3 to 4 |
| [R3](WP-RMX-R3.md) | Disc reading, schema, recipe, lock | 2,800 | 4 to 5 |
| [R4](WP-RMX-R4.md) | Kit, inventory, notices, trim data | 2,500 | 4 to 5 |
| [R5](WP-RMX-R5.md) | `remix-iso`: ISO writer, cabinet, delta, trim | 3,800 | 6 to 8 |
| [R6](WP-RMX-R6.md) | VM driver and `remix-verify` | 2,700 | 5 to 7 |
| [R7](WP-RMX-R7.md) | `remix-image` | 1,800 | 4 to 5 |
| [R8](WP-RMX-R8.md) | Switch-over: default engine, host CI, packaging, Quill | 600 plus scripts | 3 to 4 |
| [R9](WP-RMX-R9.md) | Retirement of the Python engine | negative | 1 to 2 |
| [R10](WP-RMX-R10.md) | Sidecars for Linux and macOS | scripts | 5 to 7 |
| [R11](WP-RMX-R11.md) | Sidecars for Windows | scripts | 6 to 10 |
| [R12](WP-RMX-R12.md) | Sidecar licensing | 800 | 3 to 4 |
| [R13](WP-RMX-R13.md) | Bundles and installers | scripts and descriptors | 4 to 6 |

About 34 to 44 builder-days for the engine (R0 to R9) and 18 to 27 for the sidecars (R10 to R13), plus lead review and the real-machine runs on macOS and Windows that only the owner's hardware can do.

## Later: tools that could become crates

Not in this plan. Each would remove a sidecar and a licence obligation, and each would change bytes or proof:

| Tool | Possible crate or code | What it would risk |
|---|---|---|
| `zstd` | `zstd` crate (C `libzstd` through `zstd-sys`; 0.14 is in the local registry) | the parts' bytes depend on the library version and parameters, not the CLI's; must match the pinned CLI's output or Quill's state is invalidated |
| `cabextract` (reading) | a Rust MSZIP and LZX reader (none checked) | LZX correctness on ReactOS's cabinet; a reader bug hides a guard mismatch |
| `gcab` (writing) | a Rust MSZIP cabinet writer (about 400 lines with `flate2`) | Setup's decoder needs each block to inflate on its own; the bytes of `remix.cab` change, so every lock and payload hash moves |
| `mtools` (reading) | the engine already has a FAT walker (`image/fatwalk.py`) | small: reading files from FAT32 is already half there |
| `xorriso` (reading) | an ISO 9660 reader (the engine already parses descriptors) | Joliet and Rock Ridge are not used on these discs, so the risk is moderate |
| `mkisofs` (writing) | a Rust ISO 9660 and El Torito writer | the largest: the layout is the disc's bytes, FreeLoader's name rules, the hybrid MBR; a new writer is a new golden set |
| QEMU | none | not replaceable |

## Rules every brief shares

- **Writing.** Canadian English, real em dashes, sentence case, no hard-wrapped markdown, SPDX headers on every Rust, TOML, YAML and shell file. Rust is rustfmt with hard tabs, toolchain 1.98.0, `unsafe` forbidden, `missing_docs` warned.
- **Checks before a pull request:** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` (tests under `ulimit -v 4000000` on Linux; `rustc` without it), `bash scripts/check-headers.sh`, markdownlint, `python3 scripts/check-ids.py`. Prefer `cargo check`; each concurrent builder uses its own `CARGO_TARGET_DIR` under `/mnt/games/scratch/remix-builder/target/wp-rmx-r<n>` and deletes it on merge (RMX-67).
- **The oracle is not edited** except for a fix that lands in both engines with a differential case, approved by the lead.
- **Real-disc and QEMU runs** use the proxy disc under `/mnt/games/scratch/remix-builder/base/`, `REMIX_WORK=/mnt/games/scratch/remix-builder/work`, one QEMU at a time (`locks/qemu.lock`), 20 GB free on `/mnt/games`.
- **Evidence** to `~/Documents/Liminal HQ/Remix builder/WP-RMX-R<n>/` with a `NOTES.md` on what each item shows and does not verify.
- **Docs and decisions:** `SPEC.md`, `docs/decisions.md`, `docs/work-packages.md` and `docs/progress.md` are the lead's; a builder puts the rows it wants under "Decision rows for the lead" in its pull request.
- **Git:** one branch per package (`feat/rust-engine-<topic>`), explicit `git add` paths, Conventional Commits from a file, never push or merge unless asked.
