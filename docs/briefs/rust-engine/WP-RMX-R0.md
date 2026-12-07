# WP-RMX-R0 — Windows and macOS tool survey (spike)

Prove, on GitHub's hosted runners, which builds of the engine's external tools run on Windows and macOS and behave as the engine needs, before any Windows sidecar or engine code depends on them. No engine code. Read [README.md](README.md) ("Tool discovery and sidecars", "Byte-for-byte reproducibility risks"), `engine/src/remix_engine/isowrite.py`, `cab.py`, `isoread.py`, `vm/mtools.py`, `vm/vm.py` and `engine/tests/fakedisc.py`.

## Why

The Windows goal rests on tools whose Windows builds this project has never run: cdrtools `mkisofs` (or `genisoimage`), `xorriso`, `gcab`, `cabextract`, `mtools`, `zstd` and QEMU with an `AF_UNIX` monitor. If one is missing or reads paths differently, the plan changes (a different ISO writer on Windows, a TCP monitor), so this runs first and in parallel with WP-RMX-R1.

## Finish line

1. `.github/workflows/tool-survey.yml`, `workflow_dispatch` only (never in `ci.yml`, never required), actions pinned by commit, with jobs on `windows-latest`, `macos-latest` and `macos-15-intel`. Each job installs candidates and runs `scripts/tool-survey.sh` (bash; on Windows under the runner's Git Bash or MSYS2) and uploads its report.
2. For each tool and each candidate source, the report records: where it came from (MSYS2 UCRT64 package, MSYS2 MSYS package, Cygwin package, upstream Windows build, Homebrew, built from source), the exact version and the SHA-256 of the package or archive, the installed size with its DLL or dylib closure, and the result of each probe below.
3. Probes, each the engine's real command line (copied from the Python source, not paraphrased):
   - the synthetic disc from `engine/tests/fixtures/synthetic-fork` written with `fakedisc.py`'s flags for the writer found, then with `isowrite.py`'s flags with a `-path-list` and a `-sort` file whose paths are written the way the engine would on that host (`C:/…`, `/c/…`, `/cygdrive/c/…`): does the sort apply (compare file extents with `xorriso -find … -exec report_lba`), and are two writes byte-identical;
   - `xorriso -osirrox on -indev ISO -extract / DIR` and the probe's `-pvd_info` and `-report_el_torito` output;
   - `gcab -c -z` with `TZ=UTC` and fixed file times: are the cabinet's bytes equal to the Linux runner's for the same inputs (the job on `ubuntu-24.04` in the CI image produces the reference);
   - `cabextract -l`, `-p`, `-F`;
   - `mformat`, `mmd`, `mcopy`, `mdir`, `mtype` on a 64 MiB image with a 1 MiB partition offset (`vm_support.make_fat_image`);
   - `zstd -19 -T1 -q -c` on an 8 MiB chunk: bytes equal to Linux's;
   - `qemu-system-i386 -version`, `-accel help`, and a start with `-monitor unix:PATH,server,nowait -display none -nic none` and no disk: does the socket appear, does `info version` answer over it (on Windows, through a tiny PowerShell or Python client on the runner, not engine code);
   - the longest stage path the proxy kit implies (`disc-tree.json` from the synthetic kit plus 120 characters of work folder) through each tool on Windows.
4. `docs/briefs/rust-engine/TOOL-SURVEY.md`: one table per host (tool, source, version, size, each probe's result), the recommended source for each tool and host, and what failed with the exact error. It answers OPEN-QUESTIONS rows Q-WIN-TOOLS, Q-WIN-MONITOR and Q-WRITER-WIN with evidence.

## Owns

`.github/workflows/tool-survey.yml`, `scripts/tool-survey.sh`, `docs/briefs/rust-engine/TOOL-SURVEY.md`.

## Must not touch

`.github/workflows/ci.yml`, `engine/`, `crates/`, `docker/`, `packaging/`, `docs/decisions.md`, `SPEC.md`. Never push or dispatch the workflow without the owner's word: the builder writes it, `actionlint` checks it, and the lead asks the owner to dispatch it from the branch.

## Budget

Each job under 30 minutes; the script under 400 lines; nothing cached between runs.

## Tests

`actionlint` and `zizmor` clean; `shellcheck` on the script; the script also runs on this Linux machine (`bash scripts/tool-survey.sh linux`) and produces the reference outputs.

## Evidence

The three runs' reports and artefacts in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R0/`, with what each proves (a tool ran and produced bytes) and does not (behaviour at the proxy disc's scale; a real test boot).

## Interfaces

**Exposes:** TOOL-SURVEY.md, the per-host source choice R8, R10 and R11 build on. **Consumes:** nothing but the fixtures.

## Estimate

1 to 2 builder-days, mostly waiting on runs.
