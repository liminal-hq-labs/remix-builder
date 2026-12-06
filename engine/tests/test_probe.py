# Tests for `probe`: the synthetic fork disc, an old-pipeline look-alike, files that are not discs, and (marked `disc`) the proxy.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json

import pytest

from remix_engine import cli
from remix_engine.errors import EngineError
from remix_engine.hashing import sha256_file
from remix_engine.probe import PUBLISHER, probe


def test_the_synthetic_disc_is_a_fork_disc_with_only_two_themes(synthetic_iso, work):
	document = probe(synthetic_iso, work)
	assert document["kind"] == "afterglow-fork"
	assert "themes-10" not in document["features"] and document["features"] == []
	assert document["iso"]["volume"] == "Afterglow" and document["iso"]["publisher"] == PUBLISHER
	assert document["iso"]["sha256"] == sha256_file(synthetic_iso) and document["iso"]["size"] == synthetic_iso.stat().st_size
	assert document["boot"] == {"platform": "x86", "image": "loader/isoboot.bin", "load_size": 4, "emulation": "none", "hybrid_mbr": True}
	assert document["setup"] == {"cabinets": ["reactos.cab"], "hive_infs": ["caroots.inf", "registry.inf"], "unattended": False}
	assert document["files"] == 15  # the fixture's 14 files and the cabinet the test makes; the boot catalogue is hidden


def test_a_tree_with_the_old_pipelines_cabinet_is_an_rl_disc(rl_iso, work):
	assert probe(rl_iso, work)["kind"] == "rl-disc"


def test_a_disc_without_the_forks_marks_is_unknown(tmp_path, work):
	import fakedisc

	tree = fakedisc.build_tree(tmp_path / "tree", tmp_path, drop=("README-AFTERGLOW.txt",))
	iso = fakedisc.write_iso(tree, tmp_path / "other.iso")
	assert probe(iso, work)["kind"] == "unknown"
	iso = fakedisc.write_iso(tree, tmp_path / "other2.iso", publisher="Someone else")
	assert probe(iso, work)["kind"] == "unknown"


def test_a_text_file_and_a_missing_file_are_base_missing(tmp_path, work):
	text = tmp_path / "notes.txt"
	text.write_text("not a disc")
	for path in (text, tmp_path / "gone.iso", tmp_path):
		with pytest.raises(EngineError) as refused:
			probe(path, work)
		assert refused.value.code == "base.missing"


def test_the_command_prints_canonical_json_and_exits_1_for_a_text_file(synthetic_iso, tmp_path, capsys):
	assert cli.main(["--work", str(tmp_path / "work"), "probe", str(synthetic_iso), "--json"]) == 0
	out = capsys.readouterr().out
	assert json.loads(out)["kind"] == "afterglow-fork" and out.endswith("}\n")
	assert cli.main(["--work", str(tmp_path / "work"), "probe", str(synthetic_iso)]) == 0
	assert "afterglow-fork" in capsys.readouterr().out
	text = tmp_path / "notes.txt"
	text.write_text("x")
	assert cli.main(["--work", str(tmp_path / "work"), "probe", str(text)]) == 1
	assert "base.missing" in capsys.readouterr().err


@pytest.mark.disc
def test_the_proxy_disc_is_a_fork_disc_with_its_features(proxy_iso, work):
	document = probe(proxy_iso, work)
	assert document["kind"] == "afterglow-fork" and document["files"] == 1320
	assert document["features"] == ["optional-droid", "optional-gecko", "optional-winevdm", "savers", "themes-10", "typography", "ui-font"]
	assert document["iso"]["size"] == 432013312 and document["iso"]["sha256"].startswith("832958e5f0b917b6")
	assert document["boot"]["hybrid_mbr"] and document["setup"]["cabinets"] == ["reactos.cab"]
