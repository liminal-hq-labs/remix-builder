# Progress output on standard error, so standard output stays for results. Adapted from reactos-liminal 52b7653 `log.py`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import sys
import time


def log(tag: str, message: str) -> None:
	print(f"[{tag} {time.strftime('%H:%M:%S')}] {message}", file=sys.stderr, flush=True)
