// The app's settings file and recent remixes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Preferences and the recent list, kept in one small JSON file: `$REMIX_BUILDER_CONFIG`, else
//! `$XDG_CONFIG_HOME/remix-builder/settings.json`, else `~/.config/remix-builder/settings.json`. Nothing here is ever
//! needed to start: a missing or unreadable file is the defaults.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// How many recent remixes are kept.
pub const RECENT_KEPT: usize = 8;

/// Which theme the window uses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
	/// Dark Afterglow, the default (PLAN §4).
	#[default]
	Dark,
	/// The light Afterglow theme.
	Light,
	/// Follow the system's own setting where the shell reports it; dark until it does.
	System,
}

/// One remix opened lately.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
	/// Its title.
	pub name: String,
	/// Its folder.
	pub path: String,
	/// Seconds since the epoch when it was opened.
	pub when: u64,
}

/// What Preferences changes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
	/// The work folder; the engine's default when empty.
	pub work_folder: Option<String>,
	/// Never download.
	pub offline: bool,
	/// The memory limit for a build, in GiB.
	pub memory_gib: Option<u32>,
	/// The theme.
	pub theme: ThemeChoice,
	/// Reduce motion.
	pub reduced_motion: bool,
	/// The base disc file the person chose.
	pub base_disc: Option<String>,
	/// Remixes opened lately, newest first.
	pub recent: Vec<Recent>,
}

/// Where the settings file is, or `None` when the app keeps nothing (tests).
pub fn path() -> Option<PathBuf> {
	if let Some(path) = std::env::var_os("REMIX_BUILDER_CONFIG") {
		return (!path.is_empty()).then(|| PathBuf::from(path));
	}
	let base = std::env::var_os("XDG_CONFIG_HOME")
		.filter(|value| !value.is_empty())
		.map(PathBuf::from)
		.or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
	Some(base.join("remix-builder").join("settings.json"))
}

impl Settings {
	/// Reads the file; the defaults when it is missing or not understood.
	pub fn load() -> Settings {
		path()
			.and_then(|path| std::fs::read_to_string(path).ok())
			.and_then(|text| serde_json::from_str(&text).ok())
			.unwrap_or_default()
	}

	/// Writes the file, creating its folder; a failure is ignored because nothing depends on it.
	pub fn save(&self) {
		let Some(path) = path() else { return };
		if let Some(parent) = path.parent() {
			let _ = std::fs::create_dir_all(parent);
		}
		if let Ok(text) = serde_json::to_string_pretty(self) {
			let _ = std::fs::write(path, text + "\n");
		}
	}

	/// Puts a remix at the head of the recent list.
	pub fn remember(&mut self, name: &str, path: &str) {
		self.recent.retain(|recent| recent.path != path);
		let when = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.map_or(0, |elapsed| elapsed.as_secs());
		self.recent.insert(
			0,
			Recent {
				name: name.to_string(),
				path: path.to_string(),
				when,
			},
		);
		self.recent.truncate(RECENT_KEPT);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_recent_list_is_newest_first_and_without_repeats() {
		let mut settings = Settings::default();
		settings.remember("A", "/a");
		settings.remember("B", "/b");
		settings.remember("A", "/a");
		let names: Vec<&str> = settings.recent.iter().map(|r| r.name.as_str()).collect();
		assert_eq!(names, ["A", "B"]);
	}

	#[test]
	fn unreadable_text_is_the_defaults() {
		assert!(serde_json::from_str::<Settings>("not json").is_err());
		let parsed: Settings = serde_json::from_str("{}").unwrap();
		assert_eq!(parsed, Settings::default());
	}
}
