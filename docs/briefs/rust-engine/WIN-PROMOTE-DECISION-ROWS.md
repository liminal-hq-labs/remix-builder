# WIN-PROMOTE decision rows

For the lead to append to `docs/decisions.md` (ids are for the lead to reserve with `scripts/next-id.sh`; none is used here). Columns follow the table in `docs/decisions.md`.

## Decision rows

| Id | Decision | Choice | Why |
|---|---|---|---|
| RMX-n1 | No file is open in the stage when it is renamed | The reporter's `build.log` and `build.events.jsonl` (and `verify.*`) are released before `StagedOut::promote` and opened again in append mode in `out/` afterwards, so the last lines still land in the same files | Windows refuses to rename a folder with a file open inside it (os error 5); `Reporter::close` only ended the current stage and never closed the files |
| RMX-n2 | `StagedOut` retries a refused rename on Windows | Each rename in `promote` and `recover` is tried up to 8 times on Windows, pausing 50 ms longer each time (about 1.4 s in all), only for os errors 5, 32 and 33. Other hosts try once. A hold that does not end still fails with the same error | A scanner or indexer can hold a file for a few milliseconds after a write; the bound keeps a real hold from hanging the build |

## Not verified

- A child whose working folder is the stage is not tested: `remix` starts the engine in the remix folder, never in the stage, and no portable way to build the case was found.
