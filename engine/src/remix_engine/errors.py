# The one error type the engine raises on purpose, and the list of codes it may carry (docs/events.md and INTERFACES.md).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT

CODES = frozenset(
	{
		"base.kind",
		"base.mismatch",
		"base.missing",
		"boot.timeout",
		"build.locked",
		"engine.missing",
		"file.missing",
		"folder.unsafe",
		"guard.mismatch",
		"image.failed",
		"key.invalid",
		"key.unsupported",
		"kit.mismatch",
		"lock.drift",
		"kvm.absent",
		"logon.failed",
		"memory.cap",
		"not-built",
		"tool.missing",
		"tool.version",
		"trim.dangling",
		"trim.needed",
		"trim.protected",
		"trim.unknown",
	}
)


class EngineError(Exception):
	"""A failure the engine explains: `code` is one of `CODES`, `message` says what went wrong, `detail` and `subject` add where."""

	def __init__(self, code: str, message: str, detail: str | None = None, subject: str | None = None):
		if code not in CODES:
			raise ValueError(f"unknown error code {code!r}")
		super().__init__(message)
		self.code = code
		self.message = message
		self.detail = detail
		self.subject = subject

	def as_event(self) -> dict:
		return {"code": self.code, "message": self.message, "detail": self.detail, "subject": self.subject}
