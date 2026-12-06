# WP-RMX-18 — decision rows for the lead

Integrated into docs/decisions.md as RMX-91 to RMX-94; the first row (running without `-I`) is covered by RMX-68.

Rows to append to `docs/decisions.md` once the lead has reserved ids with `scripts/next-id.sh`. Each row's id is `RMX-?` until then.

| Id | Decision | Choice and why |
|---|---|---|
| RMX-? | The engine runs as `python3 -m remix_engine` from `engine/src`, and `-I` after install | Python's isolated mode (`-I`) drops the current folder from `sys.path`, so `python3 -I -m remix_engine` cannot find an uninstalled package. From a checkout the engine runs without `-I`; installed (`pip install ./engine`) or as the zipapp it runs with `-I`. The brief's finish line 1 and INTERFACES.md's "Runs as" line should say so. |
| RMX-? | `probe` classifies a fork disc without `AGLOGON.SCR` | FORK-DISC.md's rule lists `/reactos/system32/AGLOGON.SCR`, but the synthetic fixture holds no ReactOS binary and a disc built by a later fork commit may drop a saver. The rule used: publisher equal to `Liminal HQ Labs (unofficial ReactOS remaster)`, `README-AFTERGLOW.txt` and `AFTERGLOW-CHANGES.txt` at the root, and `Cabinet = reactos.cab` the only cabinet (or no readable `txtsetup.sif`). An `rl` marker (`i386/afterglow.cab`, `afterglow.inf` or `agreg.inf`) wins and gives `rl-disc`. |
| RMX-? | `safepaths.py` drops the golden-disk rules | The golden disk, its folder and the `images/` ownership belong to `rl`'s install flow, which the engine does not carry. Ownership is the marker `.remix-owned` (folders) or a sidecar `NAME.remix-owned` (files); the lock is `.NAME.remix-lock`; staging is `.NAME.remix-stage-*`. |
| RMX-? | CI uses `ubuntu-24.04` with `actions/setup-python`, not `ci-rust` | The shared `ci-rust` image is for the Rust jobs and is not known to carry Python 3.12 or the disc tools. `Engine lint` and `Engine tests` run on the runner with `setup-python` pinned by commit (v7.1.0) and `apt-get install` of the disc tools. |
| RMX-? | The `disc` pytest marker is deselected by default | `addopts = "-m 'not disc'"` in `engine/pyproject.toml`, so CI, which has no proxy disc, runs the rest. Run the marked tests with `python3 -m pytest -m disc`; `REMIX_PROXY_ISO` overrides the proxy's path. |
