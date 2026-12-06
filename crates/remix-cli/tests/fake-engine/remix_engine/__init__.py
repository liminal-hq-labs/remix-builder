# A fake remix-engine for the command line's tests: answers the small commands from fixtures and plays scenarios for the build commands.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""The fake engine. It is run as `python3 -P -m remix_engine`, like the real one, with `PYTHONPATH` set to its folder
(`REMIX_ENGINE` points at this folder's parent).

`FAKE_ENGINE_SCENARIO` names a JSON file that scripts it: `{"doctor": {"kvm": false, "missing": ["gcab"]}, "kit": PATH,
"fixture": PACKAGE_DIR, "commands": {"remix-iso": STEPS, "remix-verify": STEPS, "remix-image": STEPS, "kit": STEPS}}`. A command
without steps does what a clean run does. Each step is an object with an `op` and an optional `delay` in seconds:
`default` (the clean run; `skip` names ops to leave out), `event` (an event line, `stamp` adds the time it was written),
`raw` (any line), `write` (a file below `--out`, from `text` or `copy_from`), `fixture` (the engine's licence files, from the
package named above; `omit` leaves some out), `artefact`, `done`, `sleep`, `term` (`mode` `ignore`, `honour` or `default`),
`spawn` (an unrelated `sleep` in the engine's process group, its PID written to `pidfile`), `touch` (a file the test waits
for), `stderr`, `hang` and `exit` (ends the process with `code`)."""
