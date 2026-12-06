# WP-RMX-19 part B — patches for the lead

Integrated: the open items are follow-ups in docs/progress.md; the `--fork-commit` note is already in docs/quill.md, and the size in docs/v86.md is updated.

**No change to `engine/src/`, `crates/` or `apps/` was needed to build the image and run Quill's harness.** What was seen, for their owners:

- **`remix init` titles the remix with the folder's name** (`"title": "remix"` in `build-manifest.json`, where the contract's example shows "Quill try-me"). Quill's script runs `remix init --pattern quill-tryme DIR --base-iso ISO --title "Quill try-me"`. The pattern could also set `remix.title`, which it does; `init` overwrites it. Owner: the CLI (WP-RMX-3 or WP-RMX-5).
- **The first-logon stage takes about 393 s with Quill's real programs** (about 85 s with the placeholders, WP-RMX-15). Not diagnosed: the Run-key programs start during that logon, and `HOSTLINK.EXE` takes COM1 while the first-logon script echoes its nonce there. Owner: WP-RMX-15 and WP-RMX-3's `REMIX.CMD`; reading `remix.log` from a kept disk (`--keep-image`) is the way in.
- **`remix-iso` warns `WARN-LIVE: the live desktop has no link called Applications Manager`** on every build with `desktop.hide_icons`, because the four stock links include a link the live CD does not have. Harmless; the text could say "(nothing to remove)". Owner: WP-RMX-3.
- **The docs' `remix-engine kit` command needs `--fork-commit` for a public build**; the cached kit used here has `fork_commit` `19688d0`.
- **`docs/v86.md`'s size paragraph** (108 MB) is now 109.8 MB with Quill's files; the Quill files add 1.8 MB.
