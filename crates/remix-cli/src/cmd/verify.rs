// verify: the test boot of the last build.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix verify [--events]` (SPEC "Command line"). It needs a promoted `out/`; the engine boots
//! it into a fresh stage folder, and only a finished run moves `test-boot/` into `out/` and
//! changes the receipt's outcome to `verified` (or `failed` when the boot itself failed).

use std::ffi::OsString;

use remix_events::{ArtefactKind, Outcome};
use remix_model::RemixFolder;
use remix_model::lockfile::BuildLock;
use remix_model::stage::StagedOut;

use crate::build::cancel::Cancel;
use crate::build::driver::{abort, dir_and_kit, end, ensure_kit};
use crate::build::preflight::{self, Options};
use crate::build::receipt::{self, Receipt};
use crate::build::relay::Reporter;
use crate::build::spawn::{Mode, run_engine};
use crate::build::{Stop, rfc3339};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

struct Verify<'a> {
	ctx: &'a Ctx,
	folder: RemixFolder,
	rep: Reporter,
	cancel: Cancel,
	stage: Option<StagedOut>,
}

/// Runs `verify`.
pub fn run(ctx: &Ctx, events: bool) -> Result<Reply, CliError> {
	let cancel = Cancel::install();
	let folder = match ctx.open_folder(true) {
		Ok(folder) => folder,
		Err(error) => return Ok(abort(ctx, events, error)),
	};
	let mut verify = Verify {
		ctx,
		folder,
		// The preflight, then `boot_install` and `boot_logon`.
		rep: Reporter::new(ctx.json || events, 3),
		cancel,
		stage: None,
	};
	let result = verify.execute();
	if !matches!(result, Err(Stop::Cancelled))
		&& let Some(stage) = verify.stage.take()
	{
		stage.abandon();
	}
	let receipt = result.is_ok().then_some("out/receipt.json");
	let reply = end(&mut verify.rep, result, receipt);
	if reply.exit == 0 && !verify.rep.events_mode() {
		println!("Verified: the test boot passed (receipt: out/receipt.json)");
	}
	Ok(reply)
}

impl Verify<'_> {
	fn execute(&mut self) -> Result<Outcome, Stop> {
		let _lock = BuildLock::acquire(&self.folder)?;
		let out = self.folder.root().join(remix_model::layout::OUT);
		let receipt_path = out.join("receipt.json");
		if !receipt_path.is_file() {
			return Err(CliError::new(
				"build.none",
				format!("{} has no build in it", out.display()),
			)
			.arg("path", out.display().to_string())
			.into());
		}
		let stage = StagedOut::begin(&self.folder)?;
		let stage_dir = stage.path().to_path_buf();
		self.rep.attach(&stage_dir, "verify")?;
		self.stage = Some(stage);

		self.rep.stage("preflight", "Check the folder and host");
		let mut report = preflight::run(
			self.ctx,
			&self.folder,
			&Options {
				test_boot: true,
				full: false,
			},
		);
		let engine = report.engine.take();
		if let Some(error) = report.first_failure_owned() {
			return Err(error.into());
		}
		let engine = engine.expect("a preflight that passed found the engine");
		if self.cancel.requested() {
			return Err(Stop::Cancelled);
		}
		let (_kit, kit_path) =
			ensure_kit(&mut self.rep, self.ctx, &engine, &self.folder, &self.cancel)?;

		let mut args = vec![OsString::from("remix-verify")];
		args.extend(dir_and_kit(&self.folder, &kit_path));
		args.extend([
			OsString::from("--build"),
			out.as_os_str().to_os_string(),
			OsString::from("--out"),
			stage_dir.join("test-boot").into_os_string(),
			OsString::from("--events"),
			OsString::from("-"),
		]);
		let ran = run_engine(
			&mut self.rep,
			&engine,
			self.ctx,
			"remix-verify",
			&args,
			Mode::Events,
			&self.cancel,
		);
		let (outcome, failure) = match ran {
			Ok(_) => ("verified", None),
			// The boot itself failed: its evidence belongs with the build.
			Err(Stop::Failed { error, emitted })
				if error.code == "boot.timeout" || error.code == "logon.failed" =>
			{
				("failed", Some(Stop::Failed { error, emitted }))
			}
			Err(stop) => return Err(stop),
		};
		self.rep.close();
		// The log files move into out/ and are not open while they do.
		self.rep.release_files();
		self.keep(&stage_dir, &out, &receipt_path, outcome)?;
		match failure {
			Some(stop) => Err(stop),
			None => Ok(Outcome::Verified),
		}
	}

	/// Moves the test boot's evidence into `out/` and records the outcome in the receipt.
	fn keep(
		&mut self,
		stage: &std::path::Path,
		out: &std::path::Path,
		receipt_path: &std::path::Path,
		outcome: &str,
	) -> Result<(), CliError> {
		let io = |path: &std::path::Path, error| remix_model::ModelError::io(path, error);
		let from = stage.join("test-boot");
		let to = out.join("test-boot");
		if from.is_dir() {
			if to.exists() {
				std::fs::remove_dir_all(&to).map_err(|error| io(&to, error))?;
			}
			std::fs::rename(&from, &to).map_err(|error| io(&from, error))?;
		}
		for name in ["verify.log", "verify.events.jsonl"] {
			let source = stage.join(name);
			if source.is_file() {
				let target = out.join(name);
				std::fs::rename(&source, &target).map_err(|error| io(&source, error))?;
			}
		}
		self.rep.resume_files(out, "verify")?;
		let mut receipt = Receipt::read(receipt_path)?;
		receipt.outcome = outcome.to_string();
		receipt.finished = rfc3339(crate::build::now_secs());
		receipt
			.stages
			.retain(|stage| !matches!(stage.id.as_str(), "boot_install" | "boot_logon"));
		receipt.stages.extend(receipt::stage_entries(
			&self
				.rep
				.stages
				.iter()
				.filter(|stage| stage.id != "preflight")
				.cloned()
				.collect::<Vec<_>>(),
		));
		receipt
			.artefacts
			.retain(|artefact| !artefact.path.starts_with("test-boot/"));
		receipt
			.artefacts
			.extend(receipt::artefact_entries(out, &self.rep.artefacts));
		let sum = receipt.write(receipt_path)?;
		self.rep
			.artefact(ArtefactKind::Receipt, "receipt.json", Some(sum));
		Ok(())
	}
}
