# Say what a disc is: read it with xorriso (the volume descriptor, the boot entry and the file list; a handful of small files are
# extracted into the work folder) and classify it by FORK-DISC.md's rules.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import re
import shlex
import shutil
import subprocess
from pathlib import Path

from .errors import EngineError
from .hashing import sha256_file
from .inf import InfError, InfFile
from .isoread import SECTOR
from .work import ensure

PUBLISHER = "Liminal HQ Labs (unofficial ReactOS remaster)"
RL_MARKERS = ("i386/afterglow.cab", "i386/afterglow.inf", "i386/agreg.inf")
THEMES_FOLDER = "reactos/Resources/Themes/Afterglow/"
EXTRACTED = ("i386/txtsetup.sif", "i386/unattend.inf", "i386/reactos.inf", "README-AFTERGLOW.txt")
# The value the fork reads to skip a missing add-on installer without asking (WP-RMX-14); a disc whose README documents it has the feature.
ADDONS_SWITCH_VALUE = "OfferAddons"
PLATFORMS = {"BIOS": "x86", "EFI": "efi", "PPC": "ppc", "Mac": "mac"}


def _xorriso(args: list[str]) -> str:
	if shutil.which("xorriso") is None:
		raise EngineError("tool.missing", "xorriso is not installed; it reads the disc", subject="xorriso")
	done = subprocess.run(["xorriso", *args], capture_output=True, text=True, errors="replace", check=False)
	if done.returncode != 0:
		raise EngineError("base.missing", f"xorriso could not read the disc: {done.stderr.strip()[-300:]}")
	return done.stdout


def _check_iso(iso: Path) -> None:
	if not iso.is_file():
		raise EngineError("base.missing", f"{iso} is not a file", subject=str(iso))
	with open(iso, "rb") as image:
		image.seek(16 * SECTOR)
		descriptor = image.read(SECTOR)
	if descriptor[1:6] != b"CD001":
		raise EngineError("base.missing", f"{iso} is not an ISO 9660 image", subject=str(iso))


def _pvd_field(text: str, label: str) -> str:
	match = re.search(rf"^{re.escape(label)}\s*:\s?(.*)$", text, re.M)
	return match.group(1).strip() if match else ""


def _boot(text: str, iso: Path) -> dict | None:
	image = re.search(r"^El Torito boot img :\s+1\s+(\S+)\s+\S+\s+(\S+)\s+\S+\s+\S+\s+(\d+)\s", text, re.M)
	path = re.search(r"^El Torito img path :\s+1\s+(\S.*)$", text, re.M)
	if image is None or path is None:
		return None
	with open(iso, "rb") as handle:
		mbr = handle.read(512)
	return {
		"platform": PLATFORMS.get(image.group(1), image.group(1).lower()),
		"image": path.group(1).strip().lstrip("/"),
		"load_size": int(image.group(3)),
		"emulation": image.group(2),
		"hybrid_mbr": len(mbr) == 512 and mbr[510:512] == b"\x55\xaa",
	}


def _text(path: Path) -> str:
	return path.read_bytes().decode("utf-8", errors="replace") if path.is_file() else ""


def _read_inf(path: Path) -> InfFile | None:
	return InfFile(path.read_bytes()) if path.is_file() else None


def _setup(folder: Path) -> dict:
	cabinets: list[str] = []
	hive_infs: list[str] = []
	txtsetup = _read_inf(folder / "i386/txtsetup.sif")
	if txtsetup is not None:
		try:
			for line in txtsetup.section_lines("Cabinets"):
				if m := re.match(r"\s*Cabinet\s*=\s*(\S+)", line, re.I):
					cabinets.append(m.group(1))
			for line in txtsetup.section_lines("HiveInfs.Install"):
				if m := re.match(r"\s*AddReg\s*=\s*([^,\s]+)", line, re.I):
					hive_infs.append(m.group(1))
		except InfError:
			pass
	unattend = _read_inf(folder / "i386/unattend.inf")
	unattended = False
	if unattend is not None:
		text = "\n".join(unattend.section_lines("Unattend")) if "Unattend" in unattend.sections() else ""
		unattended = bool(re.search(r"^\s*UnattendSetupEnabled\s*=\s*yes\b", text, re.I | re.M))
	return {"cabinets": cabinets, "hive_infs": hive_infs, "unattended": unattended}


def _features(files: list[str], reactos_inf: str, readme: str = "") -> list[str]:
	lower = [name.lower() for name in files]
	inf = reactos_inf.lower()
	found = set()
	themes = [n for n in lower if n.startswith(THEMES_FOLDER.lower()) and n.endswith(".theme")]
	if len(themes) >= 10:
		found.add("themes-10")
	if "reactos/fonts/aglui.ttf" in lower or "aglui.ttf" in inf:
		found.update({"ui-font", "typography"})
	if any(re.fullmatch(r"reactos/system32/ag[^/]*\.scr", n) for n in lower):
		found.add("savers")
	for feature, needle in (
		("porchlight", "agporch.exe"),
		("afterfetch", "afterfetch.exe"),
		("optional-gecko", "wine_gecko"),
		("optional-winevdm", "winevdm_setup.exe"),
		("optional-droid", "droidsansfallback.ttf"),
	):
		if needle in inf or any(n.endswith("/" + needle) or n == needle for n in lower):
			found.add(feature)
	if ADDONS_SWITCH_VALUE in readme:
		found.add("addons-switch")
	return sorted(found)


def classify(files: list[str], publisher: str, setup: dict) -> str:
	present = {name.lower() for name in files}
	if any(marker in present for marker in RL_MARKERS):
		return "rl-disc"
	fork = {"readme-afterglow.txt", "afterglow-changes.txt"} <= present
	if fork and publisher == PUBLISHER and setup["cabinets"] in ([], ["reactos.cab"]):
		return "afterglow-fork"
	return "unknown"


def probe(iso: Path, work: Path) -> dict:
	"""The `probe --json` document for `iso`. Extracts three small files into `WORK/extract/<sha256>/probe/`."""
	iso = Path(iso)
	_check_iso(iso)
	sha = sha256_file(iso)
	text = _xorriso(["-indev", str(iso), "-pvd_info", "-report_el_torito", "plain", "-find", "/", "-type", "f"])
	files = [shlex.split(line)[0].lstrip("/") for line in text.splitlines() if line.startswith("'")]
	folder = ensure(work, "extract", sha, "probe")
	wanted = [name for name in EXTRACTED if name in files]
	if wanted:
		args = ["-osirrox", "on", "-indev", str(iso)]
		for name in wanted:
			target = folder / name
			target.parent.mkdir(parents=True, exist_ok=True)
			target.unlink(missing_ok=True)
			args += ["-extract", "/" + name, str(target)]
		_xorriso(args)
	setup = _setup(folder)
	reactos_inf = ""
	if (folder / "i386/reactos.inf").is_file():
		reactos_inf = "\n".join(line for line, _ in InfFile((folder / "i386/reactos.inf").read_bytes()).lines)
	publisher = _pvd_field(text, "Publisher Id")
	return {
		"schema": 1,
		"iso": {
			"sha256": sha,
			"size": iso.stat().st_size,
			"volume": _pvd_field(text, "Volume Id"),
			"publisher": publisher,
			"created": _pvd_field(text, "Creation Time"),
		},
		"kind": classify(files, publisher, setup),
		"boot": _boot(text, iso),
		"setup": setup,
		"features": _features(files, reactos_inf, _text(folder / "README-AFTERGLOW.txt")),
		"files": len(files),
	}
