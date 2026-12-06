# The CI image

This repository builds and publishes its own CI image, `ghcr.io/liminal-hq-labs/remix-builder-ci`, because no shared tier covers the engine's disc tools. It starts from the shared `ghcr.io/liminal-hq/ci-rust` image, pinned by digest in `docker/ci/Dockerfile`, so it inherits Ubuntu 24.04, git, `gh`, `jq`, `cargo-nextest` and `cargo-deny`, and adds what the jobs used to install on every run.

## What is in it

| Tool | Version | Used by |
|---|---|---|
| Rust with `clippy` and `rustfmt` | 1.98.0 (the base's default is 1.96.1, and `rust-toolchain.toml` would make every job download 1.98.0) | Format, Clippy, Tests, CLI bundle |
| `python3`, `python3-venv`, `pip` | 3.12.3 | Tests (the fake engine), Engine lint, Engine tests, Engine package, CLI bundle |
| `ruff`, `pytest` in `/opt/venv`, first on `PATH` | 0.17.6, 9.2.0 | Engine lint, Engine tests |
| `xorriso`, `genisoimage` (also `mkisofs`), `gcab`, `cabextract`, `mtools`, `zstd` | Ubuntu 24.04 archive: 1.5.6, 1.1.11, 1.6, 1.11, 4.0.43, 1.5.5 | Engine tests, Engine package |
| `qemu-system-x86`, `qemu-utils` | 8.2.2, run without KVM | Engine tests |
| `shellcheck` | 0.10.0, checked against SHA-256 | Shell scripts |

It does not hold Schily `mkisofs` 3.02a09 (the engine's tests use whichever ISO writer is installed; goldens that need 3.02a09 are not run in CI), Chromium or the SVG tools (the Hero banner job uses the runner's Chrome), or `actionlint` (the Workflows job runs it from its own digest-pinned image). The image is about 3 GB; the base is 2.1 GB, and the second Rust toolchain is most of the rest.

## How it is built and published

`.github/workflows/ci-image.yml` builds `docker/ci/Dockerfile` for `linux/amd64` with a GitHub cache. A pull request that touches `docker/ci/**` or the workflow builds the image and runs the smoke test (the version of every tool above) but pushes nothing. A push to `main` that touches them, or a manual run, builds, smoke-tests and pushes `:<full commit sha>` and `:main`, then prints the digest in the run's step summary. Only that job holds `packages: write`.

Tags move; the digest does not. Pin by digest.

## Bump the pin

1. Change `docker/ci/Dockerfile` (a tool version, or the base digest from the shared [recommended pins](https://github.com/liminal-hq/.github/blob/main/docs/reference/recommended-image-pins.md)) and merge it. The pull request's run builds and smoke-tests it.
2. The run on `main` publishes the image. Copy the `Pin:` line from its step summary.
3. In a second change, set the `image:` digest in every container job of `.github/workflows/ci.yml` to it. Its pull request is then the proof that every job passes on the new image.

Publish and pin in two steps, because a job that names a digest that does not exist yet cannot run.

## Roll back

Set the `image:` digests in `ci.yml` back to the previous one (it is in the history of that file; the old image stays in GHCR until it is deleted). To undo a bad publish without a pin change, revert the Dockerfile change and let `main` publish again; nothing consumes the `:main` tag.

## Visibility

The repository is private, so the package is private. The first publish creates it as a private package under `liminal-hq-labs`; link it to this repository in the package's settings so the workflow's `GITHUB_TOKEN` can push, and so jobs can pull it. Container jobs in `ci.yml` log in with `credentials:` from `GITHUB_TOKEN` and take `packages: read`. Making the package public would remove the need for that, and is the owner's call to make once the repository is.
