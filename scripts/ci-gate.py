#!/usr/bin/env python3
# Decides the result of the `CI result` job, the one check a ruleset requires, from the `needs` context of every job.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
#
# A job skipped by its own `if:` counts as passing to GitHub, so this gate fails on any needed job that is not `success`.
# Standard library only.
#
#   NEEDS_JSON='${{ toJSON(needs) }}' python3 scripts/ci-gate.py

import json
import os
import sys


def evaluate(needs):
	"""The problems found in a `needs` context ({job: {"result": ...}}); an empty list means pass."""
	problems = []
	if not needs:
		problems.append("no jobs are needed")
	for name, job in sorted(needs.items()):
		result = job.get("result")
		if result != "success":
			problems.append(f"{name} is {result}")
	return problems


def main():
	needs = json.loads(os.environ.get("NEEDS_JSON", "{}"))
	problems = evaluate(needs)
	for name, job in sorted(needs.items()):
		print(f"{name}: {job.get('result')}")
	if problems:
		print("CI result: failed", file=sys.stderr)
		for problem in problems:
			print(f"  {problem}", file=sys.stderr)
		return 1
	print("CI result: every needed job passed")
	return 0


if __name__ == "__main__":
	sys.exit(main())
