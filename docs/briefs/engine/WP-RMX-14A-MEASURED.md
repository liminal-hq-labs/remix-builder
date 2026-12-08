# WP-RMX-14a: measured first visit of the `quill-tryme` page

Step zero of [WP-RMX-14.md](WP-RMX-14.md), taken before any code: today's untrimmed `quill-tryme` image on the fork disc `afterglow-19688d0.iso`, the state saved and the page served locally, with Quill's own harness from a clone of Quill at `52874c2c` (the real checkout untouched; `v86/` and `harness/node_modules` copied in after comparing their SHA-256 sums with `tools/fetch-v86.sh`; no network). The programs were built from that clone (`win9x/build.sh`, `win16/build.sh`). Evidence is in `~/Documents/Liminal HQ/Remix builder/WP-RMX-14a/step-zero/`.

## Untrimmed baseline

| What | Result |
|---|---|
| Parts | 512 parts (453 zero), 109,537,395 bytes compressed |
| State | `state.l22.bin.zst` 16,134,617 bytes (108.9 MB raw) |
| **First visit to a live desktop** (page, emulator, BIOS, state, sound registers, disk parts until the restored desktop shows; `afterRestore` of `chunk-session.ts`) | **18,903,619 bytes in 17 requests**: 16,369,029 of page and state (the state is 16,134,617 of it), 2,367,166 of emulator, 167,424 of BIOS, **no disk part**. The same in three runs |
| Session total (the same session after it opens File > Open, the Start menu and Programs, Run and pages through the document) | 41,093,015 bytes in 29 requests: 22,189,396 of that is 12 disk parts fetched after the desktop is live |

The two numbers are different questions. The restore itself reads no disk, so a visitor who only looks at the desktop moves 18.9 MB, and 16.1 MB of that is the state. The 22.2 MB of parts is what the restored guest fetches once someone uses it (a dialog, the Start menu). The old compact remix's "about 16 MB" is a state of 13.2 MB plus 2.6 MB of page and emulator, so compared with it the untrimmed image has 2.9 MB more state and 0.2 MB more page before any use, and 22.2 MB of parts once used.

## The touched parts, mapped to files

The 12 parts fetched after the desktop (`measure-untrimmed/chunk-table.md`), with the files that have clusters in each, from the engine's FAT walker on the kept installed disk:

- The largest single fetch is part 186 (7.55 MB compressed): **`ReactOS/Installer/3D62.MSI`, the Windows Installer's cached copy of the Gecko package** (7.6 MB of its clusters sit in that chunk), and, in the same chunk, `SYSTEM.ALT` and the `DESKTOP.INI` files of every profile. The guest's reads there are those small files, not the package; the chunk costs 7.5 MB to fetch because the msi, which is already compressed, fills it. Nothing about Gecko is needed to show a desktop.
- The other 11 parts (14.6 MB) hold the shell and its libraries: `SHELL32.DLL`, `SYSSETUP.DLL`, `COMCTL32.DLL`, `BROWSEUI.DLL`, `COMDLG32.DLL`, `EXPLORER.EXE`, `NTDLL.DLL` and drivers. Of these, 1.7 MB sits in part 1 (`BTRFS.SYS` 1.3 MB, which Setup copies and no group can remove), and parts 16, 17, 28 carry `shellbtrfs.dll` (2.2 MB), `CARDS.DLL` (1.7 MB) and `EXT2FS.SYS` (0.9 MB), all of which a trim can move out of the hot read set.

So trim helps the post-restore parts in two ways, the msi chunk (up to 7.5 MB) and the neighbours of games, extra file systems and fonts; it cannot help the 16.1 MB of state except through fonts that the running system had loaded.
