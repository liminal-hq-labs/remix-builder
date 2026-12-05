// The closed choices of the remix recipe keys, as types.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The closed choices of the remix recipe keys (`docs/recipe-keys.md`).
//!
//! Only the choices are here. Every key is validated against `rl schema --json`, never against a
//! second copy of the rules in Rust (RMX-2); these types are what the app's controls and the
//! CLI's messages are made from.

/// `remix.distribution`: how the remix will be shared. It only shapes warnings (PLAN §3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Distribution {
	/// Just the remixer and people they know. The default.
	Private,
	/// Shared publicly.
	Public,
	/// Sold.
	Commercial,
}

/// `appearance.scheme`: the eight colour schemes the pinned Afterglow style holds (RMX-19).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
	/// Dusk, the default.
	Dusk,
	/// Dusk light.
	DuskLight,
	/// Ember.
	Ember,
	/// Ember light.
	EmberLight,
	/// Aurora.
	Aurora,
	/// Aurora light.
	AuroraLight,
	/// Graphite.
	Graphite,
	/// Graphite light.
	GraphiteLight,
}

impl Scheme {
	/// Every scheme, in the order the app lists them.
	pub const ALL: [Scheme; 8] = [
		Scheme::Dusk,
		Scheme::DuskLight,
		Scheme::Ember,
		Scheme::EmberLight,
		Scheme::Aurora,
		Scheme::AuroraLight,
		Scheme::Graphite,
		Scheme::GraphiteLight,
	];

	/// The recipe value, which is also the name of Afterglow's `desktop/schemes/<id>.reg`.
	pub fn id(self) -> &'static str {
		match self {
			Scheme::Dusk => "dusk",
			Scheme::DuskLight => "dusk-light",
			Scheme::Ember => "ember",
			Scheme::EmberLight => "ember-light",
			Scheme::Aurora => "aurora",
			Scheme::AuroraLight => "aurora-light",
			Scheme::Graphite => "graphite",
			Scheme::GraphiteLight => "graphite-light",
		}
	}

	/// The scheme a recipe value names.
	pub fn from_id(id: &str) -> Option<Scheme> {
		Scheme::ALL.into_iter().find(|scheme| scheme.id() == id)
	}
}

/// `remix.target`: what a build makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	/// A disc, as a delta on the published one. The default.
	Iso,
	/// v86 disk parts through the full `rl install` path (WP-RMX-15, later).
	V86,
}

/// `settings.wallpaper_style`: how the wallpaper fits the screen (RL-58).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallpaperFit {
	/// Fill: scale to cover and crop the centre. The default.
	Fill,
	/// Fit: scale to fit inside, with bars.
	Fit,
	/// Stretch to the screen.
	Stretch,
	/// Centre at its own size.
	Centre,
	/// Tile from the top left.
	Tile,
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn every_scheme_round_trips_through_its_id() {
		for scheme in Scheme::ALL {
			assert_eq!(Scheme::from_id(scheme.id()), Some(scheme));
		}
		assert_eq!(Scheme::from_id("indigo"), None);
	}
}
