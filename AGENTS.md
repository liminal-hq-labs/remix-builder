# AGENTS.md

## Table of contents

- [Project status](#project-status)
- [Spelling and writing](#spelling-and-writing)
- [Markdown formatting](#markdown-formatting)
- [Authoring voice](#authoring-voice)
- [Commit messages](#commit-messages)
- [Pull requests](#pull-requests)
- [Git workflow](#git-workflow)
- [Local tooling](#local-tooling)
- [Licence headers](#licence-headers)
- [Architecture rules](#architecture-rules)
- [Testing](#testing)
- [Documentation](#documentation)
- [Repository layout](#repository-layout)

## Project status

Remix Builder is a [Liminal HQ Labs](https://github.com/liminal-hq-labs) experiment: the `remix` command line and a small native app, on the Lintel toolkit, for making your own remix of Afterglow for ReactOS. It is **experimental**, so interfaces, file formats and behaviour may change between any two commits. `SPEC.md` is the source of truth for behaviour, and `docs/decisions.md` records why. The [Labs charter](https://github.com/liminal-hq-labs/.github/blob/main/docs/labs-charter.md) covers what that status means and how a project graduates.

The repository is the memory: `SPEC.md` (behaviour), `docs/decisions.md` (`RMX-n`, reserved in `docs/ids`), `docs/progress.md` (phase log, newest first), `docs/work-packages.md` (who owns what) and one doc per topic. A fresh agent resumes from these alone. The plan they were written from lives outside the repository, in `~/Documents/Liminal HQ/Remix builder/` (`PLAN.md`, `OWNER DECISIONS.md`, `SCREENS.md`); those files are read-only inputs, and the repository's copies win.

## Spelling and writing

**REQUIREMENT:** Use **Canadian English** in UI strings, comments, commit messages, pull request text and documentation: `colour`, `centre`, `behaviour`, `cancelled`, `licence` (noun) and `license` (verb), and `-ize` endings such as `customize`. Keep American spellings where an API, crate, CSS property or protocol requires them (`color`, `background-color`).

- Use a real em dash (`—`) in prose, never `--`. A command-line flag such as `--check` is not prose.
- Sentence case in the UI and in headings. Title Case for window titles.
- Write tight. No padding, no restating the heading.

## Markdown formatting

**REQUIREMENT:** Do not hard-wrap markdown prose. Write each paragraph or bullet as one line and let the renderer reflow it. This applies to `README.md`, `SPEC.md`, `docs/` and pull request descriptions. Commit message bodies are the one exception: hard-wrap them at roughly 72 characters. Code comments wrap normally.

## Authoring voice

**REQUIREMENT:** Ship the result, not how it was arrived at. Write comments, identifiers, docs and pull request text as the author of the artifact, for the person who meets it later.

- No "this PR", reviewer names or commit hashes in comments or docs. State the fact or the reasoning directly.
- When a comment has been edited more than once, rewrite it as one clean explanation.
- Commit messages and a pull request's `## Test plan` are the exceptions: they are the right place to record why a change happened and how it was checked.

## Commit messages

**Format:** Conventional Commits (`feat`, `fix`, `docs`, `test`, `ci`, `build`, `chore`, `refactor`, `perf`, `style`), with an optional scope.

- The body explains what and why, not how. Use markdown with **bold labels** and no headings. Hard-wrap.
- Backtick every code-level reference (identifiers, paths, config keys, flags, crate names). User-facing strings use quotes.
- End with a `Co-Authored-By:` trailer for the model that wrote the change.
- Write the message to a file with a single-quoted heredoc and commit with `git commit -F <file>`, so backticks and `$()` are not expanded. Check the result with `git log -1 --pretty=fuller`.

## Pull requests

- **Title:** capitalized, imperative, about 70 characters, no Conventional Commit prefix, outcome-focused.
- **Body:** `## Summary` with flat bullets that open with a **bold lead-in**, then `## Test plan` with `- [x]` or `- [ ]` items naming the commands run. Finish with what was not verified.
- **Labels:** one of `enhancement`, `bug`, `documentation`, `testing`, `ci`, `build`, `chore`, plus scope labels where useful.
- Fix a bug with a test that fails before the fix, and state exactly what was and was not run.

## Git workflow

- `main` is the default branch. Work on topic branches (`feat/`, `fix/issue-<n>-…`, `docs/`, `chore/`, `ci/`, `build/`). Never commit to `main`.
- **Merge commits only.** No squash and no rebase merges. Branches are deleted on merge.
- **Never** push, tag, publish or dispatch workflows unless asked.
- **Never** run `git add -A` or `git commit -a`, because checkouts may be shared. Stage explicit paths.
- Prefer the `gh` CLI for GitHub work.
- Planning files such as `PLAN.md` stay out of git.

## Local tooling

- **Editor settings:** `.editorconfig` is authoritative: tabs everywhere except YAML, which uses spaces.
- **Rust**, if the project uses it, is formatted with rustfmt using hard tabs (`rustfmt.toml`). Strictness comes from CI: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` and the test suite.
- **Shared CI images** come from [`liminal-hq/.github`](https://github.com/liminal-hq/.github) (`ci-rust`, `ci-web`, `tauri-ci-desktop` and others). Pick the leanest tier that fits and pin it by digest. A project image belongs here only when no shared tier covers it.
- **Dependabot** is off. Add `.github/dependabot.yml` only when the project opts in (see `docs/new-project.md`).

- **Toolchain:** Rust 1.98.0 (`rust-toolchain.toml`), edition 2024, the same pin as Lintel and `rl`'s `tools/afterfetch`. CI runs in the shared `ci-rust` image, pinned by digest.
- **Two workspaces.** The root workspace (`crates/*`) is what CI builds. The app, `apps/remix-app`, is its own workspace, excluded from the root, because it depends on Lintel by a local path (`../../../lintel`) that CI does not have, and Lintel's winit patch only applies at a workspace root (RMX-1.2). Build it with `cargo check --manifest-path apps/remix-app/Cargo.toml` on a machine with Lintel cloned beside this repository.
- **One target folder.** Both workspaces build into `target/` at the repository root (`apps/remix-app/.cargo/config.toml` points there), so a local build of the app does not make a second copy of the shared dependencies. Prefer `cargo check` to `cargo build`; disk is tight on the build machines.
- **The engine** is `rl` from [reactos-liminal](https://github.com/liminal-hq-labs/reactos-liminal) at the tag and commit in `engine.toml`. Never edit `rl` from here: engine changes are that repository's pull requests (the Python work packages in `docs/work-packages.md`).

## Licence headers

Every source, script, YAML, TOML and SVG file starts with a one-line summary, a blank comment line and the copyright block:

```rust
// One-line summary of the file.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT
```

Use `#` comments for shell, YAML, TOML and Dockerfiles, and an XML comment for SVG and `.ui` files. Markdown, JSON and lockfiles don't need one. `scripts/check-headers.sh` enforces it. The project is licensed `Apache-2.0 OR MIT`.

## Architecture rules

- **SPEC first.** A change to behaviour, interfaces, settings or defaults updates `SPEC.md` in the same change.
- **`rl` is the engine.** Rust never re-implements recipe resolution, locks, cabinets, the first-logon script or ISO writing. It reads `rl schema --json`, calls `rl explain`, `rl lock` and `rl remix-iso`, and reads their JSON (RMX-2).
- **The folder is the interface.** The app edits a remix folder through `remix-model`, the same library the CLI uses, and journals each edit as a `remix` command; the app never builds in-process and never runs QEMU or `rl` itself, only `remix build` and `remix verify` as child processes (RMX-8, PLAN §4.4).
- **No UI in the crates.** `remix-model`, `remix-cli`, `remix-licence` and `remix-preview` have no toolkit dependency, so they build on every host and survive a toolkit change (RMX-27).
- **The checker is independent.** `remix-licence` checks the package `rl` writes without sharing its code, so the generator cannot mark its own homework (RMX-35).
- **No network surprises.** Nothing connects at start; every download is shown with its size and asked for first; `--offline` never opens a socket (RMX-23).
- **Owned folders only.** `remix` writes only inside a folder that holds `.remix/owned` or an empty folder it then marks (SPEC "Safety").

## Testing

- `bash scripts/check-headers.sh` — SPDX headers
- `bash scripts/check-banner.sh` — hero banner rules and text fit (needs `xmllint`, `rsvg-convert`, `python3` and Chromium; `--shots DIR` writes frames to look at)
- `docker run --rm -v "$PWD:/workdir" davidanson/markdownlint-cli2:v0.17.2 "**/*.md"` — markdown
- `docker run --rm -v "$PWD:/mnt" -w /mnt koalaman/shellcheck:stable scripts/*.sh` — shell scripts
- `python3 scripts/check-ids.py` and `python3 -m unittest discover -s scripts/tests` — decision ids and the CI gate
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` — the root workspace
- `cargo check --manifest-path apps/remix-app/Cargo.toml` — the app, locally only (needs Lintel beside this repository)
- `docker run --rm -v "$PWD:/repo" -w /repo rhysd/actionlint` — workflows

State exactly what was and was not run when reporting results.

## Documentation

- Update `SPEC.md` when behaviour changes, and add or amend a `docs/decisions.md` entry when a decision is made. A change that alters behaviour without touching the doc that describes it is incomplete.
- `README.md` is for people who want to use or understand the project: short, scannable, no padding. Keep architecture and history out of it, and keep the `> **Status:**` line honest.
- `CLAUDE.md` is a summary of this file. Keep them in sync.
- **Decision ids.** `RMX-n`, sub-decisions `RMX-n.m`. Reserve a block with `scripts/next-id.sh RMX COUNT OWNER` before writing a plan (it writes a file in `docs/ids` and counts other branches' blocks, so `git fetch` first). `docs/decisions.md` merges as a union, so append rows at the end.
- **Owner decisions.** When a call is the owner's, take a default, make it a one-line swap and record it as `OWNER DECISION: question | default taken | where to swap` in `docs/decisions.md` and the progress entry.
- **Evidence** (screenshots, recordings, built folders) goes to `~/Documents/Liminal HQ/Remix builder/<package>/`, with a note on what each shows and does not verify.

## Repository layout

```text
README.md SPEC.md AGENTS.md CLAUDE.md LICENSE-APACHE LICENSE-MIT
.editorconfig .markdownlint.jsonc .gitignore .gitattributes rustfmt.toml rust-toolchain.toml
Cargo.toml Cargo.lock engine.toml
crates/
  remix-model/     the remix folder, its layout and the recipe types
  remix-cli/       the `remix` binary
  remix-licence/   the independent licence-package checker
  remix-preview/   the desktop mock, wallpaper conversion and icon frames
apps/remix-app/    the Lintel app, its own workspace (not built by CI)
assets/            hero banner
docs/              specification topics, decisions, ids, progress, work packages
scripts/           header, banner and id checks, the CI gate
.github/           CI workflow, issue and pull request templates, release notes configuration
```
