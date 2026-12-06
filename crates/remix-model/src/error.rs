// The model's errors, each with the catalogue code and placeholders the command line shows.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Errors from the remix folder model. Each has a [`code`](ModelError::code) from
//! `errors/catalogue.toml` and the [`args`](ModelError::args) its "what to do" fills in.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Everything the model can refuse or fail at.
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
	/// A folder `remix` will not write.
	#[error("{path}: {reason}")]
	Unsafe {
		/// The folder.
		path: PathBuf,
		/// Why not.
		reason: String,
	},
	/// No `.remix/owned` here.
	#[error("{path} is not a remix folder (it has no .remix/owned)")]
	NotRemix {
		/// The folder.
		path: PathBuf,
	},
	/// `init` into a folder with files and no marker.
	#[error("{path} is not empty and was not made by remix")]
	NotEmpty {
		/// The folder.
		path: PathBuf,
	},
	/// No such pattern.
	#[error("there is no pattern called {id:?}")]
	PatternUnknown {
		/// The id asked for.
		id: String,
	},
	/// The pattern needs something the base lacks.
	#[error("pattern {pattern:?} needs {needs}, which this base does not have")]
	PatternNeeds {
		/// The pattern.
		pattern: String,
		/// What it needs.
		needs: String,
	},
	/// Not in the schema.
	#[error("{key} is not a recipe key")]
	KeyUnknown {
		/// The key.
		key: String,
	},
	/// The value was refused.
	#[error("{key}: {reason}")]
	KeyInvalid {
		/// The key.
		key: String,
		/// Why.
		reason: String,
	},
	/// The base or the kit cannot apply the key.
	#[error("{key}: {reason}")]
	KeyUnsupported {
		/// The key.
		key: String,
		/// Why.
		reason: String,
	},
	/// A name already there.
	#[error("{name} is already in the remix")]
	ItemExists {
		/// The name.
		name: String,
	},
	/// A name not there.
	#[error("{name} is not in the remix")]
	ItemMissing {
		/// The name.
		name: String,
	},
	/// The folder was written against another schema.
	#[error("the folder was written against another schema")]
	SchemaDrift,
	/// The kit's own sums fail, or it names another disc.
	#[error("the kit does not match: {detail}")]
	KitMismatch {
		/// What failed.
		detail: String,
	},
	/// A file the recipe names is not in the folder.
	#[error("{path} is not in the folder")]
	FileMissing {
		/// The path.
		path: PathBuf,
	},
	/// Another build holds the folder.
	#[error("another build (process {pid}) is using this folder")]
	BuildLocked {
		/// The first build's process id.
		pid: String,
	},
	/// A picture could not be read.
	#[error("{path} could not be read as a picture: {reason}")]
	ImageUnreadable {
		/// The file.
		path: PathBuf,
		/// Why.
		reason: String,
	},
	/// A file system operation failed.
	#[error("{path}: {source}")]
	Io {
		/// What it was working on.
		path: PathBuf,
		/// The cause.
		source: std::io::Error,
	},
}

impl ModelError {
	/// An I/O failure on `path`.
	pub fn io(path: &Path, source: std::io::Error) -> Self {
		ModelError::Io {
			path: path.to_path_buf(),
			source,
		}
	}

	/// A refused value for `key`.
	pub fn invalid(key: &str, reason: impl Into<String>) -> Self {
		ModelError::KeyInvalid {
			key: key.to_string(),
			reason: reason.into(),
		}
	}

	/// The code from `errors/catalogue.toml`. A file system failure is reported as `folder.unsafe`
	/// with its cause as the reason, or `file.missing` when the file is not there.
	pub fn code(&self) -> &'static str {
		match self {
			ModelError::Unsafe { .. } => "folder.unsafe",
			ModelError::NotRemix { .. } => "folder.not-remix",
			ModelError::NotEmpty { .. } => "folder.not-empty",
			ModelError::PatternUnknown { .. } => "pattern.unknown",
			ModelError::PatternNeeds { .. } => "pattern.needs",
			ModelError::KeyUnknown { .. } => "key.unknown",
			ModelError::KeyInvalid { .. } => "key.invalid",
			ModelError::KeyUnsupported { .. } => "key.unsupported",
			ModelError::ItemExists { .. } => "item.exists",
			ModelError::ItemMissing { .. } => "item.missing",
			ModelError::SchemaDrift => "schema.drift",
			ModelError::KitMismatch { .. } => "kit.mismatch",
			ModelError::FileMissing { .. } => "file.missing",
			ModelError::BuildLocked { .. } => "build.locked",
			ModelError::ImageUnreadable { .. } => "image.unreadable",
			ModelError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
				"file.missing"
			}
			ModelError::Io { .. } => "folder.unsafe",
		}
	}

	/// The placeholders the catalogue entry for [`code`](ModelError::code) fills in.
	pub fn args(&self) -> BTreeMap<String, String> {
		let mut args = BTreeMap::new();
		let mut put = |name: &str, value: String| {
			args.insert(name.to_string(), value);
		};
		match self {
			ModelError::Unsafe { path, reason } => {
				put("path", path.display().to_string());
				put("reason", reason.clone());
			}
			ModelError::NotRemix { path }
			| ModelError::NotEmpty { path }
			| ModelError::FileMissing { path } => put("path", path.display().to_string()),
			ModelError::PatternUnknown { id } => put("pattern", id.clone()),
			ModelError::PatternNeeds { pattern, needs } => {
				put("pattern", pattern.clone());
				put("needs", needs.clone());
			}
			ModelError::KeyUnknown { key } => put("key", key.clone()),
			ModelError::KeyInvalid { key, reason } | ModelError::KeyUnsupported { key, reason } => {
				put("key", key.clone());
				put("reason", reason.clone());
			}
			ModelError::ItemExists { name } | ModelError::ItemMissing { name } => {
				put("name", name.clone())
			}
			ModelError::SchemaDrift => {}
			ModelError::KitMismatch { detail } => put("detail", detail.clone()),
			ModelError::BuildLocked { pid } => put("pid", pid.clone()),
			ModelError::ImageUnreadable { path, .. } => put("path", path.display().to_string()),
			ModelError::Io { path, source } => {
				put("path", path.display().to_string());
				put("reason", source.to_string());
			}
		}
		args
	}
}
