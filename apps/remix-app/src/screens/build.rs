// S8, Check and build: "Before building", then the stage list, the log, the test-boot picture and Cancel.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! S8 (`docs/app-screens.md`). Before a build it shows what `remix --json check` found, each item as a mark and a word.
//! While one runs it follows the `stage` events (the catalogue's string for an id it knows, else the event's title),
//! shows a determinate bar only where `progress` arrives, the log in Lintel's virtualised view with a filter, and the
//! newest test-boot picture. The clock it shows is the one each batch of events carries, so a replayed stream draws
//! the same screen every time.

use lintel_core::element::Element;
use lintel_core::layout::{Align, Dim, Space, column, row, wrap_grid};
use lintel_core::reference::{Label, LabelTone};
use lintel_i18n::UiText;
use lintel_widgets::button::{Button, ButtonVariant};
use lintel_widgets::dropdown::{Dropdown, DropdownOption};
use lintel_widgets::log_view::LogView;
use lintel_widgets::progress::ProgressBar;
use remix_events::Outcome;

use super::licences::status_row;
use crate::app::{Msg, RemixBuilder};
use crate::i18n::{msg, t, ui};
use crate::report::{CheckReport, clock, size_text};
use crate::run::{BuildRun, LogFilter, RunKind, stage_key};
use crate::ui::{note, para, section, sized, title};
use crate::widgets::image::ImageView;

/// The narrowest a column of the running view is before the test-boot picture goes under the stages.
const TOP_MIN_WIDTH: f32 = 340.0;

/// The log's height.
pub const LOG_HEIGHT: f32 = 260.0;

impl RemixBuilder {
	pub(crate) fn build_view(&self) -> Element<Msg> {
		if self.session.is_none() {
			return self.no_remix(ui(msg::BUILD_HEADING));
		}
		match &self.run {
			Some(run) => self.running_view(run),
			None => self.before_view(),
		}
	}

	fn before_view(&self) -> Element<Msg> {
		let mut parts: Vec<Element<Msg>> = vec![
			title(ui(msg::BUILD_HEADING)),
			section(ui(msg::BUILD_BEFORE)),
		];
		let Some(check) = &self.check else {
			// While something runs the page says so and offers nothing to press; the button comes back with "not checked yet".
			let running = self.preparing || self.checking;
			parts.push(note(if self.preparing {
				ui(msg::BUILD_PREPARING)
			} else if self.checking {
				ui(msg::BUILD_CHECKING)
			} else {
				ui(msg::BUILD_NOT_CHECKED)
			}));
			if !running {
				parts.push(
					Element::from(Button::new(ui(msg::BUILD_CHECK_NOW)).on_press(Msg::Check))
						.align_self(Align::Start),
				);
			}
			return self.page(parts);
		};
		parts.extend(check_rows(check));
		let no_kvm = check.no_kvm();
		let blocked = check.blocked();
		if check.build_minutes > 0 {
			parts.push(note(
				t(msg::BUILD_ESTIMATE)
					.arg("build", check.build_minutes)
					.arg("boot", check.boot_minutes.max(self.typical_boot_minutes()))
					.ui(),
			));
		}
		if no_kvm {
			parts.push(para(ui(msg::BUILD_NO_KVM)));
		}
		let build = Button::new(ui(msg::BUILD_BUILD)).on_press(Msg::StartBuild(false));
		let boot = Button::new(ui(msg::BUILD_BUILD_AND_BOOT))
			.variant(ButtonVariant::Primary)
			.on_press(Msg::StartBuild(true));
		if blocked {
			parts.push(note(ui(msg::BUILD_NOT_READY)));
		}
		parts.push(
			row([
				Element::from(build).disabled(blocked || self.checking),
				Element::from(boot).disabled(blocked || no_kvm || self.checking),
				Button::new(ui(msg::BUILD_CHECK_AGAIN))
					.on_press(Msg::Check)
					.into(),
			])
			.gap(Space::S2),
		);
		self.page(parts)
	}

	fn typical_boot_minutes(&self) -> u64 {
		self.receipt.as_ref().map_or(0, |receipt| {
			receipt
				.stages
				.iter()
				.filter(|stage| stage.id.starts_with("boot_"))
				.map(|stage| stage.seconds)
				.sum::<f64>()
				.div_euclid(60.0) as u64
		})
	}

	fn running_view(&self, run: &BuildRun) -> Element<Msg> {
		let name = self
			.session
			.as_ref()
			.map(|session| session.title())
			.unwrap_or_default();
		let ended = run.outcome.is_some() || !run.running();
		let heading = if ended {
			match run.outcome.as_ref().map(|(outcome, _)| outcome) {
				Some(Outcome::Cancelled) => t(msg::BUILD_CANCELLED).arg("remix", &name),
				Some(Outcome::Failed) | None => t(msg::BUILD_FAILED).arg("remix", &name),
				_ => t(msg::BUILD_DONE).arg("remix", &name),
			}
		} else {
			t(msg::BUILD_RUNNING).arg("remix", &name)
		};
		let action: Element<Msg> = if ended {
			Button::new(ui(msg::RESULT_BUILD_AGAIN))
				.variant(ButtonVariant::Primary)
				.on_press(Msg::BuildAgain)
				.into()
		} else {
			Button::new(ui(msg::BUILD_CANCEL))
				.on_press(Msg::AskCancel)
				.into()
		};
		let head = row([
			title(heading.ui()).grow(1.0),
			Label::new(
				t(msg::BUILD_ELAPSED)
					.arg("time", clock(run.now.as_secs()))
					.ui(),
			)
			.into(),
			action,
		])
		.gap(Space::S3)
		.align(Align::Center);
		let mut left: Vec<Element<Msg>> = Vec::new();
		let failed = run.error.is_some();
		for (index, stage) in run.stages.iter().enumerate() {
			let current = run.current() == Some(index);
			let last = index + 1 == run.stages.len();
			let stopped = last
				&& matches!(
					run.outcome.as_ref().map(|(outcome, _)| *outcome),
					Some(Outcome::Failed | Outcome::Cancelled)
				);
			let (mark, word) = if (current && failed) || stopped {
				("×", ui(msg::BUILD_STAGE_FAILED))
			} else if current && !ended {
				("●", ui(msg::BUILD_STAGE_NOW))
			} else {
				("✓", ui(msg::BUILD_STAGE_DONE))
			};
			let title = match stage_key(&stage.id) {
				Some(key) => crate::i18n::s(key),
				None => stage.title.clone(),
			};
			let typical = self
				.receipt
				.as_ref()
				.and_then(|receipt| receipt.typical(&stage.id))
				.map(|seconds| {
					t(msg::BUILD_TYPICAL)
						.arg("time", clock(seconds as u64))
						.resolve()
				})
				.unwrap_or_default();
			left.push(
				row([
					Element::from(Label::new(UiText::data(mark)))
						.width(Dim::Px(18.0))
						.shrink(0.0),
					Element::from(Label::new(
						t(msg::BUILD_STAGE_LINE)
							.arg("n", stage.n)
							.arg("title", title)
							.arg("word", word.resolve())
							.ui(),
					))
					.max_width(Dim::Px(290.0))
					.grow(1.0),
					Element::from(Label::new(UiText::data(clock(run.stage_seconds(index)))))
						.width(Dim::Px(48.0)),
					Element::from(
						Label::new(UiText::data(typical))
							.style("ui-sm")
							.tone(LabelTone::Muted),
					)
					.width(Dim::Px(110.0)),
				])
				.gap(Space::S2)
				.align(Align::Center),
			);
		}
		let waiting = run.of.saturating_sub(run.stages.len() as u32);
		if waiting > 0 && !ended {
			left.push(note(t(msg::BUILD_MORE_STAGES).arg("count", waiting).ui()));
		}
		if !ended {
			left.push(match run.progress {
				Some((done, total, _)) if total > 0 => ProgressBar::determinate(
					t(msg::BUILD_PROGRESS)
						.arg("done", size_text(done))
						.arg("size", size_text(total))
						.ui(),
					done as f32 / total as f32,
				)
				.into(),
				_ => ProgressBar::indeterminate(ui(msg::BUILD_NO_ESTIMATE))
					.clocked()
					.into(),
			});
		}
		let mut top: Vec<Element<Msg>> = vec![column(left).gap(Space::S2)];
		if let Some(picture) = &self.shot {
			top.push(
				column([
					Element::from(
						ImageView::new(picture.clone(), ui(msg::BUILD_SHOT_ALT)).width(340.0),
					),
					note(ui(msg::BUILD_SHOT_CAPTION)),
				])
				.gap(Space::S1),
			);
		}
		// The stages and the picture sit side by side while the page is wide enough, one above the other when it is not.
		let top = wrap_grid(TOP_MIN_WIDTH, top)
			.gap(Space::S4)
			.align(Align::Start);

		let filters = [
			(LogFilter::All, msg::LOG_ALL),
			(LogFilter::Warnings, msg::LOG_WARNINGS),
			(LogFilter::Errors, msg::LOG_ERRORS),
		];
		let selected = filters.iter().position(|(filter, _)| *filter == run.filter);
		let dropdown = Dropdown::new(
			ui(msg::BUILD_LOG_FILTER),
			filters.iter().map(|(_, key)| DropdownOption::new(ui(*key))),
		)
		.selected(selected)
		.open(self.open_dropdown == Some("log-filter"))
		.on_open_change(|open| Msg::DropdownOpen("log-filter", open))
		.on_select(Msg::LogFilter);
		let log_head = row([
			section(ui(msg::BUILD_LOG)).grow(1.0),
			sized(dropdown, 160.0),
			Button::new(ui(msg::BUILD_COPY))
				.on_press(Msg::CopyLog)
				.into(),
			Button::new(ui(msg::BUILD_OPEN_LOG))
				.on_press(Msg::OpenLogFile)
				.into(),
		])
		.gap(Space::S2)
		.align(Align::Center);
		let log = Element::from(
			LogView::new(ui(msg::BUILD_LOG), &run.shown).on_follow_change(Msg::LogFollow),
		)
		.height(Dim::Px(LOG_HEIGHT));

		let mut parts: Vec<Element<Msg>> = vec![head, top, log_head, log];
		if run.stopping {
			parts.push(para(ui(msg::CANCEL_STOPPING)));
		}
		if run.forced {
			parts.push(para(ui(msg::CANCEL_FORCED)));
		}
		if run.stale {
			parts.push(status_row(
				"!",
				ui(msg::BUILD_STALE_WORD),
				ui(msg::BUILD_STALE),
			));
		}
		parts.push(note(ui(msg::BUILD_KEEP_EDITING)));
		if matches!(run.kind, RunKind::Fetch) {
			return self.page(vec![title(ui(msg::BUILD_HEADING))]);
		}
		self.page(parts)
	}
}

/// The rows of "Before building": a mark and a word for each item, then the downloads it lists.
/// What an item says, in plain words. The engine's own sentence names files, tools and paths, so every item `remix check`
/// makes has its words here; one this does not know keeps the engine's sentence, with the catalogue's title when it failed.
fn item_words(item: &crate::report::CheckItem) -> String {
	use crate::i18n::s;
	let text = item.text.as_str();
	let key = match (item.id.as_str(), item.state.as_str()) {
		("folder", "ready") => msg::BUILD_ITEM_FOLDER_READY,
		("folder", "failed") if item.code.as_deref() == Some("schema.drift") => {
			msg::BUILD_ITEM_SCHEMA_FAILED
		}
		("engine", "ready") => msg::BUILD_ITEM_ENGINE_READY,
		("engine", "failed") if item.code.as_deref() == Some("engine.missing") => {
			msg::BUILD_ITEM_ENGINE_FAILED
		}
		("recipe_lock", "ready") => msg::BUILD_ITEM_LOCK_READY,
		("recipe_lock", "failed") => msg::BUILD_ITEM_LOCK_FAILED,
		("recipe_lock", _) | ("files", "skipped") | ("doctor", "skipped") => {
			msg::BUILD_ITEM_NOT_CHECKED
		}
		("files", "ready") => msg::BUILD_ITEM_FILES_READY,
		("doctor", "ready") => msg::BUILD_ITEM_DOCTOR_READY,
		("disk", "ready") => {
			let free = text
				.strip_suffix(" free on the work folder")
				.unwrap_or(text);
			return t(msg::BUILD_ITEM_DISK_READY).arg("free", free).resolve();
		}
		("kvm", "ready") => msg::BUILD_ITEM_KVM_READY,
		("kvm", "failed") => msg::BUILD_ITEM_KVM_FAILED,
		("kvm", "skipped") => msg::BUILD_ITEM_KVM_SKIPPED,
		("base", "ready") if text.contains("kit will be made") => msg::BUILD_ITEM_BASE_THERE,
		("base", "ready") => msg::BUILD_ITEM_BASE_READ,
		("sources", "ready") if text.starts_with("No sources") => msg::BUILD_ITEM_SOURCES_NONE,
		("sources", "ready") if text.contains("still need downloading") => {
			let count = text.split(' ').next().unwrap_or_default();
			return t(msg::BUILD_ITEM_SOURCES_PENDING)
				.arg("count", count)
				.resolve();
		}
		("sources", "ready") => msg::BUILD_ITEM_SOURCES_READY,
		("sources", "skipped") => msg::BUILD_ITEM_NOT_CHECKED,
		_ => {
			let entry = (item.state == "failed")
				.then(|| {
					item.code
						.as_deref()
						.and_then(remix_events::catalogue::lookup)
				})
				.flatten();
			return match entry {
				Some(entry) => t(msg::BUILD_ITEM_PROBLEM)
					.arg("title", &entry.title)
					.arg("what", text)
					.resolve(),
				None => item.text.clone(),
			};
		}
	};
	s(key)
}

fn check_rows(check: &CheckReport) -> Vec<Element<Msg>> {
	let mut rows: Vec<Element<Msg>> = Vec::new();
	for item in &check.items {
		let (mark, word) = match item.state.as_str() {
			"ready" => ("✓", ui(msg::BUILD_READY)),
			"failed" => ("×", ui(msg::BUILD_PROBLEM)),
			_ => ("–", ui(msg::BUILD_SKIPPED)),
		};
		rows.push(status_row(mark, word, UiText::data(item_words(item))));
	}
	for download in &check.downloads {
		rows.push(status_row(
			"!",
			ui(msg::BUILD_DOWNLOAD),
			t(msg::BUILD_DOWNLOAD_ITEM)
				.arg("what", &download.what)
				.arg(
					"size",
					download
						.size
						.map(size_text)
						.unwrap_or_else(|| ui(msg::SOURCES_SIZE_UNKNOWN).resolve()),
				)
				.arg("host", &download.host)
				.ui(),
		));
	}
	rows
}

#[cfg(test)]
mod tests {
	use super::item_words;
	use crate::report::CheckItem;

	fn item(id: &str, state: &str, text: &str, code: Option<&str>) -> CheckItem {
		CheckItem {
			id: id.to_string(),
			state: state.to_string(),
			text: text.to_string(),
			code: code.map(str::to_string),
		}
	}

	#[test]
	fn every_row_the_check_can_make_is_put_in_plain_words() {
		for (item, said) in [
			(
				item(
					"base",
					"ready",
					"The base disc is there; its kit will be made",
					None,
				),
				"The base disc is there. Remix Builder will read it when you build.",
			),
			(
				item("engine", "ready", "remix-engine 0.1.0 was found", None),
				"The build engine is installed",
			),
			(
				item("disk", "ready", "103.6 GB free on the work folder", None),
				"103.6 GB free in the work folder",
			),
			(
				item(
					"kvm",
					"failed",
					"this computer has no KVM",
					Some("kvm.absent"),
				),
				"This computer cannot run the test boot at full speed (it has no hardware virtualisation, called KVM). You can still build.",
			),
			(
				item("sources", "ready", "No sources are packaged", None),
				"No source code is included with the remix",
			),
			(
				item(
					"doctor",
					"failed",
					"xorriso is not installed",
					Some("tool.missing"),
				),
				"A program the build needs is missing — xorriso is not installed",
			),
		] {
			assert_eq!(item_words(&item), said);
		}
	}
}
