# A fake remix-engine for the command line's tests: answers --version, schema, probe, explain, lock and doctor from fixtures.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
"""The fake engine. It is run as `python3 -P -m remix_engine`, like the real one, with `PYTHONPATH` set to its folder
(`REMIX_ENGINE` points at this folder's parent). WP-RMX-7 extends the same fake for the build commands."""
