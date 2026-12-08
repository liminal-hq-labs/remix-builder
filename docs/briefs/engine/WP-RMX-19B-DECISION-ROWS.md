# WP-RMX-19 part B — decision rows for the lead

Integrated into docs/decisions.md as RMX-186 to RMX-188, with the shortcut in RMX-182, the size in RMX-176 and the guest memory in RMX-175.

Rows to append to `docs/decisions.md` once the lead has reserved ids with `scripts/next-id.sh`. Each row's id is `RMX-?` until then.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | `scripts/build-v86.sh` takes `--kit`, `--shots` and `--keep-image` beside the contract's options | The kit is already cached in this build setup; the pictures and the kept disk are the evidence the brief asks for. The contract's four options and exit codes are unchanged. |
| RMX-? | `scripts/build-with-remix.sh` is the reference for Quill's own script, kept in this repository | It fills a remix folder from a Quill checkout read-only and calls `build-v86.sh`; the contract says the builder never builds Quill, and this script never does. Quill's pull request copies it. |
| RMX-? | The `quill-tryme` pattern has the "Quill (Windows 3.x, slow)" shortcut | The installed path `C:\Program Files\otvdm\otvdmw.exe` was read from the installed disk (mtools), so the condition in part A is met. The desktop then matches the old remix's two shortcuts. |
| RMX-? | Parts are 109.8 MB, over the 80 MB planning default, and the state 16.1 MB, under 25 MB. OWNER DECISION: accept the size or trim \| accepted, reported \| the recipe's trim (WP-RMX-14) | The installer `.msi` (27.8 MB compressed), Wine Gecko (22.1 MB) and the unused wallpapers (7.1 MB) are about 57 MB; the fork is unchanged here. |
| RMX-? | The guest stays at 256 MB | The cold boot and Quill's v86 harness both reached the desktop at 256 MB, so no 384 MB retry or owner decision on memory is needed. |
| RMX-? | Quill's `check-host-link.ts` and `check-clipboard.ts` are run against `DIST` but are not a gate | They were written for Quill's own test disk (with the test-only `HLCLIP.EXE`); 13 of 15 and 24 of 30 pass and the failures are not shown to be faults of the image. The gate is `build-state.sh`, `check-state.sh` and `stage-web.py`. |
