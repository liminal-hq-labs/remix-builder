# The Remix Builder CI image: the shared `ci-rust` image plus the engine's tools, so no job installs a tool per run.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# Published as ghcr.io/liminal-hq-labs/remix-builder-ci by .github/workflows/ci-image.yml. See docs/ci-image.md.
#
# Pins (a bump is a change to this file, and the digest in ci.yml follows the publish):
#   base        ghcr.io/liminal-hq/ci-rust, Ubuntu 24.04, Rust 1.96.1 as its default, cargo-nextest, cargo-deny, git, gh, jq
#   rust        1.98.0 with clippy and rustfmt, the `rust-toolchain.toml` pin, installed so no job downloads it
#   apt         the Ubuntu 24.04 archive's version at build time (python3 3.12.3, xorriso 1.5.6, genisoimage 1.1.11 which also
#               provides `mkisofs`, gcab 1.6, cabextract 1.11, mtools 4.0.43, zstd 1.5.5, qemu 8.2.2, xz-utils)
#   shellcheck  0.10.0, from the release tarball, checked against SHA-256 (the job it replaces ran koalaman/shellcheck:v0.10.0)
#   ruff        0.17.6, in /opt/venv
#   pytest      9.2.0, in /opt/venv
#
# Left out on purpose: Chromium and the SVG tools (the banner job uses the runner's Chrome), actionlint and hadolint (they run from
# their own images), and Schily `mkisofs` 3.02a09 (the engine's tests use whichever ISO writer is installed; goldens that need
# 3.02a09 are not run in CI).

FROM ghcr.io/liminal-hq/ci-rust@sha256:f12097be8cc22eb5145a46bc9f75b38a67fedd5833add4392e11ce85023e64df

ARG DEBIAN_FRONTEND=noninteractive
ARG SHELLCHECK_VERSION=0.10.0
ARG SHELLCHECK_SHA256=6c881ab0698e4e6ea235245f22832860544f17ba386442fe7e9d629f8cbedf87
ARG RUST_TOOLCHAIN=1.98.0
ARG RUFF_VERSION=0.17.6
ARG PYTEST_VERSION=9.2.0

LABEL org.opencontainers.image.title="remix-builder-ci" \
      org.opencontainers.image.description="CI image for Remix Builder: Rust 1.98.0, Python 3.12 and the disc tools" \
      org.opencontainers.image.source="https://github.com/liminal-hq-labs/remix-builder" \
      org.opencontainers.image.licenses="Apache-2.0 OR MIT" \
      org.opencontainers.image.vendor="Liminal HQ"

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

# qemu-system-x86 and qemu-utils run without KVM (the tests that need KVM carry the `qemu` marker and are not selected).
# hadolint ignore=DL3008
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
       python3 python3-venv python3-pip \
       xorriso genisoimage gcab cabextract mtools zstd \
       qemu-system-x86 qemu-utils \
       xz-utils \
    && rm -rf /var/lib/apt/lists/*

RUN curl --proto '=https' --tlsv1.2 -sSfL -o /tmp/shellcheck.tar.xz \
      "https://github.com/koalaman/shellcheck/releases/download/v${SHELLCHECK_VERSION}/shellcheck-v${SHELLCHECK_VERSION}.linux.x86_64.tar.xz" \
    && echo "${SHELLCHECK_SHA256}  /tmp/shellcheck.tar.xz" | sha256sum -c - \
    && tar -xJf /tmp/shellcheck.tar.xz -C /tmp \
    && install -m 755 "/tmp/shellcheck-v${SHELLCHECK_VERSION}/shellcheck" /usr/local/bin/shellcheck \
    && rm -rf /tmp/shellcheck*

# The base's default toolchain is older than this project's pin, and `rust-toolchain.toml` would make every job download 1.98.0.
RUN rustup toolchain install "${RUST_TOOLCHAIN}" --profile minimal --component clippy --component rustfmt \
    && rustup default "${RUST_TOOLCHAIN}"

# The engine's dev tools in a virtual environment first on PATH, so `python3 -m pip install` in a job is never needed.
RUN python3 -m venv /opt/venv \
    && /opt/venv/bin/pip install --no-cache-dir "ruff==${RUFF_VERSION}" "pytest==${PYTEST_VERSION}"
ENV PATH=/opt/venv/bin:${PATH}
