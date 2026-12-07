// Tool discovery: where each external tool is, per host, and which copy was used.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! First match wins, the same code on every host:
//!
//! 1. `REMIX_TOOL_<NAME>` (upper case, `-` as `_`): a full path to that one tool.
//! 2. The sidecar folder: `tools/` beside the running binary, else `../share/remix-builder/tools/`
//!    relative to it, else `REMIX_TOOLS_DIR`. The tool is `bin/<name>[.exe]` inside it, and
//!    `tools.json` there records each file's SHA-256.
//! 3. `PATH`, with `PATHEXT` on Windows.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::hashing::sha256_file;

/// The tools `engine.toml` says the engine was tested with, embedded at build time.
const ENGINE_TOML: &str = include_str!("../../../../engine.toml");

/// Where a tool was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
	/// `REMIX_TOOL_<NAME>`.
	Env,
	/// A sidecar folder.
	Sidecar,
	/// `PATH`.
	Path,
}

impl Source {
	/// The word `doctor` prints.
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Env => "env",
			Self::Sidecar => "sidecar",
			Self::Path => "path",
		}
	}
}

/// A tool that was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
	/// The logical name asked for.
	pub name: String,
	/// The file to run.
	pub path: PathBuf,
	/// Which rule found it.
	pub source: Source,
	/// For a sidecar, the folder that holds `bin/` and `tools.json`.
	pub sidecar_root: Option<PathBuf>,
}

/// What the resolver reads from the host, collected once so a test can build its own.
#[derive(Debug, Clone, Default)]
pub struct Environment {
	/// The `REMIX_TOOL_*` and `REMIX_TOOLS_DIR` variables.
	pub vars: BTreeMap<String, OsString>,
	/// The folder of the running binary.
	pub exe_dir: Option<PathBuf>,
	/// The `PATH` folders.
	pub path: Vec<PathBuf>,
	/// Windows `PATHEXT`, lower case with the dot; empty on other hosts.
	pub pathext: Vec<String>,
	/// The file name suffix of a program (`.exe` on Windows).
	pub exe_suffix: String,
}

impl Environment {
	/// The running process's environment.
	pub fn process() -> Self {
		let vars = std::env::vars_os()
			.filter_map(|(key, value)| {
				let key = key.into_string().ok()?;
				(key.starts_with("REMIX_TOOL")).then_some((key, value))
			})
			.collect();
		let path = std::env::var_os("PATH")
			.map(|value| {
				std::env::split_paths(&value)
					.filter(|dir| !dir.as_os_str().is_empty())
					.collect()
			})
			.unwrap_or_default();
		let pathext = if cfg!(windows) {
			std::env::var("PATHEXT")
				.unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string())
				.split(';')
				.filter(|ext| !ext.is_empty())
				.map(str::to_lowercase)
				.collect()
		} else {
			Vec::new()
		};
		Self {
			vars,
			exe_dir: std::env::current_exe()
				.ok()
				.and_then(|exe| exe.parent().map(Path::to_path_buf)),
			path,
			pathext,
			exe_suffix: if cfg!(windows) {
				".exe".into()
			} else {
				String::new()
			},
		}
	}
}

/// The result of checking a sidecar against `tools.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verification {
	/// The tool is not a sidecar, or its folder has no `tools.json`.
	NotChecked,
	/// The recorded SHA-256 is the file's.
	Matches,
	/// The file's SHA-256 is not the recorded one, or the file is not listed.
	Differs(String),
}

/// Finds tools.
#[derive(Debug, Clone)]
pub struct Tools {
	env: Environment,
}

impl Tools {
	/// A resolver over `env`.
	pub fn new(env: Environment) -> Self {
		Self { env }
	}

	/// A resolver over the running process's environment.
	pub fn process() -> Self {
		Self::new(Environment::process())
	}

	/// The variable that names one tool: `REMIX_TOOL_QEMU_SYSTEM_I386`.
	pub fn env_name(name: &str) -> String {
		format!("REMIX_TOOL_{}", name.to_uppercase().replace('-', "_"))
	}

	/// The sidecar folders, in the order they are tried.
	pub fn sidecar_roots(&self) -> Vec<PathBuf> {
		let mut roots = Vec::new();
		if let Some(dir) = &self.env.exe_dir {
			roots.push(dir.join("tools"));
			roots.push(
				dir.join("..")
					.join("share")
					.join("remix-builder")
					.join("tools"),
			);
		}
		if let Some(dir) = self
			.env
			.vars
			.get("REMIX_TOOLS_DIR")
			.filter(|value| !value.is_empty())
		{
			roots.push(PathBuf::from(dir));
		}
		roots
	}

	/// Finds `name`, or `None` when no rule does.
	pub fn find(&self, name: &str) -> Option<Found> {
		let found = |path: PathBuf, source, sidecar_root| {
			Some(Found {
				name: name.to_string(),
				path,
				source,
				sidecar_root,
			})
		};
		if let Some(value) = self
			.env
			.vars
			.get(&Self::env_name(name))
			.filter(|value| !value.is_empty())
		{
			let path = PathBuf::from(value);
			if path.is_file() {
				return found(path, Source::Env, None);
			}
		}
		for root in self.sidecar_roots() {
			let path = root
				.join("bin")
				.join(format!("{name}{}", self.env.exe_suffix));
			if path.is_file() {
				return found(path, Source::Sidecar, Some(root));
			}
		}
		self.on_path(name)
			.and_then(|path| found(path, Source::Path, None))
	}

	fn on_path(&self, name: &str) -> Option<PathBuf> {
		let lower = name.to_lowercase();
		let mut names = vec![];
		if self.env.pathext.is_empty() {
			names.push(name.to_string());
		} else {
			if self
				.env
				.pathext
				.iter()
				.any(|ext| lower.ends_with(ext.as_str()))
			{
				names.push(name.to_string());
			}
			names.extend(self.env.pathext.iter().map(|ext| format!("{name}{ext}")));
		}
		self.env
			.path
			.iter()
			.flat_map(|dir| names.iter().map(move |candidate| dir.join(candidate)))
			.find(|path| is_runnable(path))
	}

	/// Checks a sidecar's SHA-256 against its folder's `tools.json`.
	pub fn verify(&self, found: &Found) -> Verification {
		let Some(root) = &found.sidecar_root else {
			return Verification::NotChecked;
		};
		let Ok(text) = std::fs::read_to_string(root.join("tools.json")) else {
			return Verification::NotChecked;
		};
		let Ok(manifest) = serde_json::from_str::<Value>(&text) else {
			return Verification::Differs("tools.json is not valid JSON".to_string());
		};
		let relative = found
			.path
			.strip_prefix(root)
			.map(|path| path.to_string_lossy().replace('\\', "/"))
			.unwrap_or_default();
		let listed = |key: &str| {
			manifest
				.get(key)
				.and_then(Value::as_array)
				.into_iter()
				.flatten()
				.find(|entry| entry.get("path").and_then(Value::as_str) == Some(relative.as_str()))
				.and_then(|entry| entry.get("sha256").and_then(Value::as_str))
				.map(str::to_string)
		};
		let Some(expected) = listed("tools").or_else(|| listed("files")) else {
			return Verification::Differs(format!("{relative} is not listed in tools.json"));
		};
		match sha256_file(&found.path) {
			Ok(actual) if actual == expected => Verification::Matches,
			Ok(actual) => Verification::Differs(format!(
				"{relative} has SHA-256 {actual}, tools.json says {expected}"
			)),
			Err(error) => Verification::Differs(format!("{relative} cannot be read: {error}")),
		}
	}
}

fn is_runnable(path: &Path) -> bool {
	if !path.is_file() {
		return false;
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		path.metadata()
			.is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
	}
	#[cfg(not(unix))]
	{
		true
	}
}

/// The tools `engine.toml` says the engine was tested with, by their `engine.toml` names.
pub fn pinned() -> BTreeMap<String, String> {
	toml::from_str::<toml::Table>(ENGINE_TOML)
		.ok()
		.and_then(|document| {
			document
				.get("tools")
				.and_then(toml::Value::as_table)
				.cloned()
		})
		.map(|tools| {
			tools
				.into_iter()
				.filter_map(|(name, version)| Some((name, version.as_str()?.to_string())))
				.collect()
		})
		.unwrap_or_default()
}

#[cfg(test)]
mod tests {
	use std::fs;

	use super::*;

	struct Host {
		_folder: tempfile::TempDir,
		root: PathBuf,
	}

	fn host() -> Host {
		let folder = tempfile::tempdir().unwrap();
		let root = folder.path().to_path_buf();
		Host {
			_folder: folder,
			root,
		}
	}

	fn suffix() -> &'static str {
		if cfg!(windows) { ".exe" } else { "" }
	}

	fn program(folder: &Path, name: &str) -> PathBuf {
		fs::create_dir_all(folder).unwrap();
		let path = folder.join(format!("{name}{}", suffix()));
		fs::write(&path, b"#!/bin/sh\n").unwrap();
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
		}
		path
	}

	fn environment(host: &Host) -> Environment {
		Environment {
			vars: BTreeMap::new(),
			exe_dir: Some(host.root.join("app/bin")),
			path: vec![host.root.join("pathdir")],
			pathext: if cfg!(windows) {
				vec![".exe".into(), ".cmd".into()]
			} else {
				vec![]
			},
			exe_suffix: suffix().into(),
		}
	}

	#[test]
	fn the_environment_variable_comes_first_then_the_sidecar_then_path() {
		let host = host();
		let on_path = program(&host.root.join("pathdir"), "xorriso");
		let mut env = environment(&host);
		let tools = |env: &Environment| Tools::new(env.clone()).find("xorriso");
		assert_eq!(
			tools(&env).unwrap(),
			Found {
				name: "xorriso".into(),
				path: on_path.clone(),
				source: Source::Path,
				sidecar_root: None
			}
		);

		let beside = program(&host.root.join("app/bin/tools/bin"), "xorriso");
		let found = tools(&env).unwrap();
		assert_eq!(
			(found.path.as_path(), found.source),
			(beside.as_path(), Source::Sidecar)
		);
		assert_eq!(found.sidecar_root, Some(host.root.join("app/bin/tools")));

		let chosen = program(&host.root.join("chosen"), "mine");
		env.vars
			.insert("REMIX_TOOL_XORRISO".into(), chosen.clone().into_os_string());
		let found = tools(&env).unwrap();
		assert_eq!((found.path, found.source), (chosen, Source::Env));
	}

	#[test]
	fn the_share_folder_and_the_tools_dir_variable_are_sidecar_folders() {
		let host = host();
		fs::create_dir_all(host.root.join("app/bin")).unwrap();
		let shared = program(&host.root.join("app/share/remix-builder/tools/bin"), "gcab");
		let found = Tools::new(environment(&host)).find("gcab").unwrap();
		assert_eq!(found.source, Source::Sidecar);
		assert!(found.path.ends_with(shared.file_name().unwrap()));
		assert!(
			found.path.starts_with(host.root.join("app/bin")),
			"{:?}",
			found.path
		);

		let elsewhere = program(&host.root.join("elsewhere/bin"), "zstd");
		let mut env = environment(&host);
		assert!(Tools::new(env.clone()).find("zstd").is_none());
		env.vars.insert("REMIX_TOOLS_DIR".into(), OsString::new());
		assert!(Tools::new(env.clone()).find("zstd").is_none());
		env.vars.insert(
			"REMIX_TOOLS_DIR".into(),
			host.root.join("elsewhere").into_os_string(),
		);
		let found = Tools::new(env).find("zstd").unwrap();
		assert_eq!((found.path, found.source), (elsewhere, Source::Sidecar));
	}

	#[test]
	fn a_variable_naming_a_missing_file_falls_through() {
		let host = host();
		let on_path = program(&host.root.join("pathdir"), "mkisofs");
		let mut env = environment(&host);
		env.vars.insert(
			"REMIX_TOOL_MKISOFS".into(),
			host.root.join("nope").into_os_string(),
		);
		assert_eq!(Tools::new(env).find("mkisofs").unwrap().path, on_path);
	}

	#[test]
	fn names_become_variables() {
		assert_eq!(
			Tools::env_name("qemu-system-i386"),
			"REMIX_TOOL_QEMU_SYSTEM_I386"
		);
		assert_eq!(Tools::env_name("xorriso"), "REMIX_TOOL_XORRISO");
	}

	#[test]
	fn nothing_found_is_none() {
		let host = host();
		assert!(
			Tools::new(environment(&host))
				.find("no-such-tool")
				.is_none()
		);
	}

	#[cfg(unix)]
	#[test]
	fn a_file_without_the_execute_bit_is_not_on_path() {
		let host = host();
		let path = program(&host.root.join("pathdir"), "plain");
		use std::os::unix::fs::PermissionsExt;
		fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
		assert!(Tools::new(environment(&host)).find("plain").is_none());
	}

	#[test]
	fn a_sidecar_is_checked_against_tools_json() {
		let host = host();
		let root = host.root.join("app/bin/tools");
		let tool = program(&root.join("bin"), "zstd");
		let tools = Tools::new(environment(&host));
		let found = tools.find("zstd").unwrap();
		assert_eq!(tools.verify(&found), Verification::NotChecked);
		let relative = format!("bin/zstd{}", suffix());
		let digest = sha256_file(&tool).unwrap();
		fs::write(root.join("tools.json"), format!(r#"{{"schema":1,"tools":[{{"name":"zstd","path":"{relative}","sha256":"{digest}"}}],"files":[]}}"#)).unwrap();
		assert_eq!(tools.verify(&found), Verification::Matches);
		fs::write(
			root.join("tools.json"),
			format!(
				r#"{{"schema":1,"tools":[{{"name":"zstd","path":"{relative}","sha256":"{}"}}]}}"#,
				"0".repeat(64)
			),
		)
		.unwrap();
		assert!(
			matches!(tools.verify(&found), Verification::Differs(text) if text.contains("tools.json says"))
		);
		fs::write(root.join("tools.json"), r#"{"schema":1,"tools":[]}"#).unwrap();
		assert!(
			matches!(tools.verify(&found), Verification::Differs(text) if text.contains("not listed"))
		);
	}

	#[test]
	fn the_pins_come_from_engine_toml() {
		let pins = pinned();
		assert_eq!(pins.get("xorriso").map(String::as_str), Some("1.5.8"));
		assert!(pins.contains_key("mtools") && pins.contains_key("qemu-system-i386"));
	}
}
