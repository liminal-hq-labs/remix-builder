# Remix Builder specification

The source of truth for behaviour. A change that alters behaviour updates this file in the same change. Each section is short and points to the topic page that holds the detail ([docs/README.md](docs/README.md) lists them). Nothing described here works yet unless "Status" says so.

## Purpose

Make your own remix of Afterglow for ReactOS. Afterglow for ReactOS is an unofficial remaster of ReactOS 0.4.16, published as an installable disc. Remix Builder lets a person change what that disc installs — colours, wallpapers, shortcuts, programs, boot names — and get a new disc with a checked licence package beside it, without building ReactOS and without a golden install. It is a `remix` command line and a small native app on Lintel; both write the same remix folder, and `rl` from [reactos-liminal](https://github.com/liminal-hq-labs/reactos-liminal) does the engine work.

Remix Builder and the discs it makes are unofficial: not made, endorsed or supported by the ReactOS Project. The licence package lists what a remix contains and where its source is; it is not legal advice.

## Users and scenarios

- **A teacher or a demo-giver** makes a disc that starts with their wallpaper, their shortcuts and one program at logon, and hands it to a class.
- **A tinkerer** tries a darker scheme or a retro look across the whole desktop and test-boots it in QEMU in under 20 minutes.
- **A project such as Quill** expresses its own remix as a folder that anyone can rebuild (the `quill-style` pattern now; QAGRR on the later `v86` target).
- **Someone who received a remix** rebuilds it byte for byte from its folder, or reads the commands that made it (`remix journal`).

## Non-goals

- Rebuilding ReactOS or Afterglow from source, or patching binaries: the icon set, pointers, Start orb, logon banner, cold-boot colours, text-mode palette and boot logo come from the base disc (RMX-20, [docs/remix-model.md](docs/remix-model.md), "What a user cannot change").
- Unattended answers on a published disc: refused always; `[install]` keys apply to the test install CD only (RMX-36).
- Legal advice, or deciding whether a remix may be shared or sold. The tool lists, packages, checks its own part and warns.
- Telemetry, update checks or any connection at start (RMX-23).
- A second implementation of `rl`'s recipe resolution, locks, cabinets or ISO writing (RMX-2).

## Components

| Part | Where | What |
|---|---|---|
| `rl` | [reactos-liminal](https://github.com/liminal-hq-labs/reactos-liminal), Python, pinned in `engine.toml` (RMX-53) | The engine: resolves recipes, locks, writes cabinets and discs, runs QEMU. Gains `rl schema`, `rl kit`, `rl remix-iso`, `rl remix-verify` and `--events` in the Python work packages |
| `remix-model` | `crates/remix-model` | The remix folder: layout, ownership marker, safe paths, staged promotion, editing `remix.toml` against `rl`'s schema with comments kept, the journal |
| `remix-cli` | `crates/remix-cli`, binary `remix` | The command line ([docs/cli.md](docs/cli.md)); drives `rl` and relays its events |
| `remix-licence` | `crates/remix-licence` | The independent licence-package checker (RMX-35) |
| `remix-preview` | `crates/remix-preview` | The desktop mock, wallpaper conversion to the BMP the disc carries, shortcut icon frames |
| `remix-events`, `remix-sources` | later crates (WP-RMX-7, WP-RMX-17) | The event types; the source catalogue, fetcher and packager |
| The app | `apps/remix-app`, binary `remix-builder`, its own workspace on Lintel (RMX-1.2) | Edits the folder through `remix-model` in-process and builds only by spawning `remix build` and `remix verify` (RMX-8) |

## The remix model

Detail: [docs/remix-model.md](docs/remix-model.md).

- **A remix is a folder** whose recipe extends the recipe the published disc was built from (`extends = "base:afterglow"`, RMX-31), names that disc by SHA-256, and changes only what the model allows.
- **The base kit** is a small archive published beside each disc (`afterglow-remix-kit-vX.Y.Z.tar`, RMX-6): `kit.json`, `disc-tree.json` (every file with its SHA-256), the payload manifest, the disc's edits as data, the recipe chain, the licence inventory and `SHA256SUMS`. Until a release carries a kit, a remix names the disc by `[base] iso_path` and uses a kit built locally (RMX-5, RMX-5.1).
- **The delta** re-cabs `i386/afterglow.cab` and `afterglow.inf` (RMX-4), regenerates the first-logon files from the remix recipe, the live environment's settings and folders, the boot names and the notices, writes the disc with the pinned writer and reads it back. Every edit is guarded by the published file's SHA-256. `reactos.cab` is never changed.
- **Which disc is the base** is open (RMX-58): the model is designed for the disc `rl` publishes; a disc built from the Afterglow fork needs its own kit and delta (WP-RMX-18).

## The remix folder

```text
remix.toml  remix.lock.json  files/  wallpapers/  icons/  reg/  licences/  .remix/{owned,journal.toml,schema.sha256}  out/
```

`out/` is written only by `remix build`, staged and promoted whole: the disc, its payload manifest, the licence package, `SHA256SUMS`, `receipt.json`, `build.log`, `build.events.jsonl` and, after a test boot, `test-boot/`. Large and regenerable files live in `rl`'s work folder (`$RL_WORK`, default `~/.cache/reactos-liminal`), never in the remix folder (RMX-22). The app and the CLI write byte-identical folders, proved by replaying the app's journal with the CLI (RMX-8).

## Recipe keys

Detail: [docs/recipe-keys.md](docs/recipe-keys.md). Every change is a recipe key, validated against `rl schema --json`, with a lock entry. New keys (WP-RMX-1): `[base]`, `[remix]` (`title`, `author`, `contact`, `version`, `pattern`, `distribution`, `target`), `appearance.scheme` (eight schemes, RMX-19), `[[wallpapers.extra]]`, `[settings.reg_switches]` (RMX-25), `regional.formats`, `[[components]]`, a `component` on files, wallpapers and builds, `[sources] include` (RMX-38), `[[startup]]`, `[boot]` (RMX-9). Existing `rl` keys a remix uses: `iso.*`, `wallpapers.*`, `settings.*`, `[[shortcuts]]`, `[[files]]`, `[builds]`, `sounds.*`, `trim.*` (refused on the disc until RL-85.2 lifts, RMX-14).

Six configuration patterns are copied into a new folder (RMX-7, RMX-24): `afterglow` (the identity remix), `dark`, `retro`, `kiosk`, `quill-style`, and `minimal` (needs a trimmed disc).

## Registry values

Detail: [docs/registry-values.md](docs/registry-values.md). A remix reaches the registry only through data the base disc already applies — the first logon's settings files and the live environment's `[AfterglowLive]` section on `rl`'s disc. **Proposed, not decided:** a `[typography]` table for the fork's font settings (RMX-45 to RMX-50: UI face, smoothing, orientation, hinting and stem darkening, contrast, writing `FontSmoothing`, `FontSmoothingType`, `FontSmoothingOrientation`, `FontSmoothingGamma`, `AfterglowFontHinting` and `AfterglowStemDarkening`) and a `welcome.tour` key for Porchlight (RMX-59, writing `HKLM\Software\Liminal HQ\Afterglow Porchlight` `Autostart`). Both apply only to a fork base.

## The licence package

Detail: [docs/licences.md](docs/licences.md). Every build writes `out/licences/`: `README.txt`, `inventory.json`, `INVENTORY.txt`, `LICENSES/`, `NOTICE.txt` and `CHANGES.txt` (byte-identical to the disc's), `SOURCE.txt`, `CREDITS.txt`, `WARNINGS.txt`, optionally `source/`, and `SHA256SUMS`.

- **Checks fail the build**, and only on what the tool itself ships: `LIC-TEXT`, `LIC-UNKNOWN`, `LIC-CREDIT`, `LIC-SOURCE`, `LIC-PACKAGED`, `LIC-MATCH`, `LIC-UNOFFICIAL`.
- **Warnings never do**, because they are about the user's own choices (owner, 2026-12-03): `WARN-UNDECLARED`, `WARN-NO-SOURCE`, `WARN-CONTACT`, `WARN-NONCOMMERCIAL`, `WARN-LICENCE-UNKNOWN`, `WARN-MICROSOFT` (RMX-10 to RMX-13, RMX-29).
- **The licence manager** lists every component and file, lets the user declare their own files at any time (optional), and packages pinned sources into `out/licences/source/` beside the disc, never on it, only after showing sizes and asking (RMX-38 to RMX-44).
- `NOTICE.txt`'s unofficial line stays word for word. "Not legal advice" appears in `README.txt`, the licence screen, `remix licences warnings` and these docs (RMX-42).

## Command line

Detail: [docs/cli.md](docs/cli.md). `remix [--dir DIR] [--json] COMMAND [ARGS...]` with the commands `doctor`, `patterns`, `init`, `set`, `unset`, `add`, `remove`, `explain`, `diff`, `preview`, `licences`, `check`, `lock`, `build`, `verify`, `journal`. Exit 0 on success, 1 when the command fails, 2 on a usage error. `remix build` is the only command that writes `out/`; `remix verify` is separate so a host without KVM still finishes a build.

## Event protocol

Detail: [docs/events.md](docs/events.md). JSON lines, `"v": 1`, kinds `stage`, `progress`, `log`, `warning`, `error` (stable `code`), `artefact` and `done` (RMX-30). `rl … --events FD` emits them; `remix build --events` relays them on standard output; the app reads them and never parses log text.

## The app

Detail: [docs/app-screens.md](docs/app-screens.md). Dark first, a 40 px header bar with round window buttons, a 220 px sidebar, a 28 px status bar, dialogs as child windows, every string from a catalogue, sentence case, Canadian English. Nine screens: Start, Appearance, Wallpapers and icons, Apps and files, System trim (disabled on the disc target with the reason), Boot and branding, Licences and sources, Check and build, Result; dialogs D1 to D6 and Preferences. Keyboard first (`Ctrl+1` to `Ctrl+9`, `F6`, `Ctrl+B`, `Ctrl+Shift+B`), AccessKit names and roles everywhere, text to 200%, `en-XA` and `ar-XB` without clipping. Product name "Remix Builder"; About reads "Afterglow Remix Builder — an unofficial ReactOS remix tool by Liminal HQ Labs" (RMX-28). The app never builds in-process, never opens a disc image, never writes `out/` and never runs `rl` or QEMU itself; cancel signals only its own child (§4.4).

## Safety

Detail: [docs/remix-model.md](docs/remix-model.md), "Safety". `remix` writes only in a folder holding `.remix/owned` or an empty folder it then marks, and refuses the repository, `rl`'s work folder, the home folder, `/`, a folder holding the base disc, and links into any of them. One build at a time per folder. Every download is shown with its size first, checked against its pinned SHA-256, and never happens with `--offline`.

## Settings and defaults

| Setting | Default | Meaning |
|---|---|---|
| Base disc | `rl`'s published Afterglow disc, named by SHA-256 | RMX-5, RMX-5.1, RMX-58 |
| `appearance.scheme` | `dusk` | One of eight Afterglow schemes (RMX-19) |
| `remix.distribution` | `private` | Shapes warnings only |
| `remix.target` | `iso` | `v86` later (WP-RMX-15) |
| `[sources] include` | `[]` | No sources packaged unless asked (RMX-38) |
| Disk floor | 18 GB free on the work and remix folders' file systems | RMX-32 |
| Memory cap for a build | 3 GB (a user scope, else `RLIMIT_AS` on Python) | RMX-33 |
| Work folder | `$RL_WORK`, else `~/.cache/reactos-liminal` | Downloads and scratch |
| Test boot | "Build and test-boot" on Linux with KVM, "Build" elsewhere | RMX-15 |
| Network | none at start; consent before the first download; `--offline` | RMX-23, RMX-44 |

## Hosts

Detail: [docs/packaging.md](docs/packaging.md). Linux x86_64 with KVM is the only build host at first (RMX-16). The app runs where Lintel does (Linux, then Windows); there it edits, previews and checks licences, and Build is disabled with the reason until a WSL 2 or container engine lands. Packages: a Linux tarball and AppImage first, a Windows MSI through Liminal Installer, an unsigned macOS `.dmg` later; nothing published without the owner (RMX-17, RMX-26).

## Limits

- A disc build: about 2 to 4 minutes and about 5 GB of scratch on a warm cache; a test boot about 10 to 15 minutes with KVM. Estimates, not measurements.
- `remix` release binary under 8 MB stripped; `init` plus 20 edits under 1 s. The app: cold start under 500 ms, 200 MB resident, binary under 25 MB; the log view holds 200,000 lines.
- Volume label up to 32 letters, digits, spaces and underscores; boot entry names start `ReactOS (`, end `)`, printable ASCII, at most 40 characters (RMX-9).

## Status

- **Exists:** this specification and its topic pages; the Cargo workspace with the four crates holding only types and codes; the `remix` binary with every command answering "not built yet" with its work package (RMX-55); the app's window skeleton on Lintel, built locally only; CI for formatting, clippy, tests, headers, markdown, banner, shell scripts, workflows and decision ids.
- **Does not exist:** any command's behaviour; `rl`'s remix stages; a base kit; a remix disc. The next package is WP-RMX-5 ([docs/work-packages.md](docs/work-packages.md)).
