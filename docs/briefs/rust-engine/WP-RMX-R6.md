# WP-RMX-R6 — The VM driver and `remix-verify`

Port the QEMU driver and the test boot so `remix-verify` behaves as Python's on Linux and runs on macOS and Windows. Needs WP-RMX-R1 and R2 merged; it runs beside R4 (wave W2), taking its stages from the Python oracle until R5 lands. Read [README.md](README.md) ("Locks, memory, processes and QEMU per host", "Honest limits of QEMU off Linux"), [INTERFACES.md](../engine/INTERFACES.md) (the first-logon log, the test-boot report), `docs/remix-model.md` (what the test boot proves), and `vm/*.py`, `commands/remix_verify.py`, `locks.py`, `memory.py`.

## Finish line

1. `vm::driver` (`PrivateVm`): the run folder (short, so the socket path stays under 104 bytes on macOS and Linux), `vmbox` (a symlink on Unix, a copy on Windows), the exact QEMU command line of `vm.py` with the accelerator from `host::accel`, `-monitor unix:` (or WP-RMX-R0's fallback on Windows if the owner chose it), `-pidfile`, `-D`, `-serial file:`, `-no-reboot`; `vm.json` as Python writes it (`json.dumps(indent=2)` plus newline, insertion order); start in its own process group with the memory cap lifted for that spawn (`host::memory::with_lifted`); stop through the monitor's `quit`, then SIGTERM, then SIGKILL, each only to a process confirmed as this machine (Linux: `/proc` pid, start ticks, boot id, socket path on the command line; elsewhere: the live `Child`, and `UNKNOWN` for a machine from an earlier run, which is never signalled); on Windows `Child::kill` for a live child.
2. `vm::monitor` (HMP over `std::os::unix::net::UnixStream`, `uds_windows::UnixStream` on Windows; read and write timeouts), `vm::ppm` (PPM to PNG with an own writer over `flate2` and `crc32fast`; decoded pixels equal the golden), `vm::serial`, `vm::stages` (the install and logon stages, screenshots on the same schedule, the nonce on COM1, timeouts; a `Timing` struct and a `Clock` injected so tests shorten them), `vm::verify` (files, registry, trim checks), `vm::hive` (the regf reader), `vm::fatcheck` (the image lock per host, `check_not_running`), `vm::mtools` (with `MTOOLS_SKIP_CHECK=1`, `TZ=UTC`), `vm::procinfo`.
3. `remix-verify --dir --kit --build --out [--keep-disk] [--allow-tcg] [--timeout] [--events FD]`: `locks/qemu.lock`, the report, `screenshots/`, `remix.log`, `serial.txt`, `qemu.log`; exit 130 after SIGINT or SIGTERM with QEMU stopped and `done` `cancelled` last (Unix); `kvm.absent` when only TCG exists and `--allow-tcg` was not given, with the message naming the host's accelerator (`/dev/kvm` on Linux, HVF on Intel macOS, "none for x86 on Apple silicon", WHPX on Windows).
4. Differential cases `r6-*.toml` against `fake-qemu`: a good run, a timeout, a failed logon, a trim failure, cancel. The report, event lines and output tree compared (seconds masked).
5. `qemu-img`: find whether anything but `doctor` uses it; if not, `doctor` reports it as optional and the sidecar lists drop it (a decision row for the lead).

## Owns

`src/vm/*.rs`, `src/commands/remix_verify.rs`, `tests/diff/r6-*.toml`.

## Must not touch

`lib.rs`, `cli.rs`, `Cargo.toml`, `src/host/*` (R1's; ask the lead for a change), R5's and R7's files, `engine/`, `crates/remix-cli`.

## Budget

About 2,700 lines. One QEMU at a time on this machine. The driver's tests against `fake-qemu` under 60 seconds on every host.

## Tests

Ported: `test_vm.py`, `test_vm_ownership.py` (the `FakeHost` process table and clock injected), `test_vm_ppm.py`, `test_vm_stages.py` (the timing constants and `os.access` patches become the injected `Timing` and accelerator probe; `remix_iso.build` becomes the oracle's stage), `test_verify_disk.py`, `test_verify_fatcheck.py`, `test_verify_hive.py`, `test_verify_serial.py`, `test_trim_verify.py`. As `#[ignore = "boots QEMU"]`: `test_vm_qemu.py`, run once by hand on this machine with KVM against the proxy `quill-tryme` stage, compared with the oracle's report (seconds masked).

## Evidence

The real KVM boot's report, screenshots and timings from both engines; the three hosts' `fake-qemu` runs from CI. In `~/Documents/Liminal HQ/Remix builder/WP-RMX-R6/`, stating that a real boot on macOS and Windows is not shown.

## Interfaces

**Exposes:** `PrivateVm`, `Stages`, `verify` functions R7 uses. **Consumes:** R1's host layer, R2's `fake-qemu` and testkit, the stage layout from R5 (or the oracle).

## Estimate

5 to 7 builder-days.
