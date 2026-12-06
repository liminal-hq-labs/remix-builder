# WP-RMX-17 — Licence manager and packaged sources

**Builder:** one Sonnet. **Estimate:** 3 builder-days. **Branch:** `feat/wp-rmx-17-licence-manager`. **Starts after:** WP-RMX-5 is merged (it needs `remix-model`'s transactions and the `remix-sources` stub); `licences check` waits for WP-RMX-4b's merge, so build it last. **Runs beside:** WP-RMX-7 and WP-RMX-8's phase 2. Read [README.md](README.md) first; its rules, "Crate APIs → `remix-sources`" and "The `--json` output" are binding. Read [docs/licences.md](../../licences.md) "The licence manager" whole.

## Finish line

- `remix-sources` implements README's API: the catalogue reader for the kit's `sources.json`; the cache at `WORK/sources/<sha256>`; a resumable fetcher that writes `<sha256>.part`, resumes with an HTTP `Range` request where the server allows, checks the SHA-256 before renaming, deletes the file and names the source on a mismatch; the `Offline` transport that never opens a socket; the size plan; the reproducible `remix-folder` tar (RMX-41: `remix.toml`, `remix.lock.json`, `files/`, `wallpapers/`, `icons/`, `reg/`, `licences/` only; sorted paths, mtime 0, uid and gid 0, mode 0644 or 0755, no user or group names, ustar); and the writer of `out/licences/source/` (hard link within one file system, else copy) and `source/manifest.json`.
- The `remix licences` command group works, human and `--json` (README "The `--json` output"): `list [--files]`, `declare PATH... [--component ID] [--licence L] [--copyright C] [--licence-file F] [--source URL|included] [--source-note T]`, `undeclare PATH...`, `warnings`, `sources`, `include ID...|--all`, `exclude ID...`, `fetch [ID...|--all] [--yes]`, `check [DIR]`.
- `fetch` shows every URL and size and asks for consent on a terminal (`--yes` skips the question; with `--json` and no `--yes` it refuses with `download.refused`, because a script must consent explicitly); `--offline` refuses before any socket. With `--json` it streams `progress` events (`unit` `bytes`) and ends with `done`.
- `declare` and `undeclare` edit the recipe through `remix-model`'s `upsert_component` and `set_component_of` in one transaction, journalled as the `remix licences …` command.
- `warnings` always exits 0 and prints the "not legal advice" line (RMX-42).
- `check [DIR]` runs `remix_licence::check` on `DIR` (default `out/licences/`).
- `SPEC.md` "The licence package", `docs/licences.md` and `docs/cli.md` updated; decision rows for the consent rule under `--json` and the tar format.

## Owns

`crates/remix-sources/**` (the stub WP-RMX-5 made), `crates/remix-cli/src/cmd/licences.rs` and `crates/remix-cli/src/cmd/licences/` (one file per subcommand if it grows), the `licences` row of `crates/remix-cli/src/cmd/mod.rs`, `crates/remix-cli/tests/licences.rs`, `tests/fixtures/sources/**`.

## Must not touch

`crates/remix-licence` (WP-RMX-4b's; ask its builder for an API change), `crates/remix-model` (ask the lead; WP-RMX-5's API already has what this needs), `crates/remix-events` and `errors/catalogue.toml` (WP-RMX-7's), the root `Cargo.toml`, `engine/`.

## Interfaces

README "Crate APIs → `remix-sources`". The catalogue it reads (the kit's `sources.json`, written by the engine — a proposal for the engine planner):

```json
{
	"v": 1,
	"sources": [
		{"id": "reactos", "name": "ReactOS 0.4.16 (commit 822e8647)", "url": "https://codeload.github.com/reactos/reactos/tar/822e8647792a2c43f033e3e00ed273d59f163c7b", "sha256": "<hex>", "size": 0, "licence": "GPL-2.0-or-later", "covers": ["reactos"], "note": null},
		{"id": "afterglow-remaster", "name": "Afterglow Remaster (commit …)", "url": "…", "sha256": "<hex>", "size": 0, "licence": "GPL-2.0-or-later", "covers": ["afterglow"], "note": null},
		{"id": "mingw-runtime", "name": "MinGW runtime DLLs", "url": null, "sha256": null, "size": null, "licence": "…", "covers": ["winevdm"], "note": "Not available to package yet (RMX-43)"}
	]
}
```

The `remix-folder` source is not in the catalogue; this crate adds it. `source/manifest.json`:

```json
{"v": 1, "sources": [{"id": "reactos", "file": "reactos-822e8647.tar", "url": "…", "sha256": "<hex>", "size": 0, "licence": "GPL-2.0-or-later", "covers": ["reactos"]}]}
```

The HTTP client is `ureq` with `rustls` and no default features beyond TLS, held to a 64 KiB buffer; `HttpTransport` is the only code that may create a socket. Until a kit exists, read the catalogue from `tests/fixtures/sources/sources.json` in tests and from `WORK/kits/<sha>/sources.json` at run time (absent: `kit.missing`, with the advice to build once).

## Tests

- A local server in the test (`std::net::TcpListener` on `127.0.0.1:0`, a thread serving fixture bytes, honouring `Range`, and able to drop the connection half-way): sizes shown before fetch; a bad SHA-256 rejected and the file deleted; an interrupted fetch resumed from the `.part` size; a server without `Range` restarts from zero.
- `--offline` with a full cache builds the package and the server's accept count stays 0; `--offline` with an empty cache is `download.refused` and the server's accept count stays 0.
- The `remix-folder` tar is byte-identical across two runs, across a `touch` of every file, and across a different umask.
- `source/manifest.json` and the CLI JSON outputs as goldens (`RMX_UPDATE_GOLDEN=1`).
- `declare` then `journal` then replay gives the same `remix.toml`.

## Budgets

No network in any test. A 1 GB fetch held in under 64 MB resident (a test behind `#[ignore]` that serves a generated 1 GB stream from the local server and reads `VmHWM` from `/proc/self/status`; run it once and report). The cache and any large test file under `/mnt/games/scratch/remix-builder/wp-rmx-17/`, never `/tmp`.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-17/`: transcripts of `licences sources`, a `fetch` with its consent question and progress, `licences warnings`, `licences check` on WP-RMX-4b's good fixture; the 1 GB memory figure. Not verified: real upstream URLs and sizes (the kit's catalogue does not exist yet).
