# WP-RMX-3 — Delta assembler `remix-iso`

`remix-engine remix-iso` makes the remix disc from the fork disc and the kit: extract, guard, add a second cabinet and a hive INF, set the theme, touch the live environment, rename the disc's boot entries, write the notices, write the disc reproducibly and read it back. Also the test install CD. Needs WP-RMX-2 merged. Read `docs/briefs/engine/FORK-DISC.md` (especially "the three hooks"), `docs/briefs/engine/INTERFACES.md` and `docs/remix-model.md` first.

## Why

This is the remix: everything a user changes reaches the installed system through data the fork's unchanged Setup already reads. `reactos.cab` is never changed, every edit is guarded by the published file's SHA-256, and the disc is byte-reproducible.

## Finish line

`remix-engine remix-iso --dir REMIX --kit KIT --out STAGE [--install-cd] [--events FD]` runs the seven stages of INTERFACES.md in order, emitting `stage`, `progress` and `artefact` events, and writes into `STAGE` (a folder the Rust build driver owns and promotes; the engine writes only inside it): `NAME.iso`, `NAME.payload.json`, `inventory.json`, `REMIX-README.txt`, `REMIX-CHANGES.txt`, `SOURCE.txt`, `CREDITS.txt`, `LICENSES/` (the base's texts plus each declared component's), and `NAME.install-cd.iso` only with `--install-cd` (which the Rust side keeps in the work folder, never in `out/`). `NAME` is the remix's `[remix] title` lowercased with spaces as hyphens.

1. **`folder`** — `recipe.load(REMIX, kit)` (WP-RMX-1); `lock --check` must pass; every refused key stops the build with `key.unsupported`.
2. **`base`** — the ISO named by `[base] iso_path` has the kit's SHA-256 and size (`base.mismatch`, `base.missing`); `kit.open` passes.
3. **`extract`** — `xorriso -osirrox on -indev ISO -extract / TREE` into `$REMIX_WORK/stage/<run>/tree` (or reuse the kit's cached extraction by copying with reflinks where the file system allows); every file checked against `disc-tree.json` (`guard.mismatch` naming the first bad path). Files must be made writable after extraction (xorriso keeps the disc's read-only modes).
4. **`cabinet`**
   - **Payload plan** (`delta/plan.py`): from the resolved recipe, the list of installed files with their source bytes and destination, each tagged `cabinet` or `first-logon` (INTERFACES.md payload `how`). `[[files]]` under `C:\ReactOS\` go in the cabinet with the matching `reactos.inf` directory id when one exists, else a new directory entry in `remix.inf`; files elsewhere (`C:\Quill\…`) go in the cabinet under `Remix\payload\…` and the first logon copies them (an absolute `\Quill` directory in `remix.inf` is tried in WP-RMX-9's boot and adopted only if it installs; record the result).
   - **`remix.cab` and `remix.inf`** (`cab.py` writing half, from `rl`'s `isotree.build_cabinet`): `gcab -c -z`, files sorted case-insensitively, times fixed to the remix epoch, `TZ=UTC`; the sibling INF `[Version] Signature = "$Windows NT$"`, `[Directories]`, `[SourceFiles]`, CRLF, ASCII. Refuse two payload files with the same name in one directory, a name longer than 31 characters in a folder FreeLoader searches (`rl`'s `check_tree_names`), and any name `reactos.cab` already installs to the same place unless the key is one that replaces it on purpose (none yet).
   - **`remixreg.inf`** (`delta/hiveinf.py`, using `rl`'s `regtoinf.py`): `[Version] Signature = "$Windows NT$"` and `[AddReg]`, UTF-16LE with BOM and CRLF like `registry.inf`. Lines for: `appearance`-independent values (`desktop.*`, `mouse.linear`, `typography.*`, `welcome.tour`), `[[startup]]` (`HKCU,"Software\Microsoft\Windows\CurrentVersion\Run","NAME",0x00000000,"COMMAND"`), every `[registry] files` `.reg` converted, and, when the plan has any first-logon action, `HKLM,"Software\Microsoft\Windows\CurrentVersion\RunOnce","RemixSetup",0x00000000,"%SystemRoot%\Remix\REMIX.CMD"` (check that the hive INF expands or stores `%SystemRoot%`; if it does not, use `0x00020000` `REG_EXPAND_SZ`). A key at its default writes no line. Each line is also recorded in the payload's `install.registry`.
   - **`txtsetup.sif`**: `Cabinet = remix.cab` inserted after `Cabinet = reactos.cab` in `[Cabinets]`, and `AddReg = remixreg.inf,AddReg` at the end of `[HiveInfs.Install]` (not `[HiveInfs.Upgrade]`). Guarded by the kit's SHA-256; bytes otherwise unchanged (`inf.py`).
   - **The theme.** When `appearance.scheme`, `wallpapers.default` or `wallpapers.fit` is set, write `remix.theme` (CRLF, the format of the base's `.theme` files: `[Theme]`, `[VisualStyles] Path`, `ColorStyle`, `Size`, `[Control Panel\Desktop] Wallpaper`, `TileWallpaper`, `WallpaperStyle`) into the cabinet for `Resources\Themes\Afterglow` (directory id 82), and set `i386/unattend.inf` `[Shell] CustomDefaultThemeFile = "%WINDIR%\Resources\Themes\Afterglow\remix.theme"`. When only `appearance.scheme` is set and the wallpaper is the scheme's own, name `<scheme>.theme` instead and add no file. Whether the Appearance page preselects the palette of a `.theme` it does not ship is unproven: WP-RMX-9 boots it, and if it fails the fallback is the scheme's own `.theme` plus the wallpaper value in `remixreg.inf` (record which).
   - **The first-logon script** (`delta/firstlogon.py`): `REMIX.CMD` and its files in the cabinet under `Remix\` (directory `Remix`, a new id), only when the plan needs it: copy each `.lnk` (made by `rl`'s `lnk.py`, `LNK01.LNK` … in the cabinet) to `%ALLUSERSPROFILE%\Desktop` or `Start Menu\Programs\<folder>`, delete `desktop.remove_links`, copy `first-logon` files, then write `remix.log` and `remix.done` in INTERFACES.md's format with the build's nonce (16 hex digits from the lock's SHA-256 and the kit's, so two builds of one folder give the same disc). When `%REMIX_TESTBOOT%` is `1` it also echoes each line to `COM1`, deletes the `REMIX_TESTBOOT` value from `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment` (`reg delete … /f`, so a `v86` image does not keep it), and ends with `shutdown -s -t 20`. ASCII, CRLF, no line over 1,000 characters, every path quoted.
5. **`live`** — `reactos/unattend.inf` `[Shell] CustomDefaultThemeFile` set as in step 4 (and `remix.theme` copied to `reactos/Resources/Themes/Afterglow/`); the remix's wallpapers copied to `reactos/Web/Wallpaper/`; its desktop shortcuts written to `Profiles/All Users/Desktop/`; `desktop.remove_links` removed from `Profiles/All Users/Desktop/`. The live registry is not changed: `explain` says which keys do not reach the live disc (registry values and `[[startup]]`).
6. **`iso`**
   - `[boot]` names: `freeldr.ini` `[Display] TitleText` and the `Setup` and `LiveImg` lines of `[Operating Systems]`, guarded, each name checked by RMX-9's rule.
   - `check_no_answers` (from `rl`'s `isotree`): both `unattend.inf` files keep `UnattendSetupEnabled = no` and carry no `[GuiRunOnce]`, `[Env]` or `[SetupParams]`; the published disc fails the build otherwise.
   - **The writer** (`isowrite.py`, from `rl`'s `isobuild.py`): `mkisofs` or `genisoimage` (whichever `doctor` found; record its identity) with the fork's options: `-quiet -o OUT -iso-level 4 -publisher P -preparer P -volid V -volset V`, the El Torito entry for `loader/isoboot.bin` (`-eltorito-platform x86 -eltorito-boot` for cdrtools, `-b … -c boot.catalog` for cdrkit), `-no-emul-boot -boot-load-size 4 -hide boot.catalog -sort FILE -duplicates-once -no-cache-inodes -graft-points`, `-path-list`; no Joliet, no Rock Ridge, no `-boot-info-table`; `rl`'s date fixes (file times, volume descriptor and directory record dates set to the remix epoch, the cdrtools "MKI" sector blanked) and its Python hybrid MBR from `loader/isombr.bin` (type `0x96`). The sort file puts `loader/` first as the fork's `bootfiles.sort` does. Publisher and preparer stay the base's; the volume is `iso.volume`.
   - **Read back:** extract the written disc and compare it file by file with the planned tree (`guard.mismatch` on any difference), check the El Torito entry and the hybrid MBR.
   - `--install-cd`: the same tree with `i386/unattend.inf` turned into answers (`UnattendSetupEnabled = yes`, the `[install]` keys, `AutoPartition = 1`, `FormatPartition = 1`, `FsType = 0`, `BootLoaderLocation = 2`, `[Env] REMIX_TESTBOOT = 1`), `freeldr.ini` `DefaultOS=Setup`, and `txtsetup.sif` `SetupDebugOptions` set to `"/NODEBUG"` (the debugger's serial port hangs an unattended run, as `rl` found). When the remix has no first-logon script, the install CD's cabinet still carries `REMIX.CMD` so the test boot always ends with a nonce: the published disc's and the install CD's `remix.cab` therefore differ only when the remix itself needs no script; record that in the payload (`"testcd_only": ["Remix/REMIX.CMD"]`).
7. **`licences`** — the notices from WP-RMX-4a's renderers: `REMIX-README.txt` and `REMIX-CHANGES.txt` at the disc's root and in the cabinet for the Windows folder (directory id 1), the declared components' licence texts in `LICENSES/` on the disc; `inventory.json`, `SOURCE.txt`, `CREDITS.txt` and `LICENSES/` into `STAGE`; then `NAME.payload.json` (INTERFACES.md, `remix-payload/1`) and a final `done` event (`outcome` `built`).

**The identity remix** (the `afterglow` pattern, nothing set but `[remix] title`) gives a disc whose files equal the base's except `REMIX-README.txt` and `REMIX-CHANGES.txt` at the root, `i386/remix.cab`, `i386/remix.inf`, `i386/remixreg.inf` (empty `[AddReg]`) and the two `txtsetup.sif` lines. A test proves exactly that list.

## Owns

`engine/src/remix_engine/delta/` (all), `engine/src/remix_engine/isowrite.py`, the writing half of `cab.py`, `engine/src/remix_engine/commands/remix_iso.py`, `engine/tests/test_delta*.py`, `engine/tests/test_isowrite*.py`, `docs/remix-model.md` (sections "How the delta is applied" and "What a user cannot change"), `docs/iso.md` (new: the disc writer and its reproducibility).

## Must not touch

`recipe.py`, `schema.py`, `lockfile.py`, `inventory.py`, `notices.py`, `kit.py` (call them; a needed change goes to their owner through the lead), `cli.py`, `crates/`, `apps/`, `SPEC.md`, `docs/decisions.md`, the base disc and the kit (read only).

## Budget

- On the proxy disc with a warm extraction: under 3 minutes and 2.5 GB of scratch (the tree, the cabinet's folder, two discs), resident memory under 500 MB. Under 4 minutes cold.
- Two runs of one remix folder give byte-identical `NAME.iso`, `NAME.payload.json` and notices (a test on the synthetic disc; once by hand on the proxy, recorded in the evidence).
- About 2,000 lines including the copies.

## Tests

`cd engine && ulimit -v 4000000 && timeout 900 python3 -m pytest -q tests/test_delta*.py tests/test_isowrite*.py`, ruff clean. All on the synthetic disc unless marked `disc`.

- Every stage's refusal: wrong ISO, a tampered disc file (`guard.mismatch` names it), a tampered kit, an `rl-disc` base, a refused key, `UnattendSetupEnabled = yes` left on the published tree.
- `txtsetup.sif` edits: the two lines in the right sections; the rest byte-identical; `[HiveInfs.Upgrade]` untouched.
- `remixreg.inf`: UTF-16LE with BOM, CRLF; one golden per key family (typography, startup, `.reg` conversion, Porchlight, RunOnce); defaults write nothing.
- `remix.inf` and `remix.cab`: golden listing; reproducible bytes with `TZ` and the epoch fixed; refusal of duplicate and over-long names.
- `REMIX.CMD`: golden text for a remix with two shortcuts, one removed link and one `C:\Quill` file; the nonce is stable for one folder and changes when a file changes.
- The theme: `remix.theme` golden; the plain `<scheme>.theme` case adds no file.
- The writer: byte-identical twice; El Torito entry `loader/isoboot.bin`, load size 4; hybrid MBR type `0x96`; publisher and volume as set.
- The identity remix's exact difference list.
- `--install-cd`: answers present, `REMIX_TESTBOOT`, `DefaultOS=Setup`, `/NODEBUG`; the published tree still passes `check_no_answers`.
- Marked `disc`: the `dark` and `quill-tryme` remixes build on the proxy disc twice with the same bytes, under the budget.

## Interfaces

**Exposes:** the stage folder's files; `NAME.payload.json` exactly as INTERFACES.md (`remix-payload/1`, copied):

```json
{
  "schema": "remix-payload/1",
  "base": {"kind": "afterglow-fork", "iso_sha256": "…", "kit_sha256": "…"},
  "remix": {"title": "Sunset", "sha256": "…"},
  "lock": {"sha256": "…"},
  "disc": {"added": [{"path": "i386/remix.cab", "sha256": "…", "size": 0}], "changed": [{"path": "i386/txtsetup.sif", "sha256": "…", "size": 0, "base_sha256": "…"}], "removed": []},
  "install": {
    "files": [{"path": "ReactOS/Web/Wallpaper/Lake.bmp", "sha256": "…", "size": 2359350, "how": "cabinet", "component": "my-photos"}],
    "registry": [{"hive": "default-user", "root": "HKCU", "key": "Control Panel\\Desktop", "name": "FontSmoothingType", "type": "REG_DWORD", "data": "2", "source": "typography.smoothing"}],
    "first_logon": {"script": "ReactOS/Remix/REMIX.CMD", "nonce_file": "ReactOS/Remix/remix.nonce", "actions": [{"id": "shortcut-01", "what": "copy LNK01.LNK to the All Users desktop as Quill.lnk"}]},
    "theme": "%WINDIR%\\Resources\\Themes\\Afterglow\\remix.theme",
    "testcd_only": []
  },
  "live": {"files": [{"path": "reactos/Web/Wallpaper/Lake.bmp", "sha256": "…"}], "theme": "%WINDIR%\\Resources\\Themes\\Afterglow\\remix.theme"}
}
```

the first-logon log format; the events with stage ids `folder`, `base`, `extract`, `cabinet`, `live`, `iso`, `licences` (`of` 7) and error codes of INTERFACES.md. A Python API WP-RMX-9 and WP-RMX-15 import: `remix_iso.build(remix_dir, kit, stage, install_cd=False, events=None) -> BuildResult` with `iso`, `install_cd`, `payload`, `nonce`.

**Consumes:** `recipe.load` and `lockfile.check` (WP-RMX-1), `kit.open` (WP-RMX-2), `inventory.with_remix` and the notice renderers (WP-RMX-4a), `isoread`, `inf`, `events`, `safepaths` (WP-RMX-18).

## Estimate

3.5 builder-days, plus a day of lead review: this is the package where a wrong guess costs a boot.
