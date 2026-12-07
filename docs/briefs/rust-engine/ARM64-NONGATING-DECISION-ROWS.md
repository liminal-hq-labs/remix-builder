# ARM64-NONGATING decision rows

For the lead to append to `docs/decisions.md` (ids are for the lead to reserve with `scripts/next-id.sh`; none is used here). Columns follow the table in `docs/decisions.md`.

## Decision rows

| Id | Decision | Choice | Why |
|---|---|---|---|
| RMX-n1 | The macOS arm64 jobs run but do not gate | `Clippy (macOS arm64)`, `Tests (macOS arm64)`, `Build (macOS arm64)` and `Engine tests (macOS arm64)` are their own jobs (`clippy-macos-arm64`, `test-macos-arm64`, `build-macos-arm64`, `engine-tests-macos-arm64`), run on every pull request and are left out of `CI result`'s needs. `scripts/tests/test_ci_gate.py` lists them in `NOT_GATING` so the needs stay equal to the other jobs. OWNER DECISION: gate on Apple silicon; default: no; swap: add the four jobs to `needs` and empty `NOT_GATING` | The hosted arm64 runners often drop a job ("job was not acquired by Runner of type hosted"), and a cancelled job fails `CI result`. A matrix leg cannot be non-gating alone, since a cancelled leg cancels the whole job, so the arm64 legs left their matrices |
| RMX-n2 | The required macOS engine job runs on Intel | `Engine tests (macOS x86_64)` runs the engine suite on `macos-15-intel` and gates; `Engine tests (macOS arm64)` runs the same files and reports | The engine suite is Python and Homebrew tools, nothing arm64-specific, so the Intel host keeps a macOS engine check required |

## Not verified

- Whether the engine suite passes on `macos-15-intel`: see the pull request's checks.
- Whether a ruleset names the old check `Engine tests (macOS)`; the new names are `Engine tests (macOS x86_64)` and `Engine tests (macOS arm64)`.
