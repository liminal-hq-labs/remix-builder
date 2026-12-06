# Canonical JSON: UTF-8 text, keys sorted, two-space indent, one trailing newline. Every document the engine writes uses it.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
from pathlib import Path


def dumps(value, ascii_only: bool = False) -> str:
	"""The canonical text of `value`. `ascii_only` escapes every non-ASCII character, for the documents INTERFACES.md marks ASCII."""
	return json.dumps(value, indent=2, sort_keys=True, ensure_ascii=ascii_only) + "\n"


def dumps_bytes(value, ascii_only: bool = False) -> bytes:
	return dumps(value, ascii_only).encode("utf-8")


def write(path: Path, value, ascii_only: bool = False) -> None:
	Path(path).write_bytes(dumps_bytes(value, ascii_only))
