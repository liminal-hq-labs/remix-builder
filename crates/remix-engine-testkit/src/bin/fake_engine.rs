// A fake remix-engine for the command line's tests: answers the small commands from fixtures and plays scenarios for the build commands.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The fake engine, a port of `crates/remix-cli/tests/fake-engine/remix_engine/__main__.py`. It is run as `remix-engine` is
//! (`REMIX_ENGINE` names a copy called `remix-engine[.exe]`), and `FAKE_ENGINE_SCENARIO` names a JSON file that scripts it, in
//! the same format: `{"doctor": {"kvm": false, "missing": ["gcab"]}, "kit": PATH, "fixture": PACKAGE_DIR, "commands":
//! {"remix-iso": STEPS, "remix-verify": STEPS, "remix-image": STEPS, "kit": STEPS}}`. A command without steps does what a clean
//! run does. Each step is an object with an `op` and an optional `delay` in seconds: `default` (the clean run; `skip` names ops to
//! leave out), `event` (an event line, `stamp` adds the time it was written), `raw` (any line), `write` (a file below `--out`, from
//! `text` or `copy_from`), `fixture` (the engine's licence files, from the package named above; `omit` leaves some out),
//! `artefact`, `done`, `sleep`, `term` (`mode` `ignore`, `honour` or `default`; on Windows there is no such thing and it does
//! nothing), `spawn` (an unrelated sleeper in the engine's process group, its PID written to `pidfile`), `touch` (a file the test
//! waits for), `stderr`, `hang` and `exit` (ends the process with `code`). Output is written as Python's `json` module writes it
//! (sorted keys, ASCII only), except that the event lines' keys are sorted after `v`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::time::Duration;

use remix_engine_testkit::json::{ascii, canonical};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

static SPAWNED: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The sleepers themselves, kept so the engine is their parent until it ends.
static CHILDREN: Mutex<Vec<std::process::Child>> = Mutex::new(Vec::new());

fn emit(event: &Value, stamp: bool) {
	let mut map: Map<String, Value> = event.as_object().cloned().unwrap_or_default();
	if stamp {
		let now = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map(|d| d.as_secs_f64())
			.unwrap_or(0.0);
		map.insert("t".into(), json!(now));
	}
	let body = serde_json::to_string(&Value::Object(map)).expect("JSON");
	let line = if body == "{}" {
		"{\"v\":1}".to_string()
	} else {
		format!("{{\"v\":1,{}", &body[1..])
	};
	let mut out = std::io::stdout().lock();
	let _ = writeln!(out, "{}", ascii(&line));
	let _ = out.flush();
}

fn take(args: &mut Vec<String>, flag: &str) -> Option<String> {
	let at = args.iter().position(|arg| arg == flag)?;
	let value = args.get(at + 1).cloned().unwrap_or_default();
	args.drain(at..(at + 2).min(args.len()));
	Some(value)
}

fn fail(command: &str, message: &str, code: Option<&str>) -> u8 {
	let suffix = code.map(|c| format!(" [{c}]")).unwrap_or_default();
	eprintln!("remix-engine {command}: {message}{suffix}");
	1
}

fn read_text(path: &Path) -> String {
	std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn resolved(folder: &Path) -> Value {
	let table: toml::Table =
		toml::from_str(&read_text(&folder.join("remix.toml"))).expect("remix.toml is TOML");
	serde_json::to_value(table).expect("JSON")
}

fn scenario() -> Value {
	match std::env::var_os("FAKE_ENGINE_SCENARIO") {
		Some(path) if !path.is_empty() => {
			serde_json::from_str(&read_text(Path::new(&path))).expect("scenario JSON")
		}
		_ => json!({}),
	}
}

fn sha_of(path: &Path) -> String {
	hex::encode(Sha256::digest(
		std::fs::read(path).expect("the file is there"),
	))
}

fn slug(folder: &Path) -> String {
	let title = resolved(folder)["remix"]["title"]
		.as_str()
		.unwrap_or("remix")
		.to_lowercase();
	let mut out = String::new();
	for c in title.chars() {
		if c.is_ascii_lowercase() || c.is_ascii_digit() {
			out.push(c);
		} else if !out.ends_with('-') {
			out.push('-');
		}
	}
	let out = out.trim_matches('-').to_string();
	if out.is_empty() { "remix".into() } else { out }
}

const ISO_STAGES: [(&str, &str); 7] = [
	("folder", "Read the remix folder"),
	("base", "Check the base disc"),
	("extract", "Read the disc"),
	("cabinet", "Write the remix cabinet"),
	("live", "Prepare the live files"),
	("iso", "Write the disc"),
	("licences", "Write the licence texts"),
];
const VERIFY_STAGES: [(&str, &str); 2] = [
	("boot_install", "Install in the test machine"),
	("boot_logon", "Wait for the first logon"),
];
const IMAGE_STAGES: [(&str, &str); 4] = [
	("image_install", "Install for the image"),
	("image_logon", "First logon for the image"),
	("image_normal", "Settle the image"),
	("image_parts", "Cut the image into parts"),
];

fn stage_steps(stages: &[(&str, &str)]) -> Vec<Value> {
	stages
		.iter()
		.enumerate()
		.map(|(index, (id, title))| {
			json!({"op": "event", "event": {"kind": "stage", "id": id, "n": index + 1, "of": stages.len(), "title": title}, "delay": 0.01})
		})
		.collect()
}

fn write_step(path: &str, text: String) -> Value {
	json!({"op": "write", "path": path, "text": text})
}

fn default_steps(command: &str, name: &str, install_cd: bool) -> Vec<Value> {
	let mut steps = Vec::new();
	if command == "remix-iso" {
		for (index, (id, title)) in ISO_STAGES.iter().enumerate() {
			steps.push(json!({"op": "event", "event": {"kind": "stage", "id": id, "n": index + 1, "of": ISO_STAGES.len(), "title": title}, "delay": 0.01}));
			if *id == "extract" {
				for done in [1024, 2048] {
					steps.push(json!({"op": "event", "event": {"kind": "progress", "id": "extract", "done": done, "total": 2048, "unit": "bytes"}, "stamp": true, "delay": 0.01}));
				}
			}
		}
		steps.push(json!({"op": "event", "event": {"kind": "log", "level": "info", "text": "writing the disc", "source": "engine"}, "stamp": true}));
		steps.push(write_step(
			&format!("{name}.iso"),
			format!("a pretend disc for {name}\n"),
		));
		steps.push(write_step(
			&format!("{name}.payload.json"),
			canonical(&json!({"schema": "remix-payload/1"})),
		));
		if install_cd {
			steps.push(write_step(
				&format!("{name}.install-cd.iso"),
				format!("a pretend install CD for {name}\n"),
			));
		}
		steps.push(json!({"op": "fixture"}));
		steps.push(json!({"op": "artefact", "kind_of": "iso", "path": format!("{name}.iso")}));
		steps.push(
			json!({"op": "artefact", "kind_of": "payload", "path": format!("{name}.payload.json")}),
		);
		steps.push(json!({"op": "done", "outcome": "built"}));
	} else if command == "remix-verify" {
		steps = stage_steps(&VERIFY_STAGES);
		steps.push(write_step(
			"report.json",
			canonical(&json!({"schema": 1, "outcome": "verified"})),
		));
		steps.push(write_step(
			"screenshots/desktop.png",
			"a pretend picture\n".into(),
		));
		steps.push(
			json!({"op": "artefact", "kind_of": "screenshot", "path": "screenshots/desktop.png"}),
		);
		steps.push(json!({"op": "done", "outcome": "verified"}));
	} else {
		steps = stage_steps(&IMAGE_STAGES);
		steps.push(write_step(
			"parts/manifest.json",
			"{\n \"image\": \"remix.img\",\n \"parts\": 2\n}\n".into(),
		));
		steps.push(write_step("parts/0-8388608.img.zst", "zst one\n".into()));
		steps.push(write_step(
			"build-manifest.json",
			"{\n  \"schema\": 1\n}\n".into(),
		));
		steps.push(write_step("image.json", "{\n  \"schema\": 1\n}\n".into()));
		steps.push(json!({"op": "artefact", "kind_of": "parts", "path": "parts/manifest.json"}));
		steps.push(json!({"op": "artefact", "kind_of": "image", "path": "image.json"}));
		steps.push(json!({"op": "done", "outcome": "built"}));
	}
	steps
}

#[cfg(unix)]
mod term {
	use std::sync::Once;
	use std::sync::atomic::{AtomicU8, Ordering};

	use signal_hook::consts::SIGTERM;
	use signal_hook::iterator::Signals;

	static MODE: AtomicU8 = AtomicU8::new(0);
	static START: Once = Once::new();

	/// Sets what SIGTERM does: `ignore`, `honour` (stop what was started, say so, exit 130) or `default`.
	pub fn set(mode: &str) {
		MODE.store(
			match mode {
				"ignore" => 1,
				"honour" => 2,
				_ => 0,
			},
			Ordering::SeqCst,
		);
		START.call_once(|| {
			let mut signals = Signals::new([SIGTERM]).expect("SIGTERM can be watched");
			std::thread::spawn(move || {
				for _ in signals.forever() {
					match MODE.load(Ordering::SeqCst) {
						1 => {}
						2 => {
							for pid in super::SPAWNED.lock().expect("lock").iter() {
								let _ = nix::sys::signal::kill(
									nix::unistd::Pid::from_raw(*pid as i32),
									nix::sys::signal::Signal::SIGKILL,
								);
							}
							super::emit(
								&serde_json::json!({"kind": "done", "outcome": "cancelled", "receipt": null}),
								false,
							);
							std::process::exit(130);
						}
						_ => {
							let _ = signal_hook::low_level::emulate_default_handler(SIGTERM);
						}
					}
				}
			});
		});
	}
}

#[cfg(not(unix))]
mod term {
	pub fn set(_mode: &str) {}
}

fn sleep(seconds: f64) {
	std::thread::sleep(Duration::from_secs_f64(seconds));
}

fn copy_dir(from: &Path, to: &Path) {
	std::fs::create_dir_all(to).expect("folder");
	for entry in std::fs::read_dir(from).expect("folder").flatten() {
		let target = to.join(entry.file_name());
		if entry.path().is_dir() {
			copy_dir(&entry.path(), &target);
		} else {
			std::fs::copy(entry.path(), &target).expect("copy");
		}
	}
}

fn strings(value: &Value) -> Vec<String> {
	value
		.as_array()
		.map(|items| {
			items
				.iter()
				.filter_map(|v| v.as_str().map(str::to_string))
				.collect()
		})
		.unwrap_or_default()
}

/// Runs a scenario's steps. `exit` ends the process with that code; otherwise this returns `None`.
fn run_steps(
	steps: &[Value],
	out: &Path,
	command: &str,
	flags: &[String],
	name: &str,
) -> Option<u8> {
	let prefix = out
		.file_name()
		.map(|n| n.to_string_lossy().into_owned())
		.unwrap_or_default();
	for step in steps {
		let op = step["op"].as_str().unwrap_or("");
		let text = |key: &str| step[key].as_str().unwrap_or("").to_string();
		match op {
			"default" => {
				let skip = strings(&step["skip"]);
				let inner: Vec<Value> =
					default_steps(command, name, flags.iter().any(|f| f == "--install-cd"))
						.into_iter()
						.filter(|s| !skip.iter().any(|k| Some(k.as_str()) == s["op"].as_str()))
						.collect();
				if let Some(code) = run_steps(&inner, out, command, flags, name) {
					return Some(code);
				}
			}
			"event" => emit(&step["event"], step["stamp"].as_bool().unwrap_or(false)),
			"raw" => {
				let mut stdout = std::io::stdout().lock();
				let _ = writeln!(stdout, "{}", text("text"));
				let _ = stdout.flush();
			}
			"write" => {
				let target = out.join(text("path"));
				std::fs::create_dir_all(target.parent().expect("a parent")).expect("folder");
				if step.get("copy_from").is_some() {
					std::fs::copy(text("copy_from"), &target).expect("copy");
				} else {
					std::fs::write(&target, text("text")).expect("write");
				}
			}
			"fixture" => {
				let scenario = scenario();
				let package = PathBuf::from(
					scenario["fixture"]
						.as_str()
						.expect("the scenario names a fixture"),
				);
				let omit = strings(&step["omit"]);
				for item in [
					"inventory.json",
					"REMIX-README.txt",
					"REMIX-CHANGES.txt",
					"SOURCE.txt",
					"CREDITS.txt",
				] {
					if package.join(item).is_file() && !omit.iter().any(|o| o == item) {
						std::fs::copy(package.join(item), out.join(item)).expect("copy");
						if item == "SOURCE.txt" && !step["source_names"].as_bool().unwrap_or(false)
						{
							// The fixture's SOURCE.txt names a packaged source; a build that packages none must not.
							let bytes = std::fs::read(out.join(item)).expect("read");
							let text = String::from_utf8_lossy(&bytes)
								.replace("source/reactos-synthetic.tar", "the base repository");
							std::fs::write(out.join(item), text).expect("write");
						}
					}
				}
				if !omit.iter().any(|o| o == "LICENSES") {
					copy_dir(&package.join("LICENSES"), &out.join("LICENSES"));
				}
			}
			"artefact" => {
				let path = text("path");
				let shown = if command == "remix-iso" {
					path.clone()
				} else {
					format!("{prefix}/{path}")
				};
				let mut event =
					json!({"kind": "artefact", "kind_of": text("kind_of"), "path": shown});
				let target = out.join(&path);
				if target.is_file() {
					event["sha256"] = json!(sha_of(&target));
				}
				emit(&event, false);
			}
			"done" => emit(
				&json!({"kind": "done", "outcome": text("outcome"), "receipt": null}),
				false,
			),
			"sleep" => sleep(step["seconds"].as_f64().unwrap_or(0.0)),
			"term" => term::set(&text("mode")),
			"spawn" => {
				let child = std::process::Command::new(std::env::current_exe().expect("own path"))
					.args(["--sleep", "60"])
					.stdin(std::process::Stdio::null())
					.stdout(std::process::Stdio::null())
					.stderr(std::process::Stdio::null())
					.spawn()
					.expect("the sleeper starts");
				SPAWNED.lock().expect("lock").push(child.id());
				std::fs::write(text("pidfile"), child.id().to_string()).expect("write");
				CHILDREN.lock().expect("lock").push(child);
			}
			"touch" => std::fs::write(text("path"), "ready").expect("write"),
			"stderr" => eprintln!("{}", text("text")),
			"hang" => loop {
				sleep(1.0);
			},
			"exit" => return Some(step["code"].as_i64().unwrap_or(0) as u8),
			_ => {}
		}
		if let Some(delay) = step["delay"].as_f64() {
			sleep(delay);
		}
	}
	None
}

fn build_command(command: &str, mut rest: Vec<String>) -> u8 {
	let folder = PathBuf::from(take(&mut rest, "--dir").unwrap_or_else(|| ".".into()));
	take(&mut rest, "--kit");
	let out = PathBuf::from(take(&mut rest, "--out").expect("--out"));
	take(&mut rest, "--build");
	take(&mut rest, "--events");
	let flags: Vec<String> = rest
		.iter()
		.filter(|arg| arg.starts_with("--"))
		.cloned()
		.collect();
	std::fs::create_dir_all(&out).expect("folder");
	let scenario = scenario();
	let steps = match scenario["commands"].get(command) {
		Some(steps) if !steps.is_null() => steps.as_array().cloned().unwrap_or_default(),
		_ => vec![json!({"op": "default"})],
	};
	run_steps(&steps, &out, command, &flags, &slug(&folder)).unwrap_or(0)
}

/// Python's `str()` of a TOML value, as the fake's `explain` shows it.
fn py_str(item: &toml_edit::Item) -> String {
	match item {
		toml_edit::Item::Value(toml_edit::Value::String(s)) => s.value().clone(),
		other => py_repr(other),
	}
}

fn py_repr(item: &toml_edit::Item) -> String {
	use toml_edit::{Item, Value as V};
	match item {
		Item::Value(V::String(s)) => {
			format!("'{}'", s.value().replace('\\', "\\\\").replace('\'', "\\'"))
		}
		Item::Value(V::Integer(n)) => n.value().to_string(),
		Item::Value(V::Float(f)) => f.value().to_string(),
		Item::Value(V::Boolean(b)) => (if *b.value() { "True" } else { "False" }).to_string(),
		Item::Value(V::Datetime(d)) => d.value().to_string(),
		Item::Value(V::Array(a)) => format!(
			"[{}]",
			a.iter()
				.map(|v| py_repr(&Item::Value(v.clone())))
				.collect::<Vec<_>>()
				.join(", ")
		),
		Item::Value(V::InlineTable(t)) => {
			format!(
				"{{{}}}",
				t.iter()
					.map(|(k, v)| format!("'{k}': {}", py_repr(&Item::Value(v.clone()))))
					.collect::<Vec<_>>()
					.join(", ")
			)
		}
		Item::Table(t) => format!(
			"{{{}}}",
			t.iter()
				.map(|(k, v)| format!("'{k}': {}", py_repr(v)))
				.collect::<Vec<_>>()
				.join(", ")
		),
		_ => String::new(),
	}
}

fn explain(folder: &Path) -> String {
	let recipe = resolved(folder);
	let document: toml_edit::DocumentMut =
		read_text(&folder.join("remix.toml")).parse().expect("TOML");
	let mut changes = Vec::new();
	for (table, item) in document.iter() {
		if ["recipe", "base", "remix"].contains(&table) {
			continue;
		}
		let entries: Vec<(String, toml_edit::Item)> = match item {
			toml_edit::Item::Table(t) => {
				t.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
			}
			toml_edit::Item::Value(toml_edit::Value::InlineTable(t)) => t
				.iter()
				.map(|(k, v)| (k.to_string(), toml_edit::Item::Value(v.clone())))
				.collect(),
			_ => continue,
		};
		for (key, value) in entries {
			let shown = py_str(&value);
			changes.push(json!({"key": format!("{table}.{key}"), "value": shown, "words": format!("Sets {table}.{key} to {shown}"), "where": "i386/unattend.inf [Shell]"}));
		}
	}
	canonical(
		&json!({"schema": 1, "resolved": recipe, "changes": changes, "refused": [], "unchecked_needs": []}),
	)
}

fn main() -> ExitCode {
	let mut args: Vec<String> = std::env::args().skip(1).collect();
	// `FAKE_ENGINE_ENV_DUMP` names a file that gets the names of the `PYTHON*` variables this run was given, so a test can check a
	// native engine is started without them.
	if let Some(dump) = std::env::var_os("FAKE_ENGINE_ENV_DUMP") {
		let mut names: Vec<String> = std::env::vars_os()
			.map(|(name, _)| name.to_string_lossy().into_owned())
			.filter(|name| name.to_ascii_uppercase().starts_with("PYTHON"))
			.collect();
		names.sort();
		let _ = std::fs::write(dump, names.join("\n"));
	}
	if args == ["--version"] {
		println!("remix-engine 0.1.0 (fa4e000)");
		return ExitCode::SUCCESS;
	}
	if args.len() == 2 && args[0] == "--sleep" {
		sleep(args[1].parse().unwrap_or(60.0));
		return ExitCode::SUCCESS;
	}
	take(&mut args, "--work");
	take(&mut args, "--memory-max");
	if args.is_empty() {
		return ExitCode::from(fail("", "no command", None));
	}
	let command = args.remove(0);
	let mut rest = args;
	let code = match command.as_str() {
		"schema" => {
			let schema = crate_root().join("engine/schema/recipe-schema.json");
			let document: Value = serde_json::from_str(&read_text(&schema)).expect("JSON");
			print!("{}", canonical(&document));
			0
		}
		"probe" => {
			let disc = PathBuf::from(&rest[0]);
			if !disc.is_file() {
				fail("probe", "the disc is not here", Some("base.missing"))
			} else {
				let head = std::fs::read(&disc).unwrap_or_default();
				let kind = if head.starts_with(b"RL") {
					"rl-disc"
				} else {
					"afterglow-fork"
				};
				print!(
					"{}",
					canonical(
						&json!({"schema": 1, "kind": kind, "features": ["savers", "themes-10", "typography", "ui-font"], "files": 3})
					)
				);
				0
			}
		}
		"doctor" => {
			let scenario = scenario();
			let settings = &scenario["doctor"];
			let missing = strings(&settings["missing"]);
			let tools: Vec<Value> = [("xorriso", "1.5.8"), ("gcab", "1.6")]
				.iter()
				.map(|(name, version)| {
					let gone = missing.iter().any(|m| m == name);
					json!({"name": name, "path": if gone { Value::Null } else { json!(format!("/usr/bin/{name}")) }, "version": if gone { Value::Null } else { json!(version) }, "ok": !gone})
				})
				.collect();
			let kvm = settings.get("kvm").and_then(Value::as_bool).unwrap_or(true);
			print!(
				"{}",
				canonical(
					&json!({"schema": 1, "tools": tools, "kvm": kvm, "work": {"path": "", "free_bytes": 0}, "memory": {"total_bytes": 0, "available_bytes": 0}})
				)
			);
			u8::from(!missing.is_empty())
		}
		"remix-iso" | "remix-verify" | "remix-image" => build_command(&command, rest),
		"kit" => {
			let out = PathBuf::from(take(&mut rest, "--out").expect("--out"));
			take(&mut rest, "--iso");
			let scenario = scenario();
			if let Some(steps) = scenario["commands"].get("kit").and_then(Value::as_array) {
				run_steps(steps, &out, "kit", &[], "remix");
			}
			if let Some(parent) = out.parent() {
				std::fs::create_dir_all(parent).expect("folder");
			}
			std::fs::copy(
				scenario["kit"].as_str().expect("the scenario names a kit"),
				&out,
			)
			.expect("copy");
			0
		}
		"explain" | "lock" => {
			let folder = PathBuf::from(take(&mut rest, "--dir").unwrap_or_else(|| ".".into()));
			take(&mut rest, "--kit");
			if command == "explain" {
				print!("{}", explain(&folder));
				0
			} else if rest.iter().any(|arg| arg == "--check") {
				let lock = folder.join("remix.lock.json");
				let wanted = hex::encode(Sha256::digest(
					std::fs::read(folder.join("remix.toml")).expect("read"),
				));
				let current = std::fs::read_to_string(&lock)
					.ok()
					.and_then(|t| serde_json::from_str::<Value>(&t).ok());
				if current.is_some_and(|l| l["remix"]["sha256"].as_str() == Some(wanted.as_str())) {
					0
				} else {
					eprintln!("the recipe has changed since remix.lock.json was written");
					1
				}
			} else {
				let digest = hex::encode(Sha256::digest(
					std::fs::read(folder.join("remix.toml")).expect("read"),
				));
				std::fs::write(
					folder.join("remix.lock.json"),
					canonical(&json!({"schema": 1, "remix": {"sha256": digest}})),
				)
				.expect("write");
				0
			}
		}
		other => fail(other, "not built yet (the fake engine)", None),
	};
	let _ = std::io::stdout().flush();
	ExitCode::from(code)
}

fn crate_root() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
