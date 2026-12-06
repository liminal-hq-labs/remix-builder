# WP-RMX-2 — Base kit

`remix-engine kit` writes the small archive that describes a fork disc exactly, so a remix can guard every edit and the Rust side can list, preview and check without opening the disc. Needs WP-RMX-18, WP-RMX-1 and WP-RMX-4a merged. Read `docs/briefs/engine/FORK-DISC.md`, `docs/briefs/engine/INTERFACES.md` ("The kit") and `docs/remix-model.md` ("The base kit").

## Why

A delta needs to know what the published disc holds: every file and its SHA-256, what is inside `reactos.cab`, which themes and wallpapers exist, the boot names, the licence inventory and the source catalogue. The plan's kit was `rl`'s (payload manifest, recipe chain, `disc-changes.json`); the fork disc has none of those, so the kit is rebuilt from the disc itself, with the fork's checkout as an optional witness.

## Finish line

1. `remix-engine kit --iso ISO [--fork DIR --fork-commit SHA] --out KIT.tar` extracts the disc into `$REMIX_WORK/extract/<iso sha256>/` (reused when present and complete, checked by a `.complete` marker holding the tree's digest), refuses anything `probe` does not call `afterglow-fork` (`base.kind`), and writes the tar of INTERFACES.md: `kit.json`, `disc-tree.json`, `cab-tree.json`, `base.json`, `inventory.json` (WP-RMX-4a's `inventory.base`), `sources.json`, `notices/` and `SHA256SUMS`.
2. `cab-tree.json` lists every `reactos.inf` `[SourceFiles]` entry with its directory id and directory, and the size and SHA-256 of the file extracted from `reactos.cab` (`cabextract` into the work folder, or `gcab -x`; the two must agree on the proxy — record which was used in `kit.json` `tools`). A `[SourceFiles]` name missing from the cabinet, or a cabinet file not listed, fails the kit with both names.
3. `base.json` reads the ten `.theme` files (`[VisualStyles] ColorStyle`, `[Control Panel\Desktop] Wallpaper`), the wallpapers in `reactos/Web/Wallpaper/`, `freeldr.ini`'s `[Display] TitleText` and `[Operating Systems]`, the live desktop's `Profiles/All Users/Desktop/*.lnk`, the `dir_ids` of `reactos.inf`, and from `i386/registry.inf` every value the schema's keys own (WP-RMX-1's `schema.registry_targets()`), so `explain` can say "from 1400 to 1800". `installed_entry` is the constant `ReactOS (Afterglow)` (compiled into the fork's Setup; FORK-DISC.md).
4. `sources.json` lists `reactos` (the commit tar), `afterglow-for-reactos` (the fork commit tar, only with a commit), `afterglow-themes`, `afterglow-savers`, `afterglow-porchlight` and `afterfetch` (from the fork's pins when present), `wine-gecko` (the WineHQ source tar), `winevdm` (the otvdm repository; `fetchable: false` until a commit is pinned) and `remix-folder` (made at build time). `sha256` and `size` stay `null` unless `--measure-sources` is given, which downloads each into `$REMIX_WORK/sources/` after printing every URL and asking on a terminal (`--yes` for scripts); never in a test.
5. `kit.json` records the fork commit only when `--fork-commit` is given; with `--fork DIR` it also compares the disc's `README-AFTERGLOW.txt` with `git -C DIR show COMMIT:docs/disc/README-AFTERGLOW.txt` and sets `fork.checked` to `readme` when equal, else stops with `kit.mismatch` naming the file.
6. The tar is reproducible: sorted names, mode 0644 and 0755 for folders, uid and gid 0, empty user and group names, mtime 0, `tarfile.USTAR_FORMAT`, no compression. Two runs on one disc give the same bytes.
7. A reader, `kit.open(path) -> Kit`, checks `SHA256SUMS` before returning anything (`kit.mismatch` on any failure), checks `kit.json` `schema`, and gives typed access to every file. WP-RMX-1's fixture kit is replaced by a kit built from the synthetic disc.
8. Evidence: the proxy disc's kit, its size, its `kit.json`, and a listing of `base.json`'s themes, in `~/Documents/Liminal HQ/Remix builder/WP-RMX-2/`, with `NOTES.md`. The kit tar itself goes to `/mnt/games/scratch/remix-builder/kits/`.
9. `docs/remix-model.md` "The base kit" rewritten for the fork kit (the table of files, Labs mode with a local disc); `docs/release-kit.md` (new, short): how a fork release would carry the kit as a release asset, with no workflow change until the owner's go.

## Owns

`engine/src/remix_engine/kit.py`, `engine/src/remix_engine/cab.py` (the listing half; WP-RMX-3 adds the writing half), `engine/src/remix_engine/commands/kit.py`, `engine/tests/test_kit*.py`, `docs/remix-model.md` (section "The base kit" only), `docs/release-kit.md`.

## Must not touch

`recipe.py`, `schema.py` (call `schema.registry_targets()`, ask WP-RMX-1's owner if it is missing), `inventory.py` (call it), `cli.py`, `crates/`, `SPEC.md`, `docs/decisions.md`, the fork checkout (`git show` only), the disc.

## Budget

- The kit under 5 MB (the cab listing dominates; expect about 300 KB).
- On the proxy disc: under 90 s cold, under 10 s with the extraction cached; peak scratch about 1 GB (the extracted tree and `reactos.cab`'s files), all under `$REMIX_WORK`; resident memory under 300 MB (hash files by streaming).
- About 700 lines.

## Tests

`cd engine && ulimit -v 4000000 && timeout 900 python3 -m pytest -q tests/test_kit*.py`, ruff clean.

- Synthetic disc: the kit's bytes are stable across two runs; `SHA256SUMS` matches; `kit.open` refuses a tar with one byte changed (`kit.mismatch`) and a tar of the wrong `schema`.
- An `rl-disc` synthetic tree is refused with `base.kind`.
- `cab-tree.json` failures: a listed file not in the cabinet; a cabinet file not listed.
- `base.json` from the synthetic themes and wallpapers; `registry` holds only schema-owned values.
- `--fork` with a temporary git repository holding `docs/disc/README-AFTERGLOW.txt`: equal gives `readme`; different stops with `kit.mismatch`.
- Marked `disc`: the proxy kit lists 1,320 disc files, ten themes, twenty wallpapers, and every `reactos.inf` `[SourceFiles]` entry.

## Interfaces

**Exposes:** the kit tar and its files exactly as INTERFACES.md (copied in part):

```json
{
  "schema": 1,
  "kind": "afterglow-fork",
  "iso": {"sha256": "832958e5f0b917b63de18b9d5f959289258383d7228111bced09c40b7080bdde", "size": 432013312, "volume": "Afterglow", "publisher": "Liminal HQ Labs (unofficial ReactOS remaster)", "file_name": "afterglow-65534646.iso"},
  "fork": {"repository": "liminal-hq-labs/afterglow-for-reactos", "commit": "65534646eb6cc9f537c4d5b64d4a4278086bc17d", "checked": "readme"},
  "reactos": {"tag": "0.4.16-release", "commit": "822e8647792a2c43f033e3e00ed273d59f163c7b"},
  "features": ["optional-droid", "optional-gecko", "optional-winevdm", "savers", "themes-10", "typography", "ui-font"],
  "engine": {"name": "remix-engine", "version": "0.1.0"},
  "tools": {"xorriso": "1.5.8", "gcab": "1.6", "cabextract": "1.11"}
}
```

`cab-tree.json` entry `{"name": "explorer.exe", "dir_id": 1, "dir": "", "size": 2221013, "sha256": "…"}`; `base.json` and `sources.json` as INTERFACES.md. The Python API `kit.build(...)`, `kit.open(path) -> Kit` with `Kit.json`, `Kit.disc_tree`, `Kit.cab_tree`, `Kit.base`, `Kit.inventory`, `Kit.sources`, `Kit.notice(name) -> bytes`, `Kit.sha256`.

**Consumes:** `probe` and `isoread` (WP-RMX-18), `schema.registry_targets()` (WP-RMX-1), `inventory.base()` (WP-RMX-4a).

## Estimate

1.5 builder-days.
