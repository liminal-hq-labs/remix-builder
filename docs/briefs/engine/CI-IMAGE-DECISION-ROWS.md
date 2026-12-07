# The repository's own CI image — decision rows for the lead

Integrated into docs/decisions.md as RMX-261 to RMX-266, in order; the last row is rewritten because the package came out public with the repository (RMX-266, RMX-286).

Rows to append to `docs/decisions.md` once ids are reserved.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | The repository owns its CI image, `ghcr.io/liminal-hq-labs/remix-builder-ci`, defined in `docker/ci/Dockerfile` and published by `.github/workflows/ci-image.yml` | No shared tier has the disc tools, and installing them on every run costs minutes and a network. The image is a thin layer on the shared `ci-rust` digest, so the shared rule ("a project image belongs here only when no shared tier covers it") is kept and this is its exception. OWNER DECISION: where the image lives \| in this repository, not a new tier in `liminal-hq/.github` \| move `docker/ci` and the workflow there. |
| RMX-? | The image is built for `linux/amd64` only and pushed as `:<full sha>` and `:main`; consumers pin the digest | Every job runs on `ubuntu-24.04` x86_64. Tags move, so `ci.yml` names the digest from the publish's step summary. A pull request builds and smoke-tests but never pushes. |
| RMX-? | The image installs Rust 1.98.0 over the base's 1.96.1 default | The base's default is older than `rust-toolchain.toml`, so every job downloaded 1.98.0. It costs about 650 MB of image and saves the download in five jobs. Swap: drop the `rustup` step in `docker/ci/Dockerfile` when the shared image catches up. |
| RMX-? | `ruff` 0.17.6, `pytest` 9.2.0 and `shellcheck` 0.10.0 are pinned in the image; apt tools take the Ubuntu 24.04 archive's versions | The engine's lint and test jobs stop running `pip install` on every run, and the shell job keeps the version it ran from `koalaman/shellcheck`. The shellcheck tarball is checked against a SHA-256. |
| RMX-? | The Hero banner, Workflows and Decision ids jobs stay on the runner | The banner drives the runner's Chrome, `actionlint` runs from its own digest-pinned image, and the ids job needs only the runner's Python. |
| RMX-? | The package is private because the repository is, and container jobs in `ci.yml` pull with `GITHUB_TOKEN` (`packages: read`) | A private repository's package cannot be public. OWNER DECISION: package visibility \| private, linked to the repository \| change it in the package settings and drop `credentials:` from the container jobs. |
