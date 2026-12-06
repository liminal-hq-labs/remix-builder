# Quill's reader of the two manifests the v86 image makes, for the engine's fit check.
# Copied from Quill (experiments/quill16 checkout, local main 52874c2c) `site/try-reactos/tools/stage-web.py`, whose last change is
# 9c9c8333f79f879346046b00dba06596e8ea9403: only the rules it applies to `parts/manifest.json` and `build-manifest.json` (what `stage` reads
# from them, the names it gives the parts folder, the digest `--check` computes over the parts and the checks that follow from the two
# manifests). The state, audio and emulator rules are Quill's own and are not copied. If `stage-web.py` changes how it reads these
# files, this file changes with it, in the same way, and the contract number moves (docs/quill.md, "Changing the contract").
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import datetime
import hashlib
import json
import os
import shutil


def sha256_file(path):
	h = hashlib.sha256()
	with open(path, "rb") as f:
		for block in iter(lambda: f.read(1 << 20), b""):
			h.update(block)
	return h.hexdigest()


def read_json(path):
	with open(path, encoding="utf-8") as f:
		return json.load(f)


def parts_digest(parts_dir):
	"""SHA-256 over the sorted lines `name sha256` of every file in the parts folder (including its manifest.json)."""
	h = hashlib.sha256()
	for name in sorted(os.listdir(parts_dir)):
		h.update(f"{name} {sha256_file(os.path.join(parts_dir, name))}\n".encode())
	return h.hexdigest()


def built_time(build):
	if build and build.get("built"):
		return build["built"]
	epoch = os.environ.get("SOURCE_DATE_EPOCH")
	when = datetime.datetime.fromtimestamp(int(epoch), datetime.UTC) if epoch else datetime.datetime.now(datetime.UTC)
	return when.strftime("%Y-%m-%dT%H:%M:%SZ")


def stage(dist, out):
	"""`stage-web.py`'s `stage()` for the parts: copy DIST/parts into OUT/data/parts-<12 hex of the image's SHA-256>/ and return the
	fields of `web-manifest.json` that come from the two manifests."""
	parts_src = os.path.join(dist, "parts")
	need = os.path.join(parts_src, "manifest.json")
	if not os.path.isfile(need):
		raise SystemExit(f"stage-web: {need} is missing")
	parts_info = read_json(need)
	image_sha = parts_info["sha256"]
	build_path = os.path.join(dist, "build-manifest.json")
	build = read_json(build_path) if os.path.isfile(build_path) else None
	extra = (build or {}).get("pinned", {}).get("extra", {})
	parts_name = f"data/parts-{image_sha[:12]}/"
	os.makedirs(os.path.join(out, parts_name), exist_ok=True)
	for name in sorted(os.listdir(parts_src)):
		shutil.copyfile(os.path.join(parts_src, name), os.path.join(out, parts_name, name))
	return {
		"built": built_time(build),
		"parts": parts_name,
		"partsSha256": image_sha,
		"partsDigest": parts_digest(os.path.join(out, parts_name)),
		"imageSize": parts_info["size"],
		"chunk": parts_info["chunk"],
		"quill": extra.get("quill_commit", ""),
		"reactosLiminal": extra.get("reactos_liminal_commit", ""),
	}


def check(out, manifest):
	"""`stage-web.py --check` for the parts: the problems with what is staged, empty when it is what the manifest says."""
	problems = []
	parts_dir = os.path.join(out, manifest["parts"])
	if manifest["parts"] != f"data/parts-{manifest['partsSha256'][:12]}/":
		problems.append("the parts folder's name does not follow the image's SHA-256")
	if not os.path.isdir(parts_dir):
		problems.append(f"{manifest['parts']} is missing")
	elif parts_digest(parts_dir) != manifest["partsDigest"]:
		problems.append(f"the parts in {manifest['parts']} are not the ones the manifest was made from (a changed, missing or extra file)")
	elif read_json(os.path.join(parts_dir, "manifest.json")).get("sha256") != manifest["partsSha256"]:
		problems.append("the parts' own manifest.json names a different image")
	return problems


def expected_part_names(parts_info):
	"""The page asks for any chunk of the disk by byte range: every START-END the manifest's size and chunk imply must be a file."""
	size, chunk = parts_info["size"], parts_info["chunk"]
	return [f"{start}-{start + chunk}.img.zst" for start in range(0, size, chunk)]
