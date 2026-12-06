// The closed choices of the remix recipe keys, as types.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The closed choices of the remix recipe keys (`docs/recipe-keys.md`).
//!
//! Only the choices the app and the command line need at compile time are here. Every key is
//! validated against the engine's schema (`remix-engine schema --json`, embedded as
//! [`crate::Schema`]), never against a second copy of the rules in Rust (RMX-2). The colour
//! schemes are not a type: the schema's `choices` for `appearance.scheme` are the list (the fork
//! has ten, Indigo and Indigo light among them).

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

/// `remix.target`: what a build makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
	/// A disc, as a delta on the published one. The default.
	Iso,
	/// `v86` disk parts for Quill's try-me page (RMX-75).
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
