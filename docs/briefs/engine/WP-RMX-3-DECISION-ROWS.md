# WP-RMX-3 — decision rows for the lead

Integrated into docs/decisions.md as RMX-153 to RMX-161, in order; RMX-154, RMX-155 and RMX-157 also carry what the WP-RMX-9 boots confirmed.

Rows to append to `docs/decisions.md` once the lead has reserved ids with `scripts/next-id.sh`. Each row's id is `RMX-?` until then.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | The nonce is 16 hex digits of SHA-256 over the lock's SHA-256 and the kit's | No clock, so two builds of one remix folder are one disc; changing any hashed file changes the lock and so the nonce. It is in `REMIX.CMD`, `remix.nonce` and the log lines. |
| RMX-? | The `RunOnce` value is `REG_EXPAND_SZ` (`0x00020000`) `cmd /c %SystemRoot%\Remix\REMIX.CMD` | The hive INF's text is written as is, so a plain string would keep `%SystemRoot%` unexpanded; `rl`'s `agreg.inf` used the same form. Unproven on a boot until WP-RMX-9. OWNER DECISION: none; swap in `delta/hiveinf.py` `RUN_ONCE_COMMAND`. |
| RMX-? | A file outside `C:\ReactOS\` is staged under `Remix\payload\...` and copied at the first logon | The absolute `\Quill` directory form is not proven; the staged form needs only what `rl` proved. WP-RMX-9 may try the absolute form and adopt it if it installs; swap in `delta/plan.py` `_files`. |
| RMX-? | The Start menu shortcut is copied at first logon and the desktop shortcut is also written to the live disc | A Start menu entry needs a profile that exists only after Setup, so it reaches the installed system only; the live disc's links are plain files in `Profiles/All Users/Desktop/`. |
| RMX-? | `remix.theme` is the scheme's own `.theme` with the title, wallpaper and fit changed | Visual style, colour style and size stay the palette's exactly, so the Appearance page's preselection is the palette's. Unproven whether the page preselects a `.theme` it does not ship (WP-RMX-9 boots it); the fallback is the scheme's `.theme` plus the wallpaper value in `remixreg.inf` (swap in `delta/plan.py` `_theme`). |
| RMX-? | A wallpaper name the base already has, or a file `reactos.cab` already installs to the same place, is refused | A later cabinet's copy wins, so the remix would silently replace a base file. Refused as `key.unsupported` naming the file. |
| RMX-? | `--memory-max BYTES` sets the soft `RLIMIT_AS` in `memory.apply_limit`; a child that must not carry it uses `memory.lift_limit` as `preexec_fn` | INTERFACES.md's memory cap. The soft limit is never raised above the hard limit, and the hard limit is not changed, so a child cannot be given more than the engine was. WP-RMX-9 uses `lift_limit` for QEMU. |
| RMX-? | The install CD's cabinet carries `REMIX.CMD` and its nonce when the remix needs none, listed as `install.testcd_only` | A test boot must always end with a nonce; the published disc never carries the script it does not need. |
| RMX-? | The disc writer's identity is the first writer on `PATH` (`mkisofs`, then `genisoimage`) and is logged, not pinned | The fork's own is 3.02a08; this host has 3.02a09, and the layout did not differ on the proxy disc. A kit-pinned writer would need `kit.json` to record one. |
