// check: everything that can fail before a build, then the licence warnings.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix check [--test-boot]`: the preflight as a result (README "The `--json` output").
//! Exit 0 ready, 1 a problem in the folder, 3 a problem with the computer. Nothing is downloaded
//! or written.

use serde_json::{Value, json};

use crate::build::preflight::{self, Options, State};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::{Reply, Warning};

/// Runs `check`.
pub fn run(ctx: &Ctx, test_boot: bool) -> Result<Reply, CliError> {
	let folder = ctx.open_folder(true)?;
	let report = preflight::run(
		ctx,
		&folder,
		&Options {
			test_boot,
			full: true,
		},
	);
	let items: Vec<Value> = report
		.items
		.iter()
		.map(|item| {
			json!({
				"id": item.id,
				"state": item.state.word(),
				"code": item.code(),
				"text": item.text,
			})
		})
		.collect();
	let warnings: Vec<Value> = report
		.warnings
		.iter()
		.map(|w| json!({"code": w.code, "subject": w.subject, "text": w.text}))
		.collect();
	let downloads: Vec<Value> = report
		.downloads
		.iter()
		.map(|d| json!({"id": d.id, "what": d.what, "url": d.url, "host": d.host, "size": d.size}))
		.collect();
	let long = test_boot || report.target == "v86";
	let data = json!({
		"ready": report.ready(),
		"items": items,
		"warnings": warnings,
		"downloads": downloads,
		"estimate": {"build_minutes": 3, "boot_minutes": if long { 12 } else { 0 }},
	});
	let mut human = String::new();
	for item in &report.items {
		let mark = match item.state {
			State::Ready => "ok     ",
			State::Failed => "PROBLEM",
			State::Skipped => "skipped",
		};
		human.push_str(&format!("{mark} {}\n", item.text));
		if let Some(error) = &item.error
			&& let Some(entry) = remix_events::catalogue::lookup(&error.code)
		{
			human.push_str(&format!(
				"        {}\n",
				remix_events::catalogue::render(&entry.what_to_do, &error.args)
			));
		}
	}
	for download in &report.downloads {
		human.push_str(&format!(
			"download {} ({} bytes) from {}\n",
			download.what,
			download.size.unwrap_or(0),
			download.host.as_deref().unwrap_or("?")
		));
	}
	human.push_str(if report.ready() {
		"Ready to build.\n"
	} else {
		"Not ready to build; fix the problems above.\n"
	});
	let mut reply = Reply::new(data, human);
	reply.warnings = report
		.warnings
		.iter()
		.map(|w| Warning {
			code: w.code.to_string(),
			text: w.text.clone(),
			subject: Some(w.subject.clone()),
		})
		.collect();
	reply.exit = report.exit();
	Ok(reply)
}
