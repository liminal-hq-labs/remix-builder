// build: check, run the engine, finish the licence package, and promote out/.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix build [--test-boot] [--events]` (SPEC "Command line", "Event protocol", "Safety").
//!
//! The run takes the build lock and writes into a stage folder beside `out/`. Only when the
//! engine, the licence package, the licence check and (with `--test-boot`) the test boot have all
//! finished well is the stage promoted to `out/`, whole; any other end leaves the last `out/` as
//! it was. Stages are numbered from 1 across the run: `preflight`, the engine's seven, `package`,
//! then the test boot's two and the `v86` image's four when they run.

use std::ffi::OsString;
use std::path::PathBuf;

use remix_events::{ArtefactKind, Outcome};
use remix_model::kit::KitFiles;
use remix_model::lockfile::BuildLock;
use remix_model::stage::StagedOut;
use remix_model::{RemixFolder, hash_file, layout};

use crate::build::cancel::Cancel;
use crate::build::driver::{abort, dir_and_kit, end, ensure_kit};
use crate::build::preflight::{self, Options};
use crate::build::receipt::{
	self, ArtefactEntry, BaseInfo, EngineInfo, Finding, HostInfo, LicenceInfo, Receipt, RemixInfo,
	Tools,
};
use crate::build::relay::Reporter;
use crate::build::spawn::{Mode, run_engine};
use crate::build::{Stop, facts, now_secs, package, rfc3339, sha256_hex, sources, sums};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// The stages the engine's `remix-iso`, `remix-verify` and `remix-image` write.
const ISO_STAGES: u32 = 7;
const VERIFY_STAGES: u32 = 2;
const IMAGE_STAGES: u32 = 4;

/// What `out/SHA256SUMS` leaves out: the run's own record, which differs every time, and the test
/// boot's evidence.
const NOT_SUMMED: [&str; 6] = [
	"receipt.json",
	"build.log",
	"build.events.jsonl",
	"verify.log",
	"verify.events.jsonl",
	"test-boot",
];

struct Build<'a> {
	ctx: &'a Ctx,
	folder: RemixFolder,
	rep: Reporter,
	cancel: Cancel,
	test_boot: bool,
	stage: Option<StagedOut>,
	keep_stage: bool,
}

/// Runs `build`.
pub fn run(ctx: &Ctx, test_boot: bool, events: bool) -> Result<Reply, CliError> {
	let cancel = Cancel::install();
	let folder = match ctx.open_folder(true) {
		Ok(folder) => folder,
		Err(error) => return Ok(abort(ctx, events, error)),
	};
	let v86 = folder
		.get("remix.target")
		.and_then(|item| item.as_str().map(|text| text == "v86"))
		.unwrap_or(false);
	let total = 1
		+ ISO_STAGES
		+ 1 + if test_boot { VERIFY_STAGES } else { 0 }
		+ if v86 { IMAGE_STAGES } else { 0 };
	let mut build = Build {
		ctx,
		folder,
		rep: Reporter::new(ctx.json || events, total),
		cancel,
		test_boot,
		stage: None,
		keep_stage: false,
	};
	let result = build.execute();
	match &result {
		Err(Stop::Cancelled) => {}
		_ => {
			if !build.keep_stage
				&& let Some(stage) = build.stage.take()
			{
				stage.abandon();
			}
		}
	}
	let receipt = result.is_ok().then_some("out/receipt.json");
	let reply = end(&mut build.rep, result, receipt);
	if reply.exit == 0 && !build.rep.events_mode() {
		let iso = build
			.rep
			.artefacts
			.iter()
			.find(|artefact| artefact.kind == ArtefactKind::Iso)
			.map(|artefact| format!("out/{}", artefact.path))
			.unwrap_or_else(|| "out/".to_string());
		println!("Built {iso} (receipt: out/receipt.json)");
	}
	Ok(reply)
}

impl Build<'_> {
	fn checkpoint(&self) -> Result<(), Stop> {
		if self.cancel.requested() {
			Err(Stop::Cancelled)
		} else {
			Ok(())
		}
	}

	fn stage_path(&self) -> PathBuf {
		self.stage
			.as_ref()
			.expect("a stage was made")
			.path()
			.to_path_buf()
	}

	fn execute(&mut self) -> Result<Outcome, Stop> {
		let _lock = BuildLock::acquire(&self.folder)?;
		let started = now_secs();
		let stage = StagedOut::begin(&self.folder)?;
		self.rep.attach(stage.path(), "build")?;
		self.stage = Some(stage);
		let stage_dir = self.stage_path();

		// Preflight.
		self.rep.stage("preflight", "Check the folder and host");
		let mut report = preflight::run(
			self.ctx,
			&self.folder,
			&Options {
				test_boot: self.test_boot,
				full: true,
			},
		);
		for warning in &report.warnings {
			self.rep
				.warning(warning.code, &warning.text, Some(&warning.subject));
		}
		let target = report.target.clone();
		if !report.downloads.is_empty() {
			let names: Vec<&str> = report.downloads.iter().map(|d| d.what.as_str()).collect();
			let name = names.join(", ");
			return Err(CliError::new(
				"sources.unfetched",
				format!("{name} is ticked in Sources and not downloaded"),
			)
			.arg("name", name)
			.detail("Run remix licences fetch to download it, then build again.")
			.into());
		}
		let engine = report.engine.take();
		if let Some(error) = report.first_failure_owned() {
			return Err(error.into());
		}
		let engine = engine.expect("a preflight that passed found the engine");
		self.checkpoint()?;
		let (kit, kit_path) =
			ensure_kit(&mut self.rep, self.ctx, &engine, &self.folder, &self.cancel)?;
		self.checkpoint()?;
		let install_cd = self.test_boot || target == "v86";

		// The engine's disc.
		let mut args = vec![OsString::from("remix-iso")];
		args.extend(dir_and_kit(&self.folder, &kit_path));
		args.push(OsString::from("--out"));
		args.push(stage_dir.as_os_str().to_os_string());
		if install_cd {
			args.push(OsString::from("--install-cd"));
		}
		args.extend(["--events", "-"].map(OsString::from));
		run_engine(
			&mut self.rep,
			&engine,
			self.ctx,
			"remix-iso",
			&args,
			Mode::Events,
			&self.cancel,
		)?;
		self.checkpoint()?;

		// The licence package.
		self.rep.stage("package", "Finish the licence package");
		let recipe_facts = facts::from_recipe(self.folder.recipe_text(), self.folder.root());
		let catalogue = sources::catalogue(&kit);
		let included: Vec<&remix_sources::SourceEntry> = recipe_facts
			.sources_include
			.iter()
			.filter_map(|id| catalogue.iter().find(|source| &source.id == id))
			.collect();
		let packaged = package::assemble(self.ctx, &kit, &stage_dir, &recipe_facts, &included)?;
		for warning in &packaged.warnings {
			self.rep
				.warning(warning.code, &warning.text, Some(&warning.subject));
		}
		self.rep.artefact(ArtefactKind::Package, "licences", None);
		self.checkpoint()?;

		// The test boot.
		let mut outcome = Outcome::Built;
		if self.test_boot {
			let mut args = vec![OsString::from("remix-verify")];
			args.extend(dir_and_kit(&self.folder, &kit_path));
			args.extend([
				OsString::from("--build"),
				stage_dir.as_os_str().to_os_string(),
				OsString::from("--out"),
				stage_dir.join("test-boot").into_os_string(),
				OsString::from("--events"),
				OsString::from("-"),
			]);
			if let Err(stop) = run_engine(
				&mut self.rep,
				&engine,
				self.ctx,
				"remix-verify",
				&args,
				Mode::Events,
				&self.cancel,
			) {
				// The pictures and logs of a failed boot are what to look at.
				self.keep_stage = matches!(
					&stop,
					Stop::Failed { error, .. } if error.code == "boot.timeout" || error.code == "logon.failed"
				);
				return Err(stop);
			}
			outcome = Outcome::Verified;
			self.checkpoint()?;
		}

		// The v86 image.
		if target == "v86" {
			let mut args = vec![OsString::from("remix-image")];
			args.extend(dir_and_kit(&self.folder, &kit_path));
			args.extend([
				OsString::from("--build"),
				stage_dir.as_os_str().to_os_string(),
				OsString::from("--out"),
				stage_dir.join("v86").into_os_string(),
				OsString::from("--events"),
				OsString::from("-"),
			]);
			run_engine(
				&mut self.rep,
				&engine,
				self.ctx,
				"remix-image",
				&args,
				Mode::Events,
				&self.cancel,
			)?;
			self.checkpoint()?;
		}

		// The receipt, the sums and the promotion.
		remove_install_cd(&stage_dir)?;
		self.rep.close();
		let receipt = self.receipt(
			&kit,
			&engine,
			&target,
			outcome,
			started,
			&packaged.warnings,
			packaged.sources,
		)?;
		let receipt_sum = receipt.write(&stage_dir.join("receipt.json"))?;
		sums::write(&stage_dir, &NOT_SUMMED)?;
		// No file may be open in the stage while it is renamed; the log carries on in out/.
		self.rep.release_files();
		let stage = self.stage.take().expect("a stage was made");
		let out = self.folder.root().join(remix_model::layout::OUT);
		stage.promote()?;
		self.rep.resume_files(&out, "build")?;
		self.rep
			.artefact(ArtefactKind::Receipt, "receipt.json", Some(receipt_sum));
		Ok(outcome)
	}

	#[allow(clippy::too_many_arguments)]
	fn receipt(
		&self,
		kit: &KitFiles,
		engine: &crate::engine::Engine,
		target: &str,
		outcome: Outcome,
		started: u64,
		warnings: &[remix_licence::Finding],
		sources_packaged: Vec<String>,
	) -> Result<Receipt, CliError> {
		let root = self.folder.root();
		let stage_dir = self.stage_path();
		let lock_path = root.join(layout::LOCK);
		let lock_sha = hash_file(&lock_path).ok().map(|(sum, _)| sum);
		let recipe_sha = std::fs::read_to_string(&lock_path)
			.ok()
			.and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
			.and_then(|lock| {
				lock.pointer("/remix/sha256")
					.and_then(|value| value.as_str().map(str::to_string))
			})
			.unwrap_or_else(|| sha256_hex(self.folder.recipe_text().as_bytes()));
		let recipe = |key: &str| {
			self.folder
				.get(key)
				.and_then(|item| item.as_str().map(str::to_string))
		};
		let fork_commit = kit
			.file("kit.json")
			.and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
			.and_then(|doc| {
				doc.pointer("/fork/commit")
					.and_then(|value| value.as_str().map(str::to_string))
			});
		let base = self.folder.base();
		let artefacts: Vec<ArtefactEntry> =
			receipt::artefact_entries(&stage_dir, &self.rep.artefacts);
		Ok(Receipt {
			v: 1,
			remix: RemixInfo {
				title: recipe("remix.title").unwrap_or_default(),
				version: recipe("remix.version").unwrap_or_default(),
				folder: root.display().to_string(),
			},
			outcome: format!("{outcome:?}").to_lowercase(),
			started: rfc3339(started),
			finished: rfc3339(now_secs()),
			tools: Tools {
				remix: env!("CARGO_PKG_VERSION").to_string(),
				engine: EngineInfo {
					name: "remix-engine".to_string(),
					version: engine.version.clone(),
					commit: engine.commit.clone(),
				},
			},
			recipe_sha256: recipe_sha,
			lock_sha256: lock_sha,
			base: BaseInfo {
				kind: base.kind.clone(),
				iso_sha256: base.iso_sha256.clone(),
				kit_sha256: kit.sha256().to_string(),
				fork_commit,
			},
			target: target.to_string(),
			stages: receipt::stage_entries(&self.rep.stages),
			artefacts,
			licences: LicenceInfo {
				failures: Vec::new(),
				warnings: warnings
					.iter()
					.map(|w| Finding {
						code: w.code.to_string(),
						subject: w.subject.clone(),
					})
					.collect(),
				sources_packaged,
			},
			host: HostInfo {
				os: std::env::consts::OS.to_string(),
				arch: std::env::consts::ARCH.to_string(),
				kvm: receipt::kvm_present(),
			},
		})
	}
}

/// The install CD is for the test boot and the image only; `out/` never holds one.
fn remove_install_cd(stage: &std::path::Path) -> Result<(), CliError> {
	for entry in std::fs::read_dir(stage)
		.map_err(|error| remix_model::ModelError::io(stage, error))?
		.flatten()
	{
		if entry
			.file_name()
			.to_string_lossy()
			.ends_with(".install-cd.iso")
		{
			std::fs::remove_file(entry.path())
				.map_err(|error| remix_model::ModelError::io(&entry.path(), error))?;
		}
	}
	Ok(())
}
