# `i386/remixreg.inf`: the hive INF text-mode Setup applies after the disc's own (`txtsetup.sif` `[HiveInfs.Install]`), holding every
# registry value the remix writes. UTF-16LE with a byte order mark and CRLF, like the disc's `registry.inf`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# The lines, in order: the keys of the schema that write values (desktop, mouse, typography, the welcome tour; a key at its default writes
# none), each `[[startup]]` row's `Run` value, the `OfferAddons` switch when the trim leaves an add-on group off and the kit has the fork's
# `addons-switch`, every `[registry] files` `.reg` converted, and, when the plan has a first-logon action, the `RunOnce` value that starts
# `REMIX.CMD`. `HKCU` lines reach `.DEFAULT`, which Setup saves as the Default User hive, so every new user starts with them.
from dataclasses import replace
from pathlib import Path

from .. import schema
from ..trim import resolve as trimresolve
from .regtoinf import REG_DWORD, REG_EXPAND_SZ, REG_SZ, RegOp, addreg_line, decode_reg, reg_ops

RUN_ONCE_KEY = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce"
RUN_ONCE_NAME = "RemixSetup"
# `cmd /c` as the old pipeline's proven RunOnce did; REG_EXPAND_SZ and a single `%` as the disc's own `registry.inf` stores such a path.
RUN_ONCE_COMMAND = "cmd /c %SystemRoot%\\Remix\\REMIX.CMD"
BOM = b"\xff\xfe"
ADDONS_SOURCE = "trim.addons"


def _op(write: dict) -> RegOp:
	value: str | int = int(write["data"], 0) if write["type"] == REG_DWORD else write["data"]
	return RegOp(write["root"], write["key"], write["name"], write["type"], value, write["source"])


def key_ops(resolved) -> list[RegOp]:
	"""The values the schema's scalar keys write at their resolved values, then one `Run` value for each `[[startup]]` row."""
	ops = []
	for spec in schema.SCALARS:
		if spec.regs:
			ops += [_op(write) for write in schema.registry_writes(spec.key, resolved.value(spec.key), resolved)]
	ops += [_op(write) for write in schema.registry_writes("startup", resolved.tables("startup"))]
	return ops


def file_ops(resolved) -> list[RegOp]:
	"""The operations of the remix's own `.reg` files, applied in the order the recipe lists them."""
	texts = {}
	for name in resolved.value("registry.files"):
		texts[name] = decode_reg((Path(resolved.folder) / name).read_bytes(), name)
	return reg_ops(texts)


def logon_ops(resolved) -> list[RegOp]:
	"""The operations of `[registry] logon_files`: written into the INF like the others and done again by the first-logon script, for the
	values and Run entries Setup writes after text-mode Setup has applied the INF."""
	texts = {}
	for name in resolved.value("registry.logon_files"):
		texts[name] = decode_reg((Path(resolved.folder) / name).read_bytes(), name)
	return [replace(op, at_logon=True) for op in reg_ops(texts)]


def run_once_op() -> RegOp:
	return RegOp("HKLM", RUN_ONCE_KEY, RUN_ONCE_NAME, REG_EXPAND_SZ, RUN_ONCE_COMMAND, "first-logon")


def addons_op() -> RegOp:
	"""`OfferAddons = 0`: the fork's Setup then skips an add-on whose installer the remix left off, without asking (SETUP-57, SETUP-58)."""
	return RegOp("HKLM", trimresolve.ADDONS_KEY, trimresolve.ADDONS_VALUE, REG_DWORD, 0, ADDONS_SOURCE)


def operations(resolved, first_logon: bool, addons_off: bool = False) -> list[RegOp]:
	"""Every operation `remixreg.inf` holds, in order. `addons_off` adds the `OfferAddons` switch after the keys' values."""
	return [
		*key_ops(resolved),
		*([addons_op()] if addons_off else []),
		*file_ops(resolved),
		*logon_ops(resolved),
		*([run_once_op()] if first_logon else []),
	]


def render(ops: list[RegOp]) -> bytes:
	"""The bytes of `remixreg.inf`. With no operations the `[AddReg]` section is empty, which Setup accepts."""
	lines = ["[Version]", 'Signature = "$Windows NT$"', "", "[AddReg]", *(addreg_line(op) for op in ops)]
	return BOM + ("\r\n".join(lines) + "\r\n").encode("utf-16-le")


def records(ops: list[RegOp]) -> list[dict]:
	"""The operations as the payload manifest's `install.registry` rows."""
	return [
		{"hive": op.hive, "root": op.root, "key": op.key, "name": op.name, "type": op.type, "data": op.data_text(), "source": op.source}
		| ({"at_logon": True} if op.at_logon else {})
		for op in ops
	]


__all__ = ["REG_SZ", "RUN_ONCE_COMMAND", "key_ops", "file_ops", "operations", "records", "render", "run_once_op"]
