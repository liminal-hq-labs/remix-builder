# WP-RMX-15 — patches for the lead

Integrated: what is still open is listed as follow-ups in docs/progress.md; the link removal is fixed (RMX-200), the pattern's `hide_icons` now works (RMX-198), and the docs/engine.md and docs/recipe-keys.md text is applied.

**None needed to `schema.py`, `cli.py`, `vm/` or `delta/`.** `remix-image` was already in `cli.py`'s `COMMANDS`; removing `STUB` from `commands/remix_image.py` is all it takes. The fork's installer leaves automatic logon on, so `install.auto_logon` and the `Winlogon` lines in `remixreg.inf` are not required (see the decision rows).

Done outside the brief's Owns list, because the suite fails without it: `engine/tests/test_cli.py` no longer lists `remix-image` in `STUBS` (it is empty now) and its help check names `remix-verify` and `remix-image`. Revert and redo through the owner of that file if that is wrong.

Not patched, for the lead to decide:

- **`engine/src/remix_engine/schema.py`**: the help text of `image.memory_mb` reads "Memory the v86 image installs with, in MiB"; the install uses 768 MB and this key is the memory of the machine the image runs on and is cold-booted with (OWNER DECISION in the rows).
- **`docs/recipe-keys.md`** `[image]` row, "On the disc" cell: see the last decision row.
- **`patterns/quill-tryme.toml`** still sets `desktop.hide_icons = true`, which does nothing on the fork's shell (WP-RMX-9); the runs here used a copy without it.
- **`docs/engine.md`** lists `remix-image` as a stub; it should describe the command as `docs/v86.md` does.
- The installed desktop still shows `Afterglow Read Me`, `Command Prompt` and `Applications Manager`, though the pattern's `desktop.remove_links` names the first two and all three `remove-link-NN` actions ended with status 0 in `remix.log`. The installed disk holds those links in `Documents and Settings/Default User/Desktop` and the first user's `Desktop` (copied from the live image at setup), and none in `All Users/Desktop`, so the removal at first logon looks in the wrong folder for this base (WP-RMX-3's first-logon script; WP-RMX-19's item 9).
