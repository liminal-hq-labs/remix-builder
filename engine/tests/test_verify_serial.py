# Tests for reading the first-logon log from the serial port: the three line kinds, a wrong nonce, a non-zero code, a missing `done`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
from remix_engine.vm.serial import judge, parse

NONCE = "3f9c0a7e5d21b864"
GOOD = f"remix: start {NONCE}\r\nremix: status shortcut-01 {NONCE} 0\r\nremix: status file-01 {NONCE} 0\r\nremix: done {NONCE}\r\n"


def test_start_status_and_done_are_read_in_order():
	logged = parse(GOOD)
	assert logged.started == [NONCE] and logged.done == [NONCE]
	assert logged.statuses == [("shortcut-01", NONCE, 0), ("file-01", NONCE, 0)]
	assert logged.actions == [{"id": "shortcut-01", "rc": 0}, {"id": "file-01", "rc": 0}]
	assert judge(logged, NONCE) is None


def test_lines_are_found_among_kernel_noise_and_with_a_trailing_space():
	text = f"(WIN32K) paint\r\nremix: start {NONCE} \r\nXXremix: status a-01 {NONCE} 0 \r\nboot\r\nremix: done {NONCE} \r\n"
	assert judge(parse(text), NONCE) is None


def test_a_different_nonce_fails():
	why = judge(parse(GOOD.replace(NONCE, "0123456789abcdef")), NONCE)
	assert why and "0123456789abcdef" in why and NONCE in why


def test_a_nonzero_status_fails_and_names_the_action():
	why = judge(parse(GOOD.replace(f"file-01 {NONCE} 0", f"file-01 {NONCE} 1")), NONCE)
	assert why and "file-01" in why and "1" in why


def test_a_log_with_no_done_line_fails():
	why = judge(parse(GOOD.replace(f"remix: done {NONCE}\r\n", "")), NONCE)
	assert why and "done" in why
	assert judge(parse(""), NONCE) and parse("").actions == []


def test_a_done_line_for_another_nonce_is_not_this_builds():
	text = f"remix: start {NONCE}\r\nremix: done 0123456789abcdef\r\n"
	assert "0123456789abcdef" in judge(parse(text), NONCE)
