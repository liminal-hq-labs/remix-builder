# The event protocol

How the engine (`remix-engine`) tells `remix`, and `remix` tells the app, what a build is doing (RMX-30, RMX-70). The app never parses log text: it reads these objects. The engine's event writer exists (WP-RMX-18); its stages come with WP-RMX-3, WP-RMX-9 and WP-RMX-15, and `remix` relays them in WP-RMX-7. The canonical copy of the engine's side is [briefs/engine/INTERFACES.md](briefs/engine/INTERFACES.md) "Events"; this page and it agree.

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

The engine's `remix-iso` stages in order: `folder`, `base`, `extract`, `cabinet`, `live`, `iso`, `licences` (`of` 7). `remix-verify` adds `boot_install` and `boot_logon`; `remix-image` adds `image_install`, `image_logon`, `image_normal` and `image_parts`. `remix build` adds its own `preflight` before the engine and `package` after it, and renumbers `n` and `of` so a run counts from 1. The app shows the event's `title` for an id it has no string for, so S8 ([app-screens.md](app-screens.md)) follows whatever stages arrive.

## Error codes

The catalogue (`errors/catalogue.toml`, WP-RMX-7) gives each code a title and "what to do"; the strings are in [app-screens.md](app-screens.md), dialog D5.

| Code | From | Meaning |
|---|---|---|
| `disk.space` | `remix` | Less than the floor free on the work or remix folder's file system (RMX-32) |
| `tool.missing`, `tool.version` | `remix doctor`, engine | A tool is not installed, or is not the pinned version |
| `kvm.absent` | `remix` | No KVM; the test boot would take hours |
| `base.mismatch`, `base.missing` | engine | The base disc is not the one the kit names, or is not here |
| `base.kind` | engine | The disc is not a fork disc, or the kit names another kind |
| `kit.mismatch` | engine | The kit's own sums fail, or it names another disc |
| `key.unsupported` | engine, `remix-model` | A key the base kind or the kit's features cannot apply, or a retired `rl` key |
| `engine.missing` | `remix` | No engine found where `remix` looks (RMX-68) |
| `image.failed` | engine | The `v86` image could not be made |
| `file.missing` | `remix` | A file in the recipe is not in the folder |
| `licence.failed` | `remix-licence` | One of the `LIC-*` checks failed ([licences.md](licences.md)) |
| `sources.unfetched` | `remix` | A packaged source is ticked but not fetched, and downloads are off |
| `guard.mismatch` | engine | A file on the disc is not the published one, so the build stopped instead of guessing |
| `boot.timeout`, `logon.failed` | engine | The test boot did not reach the desktop, or the first-logon script reported a failure |
| `build.locked` | `remix` | Another build holds this folder |
| `folder.unsafe` | `remix-model` | The folder is one `remix` refuses to write ([remix-model.md](remix-model.md), "Safety") |
| `memory.cap` | `remix` | The build ran out of its memory allowance (RMX-33) |
| `not-built` | `remix` | The scaffold's answer: the command is not built yet; the object also names `command` and `package` (RMX-55) |

## Cancelling

The app sends SIGTERM to its own `remix` child, by the PID it holds; `remix` forwards it to the engine, which stops QEMU by confirmed identity (the driver copied from `rl`) and exits 130. The stream then ends with `done` and `outcome` `cancelled`. After 30 seconds without `done` the app ends its own child group and says so ([app-screens.md](app-screens.md), "It never runs QEMU itself").

## Changes

A change to the fields, kinds, stage ids or codes goes in [briefs/engine/INTERFACES.md](briefs/engine/INTERFACES.md), this page and a decision row before either side ships it. The protocol stays at `v` 1 until a reader exists that a change would break.
