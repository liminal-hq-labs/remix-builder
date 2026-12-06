# WP-RMX-4b — Licence package checker

**Builder:** one Sonnet. **Estimate:** 2 builder-days. **Branch:** `feat/wp-rmx-4b-licence-checker`. **Runs beside:** WP-RMX-5 and WP-RMX-8. Read [README.md](README.md) first; its rules and "Crate APIs → `remix-licence`" are binding. Read [docs/licences.md](../../licences.md) whole: it is the specification of every check and warning.

## Finish line

- `remix-licence` implements every check in `docs/licences.md` "Checks that fail the build" (`LIC-TEXT`, `LIC-UNKNOWN`, `LIC-CREDIT`, `LIC-SOURCE`, `LIC-PACKAGED`, `LIC-MATCH`, `LIC-UNOFFICIAL`) as `check()`, and every warning in "Warnings" (`WARN-UNDECLARED`, `WARN-NO-SOURCE`, `WARN-CONTACT`, `WARN-NONCOMMERCIAL`, `WARN-LICENCE-UNKNOWN`, `WARN-MICROSOFT`) as `warnings()`, over a package folder, a disc tree listing and the recipe facts.
- It is a library only; the `remix licences check` command is WP-RMX-17's and the build's check is WP-RMX-7's.
- It shares no code with the engine and depends on no other workspace crate (RMX-35). It reads only the files it is given.
- `known-licences.toml` (RMX-12) lists the SPDX identifiers the tool has texts for (GPL-2.0, GPL-2.0-or-later, GPL-3.0, LGPL-2.1, LGPL-2.1-or-later, LGPL-3.0, MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, MPL-2.0, OFL-1.1, CC0-1.0, CC-BY-4.0, CC-BY-SA-4.0) and which are copyleft (for `WARN-NO-SOURCE`).
- The inventory it reads is INTERFACES.md's `inventory.json` ([../engine/INTERFACES.md](../engine/INTERFACES.md)), written by the engine (WP-RMX-4a); the package's files are INTERFACES.md "The licence package". Write the types to match; a difference is a bug here, not there.
- `SPEC.md` "The licence package" and `docs/licences.md` updated where they differ; a decision row for the Microsoft detection rule.

## Owns

`crates/remix-licence/**`, `tests/fixtures/licences/**` (create at the repository root).

## Must not touch

Other crates, `engine/`, `apps/`, `errors/catalogue.toml` (the codes `licence.failed` and `licence.package` are already there from WP-RMX-5).

## Interfaces

README "Crate APIs → `remix-licence`", plus the inventory it reads (`inventory.json`, INTERFACES.md, copied here):

```json
{
  "schema": 1,
  "from": "checkout",
  "components": [
    {"id": "reactos", "name": "ReactOS 0.4.16", "origin": "reactos", "version": "0.4.16-release 822e8647", "licence": "GPL-2.0-or-later", "licence_texts": ["COPYING", "COPYING.LIB", "COPYING3", "COPYING3.LIB", "COPYING.ARM"], "copyright": "ReactOS Team and contributors", "source": "https://github.com/reactos/reactos/tree/822e8647792a2c43f033e3e00ed273d59f163c7b", "paths": ["i386/**", "reactos/**", "loader/**"], "credits": [], "declared": true}
  ],
  "files": [{"path": "reactos/system32/AGLOGON.SCR", "component": "afterglow-savers"}],
  "undeclared": []
}
```

- `origin` is one of `reactos`, `wine`, `winevdm`, `wine-gecko`, `droid`, `afterglow-fork`, `afterglow-themes`, `afterglow-savers`, `afterglow-porchlight`, `afterfetch`, `afterglow-ui-font`, `remix`. A component whose `origin` is `remix` is the user's (warnings only); every other is the tool's (failures). `declared` is `false` for a user component without a licence.
- `paths` are globs over disc paths and installed paths (`C:/ReactOS/...`), case kept in the data and matched without regard to case (ISO 9660 and FAT ignore it); `files` lists only paths more than one glob would match, to say which wins. Every disc file in `disc-tree.json` and every file in the kit's `cab-tree.json` must resolve to exactly one component (`LIC-UNKNOWN` names the file and the zero or two components).
- `licence` is an SPDX expression, free text, or `undeclared`. Parse expressions with the `spdx` crate in lax mode; a free-text licence is never a failure, only `WARN-LICENCE-UNKNOWN` for a user component.
- The disc tree listing is the kit's `disc-tree.json`: `{"schema":1,"files":[{"path":"…","size":0,"sha256":"<hex>"}]}`; `cab-tree.json` is `{"schema":1,"cabinet":"i386/reactos.cab","sha256":"…","files":[{"name","dir_id","dir","size","sha256"}]}`. `PackageInput.cab_tree` names it.
- `disc_notices` is a folder holding the disc's `README-AFTERGLOW.txt`, `AFTERGLOW-CHANGES.txt` and `LICENSES/` as extracted from the disc; `LIC-MATCH` compares them byte for byte with the package's copies, then verifies `SHA256SUMS`.
- `LIC-UNOFFICIAL` looks for the exact sentence "not made, endorsed or supported by the ReactOS Project" and for "not legal advice" in `REMIX-README.txt`. There is no `NOTICE.txt` or `README.txt` in a fork-base package (RMX-74).
- `WARN-NONCOMMERCIAL` can fire only on a user component (an `-NC` licence while `remix.distribution` is `commercial`): the fork disc carries no stock non-commercial wallpaper.
- `WARN-MICROSOFT`: a user file that is a PE whose version resource's `CompanyName` contains "Microsoft" (parse with `pelite` or a small reader of the resource directory; never execute or load), or whose lower-case name is in a list of Microsoft redistributables kept in `crates/remix-licence/microsoft-names.txt` (start with the VC runtime, MFC, `d3dx9_*`, `xinput*`, `msvbvm60.dll`, `comctl32.ocx`).

## Tests

- One negative fixture per check code under `tests/fixtures/licences/fail-<code>/`, each failing with exactly that code and naming the subject; one per warning code under `warn-<code>/`, each warning and producing no failure.
- A passing synthetic package (`tests/fixtures/licences/good/`, no ReactOS binaries: small text files standing in for the disc) with a golden of `Report` as JSON.
- Expression parsing: `GPL-2.0-or-later WITH …`, `Apache-2.0 OR MIT`, a `LicenseRef-` with and without a text.
- A tiny PE fixture (build it in the test from bytes, do not commit a Microsoft binary) with `CompanyName` "Microsoft Corporation".

## Budgets

Checking a 1,300-file disc listing against a 15-component inventory in under 1 s (a test that generates the listing and asserts the time with a generous ceiling; report the measured figure). Use a compiled glob set (`globset`), not a loop of regular expressions.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-4b/`: the `Report` JSON for the good fixture and three failing ones; the timing line. Not verified: any package the real engine writes (until WP-RMX-3 lands); legal correctness of anything.
