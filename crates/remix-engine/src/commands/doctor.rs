// `remix-engine doctor [--json]`: the tools, the accelerator, free disk and memory a build needs.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix-engine doctor [--json]`. The document is the Python engine's, with `engine.mode` `binary`,
//! a `source` on each tool (`env`, `sidecar` or `path`) and an `accel` field naming the accelerator.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::time::Duration;

use regex_lite::Regex;
use serde_json::{Value, json};

use super::Context;
use crate::core::canonical;
use crate::core::errors::Failure;
use crate::host::accel;
use crate::host::process::{ToolCall, ToolRunner};
use crate::host::tools::{Found, Verification, pinned};

/// The command's name on the command line.
pub const NAME: &str = "doctor";
/// One line of help.
pub const HELP: &str = "report the tools, KVM, disk space and memory";
/// The package that builds it.
pub const PACKAGE: &str = "WP-RMX-R1";
/// Whether it still answers "not built yet".
pub const STUB: bool = false;

/// The command's arguments.
#[derive(Debug, Clone, clap::Args)]
pub struct Args {
	/// Print the report as JSON.
	#[arg(long)]
	pub json: bool,
}

/// The tools the report names and the argument that prints each one's version.
pub const TOOLS: [(&str, &str); 9] = [
	("xorriso", "-version"),
	("mkisofs", "--version"),
	("genisoimage", "--version"),
	("gcab", "--version"),
	("cabextract", "--version"),
	("mcopy", "--version"),
	("qemu-system-i386", "--version"),
	("qemu-img", "--version"),
	("zstd", "--version"),
];
/// The ISO writers; one of them is needed.
pub const WRITERS: [&str; 2] = ["mkisofs", "genisoimage"];
/// The tools every build needs.
pub const REQUIRED: [&str; 3] = ["xorriso", "gcab", "cabextract"];

/// The `engine.toml` name of a tool whose doctor name is spelled differently.
fn pin_name(name: &str) -> &str {
	if name == "mcopy" { "mtools" } else { name }
}

/// The first version-like number in the first line of a tool's output.
pub fn version_in(text: &str) -> Option<String> {
	let pattern = Regex::new(r"\d+(?:\.\d+)+(?:[a-z]\d+)?").ok()?;
	pattern
		.find(text.lines().next().unwrap_or(""))
		.map(|found| found.as_str().to_string())
}

fn tool_version(runner: &dyn ToolRunner, path: &Path, flag: &str) -> Option<String> {
	let mut call = ToolCall::new(path, [flag]);
	call.timeout = Some(Duration::from_secs(20));
	let output = runner.run(&call).ok()?;
	let text = if output.stdout.is_empty() {
		output.stderr_text()
	} else {
		output.stdout_text()
	};
	version_in(&text)
}

/// `/proc/meminfo` as total and available bytes.
pub fn parse_meminfo(text: &str) -> (u64, u64) {
	let value = |key: &str| {
		text.lines()
			.find_map(|line| line.strip_prefix(key)?.strip_prefix(':'))
			.and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
			.map_or(0, |kib| kib * 1024)
	};
	(value("MemTotal"), value("MemAvailable"))
}

/// The available bytes `vm_stat` reports on macOS: free, inactive and speculative pages.
pub fn parse_vm_stat(text: &str) -> u64 {
	let page_size = text
		.lines()
		.next()
		.and_then(|line| {
			line.split("page size of ")
				.nth(1)?
				.split_whitespace()
				.next()?
				.parse::<u64>()
				.ok()
		})
		.unwrap_or(4096);
	let pages = |key: &str| {
		text.lines()
			.find_map(|line| {
				line.strip_prefix(key)?
					.trim()
					.trim_end_matches('.')
					.parse::<u64>()
					.ok()
			})
			.unwrap_or(0)
	};
	(pages("Pages free:") + pages("Pages inactive:") + pages("Pages speculative:")) * page_size
}

/// Total and available memory in bytes, `(0, 0)` where the host does not say.
fn memory(runner: &dyn ToolRunner) -> (u64, u64) {
	let ask = |program: &str, args: &[&str]| {
		let mut call = ToolCall::new(program, args.iter().copied());
		call.timeout = Some(Duration::from_secs(20));
		runner.run(&call).ok().map(|output| output.stdout_text())
	};
	match std::env::consts::OS {
		"linux" => std::fs::read_to_string("/proc/meminfo")
			.map(|text| parse_meminfo(&text))
			.unwrap_or((0, 0)),
		"macos" => {
			let total = ask("sysctl", &["-n", "hw.memsize"])
				.and_then(|text| text.trim().parse().ok())
				.unwrap_or(0);
			(
				total,
				ask("vm_stat", &[]).map_or(0, |text| parse_vm_stat(&text)),
			)
		}
		"windows" => {
			let script = "$o = Get-CimInstance Win32_OperatingSystem; \"$($o.TotalVisibleMemorySize) $($o.FreePhysicalMemory)\"";
			let numbers: Vec<u64> = ask("powershell", &["-NoProfile", "-Command", script])
				.map(|text| {
					text.split_whitespace()
						.filter_map(|part| part.parse().ok())
						.collect()
				})
				.unwrap_or_default();
			match numbers[..] {
				[total, free] => (total * 1024, free * 1024),
				_ => (0, 0),
			}
		}
		_ => (0, 0),
	}
}

/// The free bytes on the file system holding `path` (its nearest existing parent), 0 when unknown.
pub fn free_bytes(path: &Path) -> u64 {
	let mut folder = path.to_path_buf();
	while !folder.exists() && folder.pop() {}
	fs4::available_space(&folder).unwrap_or(0)
}

/// A line for each found tool whose version does not start with the tested one. Only a warning, never a failure.
pub fn differences(tools: &[Value], pins: &BTreeMap<String, String>) -> Vec<String> {
	let mut lines = Vec::new();
	for tool in tools {
		let name = tool["name"].as_str().unwrap_or("");
		let (Some(pin), Some(version)) = (pins.get(pin_name(name)), tool["version"].as_str())
		else {
			continue;
		};
		if tool["ok"].as_bool() == Some(true) {
			let tested: Vec<&str> = pin.split('.').collect();
			let found: Vec<&str> = version.split('.').take(tested.len()).collect();
			if found != tested {
				lines.push(format!("{name} {version} differs from the tested {pin}"));
			}
		}
	}
	lines
}

/// The report as a JSON document.
pub fn report(context: &Context) -> Value {
	let mut tools = Vec::new();
	let mut warnings_for_sidecars = Vec::new();
	for (name, flag) in TOOLS {
		let found: Option<Found> = context.tools.find(name);
		if let Some(found) = &found
			&& let Verification::Differs(text) = context.tools.verify(found)
		{
			warnings_for_sidecars.push(format!("{name}: {text}"));
		}
		tools.push(json!({
			"name": name,
			"path": found.as_ref().map(|found| found.path.to_string_lossy().into_owned()),
			"version": found.as_ref().and_then(|found| tool_version(context.runner.as_ref(), &found.path, flag)),
			"ok": found.is_some(),
			"source": found.as_ref().map(|found| found.source.as_str()),
		}));
	}
	let mut warnings = differences(&tools, &pinned());
	warnings.extend(warnings_for_sidecars);
	let accel = accel::detect(
		context.runner.as_ref(),
		context.tools.find("qemu-system-i386").as_ref(),
	);
	let (total, available) = memory(context.runner.as_ref());
	json!({
		"schema": 1,
		"engine": {"version": env!("CARGO_PKG_VERSION"), "commit": env!("REMIX_ENGINE_COMMIT"), "mode": "binary"},
		"tools": tools,
		"warnings": warnings,
		"accel": accel.as_str(),
		"kvm": accel::kvm_usable(),
		"work": {"path": context.work.to_string_lossy(), "free_bytes": free_bytes(&context.work)},
		"memory": {"total_bytes": total, "available_bytes": available},
	})
}

/// The tools every build needs that are not here: xorriso, gcab, cabextract and one ISO writer.
pub fn missing(document: &Value) -> Vec<String> {
	let have: Vec<&str> = document["tools"]
		.as_array()
		.into_iter()
		.flatten()
		.filter(|tool| tool["ok"].as_bool() == Some(true))
		.filter_map(|tool| tool["name"].as_str())
		.collect();
	let mut absent: Vec<String> = REQUIRED
		.iter()
		.filter(|name| !have.contains(name))
		.map(|name| name.to_string())
		.collect();
	if !WRITERS.iter().any(|name| have.contains(name)) {
		absent.push("mkisofs or genisoimage".to_string());
	}
	absent
}

/// The report as the lines `doctor` prints without `--json`.
pub fn render(document: &Value) -> String {
	let engine = &document["engine"];
	let mut text = format!(
		"{:<18}{} ({}), running from a {}\n",
		"engine",
		engine["version"].as_str().unwrap_or(""),
		engine["commit"].as_str().unwrap_or(""),
		engine["mode"].as_str().unwrap_or("")
	);
	for tool in document["tools"].as_array().into_iter().flatten() {
		let state = if tool["ok"].as_bool() == Some(true) {
			format!(
				"{} ({})",
				tool["path"].as_str().unwrap_or(""),
				tool["version"].as_str().unwrap_or("version unknown")
			)
		} else {
			"missing".to_string()
		};
		text.push_str(&format!(
			"{:<18}{state}\n",
			tool["name"].as_str().unwrap_or("")
		));
	}
	text.push_str(&format!(
		"{:<18}{}\n",
		"kvm",
		if document["kvm"].as_bool() == Some(true) {
			"usable"
		} else {
			"not usable"
		}
	));
	text.push_str(&format!(
		"{:<18}{}\n",
		"accelerator",
		document["accel"].as_str().unwrap_or("")
	));
	text.push_str(&format!(
		"{:<18}{}, {} GiB free\n",
		"work folder",
		document["work"]["path"].as_str().unwrap_or(""),
		document["work"]["free_bytes"].as_u64().unwrap_or(0) / (1 << 30)
	));
	let memory = &document["memory"];
	text.push_str(&format!(
		"{:<18}{} MiB available of {} MiB\n",
		"memory",
		memory["available_bytes"].as_u64().unwrap_or(0) / (1 << 20),
		memory["total_bytes"].as_u64().unwrap_or(0) / (1 << 20)
	));
	text
}

/// Runs the command.
pub fn run(args: &Args, context: &Context) -> Result<i32, Failure> {
	let document = report(context);
	let absent = missing(&document);
	let mut out = std::io::stdout().lock();
	if args.json {
		out.write_all(canonical::dumps(&document, false).as_bytes())?;
	} else {
		out.write_all(render(&document).as_bytes())?;
	}
	out.flush()?;
	let mut err = std::io::stderr().lock();
	for line in document["warnings"]
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
	{
		let _ = writeln!(err, "remix-engine doctor: warning: {line}");
	}
	if !absent.is_empty() {
		let _ = writeln!(err, "remix-engine doctor: missing {}", absent.join(", "));
		return Ok(1);
	}
	Ok(0)
}

#[cfg(test)]
mod tests {
	use std::io;
	use std::sync::Arc;

	use super::*;
	use crate::host::memory::Memory;
	use crate::host::process::ToolOutput;
	use crate::host::tools::{Environment, Tools};

	/// Answers a tool's version flag by its file name.
	struct Fake;

	impl ToolRunner for Fake {
		fn run(&self, call: &ToolCall) -> io::Result<ToolOutput> {
			let name = call
				.program
				.file_stem()
				.unwrap_or_default()
				.to_string_lossy()
				.into_owned();
			let (stdout, stderr) = match name.as_str() {
				"xorriso" => (
					"xorriso 1.5.8 : RockRidge filesystem manipulator, libburnia project.\nmore",
					"",
				),
				"mkisofs" => ("", "mkisofs 3.02a09 (x86_64-pc-linux-gnu)\n"),
				"zstd" => (
					"*** Zstandard CLI (64-bit) v1.4.0, by Yann Collet ***\n",
					"",
				),
				"gcab" => ("", ""),
				_ => ("tool without a version\n", ""),
			};
			Ok(ToolOutput {
				code: Some(0),
				stdout: stdout.into(),
				stderr: stderr.into(),
			})
		}
	}

	fn fake_tool(folder: &Path, name: &str) {
		std::fs::create_dir_all(folder).unwrap();
		let suffix = if cfg!(windows) { ".exe" } else { "" };
		let path = folder.join(format!("{name}{suffix}"));
		std::fs::write(&path, b"x").unwrap();
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
		}
	}

	fn context(folder: &Path, names: &[&str]) -> Context {
		for name in names {
			fake_tool(&folder.join("bin"), name);
		}
		let env = Environment {
			vars: BTreeMap::new(),
			exe_dir: None,
			path: vec![folder.join("bin")],
			pathext: if cfg!(windows) {
				vec![".exe".into()]
			} else {
				vec![]
			},
			exe_suffix: if cfg!(windows) {
				".exe".into()
			} else {
				String::new()
			},
		};
		let mut context = Context::process(folder.join("work"), Arc::new(Memory::new()));
		context.tools = Tools::new(env);
		context.runner = Arc::new(Fake);
		context
	}

	#[test]
	fn versions_are_the_first_number_with_dots_of_the_first_line() {
		assert_eq!(
			version_in("xorriso 1.5.8 : RockRidge\nx 9.9"),
			Some("1.5.8".into())
		);
		assert_eq!(
			version_in("mkisofs 3.02a09 (x86_64)"),
			Some("3.02a09".into())
		);
		assert_eq!(
			version_in("QEMU emulator version 11.1.3 (Debian)"),
			Some("11.1.3".into())
		);
		assert_eq!(version_in("no number"), None);
		assert_eq!(version_in(""), None);
	}

	#[test]
	fn the_report_has_every_field_of_the_python_document_and_the_new_ones() {
		let folder = tempfile::tempdir().unwrap();
		let context = context(folder.path(), &["xorriso", "mkisofs", "gcab", "zstd"]);
		let document = report(&context);
		assert_eq!(document["schema"], 1);
		assert_eq!(document["engine"]["mode"], "binary");
		assert_eq!(document["engine"]["version"], "0.1.0");
		for key in ["tools", "warnings", "kvm", "work", "memory", "accel"] {
			assert!(document.get(key).is_some(), "{key}");
		}
		let tools = document["tools"].as_array().unwrap();
		let names: Vec<&str> = tools
			.iter()
			.map(|tool| tool["name"].as_str().unwrap())
			.collect();
		assert_eq!(
			names,
			[
				"xorriso",
				"mkisofs",
				"genisoimage",
				"gcab",
				"cabextract",
				"mcopy",
				"qemu-system-i386",
				"qemu-img",
				"zstd"
			]
		);
		let xorriso = &tools[0];
		assert_eq!(
			(
				xorriso["ok"].clone(),
				xorriso["version"].clone(),
				xorriso["source"].clone()
			),
			(json!(true), json!("1.5.8"), json!("path"))
		);
		assert_eq!(tools[1]["version"], "3.02a09");
		assert_eq!(
			tools[2],
			json!({"name": "genisoimage", "ok": false, "path": null, "source": null, "version": null})
		);
		assert_eq!(tools[3]["version"], Value::Null);
		assert!(document["work"]["free_bytes"].as_u64().unwrap() > 0);
		// zstd 1.4.0 is not the tested 1.5.7.
		assert_eq!(
			document["warnings"],
			json!(["zstd 1.4.0 differs from the tested 1.5.7"])
		);
	}

	#[test]
	fn a_build_needs_xorriso_gcab_cabextract_and_a_writer() {
		let folder = tempfile::tempdir().unwrap();
		let all = report(&context(
			folder.path(),
			&["xorriso", "gcab", "cabextract", "genisoimage"],
		));
		assert!(missing(&all).is_empty());
		let folder = tempfile::tempdir().unwrap();
		let some = report(&context(folder.path(), &["xorriso"]));
		assert_eq!(
			missing(&some),
			["gcab", "cabextract", "mkisofs or genisoimage"]
		);
	}

	#[test]
	fn the_text_form_lines_up_in_columns() {
		let folder = tempfile::tempdir().unwrap();
		let text = render(&report(&context(folder.path(), &["xorriso"])));
		assert!(
			text.starts_with(&format!("{:<18}0.1.0 (", "engine")),
			"{text}"
		);
		assert!(text.contains("running from a binary\n"));
		assert!(text.contains(&format!("{:<18}missing\n", "gcab")));
		assert!(text.contains("(1.5.8)\n"));
		assert!(text.contains(&format!("{:<18}", "work folder")));
	}

	#[test]
	fn differences_compare_the_leading_parts_and_skip_missing_tools() {
		let pins = BTreeMap::from([
			("xorriso".to_string(), "1.5.8".to_string()),
			("mtools".to_string(), "4".to_string()),
		]);
		let tools = vec![
			json!({"name": "xorriso", "version": "1.5.6", "ok": true}),
			json!({"name": "mcopy", "version": "4.0.43", "ok": true}),
			json!({"name": "gcab", "version": "9", "ok": true}),
			json!({"name": "xorriso", "version": null, "ok": true}),
		];
		assert_eq!(
			differences(&tools, &pins),
			["xorriso 1.5.6 differs from the tested 1.5.8"]
		);
	}

	#[test]
	fn memory_is_read_from_each_hosts_own_text() {
		assert_eq!(
			parse_meminfo("MemTotal:       16384 kB\nMemFree: 1 kB\nMemAvailable:    8192 kB\n"),
			(16384 * 1024, 8192 * 1024)
		);
		assert_eq!(parse_meminfo(""), (0, 0));
		let vm_stat = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:                               10.\nPages active:                            99.\nPages inactive:                            5.\nPages speculative:                         1.\n";
		assert_eq!(parse_vm_stat(vm_stat), 16 * 16384);
	}

	#[test]
	fn free_space_is_found_for_a_folder_that_does_not_exist_yet() {
		let folder = tempfile::tempdir().unwrap();
		assert!(free_bytes(&folder.path().join("a/b/c")) > 0);
	}
}
