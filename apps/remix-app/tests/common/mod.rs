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
