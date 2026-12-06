# Helpers for the test-boot tests: a small FAT32 disk image made with mtools, and a fake `qemu-system-i386` that behaves like the real
# one for what the engine asks of it (a monitor socket, a pid file, a serial log, `screendump`, a version line) and exits by script.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from remix_engine.vm.mtools import PARTITION_OFFSET, FatImage

FAKE_QEMU = """\
#!{python}
# A stand-in for qemu-system-i386: serves the monitor socket, writes the pid file and the serial text of the stage it is, and exits when
# the script says. FAKE_QEMU_SCRIPT is a JSON file mapping a stage (text, gui, logon: the first, second and third start) to steps:
# ["serial", TEXT], ["wait", SECONDS], ["disk", PATH] (copy that file over the disk image) or ["exit", STATUS].
import json, os, shutil, socket, sys, time

args = sys.argv[1:]
if "-version" in args:
	print("QEMU emulator version 9.9.9 (fake)")
	sys.exit(0)

def value(flag):
	return args[args.index(flag) + 1]

monitor = value("-monitor").split(":", 1)[1].split(",")[0]
serial = value("-serial").split(":", 1)[1]
disk = next(a for a in args if a.startswith("file=") and "media=cdrom" not in a).split(",")[0][5:]
script = os.environ["FAKE_QEMU_SCRIPT"]
state = script + ".count"
count = int(open(state).read()) if os.path.exists(state) else 0
open(state, "w").write(str(count + 1))
steps = json.load(open(script))[["text", "gui", "logon"][min(count, 2)]]
open(value("-pidfile"), "w").write(str(os.getpid()) + "\\n")
server = socket.socket(socket.AF_UNIX)
server.bind(monitor)
server.listen(4)
server.settimeout(0.05)

def serve():
	try:
		connection, _ = server.accept()
	except OSError:
		return
	connection.settimeout(0.2)
	connection.sendall(b"QEMU monitor\\r\\n(qemu) ")
	try:
		data = connection.recv(4096).decode()
	except OSError:
		data = ""
	for line in data.splitlines():
		if line.startswith("screendump "):
			open(line.split(" ", 1)[1], "wb").write(b"P6\\n4 2\\n255\\n" + bytes(range(24)))
		if line == "quit":
			sys.exit(0)
	connection.close()

for step in steps:
	if step[0] == "serial":
		open(serial, "a").write(step[1])
	elif step[0] == "wait":
		end = time.time() + step[1]
		while time.time() < end:
			serve()
	elif step[0] == "disk":
		shutil.copyfile(step[1], disk)
	elif step[0] == "exit":
		sys.exit(step[1])
while True:
	serve()
"""


def install_fake_qemu(folder: Path, monkeypatch, script: dict) -> None:
	"""Put a fake `qemu-system-i386` first on PATH running `script` (see `FAKE_QEMU`), and make KVM look usable."""
	binary = folder / "bin" / "qemu-system-i386"
	binary.parent.mkdir(parents=True, exist_ok=True)
	binary.write_text(FAKE_QEMU.format(python=sys.executable))
	binary.chmod(0o755)
	(folder / "script.json").write_text(json.dumps(script))
	(folder / "script.json.count").unlink(missing_ok=True)
	monkeypatch.setenv("FAKE_QEMU_SCRIPT", str(folder / "script.json"))
	monkeypatch.setenv("PATH", f"{binary.parent}{os.pathsep}{os.environ['PATH']}")
	monkeypatch.setattr("remix_engine.vm.stages.choose_accel", lambda allow_tcg: "kvm")


def short_dir() -> Path:
	"""A short temporary folder: a UNIX socket path may not be longer than about 100 characters."""
	return Path(tempfile.mkdtemp(prefix="rmx"))


def write_mbr(path, start=PARTITION_OFFSET, length=None, kind=0x0C):
	"""Write a one-partition MBR (the partition is `kind`, from `start` for `length` bytes, default to the end of the file)."""
	if length is None:
		length = os.path.getsize(path) - start
	sector = bytearray(512)
	sector[446:462] = struct.pack("<B3xB3xII", 0x80, kind, start // 512, length // 512)
	sector[510:512] = b"\x55\xaa"
	with open(path, "r+b") as disk:
		disk.write(sector)


def make_fat_image(path: Path, megabytes: int = 8) -> FatImage:
	"""A raw disk image with an MBR and one small FAT32 partition at 1 MiB, made with mformat. Skips the test when mtools is missing."""
	if shutil.which("mformat") is None:
		pytest.skip("needs mtools")
	with open(path, "wb") as blank:
		blank.truncate(PARTITION_OFFSET + megabytes * 1024 * 1024)
	spec = f"{path}@@{PARTITION_OFFSET}"
	env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
	subprocess.run(
		["mformat", "-i", spec, "-F", "-T", str(megabytes * 2048), "-h", "1", "-s", "1", "::"], check=True, capture_output=True, env=env
	)
	write_mbr(path)
	return FatImage(path)


def put(fat: FatImage, path: str, data: bytes, folder: Path) -> None:
	"""Write `data` to `path` inside the image, making its folders (with `mcopy` and `mmd`, not the code under test)."""
	env = dict(os.environ, MTOOLS_SKIP_CHECK="1")
	parts = path.split("/")
	for count in range(1, len(parts)):
		subprocess.run(["mmd", "-i", fat.spec, "::/" + "/".join(parts[:count])], capture_output=True, env=env, check=False)
	source = folder / "put.tmp"
	source.write_bytes(data)
	subprocess.run(["mcopy", "-o", "-i", fat.spec, str(source), f"::/{path}"], check=True, capture_output=True, env=env)
	source.unlink()


__all__ = ["install_fake_qemu", "make_fat_image", "put", "short_dir", "write_mbr"]
