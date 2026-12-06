# WP-RMX-5 — decision rows and SPEC edits for the lead

Integrated into docs/decisions.md as RMX-79 to RMX-82.

Rows to append to `docs/decisions.md`; ids RMX-79 to RMX-82 are reserved for WP-RMX-5 (`docs/ids/RMX-79-82-wp-rmx-5.toml`). `SPEC.md`, `docs/decisions.md`, `docs/progress.md` and `docs/work-packages.md` were left alone, as asked.

| Id | Decision | Choice and why | Default and swap |
|---|---|---|---|
| RMX-79 | The argument parser (RMX-55 said "until WP-RMX-5 picks one") | `clap` 4 with derive. Global flags (`--dir`, `--json`, `--work`, `--offline`) may come before or after the command; a usage error exits 2 and, with `--json`, is one `error` object with code `usage`. Commands no package has built yet take any arguments (`trailing_var_arg`) and answer `not-built` through the dispatch table in `crates/remix-cli/src/cmd/mod.rs`. Values that may start with `-` (`set` values, `--arguments`, a startup command) are accepted as they are, so the journal can replay them. `--version` prints `remix 0.1.0`. | Taken. Swap: `crates/remix-cli/src/cli.rs` |
| RMX-80 | The journal's canonical form and replay | Each entry holds the command's arguments after `remix` with global flags dropped: `init` names its folder `.` and always carries `--title`, source paths are absolute (not resolved), options appear in a fixed order and only when given; `sha256` maps each file the edit wrote. Replaying the entries in order (`init` inside an empty folder, the rest with `--dir`) gives a byte-identical folder, which `crates/remix-cli/tests/folder.rs` proves with 20 edits. | Taken. Swap: the `argv` builders in `crates/remix-cli/src/cmd/` |
| RMX-81 | How `remix-model` keeps a hand-edited recipe, and what a snapshot holds | Edits use `toml_edit`; a new table is given an explicit position before the first existing table that comes later in the schema's order (`recipe`, `base`, then the order of `keys`), so comments, key order and whitespace survive. A transaction writes every file and `remix.toml` to temporary names, renames them together and appends one journal entry; a refused edit changes nothing. `snapshot` keeps the recipe, the journal and the user's folders, with files over 8 MiB remembered by SHA-256 only (restore keeps them if they are still there, else `file.missing`). `Scheme` is gone: the schema's `choices` are the list. An edit on a folder whose `.remix/schema.sha256` differs from the embedded schema is refused with `schema.drift`; `remix lock` rewrites the digest. | Taken. Swap: `SNAPSHOT_LIMIT` in `crates/remix-model/src/folder.rs` |
| RMX-82 | Smaller calls of WP-RMX-5 | `add wallpaper` accepts only a 24-bit BMP (kept as `original` and `source`) until `remix-preview` converts other formats, then refuses with `image.unreadable`. `REMIX_PATTERNS` reads patterns from a folder instead of the embedded ones (development and tests). `doctor` is ready when the engine is found, every tool is at least its pin, KVM opens and both file systems have 18 GiB free; a newer tool only warns; `build_host` leaves KVM and disk out. The engine is always passed `--work` and `--memory-max` (3 GiB); the `systemd-run` wrapper is for the long build commands and is WP-RMX-7's to apply. `regex-lite` is the one dependency added beyond the brief's list, for the schema's string `pattern`. A file in `[[files]]` needs a destination in a folder below the drive root (`Quill/QUILL32.EXE`), written with `/`. | Taken. Swap: `crates/remix-cli/src/cmd/add/wallpaper.rs`, `doctor.rs` |

OWNER DECISION: none; every call above had a default in the brief or the contract.

## `SPEC.md` edits wanted

The brief asks for "Command line" and "Status" to describe what now works. As `SPEC.md` was off limits for this package, the lead applies it; its substance is:

- **Command line:** add `[--work DIR] [--offline]` to the synopsis; say the global flags may come before or after the command; say a usage error with `--json` is an `error` object with code `usage`; add that the folder commands (`init`, `set`, `unset`, `add`, `remove`) edit through `remix-model` in a transaction and journal the command in canonical form, that `explain` and `lock` run `remix-engine` and exit 1 with `engine.missing` when none is found, and that every other command works without it (RMX-79 to RMX-82).
- **Status, Exists:** replace "the four crates holding only types and codes; the `remix` binary with every command answering \"not built yet\"" with "`remix-model` (the folder, the schema, safe paths, staged promotion, the build lock, the journal, patterns), `remix-events` (the event protocol and `errors/catalogue.toml`) and stubs for the rest; the `remix` binary, whose `doctor`, `patterns`, `init`, `set`, `unset`, `add`, `remove`, `explain`, `diff`, `lock` and `journal` work and whose `preview`, `licences`, `check`, `build` and `verify` answer \"not built yet\" with their work package".
- **Status, Does not exist:** replace "any `remix` command's behaviour" with "`preview`, `licences`, `check`, `build` and `verify`"; say `remix-model` embeds a fixture in the schema's shape until WP-RMX-1 lands; "next" becomes WP-RMX-6, WP-RMX-7 and WP-RMX-17.

## `docs/progress.md` entry wanted

WP-RMX-5 done: workspace, `remix-model`, `remix-events` with `errors/catalogue.toml`, the `remix-sources` stub, and the folder commands of `remix`. Not verified: any run against the real engine (only the fake in `crates/remix-cli/tests/fake-engine/`), the real schema (a fixture stands in), `patterns/` (empty until WP-RMX-6).

## Other files that mention the old state

`AGENTS.md` "Repository layout" and `CLAUDE.md` list four crates and do not name `remix-events` or `remix-sources`; `docs/work-packages.md` still lists WP-RMX-5 as next.
