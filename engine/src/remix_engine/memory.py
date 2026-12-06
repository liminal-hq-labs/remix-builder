# The memory cap: `--memory-max BYTES` sets the engine's soft `RLIMIT_AS`, which its tool children inherit. A child that must not carry the
# cap (QEMU, whose guest memory `-m` already bounds) is started with `lift_limit` as its `preexec_fn`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import argparse
import resource


def parse_bytes(text: str) -> int:
	"""A whole number of bytes above zero (`argparse` type)."""
	try:
		value = int(text)
	except ValueError:
		raise argparse.ArgumentTypeError(f"{text!r} is not a number of bytes") from None
	if value <= 0:
		raise argparse.ArgumentTypeError("the memory limit must be above zero")
	return value


_ORIGINAL: tuple[int, int] | None = None


def apply_limit(limit: int) -> None:
	"""Set the soft address-space limit to `limit` bytes, never above the hard limit; the hard limit is left alone."""
	global _ORIGINAL
	soft, hard = resource.getrlimit(resource.RLIMIT_AS)
	if _ORIGINAL is None:
		_ORIGINAL = (soft, hard)
	wanted = limit if hard == resource.RLIM_INFINITY else min(limit, hard)
	resource.setrlimit(resource.RLIMIT_AS, (wanted, hard))


def lift_limit() -> None:
	"""A `preexec_fn` for a child that must not carry the cap: the soft limit goes back to what it was before `apply_limit` (the hard
	limit when nothing was applied)."""
	soft, hard = resource.getrlimit(resource.RLIMIT_AS)
	original = _ORIGINAL[0] if _ORIGINAL else hard
	resource.setrlimit(resource.RLIMIT_AS, (hard if original == resource.RLIM_INFINITY else original, hard))
