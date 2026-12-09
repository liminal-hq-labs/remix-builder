// Shared test fixtures: a made remix folder, a fake base disc and the harness with this crate's goldens.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code)]

use std::path::{Path, PathBuf};

use lintel_core::a11y;
use lintel_core::app::App;
use lintel_test::Harness;
use lintel_test::golden::Goldens;
use lintel_tokens::ThemeId;
use remix_app::app::{RemixBuilder, Screen};
use remix_app::config::Settings;
use remix_app::i18n;
use remix_app::session::Session;
use remix_model::{SafetyContext, patterns};
use tempfile::TempDir;

/// The window's logical size.
pub const SIZE: (f64, f64) = (1180.0, 760.0);

/// A folder for one test: temporary, or at a fixed path so a path that shows in a golden is the same on every run.
pub enum Dir {
	/// Removed when dropped.
	Temp(TempDir),
	/// `/tmp/remix-app-tests/<name>`, emptied before use.
	Fixed(PathBuf),
}

impl Dir {
	pub fn path(&self) -> &Path {
		match self {
			Dir::Temp(dir) => dir.path(),
			Dir::Fixed(path) => path,
		}
	}
}

/// A test's folder with a fake base disc in it.
pub struct Fixture {
	pub dir: Dir,
	pub iso: PathBuf,
}

/// Where tests keep their folders: the scratch disk when `REMIX_TEST_TMP` names it, else the system's.
pub fn tmp() -> TempDir {
	match std::env::var_os("REMIX_TEST_TMP") {
		Some(base) => {
			std::fs::create_dir_all(&base).unwrap();
			tempfile::Builder::new()
				.prefix("remix-app-")
				.tempdir_in(base)
				.unwrap()
		}
		None => tempfile::tempdir().unwrap(),
	}
}

/// A fixture at a fixed path named `name`, for tests whose goldens show the folder's path.
pub fn fixture_named(name: &str) -> Fixture {
	let path = Path::new("/tmp/remix-app-tests").join(name);
	let _ = std::fs::remove_dir_all(&path);
	std::fs::create_dir_all(&path).unwrap();
	let iso = path.join("base.iso");
	std::fs::write(&iso, b"a fake base disc, only its sum matters here").unwrap();
	Fixture {
		dir: Dir::Fixed(path),
		iso,
	}
}

pub fn fixture() -> Fixture {
	let dir = Dir::Temp(tmp());
	let iso = dir.path().join("base.iso");
	std::fs::write(&iso, b"a fake base disc, only its sum matters here").unwrap();
	Fixture { dir, iso }
}

pub fn safety(fixture: &Fixture) -> SafetyContext {
	SafetyContext {
		home: Some(fixture.dir.path().join("home")),
		work: fixture.dir.path().join("work"),
		repository: None,
		base_isos: vec![fixture.iso.clone()],
	}
}

/// Makes a remix folder from pattern `id` called `title` inside the fixture; returns its path.
pub fn make_remix(fixture: &Fixture, id: &str, title: &str) -> PathBuf {
	let folder = fixture
		.dir
		.path()
		.join(title.to_lowercase().replace(' ', "-"));
	let pattern = patterns::find(id).expect("a pattern");
	Session::create(&folder, &pattern, &fixture.iso, title, &safety(fixture))
		.expect("a remix folder");
	folder
}

/// A 24-bit BMP of one colour.
pub fn bmp(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
	let stride = (width * 3).div_ceil(4) * 4;
	let size = 54 + stride * height;
	let mut out = vec![0_u8; size as usize];
	out[0] = b'B';
	out[1] = b'M';
	out[2..6].copy_from_slice(&size.to_le_bytes());
	out[10..14].copy_from_slice(&54_u32.to_le_bytes());
	out[14..18].copy_from_slice(&40_u32.to_le_bytes());
	out[18..22].copy_from_slice(&width.to_le_bytes());
	out[22..26].copy_from_slice(&height.to_le_bytes());
	out[26..28].copy_from_slice(&1_u16.to_le_bytes());
	out[28..30].copy_from_slice(&24_u16.to_le_bytes());
	for y in 0..height {
		for x in 0..width {
			let at = (54 + y * stride + x * 3) as usize;
			out[at..at + 3].copy_from_slice(&[rgb[2], rgb[1], rgb[0]]);
		}
	}
	out
}

/// The app on `screen` with `folder` open (or none), drawing previews on the spot.
pub fn app(folder: Option<&Path>, screen: Screen) -> RemixBuilder {
	let mut app = RemixBuilder::new(Settings::default(), false).with_inline_preview();
	if let Some(folder) = folder {
		app = app.with_folder(folder);
	}
	app.on_screen(screen)
}

/// The app in the harness.
pub fn shown<A: App>(app: A, theme: ThemeId, locale: &str) -> Harness<A> {
	let ui = Harness::builder()
		.size(SIZE.0, SIZE.1)
		.theme(theme)
		.locale(locale)
		.build(app);
	i18n::set_locale(locale);
	ui
}

/// As [`shown`] in a window of another height, for a screen that scrolls at the usual one.
pub fn shown_tall<A: App>(app: A, theme: ThemeId, locale: &str, height: f64) -> Harness<A> {
	let ui = Harness::builder()
		.size(SIZE.0, height)
		.theme(theme)
		.locale(locale)
		.build(app);
	i18n::set_locale(locale);
	ui
}

/// As [`shown`] in a window of another width and height: large text wants a wider window than the default.
pub fn shown_sized<A: App>(
	app: A,
	theme: ThemeId,
	locale: &str,
	width: f64,
	height: f64,
) -> Harness<A> {
	let ui = Harness::builder()
		.size(width, height)
		.theme(theme)
		.locale(locale)
		.build(app);
	i18n::set_locale(locale);
	ui
}

/// This crate's goldens.
pub fn goldens() -> Goldens {
	let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
	let update = std::env::var_os("LINTEL_UPDATE_GOLDEN").is_some_and(|value| value == "1");
	Goldens {
		failures: dir.join("failures"),
		dir,
		update,
	}
}

/// Checks the frame at `scale` and the accessibility tree against the goldens named `name`; every focusable node must
/// have a name.
pub fn assert_shown<A: App>(ui: &mut Harness<A>, name: &str, scales: &[f32]) {
	let goldens = goldens();
	ui.pump();
	for scale in scales {
		let frame = ui.frame(f64::from(*scale));
		goldens.assert_frame(name, *scale, &frame);
	}
	let update = ui.runtime().accessibility();
	let unnamed = a11y::unnamed_focusable(&update);
	assert!(
		unnamed.is_empty(),
		"focusable nodes with no name: {unnamed:?}"
	);
	goldens.assert_text(name, &a11y::dump(&update));
}

/// The active locale is process-wide, so the tests of one binary that change it take turns.
pub static LOCALE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Holds the locale for one test.
pub fn locale_turn() -> std::sync::MutexGuard<'static, ()> {
	LOCALE.lock().unwrap_or_else(|e| e.into_inner())
}

/// An app that records every message it is sent and answers the ones that would leave the process (a file chooser, a
/// child process, quitting) with nothing, so a test can press a key and see which message it was.
pub struct Spy {
	pub inner: RemixBuilder,
	pub heard: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Spy {
	pub fn new(inner: RemixBuilder) -> Spy {
		Spy {
			inner,
			heard: std::sync::Arc::default(),
		}
	}
}

impl App for Spy {
	type Msg = remix_app::Msg;

	fn update(&mut self, message: remix_app::Msg) -> lintel_core::task::Task<remix_app::Msg> {
		use remix_app::Msg;
		self.heard.lock().unwrap().push(format!("{message:?}"));
		match message {
			Msg::OpenFolder | Msg::StartBuild(_) | Msg::AskCancel | Msg::Quit => {
				lintel_core::task::Task::none()
			}
			other => self.inner.update(other),
		}
	}

	fn view(&self) -> lintel_core::element::Element<remix_app::Msg> {
		self.inner.view()
	}

	fn title(&self) -> lintel_i18n::UiText {
		self.inner.title()
	}
}

/// The role and name of each node a keyboard reaches, in the order Tab reaches them: Tab is pressed until the focus comes
/// back to where it began.
pub fn tab_stops<A: App>(ui: &mut Harness<A>) -> Vec<String> {
	let mut stops = Vec::new();
	let mut first = None;
	for _ in 0..400 {
		ui.tab();
		let Some(focused) = ui.runtime().focused() else {
			break;
		};
		if first == Some(focused) {
			return stops;
		}
		first.get_or_insert(focused);
		let update = ui.runtime().accessibility();
		let node = a11y::node_id(focused);
		let label = update
			.nodes
			.iter()
			.find(|(id, _)| *id == node)
			.map(|(_, node)| format!("{:?}: {}", node.role(), node.label().unwrap_or("(no name)")))
			.unwrap_or_else(|| "(not in the tree)".to_string());
		stops.push(label);
	}
	panic!("Tab never came back to the first stop: {stops:?}");
}

/// Text that spills past the box it is drawn in: past the window, past a clip, or past the box of the accessibility
/// node it belongs to, in logical pixels, to within a pixel. A run's right edge is its last glyph's origin, a lower bound
/// on where the run ends, so a run is never blamed for room it has; what it reports spills by at least a glyph.
pub fn overflow<A: App>(ui: &mut Harness<A>) -> Vec<String> {
	use lintel_scene::list::Item;
	use lintel_scene::shape::Rect;
	let size = ui.size();
	let window = Rect::new(0.0, 0.0, size.width, size.height);
	let update = ui.runtime().accessibility();
	let boxes: Vec<(String, Rect)> = update
		.nodes
		.iter()
		.filter(|(_, node)| {
			use accesskit::Role::{Button, CheckBox, Label, MenuItem, RadioButton, Tab};
			matches!(
				node.role(),
				Button | CheckBox | Label | MenuItem | RadioButton | Tab
			)
		})
		.filter_map(|(_, node)| {
			let bounds = node.bounds()?;
			// Controls the content scrolled under the status bar are not on show, so no run belongs to them.
			if bounds.y1 > size.height - 28.0 {
				return None;
			}
			Some((
				node.label().unwrap_or_default().to_string(),
				Rect::new(bounds.x0, bounds.y0, bounds.x1, bounds.y1),
			))
		})
		.collect();
	let list = ui.display_list();
	let mut clips: Vec<Rect> = Vec::new();
	let mut found = Vec::new();
	for item in list.items() {
		match item {
			Item::PushClip(shape) => clips.push(shape.bounding_box()),
			Item::PopClip => {
				clips.pop();
			}
			Item::Glyphs(run) if !run.glyphs.is_empty() => {
				let left = run.origin.x
					+ f64::from(run.glyphs.iter().map(|g| g.x).fold(f32::MAX, f32::min));
				let right = run.origin.x
					+ f64::from(run.glyphs.iter().map(|g| g.x).fold(f32::MIN, f32::max));
				let y = run.origin.y;
				let mut within = vec![("the window", window)];
				for clip in &clips {
					if clip.y0 - 1.0 <= y && y <= clip.y1 + 1.0 {
						within.push(("a clip", *clip));
					}
				}
				// The smallest labelled box that holds the run's start.
				let owner = boxes
					.iter()
					.filter(|(_, rect)| {
						rect.x0 - 1.0 <= left
							&& left <= rect.x1 + 1.0
							&& rect.y0 - 1.0 <= y && y <= rect.y1 + 1.0
					})
					.min_by(|a, b| {
						(a.1.width() * a.1.height()).total_cmp(&(b.1.width() * b.1.height()))
					});
				if let Some((name, rect)) = owner {
					within.push(("its control", *rect));
					for (what, rect) in within {
						if left < rect.x0 - 1.0 || right > rect.x1 + 1.0 {
							found.push(format!(
								"text at {left:.0}..{right:.0} (y {y:.0}) spills past {what} {:.0}..{:.0} ({name})",
								rect.x0, rect.x1
							));
						}
					}
				} else {
					for (what, rect) in within {
						if left < rect.x0 - 1.0 || right > rect.x1 + 1.0 {
							found.push(format!(
								"text at {left:.0}..{right:.0} (y {y:.0}) spills past {what} {:.0}..{:.0}",
								rect.x0, rect.x1
							));
						}
					}
				}
			}
			_ => {}
		}
	}
	found.sort();
	found.dedup();
	found
}

/// The names of the interactive nodes in the tree that have no name: a button, box, field, drop-down, link, tab, menu
/// item or picture a screen reader would meet as "unlabelled".
pub fn unnamed_interactive<A: App>(ui: &mut Harness<A>) -> Vec<String> {
	use accesskit::Role::{
		Button, CheckBox, ComboBox, Image, Link, MenuItem, RadioButton, Slider, SpinButton, Switch,
		Tab, TextInput,
	};
	let update = ui.runtime().accessibility();
	update
		.nodes
		.iter()
		.filter(|(_, node)| {
			matches!(
				node.role(),
				Button
					| CheckBox | ComboBox
					| Image | Link | MenuItem
					| RadioButton | Slider
					| SpinButton | Switch
					| Tab | TextInput
			)
		})
		.filter(|(_, node)| {
			node.label().is_none_or(|label| label.trim().is_empty())
				&& node.value().is_none_or(|value| value.trim().is_empty())
		})
		.map(|(id, node)| format!("{:?} (node {})", node.role(), id.0))
		.collect()
}

/// How many visible labels say exactly `text`: a label's words are its value, not its name.
pub fn labels_saying<A: App>(ui: &mut Harness<A>, text: &str) -> usize {
	ui.runtime()
		.accessibility()
		.nodes
		.iter()
		.filter(|(_, node)| node.role() == accesskit::Role::Label && node.value() == Some(text))
		.count()
}
