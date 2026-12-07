# First CI run fixes — decision rows for the lead

Integrated into docs/decisions.md as RMX-258 and RMX-259, in order; RMX-260 adds the third fix (the address-space limit test) and RMX-261 supersedes the second.

Rows to append to `docs/decisions.md` once ids are reserved.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | The test fixture disc is written with whichever ISO writer is installed | The helper passed cdrtools-only options (`-eltorito-platform`, `-eltorito-boot`, `-duplicates-once`) to `mkisofs`, which is genisoimage 1.1.11 on Ubuntu 24.04 and rejects them. The engine's own writer already chose flags per writer and needed no change. Output may differ between writers; goldens and pinned hashes are made with `mkisofs` 3.02a09 (`docs/engine.md`). |
| RMX-? | The Tests job installs `python3` with apt in the `ci-rust` container | The image has no python3, and the CLI's tests run the Python fake engine. It is a root container job on Ubuntu 24.04 (Python 3.12), so apt is simplest; `actions/setup-python` would fetch a runner-linked build. The tests need no disc tools. Swap: the step "Install Python" in `.github/workflows/ci.yml`. |
