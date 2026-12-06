# WP-RMX-20 — decision rows for the lead

Integrated into docs/decisions.md as RMX-189 to RMX-197, in order.

Rows to append to `docs/decisions.md` once the lead has reserved ids with `scripts/next-id.sh`. Each row's id is `RMX-?` until then.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | The zipapp is made by `python3 -m zipapp` from a staging copy of `engine/src`, with a generated `__main__.py` written into the staging folder | `zipapp -m` stamps its own `__main__.py` with the current time, which breaks byte-reproducibility; writing the same three lines into the staging folder gives them the 1980 date. Dates, modes and order are fixed by `touch`, `chmod` and `TZ=UTC` before packing. |
| RMX-? | `_build.py` is generated into the staging folder only, so a checkout never has one; `__init__.py` falls back to `0.1.0`, `unknown` and no tool table | A file written into `engine/src` would go stale between commits. It is still listed in `.gitignore` in case someone writes one by hand. The brief's "committed fallback" is that fallback in `__init__.py`. |
| RMX-? | The zipapp also holds `remix_engine/COMMIT` (the 40-character commit) | `image/build.py`'s `engine_commit()` already reads that file from a zipapp for the v86 receipt; nothing wrote it until now. |
| RMX-? | `remix-engine --version` is answered in `__main__.main()` before the commands are imported | The import of every command takes about 150 ms; the budget for `--version` is 150 ms and `remix` asks once per run. It now takes about 10 ms. |
| RMX-? | `doctor` JSON gains `engine` (`version`, `commit`, `mode` of `zipapp` or `checkout`) and `warnings` (tools whose version differs from `engine.toml`); the schema number stays 1 | Added keys only, which readers ignore. A zipapp carries the `[tools]` table inside; a checkout reads `engine.toml` by walking up. |
| RMX-? | `engine.toml` `[tools]` gains `mtools = "4"`; there is no `genisoimage` key | The brief lists `mtools 4`. Ubuntu's `genisoimage` and `mkisofs` print the same `3.02a09` here, so one key (`mkisofs`) avoids a warning on every machine that has only the other. A tool matches when its version starts with the tested one (`4.0.50` matches `4`). |
| RMX-? | In a zipapp the protected path is the `.pyz` file itself (`safepaths.REPO`), and `engine_commit()` does not look for a `.git` around it | The checkout's `parents[3]` count landed two folders above the archive, so a `.pyz` in `~/bin` refused every output under `~`. Found by running a real `remix build` with the `.pyz`; fixed in `engine/` with a test. |
| RMX-? | The Rust lookup in `crates/remix-cli/src/engine.rs` matches the brief; one extra rule is documented | When `$REMIX_ENGINE` is set and non-empty it is the only path tried (no fallback to the others), and a file there must end in `.pyz`. `docs/engine.md` says so. |
| RMX-? | CI uploads `actions/upload-artifact` pinned to `v4.6.2` by SHA, 7 days | The workflow pins every action by SHA except the markdown linter; this keeps that rule. |
