# WP-RMX-17 decision rows and SPEC text

Integrated into docs/decisions.md as RMX-138 to RMX-143 (RMX-A to RMX-F in order).

For the lead to reserve ids (`scripts/next-id.sh RMX 6 WP-RMX-17`), append to `docs/decisions.md` and merge into `SPEC.md`; this builder was told not to touch either file. Columns follow the table in `docs/decisions.md`.

## Decision rows

| Id | Decision | Choice | Why |
|---|---|---|---|
| RMX-A | Consent for downloads under `--json` | `remix licences fetch` shows every URL and size and asks on a terminal; `--yes` skips the question; with `--json` and no `--yes`, or with no terminal to ask on, it is `download.refused`; `--offline` refuses before any socket, even with `--yes` | A script must consent explicitly; the app passes `--yes` only after dialog D6. OWNER DECISION: may a script's `--json` imply consent; default: no; swap: `crates/remix-cli/src/cmd/licences/fetch.rs`, the `if !yes` block |
| RMX-B | The `remix-folder` tar format (amends RMX-41) | ustar, regular files only (no directory entries), paths in byte order, mtime 0, uid and gid 0, no owner names, mode 0644 or 0755 by the owner's execute bit; paths over what ustar's name and prefix fields hold are refused | Byte-identical across runs, touches and umasks, and readable by any tar. Swap: `crates/remix-sources/src/folder_tar.rs` |
| RMX-C | How a streaming `licences fetch` ends | `stage` (id `fetch`, one per source) and `progress` (`unit` `bytes`, at most every 250 ms) events, then one `done`: `built` on success or when nothing needed fetching, `failed` after an `error` object, `cancelled` with exit 130 on SIGINT or SIGTERM; a failure before any download starts is also an `error` then `done` | `done` must always be last on a streaming command; `Outcome` has no word for "fetched", so `built` stands for success. Swap: `fetch.rs` |
| RMX-D | The HTTP stack | `ureq` 3 with `rustls-no-provider` and the web roots, and `rustls` with the `ring` provider installed by `HttpTransport::new`, 64 KiB buffers | The default `aws-lc-rs` provider needs a C and CMake toolchain on every host; `ring` is already in the lock file. Swap: `crates/remix-sources/Cargo.toml` and `transport.rs` |
| RMX-E | The `Transport` trait returns a `Body` (amends the README's API) | `get(url, from)` gives `Body { reader, start, total }`, where `start` is `from` when the server honoured `Range` and 0 when it sent the whole file | The fetcher must tell a 206 from a 200 to resume or restart; a bare `Box<dyn Read>` cannot say. Swap: `transport.rs` and `fetch.rs` |
| RMX-F | Package file names and the remix folder in the catalogue | A packaged archive is `<id>-<first eight of its SHA-256>.<tar, tar.gz, tar.bz2, tar.xz, tar.zst, zip or 7z>`, the extension taken from the URL; the catalogue gains `remix-folder` (never fetched, state `local`, covers the user's component ids) added by `remix`, not the kit; `licences fetch` with no ids fetches the included sources | Stable, readable names that cannot collide; the kit never lists the user's own folder. Swap: `crates/remix-sources/src/package.rs` and `catalogue.rs` |

## SPEC.md, "The licence package"

Add after the paragraph about `source/`:

> `remix licences` is the licence manager (`docs/licences.md`, `docs/cli.md`): `list`, `declare` and `undeclare` (which edit the recipe in one journalled transaction), `warnings` (always exit 0, with the not-legal-advice line), `sources`, `include` and `exclude`, `fetch` and `check`. Packaged sources are fetched only on explicit consent into `WORK/sources/<sha256>`, resumed where the server allows, renamed into place only after the SHA-256 matches, and never fetched under `--offline`; the remix folder's own tar is reproducible (RMX-41).
