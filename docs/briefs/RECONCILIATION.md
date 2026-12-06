# Reconciliation of the engine and Rust briefs

The engine briefs ([engine/](engine/README.md)) and the Rust briefs ([rust/](rust/README.md)) were planned side by side. Where the Rust side's proposed engine boundary differed from [engine/INTERFACES.md](engine/INTERFACES.md), the engine's contract won and the Rust briefs now copy it. INTERFACES.md changed only where it had a real gap. The decisions are RMX-61 to RMX-78 in [../decisions.md](../decisions.md).

## Changes to INTERFACES.md (gaps)

| Gap | Change |
|---|---|
| `python3 -I -m remix_engine` cannot work: isolated mode ignores `PYTHONPATH` and the current folder | "Runs as" is `python3 -P -m remix_engine` with `PYTHONPATH` set to `engine/src` or the `.pyz`, plus the environment `remix` sets (RMX-68). WP-RMX-18 and WP-RMX-20 say the same |
| How `remix` finds the engine was only in WP-RMX-20 | "Finding it" added (the WP-RMX-20 order, `REMIX_ENGINE` as a path, `--version` as the handshake); WP-RMX-5 implements it, not WP-RMX-7 |
| `remix` cannot hand a child a second descriptor without `unsafe` | `--events -` means standard output, and is then the only thing written there (RMX-69) |
| No exit code for a cancelled run | 130 after SIGINT or SIGTERM, `done` `cancelled` last |
| RMX-33's `RLIMIT_AS` cannot be set on a child from safe Rust | global `--memory-max BYTES`; the engine sets its own soft limit, lifted for QEMU (RMX-77) |
| Who downloads was unstated | the engine never opens a socket; downloads and `--offline` are `remix`'s |
| Where `remix` keeps a kit it made | `kits/<iso sha256>.tar`; `images/` and `sources/<sha256>` listed |
| `remix remove` needs to name one entry of an array of tables; `iso.volume` needs a pattern | `identity` on `array-table` keys, optional `pattern` on `string`; the order of `keys` is the table order |
| What `remix` adds to the protocol on its own output | `kind_of` `receipt`, `command`, `package` and `args` on its own `error` objects, and the `result` kind; the engine writes none |
| Who writes which licence-package file | new section "The licence package": the engine writes six, `remix` adds the base notices from the kit, `INVENTORY.txt`, `WARNINGS.txt`, `source/` and `SHA256SUMS` (RMX-74) |
| Where the committed schema lives | `engine/schema/recipe-schema.json`, embedded by `remix-model` (RMX-71) |

## Rust briefs brought into line

| Topic | Rust proposal | Now (INTERFACES.md) |
|---|---|---|
| Package path | `engine/remix_engine/` | `engine/src/remix_engine/`, or `remix-engine.pyz` |
| Finding it | `REMIX_ENGINE` a JSON argument vector, `REMIX_PYTHON`, `REMIX_ENGINE_ROOT`, `share/remix-builder/engine` | `REMIX_ENGINE` a path; `.pyz` beside the binary, then `../share/remix-builder/remix-engine.pyz`, then `engine/src` |
| Handshake | `version --json` with `protocol` and `schema_sha256` | `--version` (`remix-engine 0.1.0 (COMMIT)`); `v` checked per line; the schema hashed by `remix` |
| Work folder | `REMIX_WORK`, `$XDG_CACHE_HOME`, `~/.cache` | `--work`, `REMIX_WORK`, `~/.cache/remix-builder`; `remix` always passes `--work` |
| Arguments | `--folder DIR`, `--work` per command, `--prepared P`, `--offline` | `--dir DIR`, `--kit KIT`; `--work` and `--memory-max` are global; no `--prepared`, no `--offline` |
| `doctor --json` | `{"v":1,"ready",tools:[{id,found,version,pinned,ok,package}]}`, exit 0 always | `{"schema":1,"tools":[{name,path,version,ok}],"kvm","work","memory"}`, exit 1 when a needed tool is missing; `remix doctor`'s own result now names tools by `name` |
| `explain --json` | `{"v":1,"resolved","changes":[{key,text}],"payload"}` | `{"schema":1,"resolved","changes":[{key,value,words,where}],"refused","unchecked_needs"}`; `remix diff`'s file part comes from the last build's payload manifest |
| `lock` | printed `{"v":1,"lock","sha256"}` | prints nothing; `--check` exists and `remix check` uses it |
| `kit` | `--out DIR --events -` | `--out KIT.tar`, no events, optional `--fork DIR --fork-commit SHA` |
| `remix-verify` | `--folder`, `--build OUT --out OUT/test-boot` | `--dir`, `--kit`, `--build B --out DIR`; the install CD comes from the stage or is made by the engine |
| `remix-image` | not used | `remix build` runs it for `remix.target = "v86"`, writing `out/v86/` |
| Wallpapers | converted at build into `--prepared` | converted at `remix add wallpaper`; the BMP is the entry's `source`, the image as given its `original` (RMX-72) |
| Schema document | `v`, `tables`, `status`, `choice`, `table-list`, `identity`, `items`, `under`, `max_len`, base kind `remaster` | `schema`, `kind` (`value`, `array-table`), `enum`, `list` with `of`, `max`, `needs`, `test_only`, `lock`; base kind `afterglow-fork`; `extends = "base:afterglow"` |
| Undecided keys | `status` `proposed`, `--allow-proposed`, `key.base`, `key.proposed` | ordinary keys behind `needs`; one code, `key.unsupported` (RMX-66) |
| `artefact` event | field `artefact`; kinds `receipt`, `kit`, `v86-parts`, `disk-image` | field `kind_of`; kinds `iso`, `payload`, `package`, `log`, `screenshot`, `parts`, `image`, plus `remix`'s `receipt` |
| Stage ids | `remix` emits `folder` and `licences` around the engine | the engine emits all seven; `remix` adds `preflight` and `package` |
| Error codes | `kit.missing` from the engine; no `base.kind`, `kit.mismatch`, `image.failed` | the engine's list; `kit.missing` is `remix`'s (a named kit not there) |
| Engine exit codes | 0, 1, 130 | 0, 1, 2, 130; `remix`'s 3 and 130 are its own (RMX-70) |
| Licence package | engine writes `NOTICE.txt`, `CHANGES.txt`, `README.txt`, `INVENTORY.txt` | no `NOTICE.txt`, `CHANGES.txt` or `README.txt`; engine writes `REMIX-README.txt`, `REMIX-CHANGES.txt`, `SOURCE.txt`, `CREDITS.txt`, `LICENSES/`, `inventory.json`; `remix` writes the rest |
| `inventory.json` | WP-RMX-4b's proposal (`v`, `base`, `texts`, `shipped_by`, `wallpapers`) | INTERFACES.md's (`schema`, `from`, `origin`, `declared`, `files`, `undeclared`); user components are `origin` `remix` |
| `sources.json`, `disc-tree.json`, `source/manifest.json` | `v`, `note` | `schema`, `fetchable` |
| Engine bundle | `share/remix-builder/engine/` copied from `engine/` | `share/remix-builder/remix-engine.pyz` from WP-RMX-20 |
| Quill contract | `iso` target; WP-RMX-14 and 15 "later" | `v86` target, `out/v86/`, `docs/quill.md` (WP-RMX-19); WP-RMX-15, 19 and 20 in the plan; WP-RMX-14 not needed (RMX-75) |
