// The Remix Builder app as a library, so the tests drive it headless; the binary only starts the shell.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Remix Builder app (SPEC "The app", `docs/app-screens.md`).
//!
//! [`app::RemixBuilder`] is an ordinary Lintel [`App`](lintel_core::app::App): the binary runs it on the shell and
//! the tests run it in the headless harness. It edits the open remix through [`session::Session`] (`remix-model`,
//! in-process, RMX-8), draws previews through `remix-preview` off the UI thread, and never builds, never writes
//! `out/` and never starts the engine.

pub mod app;
pub mod config;
pub mod dialogs;
mod frame;
pub mod i18n;
pub mod preview;
mod screens;
pub mod session;
pub mod text;
pub mod ui;
pub mod widgets;

pub use app::{Msg, RemixBuilder, Screen};
pub use text::ShellText;
