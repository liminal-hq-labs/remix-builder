// The packaged sources: the catalogue, the cache, the downloads and the package's `source/` folder.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The packaged sources (`docs/licences.md`, "The licence manager"): the kit's `sources.json`
//! catalogue, the cache at `WORK/sources/<sha256>`, a resumable and checked fetcher, the size plan,
//! the reproducible tar of the remix folder, and the writer of `out/licences/source/`.
//!
//! [`HttpTransport`] is the only code in the workspace that opens a socket. [`Offline`] never does.
//! A source is only ever renamed into the cache once its SHA-256 matches its pin.

mod cache;
mod catalogue;
mod error;
mod fetch;
mod folder_tar;
mod package;
mod plan;
mod transport;

pub use cache::{Cache, CacheState};
pub use catalogue::{Catalogue, REMIX_FOLDER, SourceEntry};
pub use error::{FetchError, SourcesError};
pub use fetch::fetch;
pub use folder_tar::folder_tar;
pub use package::{ManifestEntry, SourceManifest, write_package_sources};
pub use plan::{SizePlan, plan};
pub use transport::{Body, HttpTransport, Offline, Transport};
