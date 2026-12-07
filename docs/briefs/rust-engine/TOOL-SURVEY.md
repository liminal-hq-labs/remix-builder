# Tool survey: which builds of the engine's tools run on Windows and macOS

The result of WP-RMX-R0: the engine's external tools, each run with the engine's own command line on GitHub's hosted runners (`ubuntu-24.04` in the CI image, `windows-latest`, `macos-latest` on Apple silicon and `macos-15-intel`). Nothing was booted. It answers Q-WIN-TOOLS, Q-WIN-MONITOR and Q-WRITER-WIN in [OPEN-QUESTIONS.md](OPEN-QUESTIONS.md), and records the QEMU installer finding the owner asked for.

How to read it. The probes are in `scripts/tool-survey.sh` (with `scripts/tool-survey-helper.py` for the parts that must behave the same on every host and `scripts/tool-survey-monitor.ps1` for the Windows monitor client), run by `.github/workflows/tool-survey.yml`. Every command line is copied from `isowrite.py`, `cab.py`, `isoread.py`, `probe.py`, `vm/mtools.py`, `vm/vm.py` and `image/parts.py`, and from `fakedisc.py` and `vm_support.py`. The disc is the synthetic fork (`engine/tests/fixtures/synthetic-fork`) with a fixed stand-in for `i386/reactos.cab`, every file time set to 2026-01-01 UTC. "Normalised" means the ISO after the engine's own date fix (`fix_descriptor_dates`, `fix_record_dates`, the "MKI" sector blanked), so two ISOs compare as the engine would compare them. The runs are workflow runs 47880828741 (all hosts, the macOS arm64 numbers) and 47885063987 (the Windows, Linux and macOS Intel numbers), on pull request 8. Raw reports (`probes.tsv` per run, logs, the normalised ISOs, package lists and checksums) are in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R0/`.

## Summary

| Question | Answer |
|---|---|
| Does cdrtools `mkisofs` 3.02a09 run on Windows? | Yes, built from the unmodified source under Cygwin and under MSYS (`mkisofs 3.02a09 (x86_64-pc-cygwin)`), with a one-line compiler flag and a rules shim. There is no native MinGW build; it carries `cygwin1.dll` or `msys-2.0.dll`. No package exists in MSYS2 or Cygwin. |
| Does `-sort` apply, and with which path spelling? | Yes, with every spelling tried (`C:/x`, `/c/x`, `/cygdrive/c/x`) under Cygwin, and with all three under MSYS. It applies on Linux and macOS too. Without a sort file the same check fails, so the check can tell. |
| Is the ISO the same on every host? | After the date fix, the only bytes that differ are the 12 bytes of the System Identifier in each of two descriptors (24 bytes in all): `LINUX`, `Mac OS X`, `Win32/Cygwin`. With `-sysid LINUX` the cdrtools ISO is byte-identical on Linux, macOS arm64, macOS Intel, Cygwin and MSYS (`1d77ac4bc633…`), and cdrkit's is identical on Linux and Cygwin (`d8f1665c6ebe…`). |
| Is `remix.cab` the same on every host? | Yes: `1a690d430e39…` from `gcab` 1.6 on Linux, macOS (both), MSYS2 (UCRT64) and Cygwin, with `TZ=UTC` and fixed file times. |
| Are the zstd parts the same? | Yes from 1.5.7 on: `6cc5a6f90524…` on Linux (built from source), macOS (1.5.7 and 1.6.0), MSYS2, Cygwin and the upstream Windows zip. Ubuntu's 1.5.5 gives `229d02dca65a…`, so the pin must be 1.5.7 or later. |
| Does QEMU's `AF_UNIX` monitor work on Windows? | Yes. `-monitor unix:PATH,server,nowait` makes the socket in 0.13 to 0.15 seconds, and `info version` and `info status` answer over it from a .NET `AF_UNIX` client (the same Winsock API `uds_windows` wraps). Loopback TCP works too. Python on Windows cannot do `AF_UNIX`, so the Python engine could not have used it. |
| What cannot be done on Windows as the engine does it today? | Read a cabinet with `cabextract -p` from the MSYS2 build (text mode: `\n` becomes `\r\n`); write a cabinet from a path longer than 260 characters with the MSYS2 `gcab`; pass an absolute `C:/…` destination to `mcopy`; pass `C:/…` to an MSYS or Cygwin program (silently nothing, or an error). Each has a workaround below. |

## Linux (reference): `ubuntu-24.04` in the CI image

The packages are the image's own (dpkg). Sizes are the executable, then the loaded libraries (`ldd`).

| Tool | Source | Version | Size | Probes |
|---|---|---|---|---|
| `xorriso` | Ubuntu package | 1.5.6 | 14 KB + 4.7 MB | extract, `-pvd_info`, `-report_el_torito`, `report_lba`: ran |
| `genisoimage` (also `mkisofs`) | Ubuntu package (cdrkit) | 1.1.11 | 0.7 MB + 2.7 MB | fakedisc flags and `-path-list` with `-sort`: ran; sort applied; two writes identical after the date fix |
| `mkisofs` 3.02a09 | built from source in the job, SHA-256 of `cdrtools-3.02a09.tar.bz2` `aa28438f458ef3f314b79f2029db27679dae1d5ffe1569b6de57742511915e81` | 3.02a09 | 0.6 MB | same; sort applied; normalised `1d77ac4bc633…` |
| `gcab` | Ubuntu package | 1.6 | 23 KB + 8.3 MB | `-c -z` (engine form, with and without `--`, fakedisc form): ran, 120 bytes, `1a690d430e39…` |
| `cabextract` | Ubuntu package | 1.11 | 36 KB + 2.2 MB | `-l`, `-q -p`, `-q -p -F`, `-d`: ran, bytes equal to the input |
| `mtools` | Ubuntu package | 4.0.43 | 0.2 MB + 2.1 MB | `mformat`, `mmd`, `mcopy`, `mdir`, `mtype` on 64 MiB with a 1 MiB offset: ran |
| `zstd` | Ubuntu package; and 1.5.7 built from source (SHA-256 of `zstd-1.5.7.tar.gz` `eb33e51f49a15e023950cd7825ca74a4a2b43db8354825ac24fc1b7ee09e6fa3`) | 1.5.5; 1.5.7 | 1.0 MB + 2.6 MB | `-19 -T1 -q -c` on 8 MiB: round trip ok; 1.5.5 gives `229d02dca65a…`, 1.5.7 gives `6cc5a6f90524…` |
| `qemu-system-i386` | Ubuntu package | 8.2.2 | 26.4 MB + 26.1 MB | `-version`, `-accel help` (`tcg kvm`), `unix`, `tcp` and `chardev` monitors: ran; `-accel kvm`: `Could not access KVM kernel module: No such file or directory` (no KVM on hosted runners) |

## macOS: Homebrew

Homebrew bottles (`arm64_tahoe` on `macos-latest`, `sonoma` on `macos-15-intel`). Size is the executable, then the non-system dylibs (`otool -L`, recursively); a bottle's tools are mostly static, so the closure is small. The bottle's SHA-256 is in the run's `brew-bottle-sha256.txt`.

| Tool | Apple silicon | Intel | Probes (both) |
|---|---|---|---|
| `xorriso` | 1.5.8.pl02, 1.6 MB | 1.5.8.pl02, 1.6 MB | extract, `-pvd_info`, `-report_el_torito`, `report_lba`: ran. `-as mkisofs` writes a disc but ignores `-sort`; not a drop-in |
| `mkisofs` (cdrtools) | 3.02a09, 0.6 MB | 3.02a09, 0.6 MB | fakedisc flags and sorted path list: ran; sort applied; two writes identical after the date fix; normalised `292bd916ea44…`, and with `-sysid LINUX` `1d77ac4bc633…` (equal to Linux) |
| `gcab` | 1.6, 38 KB + 6.7 MB | 1.6, 25 KB + 5.9 MB | `1a690d430e39…` |
| `cabextract` | 1.12, 90 KB | 1.11, 105 KB | `-l`, `-q -p`, `-q -p -F`, `-d`: ran, bytes equal |
| `mtools` | 4.0.50, 196 KB | 4.0.49, 156 KB | all five commands ran; the absolute destination of `mcopy` works |
| `zstd` | 1.6.0, 233 KB + 0.3 MB | 1.5.7, 167 KB + 0.3 MB | `6cc5a6f90524…` |
| `qemu-system-i386` | 11.1.3, 26.0 MB + 29.8 MB | 11.1.0, 25.0 MB + 28.7 MB | `-version` ran; `-accel help` lists `tcg` only; `unix`, `tcp`, `chardev` monitors answered; `-accel hvf`: `qemu-system-i386: -accel hvf: invalid accelerator hvf` |
| `qemu-system-x86_64` | `-accel help`: `tcg` only | `-accel help`: `tcg hvf`; `-accel hvf` started and answered `VM status: running` | |

Not tried: building cdrtools from source on macOS. The 3.02a09 `configure` fails on Apple silicon (`checking host system type... Invalid configuration 'unknownCPU-unknownMFR-unknownOS': machine 'unknownCPU-unknownMFR' not recognized`) and with the default flags on Intel (`configure: error: installation or configuration problem: C compiler cannot create executables.`). Homebrew's bottle works.

## Windows: MSYS2

`msys2/setup-msys2` with `pacman` on the runner. Two runs, one with `/ucrt64/bin` first on `PATH` and one with `/usr/bin` first; they resolve the same files, because no tool exists in both. Package SHA-256 values are in `pacman-package-sha256.txt`. The Windows `msys` packages link `msys-2.0.dll`; the `mingw-w64-ucrt-x86_64` ones are native Windows programs with no POSIX layer.

| Tool | Source | Version | Size | Probes |
|---|---|---|---|---|
| `xorriso` | `msys/xorriso` (MSYS runtime) | 1.5.8.2 | 1.7 MB + 5.3 MB | runs, but only with `/c/…` paths: given `D:/…` it extracts 0 files and returns 0; the writer mode is not usable (below) |
| `mkisofs`, `genisoimage` | none: `error: target not found: cdrtools`, `cdrkit`, `genisoimage`, `mingw-w64-ucrt-x86_64-cdrtools`, `-cdrkit`, `-genisoimage` | | | built from source (below) |
| `mkisofs` 3.02a09 | built from source under `MSYSTEM=MSYS` with `CC="gcc -std=gnu89 -w"`, `OSNAME=cygwin32_nt` | 3.02a09 (`--`) | | all three spellings write; sort applied with each; two writes identical; normalised `85921161b1bc…`, `-sysid LINUX` `1d77ac4bc633…` (equal to Linux) |
| `gcab` | `mingw-w64-ucrt-x86_64-gcab` | 1.6-3 | 34 KB + 6.5 MB | `-c -z` in every form: `1a690d430e39…`, equal to Linux. Fails past 260 characters (below) |
| `cabextract` | `mingw-w64-ucrt-x86_64-cabextract` | 1.12-1 | 73 KB + 1.2 MB | `-l` ran; `-q -p` and `-q -p -F` wrote `\r\n` for `\n` (sha256 `8f9e99332aa1…` for `hello\nworld\n`, expected `4a1e67f2fe1d…`); `-d` with a `D:/` path failed |
| `mtools` | `mingw-w64-ucrt-x86_64-mtools` | 4.0.50-1 | 243 KB + 1.1 MB | `mformat`, `mmd`, `mcopy` in, `mdir`, `mtype` ran with `D:/…@@1048576`; a destination `D:/…` for `mcopy` failed; a relative destination worked |
| `zstd` | `mingw-w64-ucrt-x86_64-zstd`; `msys/zstd`; upstream `zstd-v1.5.7-win64.zip` (SHA-256 `ACB4E8111511749DC7A3EBEDCA9B04190E37A17AFEB73F55D4425DBF0B90FAD9`) | 1.6.0; 1.6.0; 1.5.7 | 235 KB + 0.9 MB; 195 KB + 4.3 MB; 1.6 MB | all three give `6cc5a6f90524…`, equal to Linux's 1.5.7 build |
| `qemu-system-i386` | `mingw-w64-ucrt-x86_64-qemu` | 11.1.4-1 | 25.5 MB + 106 DLLs, 102 MB | `-version`, `-accel help` (`tcg` only), monitors (below); `-accel whpx`: `qemu-system-i386.exe: -accel whpx: invalid accelerator whpx` |
| `qemu-system-x86_64` | the same package | 11.1.4-1 | | `-accel help`: `tcg whpx`; `-accel whpx` started and answered `VM status: running` (with `warning: Ignoring request for interrupt vector 0`) |

## Windows: Cygwin

`cygwin/cygwin-install-action`. Cygwin has no `xorriso`, `mtools` or QEMU package (checked against `setup.ini`); it has `genisoimage` and `mkisofs` (cdrkit), `gcab`, `cabextract` and `zstd`.

| Tool | Source | Version | Size | Probes |
|---|---|---|---|---|
| `genisoimage` (and `mkisofs` link) | Cygwin package | 1.1.11 (`genisoimage 1.1.11 (CYGWIN)`) | 0.5 MB + 5.6 MB | all three spellings write; sort applied with each; two writes identical; normalised `edb3e22f8e74…`, `-sysid LINUX` `d8f1665c6ebe…` (equal to Linux's cdrkit) |
| `mkisofs` 3.02a09 | built from source with `CC="gcc -std=gnu89 -w"`, `CFLAGS` the same, `OSNAME=cygwin32_nt`, and `RULES/x86_64-cygwin32_nt-gcc.rul` copied from the `i686` rule with `-mwin32` removed | 3.02a09 (`x86_64-pc-cygwin`) | | all three spellings write; sort applied with each; normalised `85921161b1bc…` (the same as the MSYS build), `-sysid LINUX` `1d77ac4bc633…` (equal to Linux) |
| `gcab` | Cygwin package | 1.6-1 | 19 KB + 9.1 MB | `1a690d430e39…`; works at 283 characters |
| `cabextract` | Cygwin package | 1.12-1 | 30 KB + 4.4 MB | `-l`, `-q -p`, `-q -p -F`, `-d`: ran, bytes equal to the input; works at 283 characters |
| `zstd` | Cygwin package | 1.6.0-1 | 0.9 MB + 3.7 MB | `6cc5a6f90524…` |

## Byte equality against Linux

| Output | Linux | macOS arm64 | macOS Intel | MSYS2 | Cygwin |
|---|---|---|---|---|---|
| `remix.cab` (`gcab` 1.6, 120 bytes) | `1a690d430e39` | `1a690d430e39` | `1a690d430e39` | `1a690d430e39` | `1a690d430e39` |
| zstd part, 8 MiB at `-19 -T1` | 1.5.5 `229d02dca65a`; 1.5.7 `6cc5a6f90524` | `6cc5a6f90524` (1.6.0) | `6cc5a6f90524` (1.5.7) | `6cc5a6f90524` (1.6.0; upstream 1.5.7 too) | `6cc5a6f90524` (1.6.0) |
| cdrtools ISO, normalised | `1d77ac4bc633` | `292bd916ea44` | `292bd916ea44` | `85921161b1bc` | `85921161b1bc` |
| cdrtools ISO, normalised, `-sysid LINUX` | `1d77ac4bc633` | `1d77ac4bc633` | `1d77ac4bc633` | `1d77ac4bc633` | `1d77ac4bc633` |
| cdrkit ISO, normalised | `d8f1665c6ebe` | not shipped | not shipped | not packaged | `edb3e22f8e74` |
| cdrkit ISO, normalised, `-sysid LINUX` | `d8f1665c6ebe` | | | | `d8f1665c6ebe` |

The ISO difference is the System Identifier (bytes 8 to 39 of two volume descriptors, 12 bytes of each differ for cdrtools and 5 for cdrkit): `LINUX`, `Mac OS X`, `Win32/Cygwin` for cdrtools and `Win32` for cdrkit on Cygwin. The engine passes no `-sysid`, so today it inherits the host's name. This is the finding that matters most for the plan: **a Windows or macOS engine must pass `-sysid LINUX`** to write the disc the Linux engine writes. On Linux it changes nothing (that is already the default).

## What failed, with the exact error

| What | Where | Exact message or behaviour | Workaround |
|---|---|---|---|
| `cabextract -q -p` writes text mode | MSYS2 UCRT64 `cabextract` 1.12 | stdout holds `hello\r\nworld\r\n` for a cabinet of `hello\n` and `world\n` | use the Cygwin or macOS build, or a build that sets binary mode on stdout; `-d` extraction is the other route |
| `cabextract -d D:/…` | MSYS2 UCRT64 | `D:/a/_temp/msys64/tmp/tmp.w4uK9MXTBk/cabout/hello.txt: can't create file path` | a relative `-d` was not tried |
| `gcab` past 260 characters | MSYS2 UCRT64 `gcab` | `Cannot add file x86_microsoft.windows.common-controls_…manifest: Error when getting information for file “D:\a\_temp\msys64\tmp\…\tree\reactos\winsxs\manifests\x86_microsoft…manifest”: No such file or directory` then `No files to be archived` (a 291-character path) | the Cygwin `gcab` handled 283; or keep stage paths short on Windows |
| `gcab` given `D:/…` (probably read by GLib as a URI) | Cygwin `gcab` | `Cannot create cab file D:/cygwin/tmp/tmp.wnIMBtnmec/remix.cab: Operation not supported`, and `gcab-WARNING **: Cannot add file D:/cygwin/…/hello.txt: Operation not supported` | give Cygwin programs `/cygdrive/c/…` or `/c/…` paths |
| `mcopy` with an absolute Windows destination | MSYS2 UCRT64 `mtools` | `Drive 'D:' not supported` and `Cannot initialize 'D:'` | run `mcopy` in the destination folder with a relative name, or read with `mtype` |
| `mformat -i /tmp/…@@…` | MSYS2 UCRT64 `mtools` | `D:\a\_temp\msys64\ucrt64\bin\mformat: Can't open /tmp/tmp.Uc2YjZNqc2/disk-posix.img: No such file or directory` | a native program needs `C:/…`; an MSYS program needs `/c/…` |
| `xorriso` with `D:/…` | MSYS `xorriso` | `-osirrox on -indev D:/… -extract / D:/…` returned 0 and extracted 0 files; in writer mode `xorriso : FAILURE : Cannot determine attributes of source file '/d/a/remix-builder/remix-builder/D:/a/_temp/msys64/tmp/…/tree/AFTERGLOW-CHANGES.txt' : No such file or directory` | give it `/c/…` paths |
| `xorriso -as mkisofs` as a writer | all hosts | it writes the disc but ignores `-sort` (`sort applied: false` on Linux and Windows) and does not produce the cdrtools or cdrkit bytes; two writes were not always identical after the date fix (Linux, MSYS) | not a substitute for a writer |
| cdrtools `configure` | Cygwin and MSYS, the runner's current gcc | `configure: error: installation or configuration problem: C compiler cannot create executables.` (`conftest.c: error: return type defaults to 'int' [-Wimplicit-int]`), then `make: *** No rule to make target 'RULES/os-cygwin_nt-10.0-26100.id'` | `CC="gcc -std=gnu89 -w"`, `CFLAGS="-std=gnu89 -w"`, `OSNAME=cygwin32_nt`, the copied rule file |
| the newest Weil QEMU snapshot | Windows, QEMU 11.1.93 (11.2.0-rc3, installer `qemu-w64-setup-20261205.exe`) | `qemu-system-i386.exe --version` and `qemu-system-x86_64.exe --version` did not exit in 20 seconds (`finished=False`), though `qemu-img --version` did | pin a release (11.1.0 from `2026/qemu-w64-setup-20260811.exe` ran everything) |
| `-accel hvf` or `-accel whpx` with the i386 binary | macOS and Windows | `qemu-system-i386: -accel hvf: invalid accelerator hvf`; `-accel whpx: invalid accelerator whpx` (and `-accel help` lists `tcg` only) | use `qemu-system-x86_64` for acceleration |
| macOS cdrtools from source | Apple silicon, Intel | see above | Homebrew's bottle |

## Windows monitor (Q-WIN-MONITOR)

| QEMU | Monitor option | Socket appeared | `info version` | `info status` | Notes |
|---|---|---|---|---|---|
| MSYS2 11.1.4 | `unix:PATH,server,nowait` | 0.13 to 0.15 s | `11.1.4` | `VM status: running` | `quit` ends it with exit 0 |
| MSYS2 11.1.4 | `-chardev socket,id=mon0,path=PATH,server=on,wait=off -mon chardev=mon0,mode=readline` | 0.13 s | answered | answered | prints `warning: '-mon' is deprecated` |
| MSYS2 11.1.4 | `tcp:127.0.0.1:PORT,server=on,wait=off` | n/a | answered | answered | |
| Weil 11.1.0 | the same three | 0.14 s (first start 12.6 s once, probably the first scan of a new tree) | `11.1.0` | `VM status: running` | |

The client was PowerShell 7 (`UnixDomainSocketEndPoint`, .NET 10), which uses the Winsock `AF_UNIX` the `uds_windows` crate wraps; the runner's CPython 3.12 has no `socket.AF_UNIX` on Windows at all. The socket file is visible to `Test-Path`. Whether Rust's `Path::exists`, which the driver's "wait for the socket" loop uses, sees an `AF_UNIX` socket file on Windows was not tested; WP-RMX-R6 should make the wait "connect succeeds" instead of "path exists". QEMU's Windows build accepted a `D:/…` path in `unix:` and in the chardev form.

## QEMU on Windows: official installer vs bundling

Stefan Weil's builds at `https://qemu.weilnetz.de/w64/`. Run against the 11.1.0 release (`2026/qemu-w64-setup-20260811.exe`) and the newest snapshot (`qemu-w64-setup-20261205.exe`).

| Question | Finding |
|---|---|
| What is offered | Per-date NSIS installers `qemu-w64-setup-YYYYMMDD.exe` and, beside each, a `.sha512` file; the page for the current year lists them all, with older years in `2011/` to `2026/`. No zip or other archive, no checksum other than SHA-512. The newest ones are snapshots: `11.1.93` is `v11.2.0-rc3`. |
| Size | 206,615,928 bytes (11.1.0); 205,312,144 (snapshot). Download took about 8 seconds on the runner. |
| Silent install | `qemu-w64-setup-20260811.exe /S /D=C:\qemu-official` exited 0 in 27 to 35 seconds. `/D=` must be last and unquoted. Installed: 3,385 files, 1,255,998,954 bytes (1.2 GB), every target (`qemu-system-i386`, `-x86_64`, `-aarch64` …, each also as `…w.exe`), `qemu-img`, `qemu-io`, `qemu-nbd`, documentation and 100 or so DLLs. No command-line switch was found to install only some targets (not tested beyond the defaults). |
| Where it installs | The `/D=` folder; with no `/D=` it chose `C:\Program Files\qemu`. |
| Registry | `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\QEMU` (`DisplayName`, `DisplayVersion` `11.1.0`, `Publisher` `QEMU Community`, `UninstallString` `"C:\qemu-official\qemu-uninstall.exe"`) and `HKLM\SOFTWARE\QEMU` with `Install_Dir`. `InstallLocation` is empty. |
| `PATH`, shortcuts | The machine `PATH` was not changed. No Start menu shortcuts were created. |
| Reuse of an existing install | It is not reused by the installer: a second silent run with no `/D=` did not read `Install_Dir`, installed a second copy to `C:\Program Files\qemu` and replaced the uninstall key, leaving the first copy orphaned. Reuse must be done by the application: read `HKLM\SOFTWARE\QEMU\Install_Dir` (and the uninstall key's `DisplayVersion`), or search `PATH`, before offering to install. `qemu-uninstall.exe /S` exited 0. |
| Pinning | The `.sha512` file matches the installer (`published sha512 matches: True`); the SHA-256 can be recorded from a first fetch: 11.1.0 `f98a8aeb5f7faea9765b6dee28316c266cd179d80354a2fed8e50176f9a2e59f`, snapshot `5cb3ce09dccd19f39ddd1c4097ea901de75c97b5597ffc783e9e4da3dd0e3412`. Dated names are not removed from the year folder, so a pinned URL is stable in practice (not promised by the site). |
| Signature | Authenticode present, signer `CN=Universität Mannheim`; `Get-AuthenticodeSignature` reported `UnknownError` on the runner (the chain was not verified there). |
| Licence texts | `COPYING` (GPL-2.0, 17,880 bytes) and `COPYING.LIB` (LGPL-2.1, 26,415) at the top, `README.rst`, and under `share/`: `edk2-licenses.txt`, `hexagon-hypervisor-license.txt` and the HTML documentation (`about/license.html`). The source offer for the Windows build is on the site, not in the installer. |
| `qemu-system-i386` there | 11.1.0 answers `--version` and `-accel help` (`tcg` only), and the three monitors; `qemu-system-x86_64` lists `tcg whpx` and ran under `-accel whpx` on the hosted runner. The snapshot hangs (above). |

The packaged alternative is the MSYS2 package: `qemu-system-i386.exe` (25 MB) with 106 DLLs (102 MB), about 128 MB for the one binary against 1.2 GB for the installer. A minimal repack of the MSYS2 package is what R11 planned.

**Recommendation.** Make QEMU an optional `tools-qemu` component that is **unticked by default** and **not bundled**. When ticked, the installer (or the app, on a "Test boot" click, with the user's consent under RMX-23) detects an install first (`HKLM\SOFTWARE\QEMU\Install_Dir`, then `PATH`), accepts one at the pinned release or newer, and otherwise downloads the pinned official release installer, checks its SHA-256 (recorded in `tools/sidecars.toml`) against Weil's published SHA-512, and runs it with `/S /D=<our folder>`; it never fetches a snapshot. That moves the QEMU licence and source obligations to Weil's distribution, and keeps our installer small; the price is a 207 MB download and 1.2 GB on disk for the full install. If a smaller disk footprint matters more than avoiding redistribution, the packaged route is the MSYS2 repack (about 128 MB), which brings the GPL source obligations back to us (R12). The engine should then run `qemu-system-x86_64` for acceleration on Windows (WHPX) and Intel macOS (HVF), with `-cpu pentium3`, and keep `qemu-system-i386` for TCG; whether the x86_64 binary boots this guest under WHPX or HVF is not proven here.

## Recommended source for each tool and host

| Tool | Windows x86_64 | macOS (both) | Linux |
|---|---|---|---|
| `xorriso` | MSYS `xorriso` 1.5.8.2 (the only build), called with `/c/…` paths; build a sidecar from the GNU tarball under MSYS (R11) | Homebrew build (no non-system dylibs found); a source build is R10's | CI image package, then a source build |
| ISO writer | cdrtools 3.02a09 built from source under Cygwin or MSYS with the flags above, run with `-sysid LINUX`; fallback Cygwin's `genisoimage` 1.1.11 with `-sysid LINUX`, which also sorts | Homebrew's `cdrtools` bottle (3.02a09) with `-sysid LINUX`; no source build tried | built from source (as today), `-sysid LINUX` is a no-op |
| `gcab` | Cygwin package 1.6-1 (or an MSYS2 UCRT64 build kept to short paths) | Homebrew 1.6 | CI image package |
| `cabextract` | Cygwin package 1.12-1; the MSYS2 UCRT64 package needs a binary-mode fix | Homebrew | CI image package |
| `mtools` | MSYS2 UCRT64 package 4.0.50-1 (the only build), with relative destinations for `mcopy` | Homebrew | CI image package |
| `zstd` | upstream `zstd-v1.5.7-win64.zip` (pinned SHA-256); bytes equal to Linux's | Homebrew 1.5.7 or 1.6.0 | 1.5.7 or later; Ubuntu 24.04's 1.5.5 differs |
| `qemu-system-i386` | official Weil release installer, optional and fetched (above); MSYS2 repack as the alternative | Homebrew's `qemu` (tcg for i386; `qemu-system-x86_64` for HVF on Intel) | CI image package |

## Q-WIN-TOOLS, Q-WIN-MONITOR, Q-WRITER-WIN

- **Q-WIN-TOOLS.** The default order in OPEN-QUESTIONS ("an MSYS2 UCRT64 package, else a build under MSYS2, else a Cygwin package") does not hold as a single rule, because the packages are split. Per tool: `mtools` is an MSYS2 UCRT64 package only; `xorriso` is an MSYS package only; `gcab` and `cabextract` are best from Cygwin (MSYS2's builds fail on long paths and text-mode output); `zstd` is the upstream zip; the ISO writer is cdrtools built from source under Cygwin or MSYS, with Cygwin's `genisoimage` as the packaged fallback; QEMU is optional and official. This mixes three runtimes (UCRT64, MSYS, Cygwin), each with its own DLLs and its own path rules: a native program wants `C:/x`, an MSYS or Cygwin program wants `/c/x` or `/cygdrive/c/x`, and giving the wrong one either fails or, for MSYS `xorriso`, silently does nothing. The engine therefore needs a per-tool "flavour" (native, MSYS, Cygwin) in `tools.json`. The alternative is to build every disc tool under one environment (MSYS, with `cygwin1.dll`-free packages where they exist), which R11 would have to prove: `cabextract` and `gcab` build there from source, `mtools` and `xorriso` are already MSYS-family, and the writer built under MSYS gave the same bytes as under Cygwin.
- **Q-WIN-MONITOR.** HMP over `AF_UNIX` works on Windows in QEMU 11.1.0 and 11.1.4; keep the default (`uds_windows`), and change "wait for the socket path" to "wait for a connect". No fallback is needed.
- **Q-WRITER-WIN.** `genisoimage` runs (the Cygwin package), and cdrtools 3.02a09 builds and runs (Cygwin and MSYS), both apply the sort file with every path spelling, and both can write the Linux bytes with `-sysid LINUX`. So neither `xorriso -as mkisofs` nor a new writer is needed. The default ("`genisoimage` if it runs") is met; the better answer is cdrtools, because it is the writer the goldens were made with.

## What only a real machine can prove

- A test boot or `v86` build on macOS and Windows (hosted runners have no nested virtualisation; `-accel whpx` and `-accel hvf` started and answered `info status` with the x86_64 binary, which shows the accelerator initialised, not that this guest boots under it).
- TCG speed on Apple silicon, and whether a TCG build gives the same `image.json` `sha256` after the normal form.
- Hard links in the stage on NTFS under a Cygwin or MSYS `mkisofs` with `-duplicates-once`: the survey's tree had one duplicate (`i386/unattend.inf` and `reactos/unattend.inf`), shared on every host, but they were copies, not NTFS links.
- Behaviour at the proxy disc's scale (1,320 files) and with its longest path: the survey used the real longest disc path (117 characters under a 169-character work folder, 291 in all) with one file. `mkisofs`, `xorriso`, Cygwin `gcab` and Cygwin `cabextract` handled it; the MSYS2 UCRT64 `gcab` and `cabextract` did not.
- Defender and SmartScreen on a downloaded installer, an unsigned sidecar, and the Gatekeeper behaviour of Homebrew's or our own Mach-O files.
- The macOS arm64 numbers come from the earlier run (47880828741); its job in the later run was still queued when this was written.
