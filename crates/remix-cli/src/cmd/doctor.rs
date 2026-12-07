// doctor: is this computer ready to build a remix?
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix doctor`: the engine and its `doctor --json`, merged with the tools `engine.toml`
//! pins; `/dev/kvm`; free space on the work folder's and the current folder's file systems
//! against 18 GB (RMX-32); memory and how a cap can be applied. Exit 0 ready, 3 not.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::context::{Ctx, MEMORY_CAP_BYTES};
use crate::engine::{self, ARGV, Engine};
use crate::error::CliError;
use crate::output::{Reply, Warning};

/// The free space a build needs on the work and remix folders' file systems (RMX-32): 18 GiB.
pub const DISK_FLOOR_BYTES: u64 = 18 * 1024 * 1024 * 1024;

/// The tools `engine.toml` pins, by name.
fn pinned_tools(ctx: &Ctx) -> BTreeMap<String, String> {
	let mut candidates = Vec::new();
	if let Some(repository) = ctx.repository() {
		candidates.push(repository.join("engine.toml"));
	}
	if let Some(dir) = ctx.exe.parent() {
		candidates.push(dir.join("engine.toml"));
		candidates.push(dir.join("../share/remix-builder/engine.toml"));
	}
	for path in candidates {
		if let Ok(text) = std::fs::read_to_string(&path)
			&& let Ok(document) = text.parse::<toml::Table>()
			&& let Some(tools) = document.get("tools").and_then(|v| v.as_table())
		{
			return tools
				.iter()
				.filter_map(|(name, value)| value.as_str().map(|v| (name.clone(), v.to_string())))
				.collect();
		}
	}
	BTreeMap::new()
}

fn numbers(version: &str) -> Vec<u64> {
	version
		.split(|c: char| !c.is_ascii_digit())
		.filter(|part| !part.is_empty())
		.filter_map(|part| part.parse().ok())
		.collect()
}

/// True when `found` is older than `pinned`.
fn older(found: &str, pinned: &str) -> bool {
	numbers(found) < numbers(pinned)
}

/// The mount point of the file system holding `path`.
fn mount_of(path: &Path) -> String {
	let Ok(text) = std::fs::read_to_string("/proc/self/mountinfo") else {
		return "?".to_string();
	};
	let real = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
	let mut best = PathBuf::from("/");
	for line in text.lines() {
		if let Some(mount) = line.split_whitespace().nth(4) {
			let mount = PathBuf::from(mount.replace("\\040", " "));
			if real.starts_with(&mount) && mount.as_os_str().len() >= best.as_os_str().len() {
				best = mount;
			}
		}
	}
	best.display().to_string()
}

fn disk(what: &str, path: &Path) -> Value {
	let mut probe = path.to_path_buf();
	while !probe.exists() && probe.pop() {}
	let free = crate::sys::free_bytes(&probe);
	json!({
		"what": what,
		"path": path.display().to_string(),
		"mount": mount_of(&probe),
		"free_bytes": free,
		"needed_bytes": DISK_FLOOR_BYTES,
		"ok": free >= DISK_FLOOR_BYTES,
	})
}

fn total_memory() -> u64 {
	std::fs::read_to_string("/proc/meminfo")
		.ok()
		.and_then(|text| {
			text.lines()
				.find_map(|line| line.strip_prefix("MemTotal:").map(str::to_string))
		})
		.and_then(|rest| {
			rest.split_whitespace()
				.next()
				.and_then(|n| n.parse::<u64>().ok())
		})
		.map(|kib| kib * 1024)
		.unwrap_or(0)
}

fn python_entry() -> Value {
	let output = Command::new("python3").arg("--version").output();
	let version = output
		.ok()
		.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
		.and_then(|text| text.split_whitespace().nth(1).map(str::to_string));
	let ok = version
		.as_deref()
		.is_some_and(|v| numbers(v) >= vec![3, 12]);
	json!({
		"name": "python3",
		"path": which("python3"),
		"version": version,
		"pinned": ">=3.12",
		"ok": ok,
	})
}

fn which(name: &str) -> Option<String> {
	std::env::var_os("PATH").and_then(|paths| {
		std::env::split_paths(&paths)
			.map(|dir| dir.join(name))
			.find(|candidate| candidate.is_file())
			.map(|path| path.display().to_string())
	})
}

/// Runs `doctor`.
pub fn run(ctx: &Ctx) -> Result<Reply, CliError> {
	let mut warnings = Vec::new();
	let pins = pinned_tools(ctx);
	let mut tools = vec![python_entry()];
	let mut engine_json = json!({"found": false, "kind": null, "argv": ARGV, "root": null, "version": null, "commit": null});
	let mut engine_ok = false;
	let mut engine_problem = None;
	let mut engine_kvm = None;
	match Engine::connect(ctx) {
		Ok(engine) => {
			engine_json = json!({
				"found": true,
				"kind": engine.kind.word(),
				"argv": engine.argv(),
				"root": engine.root.display().to_string(),
				"version": engine.version,
				"commit": engine.commit,
			});
			engine_ok = true;
			if let Some(mismatch) = engine::check_bundle(&engine.root) {
				let text = format!(
					"{} does not match its .sha256 file (expected {}, found {}); the bundle is damaged or was changed",
					mismatch.file.display(),
					mismatch.expected,
					mismatch.found
				);
				engine_ok = false;
				engine_problem = Some(text.clone());
				warnings.push(Warning {
					code: "tool.version".to_string(),
					text,
					subject: Some(mismatch.file.display().to_string()),
				});
			}
			if let Some(pinned) = pins_engine_version(ctx)
				&& older(&engine.version, &pinned)
			{
				warnings.push(Warning {
					code: "tool.version".to_string(),
					text: format!(
						"the engine is {}; engine.toml names {pinned}",
						engine.version
					),
					subject: Some("remix-engine".to_string()),
				});
			}
			let args = [OsString::from("doctor"), OsString::from("--json")];
			match engine.command(&ctx.work, &args, true).output() {
				Ok(output) => {
					// The engine exits 1 when a tool every build needs is missing, still printing its document.
					match serde_json::from_slice::<Value>(&output.stdout) {
						Ok(document) => {
							engine_kvm = document.get("kvm").and_then(Value::as_bool);
							for tool in document
								.get("tools")
								.and_then(Value::as_array)
								.into_iter()
								.flatten()
							{
								let name = tool.get("name").and_then(Value::as_str).unwrap_or("");
								let version = tool.get("version").and_then(Value::as_str);
								let pinned = pins.get(name).cloned();
								let mut ok =
									tool.get("ok").and_then(Value::as_bool).unwrap_or(false);
								if let (Some(found), Some(pinned)) = (version, &pinned) {
									if older(found, pinned) {
										ok = false;
									} else if found != pinned {
										warnings.push(Warning {
											code: "tool.version".to_string(),
											text: format!(
												"{name} is {found}; the disc is pinned to {pinned}. Bytes may differ."
											),
											subject: Some(name.to_string()),
										});
									}
								}
								tools.push(json!({
									"name": name,
									"path": tool.get("path"),
									"version": version,
									"pinned": pinned,
									"ok": ok,
								}));
							}
						}
						Err(_) => {
							engine_ok = false;
							engine_problem =
								Some("the engine's doctor did not print JSON".to_string());
						}
					}
				}
				Err(error) => {
					engine_ok = false;
					engine_problem = Some(format!("the engine could not be run: {error}"));
				}
			}
		}
		Err(error) => engine_problem = Some(error.message),
	}
	let kvm = std::fs::OpenOptions::new()
		.read(true)
		.write(true)
		.open("/dev/kvm")
		.is_ok();
	let disks = vec![
		disk("work", &ctx.work),
		disk(
			"folder",
			&std::path::absolute(&ctx.dir).unwrap_or_else(|_| ctx.dir.clone()),
		),
	];
	let method = engine::cap_method();
	let tools_ok = tools
		.iter()
		.all(|tool| tool.get("ok").and_then(Value::as_bool).unwrap_or(false));
	let disks_ok = disks
		.iter()
		.all(|d| d.get("ok").and_then(Value::as_bool).unwrap_or(false));
	let build_host = engine_ok && tools_ok;
	let ready = build_host && kvm && disks_ok;
	let data = json!({
		"ready": ready,
		"build_host": build_host,
		"engine": engine_json,
		"tools": tools,
		"kvm": {"present": kvm},
		"disk": disks,
		"memory": {"total_bytes": total_memory(), "cap_bytes": MEMORY_CAP_BYTES, "method": method},
	});
	let mut human = String::new();
	let mark = |ok: bool| if ok { "ok     " } else { "PROBLEM" };
	human.push_str(&format!(
		"{} engine: {}\n",
		mark(engine_ok),
		match (&engine_problem, data["engine"]["root"].as_str()) {
			(Some(problem), _) => problem.clone(),
			(None, Some(root)) => format!(
				"remix-engine {} at {root} ({} engine)",
				data["engine"]["version"].as_str().unwrap_or("?"),
				data["engine"]["kind"].as_str().unwrap_or("?")
			),
			(None, None) => "not found".to_string(),
		}
	));
	for tool in data["tools"].as_array().into_iter().flatten() {
		human.push_str(&format!(
			"{} {}: {}\n",
			mark(tool["ok"].as_bool().unwrap_or(false)),
			tool["name"].as_str().unwrap_or(""),
			tool["version"].as_str().unwrap_or("not found")
		));
	}
	human.push_str(&format!(
		"{} KVM: {}{}\n",
		mark(kvm),
		if kvm {
			"available"
		} else {
			"not available; the test boot would take hours"
		},
		match engine_kvm {
			Some(value) if value != kvm => " (the engine disagrees)",
			_ => "",
		}
	));
	for d in &disks {
		human.push_str(&format!(
			"{} disk ({}): {} GB free on {}, {} GB needed\n",
			mark(d["ok"].as_bool().unwrap_or(false)),
			d["what"].as_str().unwrap_or(""),
			d["free_bytes"].as_u64().unwrap_or(0) / 1_000_000_000,
			d["mount"].as_str().unwrap_or("?"),
			DISK_FLOOR_BYTES / 1_000_000_000
		));
	}
	human.push_str(&format!(
		"ok      memory: {} GB; builds are capped at {} GB with {method}\n",
		total_memory() / 1_000_000_000,
		MEMORY_CAP_BYTES / (1024 * 1024 * 1024)
	));
	human.push_str(if ready {
		"This computer is ready to build.\n"
	} else {
		"This computer is not ready to build; fix the problems above.\n"
	});
	let mut reply = Reply::new(data, human);
	reply.warnings = warnings;
	reply.exit = if ready { 0 } else { 3 };
	Ok(reply)
}

fn pins_engine_version(ctx: &Ctx) -> Option<String> {
	let mut candidates = Vec::new();
	if let Some(repository) = ctx.repository() {
		candidates.push(repository.join("engine.toml"));
	}
	if let Some(dir) = ctx.exe.parent() {
		candidates.push(dir.join("engine.toml"));
	}
	candidates.into_iter().find_map(|path| {
		let text = std::fs::read_to_string(path).ok()?;
		let document = text.parse::<toml::Table>().ok()?;
		document
			.get("engine")?
			.get("version")?
			.as_str()
			.map(str::to_string)
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn versions_compare_by_number() {
		assert!(older("1.5.8", "1.5.9"));
		assert!(older("1.6", "1.11"));
		assert!(!older("1.11", "1.6"));
		assert!(!older("11.1.3", "11.1.3"));
		assert!(!older("3.14.9", "3.12"));
	}

	#[test]
	fn the_disk_floor_is_eighteen_gibibytes() {
		assert_eq!(DISK_FLOOR_BYTES, 19_327_352_832);
	}
}
