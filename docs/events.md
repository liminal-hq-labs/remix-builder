# The event protocol

How `rl` tells `remix`, and `remix` tells the app, what a build is doing (RMX-30). The app never parses log text: it reads these objects. Nothing emits them yet; `rl` gains `--events` in WP-RMX-3 and WP-RMX-9, and `remix` relays them in WP-RMX-7. Until then this page is the contract both sides build to.

## Transport

- **JSON lines.** One JSON object per line, UTF-8, `\n` line ends, no pretty-printing. A line that does not parse is a protocol error; the reader logs it and keeps reading.
- **Where.** `rl remix-iso … --events FD` writes to the file descriptor it is given, so the engine's own standard output and error stay a plain log. `remix build --events` and `remix verify --events` write to standard output, one object per line, and nothing else goes there.
- **Versioned.** Every object has `"v": 1`. A reader refuses a larger `v` it does not know with a clear message, and ignores fields it does not know inside a `v` it does.
- **Stable codes.** `error` and `warning` objects carry a `code` that never changes meaning. The app maps codes to plain words ([app-screens.md](app-screens.md), dialog D5); an unknown code shows the engine's message as it is.

## Kinds

| `kind` | Fields | Meaning |
|---|---|---|
| `stage` | `id`, `n`, `of`, `title` | A stage started; `n` of `of`. The app highlights it and times it |
| `progress` | `id`, `done`, `total`, `unit` (`bytes`, `files`) | Determinate progress inside the current stage. A stage that cannot measure (Setup in QEMU) sends none, and the app shows an indeterminate bar, never a fake percentage |
| `log` | `level` (`debug`, `info`), `text`, `source` (`rl`, `remix`, `qemu`) | A log line. Kept in `out/build.log` and the app's log view |
| `warning` | `code`, `text`, `subject` | Something the user may want to know. Never stops the build (for example the licence warnings, `WARN-*`) |
| `error` | `code`, `message`, `detail`, `subject` | The build stopped. `detail` is the technical text folded under "Details" |
| `artefact` | `kind` (`screenshot`, `iso`, `payload`, `package`, `log`), `path`, `sha256` | A file was written; for a test-boot screenshot the app refreshes its picture |
| `done` | `outcome` (`built`, `verified`, `failed`, `cancelled`), `receipt` | The run finished. Always the last object |

An example from the plan: `{"v":1,"kind":"stage","id":"cabinet","n":4,"of":9}`.

## Stage ids

The Build screen's nine stages (S8 in [app-screens.md](app-screens.md)) in order: `folder`, `base`, `extract`, `cabinet`, `live`, `iso`, `licences`, then for a test boot `boot_install` and `boot_logon`. A build without the test boot has `of` 7.

## Error codes

The catalogue (`errors/catalogue.toml`, WP-RMX-7) gives each code a title and "what to do"; the strings are in [app-screens.md](app-screens.md), dialog D5.

| Code | From | Meaning |
|---|---|---|
| `disk.space` | `remix` | Less than the floor free on the work or remix folder's file system (RMX-32) |
| `tool.missing`, `tool.version` | `remix doctor`, `rl` | A tool is not installed, or is not the pinned version |
| `kvm.absent` | `remix` | No KVM; the test boot would take hours |
| `base.mismatch`, `base.missing` | `rl` | The base disc is not the one the kit names, or is not here |
| `file.missing` | `remix` | A file in the recipe is not in the folder |
| `licence.failed` | `remix-licence` | One of the `LIC-*` checks failed ([licences.md](licences.md)) |
| `sources.unfetched` | `remix` | A packaged source is ticked but not fetched, and downloads are off |
| `guard.mismatch` | `rl` | A file on the disc is not the published one, so the build stopped instead of guessing |
| `boot.timeout`, `logon.failed` | `rl` | The test boot did not reach the desktop, or the first-logon script reported a failure |
| `build.locked` | `remix` | Another build holds this folder |
| `folder.unsafe` | `remix-model` | The folder is one `remix` refuses to write ([remix-model.md](remix-model.md), "Safety") |
| `memory.cap` | `remix` | The build ran out of its memory allowance (RMX-33) |
| `not-built` | `remix` | The scaffold's answer: the command is not built yet; the object also names `command` and `package` (RMX-55) |

## Cancelling

The app sends SIGTERM to its own `remix` child, by the PID it holds; `remix` forwards it to `rl`, which stops QEMU by confirmed identity (RL-82). The stream then ends with `done` and `outcome` `cancelled`. After 30 seconds without `done` the app ends its own child group and says so ([app-screens.md](app-screens.md), "It never runs QEMU itself").

## Not decided yet

The field lists above are this repository's proposal, written from the plan's one example and its screens. `rl` has no event code yet, so WP-RMX-3 may refine them; a change goes in this page and a decision row before either side ships it.
