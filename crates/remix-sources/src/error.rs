// What a download or a package of sources can fail with.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The errors, each with the code `errors/catalogue.toml` knows it by.

use std::path::{Path, PathBuf};

/// A download failed.
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
	/// Downloads are off (`--offline`, or no consent): nothing was opened.
	#[error("downloads are off")]
	Refused,
	/// The bytes did not match the pinned SHA-256; the file was deleted.
	#[error("{name} does not match its SHA-256 and was deleted")]
	Mismatch {
		/// The source's id.
		name: String,
	},
	/// The network, the server or the disk failed. A partial file is kept for a resume.
	#[error("{name} could not be downloaded: {detail}")]
	Failed {
		/// The source's id.
		name: String,
		/// Why.
		detail: String,
	},
	/// The caller asked to stop. The partial file is kept.
	#[error("cancelled")]
	Cancelled,
}

impl FetchError {
	/// The code from `errors/catalogue.toml`; a cancel has none (the caller exits 130).
	pub fn code(&self) -> Option<&'static str> {
		match self {
			FetchError::Refused => Some("download.refused"),
			FetchError::Mismatch { .. } => Some("download.mismatch"),
			FetchError::Failed { .. } => Some("download.failed"),
			FetchError::Cancelled => None,
		}
	}

	/// A failure with no source named yet; [`crate::fetch`] fills the name in.
	pub fn failed(detail: impl Into<String>) -> FetchError {
		FetchError::Failed {
			name: String::new(),
			detail: detail.into(),
		}
	}
}

/// Reading the catalogue or writing the package failed.
#[derive(Debug, thiserror::Error)]
pub enum SourcesError {
	/// `sources.json` is not a catalogue.
	#[error("sources.json is not readable: {0}")]
	Catalogue(String),
	/// An included source is not in the cache.
	#[error("the source {id} is not fetched")]
	NotFetched {
		/// The source's id.
		id: String,
	},
	/// An id the catalogue does not list.
	#[error("there is no source called {id}")]
	Unknown {
		/// The id.
		id: String,
	},
	/// The remix folder cannot be packed as asked.
	#[error("{0}")]
	Folder(String),
	/// A file system operation failed.
	#[error("{path}: {source}")]
	Io {
		/// What it was working on.
		path: PathBuf,
		/// The cause.
		source: std::io::Error,
	},
}

impl SourcesError {
	/// An I/O failure on `path`.
	pub fn io(path: &Path, source: std::io::Error) -> SourcesError {
		SourcesError::Io {
			path: path.to_path_buf(),
			source,
		}
	}

	/// The code from `errors/catalogue.toml`.
	pub fn code(&self) -> &'static str {
		match self {
			SourcesError::NotFetched { .. } => "sources.unfetched",
			SourcesError::Io { source, .. } if source.kind() == std::io::ErrorKind::NotFound => {
				"file.missing"
			}
			SourcesError::Io { .. } | SourcesError::Folder(_) => "folder.unsafe",
			SourcesError::Catalogue(_) | SourcesError::Unknown { .. } => "download.failed",
		}
	}
}
