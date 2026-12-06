# Tests for the event writer: each kind's shape, one object a line, `"v": 1`, and writing to a pipe.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os

from remix_engine.events import Events, open_events


def collect(write):
	read_end, write_end = os.pipe()
	events = Events(write_end)
	write(events)
	events.close()
	os.close(write_end)
	with os.fdopen(read_end) as pipe:
		text = pipe.read()
	return text, [json.loads(line) for line in text.splitlines()]


def test_every_kind_has_its_shape_and_the_version():
	def emit(e):
		e.stage("cabinet", 4, 7, "Write the remix cabinet")
		e.progress("extract", 1048576, 432013312)
		e.log("info", "hello")
		e.warning("WARN-UNDECLARED", "no licence", subject="files/Quill/QUILL32.EXE")
		e.error("guard.mismatch", "changed", detail="why", subject="i386/txtsetup.sif")
		e.artefact("iso", "afterglow-remix.iso", "ab" * 32)
		e.done("built")

	text, objects = collect(emit)
	assert all(o["v"] == 1 for o in objects)
	assert [o["kind"] for o in objects] == ["stage", "progress", "log", "warning", "error", "artefact", "done"]
	assert objects[0] == {"v": 1, "kind": "stage", "id": "cabinet", "n": 4, "of": 7, "title": "Write the remix cabinet"}
	assert objects[1] == {"v": 1, "kind": "progress", "id": "extract", "done": 1048576, "total": 432013312, "unit": "bytes"}
	assert objects[2] == {"v": 1, "kind": "log", "level": "info", "text": "hello", "source": "engine"}
	assert objects[3]["subject"] == "files/Quill/QUILL32.EXE" and objects[3]["code"] == "WARN-UNDECLARED"
	assert objects[4] == {
		"v": 1,
		"kind": "error",
		"code": "guard.mismatch",
		"message": "changed",
		"detail": "why",
		"subject": "i386/txtsetup.sif",
	}
	assert objects[5]["kind_of"] == "iso" and objects[5]["path"] == "afterglow-remix.iso"
	assert objects[6] == {"v": 1, "kind": "done", "outcome": "built", "receipt": None}
	assert text.count("\n") == 7  # one object a line


def test_text_with_a_newline_stays_on_one_line():
	text, objects = collect(lambda e: e.log("info", "two\nlines — kept"))
	assert text.count("\n") == 1 and objects[0]["text"] == "two\nlines — kept"


def test_no_events_option_gives_no_writer():
	assert open_events(None) is None
