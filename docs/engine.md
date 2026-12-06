# The engine

`remix-engine` is the standard-library Python package in `engine/` that reads, rewrites and verifies Afterglow discs. The `remix` command line and the app call it as a child process; the contracts between them are in [`docs/briefs/engine/INTERFACES.md`](briefs/engine/INTERFACES.md). It needs Python 3.12 or later and installs nothing at run time.

## Running it

From a checkout, with no install:

```sh
cd engine/src
python3 -m remix_engine --help
python3 -m remix_engine probe ISO --json
python3 -m remix_engine doctor
```

Python's isolated mode (`-I`) drops the current folder from the module search path, so `python3 -I -m remix_engine` works only once the package is installed (`pip install ./engine`) or runs from the zipapp. After an install the `remix-engine` console script does the same.

Standard output carries results only. Logs go to standard error as `[tag HH:MM:SS] text`, and events go to `--events FD`. Exit codes: 0 success, 1 the command failed, 2 a usage error. A command whose package has not landed exits 1 with `remix-engine NAME: not built yet (WP-RMX-n)`.

## Commands today

- `probe ISO [--json]` says what a disc is: `afterglow-fork`, `rl-disc` or `unknown`, its volume, publisher, boot entry, Setup hooks, detected features and file count. It reads the disc with `xorriso` and extracts three small INF files into the work folder. A file that is missing or not an ISO exits 1 with `base.missing`.
- `doctor [--json]` lists each tool's path and version, whether `/dev/kvm` is usable, free space where the work folder is, and memory. It exits 1 when `xorriso`, an ISO writer (`mkisofs` or `genisoimage`), `gcab` or `cabextract` is missing.
- `schema`, `explain`, `lock`, `inventory`, `kit`, `remix-iso`, `remix-verify` and `remix-image` are stubs until their packages land.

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
