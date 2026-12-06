# WP-RMX-4b — Licence package checker

**Builder:** one Sonnet. **Estimate:** 2 builder-days. **Branch:** `feat/wp-rmx-4b-licence-checker`. **Runs beside:** WP-RMX-5 and WP-RMX-8. Read [README.md](README.md) first; its rules and "Crate APIs → `remix-licence`" are binding. Read [docs/licences.md](../../licences.md) whole: it is the specification of every check and warning.

## Finish line

- `remix-licence` implements every check in `docs/licences.md` "Checks that fail the build" (`LIC-TEXT`, `LIC-UNKNOWN`, `LIC-CREDIT`, `LIC-SOURCE`, `LIC-PACKAGED`, `LIC-MATCH`, `LIC-UNOFFICIAL`) as `check()`, and every warning in "Warnings" (`WARN-UNDECLARED`, `WARN-NO-SOURCE`, `WARN-CONTACT`, `WARN-NONCOMMERCIAL`, `WARN-LICENCE-UNKNOWN`, `WARN-MICROSOFT`) as `warnings()`, over a package folder, a disc tree listing and the recipe facts.
- It is a library only; the `remix licences check` command is WP-RMX-17's and the build's check is WP-RMX-7's.
- It shares no code with the engine and depends on no other workspace crate (RMX-35). It reads only the files it is given.
- `known-licences.toml` (RMX-12) lists the SPDX identifiers the tool has texts for (GPL-2.0, GPL-2.0-or-later, GPL-3.0, LGPL-2.1, LGPL-2.1-or-later, LGPL-3.0, MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, MPL-2.0, OFL-1.1, CC0-1.0, CC-BY-4.0, CC-BY-SA-4.0) and which are copyleft (for `WARN-NO-SOURCE`).
- The inventory format the checker reads is written down as `crates/remix-licence/inventory.schema.json` (JSON Schema) and in `docs/licences.md`, because the engine that writes it does not exist yet; **it is a proposal the engine planner must match** (listed in OPEN-QUESTIONS).
- `SPEC.md` "The licence package" and `docs/licences.md` updated; decision rows for the inventory format and the Microsoft detection rule.

## Owns

`crates/remix-licence/**`, `tests/fixtures/licences/**` (create at the repository root).

## Must not touch

Other crates, `engine/`, `apps/`, `errors/catalogue.toml` (the codes `licence.failed` and `licence.package` are already there from WP-RMX-5).

## Interfaces

README "Crate APIs → `remix-licence`", plus the inventory it reads (`inventory.json`, UTF-8):

```json
{
	"v": 1,
	"base": {"kind": "remaster", "iso_sha256": "<hex>"},
	"texts": [{"file": "GPL-2.0.txt", "sha256": "<hex>"}],
	"components": [
		{"id": "reactos", "name": "ReactOS", "origin": "reactos", "version": "0.4.16", "licence": "GPL-2.0-or-later", "licence_texts": ["GPL-2.0.txt"], "copyright": "ReactOS contributors", "source": "https://github.com/reactos/reactos/tree/822e8647", "paths": ["reactos/system32/**", "i386/**"], "credits": [], "shipped_by": "tool"},
		{"id": "my-photos", "name": "My photos", "origin": "remix", "licence": "CC-BY-4.0", "licence_texts": [], "copyright": "2026 Scott Morris", "source": null, "source_note": null, "paths": ["reactos/web/wallpaper/lake.bmp"], "credits": [], "shipped_by": "user"}
	],
	"files": [{"path": "reactos/web/wallpaper/lake.bmp", "component": "my-photos", "sha256": "<hex>", "size": 0, "shipped_by": "user"}],
	"wallpapers": [{"path": "reactos/web/wallpaper/dusk.bmp", "name": "Dusk", "author": "Liminal HQ", "licence": "Apache-2.0 OR MIT", "component": "afterglow", "non_commercial": false}]
}
```

- `paths` are glob patterns over disc paths (lower-case, forward slashes); a disc file must be covered by exactly one tool-shipped component (`LIC-UNKNOWN` names the file and the zero or two components).
- `licence` is an SPDX expression, free text, or `undeclared`. Parse expressions with the `spdx` crate in lax mode; a free-text licence is never a failure, only `WARN-LICENCE-UNKNOWN` for a user component.
- The disc tree listing is the kit's `disc-tree.json`: `{"v":1,"files":[{"path":"…","size":0,"sha256":"<hex>"}]}`.
- `disc_notices` is a folder holding the disc's `NOTICE.txt`, `CHANGES.txt` and `LICENSES/` as extracted by the engine; `LIC-MATCH` compares them byte for byte with the package's, then verifies `SHA256SUMS`.
- `LIC-UNOFFICIAL` looks for the exact sentence "not made, endorsed or supported by the ReactOS Project" in `NOTICE.txt` and `README.txt`, and for `NOT_LEGAL_ADVICE` in `README.txt`.
- `WARN-MICROSOFT`: a user file that is a PE whose version resource's `CompanyName` contains "Microsoft" (parse with `pelite` or a small reader of the resource directory; never execute or load), or whose lower-case name is in a list of Microsoft redistributables kept in `crates/remix-licence/microsoft-names.txt` (start with the VC runtime, MFC, `d3dx9_*`, `xinput*`, `msvbvm60.dll`, `comctl32.ocx`).

## Tests

- One negative fixture per check code under `tests/fixtures/licences/fail-<code>/`, each failing with exactly that code and naming the subject; one per warning code under `warn-<code>/`, each warning and producing no failure.
- A passing synthetic package (`tests/fixtures/licences/good/`, no ReactOS binaries: small text files standing in for the disc) with a golden of `Report` as JSON.
- Expression parsing: `GPL-2.0-or-later WITH …`, `Apache-2.0 OR MIT`, a `LicenseRef-` with and without a text.
- A tiny PE fixture (build it in the test from bytes, do not commit a Microsoft binary) with `CompanyName` "Microsoft Corporation".

## Budgets

Checking a 1,300-file disc listing against a 15-component inventory in under 1 s (a test that generates the listing and asserts the time with a generous ceiling; report the measured figure). Use a compiled glob set (`globset`), not a loop of regular expressions.

## Evidence

`~/Documents/Liminal HQ/Remix builder/WP-RMX-4b/`: the `Report` JSON for the good fixture and three failing ones; the timing line. Not verified: any package the real engine writes (it does not exist yet); legal correctness of anything.
