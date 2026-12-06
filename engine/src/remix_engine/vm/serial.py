# The first-logon log as the guest's serial port carries it (INTERFACES.md, "The first-logon log"): `remix: start NONCE`,
# `remix: status ACTION NONCE RC` and `remix: done NONCE`, found anywhere in the text, since a kernel message may share the line.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import re
from dataclasses import dataclass, field

START = re.compile(r"remix: start ([0-9A-Za-z]+)")
STATUS = re.compile(r"remix: status (\S+) ([0-9A-Za-z]+) (\d+)")
DONE = re.compile(r"remix: done ([0-9A-Za-z]+)")


@dataclass
class LogonLog:
	"""What a serial log says about the first logon, in the order it said it."""

	started: list[str] = field(default_factory=list)  # the nonce of each `start` line
	statuses: list[tuple[str, str, int]] = field(default_factory=list)  # (action id, nonce, rc)
	done: list[str] = field(default_factory=list)  # the nonce of each `done` line

	@property
	def nonces(self) -> set[str]:
		return {*self.started, *self.done, *(nonce for _, nonce, _ in self.statuses)}

	@property
	def actions(self) -> list[dict]:
		"""The report's `first_logon.actions`: each action's id and exit code, the last word for an id that appears twice."""
		last: dict[str, int] = {}
		for identifier, _nonce, rc in self.statuses:
			last[identifier] = rc
		return [{"id": identifier, "rc": rc} for identifier, rc in last.items()]


def parse(text: str) -> LogonLog:
	log = LogonLog()
	for line in text.replace("\r", "\n").split("\n"):
		for match in START.finditer(line):
			log.started.append(match.group(1))
		for match in STATUS.finditer(line):
			log.statuses.append((match.group(1), match.group(2), int(match.group(3))))
		for match in DONE.finditer(line):
			log.done.append(match.group(1))
	return log


def judge(log: LogonLog, nonce: str) -> str | None:
	"""Why the first logon failed, or `None` when it did not: a different nonce, a non-zero status, or no `done` for this nonce."""
	other = sorted(log.nonces - {nonce})
	if other:
		return f"the first-logon log carries the nonce {other[0]}, not this build's {nonce}"
	for identifier, _nonce, rc in log.statuses:
		if rc != 0:
			return f"the first-logon action {identifier} ended with {rc}"
	if nonce not in log.done:
		return "the first logon never wrote 'remix: done' to the serial port"
	return None
