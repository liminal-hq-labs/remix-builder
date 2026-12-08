# Trim on the disc

A remix can say what to leave off the installed system, and the engine leaves it off at the disc stage: the programs, and every shortcut, Start menu entry, registry value, association and registration that points at them, are never installed, so each output (the published disc, the test install CD and the `v86` image) starts clean. Written for WP-RMX-14a; the Rust side and the app's screen are WP-RMX-14b. The research behind it is [briefs/engine/TRIM-RESEARCH.md](briefs/engine/TRIM-RESEARCH.md), the numbers measured with it are [briefs/engine/WP-RMX-14A-MEASURED.md](briefs/engine/WP-RMX-14A-MEASURED.md).

## How it works

Setup installs what `i386/reactos.inf` `[SourceFiles]` lists, not what `reactos.cab` holds, so a line taken out of that INF leaves its file off the installed system while the cabinet stays byte for byte as shipped. Everything else follows from that:

1. **Leave the line out, not the bytes.** The groups' `[SourceFiles]` lines leave `i386/reactos.inf`. A `[Directories]` line whose last file is gone leaves too, so Setup does not make an empty folder; a folder that was empty in the base is never dropped.
2. **Clean what points at it, at the source.** The registry values of the groups leave `i386/registry.inf` (a loose file on the disc, edited through the guard). The INFs that live inside `reactos.cab` (`shortcuts.inf`, `rosapps_shortcuts.inf`, `syssetup.inf`) are read from the cabinet, checked against the kit's SHA-256, filtered, and put in `remix.cab` under the same name and directory id; their original lines leave `reactos.inf`, so Setup queues only the filtered copy. A Start menu folder line is named in every INF that makes the folder (`rosapps_shortcuts.inf` repeats `shortcuts.inf`'s `[ShortcutFolders]` lines for sections it does not define, and Setup makes a folder for each).
3. **Audit.** After filtering, no line of the filtered `registry.inf`, the three shortcut INFs and `syssetup.inf` as they will be installed, the ten `.theme` files, the remix's own `remixreg.inf` and `remix.theme` may name a removed file (by name with its extension, bounded by a character that cannot be in a file name, a comma, an equals sign or a space: `georgia.ttf`, not `Georgia`) or a folder a group leaves empty, and no `[ShortcutFolders]` line in any shortcut INF may make a folder for a section that holds no shortcut. A miss is `trim.dangling` and nothing is written.
4. **The outputs inherit it.** The test install CD is the published tree plus answers, and the `v86` image is installed from it, so both carry the same trim. The live environment (`reactos/` on the disc) is left as it is.

The files are still on the disc, in `reactos.cab`. The published disc keeps its size (434.1 MB), the gain is in the installed system and the `v86` image, and the licence package keeps every component the disc carries ([licences.md](licences.md), "A trimmed remix").

## The keys

```toml
[trim]
profile = "compact"        # "full" (default: nothing removed) or a profile from the data
remove = ["charmap"]       # groups left off on top of the profile
keep = ["droid"]           # groups the profile removes that this remix keeps
files = []                 # expert: installed paths, "C:\\ReactOS\\system32\\telnet.exe"
```

Order: the profile's groups, minus `keep`, plus `remove`, plus the internal groups other keys imply (`welcome.tour = "off"` adds `porchlight`), then `files`; sorted and de-duplicated. `keep` of a group the profile does not remove is `key.invalid`. A group whose kit feature is missing is refused in `remove` (`key.unsupported`) and skipped, silently, in a profile. `files` takes only paths Setup installs from `reactos.inf` (`trim.unknown` otherwise, including the boot-time drivers `txtsetup.sif` copies, such as `btrfs.sys`), refuses the protected files (`trim.protected`), runs the same audit, and each path raises `WARN-TRIM-PATH`: a removal outside the named groups is not tested, so boot it. The `rl` key `trim.extra` is `key.unsupported` ("use trim.files").

## The groups

`engine/src/remix_engine/data/trim/afterglow-fork.toml` is the data, stamped with the disc it was measured on (`measured_on`) and hashed into the lock. `remix-engine schema --json` carries the user groups under a top-level `trim` object for the app. The `compact` profile is the first seven.

| Group | What | Files | Installed | `v86` parts | |
|---|---|---:|---:|---:|---|
| `gecko` | Wine Gecko, the browser engine | 1 | 85.6 MB | 49.9 MB | add-on (see the add-on rule) |
| `winevdm` | WineVDM, Windows 3.x support | 1 | 29.0 MB | 3.8 MB | add-on, not in `compact` |
| `droid` | Droid Sans Fallback and its notice | 2 | 3.1 MB | 1.2 MB | |
| `games` | Solitaire, Spider Solitaire, WineMine | 4 | 3.3 MB | 1.1 MB | |
| `directx-helpers` | `d3dx9_24` to `d3dx9_43` | 20 | 16.8 MB | 5.1 MB | |
| `fonts-extra` | Comic, Franklin Gothic, Georgia, Lucida Console, Palatino, Trebuchet, Verdana, Arial Black, FreeSans | 25 | 7.0 MB | 2.8 MB | |
| `wallpapers-stepped` | the ten "Stepped" wallpapers | 10 | 23.6 MB | 0.4 MB | |
| `styles-other` | Lautus, Lunar, Mizu, Modern | 4 | 6.0 MB | 0.2 MB | |
| `charmap` | Character Map and its name table | 2 | 14.5 MB | 0.8 MB | not in `compact` |
| `accessories` | Paint, WordPad, Write, Calculator, Magnify, On-Screen Keyboard, Remote Desktop, ReactX Diagnostic, SnapShot, `mmc`, `progman`, `rapps.com` | 12 | 3.8 MB | 0.8 MB | not in `compact` |
| `net-tools` | ftp, telnet and its service, tftpd, roshttpd, ncftp, netreg | 7 | 3.7 MB | 0.9 MB | not in `compact` |
| `fs-extra` | ext2, NFS and Btrfs shell support | 6 | 4.0 MB | 1.2 MB | not in `compact` |
| `porchlight` | the welcome tour: program, images, Start menu entry, `Run` value | 15 | 1.7 MB | 0.1 MB | internal, from `welcome.tour = "off"` |

Kept always: `iexplore.exe` (the Internet Browser item and the web handlers run it; without Gecko it opens a blank window), `explorer.exe`, `cmd.exe`, `notepad.exe`, `rapps.exe`, `regedit.exe`, the logon saver, the interface and Tahoma fonts, the network card drivers, the sound programs, and the licence texts. `btrfs.sys` cannot be removed (Setup copies it from `txtsetup.sif`), and `shellbtrfs.dll` goes with `fs-extra` only because the group also takes its line out of `syssetup.inf`'s `[OleControlDlls]`.

## The add-on rule

Gecko and WineVDM are installed by Setup's second stage from `wine_gecko-2.40-x86.msi` and `winevdm_setup.exe`. When the installer is missing it falls back to the internet: an unattended install never asks (consent is `RappsDownload`, which is off), but a person installing the disc by hand is asked "Optional components are available… Would you like to download and install them?". The fork has a switch for exactly this (its `addons.c`, SETUP-57 and SETUP-58): `HKLM\SOFTWARE\Liminal HQ\Afterglow Setup` `OfferAddons` (`REG_DWORD`). When the value is a DWORD equal to `0` and an add-on's installer is missing, Setup skips that add-on quietly: no question, no `rapps.exe`, no error box, and if both are skipped the "Optional Components" box never appears. Absent, non-zero or not a DWORD is the stock behaviour (the download offer); an installer that is present is installed whatever the value says; an installer that is present but fails keeps the offer, on purpose.

`probe` reports the kit feature `addons-switch` when the fork's `README-AFTERGLOW.txt` documents `OfferAddons`.

- **`iso` target, kit with `addons-switch`:** the add-on groups (`gecko` and `winevdm`, the two groups the data marks `addon`) are removed like any other, including by a profile, and `trim.remove` may name them. The remix writes `OfferAddons` = 0 through `remixreg.inf`.
- **`iso` target, kit without the feature** (or no kit to ask): the rule stays as it was. The add-on groups are kept even when a profile names them, `explain` says why, naming one in `trim.remove` is `key.unsupported`, and nothing is written. The test install CD of an `iso` remix is the same tree, so it keeps them too.
- **`v86` target:** the install is unattended and the image has no installer to run, so the groups apply with or without the feature.
- **When the value is written.** Whenever the kit has `addons-switch` and the trim leaves at least one add-on group off, on every target: the published disc, the test install CD (one `remixreg.inf` serves both) and the `v86` image. Only the `iso` target's published disc can ask a person the question, but the unattended targets never ask, so writing it there changes nothing they do and keeps one rule and one registry for the three outputs. A trim with no add-on group (`droid` alone, say), a remix that trims nothing, and a kit without the feature write nothing. The value sits in `remixreg.inf` as `HKLM,"Software\Liminal HQ\Afterglow Setup","OfferAddons",0x00010001,0x00000000`, labelled `trim.addons` in the payload manifest's `install.registry`, which `remix-verify` and `remix-image` read back from the installed SOFTWARE hive like every other value. The fork's own disc does not set it, and the key needs no default: writing the value creates the key.
- **A remix that keeps one add-on** (WineVDM for a Windows 3.x shortcut, with Gecko left off) still writes the value: the kept installer is installed as before, whatever the value says, and only the missing one is skipped.

`quill-tryme` is a `v86` remix with `profile = "compact"`. WineVDM stays on its disc: `compact` does not name it, and the Windows 3.x shortcut points at `C:\Program Files\otvdm\otvdmw.exe`, so any recipe that removes `winevdm` while that shortcut exists is `trim.needed`. With the switch in the kit it also gets `OfferAddons` = 0, because `compact` removes Gecko; WineVDM's installer is still on its disc, so it is installed as before.

## Refusals

All are raised before anything is written.

| Code | When |
|---|---|
| `trim.unknown` | a `trim.files` path, or a line of a group, is not in the base exactly once |
| `trim.protected` | a removal reaches a licence text (`COPYING*`, `CREDITS`, `THIRD-PARTY.txt`, `LICENSE-*`, `OFL.txt`, `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt`, `readme.txt`) or a name in the data's `protected` list |
| `trim.needed` | the remix uses what a removal takes: a `[[shortcuts]]` target or icon, a `[[startup]]` program, a `[[files]]` folder only a removed group makes, `wallpapers.default`, the `.theme` or wallpaper of `appearance.scheme`, or Porchlight while `welcome.tour` is not `off` |
| `trim.dangling` | the audit above found a remaining line that names a removed file or makes an empty folder |

A remix that supplies its own file at the place of a removed one (a `[[files]]` entry for `C:\ReactOS\system32\sol.exe`, say) is allowed once the group is off; before, it is the usual "reactos.cab already installs" refusal.

## What it records

- **Lock.** `trim` block (the data file's SHA-256, the groups, the files left off with their hashes) only when something is removed. A change to the data shows as `lock.drift`. The recipe hash leaves the `trim.*` keys out while they are at their defaults, so a remix that trims nothing keeps its lock, its nonce and its disc bytes.
- **Payload.** `install.trim` (see INTERFACES.md): the files left off, the folders the install must not make, the replaced INFs, the shortcut lines and registry values taken out.
- **Inventory and notices.** `installed: false` on a component whose installed paths are all left off; `REMIX-CHANGES.txt` lists the groups and the ReactOS files changed; `SOURCE.txt` and `CREDITS.txt` say "On the disc, not installed by this remix."
- **Checks on the installed disk.** `remix-verify` and `remix-image` read the installed FAT32 disk and require: none of the `removed` files and nothing under an `absent` folder, none of the `registry_removed` values in the installed hives, every shortcut under `Desktop`, `Start Menu` and Quick Launch resolving to a file on the disk, and no empty Start menu folder (`Startup` and `Administrative Tools` are empty by design). The first failure is `logon.failed`.

## Measured

On `afterglow-19688d0.iso`, the `quill-tryme` remix on the `v86` target, with Quill's harness from a clone at `52874c2c` (three runs, identical): see [quill.md](quill.md), "Measured, trim", for the table. The short version:

| | Untrimmed | `compact` |
|---|---:|---:|
| Parts | 109,537,395 | 53,134,325 |
| State | 16,134,617 | 14,928,897 |
| First visit, to a live desktop | 18,903,619 | 17,697,898 |
| Session total (File > Open, Start menu, Run) | 41,093,015 | 31,062,089 |
| Parts fetched in that session | 22,189,396 (12 parts) | 13,364,191 (11 parts) |

The trim stage itself (three cabinet reads, the filters, the audit) takes about 2.5 s for `compact` or for every group, and a remix that trims nothing does not enter it. The old compact remix's first visit was about 16 MB, which is used as a comparison; this one is 17.7 MB, of which 14.9 MB is the state, which a trim moves only through fonts the running guest had loaded. The parts a session touches fell by 8.8 MB, mostly because the 7.5 MB chunk that held the Gecko installer's cache no longer exists. What would move the first visit further is outside the trim: a smaller state (a lighter cold boot, a leaner Quill build) or a smaller page and emulator (2.8 MB).

## Verified on a boot

Under QEMU with KVM (never VirtualBox), on `afterglow-19688d0.iso`, each by an unattended install that reaches the first logon with its nonce and then has the installed FAT32 disk read:

- **`minimal` on the `iso` target** (`compact` without the add-on groups, so Gecko is kept): `remix-verify` passes, `check_trim` is clean (97 shortcuts all resolve, nothing left off was installed, no empty Start menu folder), the desktop shows, and the Start menu's Programs list has no Games folder. The published disc is 434,110,464 bytes, the base's size.
- **Every group on the `v86` target with `welcome.tour = "off"`** (all thirteen groups, 109 files): the same checks pass, the Start menu's Accessories lists only Accessibility, Entertainment, System Tools, Command Prompt and Notepad, and there is no welcome tour and no WineVDM folder.
- **`quill-tryme`** (`compact` on the `v86` target): the install passes the same checks inside `remix-image`, the cold boot reaches the desktop at 256 MB with Quill open on its demo letter, and Quill's own `check-state.sh` and `check-clean.ts` pass. WineVDM and both Quill shortcuts are in place.
- The same check run against the untrimmed image finds 65 left-off files, two folders and two registry values, so it does not pass by finding nothing.

On `afterglow-2db526c.iso` (fork PR #126, the first disc with the add-on switch), a remix on the `iso` target with `compact` plus `winevdm` removed (eight groups, both add-ons) was installed twice under QEMU with KVM:

- **Unattended, by `remix-verify`:** the install reaches the first logon with its nonce, the installed SOFTWARE hive holds `OfferAddons` = 0 (the one `install.registry` row is read back and matches), no file or folder of the trim is on the disk, and none of the 100 shortcuts checked dangles. This run never asks about add-ons with or without the value, so by itself it does not prove the switch.
- **Attended, by keystrokes:** the published disc was installed by hand (text-mode Setup, then the graphical wizard stepped with Alt+N). At the point where the "Optional Components" box appears, the wizard of the remix went on to "Completing the ReactOS Setup Wizard" and restarted by itself, with no box. A control disc from the same base, with both installers left off through `trim.files` and no value written, shows the box at that point. The installed disk of the attended remix passes the same registry and trim checks as the unattended one.

The evidence and what each frame does not show are in `~/Documents/Liminal HQ/Remix builder/addons-switch/NOTES.md`.

The first trimmed image had an empty "Games" folder in every profile's Start menu, which the install check found and the audit did not: the fix is in item 2 of "How it works".

## Not verified

- A disc installed by hand on real hardware or VirtualBox, and the `Yes` path of the add-on question (an offline guest cannot download).
- Real hardware without the trimmed network or file-system drivers, and VirtualBox (QEMU only).
- Hidden references the audit does not read: the driver INFs and other INFs inside `reactos.cab`, and binaries that load a removed DLL by name. The groups are conservative for that reason, and a real boot is the check.
- `trim.files` removals outside the named groups.
- The page on a public host.
