# The inventory of the CI disc `afterglow-00e24ee.iso` (fork commit `00e24ee`, the latest disc a remix starts from, RMX-355): every file on the disc and in its cabinet belongs to exactly one
# component, including the Porchlight images added after the proxy disc. Marked `disc`: needs that disc (REMIX_CI_ISO or the scratch
# folder).
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import os
import shutil
from pathlib import Path

import pytest

from inventory_support import FIXTURES
from remix_engine import canonical, disctree, inventory, isoread
from remix_engine.hashing import sha256_file

pytestmark = pytest.mark.disc

CI_DEFAULT = Path("/mnt/games/scratch/remix-builder/base/afterglow-00e24ee.iso")
WORK = Path(os.environ.get("REMIX_WORK", "/mnt/games/scratch/remix-builder/work"))
SCHEMES = ("aurora", "dusk", "ember", "graphite", "indigo")


@pytest.fixture(scope="module")
def ci_kit(tmp_path_factory):
	iso = Path(os.environ.get("REMIX_CI_ISO", CI_DEFAULT))
	if not iso.is_file():
		pytest.skip(f"the CI disc is not at {iso}")
	tree = WORK / "extract" / sha256_file(iso)
	if not tree.exists():
		isoread.extract_tree(iso, tree)
	cabinet = inventory.cab_tree(tree / "i386" / "reactos.cab", (tree / "i386" / "reactos.inf").read_bytes(), WORK)
	kit = tmp_path_factory.mktemp("ci-kit")
	for name in ("kit.json", "base.json"):
		shutil.copy(FIXTURES / "kit-min" / name, kit / name)
	canonical.write(kit / "disc-tree.json", disctree.document(tree))
	canonical.write(kit / "cab-tree.json", cabinet)
	return kit


def test_every_file_of_the_ci_disc_and_its_cabinet_has_a_component(ci_kit):
	result = inventory.base(ci_kit)
	disc = json.loads((ci_kit / "disc-tree.json").read_text())
	cabinet = json.loads((ci_kit / "cab-tree.json").read_text())
	assert inventory.coverage(result, disc, cabinet) == []
	assert inventory.missing_texts(result, disc) == []


def test_the_porchlight_images_belong_to_porchlight_alone(ci_kit):
	result = inventory.base(ci_kit)
	disc = json.loads((ci_kit / "disc-tree.json").read_text())
	owners = {}
	for component in result["components"]:
		for path in (entry["path"] for entry in disc["files"]):
			if any(inventory.matches(pattern, path) for pattern in component["paths"]):
				owners.setdefault(path, []).append(component["id"])
	images = [path for path in owners if path.startswith("Program Files/Afterglow/Porchlight/images/afterglow-preview-")]
	assert len(images) == 2 * len(SCHEMES)
	assert all(owners[path] == ["afterglow-porchlight"] for path in images)
