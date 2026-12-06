// patterns: the configuration patterns a remix can start from.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix patterns`.

use serde_json::json;

use super::load_patterns;
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

/// Lists the patterns with whether this base can use each.
pub fn run(_ctx: &Ctx) -> Result<Reply, CliError> {
	let patterns = load_patterns()?;
	let mut rows = Vec::new();
	let mut human = String::new();
	let width = patterns.iter().map(|p| p.id.len()).max().unwrap_or(0);
	for pattern in &patterns {
		let unmet = pattern.unmet_need(None);
		let reason = unmet.map(|need| format!("needs {need}, which this base cannot apply yet"));
		rows.push(json!({
			"id": pattern.id,
			"title": pattern.title,
			"summary": pattern.summary,
			"needs": pattern.needs,
			"available": unmet.is_none(),
			"reason": reason,
		}));
		human.push_str(&format!("{:width$}  {}", pattern.id, pattern.summary));
		if let Some(reason) = &reason {
			human.push_str(&format!(" (not available: {reason})"));
		}
		human.push('\n');
	}
	if patterns.is_empty() {
		human.push_str("No patterns are installed yet.\n");
	}
	Ok(Reply::new(json!({"patterns": rows}), human))
}
