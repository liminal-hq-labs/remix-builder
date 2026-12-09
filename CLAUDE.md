# CLAUDE.md

A summary of [AGENTS.md](AGENTS.md), which is canonical. Keep the two in sync.

## What this is

Remix Builder is a Liminal HQ Labs experiment: the `remix` command line, a small native app on Lintel and the Python engine `remix-engine` (`engine/`) for making your own remix of Afterglow for ReactOS from the Afterglow Remaster's disc. `rl` (reactos-liminal) is retired: reference code to copy from, never edited. Experimental, so anything may change. The repository is public: nothing goes into it that should not be read by anyone. Behaviour lives in `SPEC.md`, decisions in `docs/decisions.md` (`RMX-n`), progress in `docs/progress.md`, work packages in `docs/work-packages.md`, briefs in `docs/briefs/` (the engine–Rust contract is `docs/briefs/engine/INTERFACES.md`). The plan's originals are in `~/Documents/Liminal HQ/Remix builder/` and are read-only.

## Rules to remember

- **Canadian English.** Real em dashes. Sentence case. No hard-wrapped markdown prose. Ship the result, not the journey: no "this PR" or reviewer names in code or docs.
- **Conventional Commits.** Body in markdown with bold labels and no headings, hard-wrapped, written to a file and committed with `git commit -F`. End with a `Co-Authored-By` trailer.
- **Git.** Topic branches, merge commits only, branches deleted on merge. Never push, tag, publish or dispatch workflows unless asked. Never `git add -A` or `git commit -a`. `PLAN.md` stays out of git.
- **Formatting.** Tabs everywhere except YAML. Rust uses rustfmt with hard tabs (`rustfmt.toml`), toolchain 1.98.0.
- **Two workspaces.** The root (`crates/*`) is what CI builds; `apps/remix-app` is its own workspace on Lintel by local path, built locally only, into the shared `target/` (RMX-1.2). Concurrent worktrees each get their own `CARGO_TARGET_DIR` under `/mnt/games/scratch/remix-builder/`, deleted on merge, and app builds use no debug info and no incremental cache (RMX-235); heavy scratch and `REMIX_WORK` go under `/mnt/games/scratch/remix-builder` (RMX-67). Prefer `cargo check`; disk is tight.
- **The engine.** Python 3.12+, standard library only, ruff (tabs) and pytest; run as `python3 -P -m remix_engine` with `PYTHONPATH` set to `engine/src` or `remix-engine.pyz` (RMX-68).
- **Architecture.** `remix-engine` is the engine and Rust never re-implements it; the app edits through `remix-model` and builds only by spawning `remix` (`check`, `lock`, `build`, `doctor`, `licences fetch`) and the desktop's opener (RMX-213); no UI in the crates; the licence checker is independent; no network without consent; write only in owned folders.
- **Decision ids.** `RMX-n`, reserved with `scripts/next-id.sh RMX COUNT OWNER` (fetch first); append rows at the end of `docs/decisions.md`. Owner calls are recorded as `OWNER DECISION: question | default taken | where to swap`.
- **Headers.** SPDX header on every source, script, YAML, TOML and SVG file: summary line, blank, "(c) Copyright 2026 Liminal HQ, Scott Morris", `SPDX-License-Identifier: Apache-2.0 OR MIT`.
- **CI.** One job per check; `CI result` is the one required check and a test keeps its `needs` complete. Shared images come from `liminal-hq/.github`, with one exception: this repository's own `ghcr.io/liminal-hq-labs/remix-builder-ci` (`docker/ci`, `docs/ci-image.md`), built on `ci-rust` and pinned by digest (RMX-261); a pin bump is publish, then pin. CI changes go through a pull request (RMX-287). Dependabot is off unless the project opts in.
- **Drive.** The app's `drive` feature (Lintel's drive interface and five named actions, `apps/remix-app/src/drive.rs`) is dev only: off in release, `scripts/check-no-drive.sh BINARY` fails a binary that holds it, no action starts a build, and a command is one of the app's own messages. `.mcp.json` registers `lintel-mcp`; GUI runs only headless or under `xvfb-run` (RMX-347 to RMX-349, `docs/drive.md`).
- **Docs.** Update `SPEC.md` and `docs/decisions.md` in the same change as the behaviour.

## Commands

```sh
bash scripts/check-headers.sh
bash scripts/check-banner.sh     # add --shots /tmp/shots for review frames
docker run --rm -v "$PWD:/workdir" davidanson/markdownlint-cli2:v0.17.2 "**/*.md"
python3 scripts/check-ids.py && python3 -m unittest discover -s scripts/tests
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo check --manifest-path apps/remix-app/Cargo.toml   # local only, needs ../lintel; --features drive for the drive build
bash scripts/check-no-drive.sh target/release/remix-builder
cd engine && ruff check . && ruff format --check . && (ulimit -v 4000000; timeout 600 python3 -m pytest -q)
```
