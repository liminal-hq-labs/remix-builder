# Small helpers for scripts/tool-survey.sh that need the same code on every host: file times, the writer's path list and sort file,
# date normalisation of an ISO, the layout check, test data, a FAT disk's boot record and a QEMU monitor client. Probe code only; none of it
# is engine code.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import hashlib
import json
import os
import re
import socket
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

SECTOR = 2048
SORT_FILES = (("boot.catalog", 4), ("loader/isoboot.bin", 3), ("loader/isobtrt.bin", 2))


def names(tree, only_files=False):
	"""Every file (and, unless `only_files`, every empty folder) under the tree as a `/` path, in byte order, as the engine lists them."""
	found = []
	for path in Path(tree).rglob("*"):
		if path.is_dir() and not path.is_symlink() and (only_files or any(path.iterdir())):
			continue
		found.append(path.relative_to(tree).as_posix())
	return sorted(found, key=lambda name: name.encode("utf-8"))


def fixtimes(tree, epoch):
	for path in [Path(tree), *Path(tree).rglob("*")]:
		os.utime(path, (epoch, epoch))


def lists(tree, prefix, out):
	"""`files.list` and `bootfiles.sort` as `isowrite.py` writes them, with the tree spelled as `prefix` in both."""
	text = "".join(f"{name.replace(chr(92), chr(92) * 2).replace('=', chr(92) + '=')}={prefix}/{name}\n" for name in names(tree))
	Path(out, "files.list").write_bytes(text.encode())
	pinned = dict(SORT_FILES)
	rest = [n for n in names(tree, True) if n not in pinned]
	lines = [f"{prefix}/{name} {weight}\n" for name, weight in SORT_FILES] + [f"{prefix}/{n} {1 - i}\n" for i, n in enumerate(rest)]
	Path(out, "bootfiles.sort").write_bytes("".join(lines).encode())


def normalise(iso, out, epoch):
	"""Copy the ISO with every volume descriptor date, every directory record date and the "MKI" sector set as `isowrite.py` does."""
	data = bytearray(Path(iso).read_bytes())
	stamp = time.strftime("%Y%m%d%H%M%S", time.gmtime(epoch)).encode() + b"00\x00"
	moment = time.gmtime(epoch)
	short = bytes([moment.tm_year - 1900, moment.tm_mon, moment.tm_mday, moment.tm_hour, moment.tm_min, moment.tm_sec, 0])
	sector = 16
	while data[sector * SECTOR + 1 : sector * SECTOR + 6] == b"CD001":
		base = sector * SECTOR
		if data[base] == 255:
			if data[base + SECTOR : base + SECTOR + 4] == b"MKI ":
				data[base + SECTOR : base + 2 * SECTOR] = bytes(SECTOR)
			break
		if data[base] in (1, 2):
			for offset in (813, 830, 864):
				data[base + offset : base + offset + 17] = stamp
		sector += 1
	root = 16 * SECTOR + 156
	data[root + 18 : root + 25] = short
	pending = [(struct.unpack_from("<I", data, root + 2)[0], struct.unpack_from("<I", data, root + 10)[0])]
	seen = set()
	while pending:
		extent, size = pending.pop()
		if extent in seen:
			continue
		seen.add(extent)
		position = 0
		while position < size:
			start = extent * SECTOR + position
			length = data[start]
			if length == 0:
				position = (position // SECTOR + 1) * SECTOR
				continue
			data[start + 18 : start + 25] = short
			if data[start + 25] & 2 and bytes(data[start + 33 : start + 33 + data[start + 32]]) not in (b"\0", b"\x01"):
				pending.append((struct.unpack_from("<I", data, start + 2)[0], struct.unpack_from("<I", data, start + 10)[0]))
			position += length
	Path(out).write_bytes(bytes(data))
	return hashlib.sha256(data).hexdigest()


def lbas(iso):
	"""The file layout in xorriso's `report_lba` form, read from the primary descriptor's tree, for a host with no xorriso."""
	data = Path(iso).read_bytes()
	lines = []

	def walk(extent, size, prefix):
		position = 0
		while position < size:
			start = extent * SECTOR + position
			length = data[start]
			if length == 0:
				position = (position // SECTOR + 1) * SECTOR
				continue
			name = bytes(data[start + 33 : start + 33 + data[start + 32]])
			first, count = struct.unpack_from("<II", data, start + 2)[0], struct.unpack_from("<I", data, start + 10)[0]
			if name not in (b"\0", b"\x01"):
				path = prefix + "/" + name.decode("latin-1")
				if data[start + 25] & 2:
					walk(first, count, path)
				else:
					lines.append(f"File data lba:  0 , {first} , {(count + SECTOR - 1) // SECTOR} , {count} , '{path}'")
			position += length

	root = 16 * SECTOR + 156
	walk(struct.unpack_from("<I", data, root + 2)[0], struct.unpack_from("<I", data, root + 10)[0], "")
	return "\n".join(lines)


def sortcheck(report, tree):
	"""Does the layout follow the sort file? `report` is `xorriso -find / -type f -exec report_lba` output. The boot image is weight 3
	and every other file gets 1, 0, -1 … in byte order of its path, so the files' data must start in exactly that order."""
	found = {}
	for line in Path(report).read_text(errors="replace").splitlines():
		match = re.match(r"File data lba:\s*\d+ ,\s*(\d+) ,\s*\d+ ,\s*(\d+) ,\s*'(.*)'$", line)
		if match and int(match.group(2)) > 0:
			found[match.group(3).lstrip("/")] = int(match.group(1))
	pinned = [n for n, _ in SORT_FILES if n in found]
	rest = [n for n in names(tree, True) if n in found and n not in pinned]
	expected, seen = [], set()
	for name in pinned + rest:  # a later copy of a file already placed (-duplicates-once) shares its extent
		if found[name] not in seen:
			seen.add(found[name])
			expected.append(name)
	lbas = [found[name] for name in expected]
	actual = sorted(found, key=lambda name: (found[name], name))
	return {"files": len(found), "applied": lbas == sorted(lbas), "first": actual[:3], "expected_first": expected[:3]}


def chunk(path, size):
	"""A deterministic, compressible chunk: blocks of a hash stream mixed with repeated text."""
	out = bytearray()
	counter = 0
	while len(out) < size:
		digest = hashlib.sha256(str(counter).encode()).digest()
		out += digest[:12] + b" remix survey line %d\n" % (counter % 977)
		counter += 1
	Path(path).write_bytes(bytes(out[:size]))


def mbr(path, start=1048576, kind=0x0C):
	sector = bytearray(512)
	length = os.path.getsize(path) - start
	sector[446:462] = struct.pack("<B3xB3xII", 0x80, kind, start // 512, length // 512)
	sector[510:512] = b"\x55\xaa"
	with open(path, "r+b") as disk:
		disk.write(sector)


def ask(connection, command, wait=5.0):
	"""Send a line on an HMP monitor and read until the prompt comes back or `wait` seconds pass."""
	connection.settimeout(0.5)
	if command is not None:
		connection.sendall(command.encode() + b"\n")
	text = b""
	end = time.time() + wait
	while time.time() < end:
		try:
			part = connection.recv(4096)
		except socket.timeout:
			if text.rstrip().endswith(b"(qemu)"):
				break
			continue
		except OSError:  # QEMU closed the monitor on `quit`
			break
		if not part:
			break
		text += part
		if text.rstrip().endswith(b"(qemu)") and command is not None:
			break
	return text.decode(errors="replace")


def reply(text, pattern):
	"""What a monitor answered, without the terminal's cursor codes: the first match of `pattern`, or the cleaned text."""
	clean = re.sub(r"\x1b\[[0-9;]*[A-Za-z]", "", text)
	found = re.search(pattern, clean)
	return found.group(0) if found else clean.strip()[-80:]


def monitor(qemu, folder, kind, accel):
	"""Start QEMU with the engine's options (no disk) and one monitor of `kind` (unix, tcp or chardev); report whether the socket
	appears, whether `info version` and `info status` answer, and how QEMU ends."""
	folder = Path(folder)
	sock = str(folder / "m.sock")
	result = {"kind": kind, "accel": accel}
	if kind == "tcp":
		with socket.socket() as probe:
			probe.bind(("127.0.0.1", 0))
			port = probe.getsockname()[1]
		option = f"tcp:127.0.0.1:{port},server=on,wait=off"
	elif kind == "chardev":
		option = ""  # the chardev form has its own arguments below
	else:
		option = f"unix:{sock},server,nowait"
	argv = [qemu, "-accel", accel, "-machine", "pc", "-cpu", "pentium3,vendor=GenuineIntel", "-m", "64", "-vga", "std", "-nic", "none"]
	argv += ["-display", "none"]
	if kind == "chardev":
		argv += ["-chardev", f"socket,id=mon0,path={sock},server=on,wait=off", "-mon", "chardev=mon0,mode=readline"]
	else:
		argv += ["-monitor", option]
	argv += ["-pidfile", str(folder / "q.pid"), "-D", str(folder / "q.log"), "-serial", f"file:{folder / 'serial.txt'}", "-no-reboot"]
	result["argv"] = argv
	started = time.time()
	process = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
	try:
		while time.time() - started < 15:
			if process.poll() is not None:
				break
			if kind == "tcp" or os.path.exists(sock):
				break
			time.sleep(0.1)
		result["exists_after"] = round(time.time() - started, 2) if kind == "tcp" or os.path.exists(sock) else None
		result["running"] = process.poll() is None
		if result["running"]:
			connection = None
			for _ in range(50):
				try:
					connection = socket.socket(socket.AF_INET if kind == "tcp" else socket.AF_UNIX, socket.SOCK_STREAM)
					connection.settimeout(5)
					connection.connect(("127.0.0.1", port) if kind == "tcp" else sock)
					break
				except OSError as error:
					result["connect_error"] = f"{type(error).__name__}: {error}"
					connection.close()
					connection = None
					time.sleep(0.2)
			if connection:
				result.pop("connect_error", None)
				ask(connection, None, 2)
				result["version"] = reply(ask(connection, "info version"), r"\d+\.\d+\.\d+\S*")
				result["status"] = reply(ask(connection, "info status"), r"VM status: \w+")
				ask(connection, "quit", 3)
				connection.close()
		try:
			process.wait(timeout=10)
		except subprocess.TimeoutExpired:
			process.kill()
			process.wait()
			result["killed"] = True
	finally:
		if process.poll() is None:
			process.kill()
	result["exit"] = process.returncode
	result["output"] = (process.stdout.read() if process.stdout else b"").decode(errors="replace").strip()[-600:]
	log = folder / "q.log"
	if log.exists():
		result["log"] = log.read_text(errors="replace").strip()[-300:]
	return result


def main(argv):
	command, args = argv[1], argv[2:]
	if command == "fixtimes":
		fixtimes(args[0], int(args[1]))
	elif command == "lists":
		lists(*args)
	elif command == "normalise":
		print(normalise(args[0], args[1], int(args[2])))
	elif command == "lbas":
		print(lbas(args[0]))
	elif command == "sortcheck":
		print(json.dumps(sortcheck(*args)))
	elif command == "chunk":
		chunk(args[0], int(args[1]))
	elif command == "mbr":
		mbr(args[0])
	elif command == "monitor":
		print(json.dumps(monitor(*args)))
	elif command == "tempdir":
		print(tempfile.mkdtemp(prefix="rs"))
	else:
		sys.exit(f"unknown command {command}")


if __name__ == "__main__":
	main(sys.argv)
