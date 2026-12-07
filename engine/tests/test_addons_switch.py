# Tests for the fork's add-on switch: with the kit feature `addons-switch`, the add-on groups may leave the `iso` target too, and the
# remix writes `OfferAddons` = 0 under `HKLM\Software\Liminal HQ\Afterglow Setup` in `remixreg.inf`; without it the `iso` rule stands.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import pytest

from remix_engine.trim import data as trimdata
from remix_engine.trim import resolve
from test_recipe_support import ALL_FEATURES
from test_trim_resolve import Kit, inputs

DATA = trimdata.load()
FEATURES = [*ALL_FEATURES, "addons-switch"]


# ---- the rule ---------------------------------------------------------------------------------------------------------------------------


def selection(features=FEATURES, **kwargs):
	kit = Kit(features)
	return resolve.select(inputs(**kwargs), kit), kit


@pytest.mark.parametrize("target", ["iso", "v86"])
def test_an_addon_group_off_with_the_feature_wants_the_value_on_every_target(target):
	chosen, kit = selection(profile="compact", target=target)
	assert "gecko" in chosen.groups and chosen.kept_addons == ()
	assert resolve.switch_wanted(chosen, kit.features)


def test_without_the_feature_the_iso_rule_stands_and_nothing_is_wanted():
	chosen, kit = selection(ALL_FEATURES, profile="compact", target="iso")
	assert chosen.kept_addons == ("gecko",) and not resolve.switch_wanted(chosen, kit.features)
	v86, kit = selection(ALL_FEATURES, profile="compact", target="v86")
	assert "gecko" in v86.groups and not resolve.switch_wanted(v86, kit.features)
	assert not resolve.switch_wanted(v86, None)


def test_a_trim_without_an_addon_group_does_not_want_the_value():
	chosen, kit = selection(remove=["droid", "charmap"], target="iso")
	assert chosen.groups == ("charmap", "droid") and not resolve.switch_wanted(chosen, kit.features)
	assert not resolve.switch_wanted(selection(target="iso")[0], kit.features)


def test_naming_an_addon_on_the_iso_target_is_allowed_with_the_feature():
	kit = Kit(FEATURES)
	assert resolve.problems(inputs(remove=["winevdm", "gecko"], target="iso"), kit, DATA) == []
	assert set(resolve.select(inputs(remove=["winevdm", "gecko"], target="iso"), kit).groups) == {"gecko", "winevdm"}


def test_explain_says_what_is_written_and_why():
	words = resolve.words(inputs(remove=["winevdm", "gecko"], target="iso"), Kit(FEATURES))
	assert "OfferAddons = 0 (REG_DWORD)" in words and "Liminal HQ\\Afterglow Setup" in words and "skips them without asking" in words
	assert "OfferAddons" not in resolve.words(inputs(remove=["droid"], target="iso"), Kit(FEATURES))
	assert "OfferAddons" not in resolve.words(inputs(profile="compact", target="iso"), Kit(ALL_FEATURES))
