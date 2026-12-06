# WP-RMX-19 part A — decision rows for the lead

Integrated into docs/decisions.md as RMX-180 and RMX-183 to RMX-185; the `welcome.tour` row is resolved by the newer base (RMX-181), the Windows 3.x shortcut row is superseded by RMX-182, and the `remove_links` row is folded into RMX-199.

Rows to append to `docs/decisions.md` once the lead has reserved ids with `scripts/next-id.sh`. Each row's id is `RMX-?` until then.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | The `quill-tryme` pattern leaves `[install]` out. OWNER DECISION: a public v86 remix and the test-only install answers \| `remix.distribution = "public"` kept, `computer_name` and `owner_name` left as a comment \| `patterns/quill-tryme.toml`; either exempt the `v86` target from the rule in WP-RMX-1's schema, or set `remix.distribution = "private"` | The schema refuses `install.*` on a `public` remix, and the brief asks for both. The page's guest name is not visible, and `public` decides the licence package's warnings, so it wins. |
| RMX-? | `welcome.tour = "menu"` stays in the pattern and is refused on the proxy kit | `explain` and `lock` stop with `key.unsupported` on a kit without `porchlight` until WP-RMX-1 accepts `menu` as a no-op with a warning (OPEN-QUESTIONS). The pattern test lets this one key through its "no refused key" check. |
| RMX-? | The Windows 3.x shortcut and "Sound test" are not in the pattern | The first waits for the installed path of `otvdmw.exe` (WP-RMX-9's frames); the second is dropped as the brief says. Swap: add a `[[shortcuts]]` row with `target = "C:\\Program Files\\otvdm\\otvdmw.exe"`. |
| RMX-? | `desktop.remove_links` names the kit's three stock links (`Afterglow Read Me`, `Command Prompt`, `Install ReactOS`) | QAGRR removed "Applications Manager", "Command Prompt" and "Read Me" from the old base; the fork's `base.json` `live_links` lists these three. Confirm on an installed desktop. |
| RMX-? | The pattern's files are 18 `files` rows and 3 `startup` rows as top-level inline arrays | It keeps the pattern under the brief's 120 lines; the arrays come before the first table because TOML requires it. `remix init` writes them the same way. |
| RMX-? | Placeholder files for the pattern are text, a 64 × 48 BMP and a copy of `quill-style`'s icon; the licence texts are the real ones | A 1024 × 768 BMP is 2.3 MB for nothing; Quill's script replaces every placeholder before a build. |
| RMX-? | `docs/quill.md` is `quill-contract/1`, written before the image exists | It states the target shape from INTERFACES.md and lists the 12 things the `v86` target still needs; nothing in it has been measured. `scripts/build-v86.sh` is not written in part A. |
