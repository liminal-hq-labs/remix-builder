# The notices a remix's licence package carries, rendered from the inventory and the resolved recipe so that what the disc says and what
# the package says cannot disagree: `REMIX-README.txt`, `REMIX-CHANGES.txt`, `SOURCE.txt` and `CREDITS.txt`. Plain ASCII, CRLF, no dates.
#
# (c) Copyright 2026 Liminal HQ, Scott Morris
# SPDX-License-Identifier: Apache-2.0 OR MIT
import textwrap
import unicodedata
from urllib.parse import urlparse

from .trim import resolve as trimresolve

FORK_URL = "https://github.com/liminal-hq-labs/afterglow-for-reactos"
UNOFFICIAL = (
	"This remix is unofficial. It is not made, endorsed or supported by the ReactOS Project. ReactOS is a trademark of the ReactOS Project."
)
NOT_LEGAL_ADVICE = "This package lists what the remix contains and where its source is. It is not legal advice."
WIDTH = 78
NOT_INSTALLED = "On the disc, not installed by this remix."


def ascii_text(text: str) -> str:
	"""`text` as ASCII: each other character becomes its plain letters (an accent is dropped), a dash becomes `-`, anything else `?`."""
	out = []
	for char in text:
		if ord(char) < 128:
			out.append(char)
		elif char in "\u2013\u2014":
			out.append("-")
		else:
			out.append(unicodedata.normalize("NFKD", char).encode("ascii", "ignore").decode("ascii") or "?")
	return "".join(out)


class _Page:
	"""Lines of a notice, wrapped and joined with CRLF as ASCII bytes."""

	def __init__(self, title: str):
		self.lines: list[str] = []
		self.heading(title, "=")

	def heading(self, text: str, underline: str = "-") -> None:
		self.blank()
		self.lines += [ascii_text(text), underline * min(len(ascii_text(text)), WIDTH)]
		self.lines.append("")

	def para(self, text: str, indent: str = "", first: str | None = None) -> None:
		wrapped = textwrap.wrap(
			ascii_text(text),
			WIDTH,
			initial_indent=indent if first is None else first,
			subsequent_indent=indent,
			break_long_words=False,
			break_on_hyphens=False,
		)
		self.lines += wrapped or [""]

	def line(self, text: str = "") -> None:
		self.lines.append(ascii_text(text))

	def blank(self) -> None:
		if self.lines and self.lines[-1] != "":
			self.lines.append("")

	def bytes(self) -> bytes:
		while self.lines and self.lines[-1] == "":
			self.lines.pop()
		return ("\r\n".join(self.lines) + "\r\n").encode("ascii")


def _base_line(kit_info: dict) -> str:
	fork = kit_info.get("fork") or {}
	commit = fork.get("commit")
	return f"Afterglow for ReactOS, built from the fork's commit {commit}" if commit else "Afterglow for ReactOS"


def render_readme(resolved, kit_info: dict) -> bytes:
	"""`REMIX-README.txt`: what the remix is, that it is unofficial, that this is not legal advice, and where the source is."""
	title = resolved.value("remix.title") or "This remix"
	page = _Page(title)
	page.para(UNOFFICIAL)
	page.blank()
	page.heading("What this is")
	page.para(
		f"{title} is a remix of {_base_line(kit_info)}, made with Remix Builder. It is a disc of its own: the base disc with "
		"the changes listed in REMIX-CHANGES.txt."
	)
	author = resolved.value("remix.author")
	version = resolved.value("remix.version")
	contact = resolved.value("remix.contact")
	page.blank()
	if author:
		page.para(f"Made by: {author}")
	if version:
		page.para(f"Version: {version}")
	if contact:
		page.para(f"Contact: {contact}")
	page.blank()
	page.heading("What is in this package")
	for name, what in (
		("README-AFTERGLOW.txt, AFTERGLOW-CHANGES.txt", "the notices of the base disc, unchanged"),
		("REMIX-README.txt", "this file"),
		("REMIX-CHANGES.txt", "what this remix changes"),
		("inventory.json, INVENTORY.txt", "every component, its licence and the files it covers"),
		("LICENSES/", "the text of every licence named in the inventory"),
		("SOURCE.txt", "where the corresponding source is, and the written offer"),
		("CREDITS.txt", "who made the parts, and every wallpaper"),
	):
		page.para(f"{name}: {what}", indent=" " * 4, first="  ")
	if _trim_selection(resolved):
		page.blank()
		page.para(
			"Some programs on the disc are not installed by this remix. They are still on the disc, so their licences and source are "
			"listed here as for the rest; REMIX-CHANGES.txt says which."
		)
	page.blank()
	page.heading("Licences and source")
	page.para(
		"Each component of the remix keeps its own licence. The inventory says which component covers every file on the disc. "
		"SOURCE.txt says where the corresponding "
		"source of each component is, and repeats the written offer of the base disc."
	)
	page.blank()
	page.para(f"The Afterglow fork's own repository is {FORK_URL}.")
	page.blank()
	page.heading("Not legal advice")
	page.para(NOT_LEGAL_ADVICE)
	return page.bytes()


def _trim_selection(resolved):
	selection = trimresolve.selection_of(resolved)
	return selection if selection else None


def _trim_section(page: "_Page", selection, features=None) -> None:
	"""The part of `REMIX-CHANGES.txt` that says what is left off the installed system, and which ReactOS files were changed to do it."""
	data = selection.data
	groups = [data.groups[group_id] for group_id in selection.groups]
	page.blank()
	page.heading("Left off the installed system")
	page.para(
		"Setup installs what the disc's file lists name. This remix takes the lines for the groups below out of those lists, together with "
		"the shortcuts, registry values and registrations that point at them, so none of it is installed. The programs are still on the "
		"disc, in reactos.cab, which this remix does not change; their licences and sources stay in this package."
	)
	page.blank()
	for group in groups:
		count = len(group.files)
		page.para(f"{group.title}: {group.summary.rstrip('.')} ({count} file{'s' if count != 1 else ''}).", indent=" " * 4, first="  - ")
	page.blank()
	page.para("ReactOS files this remix changes (they stay under the ReactOS licences, in the reactos component):")
	changed = ["i386/reactos.inf"]
	if any(group.registry for group in groups):
		changed.append("i386/registry.inf")
	infs = {item.inf for group in groups for item in (*group.shortcuts, *group.shortcut_folders)}
	if any(group.syssetup for group in groups):
		infs.add("syssetup.inf")
	removed = {entry.name.casefold() for entry in selection.entries}
	changed += [f"inf/{name} (in remix.cab)" for name in sorted(infs) if name.casefold() not in removed]
	for name in changed:
		page.para(name, indent=" " * 4, first="  - ")
	if trimresolve.switch_wanted(selection, features):
		page.blank()
		left = ", ".join(data.groups[group_id].title for group_id in selection.groups if data.groups[group_id].addon)
		page.para(
			f"Add-ons left off: {left}. The remix sets {trimresolve.ADDONS_VALUE} to 0 under HKLM\\{trimresolve.ADDONS_KEY}, so Setup "
			"does not ask to download what was left off."
		)
	if selection.kept_addons:
		page.blank()
		kept = ", ".join(data.groups[group_id].title for group_id in selection.kept_addons)
		page.para(
			f"Left on the disc and installed by Setup: {kept}. A disc installed by hand would ask to download an add-on that was left off."
		)


def render_changes(resolved) -> bytes:
	"""`REMIX-CHANGES.txt`: what the recipe changes from the base, in the words `explain` uses."""
	title = resolved.value("remix.title") or "This remix"
	page = _Page(f"{title}: what this remix changes")
	changes = resolved.changed()
	page.para(
		"These are the changes this remix makes to the Afterglow disc it is built on. The changes of the base disc "
		"itself are in AFTERGLOW-CHANGES.txt."
	)
	page.blank()
	if not changes:
		page.para("This remix changes nothing: the disc is the base as it is.")
	for change in changes:
		page.para(f"{change.words.rstrip('.')}.", indent=" " * 4, first="  - ")
		if change.where:
			page.para(f"Where: {change.where}", indent=" " * 4)
	selection = _trim_selection(resolved)
	if selection:
		_trim_section(page, selection, trimresolve.features_of(resolved.kit))
	return page.bytes()


ARCHIVE_KINDS = ("tar.bz2", "tar.gz", "tar.xz", "tar.zst", "tar", "zip", "7z")


def packaged_name(entry: dict) -> str | None:
	"""The name `remix-sources` gives a packaged source: `<id>-<first eight of its SHA-256>.<kind>`;
	`remix-folder.tar` for the remix folder.

	None when the source has no measured SHA-256 yet, so its name is not known.
	"""
	if entry["id"] == "remix-folder":
		return "remix-folder.tar"
	sha256 = entry.get("sha256")
	if not sha256:
		return None
	last = urlparse(entry.get("url") or "").path.rsplit("/", 1)[-1].lower()
	kind = next((kind for kind in ARCHIVE_KINDS if last.endswith(f".{kind}")), "tar")
	ident = "".join(c if c.isascii() and (c.isalnum() or c == "-") else "-" for c in entry["id"])
	return f"{ident}-{sha256[:8]}.{kind}"


def _size(number) -> str:
	return "size not measured yet" if number is None else f"{number:,} bytes"


def packaging(resolved, catalogue: list[dict]) -> str:
	"""`all`, `some` or `none`: how much of the kit's fetchable sources the remix packages."""
	included = set(resolved.value("sources.include"))
	fetchable = {entry["id"] for entry in catalogue if entry.get("fetchable", True)}
	if not included:
		return "none"
	return "all" if fetchable <= included else "some"


def render_source(resolved, kit_info: dict, inventory: dict, catalogue: list[dict] | None = None) -> bytes:
	"""`SOURCE.txt`: where each component's source is, which sources are packaged (all, some or none) and the written offer."""
	catalogue = catalogue or []
	included = resolved.value("sources.include")
	by_id = {entry["id"]: entry for entry in catalogue}
	variant = packaging(resolved, catalogue)
	page = _Page("Corresponding source")
	page.para(
		f"The corresponding source of the programs on this disc. The base is {_base_line(kit_info)}; the remix adds its own components."
	)
	page.blank()
	page.heading("Components")
	for component in inventory["components"]:
		page.para(component["name"], first="  * ", indent="    ")
		page.para(f"Version: {component['version'] or 'not stated'}", indent="    ")
		page.para(f"Licence: {component['licence']}", indent="    ")
		page.para(f"Source: {component['source'] or 'no source note was given'}", indent="    ")
		if component.get("installed") is False:
			page.para(NOT_INSTALLED, indent="    ")
	page.blank()
	page.heading("Source packaged with this remix")
	if variant == "none":
		page.para("No source archives are packaged with this remix. Use the addresses above, or the written offer below.")
	else:
		lead = "Every source the base lists is packaged" if variant == "all" else "Some of the sources are packaged"
		page.para(f"{lead}, in the source folder beside the disc (not on the disc):")
		for source_id in included:
			entry = by_id.get(source_id)
			if entry is None:
				page.para(f"{source_id}: not in the kit's catalogue", first="  * ", indent="    ")
				continue
			file_name = packaged_name(entry)
			where = f"source/{file_name}" if file_name else "in the source folder, named once its SHA-256 is measured"
			page.para(f"{entry['name']}: {where}", first="  * ", indent="    ")
			page.para(f"SHA-256: {entry.get('sha256') or 'not measured yet'} ({_size(entry.get('size'))})", indent="    ")
		if variant == "some":
			left = [entry for entry in catalogue if entry["id"] not in included]
			page.blank()
			page.para("The rest are not packaged. Their addresses:")
			for entry in left:
				page.para(f"{entry['name']}: {entry['url']}", first="  * ", indent="    ")
		page.blank()
		page.para("The written offer below stays in force for anyone who received the disc without the source folder.")
	page.blank()
	page.heading("Written offer")
	page.para(
		f"The complete source of the base disc is the repository {FORK_URL}: the ReactOS 0.4.16 release plus Liminal HQ's patches. "
		"If you received this disc and cannot get the source from the repository, Liminal HQ Labs will give you a copy of the "
		"corresponding source for the programs on this disc that are under the GNU General Public License or the GNU Lesser General "
		"Public License. Ask in the repository's issue tracker and name the disc or ISO you have. This offer is valid for at least "
		"three years from the date you received the disc, and any charge will be no more than the cost of physically providing the copy."
	)
	contact = resolved.value("remix.contact")
	if contact:
		page.blank()
		page.para(f"For the remixer's own changes and files, contact: {contact}")
	return page.bytes()


def render_credits(resolved, inventory: dict, base_info: dict | None = None) -> bytes:
	"""`CREDITS.txt`: every component's credit lines, and a line for every wallpaper (the base's and the remix's)."""
	page = _Page("Credits")
	page.heading("Components")
	for component in inventory["components"]:
		page.para(component["name"], first="  * ", indent="    ")
		page.para(f"Licence: {component['licence']}. Copyright: {component['copyright'] or 'not stated'}", indent="    ")
		for credit in component["credits"]:
			page.para(credit, indent="    ")
		if component.get("installed") is False:
			page.para(NOT_INSTALLED, indent="    ")
	themes = next((component for component in inventory["components"] if component["id"] == "afterglow-themes"), None)
	page.blank()
	page.heading("Wallpapers")
	for wallpaper in (base_info or {}).get("wallpapers", []):
		who = (
			f"Afterglow wallpaper, {themes['licence']}, copyright {themes['copyright']}"
			if themes
			else "Afterglow wallpaper, see README-AFTERGLOW.txt"
		)
		page.para(f"{wallpaper['name']}: {who}", first="  * ", indent="    ")
	owners = {component["id"]: component for component in inventory["components"]}
	author = resolved.value("remix.author")
	for row in resolved.tables("wallpapers.extra"):
		name = row.get("name") or row["source"].rsplit("/", 1)[-1].rsplit(".", 1)[0]
		component = owners.get(row.get("component", ""))
		who = f"added by {author or 'the remixer'}"
		licence = f"{component['licence']}, copyright {component['copyright'] or 'not stated'}" if component else "licence not declared"
		picture = f", from {row['original']}" if row.get("original") else ""
		page.para(f"{name}: {who}, {licence}{picture}", first="  * ", indent="    ")
	return page.bytes()
