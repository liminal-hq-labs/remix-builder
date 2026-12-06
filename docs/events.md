# The event protocol

How the engine (`remix-engine`) tells `remix`, and `remix` tells the app, what a build is doing (RMX-30, RMX-70). The app never parses log text: it reads these objects. The engine's event writer exists (WP-RMX-18); its stages come with WP-RMX-3, WP-RMX-9 and WP-RMX-15, and `remix` relays them (WP-RMX-7, proved against a fake engine). The canonical copy of the engine's side is [briefs/engine/INTERFACES.md](briefs/engine/INTERFACES.md) "Events"; this page and it agree.

## Transport

- **JSON lines.** One JSON object per line, UTF-8, `\n` line ends, no pretty-printing. A line that does not parse is a protocol error; the reader logs it and keeps reading.
- **Where.** `remix-engine remix-iso … --events -` writes to its standard output, which then carries nothing else; its log goes to standard error (RMX-69). `--events FD` writes to a descriptor instead, for callers that can pass one. `remix build --events` and `remix verify --events` write to standard output, one object per line, and nothing else goes there.
- **Versioned.** Every object has `"v": 1`. A reader refuses a larger `v` it does not know with a clear message, and ignores fields it does not know inside a `v` it does.
- **Stable codes.** `error` and `warning` objects carry a `code` that never changes meaning. The app maps codes to plain words ([app-screens.md](app-screens.md), dialog D5); an unknown code shows the engine's message as it is.

## Kinds

| `kind` | Fields | Meaning |
|---|---|---|
| `stage` | `id`, `n`, `of`, `title` | A stage started; `n` of `of`. The app highlights it and times it |
| `progress` | `id`, `done`, `total`, `unit` (`bytes`, `files`) | Determinate progress inside the current stage. A stage that cannot measure (Setup in QEMU) sends none, and the app shows an indeterminate bar, never a fake percentage |
| `log` | `level` (`debug`, `info`), `text`, `source` (`engine`, `remix`, `qemu`) | A log line. Kept in `out/build.log` and the app's log view |
| `warning` | `code`, `text`, `subject` | Something the user may want to know. Never stops the build (for example the licence warnings, `WARN-*`) |
| `error` | `code`, `message`, `detail`, `subject` | The build stopped. `detail` is the technical text folded under "Details". `remix`'s own errors may add `command`, `package` (on `not-built`) and `args` (the catalogue's placeholders) |
| `artefact` | `kind_of` (`iso`, `payload`, `package`, `log`, `screenshot`, `parts`, `image`; `remix` adds `receipt`), `path`, `sha256` | A file was written; for a test-boot screenshot the app refreshes its picture. The file kind is `kind_of` because `kind` is the event's own |
| `done` | `outcome` (`built`, `verified`, `failed`, `cancelled`), `receipt` | The run finished. Always the last object |
| `result` | `command`, `data` | `remix --json` only: the answer of a one-shot command, its last line; never from the engine |

An example: `{"v":1,"kind":"stage","id":"cabinet","n":4,"of":7,"title":"Write the remix cabinet"}`.

## Stage ids

The engine's `remix-iso` stages in order: `folder`, `base`, `extract`, `cabinet`, `live`, `iso`, `licences` (`of` 7). `remix-verify` adds `boot_install` and `boot_logon`; `remix-image` adds `image_install`, `image_logon`, `image_normal` and `image_parts`. `remix build` adds its own `preflight` before the engine and `package` after the engine's `licences`, and renumbers `n` and `of` so a run counts from 1: with `--test-boot` the two `boot_*` stages follow `package`, with the `v86` target the four `image_*` stages follow those. A `build` is `preflight` (1), the seven of `remix-iso` (2 to 8), `package` (9) and up to six more; a `verify` is `preflight` and the two `boot_*` stages. `remix` relays the engine's lines unchanged except the renumbered `stage`, does not relay the engine's `done` (it ends the run with its own, the last line), and turns a line that is not an event into a `log` with source `remix`. Its own `artefact` events are `package` (`licences`) and `receipt` (`receipt.json`, with its SHA-256). The app shows the event's `title` for an id it has no string for, so S8 ([app-screens.md](app-screens.md)) follows whatever stages arrive.

## Error codes

The catalogue (`errors/catalogue.toml`, created by WP-RMX-5, edited afterwards by WP-RMX-7) gives each code a title, a "what to do" with `{placeholders}` and the exit code; the strings of the first sixteen are in [app-screens.md](app-screens.md), dialog D5. `remix-events::catalogue` embeds it. `remix`'s own errors carry the placeholders in `args`.

| Code | From | Meaning |
|---|---|---|
| `usage` | `remix` | The command line was wrong (exit 2; only as JSON, with `--json`) |
| `not-built` | `remix` | The command is not built yet; the object also names `command` and `package` (RMX-55) |
| `folder.unsafe` | `remix-model` | The folder is one `remix` refuses to write ([remix-model.md](remix-model.md), "Safety") |
| `folder.not-remix`, `folder.not-empty` | `remix-model` | No `.remix/owned` here; `init` into a folder with files and no marker |
| `pattern.unknown`, `pattern.needs` | `remix-model` | No such pattern; it needs something this base lacks |
| `key.unknown`, `key.invalid`, `key.unsupported` | `remix-model`, engine | Not in the schema; value refused; the base kind or the kit's features cannot apply it, or a retired `rl` key |
| `item.exists`, `item.missing` | `remix-model` | `add` of a name already there; `remove` of one that is not |
| `schema.drift`, `lock.drift` | `remix-model`, `remix` | The folder was written against another schema; `remix.lock.json` does not match |
| `file.missing` | `remix` | A file in the recipe is not in the folder |
| `engine.missing`, `engine.protocol`, `engine.failed` | `remix` | No engine found (RMX-68); `--version` does not name `remix-engine` or a line has a larger `v`; it exited without an answer |
| `tool.missing`, `tool.version` | `remix doctor`, engine | A tool is not installed, or is not the pinned version |
| `kvm.absent`, `disk.space` | `remix` | No KVM; less than the floor free (RMX-32) |
| `memory.cap` | `remix` | The build ran out of its memory allowance (RMX-33) |
| `base.mismatch`, `base.missing`, `base.kind` | engine | The base disc is not the one the kit names, is not here, or is not a fork disc |
| `kit.mismatch`, `kit.missing` | engine, `remix-model`, `remix` | The kit's sums fail or it names another disc; a named kit is not there |
| `guard.mismatch` | engine | A file on the disc is not the published one, so the build stopped instead of guessing |
| `image.failed` | engine | The `v86` image could not be made |
| `licence.failed`, `licence.package` | `remix-licence` | One of the `LIC-*` checks failed ([licences.md](licences.md)); a folder that is not a package |
| `sources.unfetched` | `remix` | A packaged source is ticked but not fetched, and downloads are off |
| `download.refused`, `download.mismatch`, `download.failed` | `remix-sources` | Offline; SHA-256 wrong; network failure |
| `image.unreadable` | `remix-preview`, `remix` | A wallpaper or icon could not be decoded |
| `build.locked`, `build.none` | `remix-model`, `remix` | Another build holds this folder; `verify` with no build in `out/` |
| `boot.timeout`, `logon.failed` | engine | The test boot did not reach the desktop; the first-logon setup failed |

## Cancelling

The app sends SIGTERM to its own `remix` child, by the PID it holds; `remix` forwards it to the engine's PID (never to any other), which stops QEMU by confirmed identity (the driver copied from `rl`) and exits 130. `remix` gives the engine 25 seconds (`REMIX_CANCEL_GRACE`) to finish, then sends SIGKILL to the engine's process group, and ends the stream with `done` and `outcome` `cancelled` and exit 130; the stage is left for diagnosis and `out/` is never touched. After 30 seconds without `done` the app ends its own child group and says so ([app-screens.md](app-screens.md), "It never runs QEMU itself").

## Changes

A change to the fields, kinds, stage ids or codes goes in [briefs/engine/INTERFACES.md](briefs/engine/INTERFACES.md), this page and a decision row before either side ships it. The protocol stays at `v` 1 until a reader exists that a change would break.
