// The remix folder model: layout, ownership, the schema, safe paths, the journal and editing in transactions.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The remix folder model (SPEC "The remix folder", `docs/remix-model.md`).
//!
//! A remix is a folder: `remix.toml` (a recipe that extends the published disc's recipe),
//! `remix.lock.json`, the user's files, and `out/`, which only `remix build` writes. The CLI and
//! the app both edit the folder through this crate, so the bytes they write are the same by
//! construction (RMX-8): every edit runs in a transaction that writes to temporary files, renames
//! them into place and appends one entry to the journal.
//!
//! The recipe's rules live in the engine; this crate embeds the schema the engine prints and
//! validates against it (RMX-71). It has no toolkit dependency, so it builds on every host.

pub mod destination;
mod diff;
mod error;
mod folder;
pub mod kit;
pub mod layout;
pub mod lockfile;
pub mod patterns;
pub mod recipe;
pub mod safe;
pub mod schema;
pub mod stage;
mod tomledit;
pub mod trim;
mod value;

pub mod journal;

pub use diff::recipe_diff;
pub use error::ModelError;
pub use folder::hash_file;
pub use folder::{
	BaseSpec, Change, ComponentSpec, FileRecord, InitOptions, ItemKind, KeyChange, RemixFolder,
	ShortcutSpec, Snapshot, Tx,
};
pub use journal::{Journal, JournalEntry};
pub use patterns::Pattern;
pub use safe::SafetyContext;
pub use schema::Schema;
