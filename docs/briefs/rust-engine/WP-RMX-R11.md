# WP-RMX-R11 — Sidecar tools for Windows

The Windows tool bundle: native builds of every tool the engine runs, pinned and checked, with their DLLs, so a Windows user who installs Remix Builder installs nothing else. Needs R8 and R10 merged (the format and script exist) and WP-RMX-R0's survey. Read [README.md](README.md) ("Windows specifics", "Honest limits of QEMU off Linux"), `TOOL-SURVEY.md`, `tools/sidecars.toml`, `scripts/build-sidecars.sh`.

## Finish line

1. `x86_64-windows` entries in `tools/sidecars.toml` for each tool, from the source R0 recommended: an MSYS2 UCRT64 package (pinned by file name and SHA-256 from the MSYS2 repository, with its `.src.tar.zst` as the source), a Cygwin package (with `cygwin1.dll` and its source), the upstream Windows build (`zstd`), or a build from source under MSYS2 on the runner. QEMU: MSYS2's `mingw-w64-ucrt-x86_64-qemu` cut down to `qemu-system-i386.exe` and its DLL closure (found with `ntldd` or `objdump -p`), or a minimal build under MSYS2 if the cut-down closure is over budget.
2. `scripts/build-sidecars.sh x86_64-windows OUT` producing `remix-tools-VERSION-x86_64-windows.zip` with `bin/*.exe`, `bin/*.dll`, the firmware under `share/qemu/` (and QEMU pointed at it with `-L`, which R6's driver adds when the sidecar layout says so), `tools.json` and reproducible packing.
3. **Behaviour proven on `windows-latest`** with only the sidecars (tools absent from `PATH`): `remix-engine doctor` names each with `source: sidecar`; the synthetic `remix build` smoke passes; `remix.cab` and the payload manifest equal Linux's; the ISO's sort weights apply (extent order checked as R0 did); the HMP monitor over `AF_UNIX` answers `fake-qemu`'s and then the real QEMU's `info version`; `remix-verify --allow-tcg` against `fake-qemu` passes.
4. **Accelerator:** `host::accel` finds WHPX when `qemu-system-i386 -accel help` lists it and the feature is on; the runner's result (expected: TCG only) recorded.
5. Sizes measured and written into `tools/README.md`.

## Owns

The `x86_64-windows` parts of `tools/sidecars.toml`, `scripts/build-sidecars.sh` and `scripts/sidecars/` (Windows helpers), the Windows job in `.github/workflows/sidecars.yml`, `tools/README.md` (the Windows rows).

## Must not touch

`crates/**` except through the lead (if the driver needs `-L`, R6's owner or the lead adds it), `packaging/windows/installer/` (R13), the Linux and macOS entries.

## Budget

The job under 60 minutes with the archive cache. The disc tools under 40 MB installed (GLib and the POSIX layer cost more on Windows); QEMU target under 80 MB installed.

## Tests

The steps in finish line 3 as CI steps; twice-and-compare; `shellcheck`.

## Evidence

The runner's logs and artefacts in `~/Documents/Liminal HQ/Remix builder/WP-RMX-R11/`. Not shown and stated so: a real install and test boot with WHPX on a Windows machine, Defender's view of the unsigned executables, behaviour on Windows 10 (the runner is Windows Server).

## Interfaces

**Exposes:** the Windows tool bundle for R12 and R13. **Consumes:** R0, R10's format.

## Estimate

6 to 10 builder-days; the range is R0's unknowns. If a tool cannot be had natively, the brief stops and the lead takes it to the owner (OPEN-QUESTIONS Q-WRITER-WIN).
