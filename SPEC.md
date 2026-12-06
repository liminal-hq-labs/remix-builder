# Remix Builder specification

The source of truth for behaviour. A change that alters behaviour updates this file in the same change. Each section is short and points to the topic page that holds the detail ([docs/README.md](docs/README.md) lists them). Nothing described here works yet unless "Status" says so.

## Purpose

Make your own remix of Afterglow for ReactOS. The Afterglow Remaster is an unofficial remaster of ReactOS 0.4.16 built from source in the fork `liminal-hq-labs/afterglow-for-reactos`, as an installable disc. Remix Builder lets a person change what that disc installs — colours, wallpapers, shortcuts, programs, the disc's boot names — and get a new disc, or a `v86` disk image for a web page, with a checked licence package beside it, without building ReactOS and without a golden install. It is a `remix` command line and a small native app on Lintel, both writing the same remix folder, and `remix-engine`, the Python engine in this repository's `engine/` (RMX-61).

Remix Builder and the discs it makes are unofficial: not made, endorsed or supported by the ReactOS Project. The licence package lists what a remix contains and where its source is; it is not legal advice.

## Users and scenarios

- **A teacher or a demo-giver** makes a disc that starts with their wallpaper, their shortcuts and one program at logon, and hands it to a class.
- **A tinkerer** tries a darker scheme or a retro look across the whole desktop and test-boots it in QEMU in under 20 minutes.
- **A project such as Quill** expresses its own remix as a folder that anyone can rebuild: Quill's Try ReactOS page runs a `quill-tryme` remix on the `v86` target, which is this project's finish line (RMX-75, WP-RMX-19).
- **Someone who received a remix** rebuilds it byte for byte from its folder, or reads the commands that made it (`remix journal`).

## Non-goals

- Rebuilding ReactOS or Afterglow from source, or patching binaries: the icon set, pointers, Start orb, logon banner, cold-boot colours, text-mode palette, boot logo and the installed boot entry's name are compiled into the fork's build and come from the base disc (RMX-20, RMX-64, [docs/remix-model.md](docs/remix-model.md), "What a user cannot change").
- Unattended answers on a published disc: refused always; `[install]` keys apply to the test install CD and the `v86` image only (RMX-36, RMX-76).
- Legal advice, or deciding whether a remix may be shared or sold. The tool lists, packages, checks its own part and warns.
- Telemetry, update checks or any connection at start (RMX-23).
- A second implementation of the engine's recipe resolution, locks, cabinets or ISO writing in Rust (RMX-2, RMX-61).

## Components

| Part | Where | What |
|---|---|---|
| `remix-engine` | `engine/`, standard-library Python 3.12 or later; shipped as `remix-engine.pyz` (RMX-61, RMX-62, [docs/engine.md](docs/engine.md)) | The engine: probes the base disc, resolves and locks recipes, builds the base kit, writes the remix cabinet, hive INF and disc, runs QEMU for the test boot and the `v86` image, emits events ([docs/briefs/engine/INTERFACES.md](docs/briefs/engine/INTERFACES.md)) |
| `remix-model` | `crates/remix-model` | The remix folder: layout, ownership marker, safe paths, staged promotion, editing `remix.toml` against the engine's schema (embedded, RMX-71) with comments kept, the journal, reading the kit |
| `remix-cli` | `crates/remix-cli`, binary `remix` | The command line ([docs/cli.md](docs/cli.md)); drives `remix-engine` and relays its events |
| `remix-licence` | `crates/remix-licence` | The independent licence-package checker (RMX-35) |
| `remix-preview` | `crates/remix-preview` | The desktop mock that `remix preview` writes (the ten Remaster schemes' colours, labelled "Preview, not a screenshot", RMX-18, RMX-132), wallpaper conversion to the BMP the disc carries (at `remix add`, RMX-72, RMX-145), shortcut icon frames |
| `remix-events` | `crates/remix-events` | The event protocol's types and the error catalogue `errors/catalogue.toml` |
| `remix-sources` | `crates/remix-sources` | The source catalogue, the consented fetcher and cache, the packager and the reproducible `remix-folder` tar (RMX-138 to RMX-143) |
| The app | `apps/remix-app`, binary `remix-builder`, its own workspace on Lintel (RMX-1.2) | Edits the folder through `remix-model` in-process and builds only by spawning `remix build` and `remix verify`; also spawns `remix check`, `remix doctor` and `remix licences fetch` (RMX-8, RMX-73) |

## The remix model

Detail: [docs/remix-model.md](docs/remix-model.md).

- **A remix is a folder** whose recipe extends the base disc's defaults (`[recipe] extends = "base:afterglow"`, resolved against the kit's `base.json`, RMX-31, RMX-63), names that disc by SHA-256 (`[base] kind = "afterglow-fork"`), and changes only what the model allows.
- **The base** is a disc of the Afterglow Remaster built from the fork. No release exists yet, so the proxy is a local fork disc named by `[base] iso_path` and its SHA-256 (RMX-63); a disc made by `rl` is refused (`base.kind`).
- **The base kit** is a reproducible tar the engine makes from the disc (`remix-engine kit`): `kit.json`, `disc-tree.json` (every file with its SHA-256), `cab-tree.json` (every file in `reactos.cab`), `base.json` (themes, wallpapers, boot names, desktop links, the registry values the schema owns), `inventory.json`, `sources.json`, the disc's `notices/` and `SHA256SUMS`. A kit will ship beside a fork release (RMX-6).
- **The delta** adds a second cabinet `i386/remix.cab` with `remix.inf`, a hive INF `i386/remixreg.inf` applied by text-mode Setup, and two `txtsetup.sif` lines; sets the theme in both `unattend.inf` files; changes the live environment's wallpapers, theme and desktop links (not its registry); writes a first-logon `REMIX.CMD` only when needed; renames the disc's boot entries; writes the disc reproducibly and reads it back (RMX-64). Every edit is guarded by the published file's SHA-256. `reactos.cab` is never changed.
- **The `v86` target** (`remix.target = "v86"`) installs the remix disc in QEMU and writes the disk image as zstd parts with a manifest in `out/v86/`, the shape Quill's page reads (WP-RMX-15).

## The remix folder

```text
remix.toml  remix.lock.json  files/  wallpapers/  icons/  reg/  licences/  .remix/{owned,journal.toml,schema.sha256}  out/
```

`out/` is written only by `remix build`, staged and promoted whole: the disc, its payload manifest, the licence package, `SHA256SUMS`, `receipt.json`, `build.log`, `build.events.jsonl`, after a test boot `test-boot/`, and for the `v86` target `v86/`. Large and regenerable files live in the engine's work folder (`$REMIX_WORK`, default `~/.cache/remix-builder`), never in the remix folder (RMX-22, RMX-67). The app and the CLI write byte-identical folders, proved by replaying the app's journal with the CLI (RMX-8).

## Recipe keys

Detail: [docs/recipe-keys.md](docs/recipe-keys.md). Every change is a recipe key, validated against `remix-engine schema --json` (committed as `engine/schema/recipe-schema.json`), with a lock entry. Keys: `[base]`, `[remix]` (`title`, `author`, `contact`, `version`, `pattern`, `distribution`, `target`), `appearance.scheme` (ten palettes, RMX-65), `wallpapers.default`, `wallpapers.fit`, `[[wallpapers.extra]]`, `desktop.*`, `mouse.linear`, `typography.*` and `welcome.tour` (each behind a kit feature, RMX-66), `[[shortcuts]]`, `[[files]]`, `[[startup]]`, `[registry] files`, `[[components]]`, `[sources] include` (RMX-38), `boot.*` (the disc's names, RMX-9, RMX-98), `iso.volume`, `[install]` (test CD and `v86` only) and `[image]` (`v86` only). Every `rl` key (`iso.setup_theme`, `wallpapers.scenes`, `settings.*`, `sounds.*`, `trim.*`, `iso.live_wallpapers`, `iso.exclude_reg`, `regional.formats`, `boot.entry_name`) is refused with `key.unsupported`; trim waits for WP-RMX-14 (RMX-14).

Configuration patterns are copied into a new folder (RMX-7, RMX-24): `afterglow` (the identity remix), `dark`, `retro`, `kiosk`, `quill-style`, `minimal` (needs a trimmed disc, so `init` refuses it with `pattern.needs` today) and `quill-tryme` (the `v86` remix Quill builds, WP-RMX-19).

## Registry values

Detail: [docs/registry-values.md](docs/registry-values.md). A remix reaches the installed registry through the hive INF `remixreg.inf`, which text-mode Setup applies: `HKCU` values go to the Default User hive and so reach every new user, `HKLM` values to the machine (RMX-64). The live environment's registry is not changed. The `[typography]` keys (RMX-45 to RMX-50: UI face, smoothing, orientation, hinting and stem darkening, contrast, writing `FontSmoothing`, `FontSmoothingType`, `FontSmoothingOrientation`, `FontSmoothingGamma`, `AfterglowFontHinting` and `AfterglowStemDarkening`) and `welcome.tour` (RMX-59, writing `HKLM\Software\Liminal HQ\Afterglow Porchlight` `Autostart`) are adopted, each offered only when the kit has the feature it needs (RMX-66).

## The licence package

Detail: [docs/licences.md](docs/licences.md). Every build writes `out/licences/`: `REMIX-README.txt`, `REMIX-CHANGES.txt`, `README-AFTERGLOW.txt` and `AFTERGLOW-CHANGES.txt` (byte-identical to the disc's), `inventory.json`, `INVENTORY.txt`, `LICENSES/`, `SOURCE.txt`, `CREDITS.txt`, `WARNINGS.txt`, optionally `source/`, and `SHA256SUMS`. The engine writes the first, the remix's own files; `remix` adds the rest (RMX-74, [INTERFACES.md](docs/briefs/engine/INTERFACES.md) "The licence package").

- **Checks fail the build**, and only on what the tool itself ships: `LIC-TEXT`, `LIC-UNKNOWN`, `LIC-CREDIT`, `LIC-SOURCE`, `LIC-PACKAGED`, `LIC-MATCH`, `LIC-UNOFFICIAL`.
- **Warnings never do**, because they are about the user's own choices (owner, 2026-12-03): `WARN-UNDECLARED`, `WARN-NO-SOURCE`, `WARN-CONTACT`, `WARN-NONCOMMERCIAL`, `WARN-LICENCE-UNKNOWN`, `WARN-MICROSOFT` (RMX-10 to RMX-13, RMX-29).
- **The licence manager** lists every component and file, lets the user declare their own files at any time (optional), and packages pinned sources into `out/licences/source/` beside the disc, never on it, only after showing sizes and asking (RMX-38 to RMX-44).
- - **The checker** (`remix-licence`) reads the package, the kit's disc tree and cabinet tree and the disc's notices by the rules in [docs/licences.md](docs/licences.md), "What the checker reads" (RMX-123 to RMX-130); `remix licences check` exits 1 on any failure and never on a warning.
- **`remix licences`** is the licence manager ([docs/cli.md](docs/cli.md)): `list`, `declare` and `undeclare` (which edit the recipe in one journalled transaction), `warnings` (always exit 0, with the not-legal-advice line), `sources`, `include` and `exclude`, `fetch` and `check`. Packaged sources are fetched only on explicit consent into `WORK/sources/<sha256>`, resumed where the server allows, renamed into place only after the SHA-256 matches, and never under `--offline` (RMX-138 to RMX-142); a build never downloads (RMX-88); the remix folder's own tar is reproducible (RMX-41, RMX-139).
- The unofficial line stays word for word in `REMIX-README.txt`. "Not legal advice" appears in `REMIX-README.txt`, the licence screen, `remix licences warnings` and these docs (RMX-42, RMX-74).

## Command line

Detail: [docs/cli.md](docs/cli.md). `remix [--dir DIR] [--json] [--work DIR] [--offline] COMMAND [ARGS...]`, with the global flags before or after the command (RMX-79), and the commands `doctor`, `patterns`, `init`, `set`, `unset`, `add`, `remove`, `explain`, `diff`, `preview`, `licences`, `check`, `lock`, `build`, `verify`, `journal`. Exit 0 on success, 1 when the command fails, 2 on a usage error, 3 when `doctor` or `check` finds a host problem a person must fix, 130 when cancelled (RMX-55, RMX-70). With `--json`, a one-shot command prints its warnings and ends with one `result` or `error` object; a usage error is an `error` with code `usage`. A streaming command (`build`, `verify`, `licences fetch`) prints event lines with `--json` or `--events` and ends with one `done`. `remix build` is the only command that writes `out/`; `remix verify` is separate so a host without KVM still finishes a build. The folder commands (`init`, `set`, `unset`, `add`, `remove`, and `licences declare`, `undeclare`, `include` and `exclude`) edit through `remix-model` in a transaction and journal the command in canonical form (RMX-80, RMX-81). `remix preview [--out DIR]` writes the desktop mock at 1× and 2×, each extra wallpaper and each shortcut icon as PNG files, by default into `out-preview/`, without the engine or the network (RMX-144); `remix add wallpaper` converts a PNG, JPEG or BMP to the 24-bit 1024 × 768 BMP the disc carries (RMX-145). `check [--test-boot]` lists everything that can fail before a build and exits 0, 1 or 3 (RMX-87); `build [--test-boot] [--events]` and `verify [--events]` drive the engine (RMX-83 to RMX-90). `explain`, `lock`, `check`, `build` and `verify` run `remix-engine` and exit 1 with `engine.missing` when none is found; `init` probes the disc with it when it is there, and the other commands work without it.

## Event protocol

Detail: [docs/events.md](docs/events.md). JSON lines, `"v": 1`, kinds `stage`, `progress`, `log`, `warning`, `error` (stable `code`), `artefact` (its file kind in `kind_of`) and `done` (RMX-30, RMX-70). `remix-engine … --events -` writes them on its standard output (RMX-69); `remix build --events` relays them: it adds its own stages `preflight` and `package`, numbers a run's stages from 1, does not relay the engine's `done` but ends the run with its own after the promotion, and turns a line that is not an event into a `log` with source `remix` (RMX-83, RMX-84). The app reads them and never parses log text.

## The app

Detail: [docs/app-screens.md](docs/app-screens.md). Dark first, a 40 px header bar with round window buttons, a 220 px sidebar, a 28 px status bar, dialogs as child windows, every string from a catalogue, sentence case, Canadian English. Nine screens: Start, Appearance, Wallpapers and icons, Apps and files, System trim (disabled on the disc target with the reason), Boot and branding, Licences and sources, Check and build, Result; dialogs D1 to D6 and Preferences. Keyboard first (`Ctrl+1` to `Ctrl+9`, `F6`, `Ctrl+B`, `Ctrl+Shift+B`), AccessKit names and roles everywhere, text to 200%, `en-XA` and `ar-XB` without clipping. Product name "Remix Builder"; About reads "Afterglow Remix Builder — an unofficial ReactOS remix tool by Liminal HQ Labs" (RMX-28). The app never builds in-process, never opens a disc image, never writes `out/` and never runs the engine or QEMU itself; cancel signals only its own child (§4.4).

## Safety

Detail: [docs/remix-model.md](docs/remix-model.md), "Safety". `remix` writes only in a folder holding `.remix/owned` or an empty folder it then marks, and refuses the repository, the engine's work folder, the home folder, `/`, a folder holding the base disc, and links into any of them. One build at a time per folder (`.remix/build.lock`). A build writes a stage folder and promotes it whole; a failed or cancelled run never touches `out/`, and a cancel signals only the engine `remix` started and its process group (RMX-85). Every download is shown with its size first, checked against its pinned SHA-256, and never happens with `--offline`.

## Settings and defaults

| Setting | Default | Meaning |
|---|---|---|
| Base disc | A fork disc named by SHA-256; the local proxy until a fork release | RMX-63 |
| `appearance.scheme` | `dusk` | One of ten Afterglow palettes (RMX-65) |
| `remix.distribution` | `private` | Shapes warnings only |
| `remix.target` | `iso` | or `v86`, the disk parts Quill's page boots (WP-RMX-15) |
| `[sources] include` | `[]` | No sources packaged unless asked (RMX-38) |
| Disk floor | 18 GiB free on the work and remix folders' file systems, plus the sources still to fetch; `REMIX_DISK_FLOOR` (bytes) overrides for development and tests | RMX-32, RMX-87 |
| Memory cap for a build | 3 GiB (a user scope, and the engine's own soft `RLIMIT_AS`); `REMIX_MEMORY_MAX` overrides | RMX-33, RMX-77, RMX-86 |
| Cancel grace | 25 s from SIGTERM to SIGKILL; `REMIX_CANCEL_GRACE` overrides | RMX-85 |
| Work folder | `$REMIX_WORK`, else `~/.cache/remix-builder` | Kits, extraction, stages, VMs, packaged sources (RMX-67) |
| Test boot | "Build and test-boot" on Linux with KVM, "Build" elsewhere | RMX-15 |
| Network | none at start; consent before the first download; `--offline` | RMX-23, RMX-44 |

## Hosts

Detail: [docs/packaging.md](docs/packaging.md). Linux x86_64 with KVM is the only build host at first (RMX-16). The app runs where Lintel does (Linux, then Windows); there it edits, previews and checks licences, and Build is disabled with the reason until a WSL 2 or container engine lands. The engine needs Python 3.12 or later and `xorriso`, `mkisofs` or `genisoimage`, `gcab`, `cabextract`, `mtools`, QEMU and `zstd` (`engine.toml`). Packages: a CLI bundle with `remix-engine.pyz` (built in CI), a Linux app tarball and AppImage (built locally), a Windows MSI descriptor for Liminal Installer, nothing for macOS yet; nothing published without the owner (RMX-17, RMX-26, RMX-78).

## Limits

- A disc build: about 2 to 4 minutes and about 5 GB of scratch on a warm cache; a test boot about 10 to 15 minutes with KVM. Estimates, not measurements.
- `remix` release binary under 8 MB stripped; `init` plus 20 edits under 1 s. The app: cold start under 500 ms, 200 MB resident, binary under 25 MB; the log view holds 200,000 lines.
- Volume label up to 32 letters, digits, spaces and underscores; boot entry names start `ReactOS (`, hold the closing bracket, printable ASCII without a double quote, at most 64 characters (RMX-9, RMX-98).

## Status

- **Exists:** this specification, its topic pages and the work-package briefs (`docs/briefs/`). The Cargo workspace: `remix-model` (the folder, the embedded engine schema, safe paths, staged promotion, the build lock, the journal, patterns), `remix-events` (the event protocol and `errors/catalogue.toml`), `remix-licence` (the package checker), `remix-preview` (the mock and wallpaper conversion) and `remix-sources` (the catalogue, fetcher and packager). The `remix` binary, where every command works and none answers "not built yet": `check`, `build` and `verify` are proved against a fake engine only. The six patterns (`afterglow`, `dark`, `retro`, `kiosk`, `minimal`, `quill-style`). `remix-engine` with `probe`, `doctor`, `schema`, `explain`, `lock`, `inventory` and `kit`, tested on a synthetic disc and the proxy disc. The app's window skeleton on Lintel, built locally only. CI for formatting, clippy, tests, headers, markdown, banner, shell scripts, workflows, decision ids and the engine's lint and tests.
- **Does not exist:** the engine's `remix-iso`, `remix-verify` and `remix-image` (stubs that exit 1 "not built yet"), so no remix disc, test boot or `v86` image has been made; the engine does not yet accept the `--memory-max` that `remix` passes, so the `remix` commands that run the real engine fail (`engine.failed`) until it does; the app's screens; the `quill-tryme` pattern; packages. In progress: WP-RMX-3 and WP-RMX-10 ([docs/work-packages.md](docs/work-packages.md)).
