// The recipe facts the checker is given, and the input it reads.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The recipe facts (`RecipeFacts`) and the package input (`PackageInput`).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// `remix.distribution`: how the remix will be shared. This crate's own copy (RMX-35).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Distribution {
	/// Just the remixer and people they know. The default.
	#[default]
	Private,
	/// Shared publicly.
	Public,
	/// Sold.
	Commercial,
}

/// A component the user declared in the recipe.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserComponent {
	/// The component's id.
	pub id: String,
	/// The licence as declared: an SPDX expression or free text. `None` when not declared.
	#[serde(default)]
	pub licence: Option<String>,
	/// The source note, when given.
	#[serde(default)]
	pub source_note: Option<String>,
	/// Names of the licence text files the user supplied.
	#[serde(default)]
	pub licence_files: Vec<String>,
}

/// A file the user added.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserFile {
	/// Where it lands, on the disc or installed.
	pub path: String,
	/// The component it belongs to, when declared.
	#[serde(default)]
	pub component: Option<String>,
	/// Where to read its bytes, to look for a PE version resource. Never executed or loaded.
	#[serde(default)]
	pub source: Option<PathBuf>,
}

/// What the recipe says that the warnings need.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecipeFacts {
	/// `remix.distribution`.
	#[serde(default)]
	pub distribution: Distribution,
	/// `remix.contact`.
	#[serde(default)]
	pub contact: Option<String>,
	/// `sources.include`: the ids of the sources the user asked to package.
	#[serde(default)]
	pub sources_include: Vec<String>,
	/// The user's declared components.
	#[serde(default)]
	pub user_components: Vec<UserComponent>,
	/// The user's added files.
	#[serde(default)]
	pub user_files: Vec<UserFile>,
}

/// What `check` reads. Every path is read only; nothing is written.
#[derive(Clone, Copy, Debug)]
pub struct PackageInput<'a> {
	/// The licence package folder (`out/licences/`).
	pub package: &'a Path,
	/// The kit's `disc-tree.json`.
	pub disc_tree: Option<&'a Path>,
	/// The kit's `cab-tree.json`.
	pub cab_tree: Option<&'a Path>,
	/// A folder holding the disc's notices as extracted from it.
	pub disc_notices: Option<&'a Path>,
	/// The recipe facts.
	pub facts: &'a RecipeFacts,
}
