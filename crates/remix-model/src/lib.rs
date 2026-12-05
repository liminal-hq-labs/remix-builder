// The remix folder model: layout, ownership and the recipe types the CLI and the app share.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The remix folder model (SPEC "The remix folder", `docs/remix-model.md`).
//!
//! A remix is a folder: `remix.toml` (a recipe that extends the published disc's recipe),
//! `remix.lock.json`, the user's files, and `out/`, which only `remix build` writes. The CLI and
//! the app both edit the folder through this crate, so the bytes they write are the same by
//! construction (RMX-8).
//!
//! This is the scaffold: the layout and the recipe's closed choices as types. Reading, editing
//! with `toml_edit`, the ownership marker, safe paths, staged promotion and the journal are
//! WP-RMX-5's.

pub mod layout;
pub mod recipe;
