# The licence package and the licence manager

Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

The owner's rule (2026-12-03): the tool generates a licence package with every remix and fails the build when **what the tool itself ships** is incomplete, because that is the tool keeping itself honest. What the user does with their own files and how they share the result is theirs: the tool shows warnings they can read and ignore, never refusals. The tool is not legal advice, and says so in the package's `README.txt`, on the licence screen and in this repository's docs.

## Contents

`out/licences/`, plain ASCII with Windows line ends where it also goes on the disc (as `licences.py` writes today), UTF-8 for the JSON:

| File | What |
|---|---|
| `README.txt` | what the package is, how to check it (`remix licences check DIR`), the unofficial statement, and "This package lists what the remix contains and where its source is. It is not legal advice." |
| `inventory.json` | every component: `id`, `name`, `origin` (`reactos`, `wine`, `winevdm`, `afterglow`, `afterglow-savers`, `reactos-liminal`, `remix`), `version` or pin, `licence` (SPDX expression, or free text, or `undeclared` for a user's file with none), `licence_texts` (file names in `LICENSES/`), `copyright`, `source` (where the corresponding source is, or `included:source/<file>`), `paths` (disc and installed paths or patterns it covers), `credits` |
| `INVENTORY.txt` | the same, for people |
| `LICENSES/` | every licence text: today's four (`GPL-2.0.txt`, `LGPL-2.1.txt`, `Apache-2.0.txt`, `MIT.txt`, each checked against its sum in `licences/README.md`) plus the texts of the user's declared components |
| `NOTICE.txt`, `CHANGES.txt` | byte-identical to the disc's |
| `SOURCE.txt` | the corresponding source: ReactOS tag `0.4.16-release` and commit `822e8647…`, WineVDM (otvdm) commit `bc73d62b…`, Wine Gecko 2.40, the reactos-liminal tag and commit, the Afterglow and savers commits, and each user component's source note. Then the written offer: today's `source_offer_lines`, or, when sources are packaged (3.5), a statement that the source is included in `source/` with the offer kept as the fallback for anyone who received the disc without it. A `remix.contact`, when given, is added as the remixer's own line |
| `CREDITS.txt` | every wallpaper with its author and licence: Afterglow's scenes, the user's own, and the stock ReactOS wallpapers, which stay on the disc inside `reactos.cab` even when the installed system drops them (docs/iso.md, RL-84.6), including the CC-BY-NC-3.0 ones (Backwoods, Borealis, Deep Sea; Angelus NC-SA, per `licences.COMPONENTS`) |
| `WARNINGS.txt` | the warnings of 3.4 as the build saw them (empty when there are none), so whoever receives the package sees them too |
| `source/` | only when the user packages sources (3.5): the archives and `source/manifest.json` |
| `SHA256SUMS` | every file in the package |

## How it is generated

`rl remix-iso` writes `inventory.json` from three inputs: the base kit's `inventory.json` (which `rl kit` writes from `licences.COMPONENTS`, `licences.TEXTS` and the recipe, turning today's prose list into data, WP-RMX-4a), the remix's `[[components]]` and file declarations, and the remix payload manifest. `NOTICE.txt`, `CHANGES.txt` and `SOURCE.txt` are rendered from the inventory and `sources.include`, so the disc's notices and the package cannot disagree. The reactos-liminal source checklist (WP-RL-REL-2) feeds the same inventory, so the release and every remix share one list. A user's file with no declaration is still listed, as "Your files (licence not declared)", so the inventory is always complete. The Rust build driver then finishes the package: it adds `source/` when sources are included, writes `WARNINGS.txt`, and writes `SHA256SUMS` last.

## Checks that fail the build (what the tool ships)

`remix-licence` (Rust) checks the package and the disc independently of the Python that wrote them. Any failure stops `remix build` before promotion and names the file or component. None of these can be caused by the user leaving something out; each means the tool or the base kit is wrong.

| Code | Fails when |
|---|---|
| `LIC-TEXT` | a component the tool ships needs a licence text that is not in `LICENSES/`, or a text's SHA-256 is not its recorded one |
| `LIC-UNKNOWN` | a file the tool ships (the base payload and `disc-tree.json`) is covered by no component, or by two; or a file on the disc is missing from the inventory altogether |
| `LIC-CREDIT` | a wallpaper the tool ships (Afterglow's, or the stock set in `reactos.cab`) has no line in `CREDITS.txt` |
| `LIC-SOURCE` | `SOURCE.txt` is missing, or a component the tool ships has no source pointer |
| `LIC-PACKAGED` | a source named in `sources.include` is missing from `source/`, its SHA-256 is not its pin, or `source/manifest.json` disagrees with the files |
| `LIC-MATCH` | `NOTICE.txt`, `CHANGES.txt` or `LICENSES/` on the disc differ from the package, or `SHA256SUMS` fails |
| `LIC-UNOFFICIAL` | the unofficial statement is missing or changed in `NOTICE.txt` or `README.txt` |

## Warnings (the user's choices, never blocking)

Shown on the licence screen, printed by `remix check` and `remix build`, written to `WARNINGS.txt` and the receipt. The user can read and ignore every one; a remix with warnings builds the same as one without. `remix licences warnings --json` lists them for scripts.

| Code | Warns when |
|---|---|
| `WARN-UNDECLARED` | a file the user added has no licence declared |
| `WARN-NO-SOURCE` | a user component under a copyleft licence (GPL, LGPL, MPL, CC-BY-SA) has no source note |
| `WARN-CONTACT` | `remix.distribution` is `public` and `remix.contact` is empty, so `SOURCE.txt` carries only Labs' offer as received |
| `WARN-NONCOMMERCIAL` | `remix.distribution` is `commercial` while non-commercial wallpapers are on the disc (they are inside `reactos.cab`, which a remix cannot change) |
| `WARN-LICENCE-UNKNOWN` | a declared licence is not an SPDX identifier the tool knows, or is `LicenseRef-*` without a text, so the tool cannot add its text |
| `WARN-MICROSOFT` | a user file is a PE whose version resource names Microsoft as the company, or matches a list of Microsoft redistributable names (RMX-13) |

## The licence manager

A small manager for everything above, as a CLI command group and one app screen ([app-screens.md](app-screens.md), S7 "Licences and sources"). It does three things.

**Lists.** Every component and every file in the remix, with its licence and where its source lives: the base's components from the kit's inventory, the user's from the recipe, and each file from the planned payload, grouped by component, with the warning or check state beside it.

**Lets the user declare their own files, optionally.** A licence (SPDX identifier or free text), a copyright line, a licence text file, and a source note (a URL, "included in the remix folder", or free text) can be added to a file, a folder or a component at any time; nothing asks for them up front. Recipe keys (WP-RMX-1): `[[components]]` keeps `id`, `name`, `licence`, `copyright`, `licence_files`, `source`, `homepage`, all optional except `id`; `component` on `[[files]]`, `[[wallpapers.extra]]` and `[builds.NAME]` becomes optional; and the component gains `source_note` (free text). Lock: each declared licence file's SHA-256 (as before).

**Packages sources, optionally.** For components whose source can be fetched by a pinned URL and SHA-256, the user can choose to put the source archives in the package's `source/` folder. The catalogue comes from the base kit (`sources.json`, written by `rl kit`, its hashes measured by `rl pin --sources`, WP-RMX-2), so the pins move with the base release, never with the remix:

| Source id | What | Pinned as | Covers |
|---|---|---|---|
| `reactos` | ReactOS 0.4.16 at tag `0.4.16-release`, commit `822e8647792a2c43f033e3e00ed273d59f163c7b` (`licences.REACTOS_COMMIT`) | the uncompressed tar GitHub serves for the commit, as the Afterglow pin does (RMX-40) | the kernel, drivers, user mode, the Wine-derived DLLs, the third-party code and fonts in the tree, the stock wallpapers |
| `wine-gecko` | Wine Gecko 2.40 source, `https://dl.winehq.org/wine/wine-gecko/2.40/wine-mozilla-2.40-src.tar.bz2` (the URL `release.yml` names) | that file's SHA-256 | Wine Gecko |
| `winevdm` | otvdm at commit `bc73d62b3da399efc76796f659eff85e2e7e9a45` (`licences.WINEVDM_COMMIT`) | the uncompressed commit tar | WineVDM |
| `reactos-liminal` | this repository at the base release, the `reactos-liminal-vX.Y.Z-source.tar.gz` asset each release attaches (docs/release.md) | its line in the release's `SHA256SUMS` | the recipe, tools, patches, first-logon scripts, `afterfetch` |
| `afterglow` | Afterglow at the pinned commit | `inputs.afterglow.tar_sha256` (already pinned) | the style, pointers, icons, wallpapers' masters |
| `afterglow-savers` | the savers at the pinned commit | `builds.afterglow-savers.tar_sha256` (already pinned) | the five savers |
| `remix-folder` | the remix folder itself (recipe, lock, `files/`, `wallpapers/`, `icons/`, `reg/`, `licences/`), as a reproducible tar made by the tool (sorted, epoch times, no `out/` or `.remix/` state) | its SHA-256, computed at build and written to the manifest | the user's own changes |

The MinGW runtime DLLs the otvdm installer adds (docs/release.md, "WineVDM") have no fetchable pin yet; the manager lists them with their source pointer and "not available to package" until reactos-liminal pins one.

How it behaves:

- **Choosing.** `[sources] include = ["reactos", "winevdm", …]` (new recipe key, default `[]`; lock: each included id with its URL, SHA-256 and size). The app's Sources tab is a check list with each source's size; "Include all" ticks them all.
- **Sizes first.** Every size comes from the kit's catalogue and is shown before anything is fetched, with the total and the free space it leaves; the disk preflight adds the included sizes to its need.
- **Fetching.** `remix licences fetch` (or the app's Fetch button, after dialog D6 lists each URL and size) downloads into the work folder's cache, `$RL_WORK/sources/<sha256>`, writes to a temporary name and renames only after the SHA-256 matches; a mismatch deletes the file and names the source. Downloads resume where the server allows. Nothing is fetched at build time without the same consent.
- **Offline.** Once fetched, a source is used from the cache; `--offline` and the app's "Never download" never touch the network, and a build that includes a source not in the cache stops with "fetch it first" (that is `LIC-PACKAGED`, because the user asked the tool to ship it).
- **Writing.** The build copies (or hard-links, within one file system) each included archive into `out/licences/source/` and writes `source/manifest.json`: for each source its id, file name, URL, SHA-256, size, licence and the component ids it covers. `SOURCE.txt` and the disc's `NOTICE.txt` then say the source is included in `source/` beside the disc, name each file and its SHA-256, and keep the written offer as the fallback for anyone who receives the disc alone. When only some sources are included, the text says which are included and gives the pointer for the rest.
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
