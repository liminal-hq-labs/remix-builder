# CI gates and tests

The gates the plan sets. Today CI runs the checks in `AGENTS.md`; each gate below arrives with the work package that makes it possible. Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

| Gate | What it proves | Where |
|---|---|---|
| Schema drift | the committed `engine/schema/recipe-schema.json` equals `remix-engine schema --json` (RMX-71) | every pull request |
| Licence package golden | a synthetic base kit (a small fixture tree, no ReactOS binaries) plus each pattern gives a package byte-equal to `tests/golden/licences/<pattern>/`; update with `RMX_UPDATE_GOLDEN=1` | every pull request |
| Licence negative fixtures | one fixture per check code in 3.3, each must fail with that code; one per warning code in 3.4, each must warn and still build | every pull request |
| Packaged sources | a fixture catalogue served from a local test server: sizes before fetch, a bad SHA-256 rejected and deleted, an interrupted fetch resumed, `--offline` with a full cache never opens a socket, `source/manifest.json` and `SOURCE.txt` golden | every pull request |
| Byte-identical twice | each pattern built twice on the synthetic kit gives the same ISO, payload manifest and package bytes | every pull request (synthetic); the real published disc in the KVM build lane on dispatch |
| Identity remix | the `afterglow` pattern on the real published disc gives a disc whose files equal the base's except `CHANGES.txt` section 7 and the regenerated first-logon files | build lane |
| Folder parity | the app's scripted session and the CLI's journal replay give byte-identical folders | every pull request (headless) |
| Screenshot goldens | every screen at 100% and 200%, light and dark, `en-CA`, `en-XA` and `ar-XB`, through the toolkit's headless harness; plus the accessibility tree text dump | every pull request once the toolkit's harness exists |
| Keyboard walk | tab order and every shortcut in 4.5 reach their targets | every pull request |
| Test boot | `remix verify` on the `dark` pattern: installs, the first logon reports every action 0, the payload check passes, screenshots kept as artefacts (7 days, as RL-11.2) | build lane, dispatch only |
| Python suite | the 824 existing test functions still pass and none is removed | every pull request |
