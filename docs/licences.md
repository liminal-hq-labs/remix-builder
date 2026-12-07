# The licence package and the licence manager

Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

The owner's rule (2026-12-03): the tool generates a licence package with every remix and fails the build when **what the tool itself ships** is incomplete, because that is the tool keeping itself honest. What the user does with their own files and how they share the result is theirs: the tool shows warnings they can read and ignore, never refusals. The tool is not legal advice, and says so in the package's `REMIX-README.txt`, on the licence screen and in this repository's docs.

## Contents

`out/licences/`, plain ASCII with Windows line ends for the notices (as `notices.py` writes them), UTF-8 for the JSON:

| File | What |
|---|---|
| `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` | the fork disc's own notices, byte for byte, copied from the kit's `notices/` (RMX-74); there is no `NOTICE.txt` or `CHANGES.txt` |
| `REMIX-README.txt` | what the remix is, the unofficial statement word for word ("It is not made, endorsed or supported by the ReactOS Project."), "This package lists what the remix contains and where its source is. It is not legal advice.", and where the source is |
| `REMIX-CHANGES.txt` | what the remix changes from the base, in the words `remix-engine explain` uses |
| `inventory.json` | every component: `id`, `name`, `origin` (`reactos`, `wine`, `winevdm`, `wine-gecko`, `droid`, `afterglow-fork`, `afterglow-themes`, `afterglow-savers`, `afterglow-porchlight`, `afterfetch`, `afterglow-ui-font`, `remix`), `version` or pin, `licence` (SPDX expression, or free text, or `undeclared` for a component of the remix with none), `licence_texts` (file names in `LICENSES/`), `copyright`, `source` (where the corresponding source is, or `included:source/<file>`), `paths` (disc and installed paths or globs it covers) and `credits`; then `files` (which component wins where two globs match one file) and `undeclared` (the remix's files with no component) |
| `INVENTORY.txt` | the same, for people |
| `LICENSES/` | the disc's licence texts (`COPYING`, `COPYING.LIB`, `COPYING3`, `COPYING3.LIB`, `COPYING.ARM`, `LICENSE-APACHE`, `LICENSE-MIT`, `OFL.txt`, with `CREDITS` and `THIRD-PARTY.txt`) as the kit holds them, plus the texts of the remix's declared components, each named `<component id>-<file name>` |
| `SOURCE.txt` | the corresponding source: ReactOS tag `0.4.16-release` and commit `822e8647…`, the fork's commit, the Afterglow art and savers pins, WineVDM (otvdm), Wine Gecko 2.40, and each remix component's source note. Then the written offer, and, when sources are packaged (3.5), a statement that the source is included in `source/` (all, or which of them) with the offer kept as the fallback for anyone who received the disc without it. Each file it names is `source/<id>-<first eight of its SHA-256>.<kind>`, the name `remix-sources` gives it, and `LIC-SOURCE` fails the package when a named file is not in `source/`. A `remix.contact`, when given, is added as the remixer's own line |
| `CREDITS.txt` | every component's credit lines, and every wallpaper with its author and licence: Afterglow's twenty and the remix's own. The fork disc carries no stock ReactOS wallpapers (`ENABLE_WALLPAPERS` is off), so none of the CC-BY-NC ones is on it |
| `WARNINGS.txt` | the warnings of 3.4 as the build saw them (empty when there are none), so whoever receives the package sees them too |
| `source/` | only when the user packages sources (3.5): the archives and `source/manifest.json` |
| `SHA256SUMS` | every file in the package |

## The fork disc's components

The base inventory is built by `inventory.py` from the kit's `disc-tree.json` and `cab-tree.json` (every file on the disc and in `i386/reactos.cab`, as installed paths under `C:/ReactOS/`), and it is complete when `inventory.coverage` returns nothing: every one of those paths belongs to exactly one component. Where two components' globs match one file, the more specific glob wins (no wildcard, then `*` only, then `**`, then the longer literal text; a file found by its hash or name beats a glob) and the file is listed in `files`; a tie is a coverage problem, never settled by order.

| Component | Licence | Covers | Source |
|---|---|---|---|
| `reactos` | `GPL-2.0-or-later`, and the others module by module (`COPYING`, `COPYING.LIB`, `COPYING3`, `COPYING3.LIB`, `COPYING.ARM`, each file's header) | the tree: `i386/`, `reactos/`, `loader/`, the installed files in `reactos.cab`, and the Wine-derived DLLs inside it, which are folded in here with a credit line rather than listed as a `wine` component (RMX-43's list and the fork do not separate them) | ReactOS at commit `822e8647…` |
| `afterglow-fork` | `GPL-2.0-or-later` for the fork's changes to ReactOS files, `Apache-2.0 OR MIT` for what Liminal HQ added (the notices, the shortcuts) | `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt`, `freeldr.ini`, the answer files, `Profiles/` | the fork at the kit's commit |
| `afterglow-themes` | `Apache-2.0 OR MIT`; each file is also in a ReactOS module and stays under that module's licence (a credit line names them) | the exact files `assets/afterglow/art-provenance.json` lists, found on the disc and in the cabinet by their SHA-256 | `liminal-hq/afterglow-themes` at the pin the provenance file names |
| `afterglow-savers` | `Apache-2.0 OR MIT` | `AG*.SCR` in `system32` | `liminal-hq-labs/afterglow-savers` at the pin in `savers.toml` |
| `afterglow-porchlight`, `afterfetch` | `Apache-2.0 OR MIT` | their programs and pictures, only when the disc has them (`apps.toml`) | their repositories at the pins in `apps.toml` |
| `afterglow-ui-font` | `OFL-1.1` | `aglui.ttf`, `agluisb.ttf`, `agluib.ttf` and `LICENSES/OFL.txt` | Selawik 1.01, scaled and renamed |
| `wine-gecko` | `MPL-2.0 AND LGPL-2.1-or-later` | `wine_gecko-2.40-x86.msi` | the WineHQ source tarball |
| `winevdm` | `GPL-2.0` | `winevdm_setup.exe`; the MinGW runtime DLLs its installer adds are listed as "not available to package" (RMX-43) | the otvdm repository |
| `droid` | `Apache-2.0` | `DroidSansFallback.ttf` and its `NOTICE_for_Droid_Font.txt` | the Android Open Source Project |

A component the disc does not carry is left out. With the fork's checkout at the kit's commit (`--fork DIR`, read with `git show`, never changed) the pins and file lists come from `assets/afterglow/*.toml` and `art-provenance.json` and the inventory says `"from": "checkout"`; without it the committed table `engine/src/remix_engine/data/fork-components.toml` is used, which is valid for the proxy disc, and the inventory says `"from": "table"`.

## How it is generated

`remix-engine remix-iso` writes `inventory.json` from three inputs: the base kit's `inventory.json` (which `remix-engine kit` writes with `inventory.base`, WP-RMX-2), the remix's `[[components]]` and file declarations (`inventory.with_remix`), and the remix payload manifest. `REMIX-README.txt`, `REMIX-CHANGES.txt`, `SOURCE.txt` and `CREDITS.txt` are rendered from the inventory, the resolved recipe and `sources.include` by `notices.py`, so the package cannot disagree with the inventory. The disc keeps its own `README-AFTERGLOW.txt` and `AFTERGLOW-CHANGES.txt`, which the package carries unchanged. `remix-engine inventory --kit KIT [--dir REMIX] --out FILE` writes the same document by itself. A file of the remix with no declaration is still listed, as "Your files (licence not declared)" under `undeclared`, so the inventory is always complete. The Rust build driver then finishes the package: it adds `source/` when sources are included, writes `WARNINGS.txt`, and writes `SHA256SUMS` last.

## A trimmed remix

A trim ([trim.md](trim.md)) leaves programs off the installed system but not off the disc: `reactos.cab` is never changed, so the files, and the licence obligations that go with them, are still distributed. The package therefore keeps every component the disc carries. `inventory.json` marks a component whose every installed path the trim leaves off with `"installed": false`, `SOURCE.txt` and `CREDITS.txt` add "On the disc, not installed by this remix." under it, `REMIX-README.txt` says in one sentence that some programs are not installed, and `REMIX-CHANGES.txt` has a section, "Left off the installed system", that lists the groups and the ReactOS files the remix changed to do it (`i386/reactos.inf`, `i386/registry.inf` and the filtered `shortcuts.inf`, `rosapps_shortcuts.inf` and `syssetup.inf` in `remix.cab`). Those filtered INFs are ReactOS files and stay in the `reactos` component under its licences. The `v86` image's parts do not carry the left-off programs at all, so for the image the package over-declares, which is safe. A remix that trims nothing writes none of this, so its package is the one it had before.

## Checks that fail the build (what the tool ships)

`remix-licence` (Rust) checks the package and the disc independently of the Python that wrote them. Any failure stops `remix build` before promotion and names the file or component. None of these can be caused by the user leaving something out; each means the tool or the base kit is wrong.

| Code | Fails when |
|---|---|
| `LIC-TEXT` | a component the tool ships needs a licence text that is not in `LICENSES/`, or a text's SHA-256 is not its recorded one |
| `LIC-UNKNOWN` | a file the tool ships (the base payload and `disc-tree.json`) is covered by no component, or by two; or a file on the disc is missing from the inventory altogether |
| `LIC-CREDIT` | a wallpaper the tool ships (the disc's twenty) has no line in `CREDITS.txt` |
| `LIC-SOURCE` | `SOURCE.txt` is missing, or a component the tool ships has no source pointer |
| `LIC-PACKAGED` | a source named in `sources.include` is missing from `source/`, its SHA-256 is not its pin, or `source/manifest.json` disagrees with the files |
| `LIC-MATCH` | `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` or `LICENSES/` on the disc differ from the package, or `SHA256SUMS` fails |
| `LIC-UNOFFICIAL` | the unofficial statement is missing or changed in `REMIX-README.txt` |

## Warnings (the user's choices, never blocking)

Shown on the licence screen, printed by `remix check` and `remix build`, written to `WARNINGS.txt` and the receipt. The user can read and ignore every one; a remix with warnings builds the same as one without. `remix licences warnings --json` lists them for scripts.

| Code | Warns when |
|---|---|
| `WARN-UNDECLARED` | a file the user added has no licence declared |
| `WARN-NO-SOURCE` | a user component under a copyleft licence (GPL, LGPL, MPL, CC-BY-SA) has no source note |
| `WARN-CONTACT` | `remix.distribution` is `public` and `remix.contact` is empty, so `SOURCE.txt` carries only Labs' offer as received |
| `WARN-NONCOMMERCIAL` | `remix.distribution` is `commercial` while the inventory lists non-commercial wallpapers. The fork disc has none (no stock wallpapers), so it is never raised on it |
| `WARN-LICENCE-UNKNOWN` | a declared licence is not an SPDX identifier the tool knows, or is `LicenseRef-*` without a text, so the tool cannot add its text |
| `WARN-MICROSOFT` | a user file is a PE whose version resource names Microsoft as the company, or matches a list of Microsoft redistributable names (RMX-13) |

## The licence manager

A small manager for everything above, as a CLI command group and one app screen ([app-screens.md](app-screens.md), S7 "Licences and sources"). It does three things.

**Lists.** Every component and every file in the remix, with its licence and where its source lives: the base's components from the kit's inventory, the user's from the recipe, and each file from the planned payload, grouped by component, with the warning or check state beside it.

**Lets the user declare their own files, optionally.** A licence (SPDX identifier or free text), a copyright line, a licence text file, and a source note (a URL, "included in the remix folder", or free text) can be added to a file, a folder or a component at any time; nothing asks for them up front. Recipe keys (WP-RMX-1): `[[components]]` keeps `id`, `name`, `licence`, `copyright`, `licence_files`, `source`, `homepage`, all optional except `id`; `component` on `[[files]]`, `[[wallpapers.extra]]` and `[builds.NAME]` becomes optional; and the component gains `source_note` (free text). Lock: each declared licence file's SHA-256 (as before).

**Packages sources, optionally.** For components whose source can be fetched by a pinned URL and SHA-256, the user can choose to put the source archives in the package's `source/` folder. The catalogue comes from the base kit (`sources.json`, written by `rl kit`, its hashes measured by `rl pin --sources`, WP-RMX-2), so the pins move with the base release, never with the remix:

| Source id | What | Pinned as | Covers |
|---|---|---|---|
| `reactos` | ReactOS 0.4.16 at tag `0.4.16-release`, commit `822e8647792a2c43f033e3e00ed273d59f163c7b` | the uncompressed tar GitHub serves for the commit, as the Afterglow pins do (RMX-40) | the kernel, drivers, user mode, the Wine-derived DLLs, and the third-party code and fonts in the tree |
| `wine-gecko` | Wine Gecko 2.40 source, `https://dl.winehq.org/wine/wine-gecko/2.40/wine-mozilla-2.40-src.tar.bz2` (the URL `release.yml` names) | that file's SHA-256 | Wine Gecko |
| `winevdm` | otvdm at commit `bc73d62b3da399efc76796f659eff85e2e7e9a45` (the commit reactos-liminal pinned; the installer on the disc does not name its own) | the uncompressed commit tar | WineVDM |
| `afterglow-for-reactos` | the fork at the kit's commit (`kit.json`'s `fork.commit`) | the uncompressed tar GitHub serves for the commit | the fork's changes to ReactOS, the notices, the Setup hooks |
| `afterglow-themes` | the art's masters at the pin `art-provenance.json` names | its `tar_sha256` (already pinned there) | the style, pointers, icons and wallpapers |
| `afterglow-savers` | the savers at the pin `savers.toml` names | its `tar_sha256` (already pinned there) | the `AG*.SCR` savers |
| `remix-folder` | the remix folder itself (recipe, lock, `files/`, `wallpapers/`, `icons/`, `reg/`, `licences/`), as a reproducible tar made by the tool (sorted, epoch times, no `out/` or `.remix/` state) | its SHA-256, computed at build and written to the manifest | the user's own changes |

The MinGW runtime DLLs the otvdm installer adds (docs/release.md, "WineVDM") have no fetchable pin yet; the manager lists them with their source pointer and "not available to package" until a source for them is pinned (RMX-43).

How it behaves:

- **Choosing.** `[sources] include = ["reactos", "winevdm", …]` (new recipe key, default `[]`; lock: each included id with its URL, SHA-256 and size). `remix licences include ID...|--all` and `exclude ID...` set it, and the journal records the ids, never `--all`. The app's Sources tab is a check list with each source's size; "Include all" ticks them all. The catalogue also lists `remix-folder`, which `remix` adds itself and which has no size until a build.
- **Sizes first.** Every size comes from the kit's catalogue and is shown before anything is fetched, with the total, what is still to download and the free space it leaves (`remix licences sources`); the disk preflight adds the included sizes to its need. A source whose size is not measured yet counts as 0 and is named.
- **Fetching.** `remix licences fetch [ID...|--all] [--yes]` (default: the included sources) downloads into the work folder's cache, `WORK/sources/<sha256>`, writes to `<sha256>.part`, resumes it with a `Range` request where the server allows (a server that sends the whole file again restarts it from zero), and renames only after the SHA-256 matches; a mismatch deletes the file and names the source. It shows every URL and size first and asks on a terminal; `--yes` skips the question; with `--json` and no `--yes`, or with no terminal to ask on, it is `download.refused`, because a script must consent explicitly. With `--json` it prints `stage` and `progress` (`unit` `bytes`) events and ends with `done`. Nothing is fetched at build time without the same consent. A source with no pinned SHA-256, or `fetchable` false, is listed as `not-available` and never fetched; named by an `ID`, it is `download.failed`.
- **Offline.** Once fetched, a source is used from the cache; `--offline` and the app's "Never download" never touch the network (the transport for them cannot open a socket), and a build that includes a source not in the cache stops with "fetch it first" (that is `LIC-PACKAGED`, because the user asked the tool to ship it; the library's code is `sources.unfetched`).
- **Writing.** The build copies (or hard-links, within one file system) each included archive into `out/licences/source/` and writes `source/manifest.json`: for each source its id, file name (`<id>-<first eight of the SHA-256>.<archive extension>`), URL, SHA-256, size, licence and the component ids it covers. `SOURCE.txt` then says the source is included in `source/` beside the disc, name each file and its SHA-256, and keep the written offer as the fallback for anyone who receives the disc alone. When only some sources are included, the text says which are included and gives the pointer for the rest.
- **The remix folder's tar (RMX-41).** `remix-folder` is a ustar archive of `remix.toml`, `remix.lock.json`, `files/`, `wallpapers/`, `icons/`, `reg/` and `licences/`, regular files only, in byte order of their paths, with modification time 0, owner and group 0 and no names, and mode 0644 (0755 when the owner's execute bit is set). It is byte-identical across runs, a `touch` of every file and a different umask, and its SHA-256 goes in the manifest.
- **Where.** `source/` lives in the licence package beside the ISO, not on the disc (RMX-39): the archives are large and the disc's size is the user's to keep.

## What the checker reads

`remix-licence` reads only what it is given: the package folder (`out/licences/`), the kit's `disc-tree.json` and `cab-tree.json`, a folder of the disc's notices, and the recipe's facts. It shares no code with the engine (RMX-35). The rules below are exactly what the code does.

- **`LIC-TEXT`.** Each text a tool component names is a plain file name present in `LICENSES/` and, when `disc-tree.json` records `LICENSES/<name>`, has that SHA-256. A tool component that has no declared licence, or an SPDX licence and no text, fails too.
- **`LIC-UNKNOWN`.** Every file of `disc-tree.json` (as listed) and `cab-tree.json` (as `C:/ReactOS/<dir>/<name>`) is covered by exactly one component. Globs are matched without regard to case; `*` stays inside a folder and `**` does not. A `files` entry of the inventory names the winner where globs overlap.
- **`LIC-CREDIT`.** Every `.bmp`, `.jpg`, `.jpeg` or `.png` under a `Web/Wallpaper/` folder of either listing has a line in `CREDITS.txt` holding its file name or stem as a whole word.
- **`LIC-SOURCE`.** `SOURCE.txt` exists and is not empty, and every tool component has a `source`.
- **`LIC-PACKAGED`.** Each id in `sources.include` is in `source/manifest.json` with its file present, and the sizes and SHA-256 sums in the manifest hold; nothing in `source/` is missing from the manifest.
- **`LIC-MATCH`.** The disc's `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt`, `REMIX-README.txt`, `REMIX-CHANGES.txt` and `LICENSES/` equal the package's byte for byte, and `SHA256SUMS` lists every other file of the package with the right hash.
- **`LIC-UNOFFICIAL`.** `REMIX-README.txt` holds "not made, endorsed or supported by the ReactOS Project" (line breaks do not matter) and "not legal advice" (case does not matter).
- **Warnings** are computed from the recipe's facts and the inventory alone, so they work before a build. `WARN-MICROSOFT` looks at a user file's name against `crates/remix-licence/microsoft-names.txt` and, when it has the file's bytes, at the version resource's `CompanyName`. `WARN-LICENCE-UNKNOWN` reads the licence with the `spdx` crate in lax mode against `crates/remix-licence/known-licences.toml`; free text and an unknown identifier warn, and so does a `LicenseRef-` with no text supplied.
