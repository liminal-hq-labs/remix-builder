// One module per command, and what every command receives.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Each command module has `NAME`, `HELP`, `PACKAGE`, `STUB`, an `Args` struct for `clap` and
//! `run(&Args, &Context) -> Result<i32, Failure>`. A command whose package has not landed answers
//! with [`not_built`].

use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use crate::core::errors::Failure;
use crate::core::log::{Clock, SystemClock};
use crate::core::safepaths::Policy;
use crate::host::locks::{ProcTable, SystemProcs};
use crate::host::memory::Memory;
use crate::host::process::{SystemRunner, ToolRunner};
use crate::host::signals::Signals;
use crate::host::tools::Tools;

pub mod doctor;
pub mod explain;
pub mod inventory;
pub mod kit;
pub mod lock;
pub mod probe;
pub mod remix_image;
pub mod remix_iso;
pub mod remix_verify;
pub mod schema;

/// What every command receives. A test builds one with fakes in place of the real host.
pub struct Context {
	/// The resolved work folder (empty for a command that has not been built yet).
	pub work: PathBuf,
	/// The memory cap of this process.
	pub memory: Arc<Memory>,
	/// Where the external tools are.
	pub tools: Tools,
	/// How tools are run.
	pub runner: Arc<dyn ToolRunner>,
	/// Time and sleeping.
	pub clock: Arc<dyn Clock>,
	/// The process table.
	pub procs: Arc<dyn ProcTable>,
	/// The cancel flag.
	pub signals: Signals,
	/// The paths no output may overlap.
	pub policy: Policy,
}

impl Context {
	/// The context of this process with `work` as its work folder.
	pub fn process(work: PathBuf, memory: Arc<Memory>) -> Self {
		Self {
			work,
			tools: Tools::process(),
			runner: Arc::new(SystemRunner::new(Arc::clone(&memory))),
			memory,
			clock: Arc::new(SystemClock),
			procs: Arc::new(SystemProcs),
			signals: Signals::new(),
			policy: Policy::process(),
		}
	}
}

/// The answer of a command whose package has not landed: exit 1 with `remix-engine NAME: not built yet (PACKAGE)`.
pub fn not_built(name: &str, package: &str) -> Result<i32, Failure> {
	let _ = writeln!(
		std::io::stderr(),
		"remix-engine {name}: not built yet ({package})"
	);
	Ok(1)
}
