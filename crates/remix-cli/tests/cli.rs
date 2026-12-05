// The remix binary's contract: version, help, exit codes and the "not built yet" answers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Runs the built `remix` binary as a person or a script would.

use std::process::{Command, Output};

/// Every command the plan names (PLAN §2.2), with the package that builds it.
const COMMANDS: [(&str, &str); 16] = [
	("doctor", "WP-RMX-5"),
	("patterns", "WP-RMX-5"),
	("init", "WP-RMX-5"),
	("set", "WP-RMX-5"),
	("unset", "WP-RMX-5"),
	("add", "WP-RMX-5"),
	("remove", "WP-RMX-5"),
	("explain", "WP-RMX-5"),
	("diff", "WP-RMX-5"),
	("preview", "WP-RMX-8"),
	("licences", "WP-RMX-17"),
	("check", "WP-RMX-7"),
	("lock", "WP-RMX-5"),
	("build", "WP-RMX-7"),
	("verify", "WP-RMX-7"),
	("journal", "WP-RMX-5"),
];

fn remix(args: &[&str]) -> Output {
	Command::new(env!("CARGO_BIN_EXE_remix"))
		.args(args)
		.output()
		.expect("the remix binary runs")
}

fn stdout(output: &Output) -> String {
	String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
	String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn version_prints_the_name_and_version() {
	let output = remix(&["--version"]);
	assert!(output.status.success());
	assert_eq!(
		stdout(&output),
		format!("remix {}\n", env!("CARGO_PKG_VERSION"))
	);
}

#[test]
fn help_lists_every_command_and_says_it_is_unofficial() {
	let output = remix(&["--help"]);
	assert!(output.status.success());
	let text = stdout(&output);
	for (name, _) in COMMANDS {
		assert!(
			text.contains(&format!("\n  {name} ")),
			"{name} missing from --help"
		);
	}
	assert!(text.contains("not made, endorsed or supported by the ReactOS Project"));
}

#[test]
fn every_command_is_not_built_yet_and_names_its_package() {
	for (name, package) in COMMANDS {
		let output = remix(&[name]);
		assert_eq!(output.status.code(), Some(1), "{name}");
		let message = stderr(&output);
		assert!(message.contains("not built yet"), "{name}: {message}");
		assert!(message.contains(package), "{name}: {message}");
	}
}

#[test]
fn json_errors_follow_the_event_protocol() {
	let output = remix(&["--json", "build"]);
	assert_eq!(output.status.code(), Some(1));
	assert_eq!(
		stdout(&output).trim(),
		r#"{"v":1,"kind":"error","code":"not-built","command":"build","package":"WP-RMX-7","message":"remix build is not built yet"}"#
	);
}

#[test]
fn a_command_s_help_names_its_package() {
	let output = remix(&["help", "licences"]);
	assert!(output.status.success());
	assert!(stdout(&output).contains("WP-RMX-17"));
}

#[test]
fn an_unknown_command_is_a_usage_error() {
	let output = remix(&["kit"]);
	assert_eq!(output.status.code(), Some(2));
	assert!(stderr(&output).contains("there is no command called \"kit\""));
}

#[test]
fn no_command_is_a_usage_error() {
	assert_eq!(remix(&[]).status.code(), Some(2));
}
