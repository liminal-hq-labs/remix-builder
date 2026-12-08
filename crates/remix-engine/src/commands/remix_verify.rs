// `remix-engine remix-verify --dir REMIX --kit KIT --build STAGE --out DIR [--events FD]`: the test boot.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine remix-verify --dir REMIX --kit KIT --build STAGE --out DIR [--events FD]`: installs the remix's test install CD onto
//! a blank disk under QEMU, waits for the first logon to report its nonce, takes screenshots and checks the installed disk against
//! the payload manifest. Writes `report.json`, `screenshots/`, `remix.log`, `serial.txt` and `qemu.log` into DIR. A port of
//! `commands/remix_verify.py`; SIGINT or SIGTERM (Unix) stops QEMU and ends with `done` `cancelled` and exit 130.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use super::Context;
use crate::core::canonical;
use crate::core::errors::{EngineError, Failure};
use crate::core::events::Events;
use crate::core::hashing::sha256_file;
use crate::core::log::log;
use crate::core::work::ensure;
use crate::host::locks::PathLock;
use crate::vm::driver::stamp;
use crate::vm::mtools::{FatImage, PARTITION_OFFSET};
use crate::vm::procinfo::{SystemHost, VmHost};
use crate::vm::serial;
use crate::vm::stages::{
	HostAccel, Install, InstallResult, Timeouts, Timing, accel_option, choose_accel, install,
	probe_accel, qemu_for, read_text,
};
use crate::vm::verify::{Checks, check_disk, expected_nonce, trim_problem};

/// The command's name on the command line.
pub const NAME: &str = "remix-verify";
/// One line of help.
pub const HELP: &str = "test-boot the remix disc under QEMU and check what it installed";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R6";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The report's `schema`.
pub const SCHEMA: u64 = 1;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// The remix folder.
	#[arg(long, value_name = "REMIX", required = true)]
	pub dir: PathBuf,
	/// The base kit (a KIT.tar).
	#[arg(long, value_name = "KIT", required = true)]
	pub kit: PathBuf,
	/// The folder `remix-iso --install-cd` wrote into.
	#[arg(long, value_name = "STAGE", required = true)]
	pub build: PathBuf,
	/// The folder the report, screenshots and logs go into.
	#[arg(long, value_name = "DIR", required = true)]
	pub out: PathBuf,
	/// Write event lines to this file descriptor; - is standard output.
	#[arg(long, value_name = "FD")]
	pub events: Option<String>,
	/// Keep the installed disk in the work folder's vm/ after the run.
	#[arg(long)]
	pub keep_disk: bool,
	/// Run without KVM, which is very slow, instead of failing with kvm.absent.
	#[arg(long)]
	pub allow_tcg: bool,
	/// How long each stage may run (default 1,800 with KVM).
	#[arg(long, value_name = "SECONDS", value_parser = crate::cli::parse_int, allow_negative_numbers = true)]
	pub timeout: Option<i64>,
}

/// Makes the install CD of a stage folder that has none, or one made from another lock: the arguments are the remix folder, the
/// kit, the stage folder and the work folder, and the answer is the install CD and its payload manifest. The disc assembler
/// (`remix-iso`, WP-RMX-R5) is the real one.
pub type BuildInstallCd = fn(&Path, &Path, &Path, &Path) -> Result<(PathBuf, PathBuf), EngineError>;

/// The builder used until `remix-iso` lands: it says so.
pub fn no_builder(
	_remix: &Path,
	_kit: &Path,
	_stage: &Path,
	_work: &Path,
) -> Result<(PathBuf, PathBuf), EngineError> {
	Err(EngineError::new(
		"not-built",
		"the install CD must be built first, and remix-iso (WP-RMX-R5) has not landed",
	))
}

/// Everything a test boot is asked to do.
pub struct VerifyOptions {
	/// The remix folder.
	pub remix_dir: PathBuf,
	/// The base kit.
	pub kit: PathBuf,
	/// The stage folder.
	pub stage: PathBuf,
	/// The output folder.
	pub out: PathBuf,
	/// Keep the disk.
	pub keep_disk: bool,
	/// Allow software emulation.
	pub allow_tcg: bool,
	/// The stages' time limits.
	pub timeouts: Timeouts,
	/// More QEMU arguments.
	pub devices: Vec<String>,
	/// The schedule.
	pub timing: Timing,
	/// What the host has, when a test says so; `None` asks this host.
	pub host_accel: Option<HostAccel>,
	/// A QEMU program name or path instead of the accelerator's choice.
	pub qemu: Option<String>,
	/// Makes the install CD when it is missing or stale.
	pub build: BuildInstallCd,
}

impl VerifyOptions {
	/// The options of a command line: Python's defaults.
	pub fn new(remix_dir: &Path, kit: &Path, stage: &Path, out: &Path) -> Self {
		Self {
			remix_dir: remix_dir.to_path_buf(),
			kit: kit.to_path_buf(),
			stage: stage.to_path_buf(),
			out: out.to_path_buf(),
			keep_disk: false,
			allow_tcg: false,
			timeouts: Timeouts::default(),
			devices: Vec::new(),
			timing: Timing::default(),
			host_accel: None,
			qemu: None,
			build: super::remix_iso::build_install_cd,
		}
	}
}

/// The report that was written and the error that failed the run, if any.
#[derive(Debug)]
pub struct VerifyResult {
	/// The report, as written.
	pub report: Value,
	/// What failed the run.
	pub error: Option<EngineError>,
	/// The kept disk.
	pub disk: Option<PathBuf>,
	/// Whether a stop was asked for (no report was written).
	pub cancelled: bool,
}

fn first_install_cd(stage: &Path) -> Option<PathBuf> {
	let mut found: Vec<PathBuf> = std::fs::read_dir(stage)
		.ok()?
		.flatten()
		.map(|entry| entry.path())
		.filter(|path| {
			path.file_name()
				.is_some_and(|name| name.to_string_lossy().ends_with(".install-cd.iso"))
		})
		.collect();
	found.sort();
	found.into_iter().next()
}

/// Why the install CD in the stage folder is not this remix's, or `None` when it is.
fn stale(payload: &Path, remix_dir: &Path) -> Option<String> {
	let name = payload.file_name().unwrap_or_default().to_string_lossy();
	let Some(recorded) = std::fs::read_to_string(payload)
		.ok()
		.and_then(|text| serde_json::from_str::<Value>(&text).ok())
		.and_then(|value| value["lock"]["sha256"].as_str().map(str::to_string))
	else {
		return Some(format!("{name} cannot be read"));
	};
	let lock = remix_dir.join("remix.lock.json");
	if lock.is_file() && sha256_file(&lock).ok().as_deref() != Some(recorded.as_str()) {
		return Some("the remix has changed since the install CD was built".into());
	}
	None
}

/// The install CD, its payload manifest and the published disc beside them. A stage folder with no install CD, or one made from
/// another lock, gets one built with the disc assembler.
pub fn locate(
	options: &VerifyOptions,
	work: &Path,
) -> Result<(PathBuf, PathBuf, Option<PathBuf>), EngineError> {
	let stage = &options.stage;
	let cd = first_install_cd(stage);
	let payload = cd.as_ref().map(|cd| {
		stage.join(
			cd.file_name()
				.unwrap_or_default()
				.to_string_lossy()
				.replace(".install-cd.iso", ".payload.json"),
		)
	});
	let mut why = match (&cd, &payload) {
		(None, _) => Some("there is no install CD in the stage folder".to_string()),
		(Some(_), Some(payload)) => stale(payload, &options.remix_dir),
		_ => None,
	};
	if let Some(payload) = payload.as_ref().filter(|payload| !payload.is_file()) {
		why = Some(format!(
			"{} is missing",
			payload.file_name().unwrap_or_default().to_string_lossy()
		));
	}
	let (cd, payload) = match why {
		Some(why) => {
			log("remix-verify", &format!("{why}; building the install CD"));
			(options.build)(&options.remix_dir, &options.kit, stage, work)?
		}
		None => (cd.unwrap_or_default(), payload.unwrap_or_default()),
	};
	let published = cd.with_file_name(
		cd.file_name()
			.unwrap_or_default()
			.to_string_lossy()
			.replace(".install-cd.iso", ".iso"),
	);
	Ok((cd, payload, published.is_file().then_some(published)))
}

/// The first thing that makes the run a failure, in words; `None` when the boot verified. A stage error comes first.
fn problems(
	result: &InstallResult,
	checks: Option<&Checks>,
	unreadable: Option<&str>,
	nonce: &str,
) -> Option<String> {
	if result.error.is_some() {
		return None;
	}
	if let Some(why) = serial::judge(&result.logon, nonce) {
		return Some(why);
	}
	let Some(checks) = checks else {
		return Some(
			unreadable
				.unwrap_or("the installed disk was not checked")
				.to_string(),
		);
	};
	let (files, registry, logon) = (&checks.files, &checks.registry, &checks.first_logon);
	if logon["done"] != json!(true) {
		return Some(
			"remix.log on the installed disk does not end with this build's 'done' line".into(),
		);
	}
	let actions = logon["actions"].as_array().cloned().unwrap_or_default();
	if let Some(bad) = actions.iter().find(|action| action["rc"] != json!(0)) {
		return Some(format!(
			"the first-logon action {} ended with a non-zero code",
			bad["id"].as_str().unwrap_or_default()
		));
	}
	let missing = files["missing"].as_array().cloned().unwrap_or_default();
	if !missing.is_empty() {
		return Some(format!(
			"{} installed file(s) are missing, the first is {}",
			missing.len(),
			missing[0].as_str().unwrap_or_default()
		));
	}
	let different = files["different"].as_array().cloned().unwrap_or_default();
	if !different.is_empty() {
		return Some(format!(
			"{} installed file(s) differ from the payload, the first is {}",
			different.len(),
			different[0]["path"].as_str().unwrap_or_default()
		));
	}
	let wrong = registry["different"]
		.as_array()
		.cloned()
		.unwrap_or_default();
	if !wrong.is_empty() {
		let text = |key: &str| wrong[0][key].as_str().unwrap_or_default().to_string();
		return Some(format!(
			"{} registry value(s) differ, the first is {} {} {}",
			wrong.len(),
			text("hive"),
			text("key"),
			text("name")
		));
	}
	trim_problem(checks.trim.as_ref())
}

fn shots_json(result: &InstallResult, out: &Path) -> Vec<Value> {
	result
		.screenshots
		.iter()
		.filter(|shot| shot.path.is_file())
		.map(|shot| {
			json!({
				"path": shot.path.strip_prefix(out).unwrap_or(&shot.path).to_string_lossy().replace('\\', "/"),
				"sha256": sha256_file(&shot.path).unwrap_or_default(),
				"stage": shot.stage,
			})
		})
		.collect()
}

/// INTERFACES.md's `test-boot/report.json`.
pub fn build_report(
	payload: &Value,
	result: &InstallResult,
	checks: Option<&Checks>,
	out: &Path,
	iso_sha256: &str,
	error: Option<&EngineError>,
) -> Value {
	let stages: Vec<Value> = ["boot_install", "boot_logon"]
		.iter()
		.filter_map(|event| {
			result.outcome(event).map(
				|outcome| json!({"id": event, "seconds": result.seconds(event), "outcome": outcome}),
			)
		})
		.collect();
	let logon = checks.map_or_else(
		|| json!({"done": false, "actions": result.logon.actions()}),
		|checks| checks.first_logon.clone(),
	);
	let mut report = json!({
		"schema": SCHEMA,
		"outcome": if error.is_some() { "failed" } else { "verified" },
		"nonce": expected_nonce(payload),
		"iso_sha256": iso_sha256,
		"stages": stages,
		"first_logon": logon,
		"files": checks.map_or(json!({"checked": 0, "missing": [], "different": []}), |c| c.files.clone()),
		"registry": checks.map_or(json!({"checked": 0, "different": []}), |c| c.registry.clone()),
		"screenshots": shots_json(result, out),
		"qemu": if result.qemu.is_null() { json!({}) } else { result.qemu.clone() },
	});
	if let Some(trim) = checks.and_then(|checks| checks.trim.as_ref()) {
		report["trim"] = trim.clone();
	}
	if let Some(error) = error {
		report["error"] = json!(error.code);
		report["message"] = json!(error.message);
	}
	report
}

fn write_logs(result: &InstallResult, checks: Option<&Checks>, out: &Path) -> std::io::Result<()> {
	let serials: Vec<String> = result
		.serials
		.iter()
		.map(|(name, path)| {
			format!(
				"--- serial, stage {name} ---\n{}",
				read_text(path).unwrap_or_default()
			)
		})
		.collect();
	std::fs::write(out.join("serial.txt"), serials.join("\n"))?;
	let machines: Vec<String> = result
		.stages
		.iter()
		.map(|record| {
			format!(
				"--- stage {} ---\n{}",
				record.stage.name, record.machine_log
			)
		})
		.collect();
	std::fs::write(out.join("qemu.log"), machines.join("\n"))?;
	for (name, text) in checks
		.map(|checks| checks.logs.as_slice())
		.unwrap_or_default()
	{
		if let Some(text) = text {
			std::fs::write(out.join(name), text)?;
		}
	}
	Ok(())
}

fn io_error(what: &str, path: &Path, error: std::io::Error) -> EngineError {
	EngineError::new(
		"file.missing",
		format!("{what} {}: {error}", path.display()),
	)
}

/// Test-boots the remix and writes the report into `options.out`. The run holds `locks/qemu.lock` of the work folder, so only one
/// QEMU runs at a time (`build.locked` otherwise). A failed boot or check is in the result's `error`, with the report written.
pub fn verify(
	options: &VerifyOptions,
	context: &Context,
	host: Arc<dyn VmHost>,
	events: Option<&mut Events>,
) -> Result<VerifyResult, EngineError> {
	let locks = ensure(&context.work, &["locks"])
		.map_err(|error| io_error("cannot make", &context.work.join("locks"), error))?;
	let _lock = PathLock::new(
		locks.join("qemu.lock"),
		format!("remix-verify {}", options.remix_dir.display()),
	)
	.with_procs(Arc::clone(&context.procs))
	.with_clock(Arc::clone(&context.clock))
	.acquire()?;
	run_verify(options, context, host, events)
}

fn run_verify(
	options: &VerifyOptions,
	context: &Context,
	host: Arc<dyn VmHost>,
	mut events: Option<&mut Events>,
) -> Result<VerifyResult, EngineError> {
	let out = &options.out;
	let (cd, payload_path, published) = locate(options, &context.work)?;
	let payload: Value = std::fs::read_to_string(&payload_path)
		.map_err(|error| io_error("cannot read", &payload_path, error))
		.and_then(|text| {
			serde_json::from_str(&text).map_err(|error| {
				EngineError::new(
					"file.missing",
					format!("{} is not JSON: {error}", payload_path.display()),
				)
			})
		})?;
	let nonce = expected_nonce(&payload);
	let shots = out.join("screenshots");
	if out.exists() {
		let _ = std::fs::remove_dir_all(&shots);
	}
	std::fs::create_dir_all(&shots).map_err(|error| io_error("cannot make", &shots, error))?;
	let run_dir = ensure(&context.work, &["vm"])
		.map_err(|error| io_error("cannot make", &context.work.join("vm"), error))?
		.join(format!(
			"run-{}-{}",
			stamp(context.clock.as_ref()),
			std::process::id()
		));
	std::fs::create_dir_all(&run_dir).map_err(|error| io_error("cannot make", &run_dir, error))?;
	let disk = run_dir.join("disk.img");
	let expected = payload["install"]["first_logon"]["actions"]
		.as_array()
		.map_or(0, Vec::len);
	log(
		"remix-verify",
		&format!(
			"installing {} (nonce {nonce}) on {}",
			cd.file_name().unwrap_or_default().to_string_lossy(),
			disk.display()
		),
	);
	let hostaccel = options.host_accel.unwrap_or_else(|| {
		probe_accel(
			context.runner.as_ref(),
			context.tools.find("qemu-system-x86_64").as_ref(),
		)
	});
	let accel = match choose_accel(options.allow_tcg, hostaccel) {
		Ok(accel) => accel,
		Err(error) => {
			let _ = std::fs::remove_dir_all(&run_dir);
			return Err(error);
		}
	};
	let qemu_name = options
		.qemu
		.clone()
		.unwrap_or_else(|| qemu_for(accel).to_string());
	let qemu = context
		.tools
		.find(&qemu_name)
		.map(|found| found.path)
		.or_else(|| {
			let given = Path::new(&qemu_name);
			given.is_file().then(|| given.to_path_buf())
		});
	let _ = accel_option(accel);
	let setup = Install {
		iso: &cd,
		disk: &disk,
		run_dir: &run_dir.join("machines"),
		shots_dir: &shots,
		devices: &options.devices,
		memory_mb: 768,
		timeouts: options.timeouts,
		expected_actions: expected,
		accel,
		qemu,
		qemu_name: &qemu_name,
		timing: options.timing,
		stage_titles: ["Install the test disc", "Log on for the first time"],
		host,
		clock: Arc::clone(&context.clock),
		runner: Arc::clone(&context.runner),
		tools: &context.tools,
		signals: &context.signals,
		validate_disk: true,
	};
	let result = install(&setup, events.as_deref_mut());
	let kept = |disk: PathBuf| options.keep_disk.then_some(disk);
	if result.cancelled {
		log(
			"remix-verify",
			"stopped; the machine was ended and no report was written",
		);
		let _ = write_logs(&result, None, out);
		if !options.keep_disk {
			let _ = std::fs::remove_dir_all(&run_dir);
		}
		return Ok(VerifyResult {
			report: Value::Null,
			error: None,
			disk: kept(disk),
			cancelled: true,
		});
	}
	let (mut checks, mut unreadable) = (None, None);
	if disk.exists() && !result.stages.is_empty() {
		let fat = FatImage::new(
			&disk,
			PARTITION_OFFSET,
			Arc::clone(&context.runner),
			context.tools.clone(),
		);
		match check_disk(&fat, &payload) {
			Ok(found) => checks = Some(found),
			Err(error) => unreadable = Some(format!("the installed disk cannot be read: {error}")),
		}
	}
	let mut error = result.error.clone();
	if error.is_none()
		&& let Some(why) = problems(&result, checks.as_ref(), unreadable.as_deref(), &nonce)
	{
		error = Some(EngineError::new("logon.failed", why));
	}
	write_logs(&result, checks.as_ref(), out)
		.map_err(|e| io_error("cannot write the logs in", out, e))?;
	let iso_sha = sha256_file(published.as_deref().unwrap_or(&cd))
		.map_err(|e| io_error("cannot read", &cd, e))?;
	let report = build_report(
		&payload,
		&result,
		checks.as_ref(),
		out,
		&iso_sha,
		error.as_ref(),
	);
	let report_path = out.join("report.json");
	canonical::write(&report_path, &report, false)
		.map_err(|e| io_error("cannot write", &report_path, e))?;
	if let Some(events) = events {
		let _ = events.artefact(
			"report",
			"report.json",
			&sha256_file(&report_path).unwrap_or_default(),
		);
		if let Some(error) = &error {
			let _ = events.engine_error(error);
		}
		let _ = events.done(
			report["outcome"].as_str().unwrap_or("failed"),
			Some("report.json"),
		);
	}
	if options.keep_disk {
		log(
			"remix-verify",
			&format!("the installed disk is kept in {}", run_dir.display()),
		);
	} else {
		let _ = std::fs::remove_dir_all(&run_dir);
	}
	Ok(VerifyResult {
		report,
		error,
		disk: kept(disk),
		cancelled: false,
	})
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let mut events = Events::open(args.events.as_deref())?;
	context.signals.install();
	let host: Arc<dyn VmHost> = Arc::new(SystemHost::new(
		Arc::clone(&context.memory),
		Arc::clone(&context.runner),
	));
	let mut options = VerifyOptions::new(&args.dir, &args.kit, &args.build, &args.out);
	options.keep_disk = args.keep_disk;
	options.allow_tcg = args.allow_tcg;
	if let Some(seconds) = args.timeout.filter(|seconds| *seconds != 0) {
		options.timeouts = Timeouts::all(seconds);
	}
	options.qemu = std::env::var("REMIX_QEMU")
		.ok()
		.filter(|name| !name.is_empty());
	if context.memory.applied().is_some()
		&& !crate::host::memory::Memory::enforced()
		&& let Some(events) = events.as_mut()
	{
		let _ = events.log(
			"warn",
			"the memory limit is recorded and not enforced on this host",
		);
	}
	let outcome = match verify(&options, context, host, events.as_mut()) {
		Ok(outcome) => outcome,
		Err(error) => {
			if let Some(events) = events.as_mut() {
				let _ = events.engine_error(&error);
				let _ = events.done("failed", None);
			}
			return Err(error.into());
		}
	};
	if outcome.cancelled {
		if let Some(events) = events.as_mut() {
			let _ = events.done("cancelled", None);
		}
		return Ok(130);
	}
	log(
		"remix-verify",
		&format!(
			"{}: {}",
			outcome.report["outcome"].as_str().unwrap_or("failed"),
			args.out.join("report.json").display()
		),
	);
	match outcome.error {
		Some(error) => Err(error.into()),
		None => Ok(0),
	}
}
