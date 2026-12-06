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

The default is **re-cab**: the remix writes a new `i386/afterglow.cab` and `afterglow.inf` rather than adding a third cabinet (RMX-4).

1. Extract the published disc (`xorriso -osirrox`, as `isotree.stock_tree` does) and check every file against `disc-tree.json`.
2. Extract `afterglow.cab` (`gcab -x`) and check each file against `afterglow.inf` and the payload manifest.
3. Resolve the remix recipe (it extends `base:afterglow`, which `rl` resolves inside the kit, RMX-31) and compute the remix payload: the base payload, minus what the remix removes, plus what it adds, with `AGSETUP.CMD`, the numbered `.REG` files and the `LNKnn.LNK` links regenerated by `firstboot.build_agsetup` from the remix recipe (the stock `freeldr.ini` pairs `FLS1.INI` and `FLA1.INI` come from the base cabinet, so no golden disk is needed).
4. Write the new cabinet with `isotree.build_cabinet` (pinned `gcab 1.6`, MSZIP, epoch times). `txtsetup.sif` already has its `Cabinet = afterglow.cab` line and `agreg.inf` already runs `AGSETUP.CMD`, so neither changes.
5. Regenerate the live environment's `[AfterglowLive]` section of `reactos/inf/syssetup.inf` from the remix's settings files (`regtoinf.reg_to_addreg`), replace the live wallpaper folder and the All Users desktop links (RL-84.6, RL-84.7). Each edit is guarded by the published file's SHA-256 from `disc-tree.json`, the same way `isotree` guards stock files today.
6. Edit the boot menu names when the remix sets them (`[boot]`, below), guarded the same way.
7. Write `LICENSES/`, `NOTICE.txt` and `CHANGES.txt` (section 7, "Remix changes", added to the base's six), then `check_no_answers`, `write_iso` with the pinned writer and the remix's `[iso] volume`, and read the disc back (RL-85 step 10).
8. Write the remix's payload manifest (`NAME.payload.json`, schema 1, the base's entries plus the remix's, with `source.kind = "remix"`), the licence package and the build receipt.

The same tree plus the unattended answers is the **test install CD** (`--install-cd`, RL-85.6), kept in the work folder and never published, which the test boot uses.

## What a user cannot change

Each of these is a hard refusal, not a setting the app hides.

- **The licence package.** Always written, and the tool's own part always checked (3.3); there is no key to turn it off or to drop a component the disc carries. The user's declarations and sharing choices are theirs and only warn (3.4). `NOTICE.txt`'s unofficial line ("not made, endorsed or supported by the ReactOS Project", `licences.notice_text`) stays word for word.
- **No unattended answers on a published disc.** `check_no_answers` runs on every remix disc and on the read-back. `[install]` keys (computer name, owner, locale, time zone) apply to the test install CD only and are shown as "test boot only".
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
  files/                     the user's files, by destination path (files/Quill/QUILL32.EXE)
  wallpapers/                the user's source images as given (PNG, JPEG or BMP)
  icons/                     shortcut icons (.ico)
  reg/                       the user's own .reg files, and the generated remix-run.reg
  licences/                  licence texts the user's components bring
  .remix/
    owned                    the ownership marker (as rl's .rl-owned, RL-74.1)
    journal.toml             the edits as remix commands, in order (what `remix journal` prints)
    schema.sha256            the rl schema the folder was written against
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

Large and regenerable files (the downloaded base ISO and kit, the extracted tree, the test install CD, the test disk) go in `rl`'s work folder (`$RL_WORK`, default `~/.cache/reactos-liminal`), never in the remix folder.

**The app emits that folder, proved by a test.** The app's edits go through `remix-model` in-process (RMX-8) and append to `.remix/journal.toml`; a CI test drives the app headlessly through a scripted session, replays the journal with the CLI into a fresh folder, and requires the two folders to be byte-identical (excluding `out/`).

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
