// licences fetch: download sources into the cache, after showing every URL and size.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `remix licences fetch [ID...|--all] [--yes]`. A streaming command: with `--json` it prints
//! `stage` and `progress` events and ends with exactly one `done`, `error` first when it failed;
//! without, it prints its own text and exits itself, because it has no single result to print.
//!
//! Consent comes before any socket: `--offline` refuses at once, a terminal is asked after the
//! list of URLs and sizes, `--yes` skips the question, and with `--json` and no `--yes` the
//! answer is `download.refused`, because a script must consent explicitly.

use std::io::{BufRead, IsTerminal, Write};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use remix_events::{Envelope, Event, Outcome, Unit, to_line};
use remix_model::ModelError;
use remix_sources::{Cache, CacheState, FetchError, HttpTransport, SourceEntry, fetch, plan};
use signal_hook::consts::{SIGINT, SIGTERM};

use super::load::{self, human_bytes};
use crate::context::Ctx;
use crate::error::CliError;
use crate::output::Reply;

enum Ended {
	Built,
	Cancelled,
}

struct Stream {
	json: bool,
}

impl Stream {
	fn emit(&self, event: Event) {
		if self.json {
			println!("{}", to_line(&Envelope::new(event)));
		}
	}
}

/// Runs the fetch and exits the process with its code; it never returns.
pub fn run(ctx: &Ctx, ids: Vec<String>, all: bool, yes: bool) -> Result<Reply, CliError> {
	let stream = Stream { json: ctx.json };
	let code = match go(ctx, &stream, ids, all, yes) {
		Ok(Ended::Built) => {
			stream.emit(done(Outcome::Built));
			0
		}
		Ok(Ended::Cancelled) => {
			stream.emit(done(Outcome::Cancelled));
			130
		}
		Err(error) => {
			if ctx.json {
				println!(
					"{}",
					to_line(&Envelope::new(Event::Error(error.to_event())))
				);
				println!("{}", to_line(&Envelope::new(done(Outcome::Failed))));
			} else {
				eprintln!("{}", error.render());
			}
			error.exit_code()
		}
	};
	let _ = std::io::stdout().flush();
	std::process::exit(i32::from(code));
}

fn done(outcome: Outcome) -> Event {
	Event::Done {
		outcome,
		receipt: None,
	}
}

fn fetch_error(error: FetchError) -> CliError {
	let code = error.code().unwrap_or("download.failed");
	let mut mapped = CliError::new(code, error.to_string());
	match &error {
		FetchError::Mismatch { name } => mapped = mapped.arg("name", name.clone()),
		FetchError::Failed { name, detail } => {
			mapped = mapped
				.arg("name", name.clone())
				.arg("detail", detail.clone());
		}
		_ => {}
	}
	mapped.subject = match error {
		FetchError::Mismatch { name } | FetchError::Failed { name, .. } => Some(name),
		_ => None,
	};
	mapped
}

fn refused(detail: &str) -> CliError {
	CliError::new("download.refused", "downloads are off").detail(detail)
}

fn go(
	ctx: &Ctx,
	stream: &Stream,
	ids: Vec<String>,
	all: bool,
	yes: bool,
) -> Result<Ended, CliError> {
	let folder = ctx.open_folder(true)?;
	let recipe = load::read(&folder)?;
	let kit = load::require_kit(ctx, &folder)?;
	let catalogue = load::catalogue(&kit, &recipe)?;
	let cache = Cache::new(&ctx.work);

	// What to fetch.
	let explicit = !ids.is_empty();
	let chosen: Vec<&SourceEntry> = if explicit {
		let mut list = Vec::new();
		for id in &ids {
			let entry = catalogue
				.find(id)
				.ok_or_else(|| CliError::from(ModelError::ItemMissing { name: id.clone() }))?;
			list.push(entry);
		}
		list
	} else if all {
		catalogue.sources.iter().collect()
	} else {
		catalogue
			.sources
			.iter()
			.filter(|entry| recipe.include.contains(&entry.id))
			.collect()
	};
	let mut wanted: Vec<&SourceEntry> = Vec::new();
	for entry in chosen {
		if entry.is_remix_folder() {
			if explicit {
				return Err(fetch_error(FetchError::Failed {
					name: entry.id.clone(),
					detail: "the remix folder is made at build time and is never downloaded".into(),
				}));
			}
			continue;
		}
		if !entry.is_fetchable() {
			if explicit {
				return Err(fetch_error(FetchError::Failed {
					name: entry.id.clone(),
					detail: "it has no pinned download yet".into(),
				}));
			}
			if ctx.json {
				println!(
					"{}",
					to_line(&Envelope::new(Event::Warning {
						code: "sources.unavailable".to_string(),
						text: format!("{} has no pinned download yet and was skipped", entry.id),
						subject: Some(entry.id.clone()),
					}))
				);
			} else {
				eprintln!("remix: {} has no pinned download yet; skipped", entry.id);
			}
			continue;
		}
		wanted.push(entry);
	}
	let todo: Vec<&SourceEntry> = wanted
		.into_iter()
		.filter(|entry| cache.state(entry) != CacheState::Fetched)
		.collect();
	if todo.is_empty() {
		if !ctx.json {
			println!("Nothing to fetch: every source asked for is already in the cache.");
		}
		return Ok(Ended::Built);
	}

	// Consent, before any socket.
	if ctx.offline {
		return Err(refused("--offline is set, so nothing was downloaded"));
	}
	let free = load::free_bytes(&ctx.work);
	let sizes = plan(&todo, &cache, free);
	if !yes {
		if ctx.json {
			return Err(refused(
				"a script must consent explicitly: pass --yes with --json",
			));
		}
		if !std::io::stdin().is_terminal() {
			return Err(refused(
				"this is not a terminal to ask on: pass --yes to consent",
			));
		}
		let listing = listing(&todo, &sizes);
		let mut input = std::io::stdin().lock();
		let mut out = std::io::stderr();
		if !confirm(&mut input, &mut out, &listing) {
			return Err(refused("you answered no"));
		}
	}
	if sizes.free_after < 0 {
		return Err(CliError::new(
			"disk.space",
			"there is not enough disk space for the downloads",
		)
		.arg("needed", human_bytes(sizes.to_fetch))
		.arg("mount", ctx.work.display().to_string())
		.arg("free", human_bytes(free)));
	}

	// The downloads.
	let cancel = Arc::new(AtomicBool::new(false));
	for signal in [SIGINT, SIGTERM] {
		let _ = signal_hook::flag::register(signal, Arc::clone(&cancel));
	}
	let transport = HttpTransport::new();
	let total = todo.len() as u32;
	for (index, entry) in todo.iter().enumerate() {
		let title = format!(
			"Download {}",
			if entry.name.is_empty() {
				&entry.id
			} else {
				&entry.name
			}
		);
		stream.emit(Event::Stage {
			id: "fetch".to_string(),
			n: index as u32 + 1,
			of: total,
			title: title.clone(),
		});
		let human_tty = !ctx.json && std::io::stderr().is_terminal();
		if !ctx.json {
			eprintln!("{title} ({} of {total})", index + 1);
		}
		let mut last = Instant::now() - Duration::from_secs(1);
		let mut sent: Option<u64> = None;
		let mut progress = |done: u64, size: u64| {
			let finished = size > 0 && done >= size;
			if sent == Some(done) || (!finished && last.elapsed() < Duration::from_millis(250)) {
				return;
			}
			sent = Some(done);
			last = Instant::now();
			if ctx.json {
				stream.emit(Event::Progress {
					id: "fetch".to_string(),
					done,
					total: size,
					unit: Unit::Bytes,
				});
			} else if human_tty {
				eprint!("\r  {} of {}   ", human_bytes(done), human_bytes(size));
			}
		};
		let result = fetch(entry, &cache, &transport, &mut progress, &cancel);
		if human_tty {
			eprintln!();
		}
		match result {
			Ok(_) => {}
			Err(FetchError::Cancelled) => return Ok(Ended::Cancelled),
			Err(error) => return Err(fetch_error(error)),
		}
	}
	Ok(Ended::Built)
}

/// The text shown before the question: every URL and size, and the total.
fn listing(todo: &[&SourceEntry], sizes: &remix_sources::SizePlan) -> String {
	let mut text = String::from("These sources will be downloaded:\n");
	for entry in todo {
		text.push_str(&format!(
			"  {:<22} {:>11}  {}\n",
			entry.id,
			entry
				.size
				.map(human_bytes)
				.unwrap_or_else(|| "unknown size".to_string()),
			entry.url.as_deref().unwrap_or("")
		));
	}
	text.push_str(&format!(
		"Total {}; {} will be free afterwards.\n",
		human_bytes(sizes.to_fetch),
		if sizes.free_after < 0 {
			"not enough space".to_string()
		} else {
			human_bytes(sizes.free_after as u64)
		}
	));
	text
}

/// Shows the list and asks; only "y" or "yes" is a yes.
fn confirm(input: &mut impl BufRead, out: &mut impl Write, listing: &str) -> bool {
	let _ = write!(out, "{listing}Download them now? [y/N] ");
	let _ = out.flush();
	let mut answer = String::new();
	if input.read_line(&mut answer).is_err() {
		return false;
	}
	matches!(answer.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_yes_is_yes() {
		for (answer, want) in [
			("y\n", true),
			("YES\n", true),
			("n\n", false),
			("\n", false),
			("", false),
		] {
			let mut out = Vec::new();
			assert_eq!(
				confirm(&mut answer.as_bytes(), &mut out, "list\n"),
				want,
				"{answer:?}"
			);
			let shown = String::from_utf8(out).unwrap();
			assert!(shown.starts_with("list\n") && shown.contains("[y/N]"));
		}
	}
}
