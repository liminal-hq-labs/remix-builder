# Tests for the add-on switch on the build: `OfferAddons` in `remixreg.inf`, the payload and the install CD on the synthetic fork disc, and
# the installed-disk check reading it from the SOFTWARE hive. The selection rule is in `test_addons_switch.py`.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import json
import shutil

import pytest

import fakedisc
from hive_fixture import build_hive, dword, key
from remix_engine.commands import remix_iso
from remix_engine.vm.verify import check_disk
from test_delta_support import disc_files
from test_recipe_support import ALL_FEATURES
from test_verify_disk import KIT, LOCK, make_fat_image, put
from trim_support import TrimBase

FEATURES = [*ALL_FEATURES, "addons-switch"]
VALUE = "OfferAddons"
KEY = "Software\\Liminal HQ\\Afterglow Setup"
needs_tools = pytest.mark.skipif(
	not fakedisc.tools_present() or shutil.which("cabextract") is None, reason="needs mkisofs, gcab, xorriso and cabextract"
)


def switch_rows(payload: dict) -> list[dict]:
	return [row for row in payload["install"]["registry"] if row["name"] == VALUE]


def remixreg(path) -> str:
	return disc_files(path)["i386/remixreg.inf"].decode("utf-16")


# ---- the build --------------------------------------------------------------------------------------------------------------------------


@pytest.fixture(scope="module")
def base(tmp_path_factory):
	return TrimBase(tmp_path_factory.mktemp("addons"), features=FEATURES)


@pytest.fixture(scope="module")
def plain(tmp_path_factory):
	return TrimBase(tmp_path_factory.mktemp("addons-plain"))


@pytest.fixture(scope="module")
def built(base):
	stage = base.stage()
	sets = {"remix.target": "iso", "trim.profile": "compact", "trim.remove": ["winevdm"]}
	result = remix_iso.build(base.remix(sets), base.kit, stage, install_cd=True, work=base.work)
	return result, stage


@needs_tools
def test_the_iso_target_leaves_both_addons_off_and_writes_the_value_to_the_disc_the_install_cd_and_the_payload(base, built):
	result, stage = built
	payload = json.loads(result.payload.read_text())
	trim = payload["install"]["trim"]
	assert {"gecko", "winevdm"} <= set(trim["groups"]) and trim["kept_addons"] == []
	reactos = disc_files(result.iso)["i386/reactos.inf"]
	assert b"wine_gecko-2.40-x86.msi" not in reactos and b"winevdm_setup.exe" not in reactos
	row = switch_rows(payload)
	assert row == [
		{"hive": "machine", "root": "HKLM", "key": KEY, "name": VALUE, "type": "REG_DWORD", "data": "0", "source": "trim.addons"}
	]
	line = f'HKLM,"{KEY}","{VALUE}",0x00010001,0x00000000'
	assert line in remixreg(result.iso).splitlines() and line in remixreg(result.install_cd).splitlines()
	assert "Add-ons left off: Browser engine (Wine Gecko)" in (stage / "REMIX-CHANGES.txt").read_text()
	assert "Left on the disc and installed by Setup" not in (stage / "REMIX-CHANGES.txt").read_text()


@needs_tools
def test_the_v86_target_writes_it_too_and_a_trim_without_an_addon_does_not(base):
	v86 = remix_iso.build(base.remix({"remix.target": "v86", "trim.profile": "compact"}), base.kit, base.stage(), work=base.work)
	assert len(switch_rows(json.loads(v86.payload.read_text()))) == 1
	other = remix_iso.build(base.remix({"remix.target": "iso", "trim.remove": ["droid"]}), base.kit, base.stage(), work=base.work)
	assert switch_rows(json.loads(other.payload.read_text())) == [] and VALUE not in remixreg(other.iso)
	none = remix_iso.build(base.remix({"remix.target": "iso"}), base.kit, base.stage(), work=base.work)
	assert VALUE not in remixreg(none.iso)


@needs_tools
def test_a_kit_without_the_feature_keeps_the_iso_rule_and_writes_nothing(plain):
	result = remix_iso.build(plain.remix({"remix.target": "iso", "trim.profile": "compact"}), plain.kit, plain.stage(), work=plain.work)
	payload = json.loads(result.payload.read_text())
	assert payload["install"]["trim"]["kept_addons"] == ["gecko"] and switch_rows(payload) == []
	assert VALUE not in remixreg(result.iso)


@needs_tools
def test_the_build_is_the_same_bytes_twice(base):
	folder = base.remix({"remix.target": "iso", "trim.remove": ["gecko"]})
	one = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	two = remix_iso.build(folder, base.kit, base.stage(), work=base.work)
	assert one.iso.read_bytes() == two.iso.read_bytes() and one.payload.read_bytes() == two.payload.read_bytes()


# ---- the installed-disk check -----------------------------------------------------------------------------------------------------------


def machine_hive(value):
	values = {} if value is None else {VALUE: dword(value)}
	return build_hive({"Liminal HQ": key({}, {"Afterglow Setup": key(values)})})


def installed(tmp_path, value):
	fat = make_fat_image(tmp_path / "disk.img", 16)
	put(fat, "ReactOS/system32/config/SOFTWARE", machine_hive(value), tmp_path)
	return fat.image


@pytest.mark.parametrize(("value", "different"), [(0, 0), (1, 1), (None, 1)])
def test_the_installed_hive_must_hold_the_value(tmp_path, value, different):
	row = {"hive": "machine", "root": "HKLM", "key": KEY, "name": VALUE, "type": "REG_DWORD", "data": "0", "source": "trim.addons"}
	payload = {"base": {"kit_sha256": KIT}, "lock": {"sha256": LOCK}, "install": {"files": [], "registry": [row]}}
	result = check_disk(installed(tmp_path, value), payload)["registry"]
	assert result["checked"] == 1 and len(result["different"]) == different
