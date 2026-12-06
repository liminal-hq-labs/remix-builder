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
fn every_command_in_the_list_has_a_working_help() {
	for name in COMMANDS {
		let output = remix(&["help", name]);
		assert!(output.status.success(), "{name}");
		assert!(!stdout(&output).contains("Not built yet"), "{name}");
	}
}

#[test]
fn preview_takes_out_and_nothing_else() {
	let output = remix(&["help", "preview"]);
	assert!(stdout(&output).contains("--out <DIR>"));
	assert_eq!(remix(&["preview", "--scale", "2"]).status.code(), Some(2));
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
