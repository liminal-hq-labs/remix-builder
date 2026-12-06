// The app's own artwork: the logo drawn as vectors, and the desktop pictures for the pattern cards.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Artwork (RMX-40x). [`logo::Logo`] is the Remix Builder icon (`packaging/app/remix-builder.svg`) drawn from Lintel's
//! fills, strokes and clips; [`previews`] draws the real desktop mock for a pattern and keeps it. Every picture
//! reaches the screen through the image view (`widgets/image.rs`), which is the one place to change when Lintel's
//! `PaintCx` can draw a bitmap.

pub mod logo;
pub mod previews;
