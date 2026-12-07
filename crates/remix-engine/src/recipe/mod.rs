// The recipe: the key tables, the resolved recipe, the lock file and the trim data.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The recipe: the key tables, the resolved recipe, the lock file and the trim data.

pub mod lnk_read;
pub mod lockfile;
#[allow(clippy::module_inception)]
pub mod recipe;
pub mod schema;
pub mod trim_apply;
pub mod trim_data;
pub mod trim_filter;
pub mod trim_resolve;
