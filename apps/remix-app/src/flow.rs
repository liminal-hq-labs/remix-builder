// What happens around a build: the check, the run and its events, Cancel, the fetch and the result.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The messages of S7 to S9 and D2 and D4 to D6, as methods of [`RemixBuilder`]. The app starts `remix` and nothing else
//! of its own accord (`child.rs`): `check` and the streaming `build` and `licences fetch --yes`. Events come back as
//! batches through the proxy and only [`BuildRun::apply`] changes the run, so the screens are a pure function of what
//! the engine said.

use std::path::PathBuf;
use std::time::Duration;

use lintel_core::task::{Command, Task};
use lintel_i18n::UiText;
use remix_events::{ErrorEvent, Event, Level, Outcome, Source};

use crate::app::{Msg, Notice, RemixBuilder, Screen, Words};
use crate::child::{self, Piece};
use crate::dialogs::{self, consent, error};
use crate::i18n::{msg, t};
use crate::licdata::{self, SourceState};
use crate::preview;
use crate::report::{CheckReport, Receipt, size_text};
use crate::run::{BuildRun, LogFilter, RunKind};

impl RemixBuilder {
	/// What happens when a screen opens: S7 reads its data, S8 asks `remix check`, S9 reads the receipt.
	pub(crate) fn entered(&mut self, screen: Screen) -> Task<Msg> {
		match screen {
			Screen::Licences => {
				self.reload_lic();
				Task::none()
			}
			Screen::Build => {
				self.reload_receipt();
				let idle = self.run.as_ref().is_none_or(|run| !run.running());
				if self.check.is_none() && !self.checking && idle && self.run.is_none() {
					self.start_check()
				} else {
					Task::none()
				}
			}
			Screen::Result => {
				self.reload_receipt();
				Task::none()
			}
			_ => Task::none(),
		}
	}

	/// Reads the data of the screen showing, when it was chosen before a remix was open (`--screen`).
	pub(crate) fn refresh_screen(&mut self) {
		match self.screen {
			Screen::Licences if self.lic.is_none() => self.reload_lic(),
			Screen::Result if self.receipt.is_none() => self.reload_receipt(),
			_ => {}
		}
	}

	/// Forgets everything about the last remix's builds: a different remix opened.
	pub(crate) fn reset_build(&mut self) {
		self.lic = None;
		self.fetch = None;
		self.check = None;
		self.checking = false;
		self.run = None;
		self.shot = None;
		self.receipt = None;
		self.shots.clear();
		self.show_changes = false;
		self.result_stale = false;
	}

	pub(crate) fn reload_lic(&mut self) {
		let work = self.work_folder();
		self.lic = self
			.session
			.as_ref()
			.map(|session| licdata::load(session, &work));
	}

	pub(crate) fn reload_receipt(&mut self) {
		let Some(session) = self.session.as_ref() else {
			return;
		};
		let root = session.root().to_path_buf();
		self.receipt = Receipt::read(&root);
		let edited = self.run.as_ref().is_some_and(|run| run.stale);
		self.result_stale =
			self.receipt.is_some() && (edited || crate::report::changed_since(&root));
		self.shots = self
			.receipt
			.as_ref()
			.map(|receipt| {
				receipt
					.screenshots()
					.iter()
					.filter_map(|path| preview::picture_of(path))
					.take(4)
					.collect()
			})
			.unwrap_or_default();
	}

	fn args(&self) -> Option<Vec<String>> {
		let session = self.session.as_ref()?;
		Some(child::base_args(
			session.root(),
			&self.work_folder(),
			self.settings.offline,
		))
	}

	fn start_check(&mut self) -> Task<Msg> {
		let Some(mut args) = self.args() else {
			return Task::none();
		};
		args.push("check".to_string());
		if cfg!(target_os = "linux") {
			args.push("--test-boot".to_string());
		}
		let dir_args = self.args().unwrap_or_default();
		self.checking = true;
		self.preparing = false;
		self.check_error = None;
		self.check_gen += 1;
		let generation = self.check_gen;
		Task::spawn(move |proxy| {
			let mut result = ask_check(&args);
			// A remix that has changed since it was last prepared is prepared again here, so nobody has to know the
			// step exists. The check then looks once more; if it still fails, its words are shown.
			if result.as_ref().is_ok_and(CheckReport::needs_preparing) {
				proxy.send(Msg::Preparing(generation));
				result = prepare(&dir_args).and_then(|()| ask_check(&args));
			}
			proxy.send(Msg::Checked(generation, result));
		})
	}

	fn start_run(&mut self, kind: RunKind, mut args: Vec<String>) -> Task<Msg> {
		self.next_run += 1;
		let id = self.next_run;
		let mut run = BuildRun::new(id, kind);
		run.stale = false;
		match kind {
			RunKind::Fetch => self.fetch = Some(run),
			RunKind::Build { .. } => {
				self.run = Some(run);
				self.shot = None;
				self.error_shown = false;
			}
		}
		args.shrink_to_fit();
		Task::spawn(move |proxy| {
			let post = proxy.clone();
			let started = std::time::Instant::now();
			let spawned = child::spawn_stream(&args, move |piece| match piece {
				Piece::Events(events, at) => {
					post.send(Msg::RunBatch(id, events, at));
				}
				Piece::Ended(code, at) => {
					post.send(Msg::RunEnded(id, code, at));
				}
			});
			match spawned {
				Ok(handle) => {
					proxy.send(Msg::RunStarted(id, handle.clone()));
					while !handle.ended() {
						std::thread::sleep(Duration::from_millis(500));
						proxy.send(Msg::RunTick(id, started.elapsed()));
					}
				}
				Err(reason) => {
					proxy.send(Msg::RunBatch(
						id,
						vec![Event::Error(ErrorEvent {
							code: "engine.missing".to_string(),
							message: reason,
							detail: None,
							subject: None,
							args: Default::default(),
							extra: Default::default(),
						})],
						Duration::ZERO,
					));
					proxy.send(Msg::RunEnded(id, Some(1), Duration::ZERO));
				}
			}
		})
	}

	fn run_mut(&mut self, id: u64) -> Option<&mut BuildRun> {
		[self.run.as_mut(), self.fetch.as_mut()]
			.into_iter()
			.flatten()
			.find(|run| run.id == id)
	}

	fn say(&mut self, key: crate::i18n::Key, error: bool) {
		self.notice = Some(Notice {
			text: Words::Text(t(key)),
			error,
		});
	}

	fn download_items(&self) -> Vec<consent::Item> {
		self.check
			.as_ref()
			.map(|check| {
				check
					.downloads
					.iter()
					.map(|download| consent::Item {
						what: download.what.clone(),
						size: download
							.size
							.map(size_text)
							.unwrap_or_else(|| crate::i18n::s(msg::SOURCES_SIZE_UNKNOWN)),
						host: download.host.clone(),
					})
					.collect()
			})
			.unwrap_or_default()
	}

	fn begin_build(&mut self, test_boot: bool) -> Task<Msg> {
		let Some(mut args) = self.args() else {
			return Task::none();
		};
		args.push("build".to_string());
		if test_boot {
			args.push("--test-boot".to_string());
		}
		self.flush_drafts();
		self.start_run(RunKind::Build { test_boot }, args)
	}

	/// Handles the messages of S7 to S9 and their dialogs.
	pub(crate) fn flow(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::LicTab(tab) => self.lic_tab = tab,
			Msg::LicRefresh => {
				self.reload_lic();
				self.say(msg::LICENCES_CHECKED, false);
			}
			Msg::OpenPackage => {
				if let Some(session) = self.session.as_ref() {
					child::open_path(&session.root().join("out").join("licences"));
				}
			}
			Msg::PackageSource(id, on) => {
				let order: Vec<String> = self
					.lic
					.as_ref()
					.map(|lic| lic.sources.iter().map(|source| source.id.clone()).collect())
					.unwrap_or_default();
				let task = self.edit(move |session| session.package_source(&order, &id, on));
				self.reload_lic();
				return task;
			}
			Msg::IncludeAll => {
				let order: Vec<String> = self
					.lic
					.as_ref()
					.map(|lic| lic.sources.iter().map(|source| source.id.clone()).collect())
					.unwrap_or_default();
				let wanted: Vec<String> = self
					.lic
					.as_ref()
					.map(|lic| {
						lic.sources
							.iter()
							.filter(|s| !s.included && s.state != SourceState::Unavailable)
							.map(|s| s.id.clone())
							.collect()
					})
					.unwrap_or_default();
				let task = self.edit(move |session| {
					for id in &wanted {
						session.package_source(&order, id, true)?;
					}
					Ok(())
				});
				self.reload_lic();
				return task;
			}
			Msg::AskFetch => {
				let (items, total) = self.fetch_list();
				if items.is_empty() {
					return Task::none();
				}
				if self.settings.offline {
					self.say(msg::SOURCES_OFFLINE, true);
					return Task::none();
				}
				return dialogs::open_fetch(self, items, total);
			}
			Msg::FetchAnswered(yes) => {
				if !yes || self.fetch.as_ref().is_some_and(BuildRun::running) {
					return Task::none();
				}
				let ids = self.fetch_ids();
				if ids.is_empty() {
					return Task::none();
				}
				let Some(mut args) = self.args() else {
					return Task::none();
				};
				args.extend(["licences", "fetch", "--yes"].map(String::from));
				args.extend(ids);
				return self.start_run(RunKind::Fetch, args);
			}
			Msg::CancelFetch => {
				if let Some(run) = self.fetch.as_mut()
					&& run.running()
					&& let Some(handle) = run.handle.clone()
				{
					run.stopping = true;
					handle.terminate();
					let id = run.id;
					return grace(id);
				}
			}
			Msg::Declare(key) => {
				self.declaring = Some(key);
				return self.open_add_files();
			}
			Msg::Check => {
				if self.run.as_ref().is_some_and(BuildRun::running) {
					return Task::none();
				}
				self.run = None;
				return self.start_check();
			}
			Msg::Preparing(generation) => {
				if generation == self.check_gen {
					self.preparing = true;
				}
			}
			Msg::Checked(generation, result) => {
				if generation == self.check_gen {
					self.checking = false;
					self.preparing = false;
					match result {
						Ok(report) => self.check = Some(report),
						Err(reason) => {
							self.check = None;
							self.notice = Some(Notice {
								text: Words::Text(match reason.strip_prefix(PREPARE_FAILED) {
									Some(why) => {
										t(msg::BUILD_PREPARE_FAILED).arg("why", why.trim())
									}
									None => t(msg::BUILD_CHECK_FAILED),
								}),
								error: true,
							});
							self.check_error = Some(reason);
						}
					}
				}
			}
			Msg::StartBuild(test_boot) => {
				if self.session.is_some() {
					self.screen = Screen::Build;
				}
				if self.run.as_ref().is_some_and(BuildRun::running) || self.session.is_none() {
					return Task::none();
				}
				self.flush_drafts();
				// The shortcut and the menu follow the same rule as the buttons: a build waits for a check that passed.
				let Some(check) = self.check.as_ref().filter(|_| !self.checking) else {
					self.say(msg::BUILD_CHECK_FIRST, false);
					if self.checking {
						return Task::none();
					}
					// An ended run is on screen: the check replaces it, as Build again does.
					self.run = None;
					return self.start_check();
				};
				if check.blocked() {
					self.say(msg::BUILD_BLOCKED_NOTICE, true);
					return Task::none();
				}
				if test_boot && check.no_kvm() {
					self.say(msg::BUILD_BOOT_UNAVAILABLE, true);
					return Task::none();
				}
				let items = self.download_items();
				if !items.is_empty() && !self.settings.offline {
					self.pending_boot = Some(test_boot);
					return dialogs::open_consent(self, items);
				}
				return self.begin_build(test_boot);
			}
			Msg::DownloadAnswered(yes) => {
				if let Some(test_boot) = self.pending_boot.take()
					&& yes
				{
					return self.begin_build(test_boot);
				}
			}
			Msg::RunStarted(id, handle) => {
				if let Some(run) = self.run_mut(id) {
					run.handle = Some(handle);
				}
			}
			Msg::RunBatch(id, events, at) => return self.run_batch(id, events, at),
			Msg::RunTick(id, at) => {
				if let Some(run) = self.run_mut(id)
					&& run.running()
					&& at > run.now
				{
					run.now = at;
				}
			}
			Msg::RunEnded(id, code, at) => return self.run_ended(id, code, at),
			Msg::Shot(id, picture) => {
				if self.run.as_ref().is_some_and(|run| run.id == id)
					&& let Some(picture) = picture
				{
					self.shot = Some(picture);
				}
			}
			Msg::AskCancel => {
				if self.run.as_ref().is_some_and(BuildRun::running) {
					return dialogs::open_cancel(self);
				}
			}
			Msg::CancelAnswered(yes) => {
				if yes
					&& let Some(run) = self.run.as_mut()
					&& run.running()
					&& !run.stopping
					&& let Some(handle) = run.handle.clone()
				{
					run.stopping = true;
					handle.terminate();
					self.say(msg::CANCEL_STOPPING, false);
					return grace(run_id(self));
				}
			}
			Msg::CancelGrace(id) => {
				let mut forced = false;
				if let Some(run) = self.run_mut(id)
					&& run.running()
					&& run.stopping && let Some(handle) = run.handle.clone()
				{
					handle.kill_group();
					run.forced = true;
					forced = true;
				}
				if forced {
					self.say(msg::CANCEL_FORCED, true);
				}
			}
			Msg::LogFilter(index) => {
				self.open_dropdown = None;
				if let Some(run) = self.run.as_mut() {
					run.set_filter(match index {
						1 => LogFilter::Warnings,
						2 => LogFilter::Errors,
						_ => LogFilter::All,
					});
				}
			}
			Msg::LogFollow(follow) => {
				if let Some(run) = self.run.as_mut() {
					run.follow = follow;
				}
			}
			Msg::CopyLog => {
				if let Some(run) = self.run.as_ref()
					&& !run.shown.is_empty()
				{
					let text = run.shown.text_of(0..=run.shown.len() - 1);
					return Task::command(Command::SetClipboard(text));
				}
			}
			Msg::OpenLogFile => {
				if let Some(session) = self.session.as_ref() {
					let out = session.root().join("out");
					let log = out.join("build.log");
					child::open_path(if log.is_file() { &log } else { &out });
				}
			}
			Msg::ErrorAnswered(answer) => {
				if answer == error::Answer::Preferences {
					return dialogs::open_preferences(self);
				}
			}
			Msg::ShowChanges(show) => self.show_changes = show,
			Msg::CopyText(text) => return Task::command(Command::SetClipboard(text)),
			Msg::OpenOut => {
				if let Some(session) = self.session.as_ref() {
					child::open_path(&session.root().join("out"));
				}
			}
			Msg::OpenPictures => {
				if let Some(receipt) = self.receipt.as_ref()
					&& let Some(first) = receipt.screenshots().first()
				{
					child::open_path(first.parent().unwrap_or(&receipt.out));
				}
			}
			Msg::BuildAgain => {
				if self.run.as_ref().is_some_and(BuildRun::running) {
					return Task::none();
				}
				self.run = None;
				self.check = None;
				self.screen = Screen::Build;
				return self.start_check();
			}
			_ => {}
		}
		Task::none()
	}

	/// Which sources `Fetch chosen…` would download: the included ones not in the cache.
	fn fetch_ids(&self) -> Vec<String> {
		self.lic
			.as_ref()
			.map(|lic| {
				lic.sources
					.iter()
					.filter(|source| {
						source.included
							&& matches!(source.state, SourceState::Missing | SourceState::Partial)
					})
					.map(|source| source.id.clone())
					.collect()
			})
			.unwrap_or_default()
	}

	fn fetch_list(&self) -> (Vec<consent::Item>, String) {
		let ids = self.fetch_ids();
		let Some(lic) = self.lic.as_ref() else {
			return (Vec::new(), String::new());
		};
		let items: Vec<consent::Item> = lic
			.sources
			.iter()
			.filter(|source| ids.contains(&source.id))
			.map(|source| consent::Item {
				what: source.name.clone(),
				size: source
					.size
					.map(size_text)
					.unwrap_or_else(|| crate::i18n::s(msg::SOURCES_SIZE_UNKNOWN)),
				host: source.host.clone(),
			})
			.collect();
		(items, size_text(lic.to_fetch))
	}

	fn run_batch(&mut self, id: u64, events: Vec<Event>, at: Duration) -> Task<Msg> {
		let out = self
			.session
			.as_ref()
			.map(|session| session.root().join("out"))
			.unwrap_or_default();
		let Some(run) = self.run_mut(id) else {
			return Task::none();
		};
		let applied = run.apply(events, at);
		let mut tasks: Vec<Task<Msg>> = Vec::new();
		if run.kind != RunKind::Fetch
			&& let Some(path) = applied.screenshot
		{
			let path = if path.is_absolute() {
				path
			} else {
				out.join(path)
			};
			tasks.push(Task::spawn(move |proxy| {
				proxy.send(Msg::Shot(id, preview::picture_of(&path)));
			}));
		}
		if let Some(text) = applied.announce {
			tasks.push(Task::command(Command::announce(UiText::data(text))));
		}
		if let Some(text) = applied.alert {
			tasks.push(Task::command(Command::alert(UiText::data(text))));
		}
		Task::batch(tasks)
	}

	fn run_ended(&mut self, id: u64, code: Option<i32>, at: Duration) -> Task<Msg> {
		let Some(run) = self.run_mut(id) else {
			return Task::none();
		};
		run.exit = Some(code);
		run.now = at;
		if run.outcome.is_none() {
			// The process went without a `done`: ended by the app after Cancel, or it died.
			let outcome = if run.stopping {
				Outcome::Cancelled
			} else {
				Outcome::Failed
			};
			if outcome == Outcome::Failed && run.error.is_none() {
				let _ = run.apply(
					vec![Event::Error(ErrorEvent {
						code: "engine.failed".to_string(),
						message: format!(
							"remix ended with {}",
							code.map_or("a signal".to_string(), |c| format!("code {c}"))
						),
						detail: None,
						subject: None,
						args: Default::default(),
						extra: Default::default(),
					})],
					at,
				);
			}
			let _ = run.apply(
				vec![Event::Done {
					outcome,
					receipt: None,
				}],
				at,
			);
			let _ = run.apply(
				vec![Event::Log {
					level: Level::Info,
					text: "the process ended".to_string(),
					source: Source::Remix,
				}],
				at,
			);
		}
		run.stopping = false;
		let kind = run.kind;
		let outcome = run.outcome.as_ref().map(|(outcome, _)| *outcome);
		let error = run.error.clone();
		let forced = run.forced;
		let shown = std::mem::replace(&mut self.error_shown, true);
		if kind == RunKind::Fetch {
			self.reload_lic();
			return match (outcome, error) {
				(Some(Outcome::Failed), Some(error)) if !shown => dialogs::open_error(self, error),
				_ => Task::none(),
			};
		}
		self.reload_receipt();
		match outcome {
			Some(Outcome::Built | Outcome::Verified) => {
				self.check = None;
				self.error_shown = false;
				if self.screen == Screen::Build {
					self.screen = Screen::Result;
				}
				Task::none()
			}
			Some(Outcome::Cancelled) => {
				self.error_shown = false;
				if !forced {
					self.say(msg::BUILD_WAS_CANCELLED, false);
				}
				Task::none()
			}
			_ => match error {
				Some(error) if !shown => dialogs::open_error(self, error),
				_ => Task::none(),
			},
		}
	}

	/// Answers D1 for a file being declared: adds the component if it is new, then sets it on the file.
	pub(crate) fn declare_answered(
		&mut self,
		key: String,
		request: Option<crate::dialogs::add_files::Request>,
	) -> Task<Msg> {
		use crate::dialogs::add_files::Declared;
		let Some(request) = request else {
			return Task::none();
		};
		let task = self.edit(move |session| {
			let id = match &request.declared {
				Declared::None => return Ok(()),
				Declared::Existing(id) => id.clone(),
				Declared::New(new) => {
					session.add_component(remix_model::ComponentSpec {
						id: new.id.clone(),
						name: Some(new.name.clone()),
						licence: Some(new.licence.clone()).filter(|text| !text.is_empty()),
						copyright: Some(new.copyright.clone()).filter(|text| !text.is_empty()),
						licence_file: new.licence_file.clone(),
						source: new.source.clone(),
						..remix_model::ComponentSpec::default()
					})?;
					new.id.clone()
				}
			};
			session.declare(&key, &id)
		});
		self.reload_lic();
		task
	}

	/// The path of the first test-boot picture's folder, for tests.
	pub fn out_folder(&self) -> Option<PathBuf> {
		self.session
			.as_ref()
			.map(|session| session.root().join("out"))
	}
}

/// Starts what a failed preparation's reason begins with, so the notice can tell it from a check that could not run.
const PREPARE_FAILED: &str = "prepare: ";

/// Runs `remix check` and reads its answer.
fn ask_check(args: &[String]) -> Result<CheckReport, String> {
	child::run_once(args).and_then(|(_, events)| {
		let mut report = None;
		let mut failure = None;
		for event in events {
			match event {
				Event::Result(result) if result.command == "check" => {
					report = Some(CheckReport::from_data(&result.data));
				}
				Event::Error(error) => failure = Some(error.message),
				_ => {}
			}
		}
		report.ok_or_else(|| failure.unwrap_or_else(|| "no answer".to_string()))
	})
}

/// Runs `remix lock`, which writes what a build keeps beside the recipe, and says why in plain words when it cannot.
fn prepare(base: &[String]) -> Result<(), String> {
	let mut args = base.to_vec();
	args.push("lock".to_string());
	let (code, events) =
		child::run_once(&args).map_err(|reason| format!("{PREPARE_FAILED}{reason}"))?;
	let failure = events.iter().find_map(|event| match event {
		Event::Error(error) => Some(crate::report::error_words(error).1),
		_ => None,
	});
	match (code, failure) {
		(Some(0), None) => Ok(()),
		(_, Some(why)) => Err(format!("{PREPARE_FAILED}{why}")),
		_ => Err(format!(
			"{PREPARE_FAILED}{}",
			crate::i18n::s(msg::BUILD_PREPARE_UNKNOWN)
		)),
	}
}

fn run_id(app: &RemixBuilder) -> u64 {
	app.run.as_ref().map_or(0, |run| run.id)
}

/// Waits the grace period, then asks the app whether the child is still there.
fn grace(id: u64) -> Task<Msg> {
	Task::spawn(move |proxy| {
		std::thread::sleep(child::cancel_grace());
		proxy.send(Msg::CancelGrace(id));
	})
}

/// Hooks and readers for tests and for the binary's own checks.
impl RemixBuilder {
	/// Starts with this run showing, as if a build had begun (a test replays events into it).
	pub fn with_run(mut self, run: BuildRun) -> RemixBuilder {
		self.next_run = self.next_run.max(run.id);
		self.run = Some(run);
		self
	}

	/// Starts with this fetch running.
	pub fn with_fetch(mut self, run: BuildRun) -> RemixBuilder {
		self.next_run = self.next_run.max(run.id);
		self.fetch = Some(run);
		self
	}

	/// Starts with this check answer showing.
	pub fn with_check(mut self, report: CheckReport) -> RemixBuilder {
		self.check = Some(report);
		self
	}

	/// Starts with a check running and no answer yet, as the build screen first shows.
	pub fn with_check_running(mut self) -> RemixBuilder {
		self.check = None;
		self.checking = true;
		self
	}

	/// Reads S7's data and the receipt now, as opening those screens does.
	pub fn refreshed(mut self) -> RemixBuilder {
		self.reload_lic();
		self.reload_receipt();
		self
	}

	/// The build showing on S8.
	pub fn run(&self) -> Option<&BuildRun> {
		self.run.as_ref()
	}

	/// The fetch showing on S7.
	pub fn fetch_run(&self) -> Option<&BuildRun> {
		self.fetch.as_ref()
	}

	/// The receipt S9 shows.
	pub fn receipt(&self) -> Option<&Receipt> {
		self.receipt.as_ref()
	}

	/// S7's data.
	pub fn licences(&self) -> Option<&licdata::LicData> {
		self.lic.as_ref()
	}

	/// Whether S9 says the result is stale.
	pub fn result_is_stale(&self) -> bool {
		self.result_stale
	}
}
