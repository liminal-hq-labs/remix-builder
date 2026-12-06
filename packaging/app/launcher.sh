#!/bin/sh
# Starts Remix Builder with its own `remix` and engine, wherever the tarball was unpacked.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# The app runs `remix` from `$REMIX_BIN`, else from the path. This puts the `remix` beside it first and leaves everything else as it
# was. `remix` finds `share/remix-builder/remix-engine.pyz` relative to itself.

here="$(cd "$(dirname "$0")" && pwd)" || exit 1
: "${REMIX_BIN:=$here/remix}"
export REMIX_BIN
exec "$here/../libexec/remix-builder/remix-builder" "$@"
