// init: make a remix folder from a pattern.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix init DIR --pattern NAME --base-iso FILE [--kit KIT] [--title T]`. When the engine is
//! found the disc is probed first and anything but an `afterglow-fork` disc is refused; without
//! an engine the kind is checked at build.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::Path;

use remix_model::hash_file;
use remix_model::kit::KitFiles;
use remix_model::safe::{self, resolve};
use remix_model::{BaseSpec, InitOptions, ModelError, RemixFolder, Schema, layout};
use serde_json::{Value, json};

use super::{absolute, load_patterns};
use crate::context::Ctx;
use crate::engine::{self, Engine};
use crate::error::CliError;
use crate::output::Reply;

/// Runs `init`.
pub fn run(
	ctx: &Ctx,
	dir: &Path,
	pattern: &str,
	base_iso: &Path,
	kit: Option<&Path>,
	title: Option<String>,
) -> Result<Reply, CliError> {
	let patterns = load_patterns()?;
	let found = patterns
		.iter()
		.find(|candidate| candidate.id == pattern)
		.ok_or_else(|| ModelError::PatternUnknown {
			id: pattern.to_string(),
		})?;
	let iso = absolute(base_iso);
	if !iso.is_file() {
		return Err(CliError::new(
			"base.missing",
			format!("the base disc {} is not here", iso.display()),
		));
	}
	let target = resolve(dir);
	// Refuse before the disc is read: a refusal should not cost a hash of 400 MB.
	if target.join(layout::RECIPE).exists() {
		return Err(ModelError::NotEmpty { path: target }.into());
	}
	if target.is_dir() {
		let owned = target.join(layout::OWNED).is_file();
		let empty = std::fs::read_dir(&target)
			.map(|mut entries| entries.next().is_none())
			.unwrap_or(false);
		if !owned && !empty {
			return Err(ModelError::NotEmpty { path: target }.into());
		}
	}
	let mut safety = ctx.safety(vec![iso.clone()]);
	if let Some(kit) = kit {
		safety.base_isos.push(absolute(kit));
	}
	safe::check_target(&target, &safety).map_err(|refusal| ModelError::Unsafe {
		path: refusal.path,
		reason: refusal.reason,
	})?;

	let mut features: Option<BTreeSet<String>> = None;
	if engine::locate(&ctx.exe).is_ok() {
		let engine = Engine::connect(ctx)?;
		let probe = engine.run_json(
			ctx,
			"probe",
			&[
				OsString::from("probe"),
				iso.clone().into_os_string(),
				OsString::from("--json"),
			],
		)?;
		let kind = probe
			.get("kind")
			.and_then(Value::as_str)
			.unwrap_or("unknown");
		if kind != "afterglow-fork" {
			return Err(CliError::new(
				"base.kind",
				format!(
					"{} is not an Afterglow Remaster disc (it looks like {kind})",
					iso.display()
				),
			)
			.arg("file", iso.display().to_string()));
		}
		features = probe.get("features").and_then(Value::as_array).map(|list| {
			list.iter()
				.filter_map(|v| v.as_str().map(str::to_string))
				.collect()
		});
	}
	let mut kit_spec = None;
	if let Some(kit) = kit {
		let kit = absolute(kit);
		let files = KitFiles::open(&kit)?;
		features = Some(files.features());
		kit_spec = Some((kit.clone(), hash_file(&kit)?.0));
	}
	if let Some(need) = found.unmet_need(features.as_ref()) {
		return Err(ModelError::PatternNeeds {
			pattern: found.id.clone(),
			needs: need.to_string(),
		}
		.into());
	}

	let (iso_sha256, _) = hash_file(&iso)?;
	let base = BaseSpec {
		kind: "afterglow-fork".to_string(),
		iso_path: iso.clone(),
		iso_sha256: iso_sha256.clone(),
		kit_path: kit_spec.as_ref().map(|(path, _)| path.clone()),
		kit_sha256: kit_spec.as_ref().map(|(_, sum)| sum.clone()),
	};
	let title = title.unwrap_or_else(|| {
		target
			.file_name()
			.map(|name| name.to_string_lossy().to_string())
			.unwrap_or_else(|| "My remix".to_string())
	});
	let mut argv = vec![
		"init".to_string(),
		".".to_string(),
		"--pattern".to_string(),
		found.id.clone(),
		"--base-iso".to_string(),
		iso.to_string_lossy().to_string(),
	];
	if let Some((kit, _)) = &kit_spec {
		argv.push("--kit".to_string());
		argv.push(kit.to_string_lossy().to_string());
	}
	argv.push("--title".to_string());
	argv.push(title.clone());

	let schema = Schema::embedded();
	let folder = RemixFolder::init_with(
		&target,
		found,
		base,
		&schema,
		&safety,
		InitOptions {
			title,
			argv: Some(argv),
		},
	)?;
	let mut base_json = json!({
		"kind": "afterglow-fork",
		"iso_path": iso.to_string_lossy(),
		"iso_sha256": iso_sha256,
	});
	if let Some((kit, sum)) = &kit_spec {
		base_json["kit_path"] = json!(kit.to_string_lossy());
		base_json["kit_sha256"] = json!(sum);
	}
	let human = format!(
		"Made a remix folder at {} from the {} pattern.\nNext: remix --dir {} set appearance.scheme ember\n",
		folder.root().display(),
		found.id,
		folder.root().display()
	);
	Ok(Reply::new(
		json!({
			"folder": folder.root().to_string_lossy(),
			"pattern": found.id,
			"base": base_json,
			"schema_sha256": schema.sha256(),
		}),
		human,
	))
}
