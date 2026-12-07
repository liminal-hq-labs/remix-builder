# CI gates and tests

The gates the plan sets, and where each runs today. CI runs the checks in `AGENTS.md` on the root workspace and the engine on GitHub, most jobs in the repository's own image ([ci-image.md](ci-image.md)); `CI result` gathers them. The AppImage workflow runs on dispatch only and has never run. The app's tests run locally only, because CI has no Lintel (RMX-1.2), and nothing that needs the proxy disc or KVM runs in CI (RMX-94). Written from the remix builder plan of 2026-12-03 (`PLAN.md` in `~/Documents/Liminal HQ/Remix builder/`, which stays outside the repository); numbers such as 3.3 or §2.1 are the plan's sections, mapped in [README.md](README.md). This copy is the one to change.

| Gate | What it proves | Where |
|---|---|---|
| Schema drift | the committed `engine/schema/recipe-schema.json` equals `remix-engine schema --json` (RMX-71) | every pull request |
| Licence package golden | a synthetic base kit (a small fixture tree, no ReactOS binaries) plus each pattern gives a package byte-equal to `tests/golden/licences/<pattern>/`; update with `RMX_UPDATE_GOLDEN=1` | engine notice goldens (`engine/tests/golden/notices`) and `remix-licence`'s fixtures on every pull request; no per-pattern package golden yet |
| Licence negative fixtures | one fixture per check code in 3.3, each must fail with that code; one per warning code in 3.4, each must warn and still build | `remix-licence`'s fixtures, every pull request |
| Packaged sources | a fixture catalogue served from a local test server: sizes before fetch, a bad SHA-256 rejected and deleted, an interrupted fetch resumed, `--offline` with a full cache never opens a socket, `source/manifest.json` and `SOURCE.txt` golden | `remix-sources` tests against a local server, every pull request |
| Byte-identical twice | each pattern built twice on the synthetic kit gives the same ISO, payload manifest and package bytes | engine tests on the synthetic disc every pull request; the proxy disc locally (`-m disc`); no KVM build lane yet |
| Identity remix | the `afterglow` pattern on the real published disc gives a disc whose files equal the base's except `CHANGES.txt` section 7 and the regenerated first-logon files | locally, on the proxy disc; no build lane yet |
| Folder parity | the app's scripted session and the CLI's journal replay give byte-identical folders | the app's parity test, locally (needs Lintel and `REMIX_BIN`) |
| Screenshot goldens | every screen at 100% and 200%, light and dark, `en-CA`, `en-XA` and `ar-XB`, through the toolkit's headless harness; plus the accessibility tree text dump | the app's goldens, locally; 200 per cent drawn at 1920 px (RMX-226) |
| Keyboard walk | tab order and every shortcut in 4.5 reach their targets | the app's keyboard tests, locally |
| Test boot | `remix verify` on the `dark` pattern: installs, the first logon reports every action 0, the payload check passes, screenshots kept as artefacts (7 days, as RL-11.2) | locally with KVM (`remix verify`, the engine's `qemu` tests by hand); no build lane yet |
| Python suite | the engine's own suite (652 tests) passes and none is removed | every pull request, with the `disc` and `qemu` markers deselected |
