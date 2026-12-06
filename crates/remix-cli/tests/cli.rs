// The remix binary's contract: version, help, exit codes and the "not built yet" answers.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Runs the built `remix` binary as a person or a script would.

use std::process::{Command, Output};

/// Every command the plan names (PLAN §2.2).
const COMMANDS: [&str; 16] = [
	"doctor", "patterns", "init", "set", "unset", "add", "remove", "explain", "diff", "preview",
	"licences", "check", "lock", "build", "verify", "journal",
];

/// The commands no package has built yet, with the package that builds each.
const NOT_BUILT: [(&str, &str); 5] = [
	("preview", "WP-RMX-8"),
	("licences", "WP-RMX-17"),
	("check", "WP-RMX-7"),
	("build", "WP-RMX-7"),
	("verify", "WP-RMX-7"),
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
	for name in COMMANDS {
		assert!(
			text.contains(&format!("\n  {name} ")),
			"{name} missing from --help"
		);
	}
	assert!(text.contains("not made, endorsed or supported by the ReactOS Project"));
}

#[test]
fn the_commands_no_package_has_built_are_not_built_yet_and_name_their_package() {
	for (name, package) in NOT_BUILT {
		let output = remix(&[name]);
		assert_eq!(output.status.code(), Some(1), "{name}");
		let message = stderr(&output);
		assert!(message.contains("not built yet"), "{name}: {message}");
		assert!(message.contains(package), "{name}: {message}");
	}
}

#[test]
fn not_built_commands_take_any_arguments() {
	let output = remix(&["--json", "build", "--test-boot", "--events"]);
	assert_eq!(output.status.code(), Some(1));
	assert!(stdout(&output).contains("\"code\":\"not-built\""));
	let output = remix(&["licences", "list", "--files"]);
	assert!(stderr(&output).contains("WP-RMX-17"));
}

#[test]
fn global_flags_come_before_or_after_the_command() {
	for args in [
		["--json", "--dir", "x", "verify"],
		["verify", "--json", "--dir", "x"],
		["--dir", "x", "verify", "--json"],
	] {
		let output = remix(&args);
		assert!(
			stdout(&output).starts_with("{\"v\":1,\"kind\":\"error\""),
			"{args:?}"
		);
	}
}

#[test]
fn the_version_is_zero_point_one() {
	assert_eq!(stdout(&remix(&["--version"])), "remix 0.1.0\n");
}

#[test]
fn json_errors_follow_the_event_protocol() {
	let output = remix(&["--json", "build"]);
	assert_eq!(output.status.code(), Some(1));
	let line: serde_json::Value = serde_json::from_str(stdout(&output).trim()).unwrap();
	assert_eq!(
		line,
		serde_json::json!({"v":1,"kind":"error","code":"not-built","command":"build","package":"WP-RMX-7","message":"remix build is not built yet"})
	);
	assert!(stdout(&output).starts_with(r#"{"v":1,"kind":"error","code":"not-built""#));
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
	assert!(stderr(&output).contains("kit"));
}

#[test]
fn no_command_is_a_usage_error() {
	assert_eq!(remix(&[]).status.code(), Some(2));
}

#[test]
fn a_usage_error_is_a_json_error_object_with_the_json_flag() {
	let output = remix(&["--json", "kit"]);
	assert_eq!(output.status.code(), Some(2));
	let text = stdout(&output);
	assert!(
		text.starts_with("{\"v\":1,\"kind\":\"error\",\"code\":\"usage\""),
		"{text}"
	);
	assert_eq!(text.lines().count(), 1);
}

#[test]
fn bad_arguments_to_a_built_command_are_usage_errors() {
	assert_eq!(remix(&["init"]).status.code(), Some(2));
	assert_eq!(remix(&["set", "only-a-key"]).status.code(), Some(2));
	assert_eq!(remix(&["remove", "gadget", "x"]).status.code(), Some(2));
}
