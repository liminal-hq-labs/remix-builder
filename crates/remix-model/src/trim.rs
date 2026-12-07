// What a trim leaves off, worked out from the schema's `trim` object, for the app's S5 and its summary line.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The selection rules of `docs/trim.md` ("The keys", "The add-on rule"), read from the schema's top-level `trim` object
//! (`docs/briefs/engine/INTERFACES.md`). The engine decides what a build does (RMX-1: Rust never re-implements it); this is
//! only the arithmetic the screen needs to say what a choice is worth and which groups cannot be chosen. A test keeps it in
//! step with the committed schema's `compact` profile.

use std::collections::BTreeSet;

use crate::schema::{TrimData, TrimGroup};

/// The kit feature that lifts the add-on rule on the `iso` target (`probe`'s `addons-switch`).
pub const ADDONS_SWITCH: &str = "addons-switch";

/// The `[trim]` keys and the two things that change what they mean.
#[derive(Clone, Debug, Default)]
pub struct TrimChoice {
	/// `trim.profile`: `full` or a profile of the schema.
	pub profile: String,
	/// `trim.remove`.
	pub remove: Vec<String>,
	/// `trim.keep`.
	pub keep: Vec<String>,
	/// `remix.target`: `iso` or `v86`.
	pub target: String,
}

/// What a choice leaves off.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrimSelection {
	/// The groups left off, sorted.
	pub removed: Vec<String>,
	/// Add-on groups the profile names that a disc for the `iso` target keeps, sorted.
	pub kept_addons: Vec<String>,
	/// What the removed groups are worth on the installed system, in bytes.
	pub installed_bytes: u64,
	/// What they are worth in the `v86` image's parts, in bytes.
	pub parts_bytes: u64,
}

impl TrimData {
	/// The group called `id`.
	pub fn group(&self, id: &str) -> Option<&TrimGroup> {
		self.groups.iter().find(|group| group.id == id)
	}

	/// The groups the profile `id` leaves off (none for `full` or a profile this schema lacks).
	pub fn profile_groups(&self, id: &str) -> Vec<&TrimGroup> {
		self.profiles
			.iter()
			.find(|profile| profile.id == id)
			.map(|profile| {
				profile
					.groups
					.iter()
					.filter_map(|group| self.group(group))
					.collect()
			})
			.unwrap_or_default()
	}

	/// The first kit feature `group` needs that the kit lacks. `None` when none is lacking or no kit is known (the
	/// engine takes an unknown kit as able, and checks at build).
	pub fn missing_need<'a>(
		group: &'a TrimGroup,
		features: Option<&BTreeSet<String>>,
	) -> Option<&'a str> {
		let features = features?;
		group
			.needs
			.iter()
			.map(String::as_str)
			.find(|need| !features.contains(*need))
	}

	/// Whether `group` stays on the disc whatever the recipe says: an add-on on the `iso` target, without the fork's switch.
	pub fn addon_stays(
		group: &TrimGroup,
		target: &str,
		features: Option<&BTreeSet<String>>,
	) -> bool {
		group.addon && target != "v86" && !features.is_some_and(|set| set.contains(ADDONS_SWITCH))
	}

	/// What `choice` leaves off, as the engine's selection works it out for the user groups.
	pub fn select(
		&self,
		choice: &TrimChoice,
		features: Option<&BTreeSet<String>>,
	) -> TrimSelection {
		let mut chosen: Vec<&TrimGroup> = self
			.profile_groups(&choice.profile)
			.into_iter()
			.filter(|group| !choice.keep.contains(&group.id))
			.filter(|group| Self::missing_need(group, features).is_none())
			.collect();
		let mut kept: Vec<String> = Vec::new();
		chosen.retain(|group| {
			let stays = Self::addon_stays(group, &choice.target, features);
			if stays {
				kept.push(group.id.clone());
			}
			!stays
		});
		for id in &choice.remove {
			if let Some(group) = self.group(id)
				&& !chosen.iter().any(|have| have.id == group.id)
			{
				chosen.push(group);
			}
		}
		chosen.sort_by(|a, b| a.id.cmp(&b.id));
		kept.sort();
		TrimSelection {
			installed_bytes: chosen.iter().map(|group| group.installed_bytes).sum(),
			parts_bytes: chosen.iter().map(|group| group.parts_bytes).sum(),
			removed: chosen.iter().map(|group| group.id.clone()).collect(),
			kept_addons: kept,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::schema::Schema;

	fn choice(profile: &str, target: &str) -> TrimChoice {
		TrimChoice {
			profile: profile.into(),
			target: target.into(),
			..TrimChoice::default()
		}
	}

	#[test]
	fn the_committed_schema_lists_the_profiles_and_groups() {
		let schema = Schema::embedded();
		assert_eq!(schema.trim.profiles[0].id, "full");
		assert!(schema.trim.profiles[0].groups.is_empty());
		assert!(schema.trim.group("games").is_some());
		assert!(schema.trim.group("gecko").is_some_and(|group| group.addon));
	}

	#[test]
	fn full_leaves_nothing_off() {
		let data = Schema::embedded().trim;
		assert_eq!(
			data.select(&choice("full", "iso"), None),
			TrimSelection::default()
		);
	}

	#[test]
	fn compact_on_the_iso_target_keeps_the_add_on_and_on_v86_leaves_it_off() {
		let data = Schema::embedded().trim;
		let iso = data.select(&choice("compact", "iso"), None);
		assert_eq!(iso.kept_addons, ["gecko"]);
		assert!(!iso.removed.contains(&"gecko".to_string()));
		assert!(iso.removed.contains(&"games".to_string()));
		let v86 = data.select(&choice("compact", "v86"), None);
		assert!(v86.kept_addons.is_empty());
		assert!(v86.removed.contains(&"gecko".to_string()));
		assert!(v86.installed_bytes > iso.installed_bytes + 85_000_000);
		assert!(v86.parts_bytes > iso.parts_bytes);
		let features: BTreeSet<String> = [ADDONS_SWITCH, "optional-gecko", "optional-droid"]
			.map(String::from)
			.into();
		let lifted = data.select(&choice("compact", "iso"), Some(&features));
		assert!(lifted.removed.contains(&"gecko".to_string()));
		assert!(lifted.kept_addons.is_empty());
	}

	#[test]
	fn keep_remove_and_a_missing_feature_change_the_selection() {
		let data = Schema::embedded().trim;
		let mut picked = choice("compact", "iso");
		picked.keep = vec!["games".into()];
		picked.remove = vec!["charmap".into()];
		let selection = data.select(&picked, None);
		assert!(!selection.removed.contains(&"games".to_string()));
		assert!(selection.removed.contains(&"charmap".to_string()));
		let none: BTreeSet<String> = BTreeSet::new();
		let bare = data.select(&choice("compact", "iso"), Some(&none));
		assert!(!bare.removed.contains(&"droid".to_string()));
		let droid = data.group("droid").unwrap();
		assert_eq!(
			TrimData::missing_need(droid, Some(&none)),
			Some("optional-droid")
		);
		assert_eq!(TrimData::missing_need(droid, None), None);
	}
}
