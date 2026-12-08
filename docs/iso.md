# The disc writer

`engine/src/remix_engine/isowrite.py` writes the remix disc from a file tree the way the fork's own build does, and reads it back. It is adapted from `rl`'s `isobuild.py`. The assembler that calls it is `engine/src/remix_engine/delta/build.py` ([remix-model.md](remix-model.md), "How the delta is applied").

## What it writes

- **The fork's options.** `-quiet -o OUT -iso-level 4 -publisher P -preparer P -volid V -volset V`, the El Torito entry for `loader/isoboot.bin` (`-eltorito-platform x86 -eltorito-boot` for cdrtools, `-b ... -c boot.catalog` for cdrkit), `-no-emul-boot -boot-load-size 4 -hide boot.catalog -sort FILE -duplicates-once -no-cache-inodes -graft-points -path-list`. The Rust engine also passes `-sysid LINUX`, the system identifier both writers use for themselves on Linux, so a macOS or Windows host (where the writer would put `Mac OS X` or `Win32/Cygwin`) writes the same bytes; on Linux it changes nothing (RMX-330). No Joliet, no Rock Ridge and no `-boot-info-table`, which would overwrite boot code in `isoboot.bin`. The publisher and preparer stay the base's; the volume label is `iso.volume`. The writer found by `doctor` (`mkisofs` first, then `genisoimage`) is recorded in the build's log and result.
- **The sort file** puts the boot catalogue, `loader/isoboot.bin` and `loader/isobtrt.bin` first, as the fork's `bootfiles.sort` does, and gives every other file a distinct weight from its path, so the layout depends on the names and nothing else.
- **The hybrid boot record** is made in Python from `loader/isombr.bin`: the boot code, the boot image's address, one active partition of type `0x96` over the whole image, padded to a whole cylinder, with a fixed disk id.
- **FreeLoader's limits.** A name of 32 characters or more in a folder FreeLoader searches overflows a buffer in it, so such a tree is refused (`key.unsupported` naming the path). Names are stored exactly as given (level 4), and FreeLoader's own comparison (cut at `;`, no case) must find each file it opens.

## Why two writes of one tree are the same bytes

Every file and folder time is the remix epoch (2026-12-01 00:00:00 UTC), `TZ=UTC` is set for the writer, the volume descriptors' dates and every directory record's date are overwritten with the epoch, cdrtools' `MKI` sector (the build time and the command line) is blanked, files are given in byte order of their names with fixed weights, and the hybrid record has a fixed disk id. The same holds for `remix.cab` (`gcab -c -z`, fixed file times, sorted names) and for the payload manifest and notices, which hold no clock. A different writer version may give different bytes, so the writer's identity is recorded.

## Read-back

The disc is written beside its destination as `NAME.iso.part`, read back, and only then renamed, so a disc FreeLoader could not read is never left behind. The read-back requires:

- every path in the Primary Volume Descriptor's tree to be a planned file or folder under exactly its own name, and every file to hash to the plan (`guard.mismatch` naming the first difference);
- every file FreeLoader opens at boot to be found by its own comparison;
- the boot entry to be x86 and no-emulation with a load size of 4 and to point at `/loader/isoboot.bin`;
- the hybrid record to carry the `0x55AA` signature, partition type `0x96` and the boot image's address.

## Trim

With `[trim]` set, the cabinet stage ([remix-model.md](remix-model.md), "How the delta is applied") also leaves lines out of the disc's own INFs, and the disc writer carries the result like any other edited file. The three files that change are `i386/reactos.inf` (the `[SourceFiles]` lines of the groups, and the `[Directories]` line of any folder left without a file, unless it had none in the base), `i386/registry.inf` (exact values, each present once) and `i386/txtsetup.sif` as for every remix. The INFs that live inside `reactos.cab` (`shortcuts.inf`, `rosapps_shortcuts.inf`, `syssetup.inf`) are read from the cabinet, checked against the kit's SHA-256, filtered, and written into `remix.cab` under the same name and directory id; their lines are taken out of `reactos.inf`, so Setup installs the filtered copy and never queues the original. `reactos.cab` is byte for byte what the base ships, the disc keeps its size, and the read-back checks every changed file like the rest. [trim.md](trim.md) has the groups, the refusals and the add-on rule.
