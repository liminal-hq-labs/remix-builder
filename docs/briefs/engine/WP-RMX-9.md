# WP-RMX-9 — Test boot `remix-verify`

`remix-engine remix-verify` installs the remix's test install CD into a blank disk under QEMU with KVM, waits for the first logon to report its nonce, takes screenshots, and checks the installed disk against the payload manifest. Needs WP-RMX-3 merged. Read `docs/briefs/engine/FORK-DISC.md`, `docs/briefs/engine/INTERFACES.md` ("The first-logon log", "The test-boot report") and `docs/remix-model.md` ("Preview without a full build").

## Why

A remix disc is data the fork's Setup applies; only a boot proves Setup applied it. This is also where the brief-level guesses get settled: the `remix.theme` path, `HideIcons`, `%SystemRoot%` in a hive INF, an absolute `\Quill` directory in `remix.inf`. The same installer driver is reused by the `v86` image (WP-RMX-15).

## Finish line

1. `remix-engine remix-verify --dir REMIX --kit KIT --build STAGE --out DIR [--events FD] [--keep-disk]` takes `STAGE/NAME.install-cd.iso` and `STAGE/NAME.payload.json` from a `remix-iso --install-cd` run (or makes the install CD itself with WP-RMX-3's API when it is missing), and writes `DIR/report.json`, `DIR/screenshots/*.png`, `DIR/remix.log`, `DIR/serial.txt` and `DIR/qemu.log`. The disk image stays in `$REMIX_WORK/vm/<run>/` and is deleted unless `--keep-disk`.
2. **The machine** (`vm/vm.py`, copied from `rl`'s `vm.py` with `ppm.py`, `procinfo.py` and `vmlock.py`): `qemu-system-i386 -accel kvm` (TCG only with `--allow-tcg`, else `kvm.absent`), `-machine pc -cpu pentium3,vendor=GenuineIntel -m 768 -vga std -nic none -display none`, a sparse raw 4 GiB disk (IDE index 0), the CD (IDE index 2), `-monitor unix:SOCK,server,nowait`, `-serial file:serial.txt`, `-no-reboot`, `-pidfile`. The identity record (`vm.json`) and signal-by-confirmed-identity rules come with the copy. One QEMU at a time: hold `$REMIX_WORK/locks/qemu.lock` (a `flock` naming its holder) for the whole run.
3. **Stages**, as `rl`'s `install.py` ran them: text-mode Setup (boot from CD, ends when the guest restarts), the graphical second stage (boot from disk), the first logon (boot from disk). Emit `boot_install` for the first two and `boot_logon` for the third. Each stage times out after 1,800 s with KVM (`boot.timeout`). A screenshot (HMP `screendump` to PPM, converted to PNG in pure Python) every 60 s into `screenshots/<stage>/NNN.png` and at each stage's end, emitted as `artefact` events (`kind_of` `screenshot`).
4. **Finish:** the first logon's `REMIX.CMD` writes `remix: done NONCE` to `COM1` (WP-RMX-3, on the test CD only) and powers off. The run fails with `logon.failed` when the serial log shows a non-zero `status` line, a different nonce, or no `done` before the timeout. Before the shutdown, a screenshot named `desktop.png` is taken when `remix: status` lines stop arriving (wait for the last action's status, then 5 s).
5. **The installed-disk check** (`vm/verify.py`): read the FAT32 disk with `mtools` at the partition offset (copy `rl`'s `mtools.py` and `fatcheck.py` for the offset and the walk), then:
   - every `install.files` entry of the payload manifest exists with its SHA-256 (`files.missing`, `files.different`);
   - every `install.registry` entry is read from the right hive with `rl`'s `hive.py` (copied): `default-user` from `Documents and Settings/Default User/NTUSER.DAT` **and** the first user's `NTUSER.DAT`, `machine` from `ReactOS/system32/config/SOFTWARE`, `classes` from the classes hive; values compared as the INF wrote them (`registry.different`);
   - `remix.log` and `remix.done` copied out; every action `rc` 0.
   The report is INTERFACES.md's `test-boot/report.json`; `outcome` `verified` only when every check passes.
6. **The open guesses, settled on the proxy disc** and written to `docs/remix-model.md` as facts, each with its evidence frame:
   - a remix `remix.theme` naming the Ember palette and a user wallpaper: the installed desktop shows both; the Appearance page (in an attended run, by hand once) preselects Ember;
   - `HideIcons` hides the desktop icons for a new user;
   - `%SystemRoot%` in the hive INF's `RunOnce` runs `REMIX.CMD` (else the `REG_EXPAND_SZ` form);
   - an absolute `\Quill` directory in `remix.inf`: installed or not (WP-RMX-3 keeps the first-logon copy if not);
   - typography values reach the first user (`AfterglowFontHinting` is read at logon, fork SHELL-75).
   A guess that fails is fixed by WP-RMX-3's owner, not here; this package reports it with the frame.
7. Evidence: for the `dark` pattern and for `quill-tryme` (WP-RMX-19's pattern), the report, the desktop frame and the serial log in `~/Documents/Liminal HQ/Remix builder/WP-RMX-9/`, with `NOTES.md` saying what the frames show and do not (QEMU only; not v86, VirtualBox or real hardware; one resolution).

## Owns

`engine/src/remix_engine/vm/` (all), `engine/src/remix_engine/commands/remix_verify.py`, `engine/tests/test_vm*.py`, `engine/tests/test_verify*.py`, `docs/remix-model.md` (a new section "What a test boot proves").

## Must not touch

`delta/` and `isowrite.py` (WP-RMX-3's; a fix there goes through its owner), `recipe.py`, `kit.py`, `inventory.py`, `cli.py`, `crates/`, `SPEC.md`, `docs/decisions.md`. Never start a second QEMU; never signal a process the identity record does not confirm.

## Budget

- Under 15 minutes per test boot with KVM on this machine; 768 MB guest; the engine itself under 300 MB resident.
- Scratch: the 4 GiB sparse disk (about 1.2 GB used) and the install CD, under `$REMIX_WORK/vm/`; deleted on success unless `--keep-disk`.
- About 1,600 lines including the copies (`vm.py` 413, `vmlock.py` 62, `ppm.py` 45, `procinfo.py` 62, `hive.py` 218, `mtools.py` 110, `fatcheck.py` 301 in `rl`).

## Tests

`cd engine && ulimit -v 4000000 && timeout 900 python3 -m pytest -q tests/test_vm*.py tests/test_verify*.py`, ruff clean. QEMU runs are marked `qemu` and run only by hand: `REMIX_TEST_ISO=… timeout 1800 python3 -m pytest -m qemu -q` (not under `ulimit -v`, which QEMU's own mappings exceed; the engine process is capped with `resource.setrlimit` in the test instead).

- The ported `vm` identity and lock tests with a fake QEMU (a script that writes a pid file and a serial log, then exits).
- Serial parsing: start, status, done, a wrong nonce, a non-zero `rc`, a missing `done`.
- Report building from a fake disk: a FAT32 image made in the test with `mformat` and `mcopy` holding two payload files (one wrong) and a tiny hive fixture (copy `rl`'s hive test fixture), giving the expected `files` and `registry` sections.
- PPM to PNG conversion golden.
- Marked `qemu`: the identity remix on the proxy disc verifies; the `dark` remix verifies with its registry values.

## Interfaces

**Exposes:** `test-boot/report.json` exactly as INTERFACES.md (copied):

```json
{
  "schema": 1,
  "outcome": "verified",
  "nonce": "3f9c0a7e5d21b864",
  "iso_sha256": "…",
  "stages": [{"id": "boot_install", "seconds": 412, "outcome": "ok"}, {"id": "boot_logon", "seconds": 95, "outcome": "ok"}],
  "first_logon": {"done": true, "actions": [{"id": "shortcut-01", "rc": 0}]},
  "files": {"checked": 42, "missing": [], "different": []},
  "registry": {"checked": 17, "different": []},
  "screenshots": [{"path": "screenshots/desktop.png", "sha256": "…", "stage": "boot_logon"}],
  "qemu": {"version": "11.1.3", "accel": "kvm", "machine": "pc", "memory_mb": 768}
}
```

events `boot_install` and `boot_logon`, error codes `boot.timeout`, `logon.failed`, `kvm.absent`, `build.locked`. A Python API WP-RMX-15 imports: `vm.install(iso, disk, *, devices=(), memory_mb=768, events=None, timeouts=…) -> InstallResult` (stages, serial path, screenshot paths, nonce seen) and `verify.check_disk(disk, payload) -> dict`.

**Consumes:** `remix_iso.build(..., install_cd=True)` and `NAME.payload.json` (WP-RMX-3), `kit.open` (WP-RMX-2), the first-logon log format (INTERFACES.md).

## Estimate

2.5 builder-days, plus the hand runs (each about 15 minutes).
