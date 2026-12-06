# Using the bundle from Quill's workflow

**An example, until the owner publishes a bundle.** Nothing here has been released, and the URL, version and hash below are placeholders. The contract is `docs/quill.md` in the repository (`quill-contract/1`); this page shows only how a workflow would fetch and call the bundle.

Quill's try-me page boots `v86` disk parts, so its remix folder has `remix.target = "v86"` and the output it takes is `out/v86/`.

```yaml
# In a Quill workflow job on ubuntu-24.04. Pin the bundle by its SHA-256, the line in the release's SHA256SUMS.
env:
  REMIX_VERSION: 0.1.0
  REMIX_SHA256: 0000000000000000000000000000000000000000000000000000000000000000
  REMIX_WORK: /mnt/remix-work
steps:
  - name: Install the disc tools
    run: sudo apt-get install -y xorriso genisoimage gcab cabextract mtools qemu-system-x86 qemu-utils zstd

  - name: Fetch the remix builder
    run: |
      curl -fsSLO "https://example.invalid/remix-cli-${REMIX_VERSION}-x86_64-linux.tar.gz"
      echo "${REMIX_SHA256}  remix-cli-${REMIX_VERSION}-x86_64-linux.tar.gz" | sha256sum --check
      tar -xzf "remix-cli-${REMIX_VERSION}-x86_64-linux.tar.gz"
      echo "${PWD}/remix-cli-${REMIX_VERSION}-x86_64-linux/bin" >>"$GITHUB_PATH"

  - name: Check the runner
    run: remix --json doctor   # exit 3 means a tool or KVM is missing

  - name: Build the image
    run: |
      remix --dir site/try-reactos/remix lock
      remix --dir site/try-reactos/remix build --json | tee build-events.jsonl

  - name: Make the state and check it (Quill's own scripts)
    run: |
      site/try-reactos/qagrr/build-state.sh site/try-reactos/remix/out/v86
      site/try-reactos/qagrr/check-state.sh site/try-reactos/remix/out/v86
```

The bundle's file name, its `SHA256SUMS` line and `REQUIREMENTS.md` are the interface. Everything else in the tarball can change between versions.
