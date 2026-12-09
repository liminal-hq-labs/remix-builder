// The Remix Builder app's binary: parses the command line, picks the theme and locale and runs the app on the shell.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The Remix Builder binary. `--version` and `--help` answer without opening a window. `--folder DIR` opens a remix,
//! `--screen NAME` starts on a screen, `--locale TAG` picks a locale (`en-CA`, `en-XA`, `ar-XB`) and `--theme
//! dark|light` overrides the saved theme. `REMIX_RENDERER=auto|cpu|gpu` picks the renderer (auto: the GPU when a hardware
//! adapter works, else the CPU).

use std::path::PathBuf;
use std::process::ExitCode;

use lintel_shell::app::ShellOptions;
use lintel_shell::window::WindowConfig;
use lintel_tokens::Theme;
use remix_app::app::{RemixBuilder, Screen, theme_id};
use remix_app::config::{Settings, ThemeChoice};
use remix_app::i18n;
use remix_app::text::ShellText;
use remix_app::version::VERSION;

const NAME: &str = "remix-builder";
/// The application id: the Wayland `app_id` and the X11 class, the desktop file's name without `.desktop`.
const APP_ID: &str = "hq.liminal.RemixBuilder";

/// The window's logical size: the 220 px sidebar and 960 px of content the screens are drawn for.
const SIZE: (f64, f64) = (1180.0, 760.0);

/// The window's smallest logical size: the 220 px sidebar and enough content for every screen to reflow to one column.
const MIN_SIZE: (f64, f64) = (720.0, 520.0);

fn usage() -> String {
	format!(
		"{NAME} {VERSION} — Remix Builder: make your own remix of Afterglow for ReactOS\n\
		 An unofficial tool by Liminal HQ Labs, not made, endorsed or supported by the ReactOS Project.\n\n\
		 Usage: {NAME} [--folder DIR] [--screen NAME] [--locale TAG] [--theme dark|light]\n\
		        {NAME} [--version | --help]\n\n\
		 Opens the Remix Builder window. Screens: start, appearance, wallpapers, apps, trim, branding, licences, build, result.\n"
	)
}

struct Options {
	folder: Option<PathBuf>,
	screen: Option<Screen>,
	locale: Option<String>,
	theme: Option<ThemeChoice>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Option<Options>, String> {
	let mut options = Options {
		folder: None,
		screen: None,
		locale: None,
		theme: None,
	};
	let mut args = args;
	while let Some(arg) = args.next() {
		let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
		match arg.as_str() {
			"-V" | "--version" => {
				println!("{NAME} {VERSION}");
				return Ok(None);
			}
			"-h" | "--help" => {
				print!("{}", usage());
				return Ok(None);
			}
			"--folder" => options.folder = Some(PathBuf::from(value("--folder")?)),
			"--screen" => {
				let word = value("--screen")?;
				options.screen = Some(
					Screen::from_word(&word)
						.ok_or_else(|| format!("there is no screen called {word:?}"))?,
				);
			}
			"--locale" => options.locale = Some(value("--locale")?),
			"--theme" => {
				options.theme = Some(match value("--theme")?.as_str() {
					"dark" => ThemeChoice::Dark,
					"light" => ThemeChoice::Light,
					other => return Err(format!("{other:?} is not a theme; use dark or light")),
				});
			}
			other => return Err(format!("unknown argument {other:?}")),
		}
	}
	Ok(Some(options))
}

fn main() -> ExitCode {
	let started = std::time::Instant::now();
	let options = match parse(std::env::args().skip(1)) {
		Ok(Some(options)) => options,
		Ok(None) => return ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("{NAME}: {error}\n\n{}", usage());
			return ExitCode::from(2);
		}
	};
	// `REMIX_RENDERER=auto|cpu|gpu` picks the renderer; the default is auto. Lintel's `--renderer` flag outranks its
	// `LINTEL_RENDERER` variable, so this one wins over both.
	match std::env::var("REMIX_RENDERER") {
		Ok(value) if !value.trim().is_empty() => match value.trim().to_ascii_lowercase().as_str() {
			word @ ("auto" | "cpu" | "gpu") => lintel_shell::render::set_renderer_flag(word),
			other => {
				eprintln!(
					"{NAME}: REMIX_RENDERER={other:?} is not a renderer; use auto, cpu or gpu"
				);
				return ExitCode::from(2);
			}
		},
		_ => {}
	}
	let settings = Settings::load();
	// `--theme` is for this run only: it is not written to the settings file.
	let choice = options.theme.unwrap_or(settings.theme);
	if let Some(tag) = &options.locale {
		i18n::set_locale(tag);
		let _ = lintel_i18n::set_locale(tag);
	}
	let theme = match Theme::load(theme_id(choice)) {
		Ok(theme) => theme,
		Err(error) => {
			eprintln!("{NAME}: {error}");
			return ExitCode::FAILURE;
		}
	};
	let mut app = RemixBuilder::new(settings, true).with_theme_choice(choice);
	if let Some(folder) = &options.folder {
		app = app.with_folder(folder);
	}
	if let Some(screen) = options.screen {
		app = app.on_screen(screen);
	}
	let slot = app.shell_slot();
	let shell_options = ShellOptions {
		window: WindowConfig {
			title: i18n::s(i18n::msg::APP_TITLE),
			app_id: APP_ID.to_string(),
			icon: remix_app::art::logo::window_icon(),
			size: SIZE,
			min_size: MIN_SIZE,
			// `REMIX_FRAME_STATS=1` prints frame timings and the renderer to stderr once a second.
			frame_stats: std::env::var_os("REMIX_FRAME_STATS").is_some_and(|value| value != "0"),
			..WindowConfig::default()
		},
		theme,
		on_ready: Some(Box::new(move |proxy| {
			let _ = slot.set(proxy);
			// `REMIX_BUILDER_TIMING=1` prints how long the window took to be ready, for the cold-start budget.
			if std::env::var_os("REMIX_BUILDER_TIMING").is_some() {
				eprintln!("{NAME}: window ready after {:?}", started.elapsed());
			}
		})),
		// A drive build (dev only) offers the app's named actions to an agent that turned the interface on.
		#[cfg(feature = "drive")]
		drive: Some(Box::new(remix_app::drive::actions())),
	};
	match lintel_shell::run(app, ShellText::new(), shell_options) {
		Ok(()) => ExitCode::SUCCESS,
		Err(error) => {
			eprintln!("{NAME}: {error:?}");
			ExitCode::FAILURE
		}
	}
}
