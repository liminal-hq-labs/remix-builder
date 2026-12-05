# Decisions

Each decision is numbered and stays here even when superseded, with a note on what replaced it. Open questions move here once they are answered. Ids are `RMX-n`, reserved in blocks under [docs/ids](ids) with `scripts/next-id.sh RMX COUNT OWNER`; a sub-decision is `RMX-n.m`. Rows are appended at the end.

| # | Decision | Choice | Why |
|---|---|---|---|
| RMX-1.1 | Where the remix builder lives (supersedes the placement in RMX-1) | Its own repository, `liminal-hq-labs/remix-builder`, private until the owner makes it public. `rl` in `liminal-hq-labs/reactos-liminal` stays the engine, and this repository pins an `rl` tag and commit. Everything else in RMX-1 stands: `rl` is the engine and all new code is Rust | Owner, 2026-12-05. The plan already named this as the swap ("when the app goes public or the toolkit dependency weighs on reactos-liminal's CI"); the app's toolkit is a local path dependency, which a separate repository keeps out of the engine's CI. The repository name is a one-line swap (`gh repo rename`) |
| RMX-51 | Licence | `Apache-2.0 OR MIT` | House licence, compatible with both ecosystems |
| RMX-52 | Dependency updates | No Dependabot configuration until the project opts in | Labs repositories stay quiet by default. See the [Labs charter](https://github.com/liminal-hq-labs/.github/blob/main/docs/labs-charter.md#dependabot-is-opt-in) |
