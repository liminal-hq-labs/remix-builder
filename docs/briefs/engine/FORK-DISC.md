# The fork disc: facts for the engine

What the Afterglow Remaster disc built from the source fork (`liminal-hq-labs/afterglow-for-reactos`, local clone `/mnt/games/afterglow-for-reactos`, branch `afterglow/0.4.16`) holds, how it boots and installs, how a delta can change it, and which local discs stand in for a release. Established on 2026-12-05 by reading the fork's `SPEC.md`, `AGENTS.md`, `CHANGES-AFTERGLOW.md`, its Setup source and the discs themselves. Every engine brief in this folder builds on these facts; a builder who finds one wrong stops and reports it.

## Which local discs are which

No fork release exists. These are the discs on this machine, classified by what they carry.

| Disc | SHA-256 (first 16) | Kind | Notes |
|---|---|---|---|
| `/mnt/games/scratch/remix-builder/base/afterglow-65534646.iso` (432,013,312 bytes) | `832958e5f0b917b6` | **fork**, commit `65534646eb6c` (2026-12-04 19:36) | **The proxy base.** Copied here because other agents clear `/mnt/games/scratch`; the 338e40b disc vanished during this research. Carries the optional files (Wine Gecko, WineVDM, Droid Sans Fallback) and the six `AG*.SCR` savers; no Porchlight, no Afterfetch. Full SHA-256 `832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde` |
| `/mnt/games/scratch/remix-builder/base/afterglow-00e24ee.iso` (434,110,464 bytes) | `4b67a156a8148569` | **fork**, commit `00e24ee39e5628460f1f109fb3f0577bd3a022ab` (2026-12-08, CI run 48128017504) | **The latest disc a remix starts from (RMX-355).** The CI artefact `bootcd.iso.xz`, kept here because artefacts expire. Full SHA-256 `4b67a156a8148569c13c5966bb10e89b8acab60f5ce40ca0fc586d18d9ad4feb`. Adds, over `2db526c` (SHA-256 `34d37f39…094a`, fork `2db526cf1`, the first disc with the add-on switch), the caption-button, restore-border and frame-over-front drawing fixes (#127 to #129), the warning icon's room (#130) and the Porchlight tour pins (#132, #133). Porchlight, Afterfetch, the add-on switch and the shell's `HideIcons` (#125) are on it |
| `/mnt/games/scratch/afterglow-iso-6553464/afterglow-65534646.iso` | `832958e5f0b917b6` | fork | The original of the proxy; may be deleted at any time |
| `/mnt/games/scratch/afterglow-iso-338e40b/afterglow-338e40b.iso` | — | fork, commit `338e40be327` | Read at 23:24 on 2026-12-05, gone by 23:30. Same Setup hooks as the proxy |
| `/mnt/games/afterglow-build/{base,new}/build/bootcd.iso`, `/mnt/games/ql-work/build/bootcd.iso` (396,361,728 bytes) | — | fork, dev builds of 2026-12-04 | No optional files (only CI fetches them); commits not recorded |
| `/mnt/games/ql-work/iso90/bootcd.iso` (433,061,888 bytes) | — | fork, dev build | Has the optional files; commit not recorded |
| `/mnt/games/liminal-vms/iso/Afterglow-for-ReactOS-v0.1.0-rc.{1,3}-i386.iso` | rc.3 `787ad95aa612242f` | **old pipeline** (`rl`) | Publisher "ReactOS Project", `i386/afterglow.cab`, genisoimage, 2025-08-29 epoch |
| `~/.cache/reactos-liminal/dist/afterglow-remaster.iso` | `83e3f9b885e92633` | **old pipeline** (`rl`) | `i386/afterglow.cab`, mkisofs, 2025-08-29 epoch. The first-demo command in `docs/work-packages.md` names this disc |

How to tell them apart: a fork disc has publisher and preparer `Liminal HQ Labs (unofficial ReactOS remaster)`, `README-AFTERGLOW.txt` and `AFTERGLOW-CHANGES.txt` at the root, `/reactos/system32/AGLOGON.SCR`, and only `Cabinet = reactos.cab` in `i386/txtsetup.sif`. An old-pipeline disc has `i386/afterglow.cab`, `i386/afterglow.inf` and `i386/agreg.inf`.

**No local disc is current.** The fork's `afterglow/0.4.16` now carries Porchlight (`AGPORCH.EXE`, `assets/afterglow/apps.toml`, pin `75bb0765`) and Afterfetch (#119), and neither is on any disc here. A fresh disc of the fork's head needs a RosBE build (`scripts/ci-build.sh configure|build|bootcd` in the image `docker/rosbe/IMAGE` names; a warm ccache sits in `/mnt/games/afterglow-build/ccache`), or the CI artefact `bootcd.iso.xz` of a push build.

## What is on the disc

1,320 files on the proxy (1,323 on 338e40b). Root: `AFTERGLOW-CHANGES.txt`, `README-AFTERGLOW.txt`, `readme.txt`, `autorun.inf`, `icon.ico`, `setup.exe`, `freeldr.ini`, `LICENSES/` (ReactOS's `COPYING*`, `CREDITS`, `THIRD-PARTY.txt`, `LICENSE-APACHE`, `LICENSE-MIT`, `OFL.txt`), `loader/`, `efi/boot/BCD`, `i386/`, `reactos/` and `Profiles/`.

- **`i386/` is the installer's source.** `reactos.cab` (about 111 MB, MSZIP), its sibling list `reactos.inf` (`[Directories]` with ids 1 to 82, `[SourceFiles]` of 1,109 lines, including `wine_gecko-2.40-x86.msi`, `winevdm_setup.exe`, `DroidSansFallback.ttf`), `txtsetup.sif`, `registry.inf` (the hive INFs concatenated, 1.9 MB, UTF-16LE with a BOM), `caroots.inf`, `SETUPREG.HIV`, `reactos.exe`, `unattend.inf`, `vgafonts.cab` and 68 drivers in `i386/system32`.
- **`reactos/` is the live environment**, unpacked: 1,178 files, with its registry as built binary hives in `reactos/system32/config/` (`default`, `software`, `system`, `sam`, `security`), its own `reactos/unattend.inf`, the themes in `reactos/Resources/Themes/Afterglow/` (the style and ten `.theme` files), twenty wallpapers in `reactos/Web/Wallpaper/`, the fonts (`aglui*.ttf`) and the savers.
- **`Profiles/All Users/`** holds the live desktop's and Start menu's `.lnk` files.
- **Ten palettes, not eight:** Dusk, Ember, Aurora, Graphite and Indigo, each dark and light (`dusk.theme`, `dusk-light.theme`, …), each naming a wallpaper of the same name (fork SETUP-30).
- **No stock ReactOS wallpapers** (`ENABLE_WALLPAPERS` is off, fork SHELL-45), so none of the CC-BY-NC wallpapers the plan worried about is on the disc.

## How it boots

- El Torito, one BIOS entry, no emulation, `/loader/isoboot.bin`, load size 4, catalog hidden; an isohybrid MBR from `isombr.bin`, partition type `0x96` (`boot/boot_images.cmake`). No EFI El Torito entry on these builds (`efisys.bin` is built only with `EFI_PLATFORM_ID`).
- Written by ReactOS's own `native-mkisofs` (schilytools 3.02a08) with `-iso-level 4 -publisher P -preparer P -volid Afterglow -volset Afterglow -eltorito-platform x86 -eltorito-boot loader/isoboot.bin -no-emul-boot -boot-load-size 4 -hide boot.catalog -sort bootfiles.sort -duplicates-once -no-cache-inodes -graft-points -path-list bootcd.Release.lst`, then `native-isohybrid -b isombr.bin -t 0x96`. No Joliet, no Rock Ridge. The creation time is the build's wall clock, so two fork builds of one commit are not byte-identical.
- `/freeldr.ini`: `DefaultOS=LiveImg`, `TimeOut=3`, `[Display] TitleText=ReactOS (Afterglow) Boot Media`, entries `Setup`, `LiveImg`, `LiveImg_RamDisk` and the debug entries, all named `ReactOS (Afterglow) …` (fork BOOT-13, BOOT-22).
- **The installed boot menu is compiled in.** Setup writes the installed `freeldr.ini` from `base/setup/lib/bootsup.c` and `bldrsup.c` with the name `ReactOS (Afterglow)`; there is no `FLA1.INI` or `FLS1.INI` to regenerate. A delta can rename the disc's own entries, not the installed one.

## How it installs, and the three hooks a delta can use

The fork changed no line of the Setup library's cabinet or hive code, so the mechanisms `rl` proved on stock 0.4.16 work unchanged. Read from the fork's source:

1. **A second cabinet.** `base/setup/lib/install.c` reads every line of `txtsetup.sif` `[Cabinets]` in order; without `USE_CABINET_INF` (not defined anywhere in the tree) it opens the cabinet's sibling `NAME.inf` (`[Directories]`, `[SourceFiles]`) from `i386/`. A later cabinet's copy of a file wins. So `Cabinet = remix.cab` after `Cabinet = reactos.cab`, plus `i386/remix.cab` (`gcab -c -z`, MSZIP) and `i386/remix.inf`, adds files to the installed system without touching `reactos.cab`. A `[Directories]` name starting with `\` is absolute on the system partition (per `reactos.inf`'s own comment; not yet proven on a boot).
2. **A hive INF.** `txtsetup.sif` `[HiveInfs.Install]` lists `AddReg = caroots.inf,AddReg` and `AddReg = registry.inf,AddReg`; text-mode Setup applies every line from `i386/`, with `HKCU` going to `.DEFAULT`, which syssetup later saves as the Default User hive (fork SHELL-25). So `AddReg = remixreg.inf,AddReg`, appended last, sets machine values and every new user's defaults at install time. This is how a remix writes typography (RMX-45 to RMX-50), Porchlight's `Autostart` (RMX-59), `Run` entries and its own settings, with no first-logon import.
3. **First logon.** An `HKLM\Software\Microsoft\Windows\CurrentVersion\RunOnce` value written by the hive INF runs at the first logon; Explorer processes HKLM `RunOnce` synchronously before the desktop (`base/shell/explorer/startup.cpp`). This is what `rl`'s `agreg.inf` did. A remix needs it only for actions that need a user profile: copying shortcuts into `All Users`, removing stock desktop links, copying files to a folder outside the Windows folder if the absolute directory form fails.

**The answer file.** Text-mode Setup appends `i386/unattend.inf` to the installed `system32\$winnt$.inf` (`base/setup/lib/setuplib.c`). syssetup then reads, regardless of `UnattendSetupEnabled`:

- `[Shell] DefaultThemesOff` and `CustomDefaultThemeFile` (`PreprocessUnattend`), which may name a `.theme` file: Setup then applies its style, `ColorStyle`, size and wallpaper, and the Appearance page preselects that palette (fork SETUP-32 to SETUP-36). This is how `appearance.scheme` reaches the installed system.
- `[GuiUnattended] DetachedProgram` and `Arguments` (`ProcessDetachedProgram`), run during the second stage. Not needed by any key yet.

Only when `UnattendSetupEnabled = yes` does syssetup read the rest (`ProcessUnattendSection`): `[Unattend]` answers, `[GuiRunOnce]`, `[Env]`, `[Display]`, and `[SetupParams] UserExecute`. A published remix disc keeps `UnattendSetupEnabled = no` (RMX-36); the **test install CD** sets it to `yes` and uses `[Env]` (to tell the first-logon script it is a test) and `[GuiRunOnce]`.

**The live environment** reads `%WINDIR%\unattend.inf` (`reactos/unattend.inf`) `[Shell]` for its theme, and its desktop links are files in `Profiles/All Users/`. Its registry is the binary hives; changing them needs a hive writer (ReactOS's host tool `mkhive`, or a new one) and is out of scope for the first engine (see OPEN-QUESTIONS).

## Can the disc be rebuilt from a local fork build?

Yes, two ways, neither needed by the engine:

- `cmake --build BUILD --target bootcd` in a configured build tree, inside the RosBE container (`/mnt/games/afterglow-build/{base,new}/build` exist, configured with the source at `/work/src` and the build at `/work/build`).
- From the path list alone: `BUILD/boot/bootcd.Release.lst` (1,350 lines of `disc-path=/work/...`) and the host tools in `BUILD/host-tools/bin/` (`mkisofs`, `isohybrid`, `cabman`, `mkhive`; x86-64 ELF linked only to glibc, so they run on this host) reproduce the fork's command line outside the container when `/work` is mapped.

The engine instead **extracts the published disc and rewrites it** with its own reproducible writer, so it needs neither a build tree nor the container. A kit can optionally read the fork's checkout at the disc's commit for the inventory (`assets/afterglow/*.toml`, `art-provenance.json`, `docs/licences/README.md`, `docs/disc/README-AFTERGLOW.txt`).

## Tools on this host

| Tool | Here | Used for |
|---|---|---|
| `xorriso` 1.5.8 (`osirrox`) | yes | reading and extracting discs |
| `mkisofs` 3.02a09 (cdrtools; `genisoimage` is the same binary here) | yes | writing the remix disc (the fork's own is 3.02a08) |
| `gcab` 1.6, `cabextract` | yes | writing `remix.cab`; listing and hashing `reactos.cab` |
| `mtools` (`mcopy`, `mdir`) | yes | reading the installed FAT32 disk after a test boot |
| `qemu-system-i386` 11.1.3, `qemu-img`, `/dev/kvm` (mode 666) | yes | test boot and the `v86` image |
| `zstd` 1.5.7, `xz` | yes | `v86` parts |
| Python 3.14.9 (`tomllib`), `pytest` | yes | the engine (target `>=3.12`, standard library only) |
| `ruff`, `uv`, `hivex*`, `chntpw`, `lcab` | **no** | ruff must be installed (`pipx install ruff` or a venv); the rest are not needed |
| RosBE host tools (`mkhive`, `cabman`) | only inside the fork's build trees | not used; a later live-registry package might |

## Disk and memory

`/mnt/games` has 122 GB free, `/home` 54 GB (95% used), `/tmp` is a 16 GB RAM disk. Engine work folders for this machine go under `/mnt/games/scratch/remix-builder/` (set `REMIX_WORK=/mnt/games/scratch/remix-builder/work`); never put a disc or disk image in `/tmp`.
