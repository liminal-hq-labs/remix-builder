// Builds the `v86` image: install the remix's test install CD on a sparse raw disk, cold-boot the finished disk, put a copy into its
// normal form and cut it into zstd parts, with the manifests Quill's Try ReactOS page reads.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `image/build.py` (INTERFACES.md, "The `v86` output"). The install runs through R6's driver and stages; the cold boot, the
//! normal form and the parts are this package's. The machine, the clock and the cold boot are injected, so the tests of the pipeline
//! run with no QEMU.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;

use serde_json::{Map, Value, json};

use super::coldboot::{
	ColdBoot, ColdBootResult, INTERVAL, MINIMUM, POWER_OFF_WAIT, cold_boot, looks_like_desktop,
	temporary_folder,
};
use super::normalform::{NORMAL_FORM_VERSION, apply_normal_form};
use super::partition::partition_offset;
use super::parts::{PartsError, Zstd, make_parts, read_back};
use super::zerofree::{copy_sparse, dig_holes, zero_free_clusters};
use crate::commands::Context;
use crate::commands::remix_verify::{BuildInstallCd, VerifyOptions, locate};
use crate::core::canonical;
use crate::core::errors::EngineError;
use crate::core::events::{Events, python_repr};
use crate::core::hashing::sha256_file;
use crate::core::log::{Clock, civil, log};
use crate::core::safepaths::{Kind, MARKER, StagedOutput, validate_output};
use crate::core::work::ensure;
use crate::delta::build::EPOCH;
use crate::host::accel::Accel;
use crate::host::locks::PathLock;
use crate::kit::kit::Kit;
use crate::recipe::recipe::{self, Resolved};
use crate::vm::driver::{VmError, stamp};
use crate::vm::hive::Hive;
use crate::vm::mtools::FatImage;
use crate::vm::procinfo::{SystemHost, VmHost};
use crate::vm::serial;
use crate::vm::stages::{
	HostAccel, Install, InstallResult, Timeouts, Timing, choose_accel, install, probe_accel,
	qemu_for,
};
use crate::vm::verify::{Checks, check_disk, expected_nonce, trim_problem};

/// The manifests' `schema`.
pub const SCHEMA: u64 = 1;
/// The four stages the events announce, by id and title.
pub const STAGES: [(&str, &str); 4] = [
	("image_install", "Install the remix on a disk"),
	("image_logon", "Log on and boot the finished disk"),
	(
		"image_normal",
		"Put a copy of the disk into its normal form",
	),
	("image_parts", "Write and check the parts"),
];
/// Setup's own need; the machine the image runs on is `[image] memory_mb`.
pub const INSTALL_MEMORY_MB: u32 = 768;
/// The installed disk's file system.
pub const FILESYSTEM: &str = "FAT32";
const WINLOGON: &str = r"Microsoft\Windows NT\CurrentVersion\Winlogon";
const ENVIRONMENT: &str = r"ControlSet001\Control\Session Manager\Environment";
const RUN_ONCE: &str = r"Microsoft\Windows\CurrentVersion\RunOnce";
const TEST_MARKER: &str = "REMIX_TESTBOOT";
const CONFIG: &str = "ReactOS/system32/config";

/// `--extra KEY=VALUE` as a map: a key of `[a-z0-9_]+`, a value of printable ASCII up to 200 characters, each key once.
pub fn validate_extra(pairs: &[String]) -> Result<BTreeMap<String, String>, EngineError> {
	let mut found = BTreeMap::new();
	for pair in pairs {
		let (key, value) = match pair.split_once('=') {
			Some((key, value)) => (key, Some(value)),
			None => (pair.as_str(), None),
		};
		let key_ok = !key.is_empty()
			&& key
				.bytes()
				.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
		let Some(value) = value.filter(|_| key_ok) else {
			return Err(EngineError::new(
				"key.invalid",
				format!(
					"--extra wants KEY=VALUE with a key of lower-case letters, digits and underscores, not {}",
					python_repr(key)
				),
			));
		};
		if value.len() > 200 || !value.bytes().all(|byte| (0x20..=0x7e).contains(&byte)) {
			return Err(EngineError::new(
				"key.invalid",
				format!(
					"--extra {key}: the value must be printable ASCII of at most 200 characters"
				),
			));
		}
		if found.insert(key.to_string(), value.to_string()).is_some() {
			return Err(EngineError::new(
				"key.invalid",
				format!("--extra {key} is given twice"),
			));
		}
	}
	Ok(found)
}

/// The commit the engine was built from, or an empty string when the build knew none.
pub fn engine_commit() -> String {
	match crate::COMMIT {
		"unknown" => String::new(),
		commit => commit.to_string(),
	}
}

/// What the recipe says about the image.
#[derive(Debug, Clone)]
pub struct Settings {
	/// The raw disk's size in MiB.
	pub size_mib: u64,
	/// The parts' chunk size in bytes.
	pub chunk: u64,
	/// The zstd level.
	pub level: i64,
	/// The sound card (`ac97` or none).
	pub audio: String,
	/// The memory the image's machine runs with.
	pub memory_mb: u32,
	/// The remix's title.
	pub title: String,
	/// The recipe's hash.
	pub remix_sha256: String,
	/// The pattern the remix was made from.
	pub pattern: String,
}

impl Settings {
	/// The extra QEMU arguments the sound card asks for: the card on QEMU's `none` backend, so the guest's sound plays in real time on
	/// any host. Left to QEMU, a host whose backend cannot open a stream (a CI runner) gives a card that never takes a sample, and the
	/// guest's shutdown waits for its logoff sound for ever (RMX-381).
	pub fn devices(&self) -> Vec<String> {
		if self.audio == "ac97" {
			[
				"-audiodev",
				"none,id=remix-audio",
				"-device",
				"AC97,audiodev=remix-audio",
			]
			.map(String::from)
			.to_vec()
		} else {
			Vec::new()
		}
	}
}

/// The settings of a resolved recipe.
pub fn settings_of(resolved: &Resolved) -> Settings {
	let number = |key: &str| resolved.value(key).as_i64().unwrap_or(0);
	Settings {
		size_mib: number("image.size_mib") as u64,
		chunk: number("image.chunk") as u64,
		level: number("image.level"),
		audio: resolved.text("image.audio"),
		memory_mb: number("image.memory_mb") as u32,
		title: resolved.text("remix.title"),
		remix_sha256: resolved.sha256(),
		pattern: resolved.text("remix.pattern"),
	}
}

type Made = (Value, Value, Value, Option<PathBuf>, Vec<(String, String)>);

/// What a run made: the manifests as written, where the folder is and the facts a hand run records.
#[derive(Debug)]
pub struct ImageResult {
	/// `parts/manifest.json`.
	pub manifest: Value,
	/// `build-manifest.json`.
	pub build_manifest: Value,
	/// `image.json`.
	pub image: Value,
	/// The output folder.
	pub out: PathBuf,
	/// The raw disk, when it was asked for.
	pub kept_image: Option<PathBuf>,
	/// The cold boot's picture of the desktop.
	pub desktop: Option<PathBuf>,
	/// The automatic-logon values of the installed disk (the password only as `(set)`).
	pub winlogon: Vec<(String, String)>,
	/// The pictures copied to `--shots`.
	pub screenshots: Vec<PathBuf>,
}

/// How a run ended.
#[derive(Debug)]
pub enum Built {
	/// The image was made.
	Done(Box<ImageResult>),
	/// A stop was asked for; the machine was ended and nothing was written.
	Cancelled,
}

/// What is asked of a cold boot, for a test to answer without a machine.
pub type ColdBootHook =
	Arc<dyn Fn(&Path, &Path, &ColdBoot) -> Result<ColdBootResult, VmError> + Send + Sync>;

/// Everything a run is asked to do.
pub struct ImageOptions {
	/// The remix folder.
	pub remix_dir: PathBuf,
	/// The base kit.
	pub kit: PathBuf,
	/// The folder `remix-iso --install-cd` wrote into.
	pub stage: PathBuf,
	/// The output folder.
	pub out: PathBuf,
	/// `--extra KEY=VALUE`.
	pub extra: Vec<String>,
	/// Keep the raw disk.
	pub keep_image: bool,
	/// Allow software emulation.
	pub allow_tcg: bool,
	/// The install stages' time limits.
	pub timeouts: Timeouts,
	/// A folder to copy the pictures to.
	pub shots: Option<PathBuf>,
	/// The install's schedule.
	pub timing: Timing,
	/// The `built` field (the one wall-clock value), when a test fixes it.
	pub built: Option<String>,
	/// What the host has, when a test says so; `None` asks this host.
	pub host_accel: Option<HostAccel>,
	/// A QEMU program name or path instead of the accelerator's choice.
	pub qemu: Option<String>,
	/// Makes the install CD when it is missing or stale.
	pub build_cd: BuildInstallCd,
	/// How long the cold boot waits for a desktop.
	pub cold_timeout: f64,
	/// Seconds between the cold boot's frames.
	pub cold_interval: f64,
	/// Seconds before a still frame counts as the desktop.
	pub cold_minimum: f64,
	/// How long the guest has to power off.
	pub power_off_wait: f64,
	/// The process host of both machines; `None` is this host (the cold boot's with `TMPDIR` set).
	pub host: Option<Arc<dyn VmHost>>,
	/// A stand-in for the cold boot.
	pub cold_boot: Option<ColdBootHook>,
}

impl ImageOptions {
	/// The options of a command line: Python's defaults.
	pub fn new(remix_dir: &Path, kit: &Path, stage: &Path, out: &Path) -> Self {
		Self {
			remix_dir: remix_dir.to_path_buf(),
			kit: kit.to_path_buf(),
			stage: stage.to_path_buf(),
			out: out.to_path_buf(),
			extra: Vec::new(),
			keep_image: false,
			allow_tcg: false,
			timeouts: Timeouts::default(),
			shots: None,
			timing: Timing::default(),
			built: None,
			host_accel: None,
			qemu: None,
			build_cd: crate::commands::remix_iso::build_install_cd,
			cold_timeout: 600.0,
			cold_interval: INTERVAL,
			cold_minimum: MINIMUM,
			power_off_wait: POWER_OFF_WAIT,
			host: None,
			cold_boot: None,
		}
	}
}

/// The first thing that makes the install a failure, in words; `None` when it verified.
pub fn install_problem(
	result: &InstallResult,
	checks: Option<&Checks>,
	unreadable: Option<&str>,
	nonce: &str,
) -> Option<String> {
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
	let list = |value: &Value, key: &str| value[key].as_array().cloned().unwrap_or_default();
	let missing = list(files, "missing");
	if !missing.is_empty() {
		return Some(format!(
			"{} installed file(s) are missing, the first is {}",
			missing.len(),
			missing[0].as_str().unwrap_or_default()
		));
	}
	let different = list(files, "different");
	if !different.is_empty() {
		return Some(format!(
			"{} installed file(s) differ from the payload, the first is {}",
			different.len(),
			different[0]["path"].as_str().unwrap_or_default()
		));
	}
	let wrong = list(registry, "different");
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

/// The automatic-logon values of the installed SOFTWARE hive, for the record: each one set and, for the password, only that it is.
pub fn winlogon_values(fat: &FatImage) -> Vec<(String, String)> {
	let Ok(bytes) = fat.read(&format!("{CONFIG}/SOFTWARE")) else {
		return Vec::new();
	};
	let Ok(hive) = Hive::new(bytes) else {
		return Vec::new();
	};
	let Ok(Some(key)) = hive.open_key(WINLOGON) else {
		return Vec::new();
	};
	let mut found = Vec::new();
	for name in [
		"AutoAdminLogon",
		"DefaultUserName",
		"DefaultDomainName",
		"DefaultPassword",
	] {
		if let Ok(Some(value)) = key.value(name) {
			found.push((
				name.to_string(),
				if name == "DefaultPassword" {
					"(set)".to_string()
				} else {
					value.text()
				},
			));
		}
	}
	found
}

/// A dictionary as Python's `repr` writes it, for the log.
pub(super) fn dict_repr(pairs: &[(String, String)]) -> String {
	let inner: Vec<String> = pairs
		.iter()
		.map(|(key, value)| format!("{}: {}", python_repr(key), python_repr(value)))
		.collect();
	format!("{{{}}}", inner.join(", "))
}

/// What the test install's first-logon step may leave that would hold or write to COM1 on the image, read from the installed hives:
/// the `REMIX_TESTBOOT` environment value (the script echoes to COM1 while it is set) and the `RunOnce` value that starts it. Empty
/// when the image is clean. A hive that cannot be read is itself reported.
pub fn com1_residue(fat: &FatImage) -> Vec<String> {
	let mut problems = Vec::new();
	for (path, key_path, name, what) in [
		(
			"SYSTEM",
			ENVIRONMENT,
			TEST_MARKER,
			format!("the environment value {TEST_MARKER} is still set"),
		),
		(
			"SOFTWARE",
			RUN_ONCE,
			"RemixSetup",
			"the RunOnce value RemixSetup is still registered".to_string(),
		),
	] {
		let opened = fat
			.read(&format!("{CONFIG}/{path}"))
			.map_err(|error| error.to_string())
			.and_then(|bytes| Hive::new(bytes).map_err(|error| error.to_string()))
			.and_then(|hive| {
				let key = hive.open_key(key_path).map_err(|error| error.to_string())?;
				match key {
					Some(key) => key
						.value(name)
						.map(|value| value.is_some())
						.map_err(|error| error.to_string()),
					None => Ok(false),
				}
			});
		match opened {
			Ok(true) => problems.push(what),
			Ok(false) => {}
			Err(error) => problems.push(format!("the {path} hive cannot be read: {error}")),
		}
	}
	problems
}

/// `outputs` of the build manifest: every file in the folder but the manifest itself and the ownership marker, by path.
pub fn list_outputs(folder: &Path) -> Result<Value, EngineError> {
	fn walk(base: &Path, folder: &Path, found: &mut Map<String, Value>) -> std::io::Result<()> {
		let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)?
			.map(|entry| entry.map(|entry| entry.path()))
			.collect::<std::io::Result<_>>()?;
		entries.sort();
		for path in entries {
			if path.is_dir() {
				walk(base, &path, found)?;
			} else if path.is_file() {
				let relative = path
					.strip_prefix(base)
					.unwrap_or(&path)
					.to_string_lossy()
					.replace('\\', "/");
				if relative != MARKER && relative != "build-manifest.json" {
					found.insert(
						relative,
						json!({"bytes": path.metadata()?.len(), "sha256": sha256_file(&path)?}),
					);
				}
			}
		}
		Ok(())
	}
	let mut found = Map::new();
	walk(folder, folder, &mut found).map_err(|error| {
		EngineError::new(
			"image.failed",
			format!("{} cannot be listed: {error}", folder.display()),
		)
	})?;
	Ok(Value::Object(found))
}

fn io_failed(what: &str, path: &Path, error: impl std::fmt::Display) -> EngineError {
	EngineError::new(
		"image.failed",
		format!("{what} {}: {error}", path.display()),
	)
}

/// Forwards the install driver's two stage events (`boot_install`, `boot_logon`) as `image_install` and `image_logon` of four, and its
/// screenshot events as they are, to `outer` while the install runs.
fn run_install(setup: &Install, outer: Option<&mut Events>) -> InstallResult {
	let Some(outer) = outer else {
		return install(setup, None);
	};
	struct Lines(std::sync::mpsc::Sender<String>);
	impl std::io::Write for Lines {
		fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
			let _ = self.0.send(String::from_utf8_lossy(buffer).into_owned());
			Ok(buffer.len())
		}
		fn flush(&mut self) -> std::io::Result<()> {
			Ok(())
		}
	}
	std::thread::scope(|scope| {
		let (sender, receiver) = channel::<String>();
		let worker = scope.spawn(move || {
			let mut events = Events::new(Box::new(Lines(sender)));
			install(setup, Some(&mut events))
		});
		for text in receiver {
			for line in text.lines() {
				let Ok(event) = serde_json::from_str::<Value>(line) else {
					continue;
				};
				let word = |key: &str| event[key].as_str().unwrap_or_default().to_string();
				match event["kind"].as_str() {
					Some("stage") => {
						let index = usize::from(word("id") == "boot_logon");
						let _ = outer.stage(STAGES[index].0, index as u64 + 1, 4, STAGES[index].1);
					}
					Some("artefact") => {
						let _ = outer.artefact(&word("kind_of"), &word("path"), &word("sha256"));
					}
					_ => {}
				}
			}
		}
		worker.join().unwrap_or_default()
	})
}

fn built_stamp(clock: &dyn Clock) -> String {
	let (year, month, day, hour, minute, second) = civil(clock.now() as i64, 0);
	format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

struct Run<'a> {
	context: &'a Context,
	options: &'a ImageOptions,
	settings: Settings,
	accel: Accel,
	qemu_name: String,
	qemu: Option<PathBuf>,
	/// A missing `zstd` is reported when the parts are made, after the install, as the Python engine does.
	zstd: Result<Zstd, PartsError>,
}

impl Run<'_> {
	fn host(&self, tmp: Option<&Path>) -> Arc<dyn VmHost> {
		if let Some(host) = &self.options.host {
			return Arc::clone(host);
		}
		let mut host = SystemHost::new(
			Arc::clone(&self.context.memory),
			Arc::clone(&self.context.runner),
		);
		if let Some(tmp) = tmp {
			let folder = tmp.display().to_string();
			host = host.with_env("TMPDIR", &folder);
			if cfg!(windows) {
				host = host.with_env("TMP", &folder).with_env("TEMP", &folder);
			}
		}
		Arc::new(host)
	}
}

/// Makes the `v86` image of the remix in `options.remix_dir` and writes `options.out` (`parts/`, `build-manifest.json`, `image.json`).
/// The install CD is built in the stage folder when it is missing or made from another lock. Errors: `image.failed` for what this
/// command cannot make, and the install driver's own codes (`boot.timeout`, `logon.failed`, `kvm.absent`) for the machine.
pub fn build(
	context: &Context,
	options: &ImageOptions,
	events: Option<&mut Events>,
) -> Result<Built, EngineError> {
	let extras = validate_extra(&options.extra)?;
	let kit_recipe = recipe::load_kit(&options.kit)?;
	let resolved = recipe::load(&options.remix_dir, Some(&kit_recipe), true)?;
	let target_name = resolved.text("remix.target");
	if target_name != "v86" {
		return Err(EngineError::new(
			"image.failed",
			format!(
				"remix-image makes the \"v86\" target; this remix has remix.target = \"{target_name}\""
			),
		));
	}
	let settings = settings_of(&resolved);
	let host_accel = options.host_accel.unwrap_or_else(|| {
		probe_accel(
			context.runner.as_ref(),
			context.tools.find("qemu-system-x86_64").as_ref(),
		)
	});
	let accel = choose_accel(options.allow_tcg, host_accel)?;
	let target = validate_output(
		&context.policy,
		&options.out,
		&[
			options.kit.clone(),
			options.remix_dir.clone(),
			options.stage.clone(),
		],
		&context.work,
		Kind::Dir,
		false,
	)?;
	let opened = Kit::open(&options.kit)?;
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
	let zstd = Zstd::find(&context.tools, Arc::clone(&context.runner));
	let locks = ensure(&context.work, &["locks"])
		.map_err(|error| io_failed("cannot make", &context.work.join("locks"), error))?;
	let _lock = PathLock::new(
		locks.join("qemu.lock"),
		format!("remix-image {}", options.remix_dir.display()),
	)
	.with_procs(Arc::clone(&context.procs))
	.with_clock(Arc::clone(&context.clock))
	.acquire()?;
	let run = Run {
		context,
		options,
		settings,
		accel,
		qemu_name,
		qemu,
		zstd,
	};
	run.go(&target, &opened, &extras, events)
}

impl Run<'_> {
	fn go(
		&self,
		target: &Path,
		opened: &Kit,
		extras: &BTreeMap<String, String>,
		mut events: Option<&mut Events>,
	) -> Result<Built, EngineError> {
		let (context, options, settings) = (self.context, self.options, &self.settings);
		let verify = {
			let mut verify = VerifyOptions::new(
				&options.remix_dir,
				&options.kit,
				&options.stage,
				&options.out,
			);
			verify.build = options.build_cd;
			verify
		};
		let (cd, payload_path, _published) = locate(&verify, &context.work)?;
		let payload: Value = std::fs::read_to_string(&payload_path)
			.map_err(|error| io_failed("cannot read", &payload_path, error))
			.and_then(|text| {
				serde_json::from_str(&text).map_err(|error| {
					EngineError::new(
						"file.missing",
						format!("{} is not JSON: {error}", payload_path.display()),
					)
				})
			})?;
		let lock_sha = payload["lock"]["sha256"]
			.as_str()
			.unwrap_or_default()
			.to_string();
		let nonce = expected_nonce(&payload);
		let run_dir = ensure(&context.work, &["vm"])
			.map_err(|error| io_failed("cannot make", &context.work.join("vm"), error))?
			.join(format!(
				"image-{}-{}",
				stamp(context.clock.as_ref()),
				std::process::id()
			));
		std::fs::create_dir_all(&run_dir)
			.map_err(|error| io_failed("cannot make", &run_dir, error))?;
		let golden = run_dir.join("disk.img");
		std::fs::File::create(&golden)
			.and_then(|blank| blank.set_len(settings.size_mib * 1024 * 1024))
			.map_err(|error| io_failed("cannot make", &golden, error))?;
		log(
			"remix-image",
			&format!(
				"installing {} (nonce {nonce}) on {}",
				cd.file_name().unwrap_or_default().to_string_lossy(),
				golden.display()
			),
		);
		let expected = payload["install"]["first_logon"]["actions"]
			.as_array()
			.map_or(0, Vec::len);
		let devices = settings.devices();
		let machines = run_dir.join("machines");
		let shots = run_dir.join("shots");
		let setup = Install {
			iso: &cd,
			disk: &golden,
			run_dir: &machines,
			shots_dir: &shots,
			devices: &devices,
			memory_mb: INSTALL_MEMORY_MB,
			timeouts: options.timeouts,
			expected_actions: expected,
			accel: self.accel,
			qemu: self.qemu.clone(),
			qemu_name: &self.qemu_name,
			timing: options.timing,
			stage_titles: [STAGES[0].1, STAGES[1].1],
			host: self.host(None),
			clock: Arc::clone(&context.clock),
			runner: Arc::clone(&context.runner),
			tools: &context.tools,
			signals: &context.signals,
			validate_disk: true,
		};
		let installed = run_install(&setup, events.as_deref_mut());
		let mut timings: BTreeMap<&str, i64> = STAGES.iter().map(|(name, _)| (*name, 0)).collect();
		timings.insert("image_install", installed.seconds("boot_install"));
		timings.insert("image_logon", installed.seconds("boot_logon"));
		if installed.cancelled {
			log(
				"remix-image",
				"stopped; the machine was ended and no image was written",
			);
			let _ = std::fs::remove_dir_all(&run_dir);
			return Ok(Built::Cancelled);
		}
		let checked = self.check_install(
			&installed,
			&golden,
			&payload,
			&nonce,
			&run_dir,
			&mut timings,
		);
		let outcome: Result<Option<Made>, EngineError> = match checked {
			Ok(None) => Ok(None),
			Ok(Some((offset, desktop, winlogon))) => self
				.make_parts(
					&golden,
					&run_dir,
					offset,
					events.as_deref_mut(),
					&mut timings,
					target,
					opened,
					&lock_sha,
					&nonce,
					extras,
				)
				.map(|(manifest, build, image)| Some((manifest, build, image, desktop, winlogon))),
			Err(error) => Err(error),
		};
		let (done, cancelled) = (matches!(outcome, Ok(Some(_))), matches!(outcome, Ok(None)));
		let kept = if options.keep_image {
			keep_image(&golden, &context.work, &lock_sha)
		} else {
			None
		};
		let copied = self.copy_shots(&installed, &run_dir);
		if done || cancelled {
			let _ = std::fs::remove_dir_all(&run_dir);
		} else {
			log(
				"remix-image",
				&format!(
					"the run failed; its logs and pictures are kept in {}",
					run_dir.display()
				),
			);
			let _ = std::fs::remove_file(&golden);
		}
		let Some((manifest, build_manifest, image, desktop, winlogon)) = outcome? else {
			return Ok(Built::Cancelled);
		};
		if let Some(events) = events {
			let sha = |name: &str| sha256_file(&target.join(name)).unwrap_or_default();
			let _ = events.artefact("parts", "parts/manifest.json", &sha("parts/manifest.json"));
			let _ = events.artefact("image", "image.json", &sha("image.json"));
			let _ = events.done("built", Some("build-manifest.json"));
		}
		Ok(Built::Done(Box::new(ImageResult {
			manifest,
			build_manifest,
			image,
			out: target.to_path_buf(),
			kept_image: kept,
			desktop,
			winlogon,
			screenshots: copied,
		})))
	}

	/// The install's pictures and the cold boot's desktop, copied to `--shots` when it is given.
	fn copy_shots(&self, installed: &InstallResult, run_dir: &Path) -> Vec<PathBuf> {
		let Some(shots) = &self.options.shots else {
			return Vec::new();
		};
		let _ = std::fs::create_dir_all(shots);
		let folder_name = |path: &Path| {
			path.parent()
				.and_then(Path::file_name)
				.map(|name| name.to_string_lossy().into_owned())
				.unwrap_or_default()
		};
		let mut sources: Vec<(PathBuf, String)> = installed
			.screenshots
			.iter()
			.filter(|shot| shot.path.is_file() && folder_name(&shot.path) != "shots")
			.map(|shot| {
				(
					shot.path.clone(),
					format!(
						"{}-{}",
						folder_name(&shot.path),
						shot.path.file_name().unwrap_or_default().to_string_lossy()
					),
				)
			})
			.collect();
		for name in ["desktop.png", "desktop-late.png"] {
			sources.push((run_dir.join("shots").join(name), format!("install-{name}")));
		}
		sources.push((
			run_dir.join("coldboot").join("desktop.png"),
			"cold-boot-desktop.png".into(),
		));
		let mut copied = Vec::new();
		for (source, name) in sources {
			if source.is_file() && std::fs::copy(&source, shots.join(&name)).is_ok() {
				copied.push(shots.join(&name));
			}
		}
		copied
	}

	/// The second half of `image_logon`: judge the install, then boot the finished disk and wait for its desktop. Gives the partition
	/// offset, the desktop picture and the Winlogon values; `None` when a stop was asked for.
	#[allow(clippy::type_complexity)]
	fn check_install(
		&self,
		installed: &InstallResult,
		golden: &Path,
		payload: &Value,
		nonce: &str,
		run_dir: &Path,
		timings: &mut BTreeMap<&str, i64>,
	) -> Result<Option<(u64, Option<PathBuf>, Vec<(String, String)>)>, EngineError> {
		let (context, options, settings) = (self.context, self.options, &self.settings);
		if let Some(error) = &installed.error {
			return Err(error.clone());
		}
		let fat_at = |offset: u64| {
			FatImage::new(
				golden,
				offset,
				Arc::clone(&context.runner),
				context.tools.clone(),
			)
		};
		let (offset, checks, unreadable) = match partition_offset(golden) {
			Ok(offset) => match check_disk(&fat_at(offset), payload) {
				Ok(checks) => (offset, Some(checks), None),
				Err(error) => (
					offset,
					None,
					Some(format!("the installed disk cannot be read: {error}")),
				),
			},
			Err(error) => (
				0,
				None,
				Some(format!("the installed disk cannot be read: {error}")),
			),
		};
		if let Some(why) = install_problem(installed, checks.as_ref(), unreadable.as_deref(), nonce)
		{
			return Err(EngineError::new("logon.failed", why));
		}
		let fat = fat_at(offset);
		if let Some(first) = com1_residue(&fat).first() {
			return Err(EngineError::new(
				"logon.failed",
				format!(
					"the test install's first-logon step left something on COM1's account: {first}"
				),
			));
		}
		let winlogon = winlogon_values(&fat);
		log(
			"remix-image",
			&format!(
				"Winlogon values on the installed disk: {}",
				if winlogon.is_empty() {
					"none".to_string()
				} else {
					dict_repr(&winlogon)
				}
			),
		);
		let cold_dir = run_dir.join("coldboot");
		let setup = ColdBoot {
			devices: settings.devices(),
			memory_mb: settings.memory_mb,
			accel: self.accel,
			timeout: options.cold_timeout,
			interval: options.cold_interval,
			minimum: options.cold_minimum,
			power_off_wait: options.power_off_wait,
			qemu: self.qemu.clone(),
			qemu_name: self.qemu_name.clone(),
			host: self.host(Some(&temporary_folder(&cold_dir))),
			clock: Arc::clone(&context.clock),
			signals: context.signals.clone(),
		};
		let boot = match &options.cold_boot {
			Some(hook) => hook(golden, &cold_dir, &setup),
			None => cold_boot(golden, &cold_dir, &setup, &looks_like_desktop),
		}
		.map_err(|error| {
			EngineError::new(
				"logon.failed",
				format!("the cold boot could not run: {error}"),
			)
		})?;
		if boot.cancelled {
			return Ok(None);
		}
		*timings.entry("image_logon").or_default() += boot.seconds;
		if boot.ok {
			log(
				"remix-image",
				&format!(
					"cold boot: {}; COM1 carried {} bytes ({} first-logon lines)",
					boot.detail,
					boot.serial_bytes,
					boot.serial_remix_lines.len()
				),
			);
		}
		if boot.ok && !boot.serial_remix_lines.is_empty() {
			return Err(EngineError::new(
				"logon.failed",
				format!(
					"the cold boot wrote a first-logon line to COM1: {}",
					boot.serial_remix_lines[0]
				),
			));
		}
		if !boot.ok {
			return Err(EngineError::new(
				"logon.failed",
				format!(
					"the finished disk did not cold-boot to the desktop: {}",
					boot.detail
				),
			)
			.with_detail(
				boot.frame
					.map(|frame| frame.display().to_string())
					.unwrap_or_default(),
			));
		}
		Ok(Some((offset, boot.frame, winlogon)))
	}

	/// Stages three and four and the manifests: the output folder is written under a staging name and promoted when it is whole.
	#[allow(clippy::too_many_arguments)]
	fn make_parts(
		&self,
		golden: &Path,
		run_dir: &Path,
		offset: u64,
		mut events: Option<&mut Events>,
		timings: &mut BTreeMap<&str, i64>,
		target: &Path,
		opened: &Kit,
		lock_sha: &str,
		nonce: &str,
		extras: &BTreeMap<String, String>,
	) -> Result<(Value, Value, Value), EngineError> {
		let (context, options, settings) = (self.context, self.options, &self.settings);
		let copy = run_dir.join("normal.img");
		if let Some(events) = events.as_deref_mut() {
			let _ = events.stage(STAGES[2].0, 3, 4, STAGES[2].1);
		}
		let started = context.clock.monotonic();
		copy_sparse(golden, &copy).map_err(|error| {
			EngineError::new(
				"image.failed",
				format!("copying the installed disk failed: {error}"),
			)
		})?;
		let normal = zero_free_clusters(&copy, Some(offset))
			.map_err(|error| error.to_string())
			.and_then(|_| {
				apply_normal_form(&copy, EPOCH, Some(offset)).map_err(|error| error.to_string())
			})
			.map_err(|error| {
				EngineError::new(
					"image.failed",
					format!("the normal form could not be applied: {error}"),
				)
			})?;
		log(
			"remix-image",
			&format!("normal form {NORMAL_FORM_VERSION}: {}", normal.describe()),
		);
		dig_holes(&copy).map_err(|error| EngineError::new("image.failed", error.0))?;
		timings.insert("image_normal", (context.clock.monotonic() - started) as i64);
		if let Some(events) = events.as_deref_mut() {
			let _ = events.stage(STAGES[3].0, 4, 4, STAGES[3].1);
		}
		let started = context.clock.monotonic();
		let total = std::fs::metadata(&copy)
			.map_err(|error| io_failed("cannot read", &copy, error))?
			.len();
		let mut staged = StagedOutput::begin(target, Kind::Dir)?;
		let parts_dir = staged.path().join("parts");
		std::fs::create_dir(&parts_dir)
			.map_err(|error| io_failed("cannot make", &parts_dir, error))?;
		let failed = |error: PartsError| {
			EngineError::new(
				"image.failed",
				format!("the parts could not be made: {error}"),
			)
		};
		let zstd = self.zstd.as_ref().map_err(|error| failed(error.clone()))?;
		let made = {
			let mut progress = |done: u64, size: u64| {
				if let Some(events) = events.as_deref_mut() {
					let _ = events.progress("image_parts", done, size * 2);
				}
			};
			make_parts(
				zstd,
				&copy,
				&parts_dir,
				settings.chunk,
				settings.level,
				None,
				Some(NORMAL_FORM_VERSION),
				Some(&mut progress),
			)
			.map_err(failed)?
		};
		let joined = {
			let size = made.size;
			let mut back = |done: u64, _size: u64| {
				if let Some(events) = events.as_deref_mut() {
					let _ = events.progress("image_parts", size + done, size * 2);
				}
			};
			read_back(zstd, &parts_dir, Some(&mut back)).map_err(failed)?
		};
		if joined != made.sha256 {
			return Err(EngineError::new(
				"image.failed",
				format!(
					"the parts read back as {joined}, not the image's {}",
					made.sha256
				),
			));
		}
		timings.insert("image_parts", (context.clock.monotonic() - started) as i64);
		let out = staged.path().to_path_buf();
		let image = json!({
			"schema": SCHEMA,
			"size": total,
			"partition_offset": offset,
			"filesystem": FILESYSTEM,
			"sha256": made.sha256,
			"normal_form": NORMAL_FORM_VERSION,
			"machine": {
				"install": format!("qemu pc pentium3 vga std {} no-nic", if settings.audio == "ac97" { "ac97" } else { "no-audio" }),
				"target": "v86",
			},
			"first_logon": {"done": true, "nonce": nonce},
		});
		canonical::write(&out.join("image.json"), &image, false)
			.map_err(|error| io_failed("cannot write", &out.join("image.json"), error))?;
		let fork_commit = opened.json["fork"]["commit"].as_str().unwrap_or_default();
		let build_manifest = json!({
			"schema": SCHEMA,
			"built": options.built.clone().unwrap_or_else(|| built_stamp(context.clock.as_ref())),
			"pinned": {
				"base": {
					"kind": opened.json["kind"],
					"iso_sha256": opened.json["iso"]["sha256"],
					"kit_sha256": opened.sha256,
					"fork_commit": fork_commit,
				},
				"remix": {
					"title": settings.title,
					"sha256": settings.remix_sha256,
					"lock_sha256": lock_sha,
					"pattern": settings.pattern,
				},
				"engine": {"name": "remix-engine", "version": crate::VERSION, "commit": engine_commit()},
				"chunk_size": settings.chunk,
				"extra": extras,
			},
			"outputs": list_outputs(&out)?,
			"parts": {"files": made.parts + 1, "bytes": made.compressed_bytes},
			"timings_seconds": timings,
		});
		canonical::write(&out.join("build-manifest.json"), &build_manifest, false)
			.map_err(|error| io_failed("cannot write", &out.join("build-manifest.json"), error))?;
		std::fs::write(out.join(MARKER), "written by remix-engine\n")
			.map_err(|error| io_failed("cannot write", &out.join(MARKER), error))?;
		let manifest: Value = std::fs::read_to_string(parts_dir.join("manifest.json"))
			.ok()
			.and_then(|text| serde_json::from_str(&text).ok())
			.unwrap_or(Value::Null);
		staged.promote()?;
		let _ = std::fs::remove_file(&copy);
		Ok((manifest, build_manifest, image))
	}
}

fn keep_image(golden: &Path, work: &Path, lock_sha: &str) -> Option<PathBuf> {
	if !golden.is_file() {
		return None;
	}
	let kept = ensure(work, &["images"])
		.ok()?
		.join(format!("{lock_sha}.img"));
	std::fs::rename(golden, &kept).ok()?;
	Some(kept)
}
