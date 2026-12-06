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

Standard output carries results only. Logs go to standard error as `[tag HH:MM:SS] text`, and events go to standard output with `--events -` (which then carries only event lines) or to `--events FD` (RMX-69). Exit codes: 0 success, 1 the command failed, 2 a usage error, 130 cancelled (RMX-70). A command whose package has not landed exits 1 with `remix-engine NAME: not built yet (WP-RMX-n)`.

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
- `remix-image` (WP-RMX-15) is a stub until its package lands.
- `--memory-max BYTES`, which `remix` passes before every command (RMX-77, RMX-86), is not accepted yet; it lands as a small engine change after WP-RMX-3.

## The work folder

`--work DIR`, else `$REMIX_WORK`, else `~/.cache/remix-builder`. It is refused inside a git checkout or a remix folder. Subfolders: `dl/`, `kits/`, `extract/<iso sha256>/`, `stage/`, `vm/`, `locks/` and `sources/`. Large discs and images belong on a disk with room: on a machine where the home folder is tight, point `REMIX_WORK` somewhere roomier. Never use a RAM disk.

## The tools

| Tool | Used for |
|---|---|
| `xorriso` | reading and extracting discs |
| `mkisofs` or `genisoimage` | writing the remix disc, and the test fixture disc |
| `gcab`, `cabextract` | writing `remix.cab`; listing and hashing `reactos.cab` |
| `mcopy` (`mtools`) | reading the installed FAT32 disk after a test boot |
| `qemu-system-i386`, `qemu-img`, `/dev/kvm` | the test boot and the `v86` image |
| `zstd` | the `v86` parts |

## Developing

```sh
cd engine
ulimit -v 4000000 && timeout 600 python3 -m pytest -q
ruff check . && ruff format --check .
```

Files use tabs, including Python (`ruff format` is set to `indent-style = "tab"`). Tests that need the proxy disc carry the `disc` marker and are not selected by default; run them with `python3 -m pytest -m disc`, with `REMIX_PROXY_ISO` pointing at the disc if it is not in the scratch folder. The synthetic fork disc used by every other test is built by `tests/fakedisc.py` from `tests/fixtures/synthetic-fork/`, which holds no ReactOS binary.
