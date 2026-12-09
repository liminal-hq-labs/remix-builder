# The remix model

What a remix is, the base kit it starts from, how the delta is applied, what it can never change, the folder the CLI and the app write, the preview and the safety rules. What it can change is in [recipe-keys.md](recipe-keys.md). Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

## What a remix is

A remix is a folder. Its recipe extends the recipe the published disc was built from, names that disc by SHA-256, and changes only what the remix model allows. Building it means: take the published disc, check every file against the disc's kit (below), apply the delta, write a new disc with the pinned writer, and write a licence package beside it. No golden install, no patcher, no QEMU is needed to make the disc; QEMU is used only to test-boot it.

## The base kit

A delta needs to know exactly what the published disc holds. The disc carries the bytes, but not their description: which files it has and what each should hash to, what is inside `i386/reactos.cab`, which themes and wallpapers exist, what the boot menu calls its entries, and where its licences and sources are. So each fork disc gets a **base kit**, a small tar that `remix-engine kit` writes from the disc itself (a fork release would carry it as an asset, see [release-kit.md](release-kit.md)):

| File | What | Read from |
|---|---|---|
| `kit.json` | schema, kind (`afterglow-fork`), the disc's SHA-256, size, volume, publisher and file name, the fork's repository and, when given, its commit and whether the README was checked against it, the ReactOS tag and commit, the detected `features`, the engine's version, the tools' versions and which one read the cabinet | the disc's volume descriptor, `probe`, the engine's table |
| `disc-tree.json` | every file of the disc: path, size, SHA-256 (the guard list for every edit) | the extracted disc |
| `cab-tree.json` | every `[SourceFiles]` entry of `reactos.inf` with its directory id and directory, and the size and SHA-256 of the file inside `reactos.cab` | `reactos.inf` and `cabextract` |
| `base.json` | the ten themes (id, file, install path, colour style, wallpaper, SHA-256), the default style path, the wallpapers, the boot title and entries and the installed entry's name, the live desktop's `.lnk` files, the `reactos.inf` directory ids, and the registry values the recipe's keys own, as `i386/registry.inf` sets them | the `.theme` files, `freeldr.ini`, `Profiles/All Users/Desktop/`, `reactos.inf`, `registry.inf` |
| `inventory.json` | the licence inventory of the disc (see [licences.md](licences.md)) | `inventory.base`, from the engine's table or the fork's checkout |
| `sources.json` | the sources that can be packaged: the ReactOS commit, the fork's commit when the kit knows it, the Afterglow art and savers, Wine Gecko, WineVDM, and the remix folder (made at build time), with a SHA-256 and size that stay empty until measured | the inventory's pins |
| `notices/` | the disc's `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` and `LICENSES/`, as bytes, for the licence package | the extracted disc |
| `SHA256SUMS` | every file above | written last |

The tar is reproducible: sorted names, mode 0644 (0755 for folders), owner 0, no names, time 0, ustar, uncompressed, so two runs on one disc give the same bytes. `kit.open` checks `SHA256SUMS` and `kit.json`'s schema before it gives anything back, and a failure is `kit.mismatch`. A kit is refused for any disc `probe` does not call `afterglow-fork` (`base.kind`). The disc is extracted once into `$REMIX_WORK/extract/<iso sha256>/`, reused while its `.complete` marker still matches its listing, and `reactos.cab` is read as one stream because it holds some names twice (`notepad.exe` is in two folders), so its files are never extracted into one folder. A cabinet file that `reactos.inf` does not list, or a listed one the cabinet does not hold, fails the kit.

`--fork DIR --fork-commit SHA` records the commit the disc was built from and compares the disc's `README-AFTERGLOW.txt` with the fork's copy at that commit (`git show`, the checkout is never changed): equal gives `fork.checked = readme`, different stops with `kit.mismatch`. It also lets the inventory read the fork's pins instead of the engine's table. A kit with no commit builds only private remixes.

Until a disc is released, a developer builds the kit from a local disc (`remix-engine kit --iso afterglow.iso --out kit.tar`), and the remix names the disc by path instead of by address. That is the Labs mode; a public remix needs a released disc and kit (RMX-5, RMX-6).

## How the delta is applied

The fork's unchanged Setup already reads three things from the disc, so a remix adds data and never touches `reactos.cab` (RMX-4, restated for the fork base; the three hooks are in [FORK-DISC.md](briefs/engine/FORK-DISC.md)). `remix-engine remix-iso` runs seven stages (`folder`, `base`, `extract`, `cabinet`, `live`, `iso`, `licences`), and the disc writer is described in [iso.md](iso.md).

1. **Folder.** Resolve the recipe against the kit (a refused key stops here as `key.unsupported`) and check the lock.
2. **Base.** The disc named by `[base] iso_path` must be the kit's disc by size and SHA-256 (`base.mismatch`, `base.missing`, `base.kind` for a disc that is not a fork disc).
3. **Extract.** The disc is extracted once into the work folder (`extract/<iso sha256>/`, shared with the kit) and copied with reflinks where the file system allows; every file is checked against `disc-tree.json`, and the first bad path ends the build as `guard.mismatch`. Each later edit is guarded again by the published file's SHA-256.
4. **Cabinet.** A second cabinet, `i386/remix.cab` (`gcab -c -z`, files sorted without regard to case, times fixed to the remix epoch, `TZ=UTC`), with its sibling `remix.inf`, and a hive INF, `i386/remixreg.inf` (UTF-16LE with a byte order mark, CRLF). `i386/txtsetup.sif` gains `Cabinet = remix.cab` after `Cabinet = reactos.cab` and `AddReg = remixreg.inf,AddReg` at the end of `[HiveInfs.Install]`; every other byte is unchanged, and `[HiveInfs.Upgrade]` is not touched.
   - Files under `C:\ReactOS\` go in the cabinet with the directory id `reactos.inf` gives that folder, else a new directory entry. Files elsewhere (`C:\Quill\...`) go under `Remix\payload\` and the first logon copies them, because a test boot showed that Setup creates an absolute directory such as `\Quill` empty and does not copy the files listed under it.
   - Registry values (typography, the mouse, desktop keys, the welcome tour, `[[startup]]`, the `.reg` files) are `AddReg` lines in `remixreg.inf` and reach the Default User hive at install time. A key at its default writes nothing.
   - The theme: `remix.theme` (the scheme's own `.theme` with the wallpaper and fit changed) in `Resources\Themes\Afterglow`, named by `[Shell] CustomDefaultThemeFile` in `i386/unattend.inf`. When only the scheme is set, the scheme's own `.theme` is named and no file is added.
   - The trim, when `[trim]` is set ([trim.md](trim.md)): the groups' `[SourceFiles]` lines leave `i386/reactos.inf`, their registry values leave `i386/registry.inf`, and filtered copies of the cabinet's own shortcut and `syssetup.inf` files go into `remix.cab` under the same names. Nothing is written until the audit finds no remaining line naming a file that is left off (`trim.dangling`).
   - The first logon: only when a shortcut, a removed link, a staged file or a `[registry] logon_files` value needs it, an `HKLM ... RunOnce` value starts `REMIX.CMD`, which copies the shortcuts into `All Users`, deletes the removed links, copies the staged files, does each `logon_files` write or deletion with `reg add` or `reg delete` (`registry-NN`), and writes `remix.log` and `remix.done` with the build's nonce (16 hex digits from the lock's SHA-256 and the kit's, so two builds of one folder are the same disc).
5. **Live.** The live environment's `unattend.inf` names the same theme, the remix's wallpapers go to `reactos/Web/Wallpaper/`, its desktop shortcuts to `Profiles/All Users/Desktop/`, and the links it removes are deleted from there. The live registry is binary hives and is not changed, so registry values and `[[startup]]` do not reach the live disc (`explain` says so).
6. **Iso.** The boot menu names when the remix sets them (`freeldr.ini`), `check_no_answers` on both `unattend.inf` files, then the writer and a read-back that compares every file with the planned tree and checks the boot entry and the hybrid record.
7. **Licences.** The notices (`REMIX-README.txt` and `REMIX-CHANGES.txt` at the disc's root and in the cabinet for the Windows folder), `LICENSES/`, `SOURCE.txt`, `CREDITS.txt`, `inventory.json` and `NAME.payload.json` (`remix-payload/1`).

The identity remix (nothing set but its title) differs from the base in `REMIX-README.txt`, `REMIX-CHANGES.txt`, `i386/remix.cab`, `i386/remix.inf`, `i386/remixreg.inf` (an empty `[AddReg]`) and the two `txtsetup.sif` lines. A test proves exactly that list, on the synthetic disc and on the proxy disc.

The same tree plus the unattended answers is the **test install CD** (`--install-cd`), kept in the work folder and never published: `i386/unattend.inf` with `UnattendSetupEnabled = yes`, the `[install]` keys, `AutoPartition = 1`, `FormatPartition = 1`, `FsType = 0`, `BootLoaderLocation = 2` and `[Env] REMIX_TESTBOOT = 1`; `freeldr.ini` with `DefaultOS=Setup`; and `SetupDebugOptions = "/NODEBUG"`. When the remix needs no first-logon script, the install CD's cabinet still carries `REMIX.CMD` so a test boot always ends with the nonce; the payload lists it under `install.testcd_only`.

## What a user cannot change

Each of these is a hard refusal, not a setting the app hides.

- **The licence package.** Always written, and the tool's own part always checked (3.3); there is no key to turn it off or to drop a component the disc carries. The user's declarations and sharing choices are theirs and only warn (3.4). `NOTICE.txt`'s unofficial line ("not made, endorsed or supported by the ReactOS Project", `licences.notice_text`) stays word for word.
- **No unattended answers on a published disc.** `check_no_answers` runs on every remix disc before it is written (both `unattend.inf` files keep `UnattendSetupEnabled = no` and have no `[GuiRunOnce]`, `[Env]` or `[SetupParams]`, and Setup is never the default entry). `[install]` keys (computer name, owner, locale, time zone) apply to the test install CD only and are shown as "test boot only".
- **Pinned sources.** The base ISO, the Afterglow commit, the savers commit, the ISO writer and the cabinet writer are the kit's. A remix cannot move a pin; a new pin means a new base kit.
- **Patched binaries.** The icon set, pointers, Start orb, logon banner (`agmsgina.dll`), cold-boot colours (`win32k.sys`, Dusk), text-mode palette (`blue.sys`) and the boot logo kernel (`agntoskr.exe`) come from the base disc. Changing them needs the patchers and the golden disk, which the delta path does not have. So a non-Dusk scheme still shows Dusk for the half second before the logon and on the logon screen (honest note in the app, RMX-19).
- **`reactos.cab` stays byte for byte as ReactOS ships it**, and the stock boot entry stays as the fallback.
- **No network in the guest, no new kind of write.** A recipe chooses and parameterises steps (SPEC "Recipes"); the remix model adds data, never code that runs on the host. The base disc carries no Microsoft file (SPEC); a user file that looks like one only warns (`WARN-MICROSOFT`, RMX-13).
- **Root of the drive.** Files at the drive root are refused except the notices, as the cabinet split already does.

## The remix folder

The app writes exactly this folder, and the CLI's commands write the same bytes.

```text
my-remix/
  remix.toml                 the recipe (extends base:afterglow; tables in a canonical order; comments kept)
  remix.lock.json            the lock
  files/                     the user's files, by destination path (files/Quill/QUILL32.EXE; the recipe stores C:\Quill\QUILL32.EXE)
  wallpapers/                the user's source images as given (PNG, JPEG or BMP)
  icons/                     shortcut icons (.ico)
  reg/                       the user's own .reg files, and the generated remix-run.reg
  licences/                  licence texts the user's components bring
  .remix/
    owned                    the ownership marker (as rl's .rl-owned, RL-74.1)
    journal.toml             the edits as remix commands, in order (what `remix journal` prints)
    schema.sha256            the engine schema the folder was written against
  out/                       written only by `remix build`, staged and promoted whole
    NAME.iso                 the remix disc
    NAME.payload.json        the remix disc's payload manifest
    licences/                the licence package (section 3)
    SHA256SUMS               every file in out/
    receipt.json             the build receipt: lock digest, base kit digest, tool identities, stage timings, outcome
    build.log                the full log, plain text
    build.events.jsonl       the event stream as received
    test-boot/               after verify: screenshots, agsetup.log, the payload check report, the QEMU exit record
```

Large and regenerable files (the base kit, the extracted tree, the test install CD, the test disk, packaged sources) go in the engine's work folder (`$REMIX_WORK`, default `~/.cache/remix-builder`), never in the remix folder (RMX-67).

**The app emits that folder, proved by a test.** The app's edits go through `remix-model` in-process (RMX-8) and append to `.remix/journal.toml`; a test drives the app headlessly through a scripted session (locally, because CI has no Lintel), replays the journal with the CLI into a fresh folder, and requires the two folders to be byte-identical (excluding `out/`).

## What a test boot proves

`remix-engine remix-verify` (`remix verify`) installs the remix's test install CD onto a blank 4 GiB disk under QEMU with KVM (`pc`, Pentium III, 768 MB, `-vga std`, no network) in three runs on one disk, each ended by the guest itself: text-mode Setup from the CD, the graphical second stage, and the first logon. It then reads the installed FAT32 disk with `mtools` and compares it with the payload manifest. It proves that the fork's unchanged Setup applied what the disc carries, on one machine definition at 1024 × 768. It does not prove the published disc (which differs from the test CD only in its answers), the live environment, VirtualBox, UEFI, real hardware or `v86`.

Facts settled on the proxy disc (fork commit `65534646`, 2026-12-06; the hide-icons result on the same disc, and the `v86` image on the `19688d0` disc), each with its evidence frame in `~/Documents/Liminal HQ/Remix builder/WP-RMX-9/` (see `NOTES.md` there):

- **Setup reads a second cabinet and a second hive INF.** `Cabinet = remix.cab` and `AddReg = remixreg.inf,AddReg` are applied: every `install.files` entry is on the installed disk with its SHA-256, and every `install.registry` value is in the Default User hive and in the first user's `NTUSER.DAT` (`full/`, `kitchen/`).
- **A remix theme takes effect.** With `[Shell] CustomDefaultThemeFile` naming `remix.theme` (the Ember `.theme` with another wallpaper), the first user's hive holds `ThemeManager\ColorName = Ember`, `Wallpaper = ...\WP9Wall.bmp`, and the desktop shows the Ember window colours and the new wallpaper (`full/screenshots/desktop.png`). The Default User hive keeps the stock values; the theme is applied when the user is created. The Appearance page's preselection was not looked at by hand.
- **A scheme alone works the same way.** `appearance.scheme = "graphite"` names the scheme's own `.theme`; the first user's hive holds `ColorName = Graphite` and the Graphite wallpaper (`dark/`).
- **`RunOnce` with `%SystemRoot%` works as `REG_EXPAND_SZ`.** `cmd /c %SystemRoot%\Remix\REMIX.CMD` ran at the first logon, in every run, before the desktop; it wrote `remix.log`, `remix.done` and the serial lines. The plain `REG_SZ` form was not tried. The desktop is up for about 20 s after the script's last line (`shutdown -t 20`), which is the window for the desktop frame.
- **An absolute `\Quill` directory in `remix.inf` is created but its files are not copied.** Setup made `\Quill` and `\Quill\Sub` at the drive root, empty, and reported nothing. So files outside `C:\ReactOS\` stay staged under `Remix\payload\` and are copied at the first logon, which installed `C:\Quill\QUILL.EXE` and `C:\Quill\Sub\hello.txt` correctly (`kitchen/`).
- **The per-item `HideDesktopIcons` values hide the five stock icons; `HideIcons` hides the whole view.** On the fork before #125 `HideIcons` did nothing; since then it hides every icon, the remix's own shortcuts too, so `desktop.hide_icons = true` writes only the per-item values (RMX-362; see [HIDE-ICONS.md](briefs/engine/HIDE-ICONS.md)). `Policies\Explorer\NoDesktop` does nothing on the fork.
- **Typography values reach the first user.** `AfterglowFontHinting = 2` and `AfterglowStemDarkening = 0` are in both hives, and the desktop frame draws its text visibly differently from the identity frame's (`kitchen/`).
- **The stock install shows a "New Hardware Wizard" over the first desktop**, with or without a remix (`control/`, `identity/`). It is part of the base, not the remix.

A first-logon `RunOnce` value is deleted by the guest when it runs, so the check does not expect it; a run is `verified` only when every check passes: the serial log has this build's nonce, every action's `rc` is 0 and `done` is written, `remix.log` and `remix.done` on the disk agree, every file and registry value matches.

## Preview without a full build

| What | How | Honest about |
|---|---|---|
| Desktop mock | `remix-preview` (Rust) draws a 1024 × 768 mock: the wallpaper as the guest will crop it (fill, fit, stretch, centre, tile as RL-58 defines), a taskbar, a Start button, one window frame and the desktop icons, in the colours of the chosen scheme (a table of the ten Remaster schemes generated from the fork's visual style). `remix preview [--out DIR]` writes it at 1× and 2×, with the default wallpaper and the desktop shortcuts' icons, to `out-preview/` | Labelled "Preview, not a screenshot": it does not draw the visual style's bitmaps. Showing the real style bitmaps would mean reading them out of `afterglow.msstyles`, a later step (RMX-18) |
| Wallpaper | the BMP the build will write: `remix add wallpaper` converts the picture with the same Rust code (1024 × 768, placed as `wallpapers.fit` says, bars in the scheme's desktop colour), and `remix preview` shows each stored BMP as `wallpaper-<name>.png`, so the preview is the real bytes | exact |
| Shortcut icons | the `.ico` frames at 32 and 16 px, written as `icon-<name>-32.png` and `icon-<name>-16.png` | exact pixels; not ReactOS's drawing of them |
| File tree diff | from the base kit's `disc-tree.json` and payload manifest and the planned remix payload: added, changed, removed, with sizes and the total disc size | exact for the cabinet's file list; the ISO's byte size is an estimate until written |
| Real screenshots | after `remix verify`: the QEMU frames of the installed desktop after the first-logon restart, the boot menu and the live desktop (as `iso-verify/screenshots`) | real, QEMU only; not VirtualBox, real hardware or UEFI (as the iso-verify README says) |

## Safety

- **Owned folders.** `remix` writes only inside a remix folder that holds `.remix/owned`, or an empty folder it then marks. It refuses, with `folder.unsafe` and the reason: the home folder itself, `/`, the repository the binary runs from, the work folder or any folder holding it, a folder holding the base ISO, a non-empty folder with no `.remix/owned` (`init` says `folder.not-empty` for that one), and symlinks or hard links into any of those. `remix-model::safe` ports `safepaths.validate_output`'s rules from the retired `rl` and canonicalizes before comparing, so a relative path, `..` or a symlink cannot hide where a folder really is. `out/` is built in `.out.rmx-stage-<random>` and promoted by rename (`out/` to `.out.rmx-previous`, the stage to `out/`, then the previous one removed); opening the folder restores `.out.rmx-previous` when `out/` is missing and removes stale stages older than a day (`remix-model::stage`; only the build driver promotes).
- **Disk preflight.** `remix check` and every build stop with less than 18 GB free on the work folder's file system or the remix folder's, naming both (the house floor for builders; the delta itself needs about 5 GB by estimate: base ISO, extracted tree, cabinet, two ISOs, a sparse 4 GiB test disk).
- **Memory.** The build runs under a cap: on Linux `systemd-run --user --scope -p MemoryMax=3G` when available, else `RLIMIT_AS` on the Python process only (QEMU's own guest is 768 MB, `install.memory_mb`). New tests run under `ulimit -v` and `timeout` (the house rule after 2026-12-01). The app's own budget is 200 MB resident.
- **No network surprises.** The app never connects at start, has no telemetry and no update check. The first build that needs the base ISO and kit (about 455 MB plus the kit), the Afterglow tar or a savers tar shows dialog D2 with each URL and size, and downloads only after consent; `--offline` uses only the work folder. Every download is checked against its pinned SHA-256 before use (as `rl fetch` does); an archive with unsafe paths is refused.
- **The guest.** No network inside the guest (SPEC). The test install CD carries answers and never leaves the work folder.
- **One run at a time.** `.remix/build.lock`, held with a file lock for the life of a build and holding its process id, and the engine's locks on shared caches; a second build of the same folder is refused with `build.locked` and the PID of the first.
- **Edits are transactions.** Every edit writes its files and `remix.toml` to temporary names, renames them into place only when the whole edit succeeded and appends one entry to `.remix/journal.toml`; a refused edit changes nothing. `RemixFolder::snapshot` and `restore` give the app its undo (files over 8 MiB are remembered by SHA-256 only).
