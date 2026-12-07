// Which engine `remix` finds and how it starts it, on every host.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The engine lookup (`src/engine.rs`) through the binary: `REMIX_ENGINE` naming a native engine or a Python one, the native
//! engine beside `remix` when nothing is set, and no `PYTHON*` variables reaching a native engine. The order of the candidates is
//! covered by the unit tests in `engine.rs`. `build.rs` and `verify.rs` run on every host; only their two cancel tests, which send
//! `remix` SIGTERM, are Unix tests, and the test below says so on a host that does not run them.

mod common;

use std::path::PathBuf;
use std::process::Command;

use common::{World, result_of};
use serde_json::Value;

/// `remix --json doctor` and the engine part of what it says.
fn engine_of(command: &mut Command) -> Value {
	let output = command.args(["--json", "doctor"]).output().unwrap();
	result_of(&output)["engine"].clone()
}

#[test]
fn remix_engine_names_a_native_engine_and_doctor_says_so() {
	let world = World::new();
	let engine = common::fake_engine();
	let mut command = world.remix();
	command.env("REMIX_ENGINE", &engine);
	let found = engine_of(&mut command);
	assert_eq!(found["found"], true, "{found}");
	assert_eq!(found["kind"], "native");
	assert_eq!(
		found["argv"],
		serde_json::json!([engine.display().to_string()])
	);
	assert_eq!(found["version"], "0.1.0");
}

#[test]
fn a_native_engine_is_started_with_no_python_variables() {
	let world = World::new();
	let dump = world.root.join("python-variables.txt");
	let mut command = world.remix();
	command
		.env("REMIX_ENGINE", common::fake_engine())
		.env("PYTHONPATH", "/nowhere")
		.env("PYTHONHOME", "/nowhere")
		.env("PYTHONSTARTUP", "/nowhere")
		.env("FAKE_ENGINE_ENV_DUMP", &dump);
	assert_eq!(engine_of(&mut command)["found"], true);
	assert_eq!(std::fs::read_to_string(&dump).unwrap(), "");
}

#[test]
fn a_native_engine_beside_remix_is_found_when_nothing_else_is_set() {
	let world = World::new();
	let bin = world.root.join("install/bin");
	std::fs::create_dir_all(&bin).unwrap();
	let remix = bin.join(format!("remix{}", std::env::consts::EXE_SUFFIX));
	std::fs::copy(env!("CARGO_BIN_EXE_remix"), &remix).unwrap();
	let native = remix_engine_testkit::fake_engine_as_remix_engine();
	std::fs::copy(&native, bin.join(native.file_name().unwrap())).unwrap();
	let mut command = Command::new(&remix);
	command
		.env("HOME", world.root.join("home"))
		.env("REMIX_WORK", world.root.join("work"))
		.env_remove("REMIX_ENGINE")
		.current_dir(&world.root);
	let found = engine_of(&mut command);
	assert_eq!(found["found"], true, "{found}");
	assert_eq!(found["kind"], "native");
	assert_eq!(
		PathBuf::from(found["root"].as_str().unwrap()),
		remix_model::safe::resolve(&bin).join(native.file_name().unwrap())
	);
	// With nothing beside it, nothing is found.
	std::fs::remove_file(bin.join(native.file_name().unwrap())).unwrap();
	let mut command = Command::new(&remix);
	command
		.env("HOME", world.root.join("home"))
		.env("REMIX_WORK", world.root.join("work"))
		.env_remove("REMIX_ENGINE")
		.current_dir(&world.root);
	assert_eq!(engine_of(&mut command)["found"], false);
}

#[test]
fn a_file_that_is_not_called_remix_engine_is_not_an_engine() {
	let world = World::new();
	let stray = world.root.join("fake-engine");
	std::fs::copy(common::fake_engine(), &stray).unwrap();
	let mut command = world.remix();
	command.env("REMIX_ENGINE", &stray);
	assert_eq!(engine_of(&mut command)["found"], false);
}

/// The Python fake stays until the Python engine goes; `remix` runs it through `python3` as it runs the real one.
#[test]
fn remix_engine_naming_a_python_engine_runs_it_through_python() {
	let has_tomllib = Command::new("python3")
		.args(["-c", "import tomllib"])
		.output()
		.is_ok_and(|output| output.status.success());
	if !has_tomllib {
		println!("SKIPPED: python3 3.11 or later is not on this host");
		return;
	}
	let world = World::new();
	let mut command = world.remix();
	command.env("REMIX_ENGINE", common::manifest().join("tests/fake-engine"));
	let found = engine_of(&mut command);
	assert_eq!(found["found"], true, "{found}");
	assert_eq!(found["kind"], "python");
	assert_eq!(
		found["argv"],
		serde_json::json!(["python3", "-P", "-m", "remix_engine"])
	);
}

#[test]
fn the_cancel_tests_are_unix_tests() {
	if cfg!(unix) {
		return;
	}
	println!(
		"SKIPPED on this host: the two cancel tests of build.rs and the one of verify.rs send remix SIGTERM, which Windows does not \
		 have; the engine's whole tree is ended there with `taskkill /T /F` (the protocol test of build.rs hangs the engine and \
		 needs it ended)."
	);
}
