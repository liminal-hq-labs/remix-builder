// App-local widgets Lintel lacks: an image view and a fixed-column table (RMX-37).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! App-local widgets (RMX-37, RMX-80). Lintel has no image widget and no table, so the app builds both on
//! Lintel's public API: [`image::ImageView`] and [`table::table`].

pub mod image;
pub mod table;
