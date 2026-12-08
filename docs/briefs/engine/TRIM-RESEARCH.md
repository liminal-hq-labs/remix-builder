# Trim on the disc: research for WP-RMX-14

What the planner found on 2026-12-06 while writing [WP-RMX-14.md](WP-RMX-14.md): how the fork's Setup decides what to install, what installs the shortcuts, registry values and associations of each program worth trimming, what the older remixer (`rl trim`) did, and how much each removal is worth on each of the three outputs. Every number here was measured on this machine unless it says it was taken from an earlier record. Paths in `/mnt/games/afterglow-for-reactos` are the fork's source at commit `19688d0fe70` (the base disc's commit); nothing there was changed.

## The base

- Disc: `/mnt/games/scratch/remix-builder/base/afterglow-19688d0.iso`, 434,110,464 bytes, SHA-256 `9a914c74bd012ea1…`. Kit: `/mnt/games/scratch/remix-builder/kits/afterglow-19688d0-kit.tar`. Extraction: `/mnt/games/scratch/remix-builder/work/extract/9a914c74…/`.
- The extracted tree is 444 MB: `i386/` 137 MB (of which `reactos.cab` 111,983,929 bytes), the live environment `reactos/` 304 MB (wallpapers 46 MB, fonts 17 MB, all loose and uncompressed), `Profiles/`, `LICENSES/`, `loader/` about 1 MB each.
- `reactos.cab` holds 1,131 files, 322.9 MB raw. `i386/reactos.inf` has `[Directories]` (ids 1 to 84; 83 and 84 are Porchlight's absolute folders) and a `[SourceFiles]` list in the same order as the cabinet (1,224 lines in all).
- Kit features (`kit.json`): `afterfetch`, `optional-droid`, `optional-gecko`, `optional-winevdm`, `porchlight`, `savers`, `themes-10`, `typography`, `ui-font`. There is no `trim-on-disc`; the Rust side keeps it in `UNSUPPORTED_NEEDS` (`crates/remix-model/src/patterns.rs:23`), which is why `init` refuses `minimal`.

## How Setup decides what to install

- **The copy list is the INF, not the cabinet.** `PrepareFileCopy` (`base/setup/lib/install.c:689`) reads every `Cabinet =` line of `txtsetup.sif` `[Cabinets]`; without `USE_CABINET_INF` (commented out at line 685) it opens the sibling `NAME.inf` and calls `PrepareCopyInfFile` (line 508), which queues each line of `[SourceFiles]` through `AddSectionToCopyQueueCab` (lines 285 to 385). The cabinet is opened by name only when a queued file is copied. **A cabinet entry with no `[SourceFiles]` line is never queued and never installed.** Taking a line out of `i386/reactos.inf` is therefore enough to leave a file off the installed system, with `reactos.cab` unchanged.
- **`[Directories]` folders are made even when empty.** After queuing, `PrepareCopyInfFile` creates every `[Directories]` folder (from line 617). A trim that takes every file out of a folder should also drop that folder's `[Directories]` line, or the installed system keeps an empty `Resources\Themes\Lautus`. Ids are resolved inside each INF, so `remix.inf` (which carries its own copy of the ids it uses) is not affected.
- **Absolute folders now work.** The fork's SHELL-120 change (`install.c`, the comment above `BuildFullDirectoryPath` in `AddSectionToCopyQueueCab`) makes a `[Directories]` value starting with `\` a path from the root of the installation partition. `rl` found that stock 0.4.16 did not (its `docs/iso.md:98`), which no longer applies.
- **Boot-critical files are elsewhere.** The 68 drivers in `i386/system32` are copied by `txtsetup.sif` `[SourceDisksFiles]`, not by the cabinet. `btrfs.sys` is one of them (`rl`'s `base` profile removed it from the installed disk; here it is not a `[SourceFiles]` entry). A disc-stage trim should refuse any path that is not a `[SourceFiles]` entry.
- **The engine's guards allow the edit.** Every disc file is guarded by `disc-tree.json` (`delta/build.py:140`, `_guard`), and an edit reads its file through `edits.read_guarded` (`delta/edits.py:27`), which checks the kit's SHA-256. `i386/reactos.inf` and `i386/registry.inf` are ordinary guarded files; the read-back (`isowrite.py`) hashes every file against the plan, so an edited INF is checked like any other. `reactos.cab` stays byte-identical, so the invariant "`reactos.cab` is never changed" (README, "How a fork-base remix is built") holds.
- **The kit's own check pairs the cabinet with the INF.** `cab.tree_document` and `inventory.cab_tree` (`inventory.py:73` to `99`) refuse a cabinet and an INF that list different files. That runs only when a kit is made from a base disc, never on a remix's tree, so a trimmed `reactos.inf` does not trip it. A remix disc is never used as a base.

## What else installs things for each program

| Mechanism | File and lines | What it does | How a disc-stage trim leaves it clean |
|---|---|---|---|
| Start menu, desktop and Quick Launch shortcuts | `inf/shortcuts.inf` (UTF-16LE, in `reactos.cab`, dir 6), `inf/rosapps_shortcuts.inf`, `inf/afterglow_shortcuts.inf`; read by syssetup's `InstallStartMenuItems` (`dll/win32/syssetup/install.c:314` to `380`) | `CreateShortcut` (`install.c:119` to `183`) makes a link for every line without checking that the target exists. A removed program keeps its shortcut | Take the INF's line out of `reactos.inf` and put a filtered copy (same name, same dir id) in `remix.cab`; drop the program's lines, and a `[ShortcutFolders]` line whose section is left empty. `afterglow_shortcuts.inf` holds only Porchlight, so with Porchlight gone it is simply not installed (syssetup opens it optionally) |
| Registry values, file associations, protocol handlers, App Paths, services | `i386/registry.inf` (1.9 MB, UTF-16LE, 17,094 lines once decoded), applied in text mode from `txtsetup.sif` `[HiveInfs.Install]` | Examples: `rtffile\shell\open\command` → `wordpad.exe` (lines 73 to 77), `*\OpenWithList\mspaint.exe` (14), `htmlfile`, `http`, `https`, `ftp`, `gopher` → `iexplore.exe` (264, 276, 5757 to 5789), `Applications\mspaint.exe` and its `SupportedTypes` (5658 to 5745), App Paths for `pbrush`, `wordpad`, `write` (5861 to 5867), `HKCU …\MSHTML GeckoCabDir` (3353), `FontAssoc … DroidSansFallback.ttf` (15593, 15594), services `Ext2fs` (16855 to 16864) and `nfs41_driver` with its `NetworkProvider\Order` (14287, 16874 to 16881), Porchlight's `Run` value (16805) | Edit `i386/registry.inf` in place through the guard (it is a loose disc file, not in the cabinet), removing exactly the lines each group lists |
| DLL registration and first-boot copies | `inf/syssetup.inf` (in `reactos.cab`): `[OleControlDlls]` (lines 60 to 141, includes `shellbtrfs.dll`, `mshtml.dll`, `zipfldr.dll`), `[LogonScreenSaverReg]` (`AGLOGON.SCR`), `[Finalize]`, `[IECopy]` and `[IEReg]` (copy `iexplore.exe` from the Windows folder to `Program Files\Internet Explorer` at the first boot) | A DLL that is listed but missing makes registration fail, and syssetup shows an error box (`wizard.c`, `ShowStepError`, about line 3280), which would also stall an unattended install | Filtered copy in `remix.cab`, as for `shortcuts.inf`; or, simpler, keep every registered DLL out of the removable groups |
| Optional components (Gecko, WineVDM) | `dll/win32/syssetup/addons.c` | In the second stage, for each of `%SystemRoot%\wine_gecko-2.40-x86.msi` (`msiexec /i … /qn`) and `%SystemRoot%\winevdm_setup.exe` (`/VERYSILENT`), install it and delete the installer. **If the file is missing it falls back to the internet** (`addons.c:86`, `goto rapps_install`): unattended, consent is `RappsDownload` (line 148; zero-initialised, `wizard.c:4177`, so no on the test install CD and the `v86` install); **attended, it asks "Optional components are available to improve application compatibility. Would you like to download and install them?"** (`lang/en-US.rc:295`) and on yes runs `rapps.exe /install /S gecko` | Cannot be made clean from the disc alone on a disc people install by hand. On the test install CD and the `v86` image it is silent and clean. See "The fork change" |
| What Gecko leaves | `wine_gecko-2.40-x86.msi` (dir 1) | The msi installs `system32\gecko` (55 MiB) and Windows Installer caches a copy as `Installer\<id>.msi` (26.7 MiB, the "installer `.msi`" of `docs/quill.md:248`, the same 27,959,808 bytes) plus its own uninstall and product records | All of it comes from one `[SourceFiles]` line; leave that line out and none of it exists |
| What WineVDM leaves | `winevdm_setup.exe` (dir 1) | Inno Setup installs `Program Files\otvdm` (28 MiB), a `WineVDM` Start menu folder and an uninstall record | One `[SourceFiles]` line, likewise |
| Without Gecko | `dll/win32/mshtml/nsembed.c:760` to `768` | On ReactOS a missing Gecko is not offered for download; HTML rendering is disabled with a log line | The Internet Browser and any HTML help open a blank window, as `rl` recorded (`docs/trim.md`, `base` profile). No dialog, no network |

## Dependencies between components

- **Internet Explorer stub.** `iexplore.exe` (100,937 bytes, dir 1) is run by the Programs and Quick Launch shortcuts, every web protocol and `htmlfile`/`htafile` handler, `StartMenuInternet`, and copied by `syssetup.inf` `[IECopy]`. Keep it always (as `rl` did); removing it would need a dozen registry edits and a syssetup change for 0.1 MB.
- **Gecko and the Internet Browser desktop item.** Without Gecko the item still opens `iexplore.exe`, which shows a blank page. `rl` accepted this; it is an owner call whether to also hide the item and the browser shortcuts.
- **WineVDM and the Windows 3.x shortcut.** `quill-tryme` has a shortcut to `C:\Program Files\otvdm\otvdmw.exe`. Any `[[shortcuts]]`, `[[startup]]` or `[[files]]` path under a trimmed program's folder must refuse the trim.
- **Sound.** `mplay32.exe`, `sndrec32.exe` and `sndvol32.exe` and their Entertainment shortcuts stay (as `rl`'s RL-72.2); the AC'97 drivers stay. No group removes them.
- **Wallpapers and themes.** Each of the ten `.theme` files names its plain wallpaper (`Wallpaper=%SystemRoot%\Web\Wallpaper\Aurora.bmp`, …), and `registry.inf` sets the default user's `Wallpaper` to `Dusk.bmp`. Nothing names the ten `… Stepped.bmp` files, so they are free to remove. Removing another scheme's plain wallpaper needs its `.theme` gone too, and Porchlight (a prebuilt binary, `base/applications/afterglow/porchlight/AGPORCH.EXE`) may apply those themes; that was not confirmed.
- **The logon saver.** `syssetup.inf` `[LogonScreenSaverReg]` names `AGLOGON.SCR`; keep it.
- **Porchlight.** `AGPORCH.EXE` and its images (dirs 83, 84), `afterglow_shortcuts.inf`, and the `HKCU …\Run AfterglowPorchlight` line (`registry.inf:16805`). Removing all four is what `welcome.tour = "off"` has waited for (RMX-59).
- **Droid Sans Fallback.** The font and `NOTICE_for_Droid_Font.txt` (the notice travels with the font and can go with it) and the two `FontAssoc` lines. Without it there is no CJK fallback.
- **Character Map.** `getuname.dll` (14.3 MB raw, 0.8 MB compressed) is used only by `charmap.exe` (`base/applications/charmap/CMakeLists.txt`).

## What the older remixer did

`/home/scott/source/liminal-hq-labs/reactos-liminal` at `52b7653`, read-only.

- `rl trim` removed files from a copy of the **installed disk** (`reactos_liminal/trim.py`, `docs/trim.md`): `profiles/<name>.txt` with `f PATH` and `d PATH` lines under the FAT32 root, `none` and `base` (the compact trim), plus `[trim] extra` lists resolved from the recipe's folder. A missing path was logged and skipped.
- **Protection** (`trim.py:20` to `24`, `163` to `194`): never a file a patcher wrote, never a licence file (`LICENSES`, `NOTICE.txt`, `CHANGES.txt`, `Program Files/otvdm/LICENSE`); a list that reached one was an error, checked before anything was removed. Gecko's own licence went with Gecko.
- **Shortcuts** were cleaned after the fact from `profiles/shortcuts/stock.txt` (`PATH => TARGET`, 37 lines), across four profiles, removing a Start menu folder left empty; `rl audit` found any link the list did not know.
- **Disc stage**: `rl iso` refused a trimmed image (RL-85.2) because the disc would install what the image removed. The planned "compact disc" was "a trim set taken out of `reactos.inf`" (WP-ISO-8), never built. `rl` already had a guarded `remove_source_files` for named `[SourceFiles]` entries (`reactos_liminal/isotree.py:267` to `287`, `name=id` for a name listed under several folders), used to drop the stock wallpapers, so the mechanism has been exercised on a real install.
- **What `base` kept and why**: the network card drivers and stack; `iexplore.exe` (the Internet Browser item and the protocol handlers run it; a missing one did nothing and said nothing); `rapps.exe` (the Applications Manager shortcuts); WineVDM (Windows 3.x programs); `mplay32.exe` and `sndrec32.exe` (sound, RL-72.2).
- **`base` against the fork disc today**: of `base`'s 126 entries, 96 exist in the fork's cabinet (47.7 MB raw); 30 do not: `Installer` and `system32/gecko` (made at install time from the msi, so they go with the msi's line), the eight stock screensavers and the thirteen stock wallpapers (the fork has neither; its savers are six `AG*.SCR`), `btrfs.sys` (a text-mode boot file here) and six `Documents and Settings` paths (the profile does not exist until the first logon; the disc-stage equivalent is the filtered `shortcuts.inf`).

## The benchmark: the old compact image

From the coordinator and Quill's `site/try-reactos/README.md` (read-only, `/home/scott/source/experiments/quill16` at `52874c2c`): `afterglow-compact` had 53.8 MB of parts, a 13.2 MB state at `zstd -22`, and 272 MB of files on the disk against 421.6 MB for the full install. Quill's page downloads the state plus only the parts a restore touches: its cover shows "6 of 16 MB" and the README says "a live desktop with Quill open needs about 16 MB" (line 3). Its part-size table (README, "Disk part size", about line 352) measured, from the saved state, a 14.3 MB state plus 2.6 MB of page and emulator plus 8.9 MB of disk in a session with 8 MiB parts (2.9 MB with 1 MiB parts).

Today's `quill-tryme` (WP-RMX-19 part B, `docs/quill.md` "Measured part B", and `~/Documents/Liminal HQ/Remix builder/WP-RMX-19/partB/NOTES.md`): parts 109,804,406 bytes, state 16,099,862 bytes (108.9 MB raw), and **a restore cost 29 requests and 41.1 MB served (18.9 MB of state, 22.2 MB of parts)**. The difference from the old path's 16 MB is therefore mostly the **22.2 MB of parts touched by a restore**, and 2 to 3 MB of state. The untrimmed `DIST` of that run has since been cleared from scratch, so step zero of the brief rebuilds it.

## Sizes

Measured by streaming `reactos.cab` (`cabextract -p`) and compressing each file alone: deflate level 6 stands in for the cabinet's MSZIP and zstd level 19 for the `v86` parts (per file, so slightly pessimistic against 8 MiB chunks). Installed sizes for Gecko and WineVDM, and the parts figures marked *, are WP-RMX-19 part B's measured groups (`docs/quill.md:246` to `253`). The script is in the planner's scratch and is not kept; the brief asks the builder to record the same numbers from the real build.

**Untouched**: disc 434.1 MB; `reactos.cab` 112.0 MB (322.9 MB raw, 108.8 MB at per-file deflate); installed system about 424 MiB of files; `v86` parts 109.8 MB; state 16.1 MB; first visit 41.1 MB served.

| Group | Entries | Raw in cab | In cab (deflate) | Installed | `v86` parts | Notes |
|---|---:|---:|---:|---:|---:|---|
| `gecko` (`wine_gecko-2.40-x86.msi`) | 1 | 27.96 MB | 27.85 MB | about 85.6 MB (msi cache 28.0 + `system32\gecko` 57.7) | **about 49.9 MB*** (27.8 + 22.1) | the largest single item; attended Setup then asks to download it (see the fork change) |
| `winevdm` (`winevdm_setup.exe`) | 1 | 3.30 MB | 3.23 MB | about 29 MB | about 3.8 MB* | Quill's Windows 3.x shortcut needs it |
| `wallpapers-stepped` (ten `… Stepped.bmp`) | 10 | 23.59 MB | 0.42 MB | 23.6 MB | 0.36 MB | nothing references them; on the live disc they are 23.6 MB of loose BMPs |
| other schemes' plain wallpapers (nine, not Dusk) | 9 | 21.23 MB | 6.38 MB | 21.2 MB | 5.5 MB | named by their `.theme` files; not a group in the first package |
| `directx-helpers` (`d3dx9_24` to `_43`) | 20 | 16.81 MB | 5.90 MB | 16.8 MB | 5.1 MB | nothing registers them |
| `fonts-extra` (`rl`'s list, 25 present) | 25 | 6.96 MB | 3.49 MB | 7.0 MB | 2.8 MB | no registry lines name them |
| `droid` (font and notice) | 2 | 3.09 MB | 1.44 MB | 3.1 MB | 1.2 MB | two `FontAssoc` lines |
| `games` (`sol`, `spider`, `winmine`, `cards.dll`) | 4 | 3.33 MB | 1.13 MB | 3.3 MB | 1.05 MB | three Games shortcuts and the folder |
| `styles-other` (Lautus, Lunar, Mizu, Modern) | 4 | 6.02 MB | 0.38 MB | 6.0 MB | 0.19 MB | four `[Directories]` ids left empty |
| `charmap` (`charmap.exe`, `getuname.dll`) | 2 | 14.48 MB | 1.23 MB | 14.5 MB | 0.83 MB | one System Tools shortcut |
| `accessories` (Paint, WordPad, Write, Calculator, Magnify, OSK, Remote Desktop, ReactX Diagnostic, SnapShot, `rapps.com`, `mmc`, `progman`) | 12 | 3.84 MB | 0.95 MB | 3.8 MB | 0.82 MB | many registry lines (associations, App Paths, Open With) |
| `net-tools` (`ftp`, `telnet`, `telnetd`, `tftpd`, `roshttpd`, `ncftp`, `netreg`) | 7 | 3.67 MB | 1.05 MB | 3.7 MB | 0.90 MB | |
| `fs-extra` (`ext2fs.sys`, `nfs41_driver.sys`, `nfs41_np.dll`, `nfsd.exe`, `ubtrfs.dll`, `shellbtrfs.dll`) | 6 | 4.01 MB | 1.36 MB | 4.0 MB | 1.16 MB | services, IFS and network-provider lines; `shellbtrfs.dll` is in `[OleControlDlls]` |
| `porchlight` | 15 | 1.74 MB | 0.13 MB | 1.7 MB | 0.12 MB | driven by `welcome.tour = "off"` |

**The compact set** (`gecko`, `droid`, `games`, `directx-helpers`, `fonts-extra`, `wallpapers-stepped`, `styles-other`), by target:

| Target | Untouched | Compact, `reactos.inf` only (WP-RMX-14) | If `reactos.cab` were rebuilt too (not planned) |
|---|---|---|---|
| `iso`, the published disc | 434.1 MB | about 434 MB (the INFs shrink by kilobytes and `remix.cab` grows by the filtered `shortcuts.inf`, under 0.1 MB compressed); Gecko and WineVDM are kept on this target until the fork change, so the installed gain is about 60 MB | about 421 MB without Gecko, about 394 MB with it; the live tree would add up to 24 MB more by dropping the loose stepped wallpapers |
| `iso`, the installed system | about 424 MiB | about 367 MiB without Gecko, about 285 MiB with it (the old compact disk was 272 MB, about 259 MiB) | the same |
| Test install CD | the disc plus answers | inherits the published tree's trim; the unattended install never asks about the addons, so Gecko can go here | — |
| `v86` parts | 109.8 MB | **about 49 MB** (Gecko 49.9, fonts 2.8, DirectX 5.1, Droid 1.2, games 1.05, the rest 0.6) | the same |
| `v86` state | 16.1 MB | estimate 14.5 to 16 MB; see below | — |
| First visit | 41.1 MB | estimate 18 to 25 MB; must be measured (step zero) | — |

## How trimming changes the state and the touched parts

- **The state** is the guest's 256 MB of memory at the saved moment, compressed. A trimmed file changes it only if the running system had it in memory. Gecko, the msi, WineVDM, games, DirectX helpers and wallpapers are not loaded by a cold boot to the desktop, so they change the state by nothing measurable. Fonts are: win32k loads every font in `Fonts` at start, so the extra fonts and Droid (10 MB raw) may cost 0.5 to 2.5 MB of compressed state. The rest of the 2.9 MB difference from QAGRR's 13.2 MB is likely Quill's real programs, the host link, the sound card and the newer base, which trim does not touch. Estimate: 14.5 to 16 MB.
- **The touched parts** are whole 8 MiB chunks of the disk, compressed, fetched when the restored guest reads any sector in them. They depend on where the hot files sit, not only on how many files there are. Two effects of trim help: a chunk that holds a hot file and part of the incompressible 26.7 MiB msi cache or of Gecko costs up to 8 MB to fetch and only a few hundred kilobytes without it (the normal form zeroes freed clusters); and files installed after the removed ones land at lower clusters, closer together. Whether the 22.2 MB came from such chunks is not known: step zero maps the touched chunks to their files with the engine's FAT walker to find out. If the touched parts stay above about 6 MB after trim, the lever is the part size (`[image] chunk`; Quill measured 8.9 MB of session disk at 8 MiB against 2.9 MB at 1 MiB), not more trim.

## Licences and the inventory

- **Coverage is unchanged.** `LIC-UNKNOWN` (`docs/licences.md:111`) checks every file of `disc-tree.json` and `cab-tree.json`. With `reactos.cab` unchanged, the trimmed files are still on the disc, still covered by their components.
- **The disc still carries what the install leaves off.** The MPL and LGPL of Gecko, WineVDM's GPL-2.0 and the Droid font's Apache-2.0 notice still apply to the disc as distributed, because `reactos.cab` holds the bytes. So the disc's notices, `SOURCE.txt` and the source pointers keep those components. What the remix can say is that they are not installed; the inventory can mark a component whose every installed path is trimmed (`"installed": false`) and the notices can say "on the disc, not installed by this remix". The `v86` parts do not carry them at all, so for the image they are over-declared, which is safe.
- **Licence texts.** `COPYING*`, `CREDITS`, `THIRD-PARTY.txt`, `LICENSE-APACHE`, `LICENSE-MIT`, `OFL.txt` (dir 1, and `LICENSES/` on the disc root), `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` and `readme.txt` are shared and must never be trimmed. `NOTICE_for_Droid_Font.txt` belongs to Droid alone and goes with it.
- **The filtered INFs** that `remix.cab` carries (`shortcuts.inf`, `syssetup.inf`) are ReactOS files changed by the remix: they belong to the `reactos` component (GPL), not to "Your files", and `REMIX-CHANGES.txt` must list them as modified files.
- **The equivalent of `rl`'s protections** here: the licence texts above; the files the delta itself writes or reads (the theme files, the chosen scheme's wallpaper, `wallpapers.default`, `remix.cab`'s members); the targets of the remix's `[[shortcuts]]`, `[[startup]]` and `[[files]]`; and the lock, which pins what was removed so a changed profile shows as drift.

## Verification that would prove it

- The **test install CD** of a trimmed remix installs unattended with no dialog (a registration error or the addon question would stall it, and the boot's timeout catches it), reaches the first logon and its nonce, and the installed disk has none of the removed files, none of the removed registry values, no `.lnk` whose target is missing, and no empty Start menu folder.
- The **`v86` image** of the trimmed `quill-tryme`: parts under 80 MB, a cold boot to the desktop at 256 MB, Quill's harness state and `check-clean.ts` passing, and the first-visit transfer measured before and after.
- **The published disc installed by hand** is the one path no automated check covers: on it Setup asks about the optional components when their installers are missing. The brief keeps Gecko and WineVDM on that target until the fork change lands.

## The fork change (text for the owner; nothing was changed)

In `dll/win32/syssetup/addons.c`, `InstallAddon`, before `goto rapps_install` when the local installer is missing (line 86), read a machine value and skip the add-on quietly when it says so:

> Afterglow for ReactOS: a remix that leaves an optional component off the disc sets `HKLM\SOFTWARE\Liminal HQ\Afterglow Setup` `OfferAddons` (REG_DWORD) to 0 through a hive INF; when it is 0 and the local installer is missing, the add-on is skipped without asking and without an error, exactly as an unattended install with `RappsDownload = no` does. Absent or 1 keeps today's behaviour.

The value is written in text mode by `remixreg.inf` (`[HiveInfs.Install]`, FORK-DISC.md hook 2), well before syssetup's second stage reads it. The fork should record it the way it records Porchlight's `Autostart`, so the kit can detect it: a line in `assets/afterglow/apps.toml` or `docs/disc/README-AFTERGLOW.txt`, or the UTF-16 string `OfferAddons` in `syssetup.dll`, which the probe can find in the cabinet listing's bytes. The kit then reports the feature `addons-switch`, and the engine allows the `gecko` and `winevdm` groups on the `iso` target. A smaller alternative with the same effect: treat a missing local installer as "not wanted" and skip it unless `RappsDownload = yes`; that changes behaviour for every disc, so the value is preferred.

A second, optional change would make shortcuts self-cleaning: `CreateShortcutsFromSection` (`install.c:185`) could skip a line whose expanded command is not a file. The engine does not depend on it; the filtered `shortcuts.inf` does the same on today's disc.
