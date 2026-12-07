// The Remix Builder engine as a library: the command table, the core every command uses and the host layer.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine` reads, rewrites and verifies Afterglow discs. The binary is `src/main.rs`: it parses
//! arguments and exits. Everything else is here so tests can call commands in-process.
//!
//! - [`cli`] and [`commands`]: the command line and one module per command.
//! - [`core`]: canonical JSON, events, errors, the log, the work folder, hashing and safe paths.
//! - [`host`]: tool discovery, processes, locks, the memory cap, signals and accelerators.
//! - [`disc`], [`recipe`], [`kit`], [`delta`], [`vm`] and [`image`]: the engine proper, built by later packages.

pub mod cli;
pub mod commands;
pub mod core;
pub mod delta;
pub mod disc;
pub mod host;
pub mod image;
pub mod kit;
pub mod recipe;
pub mod vm;

/// The engine's version while it is matched against the Python engine: locks and build manifests record it.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The commit the engine was built from (`REMIX_ENGINE_COMMIT`, else `git rev-parse HEAD`, else `unknown`).
pub const COMMIT: &str = env!("REMIX_ENGINE_COMMIT");

/// What `remix-engine --version` prints, without its newline.
pub const VERSION_LINE: &str = concat!(
	"remix-engine ",
	env!("CARGO_PKG_VERSION"),
	" (",
	env!("REMIX_ENGINE_COMMIT"),
	")"
);
