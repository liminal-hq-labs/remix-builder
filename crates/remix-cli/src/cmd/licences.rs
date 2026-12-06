// remix licences: the licence manager.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences list | declare | undeclare | warnings | sources | include | exclude | fetch |
//! check` (`docs/licences.md`, "The licence manager"). Only `fetch` streams events; the rest are
//! one-shot commands.

mod args;
mod check;
mod declare;
mod fetch;
mod include;
mod list;
mod load;
mod sources;
mod warnings;

pub use args::LicencesCmd;

use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// Runs one `licences` subcommand.
pub fn run(ctx: &Ctx, command: LicencesCmd) -> Result<Reply, CliError> {
	match command {
		LicencesCmd::List { files } => list::run(ctx, files),
		LicencesCmd::Declare {
			paths,
			component,
			licence,
			copyright,
			licence_file,
			source,
			source_note,
		} => declare::declare(
			ctx,
			declare::Declaration {
				paths,
				component,
				licence,
				copyright,
				licence_file,
				source,
				source_note,
			},
		),
		LicencesCmd::Undeclare { paths } => declare::undeclare(ctx, paths),
		LicencesCmd::Warnings => warnings::run(ctx),
		LicencesCmd::Sources => sources::run(ctx),
		LicencesCmd::Include { ids, all } => include::include(ctx, ids, all),
		LicencesCmd::Exclude { ids } => include::exclude(ctx, ids),
		LicencesCmd::Fetch { ids, all, yes } => fetch::run(ctx, ids, all, yes),
		LicencesCmd::Check { package } => check::run(ctx, package),
	}
}
