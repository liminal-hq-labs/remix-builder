# Tests for canonical JSON: key order, indent, ASCII escaping and the trailing newline.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
from remix_engine import canonical


def test_keys_are_sorted_at_every_level_and_the_indent_is_two_spaces():
	text = canonical.dumps({"b": 1, "a": {"z": [1, 2], "y": None}})
	assert text == '{\n  "a": {\n    "y": null,\n    "z": [\n      1,\n      2\n    ]\n  },\n  "b": 1\n}\n'


def test_the_text_ends_with_one_newline():
	assert canonical.dumps({}).endswith("}\n") and not canonical.dumps([1]).endswith("\n\n")


def test_non_ascii_is_kept_unless_ascii_is_asked_for():
	assert canonical.dumps({"k": "é—"}) == '{\n  "k": "é—"\n}\n'
	assert canonical.dumps({"k": "é—"}, ascii_only=True) == '{\n  "k": "\\u00e9\\u2014"\n}\n'


def test_write_uses_utf8_bytes(tmp_path):
	canonical.write(tmp_path / "a.json", {"k": "é"})
	assert (tmp_path / "a.json").read_bytes() == '{\n  "k": "é"\n}\n'.encode()
