# The engine

`remix-engine` is the standard-library Python package in `engine/` that reads, rewrites and verifies Afterglow discs. The `remix` command line and the app call it as a child process; the contracts between them are in [`docs/briefs/engine/INTERFACES.md`](briefs/engine/INTERFACES.md). It needs Python 3.12 or later and installs nothing at run time.

## Running it

From a checkout, with no install:

```sh
PYTHONPATH=engine/src python3 -P -m remix_engine --help
PYTHONPATH=engine/src python3 -P -m remix_engine probe ISO --json
PYTHONPATH=engine/src python3 -P -m remix_engine doctor
```

This is how `remix` runs it (RMX-68): `-P` keeps the current folder off the module path, and `PYTHONPATH` names `engine/src` or `remix-engine.pyz`. Python's isolated mode (`-I`) ignores `PYTHONPATH`, so `python3 -I -m remix_engine` works only once the package is installed (`pip install ./engine`). After an install the `remix-engine` console script does the same.

Standard output carries results only. Logs go to standard error as `[tag HH:MM:SS] text`, and events go to standard output with `--events -` (which then carries only event lines) or to `--events FD` (RMX-69). Exit codes: 0 success, 1 the command failed, 2 a usage error, 130 cancelled (RMX-70). Every command is built; the stub mechanism (`STUB = True`, exit 1 with `not built yet`) stays for future commands.

## Packaging

`bash scripts/build-engine.sh OUT_DIR` makes `OUT_DIR/remix-engine.pyz` and `OUT_DIR/remix-engine.pyz.sha256`: the package from `engine/src` in one zipapp (`#!/usr/bin/env python3`, entry point `remix_engine.__main__:main`, about 165 KB). It runs on any Python 3.12 or later with nothing installed and no network. `python3 remix-engine.pyz --version` and `python3 -P -m remix_engine` with `PYTHONPATH=remix-engine.pyz` are the same program.

- **Reproducible.** The script copies the package to a staging folder, leaves out `__pycache__`, writes `remix_engine/_build.py` (`VERSION` and `TOOLS` from `engine.toml`, `COMMIT` from `git rev-parse HEAD`, or `unknown` outside git) and a `remix_engine/COMMIT` file, gives every entry the date 1980-01-01 and the same modes, and packs the files in sorted order. Two runs on one commit give the same bytes whatever the umask, clock or time zone; CI builds twice and compares. A checkout has no `_build.py` (it is ignored by git), so `__init__.py` falls back to `0.1.0` and `unknown`.
- **Data files.** `remix_engine/data/*.toml` and `remix_engine/data/trim/*.toml` are packed with the code and read through `importlib.resources`, so `kit` and `inventory` work from the archive exactly as from a checkout; a test compares the two.
- **Identity.** `remix-engine --version` prints `remix-engine 0.1.0 (COMMIT)`, answered before the commands are imported (about 10 ms). `doctor` says whether the engine runs from a `zipapp` or a `checkout` and warns, never fails, when a tool's version differs from the one in `engine.toml`'s `[tools]`; a zipapp carries the table inside, a checkout reads `engine.toml`.
- **How `remix` finds it**, first match wins: `$REMIX_ENGINE` (a path to the `.pyz` or to `engine/src`; when it is set nothing else is tried), `remix-engine.pyz` beside the `remix` binary, `../share/remix-builder/remix-engine.pyz` relative to the binary, then `engine/src` found by walking up from the binary in a checkout. Then it runs `python3 -P -m remix_engine …` with `PYTHONPATH` set to what it found. When none exists the error is `engine.missing`, naming the paths tried. `remix` runs `--version` once per process and expects the first word to be `remix-engine`.
- **Where it ships.** The CLI bundle and the Linux app packages carry it at `share/remix-builder/remix-engine.pyz` with its `.sha256` ([packaging.md](packaging.md)); nothing is published, tagged or attached to a release.

## Commands today

- `probe ISO [--json]` says what a disc is: `afterglow-fork`, `rl-disc` or `unknown` (RMX-91), its volume, publisher, boot entry, Setup hooks, detected features and file count. It reads the disc with `xorriso` and extracts three small INF files into the work folder. A file that is missing or not an ISO exits 1 with `base.missing`.
- `doctor [--json]` lists each tool's path and version, whether `/dev/kvm` is usable, free space where the work folder is, and memory. It exits 1 when `xorriso`, an ISO writer (`mkisofs` or `genisoimage`), `gcab` or `cabextract` is missing.
- `schema [--json]` prints the recipe schema, every key a remix can set; the committed copy is `engine/schema/recipe-schema.json`, which `remix-model` embeds, and tests on both sides fail on drift (RMX-71, RMX-147, RMX-148).
- `explain --dir REMIX [--kit KIT] [--json]` says what the recipe resolves to and what each setting changes; refused keys are listed, and it still exits 0 (RMX-96).
- `lock --dir REMIX [--kit KIT] [--check]` writes `remix.lock.json`, or with `--check` exits 1 with `lock.drift` naming the first thing that drifted (RMX-95, RMX-100).
- `inventory --kit KIT [--dir REMIX] --out FILE [--fork DIR] [--iso ISO]` writes the licence inventory of the base kit, and of a remix on it (RMX-104 to RMX-114).
- `kit --iso ISO --out KIT.tar [--fork DIR] [--fork-commit SHA] [--measure-sources] [--yes]` makes the base kit of a fork disc: `kit.json`, `disc-tree.json`, `cab-tree.json`, `base.json`, `inventory.json`, `sources.json`, the disc's `notices/` and `SHA256SUMS` (RMX-115 to RMX-122). `--measure-sources` is the engine's only network path, and asks first (RMX-121).
- `remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd]` builds the remix disc ([iso.md](iso.md)).
- `remix-verify --dir REMIX --kit KIT --build STAGE --out DIR [--keep-disk] [--allow-tcg] [--timeout SECONDS]` test-boots the remix's install CD under QEMU with KVM and writes `report.json`, `screenshots/`, `remix.log`, `serial.txt` and `qemu.log` into DIR (what it proves is in [remix-model.md](remix-model.md)). It holds `locks/qemu.lock`, so one QEMU runs at a time, and it keeps the disk in `vm/` only with `--keep-disk`. A boot takes about two to nine minutes with KVM, the longest being the first text-mode copy with a cold disc cache.
- `remix-image --dir REMIX --kit KIT --build STAGE --out DIR [--keep-image] [--allow-tcg] [--timeout SECONDS] [--shots DIR]` installs the remix in QEMU, cold-boots the result, applies the normal form and writes the `v86` parts into DIR ([v86.md](v86.md), RMX-170 to RMX-179). It needs `remix.target = "v86"`.
- `remix-verify` and `remix-image` also check a trimmed remix's installed disk (`check_trim`): no left-off file or folder, no left-off registry value, no shortcut to a missing file and no empty Start menu folder ([trim.md](trim.md)).
- `--memory-max BYTES`, which `remix` passes before every command (RMX-77, RMX-86), sets the engine's own soft `RLIMIT_AS`; QEMU is started with the limit lifted (RMX-159).

## Hosts

The engine is tested in CI on Linux (all of it, in the CI image) and on macOS (the part that works). It does not run on Windows.

| Host | Status | Evidence |
|---|---|---|
| Linux | supported: every test, `remix build` and the test boot | the `Engine tests`, `Engine package` and `CLI bundle` jobs |
| macOS (Intel, `macos-15-intel`, required; Apple silicon, `macos-latest`, reported only) | partial: probe, schema, recipe, lock, kit, inventory, hashing, the ISO reader and writer, and the CLI pass; build, trim, image and verify do not | `Engine tests (macOS x86_64)` gates and `Engine tests (macOS arm64)` reports, each running the passing files; the first full run had 88 failures and 31 errors in 15 files, from GNU `cp` flags (`cp: illegal option -- -`), `fcntl.F_OFD_SETLK`, `RLIMIT_AS`, `scripts/build-engine.sh` and a QEMU that is not installed |
| Windows | not supported: the package imports `fcntl` (`locks.py`, `vm/fatcheck.py`) and `resource` (`memory.py`), which do not exist there | `python -c "import fcntl"` fails on `windows-latest`; the `Tests (Windows)` job says so and runs no engine test |

The macOS gaps are portability work for the engine (use `shutil` or `cp -R` without GNU flags, `F_SETLK` where `F_OFD_SETLK` is missing, tolerate `RLIMIT_AS`), not for the Rust crates. Tests that need the engine skip with a printed reason where it does not run: `the_embedded_schema_is_what_the_engine_prints` on Windows, and `tests/build.rs` and `tests/verify.rs`, which are compiled out there (`tests/hosts.rs` prints the reason).

## The work folder

`--work DIR`, else `$REMIX_WORK`, else `~/.cache/remix-builder` (`%LOCALAPPDATA%\remix-builder` on Windows). It is refused inside a git checkout or a remix folder. Subfolders: `dl/`, `kits/`, `extract/<iso sha256>/`, `stage/`, `vm/`, `locks/` and `sources/`. Large discs and images belong on a disk with room: on a machine where the home folder is tight, point `REMIX_WORK` somewhere roomier. Never use a RAM disk.

## The tools

| Tool | Used for |
|---|---|
| `xorriso` | reading and extracting discs |
| `mkisofs` or `genisoimage` | writing the remix disc, and the test fixture disc |
| `gcab`, `cabextract` | writing `remix.cab`; listing and hashing `reactos.cab` |
| `mcopy` (`mtools`) | reading the installed FAT32 disk after a test boot |
| `qemu-system-i386`, `qemu-img`, `/dev/kvm` | the test boot and the `v86` image |
| `zstd` | the `v86` parts |

Two builds on one machine are byte for byte the same. The two ISO writers are different programs (cdrtools `mkisofs` 3.02a09 and cdrkit `genisoimage` 1.1.11) and are not promised to lay a disc out identically, so the same recipe built with each writer may give discs with different bytes and hashes; both are read back and checked the same way. Goldens and pinned hashes are made with `mkisofs` 3.02a09; the build's log and result name the writer used. The tests that write fixture discs use whichever writer is installed (cdrtools and cdrkit spell the El Torito options differently).

## Developing

```sh
cd engine
ulimit -v 4000000 && timeout 600 python3 -m pytest -q
ruff check . && ruff format --check .
```

Files use tabs, including Python (`ruff format` is set to `indent-style = "tab"`). Tests that need the proxy disc carry the `disc` marker and are not selected by default; run them with `python3 -m pytest -m disc`, with `REMIX_PROXY_ISO` pointing at the disc if it is not in the scratch folder. The synthetic fork disc used by every other test is built by `tests/fakedisc.py` from `tests/fixtures/synthetic-fork/`, which holds no ReactOS binary.
