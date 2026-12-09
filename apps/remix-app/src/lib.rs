// The Remix Builder app as a library, so the tests drive it headless; the binary only starts the shell.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Remix Builder app (SPEC "The app", `docs/app-screens.md`).
//!
//! [`app::RemixBuilder`] is an ordinary Lintel [`App`](lintel_core::app::App): the binary runs it on the shell and
//! the tests run it in the headless harness. It edits the open remix through [`session::Session`] (`remix-model`,
//! in-process, RMX-8), draws previews through `remix-preview` off the UI thread, and builds only by starting
//! `remix` as a child process (`child.rs`): it never writes `out/` and never starts the engine itself.

pub mod app;
pub mod art;
pub mod child;
pub mod choosers;
pub mod config;
pub mod dialogs;
#[cfg(feature = "drive")]
pub mod drive;
mod flow;
mod frame;
pub mod i18n;
pub mod keys;
pub mod licdata;
pub mod plain;
pub mod preview;
pub mod report;
pub mod run;
mod screens;
pub mod session;
pub mod text;
pub mod ui;
pub mod version;
pub mod widgets;

pub use app::{Msg, RemixBuilder, Screen, TrimList};
pub use text::ShellText;
