// The recipe schema: every key a remix can set on the fork base, with its type, default, needs, lock block, explain sentence and the
// registry values it writes. `remix-engine schema --json` prints it; `recipe.rs` validates against it.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The key tables of `schema.py` as data, in the same order, and the trim data they read (`afterglow-fork.toml`, embedded from the
//! Python engine's data folder until that moves).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde_json::{Map, Value, json};

use crate::VERSION;

/// The schema document's version.
pub const SCHEMA_VERSION: i64 = 1;
/// The kinds of disc a recipe may be based on.
pub const BASE_KINDS: [&str; 1] = ["afterglow-fork"];

const SCHEMES: [&str; 10] = [
	"dusk",
	"dusk-light",
	"ember",
	"ember-light",
	"aurora",
	"aurora-light",
	"graphite",
	"graphite-light",
	"indigo",
	"indigo-light",
];
const FITS: [&str; 5] = ["fill", "fit", "stretch", "centre", "tile"];

const DESKTOP: &str = "Control Panel\\Desktop";
const MOUSE: &str = "Control Panel\\Mouse";
const EXPLORER: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer";
/// The regitems the desktop draws: My Computer, My Documents, My Network Places, Recycle Bin, Internet Explorer.
const DESKTOP_REGITEMS: [&str; 5] = [
	"{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
	"{450D8FBA-AD25-11D0-98A8-0800361B1103}",
	"{208D2C60-3AEA-1069-A2D7-08002B30309D}",
	"{645FF040-5081-101B-9F08-00AA002F954E}",
	"{871C5380-42A0-1069-A2EA-08002B30309D}",
];
/// The `Run` key every start-up row writes to.
pub const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const PORCHLIGHT: &str = "Software\\Liminal HQ\\Afterglow Porchlight";

/// The characters a Windows file or link name may not hold.
pub const NAME_PATTERN: &str = r#"[^\\/:*?"<>|]+"#;

/// What a registry value is written from: the resolved value to the text written, or `None` for "write nothing".
pub type RegData = Box<dyn Fn(&Value) -> Option<String> + Send + Sync>;

/// One registry value a key writes.
pub struct RegWrite {
	/// `HKCU` or `HKLM`.
	pub root: &'static str,
	/// The key path.
	pub key: String,
	/// The value name.
	pub name: String,
	/// `REG_SZ` or `REG_DWORD`.
	pub kind: &'static str,
	/// The text written for a resolved value.
	pub data: RegData,
	/// `(key, value)`: written only when that key resolves to that value (the hive a hidden-icons value goes to follows
	/// `desktop.hide_icons_for`).
	pub when: Option<(&'static str, &'static str)>,
}

/// The explain sentence of a scalar key, from its value.
pub type Words = fn(&Value) -> String;
/// The explain sentence of an array table, from its rows.
pub type TableWords = fn(&[Value]) -> String;

/// A scalar key, or one field of an array-of-tables key.
pub struct Spec {
	/// The dotted key (for a table field, the bare field name).
	pub key: String,
	/// `string`, `bool`, `int`, `enum`, `path`, `sha256` or `list`.
	pub kind: &'static str,
	/// The default.
	pub default: Value,
	/// One line for the schema.
	pub summary: &'static str,
	/// Whether the recipe must set it.
	pub required: bool,
	/// The choices of an enum.
	pub choices: Vec<String>,
	/// The least an int may be.
	pub min: Option<i64>,
	/// The most an int may be, or the longest a string may be.
	pub max: Option<i64>,
	/// The element kind of a list.
	pub of: Option<&'static str>,
	/// The folder a path must sit under in the remix folder.
	pub under: Option<&'static str>,
	/// The pattern a string must match whole.
	pub pattern: Option<&'static str>,
	/// The kit features it needs.
	pub needs: Vec<&'static str>,
	/// The kit features a value needs, by value.
	pub needs_by_value: Vec<(&'static str, Vec<&'static str>)>,
	/// The values that are listed but not available, and why.
	pub unavailable: Vec<(&'static str, &'static str)>,
	/// The keys that must have these values for this one to apply.
	pub when: Option<(&'static str, &'static str)>,
	/// Whether only the test install CD reads it.
	pub test_only: bool,
	/// The lock block that records it.
	pub lock: &'static str,
	/// Where on the disc it lands.
	pub where_: &'static str,
	/// Its explain sentence.
	pub words: Option<Words>,
	/// The registry values it writes.
	pub regs: Vec<RegWrite>,
}

impl Spec {
	fn new(key: &str, kind: &'static str, default: Value, summary: &'static str) -> Self {
		Self {
			key: key.to_string(),
			kind,
			default,
			summary,
			required: false,
			choices: Vec::new(),
			min: None,
			max: None,
			of: None,
			under: None,
			pattern: None,
			needs: Vec::new(),
			needs_by_value: Vec::new(),
			unavailable: Vec::new(),
			when: None,
			test_only: false,
			lock: "keys",
			where_: "",
			words: None,
			regs: Vec::new(),
		}
	}

	fn required(mut self) -> Self {
		self.required = true;
		self
	}

	fn choices(mut self, choices: &[&str]) -> Self {
		self.choices = choices.iter().map(|choice| choice.to_string()).collect();
		self
	}

	fn choice_list(mut self, choices: Vec<String>) -> Self {
		self.choices = choices;
		self
	}

	fn range(mut self, min: i64, max: i64) -> Self {
		self.min = Some(min);
		self.max = Some(max);
		self
	}

	fn max(mut self, max: i64) -> Self {
		self.max = Some(max);
		self
	}

	fn of(mut self, of: &'static str) -> Self {
		self.of = Some(of);
		self
	}

	fn under(mut self, under: &'static str) -> Self {
		self.under = Some(under);
		self
	}

	fn pattern(mut self, pattern: &'static str) -> Self {
		self.pattern = Some(pattern);
		self
	}

	fn needs(mut self, needs: &[&'static str]) -> Self {
		self.needs = needs.to_vec();
		self
	}

	fn when(mut self, key: &'static str, value: &'static str) -> Self {
		self.when = Some((key, value));
		self
	}

	fn test_only(mut self) -> Self {
		self.test_only = true;
		self
	}

	fn lock(mut self, lock: &'static str) -> Self {
		self.lock = lock;
		self
	}

	fn at(mut self, where_: &'static str, words: Words) -> Self {
		self.where_ = where_;
		self.words = Some(words);
		self
	}

	fn at_only(mut self, where_: &'static str) -> Self {
		self.where_ = where_;
		self
	}

	fn regs(mut self, regs: Vec<RegWrite>) -> Self {
		self.regs = regs;
		self
	}
}

/// An array of tables (`[[shortcuts]]`): a list of rows, each with the named fields.
pub struct Table {
	/// The dotted key.
	pub key: &'static str,
	/// The fields of a row, in order.
	pub fields: Vec<Spec>,
	/// One line for the schema.
	pub summary: &'static str,
	/// The kit features it needs.
	pub needs: Vec<&'static str>,
	/// Whether only the test install CD reads it.
	pub test_only: bool,
	/// The lock block that records it.
	pub lock: &'static str,
	/// Where on the disc it lands.
	pub where_: &'static str,
	/// Its explain sentence.
	pub words: TableWords,
}

/// The whole schema: scalar keys, array tables and the trim data they read.
pub struct Schema {
	/// Every scalar key, in schema order.
	pub scalars: Vec<Spec>,
	/// Every array table, in schema order.
	pub tables: Vec<Table>,
	/// The trim data.
	pub trim: trimdata::Data,
	scalar_index: BTreeMap<String, usize>,
	table_index: BTreeMap<&'static str, usize>,
}

impl Schema {
	/// The scalar key `key`.
	pub fn scalar(&self, key: &str) -> Option<&Spec> {
		self.scalar_index.get(key).map(|&at| &self.scalars[at])
	}

	/// The array table `key`.
	pub fn table(&self, key: &str) -> Option<&Table> {
		self.table_index.get(key).map(|&at| &self.tables[at])
	}

	/// Whether `name` is the first part of any key.
	pub fn is_section(&self, name: &str) -> bool {
		self.scalar_index
			.keys()
			.map(String::as_str)
			.chain(self.table_index.keys().copied())
			.any(|key| key.split('.').next() == Some(name))
	}
}

fn text(value: &Value) -> &str {
	value.as_str().unwrap_or("")
}

/// Python's `str(value)` for the values a recipe holds.
pub fn py_str(value: &Value) -> String {
	match value {
		Value::String(text) => text.clone(),
		Value::Bool(true) => "True".into(),
		Value::Bool(false) => "False".into(),
		Value::Null => "None".into(),
		other => other.to_string(),
	}
}

/// `1 name` or `3 names`.
pub fn plural(count: usize, one: &str, many: Option<&str>) -> String {
	if count == 1 {
		format!("{count} {one}")
	} else {
		match many {
			Some(many) => format!("{count} {many}"),
			None => format!("{count} {one}s"),
		}
	}
}

fn names(rows: &[Value], field: &str) -> String {
	rows.iter()
		.map(|row| py_str(&row[field]))
		.collect::<Vec<_>>()
		.join(", ")
}

fn list_text(value: &Value) -> String {
	value
		.as_array()
		.map(|items| items.iter().map(py_str).collect::<Vec<_>>().join(", "))
		.unwrap_or_default()
}

fn list_len(value: &Value) -> usize {
	value.as_array().map_or(0, Vec::len)
}

/// The scheme sentence: `Setup and the live disc start in the Dusk palette, dark mode, with its wallpaper`.
fn scheme_words(value: &Value) -> String {
	let value = text(value);
	let (name, mode) = match value.split_once('-') {
		Some((name, mode)) => (name, mode),
		None => (value, ""),
	};
	let mut title = name.to_string();
	if let Some(first) = title.get(..1) {
		title = format!("{}{}", first.to_uppercase(), &title[1..]);
	}
	let mode = if mode.is_empty() { "dark" } else { mode };
	format!("Setup and the live disc start in the {title} palette, {mode} mode, with its wallpaper")
}

/// `cabinet` when text-mode Setup can copy the file (it lands under `C:\ReactOS\`), else `first-logon`.
pub fn files_how(destination: &str) -> &'static str {
	if destination.to_lowercase().starts_with("c:\\reactos\\") {
		"cabinet"
	} else {
		"first-logon"
	}
}

fn files_words(rows: &[Value]) -> String {
	let cabinet = rows
		.iter()
		.filter(|row| files_how(text(&row["destination"])) == "cabinet")
		.count();
	let later = rows.len() - cabinet;
	let parts: Vec<String> = [(cabinet, "Setup"), (later, "the first logon")]
		.into_iter()
		.filter(|(count, _)| *count > 0)
		.map(|(count, who)| format!("{who} copies {count}"))
		.collect();
	format!(
		"{} added to the installed system ({})",
		plural(rows.len(), "file", None),
		parts.join(" and ")
	)
}

/// Where the `[[files]]` rows land.
pub fn files_where(rows: &[Value]) -> &'static str {
	let mut hows: Vec<&str> = rows
		.iter()
		.map(|row| files_how(text(&row["destination"])))
		.collect();
	hows.sort_unstable();
	hows.dedup();
	if hows.len() == 1 {
		match hows[0] {
			"cabinet" => "remix.cab",
			_ => "first logon",
		}
	} else {
		"remix.cab and first logon"
	}
}

fn reg(root: &'static str, key: &str, name: &str, kind: &'static str, data: RegData) -> RegWrite {
	RegWrite {
		root,
		key: key.to_string(),
		name: name.to_string(),
		kind,
		data,
		when: None,
	}
}

/// `on` for a true value, else `off`.
fn flag(on: &'static str, off: Option<&'static str>) -> RegData {
	Box::new(move |value| {
		if value.as_bool().unwrap_or(false) {
			Some(on.to_string())
		} else {
			off.map(str::to_string)
		}
	})
}

fn map(table: &[(&'static str, &'static str)]) -> RegData {
	let table: Vec<(&'static str, &'static str)> = table.to_vec();
	Box::new(move |value| {
		let key = value.as_str()?;
		table
			.iter()
			.find(|(name, _)| *name == key)
			.map(|(_, data)| (*data).to_string())
	})
}

fn as_text() -> RegData {
	Box::new(|value| Some(py_str(value)))
}

fn string(key: &str, default: Value, summary: &'static str) -> Spec {
	Spec::new(key, "string", default, summary)
}

fn field(key: &str, kind: &'static str, default: Value) -> Spec {
	Spec::new(key, kind, default, "")
}

fn scalars(trim: &trimdata::Data) -> Vec<Spec> {
	let mut hide = Vec::new();
	for (root, scope) in [("HKCU", "current_user"), ("HKLM", "all_users")] {
		for panel in ["NewStartPanel", "ClassicStartMenu"] {
			for clsid in DESKTOP_REGITEMS {
				let mut write = reg(
					root,
					&format!("{EXPLORER}\\HideDesktopIcons\\{panel}"),
					clsid,
					"REG_DWORD",
					flag("1", None),
				);
				write.when = Some(("desktop.hide_icons_for", scope));
				hide.push(write);
			}
		}
	}
	let mut trim_choices = vec!["full".to_string()];
	trim_choices.extend(trim.profiles.iter().map(|profile| profile.id.clone()));
	let user_groups: Vec<String> = trim.user_groups().iter().map(|id| id.to_string()).collect();
	let mut distribution = Spec::new(
		"remix.distribution",
		"enum",
		json!("private"),
		"Who the remix is for; only warnings change",
	)
	.choices(&["private", "public", "commercial"])
	.at("licence warnings", |v| {
		format!(
			"Marked {}: only the licence warnings change, the disc is the same",
			text(v)
		)
	});
	distribution.needs_by_value = vec![
		("public", vec!["fork-commit"]),
		("commercial", vec!["fork-commit"]),
	];
	vec![
		Spec::new(
			"recipe.extends",
			"enum",
			Value::Null,
			"The recipe this one extends",
		)
		.required()
		.choices(&["base:afterglow"])
		.lock("none"),
		Spec::new(
			"base.kind",
			"enum",
			Value::Null,
			"The kind of disc the remix is made from",
		)
		.required()
		.choices(&BASE_KINDS)
		.lock("base"),
		Spec::new("base.iso_path", "path", Value::Null, "The input disc").lock("base"),
		Spec::new(
			"base.iso_sha256",
			"sha256",
			Value::Null,
			"The input disc's SHA-256",
		)
		.required()
		.lock("base"),
		Spec::new("base.kit_path", "path", Value::Null, "The base kit").lock("base"),
		Spec::new(
			"base.kit_sha256",
			"sha256",
			Value::Null,
			"The base kit's SHA-256",
		)
		.lock("base"),
		string("remix.title", Value::Null, "The remix's title")
			.required()
			.max(64)
			.lock("remix")
			.at("licence package", |v| {
				format!("The remix is titled \"{}\" in its notices", text(v))
			}),
		string("remix.author", json!(""), "Who made the remix")
			.max(64)
			.lock("remix")
			.at("licence package", |v| {
				format!("The notices credit {} as the author", text(v))
			}),
		string(
			"remix.contact",
			json!(""),
			"Where to reach the maker, for the source offer",
		)
		.max(128)
		.lock("remix")
		.at("licence package", |v| {
			format!(
				"The notices give {} as the contact for source requests",
				text(v)
			)
		}),
		string("remix.version", json!(""), "The remix's own version")
			.max(32)
			.lock("remix")
			.at("licence package", |v| {
				format!("The notices give the remix's version as {}", text(v))
			}),
		string(
			"remix.pattern",
			Value::Null,
			"The pattern `remix init` started from",
		)
		.max(64)
		.lock("remix")
		.at("remix.toml", |v| {
			format!(
				"Recorded as started from the \"{}\" pattern; nothing on the disc changes",
				text(v)
			)
		}),
		distribution,
		Spec::new(
			"remix.target",
			"enum",
			json!("iso"),
			"What the build makes",
		)
		.choices(&["iso", "v86"])
		.at("remix-image", |_| {
			"Also builds a v86 browser image of the installed remix".into()
		}),
		Spec::new(
			"appearance.scheme",
			"enum",
			json!("dusk"),
			"Colour palette and mode",
		)
		.choices(&SCHEMES)
		.needs(&["themes-10"])
		.at("i386/unattend.inf [Shell]", scheme_words),
		string(
			"wallpapers.default",
			Value::Null,
			"The default wallpaper: a base wallpaper's name or an extra's name; the theme's own when unset",
		)
		.max(64)
		.pattern(NAME_PATTERN)
		.needs(&["themes-10"])
		.at("remix.cab", |v| {
			format!("The desktop starts with the \"{}\" wallpaper", text(v))
		}),
		Spec::new(
			"wallpapers.fit",
			"enum",
			json!("fill"),
			"How the wallpaper fills the screen",
		)
		.choices(&FITS)
		.at("remix.cab", |v| {
			let how = match text(v) {
				"fill" => "fill the screen, cropping to keep the proportions",
				"fit" => "fit inside the screen with the whole picture showing",
				"stretch" => "stretch to the screen",
				"centre" => "sit in the centre at their own size",
				_ => "tile across the screen",
			};
			format!("The wallpaper will {how}")
		}),
		Spec::new(
			"desktop.hide_icons",
			"bool",
			json!(false),
			"Hide the desktop's icons",
		)
		.at("i386/remixreg.inf", |_| {
			"The desktop shows only its own shortcuts: the stock icons are hidden and the stock links deleted".into()
		})
		.regs(hide),
		Spec::new(
			"desktop.hide_icons_for",
			"enum",
			json!("current_user"),
			"Whose desktop hides the stock icons: the person who uses the system, or everyone who uses it",
		)
		.choices(&["current_user", "all_users"])
		.at("i386/remixreg.inf", |v| {
			if text(v) == "all_users" {
				"The stock icons are hidden for everyone who uses the system".into()
			} else {
				"The stock icons are hidden for the person who uses the system".into()
			}
		}),
		Spec::new(
			"desktop.icon_size",
			"int",
			json!(32),
			"Desktop icon size in pixels",
		)
		.range(16, 48)
		.at("i386/remixreg.inf", |v| {
			format!("Desktop icons are {} pixels across", py_str(v))
		})
		.regs(vec![reg(
			"HKCU",
			&format!("{DESKTOP}\\WindowMetrics"),
			"Shell Icon Size",
			"REG_SZ",
			as_text(),
		)]),
		Spec::new(
			"desktop.remove_links",
			"list",
			json!([]),
			"Stock desktop links to delete at the first logon",
		)
		.of("string")
		.max(64)
		.pattern(NAME_PATTERN)
		.at("first logon", |v| {
			format!(
				"The first logon deletes {}: {}",
				plural(list_len(v), "stock desktop link", None),
				list_text(v)
			)
		}),
		Spec::new(
			"startmenu.remove_links",
			"list",
			json!([]),
			"Stock Start menu and Quick Launch links to delete at the first logon",
		)
		.of("string")
		.max(64)
		.pattern(NAME_PATTERN)
		.at("first logon", |v| {
			format!(
				"The first logon deletes {}: {}",
				plural(list_len(v), "stock Start menu link", None),
				list_text(v)
			)
		}),
		Spec::new(
			"mouse.linear",
			"bool",
			json!(false),
			"Turn pointer acceleration off",
		)
		.at("i386/remixreg.inf", |_| {
			"Pointer acceleration is off: the pointer moves in proportion to the mouse".into()
		})
		.regs(vec![
			reg("HKCU", MOUSE, "MouseSpeed", "REG_SZ", flag("0", None)),
			reg("HKCU", MOUSE, "MouseThreshold1", "REG_SZ", flag("0", None)),
			reg("HKCU", MOUSE, "MouseThreshold2", "REG_SZ", flag("0", None)),
		]),
		{
			let mut face = Spec::new(
				"typography.ui_face",
				"enum",
				json!("afterglow-ui"),
				"The interface typeface",
			)
			.choices(&["afterglow-ui", "adwaita-sans"])
			.needs(&["ui-font"])
			.at("i386/remixreg.inf", |v| {
				format!("The interface typeface is {}", text(v))
			});
			face.unavailable = vec![("adwaita-sans", "the fork disc does not carry Adwaita Sans yet")];
			face
		},
		Spec::new(
			"typography.smoothing",
			"enum",
			json!("standard"),
			"How text edges are smoothed",
		)
		.choices(&["standard", "cleartype", "off"])
		.needs(&["typography"])
		.at("i386/remixreg.inf", |v| {
			match text(v) {
				"cleartype" => "Text uses ClearType (coloured sub-pixel) smoothing",
				_ => "Text smoothing is off",
			}
			.into()
		})
		.regs(vec![
			reg(
				"HKCU",
				DESKTOP,
				"FontSmoothing",
				"REG_SZ",
				map(&[("standard", "2"), ("cleartype", "2"), ("off", "0")]),
			),
			reg(
				"HKCU",
				DESKTOP,
				"FontSmoothingType",
				"REG_DWORD",
				map(&[("standard", "1"), ("cleartype", "2")]),
			),
		]),
		Spec::new(
			"typography.orientation",
			"enum",
			json!("rgb"),
			"The order of a display's sub-pixels",
		)
		.choices(&["rgb", "bgr"])
		.needs(&["typography"])
		.at("i386/remixreg.inf", |_| {
			"ClearType assumes blue-green-red sub-pixels (it only matters with ClearType smoothing)".into()
		})
		.regs(vec![reg(
			"HKCU",
			DESKTOP,
			"FontSmoothingOrientation",
			"REG_DWORD",
			map(&[("rgb", "1"), ("bgr", "0")]),
		)]),
		Spec::new(
			"typography.hinting",
			"enum",
			json!("light"),
			"How strongly glyph outlines are fitted to the pixel grid",
		)
		.choices(&["light", "full", "none"])
		.needs(&["typography"])
		.at("i386/remixreg.inf", |v| {
			format!("Glyph hinting is {}", text(v))
		})
		.regs(vec![reg(
			"HKCU",
			DESKTOP,
			"AfterglowFontHinting",
			"REG_DWORD",
			map(&[("light", "1"), ("full", "2"), ("none", "0")]),
		)]),
		Spec::new(
			"typography.stem_darkening",
			"bool",
			json!(true),
			"Darken thin glyph stems",
		)
		.needs(&["typography"])
		.at("i386/remixreg.inf", |v| {
			if v.as_bool().unwrap_or(false) {
				"Stem darkening is on".into()
			} else {
				"Stem darkening is off: thin strokes stay as the font draws them".into()
			}
		})
		.regs(vec![reg(
			"HKCU",
			DESKTOP,
			"AfterglowStemDarkening",
			"REG_DWORD",
			flag("1", Some("0")),
		)]),
		Spec::new(
			"typography.contrast",
			"int",
			json!(1400),
			"Contrast of light-on-dark ClearType text",
		)
		.range(1000, 2200)
		.needs(&["typography"])
		.at("i386/remixreg.inf", |v| {
			format!(
				"Light text on dark backgrounds uses a contrast of {} (the default is 1400)",
				py_str(v)
			)
		})
		.regs(vec![reg(
			"HKCU",
			DESKTOP,
			"FontSmoothingGamma",
			"REG_DWORD",
			as_text(),
		)]),
		Spec::new(
			"welcome.tour",
			"enum",
			json!("autostart"),
			"Whether the Porchlight tour starts by itself",
		)
		.choices(&["autostart", "menu", "off"])
		.needs(&["porchlight"])
		.at("i386/remixreg.inf", |v| {
			if text(v) == "off" {
				"The welcome tour (Porchlight) is left off the installed system: its program, Start menu entry and Run value".into()
			} else {
				"The welcome tour (Porchlight) no longer starts by itself; it stays in the Start menu".into()
			}
		})
		.regs(vec![reg(
			"HKLM",
			PORCHLIGHT,
			"Autostart",
			"REG_DWORD",
			map(&[("menu", "0")]),
		)]),
		Spec::new(
			"registry.files",
			"list",
			json!([]),
			"Your own .reg files, applied at install",
		)
		.of("path")
		.under("reg")
		.lock("reg_files")
		.at("i386/remixreg.inf", |v| {
			format!(
				"{} applied at install: {}",
				plural(list_len(v), "registry file", None),
				list_text(v)
			)
		}),
		Spec::new(
			"registry.logon_files",
			"list",
			json!([]),
			"Your own .reg files, applied again at the first logon",
		)
		.of("path")
		.under("reg")
		.lock("reg_files")
		.at("first logon", |v| {
			format!(
				"{} applied at the first logon, for values Setup writes after the install: {}",
				plural(list_len(v), "registry file", None),
				list_text(v)
			)
		}),
		Spec::new(
			"sources.include",
			"list",
			json!([]),
			"Source archives to package with the licences",
		)
		.of("string")
		.max(64)
		.lock("sources")
		.at("licence package", |v| {
			format!(
				"The source for {} is packaged with the licences",
				list_text(v)
			)
		}),
		string(
			"boot.media_title",
			Value::Null,
			"The boot menu's title on the disc",
		)
		.max(64)
		.lock("keys")
		.at("freeldr.ini", |v| {
			format!("The disc's boot menu is titled \"{}\"", text(v))
		}),
		string(
			"boot.setup_name",
			Value::Null,
			"The disc's Setup boot entry",
		)
		.max(64)
		.at("freeldr.ini", |v| {
			format!("The disc's Setup boot entry is named \"{}\"", text(v))
		}),
		string(
			"boot.live_name",
			Value::Null,
			"The disc's live environment boot entry",
		)
		.max(64)
		.at("freeldr.ini", |v| {
			format!("The disc's live boot entry is named \"{}\"", text(v))
		}),
		string("iso.volume", json!("Afterglow"), "The disc's volume label")
			.max(32)
			.pattern("[A-Za-z0-9 _]+")
			.at("disc volume label", |v| {
				format!("The disc's volume label is \"{}\"", text(v))
			}),
		string(
			"install.computer_name",
			json!(""),
			"Computer name for the test install CD",
		)
		.max(15)
		.pattern("[A-Za-z0-9-]+")
		.test_only()
		.lock("none")
		.at("test install CD", |v| {
			format!(
				"Test boot only: the test install names the computer {}",
				text(v)
			)
		}),
		string(
			"install.owner_name",
			json!(""),
			"Owner name for the test install CD",
		)
		.max(64)
		.test_only()
		.lock("none")
		.at("test install CD", |v| {
			format!(
				"Test boot only: the test install registers {} as the owner",
				text(v)
			)
		}),
		string(
			"install.locale",
			json!(""),
			"Locale for the test install CD",
		)
		.max(32)
		.test_only()
		.lock("none")
		.at("test install CD", |v| {
			format!(
				"Test boot only: the test install uses the locale {}",
				text(v)
			)
		}),
		string(
			"install.time_zone",
			json!(""),
			"Time zone for the test install CD",
		)
		.max(64)
		.test_only()
		.lock("none")
		.at("test install CD", |v| {
			format!(
				"Test boot only: the test install uses the time zone {}",
				text(v)
			)
		}),
		Spec::new(
			"trim.profile",
			"enum",
			json!("full"),
			"What to leave off the installed system: nothing (full) or a named set",
		)
		.choice_list(trim_choices)
		.at_only("i386/reactos.inf"),
		Spec::new(
			"trim.remove",
			"list",
			json!([]),
			"Groups to leave off, on top of the profile",
		)
		.of("enum")
		.choice_list(user_groups.clone())
		.at_only("i386/reactos.inf"),
		Spec::new(
			"trim.keep",
			"list",
			json!([]),
			"Groups the profile leaves off that this remix keeps",
		)
		.of("enum")
		.choice_list(user_groups)
		.at_only("i386/reactos.inf"),
		Spec::new(
			"trim.files",
			"list",
			json!([]),
			"Expert: installed files to leave off, each one Setup installs from reactos.inf",
		)
		.of("string")
		.max(260)
		.pattern(
			r#"[Cc]:\\(?:[Rr][Ee][Aa][Cc][Tt][Oo][Ss]|[Pp]rogram [Ff]iles)\\[^<>:\"|?*]+"#,
		)
		.at_only("i386/reactos.inf"),
		Spec::new(
			"image.size_mib",
			"int",
			json!(4096),
			"Size of the v86 disk image in MiB",
		)
		.range(256, 16384)
		.when("remix.target", "v86")
		.at("remix-image", |v| {
			format!("The v86 disk image is {} MiB", py_str(v))
		}),
		Spec::new(
			"image.chunk",
			"int",
			json!(8_388_608),
			"Size of one v86 image part in bytes",
		)
		.range(65536, 67_108_864)
		.when("remix.target", "v86")
		.at("remix-image", |v| {
			format!("The v86 image is cut into parts of {} bytes", py_str(v))
		}),
		Spec::new(
			"image.level",
			"int",
			json!(19),
			"Zstandard level for the v86 image parts",
		)
		.range(1, 22)
		.when("remix.target", "v86")
		.at("remix-image", |v| {
			format!("The v86 image parts are compressed at level {}", py_str(v))
		}),
		Spec::new(
			"image.audio",
			"enum",
			json!("ac97"),
			"The sound card the v86 image installs for",
		)
		.choices(&["ac97", "none"])
		.when("remix.target", "v86")
		.at("remix-image", |v| {
			if text(v) == "none" {
				"The v86 image is made without a sound card".into()
			} else {
				format!("The v86 image uses the {} sound card", text(v))
			}
		}),
		Spec::new(
			"image.memory_mb",
			"int",
			json!(256),
			"Memory of the machine the v86 image runs on, which its cold boot uses, in MiB; the install itself uses 768 MiB",
		)
		.range(64, 2048)
		.when("remix.target", "v86")
		.at("remix-image", |v| {
			format!("The v86 image's machine has {} MiB of memory", py_str(v))
		}),
	]
}

fn tables() -> Vec<Table> {
	let mut components_id = field("id", "string", Value::Null)
		.required()
		.max(64)
		.pattern("[a-z0-9][a-z0-9-]*");
	components_id.summary = "";
	vec![
		Table {
			key: "wallpapers.extra",
			fields: vec![
				field("source", "path", Value::Null)
					.required()
					.under("wallpapers"),
				field("name", "string", Value::Null)
					.max(64)
					.pattern(NAME_PATTERN),
				field("component", "string", json!("")).max(64),
				field("original", "path", Value::Null).under("wallpapers"),
			],
			summary: "Your own wallpapers, as 24-bit BMP files",
			needs: vec![],
			test_only: false,
			lock: "wallpapers",
			where_: "remix.cab",
			words: |rows| {
				format!(
					"{} added to the Wallpaper folder: {}",
					plural(rows.len(), "wallpaper", None),
					names(rows, "name")
				)
			},
		},
		Table {
			key: "shortcuts",
			fields: vec![
				field("name", "string", Value::Null)
					.required()
					.max(64)
					.pattern(NAME_PATTERN),
				field("target", "string", Value::Null).required().max(260),
				field("arguments", "string", json!("")).max(1024),
				field("working_dir", "string", json!("")).max(260),
				field("description", "string", json!("")).max(256),
				field("icon", "string", json!("")).max(260),
				field("icon_index", "int", json!(0)).range(0, 65535),
				field("place", "enum", json!("desktop")).choices(&["desktop", "programs"]),
				field("folder", "string", json!(""))
					.max(64)
					.pattern(NAME_PATTERN),
			],
			summary: "Shortcuts made at the first logon",
			needs: vec![],
			test_only: false,
			lock: "shortcuts",
			where_: "first logon",
			words: |rows| {
				format!(
					"{} made at the first logon: {}",
					plural(rows.len(), "shortcut", None),
					names(rows, "name")
				)
			},
		},
		Table {
			key: "files",
			fields: vec![
				field("source", "path", Value::Null)
					.required()
					.under("files"),
				field("destination", "string", Value::Null)
					.required()
					.max(260),
				field("component", "string", json!("")).max(64),
			],
			summary: "Files added to the installed system",
			needs: vec![],
			test_only: false,
			lock: "files",
			where_: "",
			words: files_words,
		},
		Table {
			key: "startup",
			fields: vec![
				field("name", "string", Value::Null).required().max(64),
				field("command", "string", Value::Null).required().max(260),
			],
			summary: "Programs that start at every new user's logon",
			needs: vec![],
			test_only: false,
			lock: "remix",
			where_: "i386/remixreg.inf",
			words: |rows| {
				format!(
					"Every new user's logon starts {}: {}",
					plural(rows.len(), "program", None),
					names(rows, "name")
				)
			},
		},
		Table {
			key: "components",
			fields: vec![
				components_id,
				field("name", "string", Value::Null).max(128),
				field("licence", "string", json!("")).max(256),
				field("copyright", "string", json!("")).max(256),
				field("licence_files", "list", json!([]))
					.of("path")
					.under("licences"),
				field("source", "string", json!("")).max(512),
				field("source_note", "string", json!("")).max(512),
				field("homepage", "string", json!("")).max(512),
			],
			summary: "The components your remix adds, for the licence notices",
			needs: vec![],
			test_only: false,
			lock: "components",
			where_: "licence package",
			words: |rows| {
				format!(
					"{} declared in the licence notices: {}",
					plural(rows.len(), "component", None),
					names(rows, "id")
				)
			},
		},
	]
}

/// The one schema of this process.
pub fn schema() -> &'static Schema {
	static SCHEMA: OnceLock<Schema> = OnceLock::new();
	SCHEMA.get_or_init(|| {
		let trim = trimdata::load();
		let scalars = scalars(&trim);
		let tables = tables();
		let scalar_index = scalars
			.iter()
			.enumerate()
			.map(|(at, spec)| (spec.key.clone(), at))
			.collect();
		let table_index = tables
			.iter()
			.enumerate()
			.map(|(at, table)| (table.key, at))
			.collect();
		Schema {
			scalars,
			tables,
			trim,
			scalar_index,
			table_index,
		}
	})
}

const RL_SETTINGS: &str = "rl's settings files (guest/reg/) do not exist on the fork disc; use the named keys (desktop.*, mouse.*, typography.*) or your own .reg files under [registry] files";

/// Why an `rl`-only key is refused, or `None` when `key` is not one.
pub fn rl_reason(key: &str) -> Option<&'static str> {
	let exact = match key {
		"trim.extra" => Some(
			"Use trim.files, which names installed paths (each one a file Setup installs from reactos.inf), or a trim.remove group",
		),
		"iso.setup_theme" => Some(
			"The visual style comes from appearance.scheme on the fork disc; there is no separate setting to turn it off",
		),
		"iso.live_wallpapers" => Some(
			"The live disc takes the same wallpapers as the installed system; there is no separate setting",
		),
		"iso.exclude_reg" => Some(
			"rl's settings files do not exist on the fork disc, so there is nothing to leave out",
		),
		"wallpapers.scenes" => Some(
			"The fork disc carries its own twenty wallpapers; add yours with [[wallpapers.extra]] and choose one with wallpapers.default",
		),
		"wallpapers.replace_stock" => Some(
			"The fork disc has no stock wallpapers to replace; add yours with [[wallpapers.extra]]",
		),
		"boot.entry_name" => Some(
			"The installed boot entry is compiled into Setup and stays ReactOS (Afterglow); only the disc's own entries can be renamed (boot.media_title, boot.setup_name, boot.live_name)",
		),
		_ => None,
	};
	if exact.is_some() {
		return exact;
	}
	if key.starts_with("settings.") {
		Some(RL_SETTINGS)
	} else if key.starts_with("sounds.") {
		Some(
			"Sound schemes are not part of the fork disc's recipe; add sound files with [[files]] and a .reg file under [registry] files",
		)
	} else if key.starts_with("regional.") {
		Some(
			"Regional formats are not a recipe key on the fork disc; set them in a .reg file under [registry] files",
		)
	} else {
		None
	}
}

fn spec_json(spec: &Spec, in_table: bool) -> Value {
	let mut out = Map::new();
	let key = if in_table {
		spec.key.rsplit('.').next().unwrap_or("")
	} else {
		spec.key.as_str()
	};
	out.insert("key".into(), json!(key));
	out.insert("type".into(), json!(spec.kind));
	out.insert("required".into(), json!(spec.required));
	if !spec.required || !in_table {
		out.insert("default".into(), spec.default.clone());
	}
	if !spec.choices.is_empty() {
		out.insert("choices".into(), json!(spec.choices));
	}
	if let Some(min) = spec.min {
		out.insert("min".into(), json!(min));
	}
	if let Some(max) = spec.max {
		out.insert("max".into(), json!(max));
	}
	if let Some(of) = spec.of {
		out.insert("of".into(), json!(of));
	}
	if let Some(under) = spec.under {
		out.insert("under".into(), json!(under));
	}
	if let Some(pattern) = spec.pattern {
		out.insert("pattern".into(), json!(pattern));
	}
	if let Some((key, value)) = spec.when {
		out.insert("when".into(), json!({ key: value }));
	}
	if !spec.unavailable.is_empty() {
		let sorted: BTreeMap<&str, &str> = spec.unavailable.iter().copied().collect();
		out.insert("unavailable".into(), json!(sorted));
	}
	if in_table {
		return Value::Object(out);
	}
	out.insert("kind".into(), json!("value"));
	out.insert("bases".into(), json!(BASE_KINDS));
	out.insert("needs".into(), json!(spec.needs));
	out.insert("test_only".into(), json!(spec.test_only));
	out.insert("lock".into(), json!(spec.lock));
	out.insert("summary".into(), json!(spec.summary));
	if !spec.needs_by_value.is_empty() {
		let sorted: BTreeMap<&str, &Vec<&str>> = spec
			.needs_by_value
			.iter()
			.map(|(value, needs)| (*value, needs))
			.collect();
		out.insert("needs_by_value".into(), json!(sorted));
	}
	Value::Object(out)
}

fn table_json(table: &Table) -> Value {
	json!({
		"key": table.key,
		"kind": "array-table",
		"merge": "replace",
		"fields": table.fields.iter().map(|spec| spec_json(spec, true)).collect::<Vec<_>>(),
		"bases": BASE_KINDS,
		"needs": table.needs,
		"test_only": table.test_only,
		"lock": table.lock,
		"summary": table.summary,
	})
}

/// What the app shows for the trim: the profiles and the groups a remix may name, with the words and sizes of the data.
fn trim_json(trim: &trimdata::Data) -> Value {
	let mut profiles = vec![
		json!({"id": "full", "title": "Full", "summary": "Nothing is left off", "groups": []}),
	];
	profiles.extend(trim.profiles.iter().map(|item| {
		json!({"id": item.id, "title": item.title, "summary": item.summary, "groups": item.groups})
	}));
	let mut groups: Vec<&trimdata::Group> = trim.groups.iter().filter(|group| group.user).collect();
	groups.sort_by(|a, b| a.id.cmp(&b.id));
	json!({
		"profiles": profiles,
		"groups": groups.iter().map(|group| json!({
			"id": group.id,
			"title": group.title,
			"summary": group.summary,
			"needs": group.needs,
			"addon": group.addon,
			"installed_bytes": group.installed_bytes,
			"parts_bytes": group.parts_bytes,
		})).collect::<Vec<_>>(),
	})
}

/// The schema in INTERFACES.md's shape: what `remix-engine schema --json` prints.
pub fn document() -> Value {
	let schema = schema();
	let mut keys: Vec<Value> = schema
		.scalars
		.iter()
		.map(|spec| spec_json(spec, false))
		.collect();
	keys.extend(schema.tables.iter().map(table_json));
	json!({
		"schema": SCHEMA_VERSION,
		"engine": {"name": "remix-engine", "version": VERSION},
		"base_kinds": BASE_KINDS,
		"keys": keys,
		"trim": trim_json(&schema.trim),
	})
}

/// One fixed registry value a key writes: its root, key path and name.
pub type RegTarget = (String, String, String);

/// The `(root, key, name)` of every fixed registry value the schema's keys write, in schema order, for the kit's `base.json`.
pub fn registry_targets() -> Vec<RegTarget> {
	let mut seen: Vec<RegTarget> = Vec::new();
	for spec in &schema().scalars {
		for write in &spec.regs {
			let target = (
				write.root.to_string(),
				write.key.clone(),
				write.name.clone(),
			);
			if !seen.contains(&target) {
				seen.push(target);
			}
		}
	}
	seen
}

/// The registry values a key writes at `value` (empty at its default, or for a value that writes nothing). `startup` rows write one
/// `Run` value each. Each item names the key that owns it in `source`.
pub fn registry_writes(
	key: &str,
	value: &Value,
	other: Option<&dyn Fn(&str) -> Value>,
) -> Vec<Value> {
	if key == "startup" {
		return value
			.as_array()
			.into_iter()
			.flatten()
			.map(|row| {
				json!({"root": "HKCU", "key": RUN, "name": row["name"], "type": "REG_SZ", "data": row["command"], "source": key})
			})
			.collect();
	}
	let Some(spec) = schema().scalar(key) else {
		return Vec::new();
	};
	if *value == spec.default {
		return Vec::new();
	}
	spec.regs
		.iter()
		.filter_map(|write| {
			if let Some((when_key, when_value)) = write.when
				&& other.is_none_or(|resolve| resolve(when_key) != json!(when_value))
			{
				return None;
			}
			(write.data)(value).map(|data| {
				json!({"root": write.root, "key": write.key, "name": write.name, "type": write.kind, "data": data, "source": key})
			})
		})
		.collect()
}

/// The trim data: the groups of files a remix can leave off the installed system and the lines of the disc's INFs that go with each,
/// read from `data/trim/afterglow-fork.toml`.
pub mod trimdata {
	use sha2::{Digest, Sha256};

	use crate::core::errors::EngineError;
	use crate::disc::inf::casefold;

	/// The data file's name.
	pub const NAME: &str = "afterglow-fork.toml";
	/// The data file the engine ships.
	const RAW: &[u8] =
		include_bytes!("../../../../engine/src/remix_engine/data/trim/afterglow-fork.toml");
	/// Licence texts and notices that every disc keeps, whatever a group says.
	pub const LICENCE_FILES: [&str; 13] = [
		"COPYING",
		"COPYING.LIB",
		"COPYING3",
		"COPYING3.LIB",
		"COPYING.ARM",
		"CREDITS",
		"THIRD-PARTY.txt",
		"LICENSE-APACHE",
		"LICENSE-MIT",
		"OFL.txt",
		"README-AFTERGLOW.txt",
		"AFTERGLOW-CHANGES.txt",
		"readme.txt",
	];

	/// A `[SourceFiles]` entry: the file's name and the directory id `reactos.inf` gives it.
	#[derive(Debug, Clone, PartialEq, Eq)]
	pub struct Entry {
		/// The file name.
		pub name: String,
		/// The directory id.
		pub dir_id: i64,
	}

	impl Entry {
		/// The entry's identity: the name without case and the directory id.
		pub fn key(&self) -> (String, i64) {
			(casefold(&self.name), self.dir_id)
		}

		/// `name=directory id`.
		pub fn text(&self) -> String {
			format!("{}={}", self.name, self.dir_id)
		}
	}

	/// One line of a shortcut INF, by file, section and exact text.
	#[derive(Debug, Clone, PartialEq, Eq)]
	pub struct Shortcut {
		/// The INF file.
		pub inf: String,
		/// The section.
		pub section: String,
		/// The exact line.
		pub line: String,
	}

	/// One `[ShortcutFolders]` line, by file and exact text.
	#[derive(Debug, Clone, PartialEq, Eq)]
	pub struct Folder {
		/// The INF file.
		pub inf: String,
		/// The exact line.
		pub line: String,
	}

	/// A group of files the trim can leave off.
	#[derive(Debug, Clone, PartialEq, Eq)]
	pub struct Group {
		/// The group's id.
		pub id: String,
		/// A short name.
		pub title: String,
		/// One line about it.
		pub summary: String,
		/// Whether a recipe may name it.
		pub user: bool,
		/// The kit features it needs.
		pub needs: Vec<String>,
		/// Whether it is an add-on installed from a separate installer.
		pub addon: bool,
		/// The licence component it belongs to.
		pub component: String,
		/// The `[SourceFiles]` entries it removes.
		pub files: Vec<Entry>,
		/// Folders that are empty once the install is done.
		pub absent_after_install: Vec<String>,
		/// Shortcut lines that go with it.
		pub shortcuts: Vec<Shortcut>,
		/// Shortcut folder lines that go with it.
		pub shortcut_folders: Vec<Folder>,
		/// Registry lines that go with it.
		pub registry: Vec<String>,
		/// `syssetup.inf` lines that go with it.
		pub syssetup: Vec<String>,
		/// Bytes it saves on the installed system.
		pub installed_bytes: i64,
		/// Bytes it saves in the v86 image's parts.
		pub parts_bytes: i64,
		/// Bytes it would save on the disc.
		pub disc_bytes: i64,
		/// Names the group's lines may keep.
		pub allow: Vec<String>,
	}

	/// A named set of groups.
	#[derive(Debug, Clone, PartialEq, Eq)]
	pub struct Profile {
		/// The profile's id.
		pub id: String,
		/// A short name.
		pub title: String,
		/// One line about it.
		pub summary: String,
		/// The groups it leaves off.
		pub groups: Vec<String>,
	}

	/// The checked trim data.
	#[derive(Debug, Clone)]
	pub struct Data {
		/// The kind of disc it is for.
		pub base_kind: String,
		/// The SHA-256 of the disc it was measured on.
		pub measured_on: String,
		/// Names the trim never removes (with `*` and `?`).
		pub protected: Vec<String>,
		/// The profiles, in the file's order.
		pub profiles: Vec<Profile>,
		/// The groups, in the file's order.
		pub groups: Vec<Group>,
		/// The SHA-256 of the file's bytes.
		pub sha256: String,
	}

	impl Data {
		/// The ids of the groups a recipe may name, sorted.
		pub fn user_groups(&self) -> Vec<&str> {
			let mut ids: Vec<&str> = self
				.groups
				.iter()
				.filter(|group| group.user)
				.map(|group| group.id.as_str())
				.collect();
			ids.sort_unstable();
			ids
		}

		/// The group with this id.
		pub fn group(&self, id: &str) -> Option<&Group> {
			self.groups.iter().find(|group| group.id == id)
		}

		/// The profile with this id.
		pub fn profile(&self, id: &str) -> Option<&Profile> {
			self.profiles.iter().find(|profile| profile.id == id)
		}

		/// Whether `name` (a file name, without case) is a licence text or one of the data's protected names.
		pub fn is_protected(&self, name: &str) -> bool {
			let lowered = casefold(name);
			if LICENCE_FILES.iter().any(|item| casefold(item) == lowered) {
				return true;
			}
			self.protected
				.iter()
				.any(|pattern| fnmatchcase(&lowered, &casefold(pattern)))
		}
	}

	/// Python's `fnmatch.fnmatchcase`: `*`, `?`, `[seq]` and `[!seq]`.
	pub fn fnmatchcase(name: &str, pattern: &str) -> bool {
		let name: Vec<char> = name.chars().collect();
		let pattern: Vec<char> = pattern.chars().collect();
		matches_from(&name, &pattern)
	}

	fn matches_from(name: &[char], pattern: &[char]) -> bool {
		let Some((&first, rest)) = pattern.split_first() else {
			return name.is_empty();
		};
		match first {
			'*' => (0..=name.len()).any(|skip| matches_from(&name[skip..], rest)),
			'?' => !name.is_empty() && matches_from(&name[1..], rest),
			'[' => {
				let mut at = 1;
				if rest.first() == Some(&'!') {
					at += 1;
				}
				if pattern.get(at) == Some(&']') {
					at += 1;
				}
				while at < pattern.len() && pattern[at] != ']' {
					at += 1;
				}
				if at >= pattern.len() {
					return !name.is_empty() && name[0] == '[' && matches_from(&name[1..], rest);
				}
				let negate = rest.first() == Some(&'!');
				let set = &pattern[if negate { 2 } else { 1 }..at];
				let Some(&c) = name.first() else {
					return false;
				};
				let mut found = false;
				let mut index = 0;
				while index < set.len() {
					if index + 2 < set.len() && set[index + 1] == '-' {
						if set[index] <= c && c <= set[index + 2] {
							found = true;
						}
						index += 3;
					} else {
						if set[index] == c {
							found = true;
						}
						index += 1;
					}
				}
				found != negate && matches_from(&name[1..], &pattern[at + 1..])
			}
			literal => name.first() == Some(&literal) && matches_from(&name[1..], rest),
		}
	}

	fn fail(place: &str, message: &str) -> EngineError {
		EngineError::new("trim.unknown", format!("the trim data {place}: {message}"))
			.with_subject(place)
	}

	fn is_id(text: &str) -> bool {
		let mut chars = text.chars();
		chars.next().is_some_and(|c| c.is_ascii_lowercase())
			&& chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
	}

	fn strings(table: &toml::Table, key: &str, place: &str) -> Result<Vec<String>, EngineError> {
		match table.get(key) {
			None => Ok(Vec::new()),
			Some(toml::Value::Array(items)) => items
				.iter()
				.map(|item| item.as_str().map(str::to_string))
				.collect::<Option<Vec<_>>>()
				.ok_or_else(|| fail(place, &format!("{key} must be a list of str"))),
			Some(_) => Err(fail(place, &format!("{key} must be a list of str"))),
		}
	}

	fn entry(text: &str, place: &str) -> Result<Entry, EngineError> {
		let (name, number) = text.rsplit_once('=').unwrap_or(("", text));
		if name.is_empty() || number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
			return Err(fail(
				place,
				&format!(
					"{} is not `name=directory id`",
					crate::disc::inf::py_repr(text)
				),
			));
		}
		Ok(Entry {
			name: name.to_string(),
			dir_id: number.parse().unwrap_or(0),
		})
	}

	fn group(table: &toml::Table) -> Result<Group, EngineError> {
		let identifier = table.get("id").and_then(toml::Value::as_str);
		let Some(id) = identifier.filter(|id| is_id(id)) else {
			let shown = match table.get("id") {
				Some(toml::Value::String(text)) => crate::disc::inf::py_repr(text),
				Some(other) => other.to_string(),
				None => "None".to_string(),
			};
			return Err(fail("group", &format!("{shown} is not a group id")));
		};
		let place = format!("group {id}");
		let mut words = Vec::new();
		for key in ["title", "summary", "component"] {
			match table.get(key).and_then(toml::Value::as_str) {
				Some(text) if !text.is_empty() => words.push(text.to_string()),
				_ => return Err(fail(&place, &format!("{key} is missing"))),
			}
		}
		let mut numbers = [0i64; 3];
		for (slot, key) in ["installed_bytes", "parts_bytes", "disc_bytes"]
			.iter()
			.enumerate()
		{
			match table.get(*key) {
				None => {}
				Some(toml::Value::Integer(value)) if *value >= 0 => numbers[slot] = *value,
				Some(_) => {
					return Err(fail(
						&place,
						&format!("{key} must be a whole number of bytes"),
					));
				}
			}
		}
		let files = strings(table, "files", &place)?
			.iter()
			.map(|text| entry(text, &place))
			.collect::<Result<Vec<_>, _>>()?;
		if files.is_empty() {
			return Err(fail(&place, "it names no files"));
		}
		let mut seen = std::collections::BTreeSet::new();
		if !files.iter().all(|file| seen.insert(file.key())) {
			return Err(fail(&place, "it names a file twice"));
		}
		let mut shortcuts = Vec::new();
		for row in rows(table, "shortcuts") {
			let get = |key: &str| {
				row.get(key)
					.and_then(toml::Value::as_str)
					.map(str::to_string)
			};
			match (get("inf"), get("section"), get("line")) {
				(Some(inf), Some(section), Some(line)) => {
					shortcuts.push(Shortcut { inf, section, line })
				}
				_ => return Err(fail(&place, "a shortcut needs inf, section and line")),
			}
		}
		let mut folders = Vec::new();
		for row in rows(table, "shortcut_folders") {
			let get = |key: &str| {
				row.get(key)
					.and_then(toml::Value::as_str)
					.map(str::to_string)
			};
			match (get("inf"), get("line")) {
				(Some(inf), Some(line)) => folders.push(Folder { inf, line }),
				_ => return Err(fail(&place, "a shortcut folder needs inf and line")),
			}
		}
		Ok(Group {
			id: id.to_string(),
			title: words[0].clone(),
			summary: words[1].clone(),
			user: table
				.get("user")
				.is_none_or(|value| value.as_bool().unwrap_or(true)),
			needs: strings(table, "needs", &place)?,
			addon: table
				.get("addon")
				.and_then(toml::Value::as_bool)
				.unwrap_or(false),
			component: words[2].clone(),
			files,
			absent_after_install: strings(table, "absent_after_install", &place)?,
			shortcuts,
			shortcut_folders: folders,
			registry: strings(table, "registry", &place)?,
			syssetup: strings(table, "syssetup", &place)?,
			installed_bytes: numbers[0],
			parts_bytes: numbers[1],
			disc_bytes: numbers[2],
			allow: strings(table, "allow", &place)?,
		})
	}

	fn rows<'a>(table: &'a toml::Table, key: &str) -> Vec<&'a toml::Table> {
		table
			.get(key)
			.and_then(toml::Value::as_array)
			.into_iter()
			.flatten()
			.filter_map(toml::Value::as_table)
			.collect()
	}

	/// The data in `raw` (a TOML document), checked: unique ids, profiles that name known groups, no group that reaches a protected file,
	/// no file in two groups.
	pub fn parse(raw: &[u8]) -> Result<Data, EngineError> {
		let text = std::str::from_utf8(raw)
			.map_err(|error| fail(NAME, &format!("cannot be read: {error}")))?;
		let document: toml::Table = text
			.parse()
			.map_err(|error: toml::de::Error| fail(NAME, &format!("cannot be read: {error}")))?;
		let header = document.get("data").and_then(toml::Value::as_table);
		let (Some(base_kind), Some(measured_on)) = (
			header
				.and_then(|h| h.get("base_kind"))
				.and_then(toml::Value::as_str),
			header
				.and_then(|h| h.get("measured_on"))
				.and_then(toml::Value::as_str),
		) else {
			return Err(fail("data", "needs base_kind and measured_on"));
		};
		let mut groups: Vec<Group> = Vec::new();
		for table in rows(&document, "group") {
			let found = group(table)?;
			if groups.iter().any(|other| other.id == found.id) {
				return Err(fail(&format!("group {}", found.id), "it is defined twice"));
			}
			groups.push(found);
		}
		let mut profiles: Vec<Profile> = Vec::new();
		for table in rows(&document, "profile") {
			let id = table.get("id").and_then(toml::Value::as_str).unwrap_or("");
			if !is_id(id) || id == "full" || profiles.iter().any(|other| other.id == id) {
				return Err(fail(
					"profile",
					&format!(
						"{} is not a usable profile id",
						crate::disc::inf::py_repr(id)
					),
				));
			}
			let members = strings(table, "groups", &format!("profile {id}"))?;
			for member in &members {
				if !groups.iter().any(|g| g.id == *member && g.user) {
					return Err(fail(
						&format!("profile {id}"),
						&format!(
							"{} is not a group a profile may name",
							crate::disc::inf::py_repr(member)
						),
					));
				}
			}
			let get = |key: &str, default: &str| {
				table
					.get(key)
					.map(|value| {
						value
							.as_str()
							.map_or_else(|| value.to_string(), str::to_string)
					})
					.unwrap_or_else(|| default.to_string())
			};
			profiles.push(Profile {
				id: id.to_string(),
				title: get("title", id),
				summary: get("summary", ""),
				groups: members,
			});
		}
		let data = Data {
			base_kind: base_kind.to_string(),
			measured_on: measured_on.to_string(),
			protected: strings(header.expect("checked above"), "protected", "data")?,
			profiles,
			groups,
			sha256: hex::encode(Sha256::digest(raw)),
		};
		let mut owner: std::collections::BTreeMap<(String, i64), String> = Default::default();
		for group in &data.groups {
			for entry in &group.files {
				if data.is_protected(&entry.name) {
					return Err(EngineError::new(
						"trim.protected",
						format!("group {} names {}, which must stay", group.id, entry.name),
					)
					.with_subject(entry.name.clone()));
				}
				if let Some(other) = owner.get(&entry.key()) {
					return Err(fail(
						&format!("group {}", group.id),
						&format!("{} is also in group {other}", entry.text()),
					));
				}
				owner.insert(entry.key(), group.id.clone());
			}
		}
		Ok(data)
	}

	/// The engine's trim data. The data file ships with the engine, so a bad one is a bug and stops the process.
	pub fn load() -> Data {
		parse(RAW).unwrap_or_else(|error| panic!("the trim data the engine ships is bad: {error}"))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn committed() -> Vec<u8> {
		std::fs::read(
			std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
				.join("../../engine/schema/recipe-schema.json"),
		)
		.unwrap()
	}

	fn entry<'a>(document: &'a Value, key: &str) -> &'a Value {
		document["keys"]
			.as_array()
			.unwrap()
			.iter()
			.find(|entry| entry["key"] == key)
			.unwrap()
	}

	#[test]
	fn the_committed_schema_equals_the_document() {
		let ours = crate::core::canonical::dumps_bytes(&document(), false);
		assert_eq!(ours, committed());
	}

	#[test]
	fn the_schema_has_the_shape_of_interfaces_md() {
		let document = document();
		assert_eq!(document["schema"], 1);
		assert_eq!(document["base_kinds"], json!(["afterglow-fork"]));
		assert_eq!(
			document["engine"],
			json!({"name": "remix-engine", "version": "0.1.0"})
		);
		let scheme = entry(&document, "appearance.scheme");
		assert_eq!(scheme["kind"], "value");
		assert_eq!(scheme["type"], "enum");
		assert_eq!(scheme["choices"].as_array().unwrap().len(), 10);
		assert_eq!(scheme["default"], "dusk");
		assert_eq!(scheme["needs"], json!(["themes-10"]));
		assert_eq!(scheme["lock"], "keys");
		assert_eq!(scheme["test_only"], false);
		assert_eq!(scheme["bases"], json!(["afterglow-fork"]));
		let contrast = entry(&document, "typography.contrast");
		assert_eq!(
			(
				&contrast["min"],
				&contrast["max"],
				&contrast["default"],
				&contrast["needs"]
			),
			(
				&json!(1000),
				&json!(2200),
				&json!(1400),
				&json!(["typography"])
			)
		);
		let shortcuts = entry(&document, "shortcuts");
		assert_eq!(shortcuts["kind"], "array-table");
		assert_eq!(shortcuts["merge"], "replace");
		assert_eq!(shortcuts["lock"], "shortcuts");
		let fields = shortcuts["fields"].as_array().unwrap();
		let name = fields.iter().find(|field| field["key"] == "name").unwrap();
		assert_eq!(
			*name,
			json!({"key": "name", "type": "string", "required": true, "max": 64, "pattern": NAME_PATTERN})
		);
		let place = fields.iter().find(|field| field["key"] == "place").unwrap();
		assert_eq!(place["choices"], json!(["desktop", "programs"]));
		assert_eq!(place["default"], "desktop");
		assert_eq!(entry(&document, "install.computer_name")["test_only"], true);
		for item in document["keys"].as_array().unwrap() {
			if item["kind"] == "value" {
				assert!(
					["string", "bool", "int", "enum", "path", "list", "sha256"]
						.contains(&item["type"].as_str().unwrap())
				);
			}
		}
	}

	#[test]
	fn the_schema_is_built_fast() {
		let started = std::time::Instant::now();
		let _ = document();
		assert!(started.elapsed().as_secs_f64() < 0.2);
	}

	#[test]
	fn registry_targets_and_writes() {
		let targets = registry_targets();
		let has = |root: &str, key: &str, name: &str| {
			targets.contains(&(root.to_string(), key.to_string(), name.to_string()))
		};
		assert!(has("HKCU", "Control Panel\\Desktop", "FontSmoothingGamma"));
		assert!(has(
			"HKLM",
			"Software\\Liminal HQ\\Afterglow Porchlight",
			"Autostart"
		));
		let unique: std::collections::BTreeSet<_> = targets.iter().collect();
		assert_eq!((targets.len(), unique.len()), (31, 31));
		assert!(registry_writes("typography.contrast", &json!(1400), None).is_empty());
		assert_eq!(
			registry_writes("typography.contrast", &json!(1600), None),
			[json!({
				"root": "HKCU",
				"key": "Control Panel\\Desktop",
				"name": "FontSmoothingGamma",
				"type": "REG_DWORD",
				"data": "1600",
				"source": "typography.contrast",
			})]
		);
		let data = |key: &str, value: Value| -> Vec<String> {
			registry_writes(key, &value, None)
				.iter()
				.map(|write| write["data"].as_str().unwrap().to_string())
				.collect()
		};
		assert_eq!(data("mouse.linear", json!(true)), ["0", "0", "0"]);
		let smoothing = registry_writes("typography.smoothing", &json!("cleartype"), None);
		let pairs: Vec<(&str, &str)> = smoothing
			.iter()
			.map(|write| {
				(
					write["name"].as_str().unwrap(),
					write["data"].as_str().unwrap(),
				)
			})
			.collect();
		assert_eq!(pairs, [("FontSmoothing", "2"), ("FontSmoothingType", "2")]);
		assert_eq!(data("typography.smoothing", json!("off")), ["0"]);
		assert_eq!(data("welcome.tour", json!("menu")), ["0"]);
		assert_eq!(data("typography.hinting", json!("none")), ["0"]);
		assert_eq!(data("typography.stem_darkening", json!(false)), ["0"]);
		let run = registry_writes(
			"startup",
			&json!([{"name": "Quill", "command": "q.exe"}]),
			None,
		);
		assert_eq!(
			(&run[0]["name"], &run[0]["data"]),
			(&json!("Quill"), &json!("q.exe"))
		);
	}

	#[test]
	fn the_trim_data_loads_and_checks_itself() {
		let data = trimdata::load();
		assert_eq!(data.base_kind, "afterglow-fork");
		assert_eq!(data.sha256.len(), 64);
		assert!(data.profile("compact").is_some() && data.group("gecko").is_some());
		assert!(data.is_protected("Explorer.EXE") && data.is_protected("aglui-extra.ttf"));
		assert!(!data.is_protected("sol.exe"));
		assert_eq!(
			trimdata::parse(b"[data]\nbase_kind = \"x\"\n")
				.unwrap_err()
				.code,
			"trim.unknown"
		);
	}

	#[test]
	fn fnmatch_reads_stars_marks_and_sets_without_case_folding() {
		use trimdata::fnmatchcase;
		assert!(fnmatchcase("aglui2.ttf", "aglui*.ttf"));
		assert!(fnmatchcase("a", "?"));
		assert!(!fnmatchcase("ab", "?"));
		assert!(
			fnmatchcase("b", "[a-c]") && !fnmatchcase("d", "[a-c]") && fnmatchcase("d", "[!a-c]")
		);
		assert!(!fnmatchcase("A", "a"));
		assert!(fnmatchcase("a[", "a["));
	}

	#[test]
	fn the_rl_keys_say_why() {
		assert!(
			rl_reason("settings.wallpaper")
				.unwrap()
				.contains("guest/reg/")
		);
		assert!(rl_reason("sounds.scheme").is_some() && rl_reason("regional.formats").is_some());
		assert!(
			rl_reason("trim.extra")
				.unwrap()
				.starts_with("Use trim.files")
		);
		assert!(rl_reason("appearance.mood").is_none());
	}
}
