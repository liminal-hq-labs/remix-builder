// The Remix Builder app: a window skeleton on Lintel until the screens land (WP-RMX-10).
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Remix Builder app (SPEC "The app", `docs/app-screens.md`).
//!
//! A window with Lintel's title bar, one page that says what the app will be, and a status bar.
//! The screens, the sidebar, `remix-model` in-process and the build screen are WP-RMX-10 and
//! WP-RMX-11. `--version` and `--help` answer without opening a window.
//!
//! The strings are data for now: Lintel's message catalogue is Lintel's own and has no way for an
//! app to add its keys (docs/lintel.md, "Gaps"). They move into a catalogue with WP-RMX-10.

mod text;

use std::process::ExitCode;

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::layout::{Dim, Padding, Space, column};
use lintel_core::reference::Label;
use lintel_core::task::Task;
use lintel_i18n::UiText;
use lintel_shell::app::ShellOptions;
use lintel_shell::window::WindowConfig;
use lintel_tokens::{Theme, ThemeId};
use lintel_widgets::status_bar::StatusBar;
use lintel_widgets::title_bar::TitleBar;

const NAME: &str = "remix-builder";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The window's logical size: the 220 px sidebar and 960 px of content the screens are drawn for.
const SIZE: (f64, f64) = (1180.0, 760.0);

// check-i18n: allow (until the app has a catalogue; see the module comment)
const TITLE: &str = "Remix Builder";
const HEADING: &str = "Make your own Afterglow for ReactOS";
const LEDE: &str = "A remix starts from the published Afterglow disc and changes what you choose. The screens are not built yet; the remix command line comes first.";
const STATUS: &str = "Unofficial: not made, endorsed or supported by the ReactOS Project";

/// The app's model. Empty until the screens land.
struct RemixBuilder {
	/// What the system last said about how the app looks; the title bar takes its button layout from it.
	appearance: Appearance,
}

impl App for RemixBuilder {
	type Msg = ();

	fn update(&mut self, _message: ()) -> Task<()> {
		Task::none()
	}

	fn view(&self) -> Element<()> {
		let bar = TitleBar::new()
			.title(UiText::data(TITLE))
			.appearance(&self.appearance);
		let page = column([
			Element::from(Label::heading(UiText::data(HEADING))),
			Element::from(Label::new(UiText::data(LEDE))),
		])
		.gap(Space::S2)
		.padding(Padding::all(Space::S6));
		column([
			Element::from(bar).height(Dim::Px(40.0)),
			page.grow(1.0),
			Element::from(StatusBar::new().text(UiText::data(STATUS))).height(Dim::Px(28.0)),
		])
	}

	fn title(&self) -> UiText {
		UiText::data(TITLE)
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<()> {
		self.appearance = appearance.clone();
		Task::none()
	}
}

fn usage() -> String {
	format!(
		"{NAME} {VERSION} — Remix Builder: make your own remix of Afterglow for ReactOS\n\
		 An unofficial tool by Liminal HQ Labs, not made, endorsed or supported by the ReactOS Project.\n\n\
		 Usage: {NAME} [--version | --help]\n\n\
		 Opens the Remix Builder window. The screens are not built yet (WP-RMX-10).\n"
	)
}

fn main() -> ExitCode {
	match std::env::args().nth(1).as_deref() {
		Some("-V" | "--version") => {
			println!("{NAME} {VERSION}");
			return ExitCode::SUCCESS;
		}
		Some("-h" | "--help") => {
			print!("{}", usage());
			return ExitCode::SUCCESS;
		}
		Some(other) => {
			eprintln!("{NAME}: unknown argument {other:?}\n\n{}", usage());
			return ExitCode::from(2);
		}
		None => {}
	}
	// Dark first (PLAN §4), Afterglow's default theme.
	let theme = match Theme::load(ThemeId::Afterglow) {
		Ok(theme) => theme,
		Err(error) => {
			eprintln!("{NAME}: {error}");
			return ExitCode::FAILURE;
		}
	};
	let app = RemixBuilder {
		appearance: Appearance::default(),
	};
	let options = ShellOptions {
		window: WindowConfig {
			title: TITLE.to_string(),
			app_id: NAME.to_string(),
			size: SIZE,
			..WindowConfig::default()
		},
		theme,
		on_ready: None,
	};
	match lintel_shell::run(app, text::ShellText::new(), options) {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("{NAME}: {error:?}");
			ExitCode::FAILURE
		}
	}
}
