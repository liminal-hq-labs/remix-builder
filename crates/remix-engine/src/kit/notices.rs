// The notices a remix's licence package carries, rendered from the inventory and the resolved recipe so that what the disc says and what
// the package says cannot disagree.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `REMIX-README.txt`, `REMIX-CHANGES.txt`, `SOURCE.txt` and `CREDITS.txt`, as `notices.py` renders them: plain ASCII, CRLF, no dates.
//! `textwrap.wrap` is ported with the rules the notices use (`break_long_words` and `break_on_hyphens` off), not approximated, and
//! `NFKD` folding comes from `unicode-normalization`.

use std::collections::BTreeSet;

use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

use crate::core::errors::EngineError;
use crate::disc::inf::{casefold, strip};
use crate::kit::inventory::truthy;
use crate::recipe::recipe::{Resolved, trim};
use crate::recipe::schema::trimdata::Data;

/// The fork's repository.
pub const FORK_URL: &str = "https://github.com/liminal-hq-labs/afterglow-for-reactos";
/// The line every remix's README starts with.
pub const UNOFFICIAL: &str = "This remix is unofficial. It is not made, endorsed or supported by the ReactOS Project. ReactOS is a trademark of the ReactOS Project.";
/// The line that says this package is not legal advice.
pub const NOT_LEGAL_ADVICE: &str =
	"This package lists what the remix contains and where its source is. It is not legal advice.";
/// The width a line is wrapped to.
pub const WIDTH: usize = 78;
/// What a component the trim leaves off is told.
pub const NOT_INSTALLED: &str = "On the disc, not installed by this remix.";
/// The archive kinds a source's file name may end in.
pub const ARCHIVE_KINDS: [&str; 7] = ["tar.bz2", "tar.gz", "tar.xz", "tar.zst", "tar", "zip", "7z"];

/// `text` as ASCII: each other character becomes its plain letters (an accent is dropped), a dash becomes `-`, anything else `?`.
pub fn ascii_text(text: &str) -> String {
	let mut out = String::new();
	for c in text.chars() {
		if c.is_ascii() {
			out.push(c);
		} else if c == '\u{2013}' || c == '\u{2014}' {
			out.push('-');
		} else {
			let folded: String = std::iter::once(c).nfkd().filter(char::is_ascii).collect();
			out.push_str(if folded.is_empty() { "?" } else { &folded });
		}
	}
	out
}

// ---- textwrap ----------------------------------------------------------------------------------------------------------------------

/// Python's `str.expandtabs(8)`.
fn expand_tabs(text: &str) -> String {
	let mut out = String::new();
	let mut column = 0;
	for c in text.chars() {
		match c {
			'\t' => {
				let fill = 8 - column % 8;
				out.push_str(&" ".repeat(fill));
				column += fill;
			}
			'\n' | '\r' => {
				out.push(c);
				column = 0;
			}
			other => {
				out.push(other);
				column += 1;
			}
		}
	}
	out
}

/// `textwrap.wrap(text, width, initial_indent=…, subsequent_indent=…, break_long_words=False, break_on_hyphens=False)`.
pub fn wrap(text: &str, width: usize, initial: &str, subsequent: &str) -> Vec<String> {
	let munged: String = expand_tabs(text)
		.chars()
		.map(|c| {
			if "\t\n\u{b}\u{c}\r ".contains(c) {
				' '
			} else {
				c
			}
		})
		.collect();
	// Runs of spaces and runs of everything else, kept.
	let mut chunks: Vec<String> = Vec::new();
	for c in munged.chars() {
		match chunks.last_mut() {
			Some(last) if (last.starts_with(' ')) == (c == ' ') => last.push(c),
			_ => chunks.push(c.to_string()),
		}
	}
	chunks.reverse();
	let blank = |chunk: &str| strip(chunk).is_empty();
	let length = |chunk: &str| chunk.chars().count();
	let mut lines: Vec<String> = Vec::new();
	while !chunks.is_empty() {
		let mut current: Vec<String> = Vec::new();
		let mut used = 0usize;
		let indent = if lines.is_empty() {
			initial
		} else {
			subsequent
		};
		let room = width as i64 - indent.chars().count() as i64;
		if !lines.is_empty() && chunks.last().is_some_and(|chunk| blank(chunk)) {
			chunks.pop();
		}
		while let Some(next) = chunks.last() {
			if (used + length(next)) as i64 <= room {
				used += length(next);
				current.push(chunks.pop().expect("a chunk"));
			} else {
				break;
			}
		}
		if chunks.last().is_some_and(|next| length(next) as i64 > room) && current.is_empty() {
			current.push(chunks.pop().expect("a chunk"));
		}
		if current.last().is_some_and(|last| blank(last)) {
			current.pop();
		}
		if !current.is_empty() {
			lines.push(format!("{indent}{}", current.concat()));
		}
	}
	lines
}

/// Lines of a notice, wrapped and joined with CRLF as ASCII bytes.
struct Page {
	lines: Vec<String>,
}

impl Page {
	fn new(title: &str) -> Self {
		let mut page = Self { lines: Vec::new() };
		page.heading(title, '=');
		page
	}

	fn heading(&mut self, text: &str, underline: char) {
		self.blank();
		let shown = ascii_text(text);
		let rule = underline
			.to_string()
			.repeat(shown.chars().count().min(WIDTH));
		self.lines.push(shown);
		self.lines.push(rule);
		self.lines.push(String::new());
	}

	fn para(&mut self, text: &str, indent: &str, first: Option<&str>) {
		let wrapped = wrap(&ascii_text(text), WIDTH, first.unwrap_or(indent), indent);
		if wrapped.is_empty() {
			self.lines.push(String::new());
		} else {
			self.lines.extend(wrapped);
		}
	}

	fn plain(&mut self, text: &str) {
		self.para(text, "", None);
	}

	fn blank(&mut self) {
		if self.lines.last().is_some_and(|last| !last.is_empty()) {
			self.lines.push(String::new());
		}
	}

	fn bytes(mut self) -> Vec<u8> {
		while self.lines.last().is_some_and(String::is_empty) {
			self.lines.pop();
		}
		let mut text = self.lines.join("\r\n");
		text.push_str("\r\n");
		text.into_bytes()
	}
}

fn text(value: &Value) -> String {
	match value {
		Value::String(text) => text.clone(),
		Value::Null => "None".into(),
		other => other.to_string(),
	}
}

fn or(value: Value, fallback: &str) -> String {
	if truthy(&value) {
		text(&value)
	} else {
		fallback.to_string()
	}
}

fn base_line(kit_info: &Value) -> String {
	let commit = kit_info
		.get("fork")
		.and_then(|fork| fork.get("commit"))
		.filter(|commit| truthy(commit));
	match commit {
		Some(commit) => format!(
			"Afterglow for ReactOS, built from the fork's commit {}",
			text(commit)
		),
		None => "Afterglow for ReactOS".into(),
	}
}

fn trim_selection(resolved: &Resolved) -> Result<Option<trim::Selection>, EngineError> {
	let selection = trim::select(
		&trim::Inputs::of(&|key| resolved.value(key)),
		resolved.kit.as_ref(),
	)?;
	Ok(selection.any().then_some(selection))
}

const INDENT: &str = "    ";

/// `REMIX-README.txt`: what the remix is, that it is unofficial, that this is not legal advice, and where the source is.
pub fn render_readme(resolved: &Resolved, kit_info: &Value) -> Result<Vec<u8>, EngineError> {
	let title = or(resolved.value("remix.title"), "This remix");
	let mut page = Page::new(&title);
	page.plain(UNOFFICIAL);
	page.blank();
	page.heading("What this is", '-');
	page.plain(&format!(
		"{title} is a remix of {}, made with Remix Builder. It is a disc of its own: the base disc with the changes listed in REMIX-CHANGES.txt.",
		base_line(kit_info)
	));
	let author = resolved.value("remix.author");
	let version = resolved.value("remix.version");
	let contact = resolved.value("remix.contact");
	page.blank();
	if truthy(&author) {
		page.plain(&format!("Made by: {}", text(&author)));
	}
	if truthy(&version) {
		page.plain(&format!("Version: {}", text(&version)));
	}
	if truthy(&contact) {
		page.plain(&format!("Contact: {}", text(&contact)));
	}
	page.blank();
	page.heading("What is in this package", '-');
	for (name, what) in [
		(
			"README-AFTERGLOW.txt, AFTERGLOW-CHANGES.txt",
			"the notices of the base disc, unchanged",
		),
		("REMIX-README.txt", "this file"),
		("REMIX-CHANGES.txt", "what this remix changes"),
		(
			"inventory.json, INVENTORY.txt",
			"every component, its licence and the files it covers",
		),
		(
			"LICENSES/",
			"the text of every licence named in the inventory",
		),
		(
			"SOURCE.txt",
			"where the corresponding source is, and the written offer",
		),
		("CREDITS.txt", "who made the parts, and every wallpaper"),
	] {
		page.para(&format!("{name}: {what}"), INDENT, Some("  "));
	}
	if trim_selection(resolved)?.is_some() {
		page.blank();
		page.plain(
			"Some programs on the disc are not installed by this remix. They are still on the disc, so their licences and source are listed here as for the rest; REMIX-CHANGES.txt says which.",
		);
	}
	page.blank();
	page.heading("Licences and source", '-');
	page.plain(
		"Each component of the remix keeps its own licence. The inventory says which component covers every file on the disc. SOURCE.txt says where the corresponding source of each component is, and repeats the written offer of the base disc.",
	);
	page.blank();
	page.plain(&format!(
		"The Afterglow fork's own repository is {FORK_URL}."
	));
	page.blank();
	page.heading("Not legal advice", '-');
	page.plain(NOT_LEGAL_ADVICE);
	Ok(page.bytes())
}

/// The part of `REMIX-CHANGES.txt` that says what is left off the installed system, and which ReactOS files were changed to do it.
fn trim_section(page: &mut Page, selection: &trim::Selection, features: Option<&BTreeSet<String>>) {
	let data: &Data = selection.data;
	let groups: Vec<_> = selection
		.groups
		.iter()
		.filter_map(|id| data.group(id))
		.collect();
	page.blank();
	page.heading("Left off the installed system", '-');
	page.plain(
		"Setup installs what the disc's file lists name. This remix takes the lines for the groups below out of those lists, together with the shortcuts, registry values and registrations that point at them, so none of it is installed. The programs are still on the disc, in reactos.cab, which this remix does not change; their licences and sources stay in this package.",
	);
	page.blank();
	for group in &groups {
		let count = group.files.len();
		page.para(
			&format!(
				"{}: {} ({count} file{}).",
				group.title,
				group.summary.trim_end_matches('.'),
				if count == 1 { "" } else { "s" }
			),
			INDENT,
			Some("  - "),
		);
	}
	page.blank();
	page.plain("ReactOS files this remix changes (they stay under the ReactOS licences, in the reactos component):");
	let mut changed = vec!["i386/reactos.inf".to_string()];
	if groups.iter().any(|group| !group.registry.is_empty()) {
		changed.push("i386/registry.inf".into());
	}
	let mut infs: BTreeSet<String> = groups
		.iter()
		.flat_map(|group| {
			group
				.shortcuts
				.iter()
				.map(|item| item.inf.clone())
				.chain(group.shortcut_folders.iter().map(|item| item.inf.clone()))
		})
		.collect();
	if groups.iter().any(|group| !group.syssetup.is_empty()) {
		infs.insert("syssetup.inf".into());
	}
	let removed: BTreeSet<String> = selection
		.entries
		.iter()
		.map(|entry| casefold(&entry.name))
		.collect();
	changed.extend(
		infs.iter()
			.filter(|name| !removed.contains(&casefold(name)))
			.map(|name| format!("inf/{name} (in remix.cab)")),
	);
	for name in changed {
		page.para(&name, INDENT, Some("  - "));
	}
	if trim::switch_wanted(selection, features) {
		page.blank();
		let left: Vec<&str> = selection
			.groups
			.iter()
			.filter_map(|id| data.group(id))
			.filter(|group| group.addon)
			.map(|group| group.title.as_str())
			.collect();
		page.plain(&format!(
			"Add-ons left off: {}. The remix sets {} to 0 under HKLM\\{}, so Setup does not ask to download what was left off.",
			left.join(", "),
			trim::ADDONS_VALUE,
			trim::ADDONS_KEY
		));
	}
	if !selection.kept_addons.is_empty() {
		page.blank();
		let kept: Vec<&str> = selection
			.kept_addons
			.iter()
			.filter_map(|id| data.group(id).map(|group| group.title.as_str()))
			.collect();
		page.plain(&format!(
			"Left on the disc and installed by Setup: {}. A disc installed by hand would ask to download an add-on that was left off.",
			kept.join(", ")
		));
	}
}

/// `REMIX-CHANGES.txt`: what the recipe changes from the base, in the words `explain` uses.
pub fn render_changes(resolved: &Resolved) -> Result<Vec<u8>, EngineError> {
	let title = or(resolved.value("remix.title"), "This remix");
	let mut page = Page::new(&format!("{title}: what this remix changes"));
	let changes = resolved.changed();
	page.plain(
		"These are the changes this remix makes to the Afterglow disc it is built on. The changes of the base disc itself are in AFTERGLOW-CHANGES.txt.",
	);
	page.blank();
	if changes.is_empty() {
		page.plain("This remix changes nothing: the disc is the base as it is.");
	}
	for change in &changes {
		page.para(
			&format!("{}.", change.words.trim_end_matches('.')),
			INDENT,
			Some("  - "),
		);
		if !change.where_.is_empty() {
			page.para(&format!("Where: {}", change.where_), INDENT, None);
		}
	}
	if let Some(selection) = trim_selection(resolved)? {
		trim_section(
			&mut page,
			&selection,
			trim::features_of(resolved.kit.as_ref()),
		);
	}
	Ok(page.bytes())
}

/// The path of a URL as Python's `urlparse(url).path` reads it.
fn url_path(url: &str) -> String {
	let cleaned: String = url
		.trim_start_matches(|c: char| c <= ' ')
		.chars()
		.filter(|c| !matches!(c, '\t' | '\r' | '\n'))
		.collect();
	let mut rest = cleaned.as_str();
	if let Some(at) = rest.find(':') {
		let scheme = &rest[..at];
		if scheme
			.chars()
			.next()
			.is_some_and(|c| c.is_ascii_alphabetic())
			&& scheme
				.chars()
				.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
		{
			rest = &rest[at + 1..];
		}
	}
	if let Some(after) = rest.strip_prefix("//") {
		let end = after.find(['/', '?', '#']).unwrap_or(after.len());
		rest = &after[end..];
	}
	let rest = rest.split('#').next().unwrap_or("");
	let rest = rest.split('?').next().unwrap_or("");
	let from = rest.rfind('/').unwrap_or(0);
	match rest[from..].find(';') {
		Some(at) => rest[..from + at].to_string(),
		None => rest.to_string(),
	}
}

/// The name `remix-sources` gives a packaged source: `<id>-<first eight of its SHA-256>.<kind>`; `remix-folder.tar` for the remix
/// folder. `None` when the source has no measured SHA-256 yet, so its name is not known.
pub fn packaged_name(entry: &Value) -> Option<String> {
	let id = text(&entry["id"]);
	if id == "remix-folder" {
		return Some("remix-folder.tar".into());
	}
	let sha256 = entry.get("sha256").filter(|value| truthy(value))?;
	let sha256 = text(sha256);
	let url = entry.get("url").filter(|value| truthy(value)).map(text);
	let path = url_path(&url.unwrap_or_default());
	let last = path.rsplit('/').next().unwrap_or("").to_lowercase();
	let kind = ARCHIVE_KINDS
		.iter()
		.find(|kind| last.ends_with(&format!(".{kind}")))
		.copied()
		.unwrap_or("tar");
	let ident: String = id
		.chars()
		.map(|c| {
			if c.is_ascii_alphanumeric() || c == '-' {
				c
			} else {
				'-'
			}
		})
		.collect();
	Some(format!(
		"{ident}-{}.{kind}",
		sha256.chars().take(8).collect::<String>()
	))
}

/// `1,234` as Python's `f"{number:,}"`.
fn grouped(number: i64) -> String {
	let digits = number.unsigned_abs().to_string();
	let mut out = String::new();
	for (at, c) in digits.chars().enumerate() {
		if at > 0 && (digits.len() - at).is_multiple_of(3) {
			out.push(',');
		}
		out.push(c);
	}
	if number < 0 {
		out.insert(0, '-');
	}
	out
}

fn size_text(number: &Value) -> String {
	match number.as_i64() {
		Some(count) => format!("{} bytes", grouped(count)),
		None => "size not measured yet".into(),
	}
}

/// `all`, `some` or `none`: how much of the kit's fetchable sources the remix packages.
pub fn packaging(resolved: &Resolved, catalogue: &[Value]) -> &'static str {
	let included: BTreeSet<String> = list(&resolved.value("sources.include"))
		.into_iter()
		.collect();
	let fetchable: BTreeSet<String> = catalogue
		.iter()
		.filter(|entry| entry.get("fetchable").is_none_or(truthy))
		.map(|entry| text(&entry["id"]))
		.collect();
	if included.is_empty() {
		"none"
	} else if fetchable.is_subset(&included) {
		"all"
	} else {
		"some"
	}
}

fn list(value: &Value) -> Vec<String> {
	value.as_array().into_iter().flatten().map(text).collect()
}

/// `SOURCE.txt`: where each component's source is, which sources are packaged (all, some or none) and the written offer.
pub fn render_source(
	resolved: &Resolved,
	kit_info: &Value,
	inventory: &Value,
	catalogue: &[Value],
) -> Vec<u8> {
	let included = list(&resolved.value("sources.include"));
	let variant = packaging(resolved, catalogue);
	let mut page = Page::new("Corresponding source");
	page.plain(&format!(
		"The corresponding source of the programs on this disc. The base is {}; the remix adds its own components.",
		base_line(kit_info)
	));
	page.blank();
	page.heading("Components", '-');
	for component in inventory["components"].as_array().into_iter().flatten() {
		page.para(&text(&component["name"]), "    ", Some("  * "));
		page.para(
			&format!(
				"Version: {}",
				or(component["version"].clone(), "not stated")
			),
			"    ",
			None,
		);
		page.para(
			&format!("Licence: {}", text(&component["licence"])),
			"    ",
			None,
		);
		page.para(
			&format!(
				"Source: {}",
				or(component["source"].clone(), "no source note was given")
			),
			"    ",
			None,
		);
		if component.get("installed") == Some(&Value::Bool(false)) {
			page.para(NOT_INSTALLED, "    ", None);
		}
	}
	page.blank();
	page.heading("Source packaged with this remix", '-');
	if variant == "none" {
		page.plain("No source archives are packaged with this remix. Use the addresses above, or the written offer below.");
	} else {
		let lead = if variant == "all" {
			"Every source the base lists is packaged"
		} else {
			"Some of the sources are packaged"
		};
		page.plain(&format!(
			"{lead}, in the source folder beside the disc (not on the disc):"
		));
		for source_id in &included {
			let Some(entry) = catalogue
				.iter()
				.find(|entry| text(&entry["id"]) == *source_id)
			else {
				page.para(
					&format!("{source_id}: not in the kit's catalogue"),
					"    ",
					Some("  * "),
				);
				continue;
			};
			let place = match packaged_name(entry) {
				Some(file) => format!("source/{file}"),
				None => "in the source folder, named once its SHA-256 is measured".into(),
			};
			page.para(
				&format!("{}: {place}", text(&entry["name"])),
				"    ",
				Some("  * "),
			);
			page.para(
				&format!(
					"SHA-256: {} ({})",
					or(
						entry.get("sha256").cloned().unwrap_or(Value::Null),
						"not measured yet"
					),
					size_text(entry.get("size").unwrap_or(&Value::Null))
				),
				"    ",
				None,
			);
		}
		if variant == "some" {
			page.blank();
			page.plain("The rest are not packaged. Their addresses:");
			for entry in catalogue
				.iter()
				.filter(|entry| !included.contains(&text(&entry["id"])))
			{
				page.para(
					&format!("{}: {}", text(&entry["name"]), text(&entry["url"])),
					"    ",
					Some("  * "),
				);
			}
		}
		page.blank();
		page.plain("The written offer below stays in force for anyone who received the disc without the source folder.");
	}
	page.blank();
	page.heading("Written offer", '-');
	page.plain(&format!(
		"The complete source of the base disc is the repository {FORK_URL}: the ReactOS 0.4.16 release plus Liminal HQ's patches. If you received this disc and cannot get the source from the repository, Liminal HQ Labs will give you a copy of the corresponding source for the programs on this disc that are under the GNU General Public License or the GNU Lesser General Public License. Ask in the repository's issue tracker and name the disc or ISO you have. This offer is valid for at least three years from the date you received the disc, and any charge will be no more than the cost of physically providing the copy."
	));
	let contact = resolved.value("remix.contact");
	if truthy(&contact) {
		page.blank();
		page.plain(&format!(
			"For the remixer's own changes and files, contact: {}",
			text(&contact)
		));
	}
	page.bytes()
}

/// `CREDITS.txt`: every component's credit lines, and a line for every wallpaper (the base's and the remix's).
pub fn render_credits(
	resolved: &Resolved,
	inventory: &Value,
	base_info: Option<&Value>,
) -> Vec<u8> {
	let mut page = Page::new("Credits");
	page.heading("Components", '-');
	let components = || inventory["components"].as_array().into_iter().flatten();
	for component in components() {
		page.para(&text(&component["name"]), "    ", Some("  * "));
		page.para(
			&format!(
				"Licence: {}. Copyright: {}",
				text(&component["licence"]),
				or(component["copyright"].clone(), "not stated")
			),
			"    ",
			None,
		);
		for credit in component["credits"].as_array().into_iter().flatten() {
			page.para(&text(credit), "    ", None);
		}
		if component.get("installed") == Some(&Value::Bool(false)) {
			page.para(NOT_INSTALLED, "    ", None);
		}
	}
	let themes = components().find(|component| component["id"] == "afterglow-themes");
	page.blank();
	page.heading("Wallpapers", '-');
	let wallpapers = base_info
		.and_then(|info| info.get("wallpapers"))
		.and_then(Value::as_array)
		.cloned()
		.unwrap_or_default();
	for wallpaper in &wallpapers {
		let who = match themes {
			Some(themes) => format!(
				"Afterglow wallpaper, {}, copyright {}",
				text(&themes["licence"]),
				text(&themes["copyright"])
			),
			None => "Afterglow wallpaper, see README-AFTERGLOW.txt".into(),
		};
		page.para(
			&format!("{}: {who}", text(&wallpaper["name"])),
			"    ",
			Some("  * "),
		);
	}
	let author = resolved.value("remix.author");
	for row in resolved.tables("wallpapers.extra") {
		let source = text(&row["source"]);
		let name = match row.get("name").filter(|name| truthy(name)) {
			Some(name) => text(name),
			None => {
				let leaf = source.rsplit('/').next().unwrap_or("");
				leaf.rsplit_once('.')
					.map_or(leaf, |(stem, _)| stem)
					.to_string()
			}
		};
		let owner = row
			.get("component")
			.and_then(Value::as_str)
			.and_then(|id| components().find(|component| component["id"] == id));
		let who = format!("added by {}", or(author.clone(), "the remixer"));
		let licence = match owner {
			Some(component) => format!(
				"{}, copyright {}",
				text(&component["licence"]),
				or(component["copyright"].clone(), "not stated")
			),
			None => "licence not declared".into(),
		};
		let picture = match row.get("original").filter(|original| truthy(original)) {
			Some(original) => format!(", from {}", text(original)),
			None => String::new(),
		};
		page.para(
			&format!("{name}: {who}, {licence}{picture}"),
			"    ",
			Some("  * "),
		);
	}
	page.bytes()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn non_ascii_text_becomes_ascii() {
		assert_eq!(
			ascii_text("Caf\u{e9} \u{2014} \u{65e5}\u{672c}"),
			"Cafe - ??"
		);
		assert_eq!(ascii_text("a\u{2026}b"), "a...b");
		assert_eq!(ascii_text("\u{ff21}"), "A");
	}

	#[test]
	fn wrap_keeps_long_words_whole_and_drops_the_blanks_at_a_break() {
		let lines = wrap("aaa bbb ccc", 7, "  ", "    ");
		assert_eq!(lines, ["  aaa", "    bbb", "    ccc"]);
		let lines = wrap("short averyveryverylongword end", 10, "", "");
		assert_eq!(lines, ["short", "averyveryverylongword", "end"]);
		assert!(wrap("   ", 10, "", "").is_empty());
		assert_eq!(wrap("a\tb", 20, "", ""), ["a       b"]);
		assert_eq!(wrap("two  spaces", 40, "", ""), ["two  spaces"]);
		assert_eq!(wrap("  lead", 40, "> ", "  "), [">   lead"]);
	}

	#[test]
	fn packaged_names_are_the_ones_remix_sources_writes() {
		use serde_json::json;
		for (entry, name) in [
			(
				json!({"id": "reactos", "url": "https://x.invalid/a/reactos-0.4.16.tar.gz?dl=1", "sha256": format!("3f2a9c41{}", "0".repeat(56))}),
				"reactos-3f2a9c41.tar.gz",
			),
			(
				json!({"id": "wine-gecko", "url": "https://x.invalid/gecko.TAR.BZ2", "sha256": "cd".repeat(32)}),
				"wine-gecko-cdcdcdcd.tar.bz2",
			),
			(
				json!({"id": "odd_id.x", "url": "https://x.invalid/blob", "sha256": "ef".repeat(32)}),
				"odd-id-x-efefefef.tar",
			),
			(
				json!({"id": "remix-folder", "url": null, "sha256": null}),
				"remix-folder.tar",
			),
		] {
			assert_eq!(packaged_name(&entry).as_deref(), Some(name));
		}
		assert_eq!(packaged_name(&json!({"id": "x", "sha256": null})), None);
	}

	#[test]
	fn urls_and_numbers_read_as_python_reads_them() {
		assert_eq!(url_path("https://h/a/b.tar;v=1?x#y"), "/a/b.tar");
		assert_eq!(url_path("no-scheme/file.zip"), "no-scheme/file.zip");
		assert_eq!(grouped(1234567), "1,234,567");
		assert_eq!(grouped(12), "12");
		assert_eq!(size_text(&Value::Null), "size not measured yet");
	}
}
