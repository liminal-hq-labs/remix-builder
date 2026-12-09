// The app's model, its messages and how they change it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The app's model, its messages and how they change it.
//!
//! Every control change is one message; an edit of the open remix goes through [`Session`] (one `remix-model`
//! transaction), so the folder on disc is the command line's, byte for byte. Text fields keep a draft and commit on
//! Enter or when the person leaves the screen, so one keystroke is not one journal entry. Anything slow (a preview,
//! making a folder, the file choosers) runs off the UI thread and comes back as a message.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use lintel_core::app::App;
use lintel_core::appearance::Appearance;
use lintel_core::element::Element;
use lintel_core::task::{Command, Task, ThemeRequest};
use lintel_i18n::UiText;
use lintel_shell::dialog_window::{FileDialogRequest, pick_in_background};
use lintel_shell::proxy::ShellProxy;
use lintel_tokens::{Scheme, ThemeId};
use lintel_widgets::menu_model::{MenuEvent, MenuState};
use remix_model::{ComponentSpec, ItemKind, ModelError, Pattern, SafetyContext, ShortcutSpec};

use crate::choosers;
use crate::config::{Settings, ThemeChoice};
use crate::dialogs::{self, add_files, add_shortcut, save};
use crate::i18n::{Text, msg, s, t};
use crate::preview::{self, PreviewState};
use crate::session::Session;

/// The nine screens, in the sidebar's order.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Screen {
	/// S1.
	Start,
	/// S2.
	Appearance,
	/// S3.
	Wallpapers,
	/// S4.
	Apps,
	/// S5.
	Trim,
	/// S6.
	Branding,
	/// S7 (WP-RMX-11).
	Licences,
	/// S8 (WP-RMX-11).
	Build,
	/// S9 (WP-RMX-11).
	Result,
}

impl Screen {
	/// Every screen, in order.
	pub const ALL: [Screen; 9] = [
		Screen::Start,
		Screen::Appearance,
		Screen::Wallpapers,
		Screen::Apps,
		Screen::Trim,
		Screen::Branding,
		Screen::Licences,
		Screen::Build,
		Screen::Result,
	];

	/// Its place in the sidebar, from 0.
	pub fn index(self) -> usize {
		Screen::ALL
			.iter()
			.position(|screen| *screen == self)
			.unwrap_or(0)
	}

	/// The screen `Ctrl+number` goes to.
	pub fn from_number(number: usize) -> Option<Screen> {
		number
			.checked_sub(1)
			.and_then(|index| Screen::ALL.get(index))
			.copied()
	}

	/// The word a command line uses for it (`--screen`).
	pub fn word(self) -> &'static str {
		match self {
			Screen::Start => "start",
			Screen::Appearance => "appearance",
			Screen::Wallpapers => "wallpapers",
			Screen::Apps => "apps",
			Screen::Trim => "trim",
			Screen::Branding => "branding",
			Screen::Licences => "licences",
			Screen::Build => "build",
			Screen::Result => "result",
		}
	}

	/// The screen a word names.
	pub fn from_word(word: &str) -> Option<Screen> {
		Screen::ALL
			.iter()
			.find(|screen| screen.word() == word)
			.copied()
	}

	/// The catalogue name.
	pub fn name(self) -> crate::i18n::Key {
		match self {
			Screen::Start => msg::NAV_START,
			Screen::Appearance => msg::NAV_APPEARANCE,
			Screen::Wallpapers => msg::NAV_WALLPAPERS,
			Screen::Apps => msg::NAV_APPS,
			Screen::Trim => msg::NAV_TRIM,
			Screen::Branding => msg::NAV_BRANDING,
			Screen::Licences => msg::NAV_LICENCES,
			Screen::Build => msg::NAV_BUILD,
			Screen::Result => msg::NAV_RESULT,
		}
	}
}

/// A refusal or a failure, in the words of the error catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
	/// The short title.
	pub title: String,
	/// What to do.
	pub what: String,
}

impl Failure {
	/// The words for a model error: the catalogue's title and "what to do" for its code, else its own text.
	pub fn of(error: &ModelError) -> Failure {
		match remix_events::catalogue::lookup(error.code()) {
			Some(entry) => Failure {
				title: entry.title.clone(),
				what: remix_events::catalogue::render(
					&entry.what_to_do,
					&crate::plain::plain_args(error.code(), error.args()),
				),
			},
			None => Failure {
				title: error.code().to_string(),
				what: error.to_string(),
			},
		}
	}

	/// The failure as one line.
	pub fn line(&self) -> String {
		t(msg::COMMON_ERROR_EDIT)
			.arg("title", &self.title)
			.arg("what", &self.what)
			.resolve()
	}
}

/// The words of a notice, kept as the message and its arguments so they are resolved in the locale showing when the bar
/// is drawn, not the one showing when the notice was made.
#[derive(Clone, Debug)]
pub enum Words {
	/// A catalogue message with its arguments.
	Text(Text),
	/// A refusal in the error catalogue's words.
	Failure(Failure),
}

impl Words {
	/// The words in the active locale.
	pub fn resolve(&self) -> String {
		match self {
			Words::Text(text) => text.resolve(),
			Words::Failure(failure) => failure.line(),
		}
	}
}

/// What the notice bar says.
#[derive(Clone, Debug)]
pub struct Notice {
	/// The words.
	pub text: Words,
	/// Whether it is an error (an icon and a word, never colour alone).
	pub error: bool,
}

/// The two lists of S5's checklists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrimList {
	/// `trim.remove`: groups left off on top of the profile.
	Remove,
	/// `trim.keep`: groups the profile leaves off that this remix keeps.
	Keep,
}

impl TrimList {
	/// The recipe key.
	pub const fn key(self) -> &'static str {
		match self {
			TrimList::Remove => "trim.remove",
			TrimList::Keep => "trim.keep",
		}
	}
}

/// What is wrong with the form that makes a new remix, shown beside the Create button and on the field at fault.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StartProblem {
	/// The name is empty.
	Name,
	/// No folder was chosen.
	Folder,
	/// No base disc was chosen.
	Base,
}

impl StartProblem {
	/// The focus region of the row at fault.
	pub const fn region(self) -> &'static str {
		match self {
			StartProblem::Name => "start-name",
			StartProblem::Folder => "start-folder",
			StartProblem::Base => "start-base",
		}
	}

	/// What to tell the person.
	pub const fn words(self) -> crate::i18n::Key {
		match self {
			StartProblem::Name => msg::START_ERROR_NAME,
			StartProblem::Folder => msg::START_ERROR_FOLDER,
			StartProblem::Base => msg::START_BASE_NEEDED,
		}
	}
}

/// Everything that happens.
#[derive(Clone, Debug)]
pub enum Msg {
	/// Nothing: a control whose job is to be looked at.
	Noop,
	/// Show a screen.
	Go(Screen),
	/// A menu opened, moved or closed.
	Menu(MenuEvent),
	/// Show or hide the menu bar.
	MenuBar(bool),
	/// Close the window, asking first when something typed is not saved.
	Quit,
	/// Keep what was typed (`Ctrl+S`).
	Save,
	/// D7 was answered.
	SaveAnswered(save::Answer),
	/// Take back the last edit.
	Undo,
	/// Put back the edit Undo took.
	Redo,
	/// Open or close the drop-down called this.
	DropdownOpen(&'static str, bool),
	/// Set a recipe key (a radio, a drop-down or a check box).
	Set(&'static str, String),
	/// Unset a recipe key.
	Unset(&'static str),
	/// A text field's draft changed.
	Draft(&'static str, String),
	/// A text field was submitted.
	Commit(&'static str),
	/// Dismiss the notice bar.
	Dismiss,
	// Start.
	/// A pattern card was chosen.
	PickPattern(usize),
	/// The new remix's name changed.
	NewName(String),
	/// The new remix's folder changed.
	NewFolder(String),
	/// Open the folder chooser for the new remix.
	ChooseNewFolder,
	/// The chooser answered.
	NewFolderChosen(Option<PathBuf>),
	/// Make the remix.
	Create,
	/// The folder was made (or why not).
	Created(Result<PathBuf, Failure>),
	/// Open the folder chooser for a remix to open.
	OpenFolder,
	/// Open this remix folder.
	Open(PathBuf),
	/// Open recent remix number n.
	OpenRecent(usize),
	/// Open the base disc chooser.
	ChooseBase,
	/// A base disc was chosen.
	BaseChosen(Option<PathBuf>),
	// Wallpapers.
	/// Open the wallpaper chooser.
	AddWallpaper,
	/// A wallpaper file was chosen.
	WallpaperChosen(Option<PathBuf>),
	/// Remove the named entry.
	RemoveItem(ItemKind, String),
	/// Toggle a stock shortcut in the removal list.
	StockLink(&'static str, bool),
	// System trim.
	/// A trim profile was chosen.
	TrimProfile(String),
	/// A group was ticked or cleared in the list called this.
	TrimGroup(TrimList, String, bool),
	// Apps and files.
	/// Show a tab of S4.
	AppsTab(usize),
	/// Open D1 for files.
	OpenAddFiles,
	/// Open the folder chooser for D1's folder form.
	AddFolder,
	/// A folder to add was chosen.
	FolderToAdd(Option<PathBuf>),
	/// D1 was answered.
	FilesAnswered(Option<add_files::Request>),
	/// Open D3.
	OpenAddShortcut,
	/// D3 was answered.
	ShortcutAnswered(Option<add_shortcut::Request>),
	/// Add the program the two startup fields describe.
	AddStartup,
	// Dialogs.
	/// Open Preferences.
	OpenPreferences,
	/// Preferences was answered.
	PreferencesAnswered(Option<Settings>),
	/// Open the commands window.
	ShowCommands,
	/// Open the keyboard shortcuts window.
	ShowShortcuts,
	/// Open the About window.
	ShowAbout,
	/// `Ctrl+F`: put the person at the current list's filter.
	FindInList,
	// Preview.
	/// A preview came back for this request.
	Preview(u64, Result<crate::widgets::image::Picture, String>),
	/// The pattern cards' desktop pictures were drawn, by pattern id.
	PatternArt(Vec<(String, crate::widgets::image::Picture)>),
	// S7, licences and sources.
	/// Show a tab of S7.
	LicTab(usize),
	/// Read S7's data again.
	LicRefresh,
	/// Open the licence package folder.
	OpenPackage,
	/// Package (or stop packaging) the source with this id.
	PackageSource(String, bool),
	/// Package every source that can be.
	IncludeAll,
	/// Ask before fetching the chosen sources (D6).
	AskFetch,
	/// D6 was answered.
	FetchAnswered(bool),
	/// Cancel the fetch.
	CancelFetch,
	/// Declare this file's component (D1).
	Declare(String),
	// S8, check and build.
	/// Run `remix check`.
	Check,
	/// The check found the remix needs preparing, and is doing it (run number n).
	Preparing(u64),
	/// `remix check` answered.
	Checked(u64, Result<crate::report::CheckReport, String>),
	/// Start a build, with the test boot or without.
	StartBuild(bool),
	/// D2 was answered.
	DownloadAnswered(bool),
	/// The child started.
	RunStarted(u64, crate::child::ChildHandle),
	/// A batch of events from run number n, with the time since it started.
	RunBatch(u64, Vec<remix_events::Event>, std::time::Duration),
	/// A clock tick of run number n.
	RunTick(u64, std::time::Duration),
	/// The child ended.
	RunEnded(u64, Option<i32>, std::time::Duration),
	/// A test-boot picture was loaded for run number n.
	Shot(u64, Option<crate::widgets::image::Picture>),
	/// Ask before cancelling (D4).
	AskCancel,
	/// D4 was answered.
	CancelAnswered(bool),
	/// The grace period after Cancel is over for run number n.
	CancelGrace(u64),
	/// Choose what the log shows (0 all, 1 warnings, 2 errors).
	LogFilter(usize),
	/// The log started or stopped following its tail.
	LogFollow(bool),
	/// Copy the log.
	CopyLog,
	/// Open the build log file.
	OpenLogFile,
	/// D5 was answered.
	ErrorAnswered(crate::dialogs::error::Answer),
	// S9, result.
	/// Show or hide the list of changes.
	ShowChanges(bool),
	/// Copy this text.
	CopyText(String),
	/// Open the `out/` folder.
	OpenOut,
	/// Open the folder of test-boot pictures.
	OpenPictures,
	/// Check again and build again.
	BuildAgain,
}

/// The app.
pub struct RemixBuilder {
	pub(crate) settings: Settings,
	pub(crate) session: Option<Session>,
	pub(crate) screen: Screen,
	pub(crate) menus: MenuState,
	pub(crate) menu_bar: bool,
	pub(crate) appearance: Appearance,
	pub(crate) theme: ThemeId,
	/// The theme choice in force: the saved one, or `--theme` for this run.
	pub(crate) choice: ThemeChoice,
	pub(crate) shell: Arc<OnceLock<Arc<ShellProxy>>>,
	pub(crate) notice: Option<Notice>,
	pub(crate) drafts: BTreeMap<&'static str, String>,
	pub(crate) open_dropdown: Option<&'static str>,
	/// How many times the person has moved to another screen: the page's scroll view is keyed by it, so every screen opens at its top.
	pub(crate) page_visits: u32,
	/// The window's logical width, kept so a table that does not fit stacks each row.
	pub(crate) width: f32,
	pub(crate) patterns: Vec<Pattern>,
	/// The desktop picture of each pattern's card, by pattern id; a card without one shows a neutral placeholder.
	pub(crate) pattern_art: std::collections::HashMap<String, crate::widgets::image::Picture>,
	pub(crate) pattern: usize,
	pub(crate) new_name: String,
	pub(crate) new_folder: String,
	folder_edited: bool,
	pub(crate) creating: bool,
	/// What is wrong with the new-remix form, after Create was pressed.
	pub(crate) start_problem: Option<StartProblem>,
	pub(crate) apps_tab: usize,
	pub(crate) preview: PreviewState,
	inline_preview: bool,
	/// The cards' pictures were asked for.
	pattern_art_asked: bool,
	persist: bool,
	pub(crate) lic_tab: usize,
	pub(crate) lic: Option<crate::licdata::LicData>,
	pub(crate) fetch: Option<crate::run::BuildRun>,
	pub(crate) check: Option<crate::report::CheckReport>,
	pub(crate) checking: bool,
	/// The check is getting the remix ready (writing what a build needs) before it looks again.
	pub(crate) preparing: bool,
	pub(crate) check_error: Option<String>,
	pub(crate) check_gen: u64,
	pub(crate) run: Option<crate::run::BuildRun>,
	pub(crate) next_run: u64,
	pub(crate) shot: Option<crate::widgets::image::Picture>,
	pub(crate) receipt: Option<crate::report::Receipt>,
	pub(crate) shots: Vec<crate::widgets::image::Picture>,
	pub(crate) show_changes: bool,
	pub(crate) result_stale: bool,
	pub(crate) pending_boot: Option<bool>,
	pub(crate) declaring: Option<String>,
	pub(crate) error_shown: bool,
}

/// The draft key of the start-at-logon name field (not a recipe key).
pub const STARTUP_NAME: &str = "startup.name";
/// The draft key of the start-at-logon command field (not a recipe key).
pub const STARTUP_COMMAND: &str = "startup.command";

fn is_form_draft(key: &str) -> bool {
	key.starts_with("startup.")
}

/// The theme a choice names while the desktop has not said whether it is light or dark.
pub fn theme_id(choice: ThemeChoice) -> ThemeId {
	resolved_theme(choice, None)
}

/// The theme a choice names: "Follow the system" is the desktop's scheme when the desktop reports one, and dark when it does not.
pub fn resolved_theme(choice: ThemeChoice, desktop: Option<Scheme>) -> ThemeId {
	match choice {
		ThemeChoice::Light => ThemeId::AfterglowLight,
		ThemeChoice::Dark => ThemeId::Afterglow,
		ThemeChoice::System => desktop.map_or(ThemeId::Afterglow, ThemeId::for_system),
	}
}

/// What the window's runtime is asked to do for a choice.
pub fn theme_request(choice: ThemeChoice) -> ThemeRequest {
	match choice {
		ThemeChoice::System => ThemeRequest::System,
		other => ThemeRequest::Fixed(resolved_theme(other, None)),
	}
}

fn home() -> PathBuf {
	std::env::var_os("HOME")
		.or_else(|| std::env::var_os("USERPROFILE"))
		.map(PathBuf::from)
		.unwrap_or_default()
}

/// The folder a new remix goes in unless the person chooses another: `Remix Builder` in their documents folder (the desktop's
/// own `XDG_DOCUMENTS_DIR`, else `Documents` in the home folder), where they will look for it, and not a folder of its own in
/// the home folder.
pub(crate) fn remixes_folder() -> PathBuf {
	std::env::var_os("XDG_DOCUMENTS_DIR")
		.map(PathBuf::from)
		.filter(|path| path.is_absolute())
		.unwrap_or_else(|| home().join("Documents"))
		.join("Remix Builder")
}

fn slug(name: &str) -> String {
	let slug: String = name
		.trim()
		.chars()
		.map(|c| {
			if c.is_alphanumeric() {
				c.to_ascii_lowercase()
			} else {
				'-'
			}
		})
		.collect();
	slug.split('-')
		.filter(|part| !part.is_empty())
		.collect::<Vec<_>>()
		.join("-")
}

impl RemixBuilder {
	/// An app with these settings and no remix open. `persist` says whether settings are written to disc.
	pub fn new(settings: Settings, persist: bool) -> RemixBuilder {
		let theme = theme_id(settings.theme);
		RemixBuilder {
			choice: settings.theme,
			settings,
			session: None,
			screen: Screen::Start,
			menus: MenuState::new(),
			menu_bar: false,
			appearance: Appearance::default(),
			theme,
			shell: Arc::new(OnceLock::new()),
			notice: None,
			drafts: BTreeMap::new(),
			open_dropdown: None,
			page_visits: 0,
			width: crate::frame::DEFAULT_WIDTH,
			patterns: remix_model::patterns::all(),
			pattern_art: std::collections::HashMap::new(),
			pattern: 0,
			new_name: String::new(),
			new_folder: String::new(),
			folder_edited: false,
			creating: false,
			start_problem: None,
			apps_tab: 0,
			preview: PreviewState::default(),
			inline_preview: false,
			pattern_art_asked: false,
			persist,
			lic_tab: 0,
			lic: None,
			fetch: None,
			check: None,
			checking: false,
			preparing: false,
			check_error: None,
			check_gen: 0,
			run: None,
			next_run: 0,
			shot: None,
			receipt: None,
			shots: Vec::new(),
			show_changes: false,
			result_stale: false,
			pending_boot: None,
			declaring: None,
			error_shown: false,
		}
	}

	/// Draws previews on the calling thread, so a test sees them without waiting.
	pub fn with_inline_preview(mut self) -> RemixBuilder {
		self.inline_preview = true;
		self.pattern_art = crate::art::previews::pattern_pictures(&self.patterns)
			.into_iter()
			.collect();
		self
	}

	/// Opens an already opened remix, for a test that picks the schema.
	pub fn with_session(mut self, session: Session) -> RemixBuilder {
		if self.inline_preview {
			self.preview.picture = preview::draw(&preview::spec_for(&session)).ok();
		}
		self.session = Some(session);
		self
	}

	/// Uses `choice` as the theme for this run, without changing the saved setting.
	pub fn with_theme_choice(mut self, choice: ThemeChoice) -> RemixBuilder {
		self.choice = choice;
		self.theme = resolved_theme(choice, self.appearance.scheme);
		self
	}

	/// Starts on `screen`.
	pub fn on_screen(mut self, screen: Screen) -> RemixBuilder {
		self.screen = screen;
		self.refresh_screen();
		self
	}

	/// Opens `dir` before the first frame. A failure is the notice bar's.
	pub fn with_folder(mut self, dir: &Path) -> RemixBuilder {
		let _ = self.open_folder(dir);
		self.refresh_screen();
		self
	}

	/// The place the shell hands its proxy to once the window exists, so the app can open dialog windows.
	pub fn shell_slot(&self) -> Arc<OnceLock<Arc<ShellProxy>>> {
		Arc::clone(&self.shell)
	}

	/// The screen showing.
	pub fn screen(&self) -> Screen {
		self.screen
	}

	/// What `remix check` last said, if it has.
	pub fn check_report(&self) -> Option<&crate::report::CheckReport> {
		self.check.as_ref()
	}

	/// Whether `remix check` is running (or getting the remix ready for it).
	pub fn is_checking(&self) -> bool {
		self.checking
	}

	/// What is wrong with the new-remix form, after Create was pressed.
	pub fn start_problem(&self) -> Option<StartProblem> {
		self.start_problem
	}

	/// The patterns the cards offer.
	pub fn patterns(&self) -> &[Pattern] {
		&self.patterns
	}

	/// The card chosen.
	pub fn pattern_index(&self) -> usize {
		self.pattern
	}

	/// Whether the build screen's log filter is open.
	pub fn filter_open(&self) -> bool {
		self.open_dropdown == Some("log-filter")
	}

	/// The open remix's session.
	pub fn session(&self) -> Option<&Session> {
		self.session.as_ref()
	}

	/// The notice bar's words.
	pub fn notice(&self) -> Option<&Notice> {
		self.notice.as_ref()
	}

	/// The settings.
	pub fn settings(&self) -> &Settings {
		&self.settings
	}

	/// The theme in force.
	pub fn theme(&self) -> ThemeId {
		self.theme
	}

	/// The preview's state.
	pub fn preview(&self) -> &PreviewState {
		&self.preview
	}

	/// Whether a draft in a text field has not been committed.
	pub fn has_unsaved(&self) -> bool {
		self.session.as_ref().is_some_and(|session| {
			self.drafts.iter().any(|(key, draft)| {
				!is_form_draft(key) && draft != &self.committed_text(session, key)
			})
		})
	}

	/// What the recipe holds for a text field (the boot menu names are the part inside the brackets).
	pub(crate) fn committed_text(&self, session: &Session, key: &str) -> String {
		let value = session.string(key);
		if key.starts_with("boot.") {
			return boot_inner(&value);
		}
		value
	}

	fn save_settings(&self) {
		if self.persist {
			self.settings.save();
		}
	}

	fn open_folder(&mut self, dir: &Path) -> bool {
		match Session::open(dir) {
			Ok(session) => {
				let name = session.title();
				self.settings
					.remember(&name, &session.root().to_string_lossy());
				self.save_settings();
				self.session = Some(session);
				self.reset_build();
				self.drafts.clear();
				if self.inline_preview {
					let spec = preview::spec_for(self.session.as_ref().expect("just set"));
					self.preview.picture = preview::draw(&spec).ok();
				}
				self.notice = Some(Notice {
					text: Words::Text(t(msg::START_OPENED).arg("name", &name)),
					error: false,
				});
				self.screen = Screen::Appearance;
				true
			}
			Err(error) => {
				self.notice = Some(Notice {
					text: Words::Failure(Failure::of(&error)),
					error: true,
				});
				false
			}
		}
	}

	/// Commits every text draft that differs from the recipe.
	pub(crate) fn flush_drafts(&mut self) {
		let drafts: Vec<(&'static str, String)> = self
			.drafts
			.iter()
			.filter(|(key, _)| !is_form_draft(key))
			.map(|(k, v)| (*k, v.clone()))
			.collect();
		for (key, draft) in drafts {
			self.commit(key, &draft);
		}
	}

	fn commit(&mut self, key: &'static str, draft: &str) {
		let Some(session) = self.session.as_ref() else {
			return;
		};
		if draft == self.committed_text(session, key) {
			self.drafts.remove(key);
			return;
		}
		// A remix with no title would be called by its folder's name; say so and keep the title it has.
		if key == "remix.title" && draft.trim().is_empty() {
			self.drafts.remove(key);
			self.notice = Some(Notice {
				text: Words::Text(t(msg::BRANDING_TITLE_NEEDED)),
				error: true,
			});
			return;
		}
		let value = if key.starts_with("boot.") {
			if draft.is_empty() {
				String::new()
			} else {
				format!("ReactOS ({draft})")
			}
		} else {
			draft.to_string()
		};
		let result = if value.is_empty() && key.starts_with("boot.") {
			self.session.as_mut().map(|session| session.unset(key))
		} else {
			self.session
				.as_mut()
				.map(|session| session.set(key, &value))
		};
		self.finish(result.unwrap_or(Ok(())), Some(key));
	}

	/// Records an edit's result: a failure becomes the notice bar, a success clears it.
	fn finish(&mut self, result: Result<(), ModelError>, key: Option<&'static str>) -> bool {
		match result {
			Ok(()) => {
				if let Some(key) = key {
					self.drafts.remove(key);
				}
				self.notice = None;
				// What was checked is no longer what the remix says; the build screen checks again when it opens.
				if !self.checking {
					self.check = None;
				}
				if let Some(run) = self.run.as_mut()
					&& run.running()
				{
					run.stale = true;
				}
				if self.receipt.is_some() {
					self.result_stale = true;
				}
				true
			}
			Err(error) => {
				self.notice = Some(Notice {
					text: Words::Failure(Failure::of(&error)),
					error: true,
				});
				false
			}
		}
	}

	fn base_disc(&self) -> Option<PathBuf> {
		self.settings.base_disc.as_ref().map(PathBuf::from)
	}

	/// The work folder: the setting, `$REMIX_WORK`, or `~/.cache/remix-builder`.
	pub fn work_folder(&self) -> PathBuf {
		self.settings
			.work_folder
			.as_ref()
			.filter(|folder| !folder.is_empty())
			.map(PathBuf::from)
			.or_else(|| std::env::var_os("REMIX_WORK").map(PathBuf::from))
			.unwrap_or_else(|| home().join(".cache").join("remix-builder"))
	}

	pub(crate) fn safety(&self, iso: &Path) -> SafetyContext {
		SafetyContext {
			home: Some(home()),
			work: self.work_folder(),
			repository: None,
			base_isos: vec![iso.to_path_buf()],
		}
	}

	/// Asks for a new preview, or draws it now when it is inline.
	fn request_preview(&mut self) -> Task<Msg> {
		let Some(session) = self.session.as_ref() else {
			return Task::none();
		};
		let spec = preview::spec_for(session);
		self.preview.generation += 1;
		let generation = self.preview.generation;
		if self.inline_preview {
			let result = preview::draw(&spec);
			return Task::done(Msg::Preview(generation, result));
		}
		self.preview.pending = true;
		Task::spawn(move |proxy| {
			proxy.send(Msg::Preview(generation, preview::draw(&spec)));
		})
	}

	fn pick(&self, request: FileDialogRequest, done: fn(Option<PathBuf>) -> Msg) -> Task<Msg> {
		Task::spawn(move |proxy| {
			pick_in_background(request, move |path| {
				proxy.send(done(path));
			});
		})
	}

	/// Opens a screen, committing the drafts of the one it leaves.
	fn go(&mut self, screen: Screen) -> Task<Msg> {
		self.flush_drafts();
		self.open_dropdown = None;
		if self.screen != screen {
			self.page_visits = self.page_visits.wrapping_add(1);
		}
		self.screen = screen;
		let entered = self.entered(screen);
		if matches!(screen, Screen::Appearance | Screen::Wallpapers)
			&& self.preview.picture.is_none()
		{
			return self.request_preview().and(entered);
		}
		entered
	}

	/// Runs an edit of the open remix and refreshes what depends on it.
	pub(crate) fn edit(
		&mut self,
		change: impl FnOnce(&mut Session) -> Result<(), ModelError>,
	) -> Task<Msg> {
		self.flush_drafts();
		let Some(session) = self.session.as_mut() else {
			return Task::none();
		};
		let result = change(session);
		if self.finish(result, None) {
			self.request_preview()
		} else {
			Task::none()
		}
	}

	fn add_files_to(&mut self, request: add_files::Request) -> Task<Msg> {
		self.edit(move |session| {
			let component = match &request.declared {
				add_files::Declared::None => None,
				add_files::Declared::Existing(id) => Some(id.clone()),
				add_files::Declared::New(new) => {
					session.add_component(ComponentSpec {
						id: new.id.clone(),
						name: Some(new.name.clone()),
						licence: Some(new.licence.clone()).filter(|text| !text.is_empty()),
						copyright: Some(new.copyright.clone()).filter(|text| !text.is_empty()),
						licence_file: new.licence_file.clone(),
						source: new.source.clone(),
						..ComponentSpec::default()
					})?;
					Some(new.id.clone())
				}
			};
			for (source, destination) in &request.destinations() {
				session.add_file(source, destination, component.as_deref())?;
			}
			Ok(())
		})
	}
}

/// The part of a boot menu name inside its brackets: `ReactOS (Sunset)` is `Sunset`.
pub fn boot_inner(value: &str) -> String {
	value
		.strip_prefix("ReactOS (")
		.and_then(|rest| rest.strip_suffix(')'))
		.unwrap_or(value)
		.to_string()
}

/// The name a wallpaper gets from a file: its stem, cut to 31 characters.
pub fn wallpaper_name(path: &Path) -> String {
	path.file_stem()
		.map(|stem| stem.to_string_lossy().chars().take(31).collect())
		.unwrap_or_default()
}

/// Every file under `dir` with the path inside it, in a stable order (at most 500).
pub fn files_under(dir: &Path) -> Vec<(PathBuf, String)> {
	fn walk(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, String)>) {
		let Ok(entries) = std::fs::read_dir(dir) else {
			return;
		};
		let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
		entries.sort_by_key(|entry| entry.file_name());
		for entry in entries {
			if out.len() >= 500 {
				return;
			}
			let path = entry.path();
			if path.is_dir() {
				walk(root, &path, out);
			} else if let Ok(relative) = path.strip_prefix(root) {
				out.push((path.clone(), relative.to_string_lossy().replace('/', "\\")));
			}
		}
	}
	let mut out = Vec::new();
	walk(dir, dir, &mut out);
	out
}

impl App for RemixBuilder {
	type Msg = Msg;

	fn update(&mut self, message: Msg) -> Task<Msg> {
		match message {
			Msg::Noop => {}
			Msg::Go(screen) => return self.go(screen),
			Msg::Menu(event) => self.menus.apply(event),
			Msg::MenuBar(on) => self.menu_bar = on,
			Msg::Quit => {
				if self.has_unsaved() {
					return dialogs::open_save(self);
				}
				return Task::command(Command::Quit);
			}
			Msg::Save => {
				self.flush_drafts();
				return self.request_preview();
			}
			Msg::SaveAnswered(answer) => match answer {
				save::Answer::Save => {
					self.flush_drafts();
					if !self.has_unsaved() {
						return Task::command(Command::Quit);
					}
				}
				save::Answer::Discard => {
					self.drafts.clear();
					return Task::command(Command::Quit);
				}
				save::Answer::Cancel => {}
			},
			Msg::Undo => {
				self.flush_drafts();
				if let Some(session) = self.session.as_mut() {
					let result = session.undo().map(|_| ());
					self.drafts.clear();
					if self.finish(result, None) {
						return self.request_preview();
					}
				}
			}
			Msg::Redo => {
				self.flush_drafts();
				if let Some(session) = self.session.as_mut() {
					let result = session.redo().map(|_| ());
					self.drafts.clear();
					if self.finish(result, None) {
						return self.request_preview();
					}
				}
			}
			Msg::DropdownOpen(id, open) => self.open_dropdown = open.then_some(id),
			Msg::Set(key, value) => {
				self.open_dropdown = None;
				self.drafts.remove(key);
				return self.edit(|session| {
					// The recipe refuses "whose desktop" without the box ticked, so unticking drops it too.
					if key == "desktop.hide_icons"
						&& value == "false"
						&& session.is_set("desktop.hide_icons_for")
					{
						session.unset("desktop.hide_icons_for")?;
					}
					session.set(key, &value)
				});
			}
			Msg::Unset(key) => {
				self.open_dropdown = None;
				return self.edit(|session| session.unset(key));
			}
			Msg::Draft(key, text) => {
				self.drafts.insert(key, text);
			}
			Msg::Commit(key) => {
				if let Some(draft) = self.drafts.get(key).cloned() {
					self.commit(key, &draft);
					return self.request_preview();
				}
			}
			Msg::Dismiss => self.notice = None,
			Msg::PickPattern(index) => self.pattern = index,
			Msg::NewName(name) => {
				if !self.folder_edited {
					let folder = remixes_folder().join(slug(&name));
					self.new_folder = if slug(&name).is_empty() {
						String::new()
					} else {
						folder.to_string_lossy().to_string()
					};
				}
				self.new_name = name;
				if self.start_problem == Some(StartProblem::Name) {
					self.start_problem = None;
				}
			}
			Msg::NewFolder(folder) => {
				self.folder_edited = true;
				self.new_folder = folder;
				if self.start_problem == Some(StartProblem::Folder) {
					self.start_problem = None;
				}
			}
			Msg::ChooseNewFolder => {
				return self.pick(choosers::folder(s(msg::START_CHOOSE)), Msg::NewFolderChosen);
			}
			Msg::NewFolderChosen(path) => {
				if let Some(path) = path {
					self.folder_edited = true;
					self.new_folder = path.to_string_lossy().to_string();
					if self.start_problem == Some(StartProblem::Folder) {
						self.start_problem = None;
					}
				}
			}
			Msg::Create => return self.create(),
			Msg::Created(result) => {
				self.creating = false;
				match result {
					Ok(path) => {
						if self.open_folder(&path) {
							self.notice = Some(Notice {
								text: Words::Text(
									t(msg::START_CREATED).arg(
										"name",
										self.session
											.as_ref()
											.map(Session::title)
											.unwrap_or_default(),
									),
								),
								error: false,
							});
							self.preview = PreviewState::default();
							return self.request_preview();
						}
					}
					Err(failure) => {
						self.notice = Some(Notice {
							text: Words::Failure(failure),
							error: true,
						})
					}
				}
			}
			Msg::OpenFolder => {
				return self.pick(choosers::folder(s(msg::MENU_OPEN)), |path| match path {
					Some(path) => Msg::Open(path),
					None => Msg::Noop,
				});
			}
			Msg::Open(path) => {
				self.flush_drafts();
				if self.open_folder(&path) {
					self.preview = PreviewState::default();
					return self.request_preview();
				}
			}
			Msg::OpenRecent(index) => {
				if let Some(recent) = self.settings.recent.get(index).cloned() {
					return self.update(Msg::Open(PathBuf::from(recent.path)));
				}
			}
			Msg::ChooseBase => {
				return self.pick(choosers::disc(s(msg::START_BASE_CHANGE)), Msg::BaseChosen);
			}
			Msg::BaseChosen(path) => {
				if let Some(path) = path {
					self.settings.base_disc = Some(path.to_string_lossy().to_string());
					self.save_settings();
					if self.start_problem == Some(StartProblem::Base) {
						self.start_problem = None;
					}
				}
			}
			Msg::AddWallpaper => {
				return self.pick(
					choosers::wallpaper(s(msg::WALLPAPERS_PICK_TITLE)),
					Msg::WallpaperChosen,
				);
			}
			Msg::WallpaperChosen(path) => {
				if let Some(path) = path {
					return self.add_wallpaper(&path);
				}
			}
			Msg::RemoveItem(kind, name) => {
				return self.edit(|session| session.remove(kind, &name));
			}
			Msg::StockLink(link, on) => {
				return self.edit(|session| {
					let mut links = session.list("desktop.remove_links");
					links.retain(|existing| existing != link);
					if on {
						links.push(link.to_string());
					}
					if links.is_empty() {
						session.unset("desktop.remove_links")
					} else {
						session.set("desktop.remove_links", &links.join(","))
					}
				});
			}
			Msg::TrimProfile(profile) => {
				return self.edit(|session| {
					// `keep` names groups the profile takes off; a profile that does not take them off refuses it
					// (`key.invalid`), so the groups it no longer takes off leave the list first.
					let wanted = session.trim_data().profile_groups(&profile);
					let keep = session.list("trim.keep");
					let still: Vec<String> = keep
						.iter()
						.filter(|id| wanted.iter().any(|group| group.id == **id))
						.cloned()
						.collect();
					if still.len() != keep.len() {
						session.set_list("trim.keep", &still)?;
					}
					session.set("trim.profile", &profile)
				});
			}
			Msg::TrimGroup(list, id, on) => {
				let key = list.key();
				return self.edit(|session| {
					let mut ids = session.list(key);
					ids.retain(|existing| *existing != id);
					if on {
						ids.push(id.clone());
					}
					session.set_list(key, &ids)
				});
			}
			Msg::AppsTab(tab) => self.apps_tab = tab,
			Msg::OpenAddFiles => return self.open_add_files(),
			Msg::AddFolder => {
				return self.pick(choosers::folder(s(msg::APPS_PICK_FOLDER)), Msg::FolderToAdd);
			}
			Msg::FolderToAdd(path) => {
				if let Some(path) = path {
					let name = path
						.file_name()
						.map(|n| n.to_string_lossy().to_string())
						.unwrap_or_default();
					let files = files_under(&path);
					let request = add_files::Request {
						files: files.iter().map(|(source, _)| source.clone()).collect(),
						folder: name,
						relative: files.into_iter().map(|(_, relative)| relative).collect(),
						declared: add_files::Declared::None,
					};
					return self.add_files_to(request);
				}
			}
			Msg::FilesAnswered(request) => {
				if let Some(key) = self.declaring.take() {
					return self.declare_answered(key, request);
				}
				if let Some(request) = request {
					return self.add_files_to(request);
				}
			}
			Msg::OpenAddShortcut => return self.open_add_shortcut(),
			Msg::ShortcutAnswered(request) => {
				if let Some(request) = request {
					return self.edit(|session| {
						session.add_shortcut(ShortcutSpec {
							name: request.name,
							target: request.target,
							arguments: request.arguments,
							icon: request.icon,
							working_dir: request.start_in,
						})
					});
				}
			}
			Msg::AddStartup => {
				let name = self.drafts.get(STARTUP_NAME).cloned().unwrap_or_default();
				let command = self
					.drafts
					.get(STARTUP_COMMAND)
					.cloned()
					.unwrap_or_default();
				if name.trim().is_empty() || command.trim().is_empty() {
					return Task::none();
				}
				self.drafts.remove(STARTUP_NAME);
				self.drafts.remove(STARTUP_COMMAND);
				return self.edit(|session| session.add_startup(name.trim(), command.trim()));
			}
			Msg::OpenPreferences => return self.open_preferences(),
			Msg::PreferencesAnswered(settings) => {
				if let Some(settings) = settings {
					let keep = std::mem::take(&mut self.settings.recent);
					self.settings = Settings {
						recent: keep,
						..settings
					};
					self.choice = self.settings.theme;
					self.theme = resolved_theme(self.choice, self.appearance.scheme);
					self.save_settings();
					return Task::command(Command::set_theme(theme_request(self.choice)));
				}
			}
			Msg::ShowCommands => return self.open_commands(),
			Msg::ShowShortcuts => return self.open_shortcuts(),
			Msg::ShowAbout => return self.open_about(),
			Msg::FindInList => {
				// The log's filter is the one list filter there is (the log has no find yet): `Ctrl+F` opens it on
				// the build screen once a run has made a log.
				if self.screen == Screen::Build && self.run.is_some() {
					self.open_dropdown = Some("log-filter");
				}
			}
			Msg::LicTab(_)
			| Msg::LicRefresh
			| Msg::OpenPackage
			| Msg::PackageSource(..)
			| Msg::IncludeAll
			| Msg::AskFetch
			| Msg::FetchAnswered(_)
			| Msg::CancelFetch
			| Msg::Declare(_)
			| Msg::Check
			| Msg::Preparing(_)
			| Msg::Checked(..)
			| Msg::StartBuild(_)
			| Msg::DownloadAnswered(_)
			| Msg::RunStarted(..)
			| Msg::RunBatch(..)
			| Msg::RunTick(..)
			| Msg::RunEnded(..)
			| Msg::Shot(..)
			| Msg::AskCancel
			| Msg::CancelAnswered(_)
			| Msg::CancelGrace(_)
			| Msg::LogFilter(_)
			| Msg::LogFollow(_)
			| Msg::CopyLog
			| Msg::OpenLogFile
			| Msg::ErrorAnswered(_)
			| Msg::ShowChanges(_)
			| Msg::CopyText(_)
			| Msg::OpenOut
			| Msg::OpenPictures
			| Msg::BuildAgain => return self.flow(message),
			Msg::PatternArt(pictures) => self.pattern_art.extend(pictures),
			Msg::Preview(generation, result) => {
				if generation == self.preview.generation {
					self.preview.pending = false;
					match result {
						Ok(picture) => {
							self.preview.picture = Some(picture);
							self.preview.error = None;
						}
						Err(reason) => self.preview.error = Some(reason),
					}
				}
			}
		}
		Task::none()
	}

	fn view(&self) -> Element<Msg> {
		self.window()
	}

	fn width_changed(&mut self, width: f32) -> bool {
		self.width = width;
		true
	}

	fn close_requested(&mut self) -> Option<Msg> {
		// Closing the window asks first only when something typed is not saved.
		self.has_unsaved().then_some(Msg::Quit)
	}

	fn title(&self) -> UiText {
		match &self.session {
			Some(session) => t(msg::APP_WINDOW_TITLE).arg("remix", session.title()).ui(),
			None => t(msg::APP_TITLE).ui(),
		}
	}

	fn appearance_changed(&mut self, appearance: &Appearance) -> Task<Msg> {
		self.appearance = appearance.clone();
		// The window follows the saved choice again: the shell's own "follow the desktop" would otherwise turn a
		// chosen dark theme light when the desktop is light.
		self.theme = resolved_theme(self.choice, appearance.scheme);
		let theme = Task::command(Command::set_theme(theme_request(self.choice)));
		self.appearance_work().and(theme)
	}
}

impl RemixBuilder {
	/// The work the first appearance report starts: the pattern pictures and the first preview.
	fn appearance_work(&mut self) -> Task<Msg> {
		// The same moment draws the pattern cards' pictures, off the UI thread, once.
		if self.pattern_art.is_empty() && !self.pattern_art_asked {
			self.pattern_art_asked = true;
			let patterns = self.patterns.clone();
			let draw = Task::spawn(move |proxy| {
				proxy.send(Msg::PatternArt(crate::art::previews::pattern_pictures(
					&patterns,
				)));
			});
			if self.session.is_some() && self.preview.picture.is_none() && !self.preview.pending {
				return self.request_preview().and(draw);
			}
			return draw;
		}
		// The shell reports the appearance once the window exists: the moment to draw the first preview, off the UI thread.
		if self.session.is_some() && self.preview.picture.is_none() && !self.preview.pending {
			return self.request_preview();
		}
		Task::none()
	}
}

impl RemixBuilder {
	fn create(&mut self) -> Task<Msg> {
		if self.creating {
			return Task::none();
		}
		let name = self.new_name.trim().to_string();
		let iso = self.base_disc();
		// The problem sits beside the Create button and on its field; focusing the row scrolls it into view. The disc
		// comes first because it is the first step on the page.
		let problem = if iso.is_none() {
			Some(StartProblem::Base)
		} else if name.is_empty() {
			Some(StartProblem::Name)
		} else if self.new_folder.trim().is_empty() {
			Some(StartProblem::Folder)
		} else {
			None
		};
		if let Some(problem) = problem {
			self.start_problem = Some(problem);
			self.notice = None;
			return Task::batch([
				Task::command(Command::focus_region(problem.region())),
				Task::command(Command::alert(UiText::data(t(problem.words()).resolve()))),
			]);
		}
		self.start_problem = None;
		let Some(iso) = iso else {
			return Task::none();
		};
		let Some(pattern) = self.patterns.get(self.pattern).cloned() else {
			return Task::none();
		};
		let dir = PathBuf::from(self.new_folder.trim());
		let safety = self.safety(&iso);
		self.creating = true;
		self.notice = None;
		Task::spawn(move |proxy| {
			let result = Session::create(&dir, &pattern, &iso, &name, &safety)
				.map(|session| session.root().to_path_buf())
				.map_err(|error| Failure::of(&error));
			proxy.send(Msg::Created(result));
		})
	}

	fn add_wallpaper(&mut self, path: &Path) -> Task<Msg> {
		let name = wallpaper_name(path);
		let path = path.to_path_buf();
		let Some(bmp) = self
			.session
			.as_ref()
			.and_then(|session| preview::wallpaper_bmp(session, &path))
		else {
			self.notice = Some(Notice {
				text: Words::Text(t(msg::WALLPAPERS_UNREADABLE)),
				error: true,
			});
			return Task::none();
		};
		let default = self
			.session
			.as_ref()
			.is_some_and(|session| session.entries("wallpapers.extra").is_empty());
		self.edit(move |session| session.add_wallpaper(&path, &bmp, &name, None, default))
	}

	pub(crate) fn open_add_files(&mut self) -> Task<Msg> {
		self.flush_drafts();
		let components: Vec<(String, String)> = self
			.session
			.as_ref()
			.map(|session| {
				session
					.entries("components")
					.into_iter()
					.map(|entry| {
						let id = entry.get("id").cloned().unwrap_or_default();
						let name = entry.get("name").cloned().unwrap_or_else(|| id.clone());
						(id, name)
					})
					.collect()
			})
			.unwrap_or_default();
		dialogs::open_add_files(self, components)
	}

	fn open_add_shortcut(&mut self) -> Task<Msg> {
		self.flush_drafts();
		dialogs::open_add_shortcut(self)
	}

	fn open_preferences(&mut self) -> Task<Msg> {
		dialogs::open_preferences(self)
	}

	fn open_commands(&mut self) -> Task<Msg> {
		let commands = self
			.session
			.as_ref()
			.map(Session::commands)
			.unwrap_or_default();
		dialogs::open_commands(self, commands)
	}

	fn open_shortcuts(&mut self) -> Task<Msg> {
		dialogs::open_shortcuts(self)
	}

	fn open_about(&mut self) -> Task<Msg> {
		dialogs::open_about(self)
	}
}
