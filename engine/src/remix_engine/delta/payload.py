# `NAME.payload.json` (`remix-payload/1`, INTERFACES.md): what the remix changed on the disc, what the installed system holds because of
# it, the registry values it writes, the first-logon actions and what the live environment gets. A function of the build's inputs: no clock.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib

from . import firstlogon, hiveinf
from .plan import INSTALL_ROOT, Plan

SCHEMA = "remix-payload/1"


def disc_changes(base: dict[str, tuple[int, str]], now: dict[str, tuple[int, str]]) -> dict:
	"""The disc's files against the base's: `added`, `changed` (with `base_sha256`) and `removed`, each sorted by path."""
	added = [{"path": path, "sha256": now[path][1], "size": now[path][0]} for path in sorted(now, key=str.encode) if path not in base]
	changed = [
		{"path": path, "sha256": now[path][1], "size": now[path][0], "base_sha256": base[path][1]}
		for path in sorted(now, key=str.encode)
		if path in base and base[path][1] != now[path][1]
	]
	removed = [{"path": path} for path in sorted(base, key=str.encode) if path not in now]
	return {"added": added, "changed": changed, "removed": removed}


def trim_record(applied) -> dict:
	"""`install.trim`: what the remix leaves off the installed system, for the checks that prove it is not there."""
	return {
		"profile": applied.selection.profile,
		"groups": list(applied.selection.groups),
		"kept_addons": list(applied.selection.kept_addons),
		"removed": applied.removed,
		"absent": applied.absent,
		"replaced": [{"path": path, "sha256": hashlib.sha256(data).hexdigest()} for path, data in applied.files_installed()],
		"shortcuts_removed": [{"inf": item["inf"], "line": item["line"]} for item in applied.shortcuts_removed],
		"registry_removed": applied.registry_removed,
	}


def manifest(
	*,
	kit_json: dict,
	kit_sha256: str,
	title: str,
	remix_sha256: str,
	lock_sha256: str,
	plan: Plan,
	testcd_only: list[str],
	base_files: dict[str, tuple[int, str]],
	disc_files: dict[str, tuple[int, str]],
) -> dict:
	"""The payload manifest for the published disc. `plan` is the published plan (its `first_logon` is `None` when the remix needs no
	script); `testcd_only` is what only the test install CD's cabinet carries."""
	files = [
		{
			"path": item.path,
			"sha256": hashlib.sha256(item.data).hexdigest(),
			"size": len(item.data),
			"how": item.how,
			"component": item.component,
		}
		for item in sorted(plan.installed, key=lambda entry: entry.path.casefold())
	]
	first_logon = None
	if plan.script is not None:
		first_logon = {
			"script": f"{INSTALL_ROOT}/{firstlogon.FOLDER}/{firstlogon.SCRIPT}",
			"nonce_file": f"{INSTALL_ROOT}/{firstlogon.FOLDER}/{firstlogon.NONCE_FILE}",
			"actions": [{"id": action.id, "what": action.what} for action in plan.actions],
		}
	live_files = [
		{"path": path, "sha256": hashlib.sha256(data).hexdigest()} for path, data in sorted(plan.live_files, key=lambda item: item[0])
	]
	install = {
		"files": files,
		"registry": hiveinf.records(plan.ops),
		"first_logon": first_logon,
		"theme": plan.theme_value,
		"testcd_only": testcd_only,
	}
	if plan.trim is not None:
		# Present only when the remix trims, so a remix that does not trim keeps the manifest it had (a reader takes a missing key as null).
		install["trim"] = trim_record(plan.trim)
	return {
		"schema": SCHEMA,
		"base": {"kind": kit_json["kind"], "iso_sha256": kit_json["iso"]["sha256"], "kit_sha256": kit_sha256},
		"remix": {"title": title, "sha256": remix_sha256},
		"lock": {"sha256": lock_sha256},
		"disc": disc_changes(base_files, disc_files),
		"install": install,
		"live": {"files": live_files, "theme": plan.theme_value},
	}
