# The Remix Builder engine: reads, rewrites and verifies Afterglow discs. Standard library only.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

# `scripts/build-engine.sh` writes `_build.py` into the zipapp with the version, the commit and the tested tools. A checkout has
# none, so these are the fallback.
try:
	from ._build import COMMIT, TOOLS, VERSION
except ImportError:
	COMMIT = "unknown"
	TOOLS = None
	VERSION = "0.1.0"

__version__ = VERSION

VERSION_LINE = f"remix-engine {VERSION} ({COMMIT})"
