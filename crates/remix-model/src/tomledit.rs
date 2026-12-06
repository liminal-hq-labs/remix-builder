// Editing remix.toml with toml_edit so comments, key order and whitespace survive.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Low-level edits of the recipe document. A new table goes at its place in the order of the
//! schema's keys: before the first existing table that comes later, or at the end.

use toml_edit::{ArrayOfTables, DocumentMut, Item, Table, Value};

/// Where a table sorts: its top-level table's place in the schema's order, then its depth.
fn rank(order: &[String], path: &[String]) -> (usize, usize) {
	let group = path
		.first()
		.and_then(|first| order.iter().position(|name| name == first))
		.unwrap_or(order.len());
	(group, path.len())
}

fn walk(table: &Table, path: &mut Vec<String>, out: &mut Vec<(Vec<String>, isize)>) {
	for (key, item) in table.iter() {
		match item {
			Item::Table(inner) => {
				path.push(key.to_string());
				if let Some(position) = inner.position() {
					out.push((path.clone(), position));
				}
				walk(inner, path, out);
				path.pop();
			}
			Item::ArrayOfTables(array) => {
				for inner in array.iter() {
					path.push(key.to_string());
					if let Some(position) = inner.position() {
						out.push((path.clone(), position));
					}
					walk(inner, path, out);
					path.pop();
				}
			}
			_ => {}
		}
	}
}

fn bump(table: &mut Table, from: isize) {
	for (_, item) in table.iter_mut() {
		match item {
			Item::Table(inner) => {
				if let Some(position) = inner.position()
					&& position >= from
				{
					inner.set_position(Some(position + 1));
				}
				bump(inner, from);
			}
			Item::ArrayOfTables(array) => {
				for inner in array.iter_mut() {
					if let Some(position) = inner.position()
						&& position >= from
					{
						inner.set_position(Some(position + 1));
					}
					bump(inner, from);
				}
			}
			_ => {}
		}
	}
}

/// The position for a new table at `path`, with every later table moved down one.
pub fn place(doc: &mut DocumentMut, order: &[String], path: &[String]) -> isize {
	let mut tables = Vec::new();
	walk(doc.as_table(), &mut Vec::new(), &mut tables);
	tables.sort_by_key(|(_, position)| *position);
	let wanted = rank(order, path);
	let before = tables
		.iter()
		.find(|(existing, _)| rank(order, existing) > wanted)
		.map(|(_, position)| *position);
	match before {
		Some(position) => {
			bump(doc.as_table_mut(), position);
			position
		}
		None => tables.last().map(|(_, position)| position + 1).unwrap_or(0),
	}
}

fn table_at<'a>(doc: &'a DocumentMut, path: &[&str]) -> Option<&'a Table> {
	let mut table = doc.as_table();
	for part in path {
		table = table.get(part)?.as_table()?;
	}
	Some(table)
}

/// The table at `path`, made (with its parents) when it is not there.
pub fn ensure_table<'a>(
	doc: &'a mut DocumentMut,
	order: &[String],
	path: &[&str],
) -> &'a mut Table {
	for depth in 1..=path.len() {
		if table_at(doc, &path[..depth]).is_none() {
			let owned: Vec<String> = path[..depth].iter().map(|part| part.to_string()).collect();
			let position = place(doc, order, &owned);
			let mut parent = doc.as_table_mut();
			for part in &path[..depth - 1] {
				parent = parent
					.get_mut(part)
					.and_then(Item::as_table_mut)
					.expect("the parent exists");
			}
			let mut table = Table::new();
			table.set_implicit(true);
			table.set_position(Some(position));
			parent.insert(path[depth - 1], Item::Table(table));
		}
	}
	let mut table = doc.as_table_mut();
	for part in path {
		table = table
			.get_mut(part)
			.and_then(Item::as_table_mut)
			.expect("the table exists");
	}
	table
}

/// Sets `table[key]`, keeping the old value's comments on the same line.
pub fn set_value(table: &mut Table, key: &str, mut value: Value) {
	if let Some(old) = table.get(key).and_then(Item::as_value) {
		*value.decor_mut() = old.decor().clone();
	} else {
		value.decor_mut().set_prefix(" ");
	}
	table.insert(key, Item::Value(value));
}

/// The item at the dotted `key`.
pub fn get<'a>(doc: &'a DocumentMut, key: &str) -> Option<&'a Item> {
	let mut parts: Vec<&str> = key.split('.').collect();
	let last = parts.pop()?;
	table_at(doc, &parts)?.get(last)
}

/// Sets the value at the dotted `key`, making its table when needed.
pub fn set(doc: &mut DocumentMut, order: &[String], key: &str, value: Value) {
	let mut parts: Vec<&str> = key.split('.').collect();
	let last = parts.pop().unwrap_or("");
	if parts.is_empty() {
		set_value(doc.as_table_mut(), last, value);
	} else {
		set_value(ensure_table(doc, order, &parts), last, value);
	}
}

/// Removes the value at the dotted `key` and any table it leaves empty. True when it was there.
pub fn unset(doc: &mut DocumentMut, key: &str) -> bool {
	let mut parts: Vec<&str> = key.split('.').collect();
	let Some(last) = parts.pop() else {
		return false;
	};
	let removed = {
		let mut table = doc.as_table_mut();
		for part in &parts {
			match table.get_mut(part).and_then(Item::as_table_mut) {
				Some(inner) => table = inner,
				None => return false,
			}
		}
		table.remove(last).is_some()
	};
	if removed {
		prune(doc.as_table_mut(), &parts);
	}
	removed
}

/// Removes empty tables along `path`, deepest first.
fn prune(root: &mut Table, path: &[&str]) {
	for depth in (1..=path.len()).rev() {
		let mut table = &mut *root;
		for part in &path[..depth - 1] {
			table = table
				.get_mut(part)
				.and_then(Item::as_table_mut)
				.expect("the parent exists");
		}
		let empty = table
			.get(path[depth - 1])
			.and_then(Item::as_table)
			.is_some_and(|inner| inner.is_empty());
		if empty {
			table.remove(path[depth - 1]);
		} else {
			break;
		}
	}
}

/// The entries of the array of tables at the dotted `key`.
pub fn entries<'a>(doc: &'a DocumentMut, key: &str) -> Vec<&'a Table> {
	get(doc, key)
		.and_then(Item::as_array_of_tables)
		.map(|array| array.iter().collect())
		.unwrap_or_default()
}

/// Adds an entry to the array of tables at the dotted `key`, in its place in the order.
pub fn push_entry(doc: &mut DocumentMut, order: &[String], key: &str, mut entry: Table) {
	let path: Vec<String> = key.split('.').map(str::to_string).collect();
	let (last, parents) = path.split_last().expect("a key has a segment");
	let parent_path: Vec<&str> = parents.iter().map(String::as_str).collect();
	// The parent tables first, so the entry sorts after them.
	if !parent_path.is_empty() {
		ensure_table(doc, order, &parent_path);
	}
	let position = place(doc, order, &path);
	entry.set_position(Some(position));
	let parent = if parent_path.is_empty() {
		doc.as_table_mut()
	} else {
		ensure_table(doc, order, &parent_path)
	};
	if parent
		.get(last)
		.and_then(Item::as_array_of_tables)
		.is_none()
	{
		parent.insert(last, Item::ArrayOfTables(ArrayOfTables::new()));
	}
	if let Some(array) = parent.get_mut(last).and_then(Item::as_array_of_tables_mut) {
		array.push(entry);
	}
}

/// Removes entry `index` of the array of tables at `key`, and the array when it is left empty.
pub fn remove_entry(doc: &mut DocumentMut, key: &str, index: usize) {
	let mut parts: Vec<&str> = key.split('.').collect();
	let Some(last) = parts.pop() else { return };
	let emptied = {
		let mut table = doc.as_table_mut();
		for part in &parts {
			match table.get_mut(part).and_then(Item::as_table_mut) {
				Some(inner) => table = inner,
				None => return,
			}
		}
		let Some(array) = table.get_mut(last).and_then(Item::as_array_of_tables_mut) else {
			return;
		};
		array.remove(index);
		array.is_empty()
	};
	if emptied {
		let mut table = doc.as_table_mut();
		for part in &parts {
			table = table
				.get_mut(part)
				.and_then(Item::as_table_mut)
				.expect("the parent exists");
		}
		table.remove(last);
		prune(doc.as_table_mut(), &parts);
	}
}

/// Copies `source`'s items into the document at `path`, keeping their comments.
pub fn merge(doc: &mut DocumentMut, order: &[String], source: &Table, path: &mut Vec<String>) {
	for (key, item) in source.iter() {
		match item {
			Item::Value(value) => {
				let parts: Vec<&str> = path.iter().map(String::as_str).collect();
				let table = if parts.is_empty() {
					doc.as_table_mut()
				} else {
					ensure_table(doc, order, &parts)
				};
				table.insert(key, Item::Value(value.clone()));
			}
			Item::Table(inner) => {
				path.push(key.to_string());
				{
					let parts: Vec<&str> = path.iter().map(String::as_str).collect();
					let table = ensure_table(doc, order, &parts);
					*table.decor_mut() = inner.decor().clone();
					if !inner.is_implicit() {
						table.set_implicit(false);
					}
				}
				merge(doc, order, inner, path);
				path.pop();
			}
			Item::ArrayOfTables(array) => {
				path.push(key.to_string());
				let full = path.join(".");
				for entry in array.iter() {
					push_entry(doc, order, &full, entry.clone());
				}
				path.pop();
			}
			Item::None => {}
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn order() -> Vec<String> {
		[
			"recipe",
			"base",
			"remix",
			"appearance",
			"settings",
			"files",
			"shortcuts",
		]
		.iter()
		.map(|s| s.to_string())
		.collect()
	}

	#[test]
	fn a_new_table_goes_before_the_first_later_one() {
		let mut doc: DocumentMut =
			"# top\n[recipe]\nextends = \"x\"\n\n# files\n[[files]]\nsource = \"a\"\n"
				.parse()
				.unwrap();
		set(
			&mut doc,
			&order(),
			"appearance.scheme",
			Value::from("ember"),
		);
		let text = doc.to_string();
		let a = text.find("[appearance]").unwrap();
		let f = text.find("[[files]]").unwrap();
		assert!(a < f, "{text}");
		assert!(text.contains("# top") && text.contains("# files"));
		assert!(text.contains("scheme = \"ember\""));
	}

	#[test]
	fn a_table_after_all_others_goes_last() {
		let mut doc: DocumentMut = "[recipe]\nextends = \"x\"\n".parse().unwrap();
		set(&mut doc, &order(), "settings.icon_size", Value::from(32));
		assert!(doc.to_string().trim_end().ends_with("icon_size = 32"));
	}

	#[test]
	fn an_existing_value_keeps_its_comment() {
		let mut doc: DocumentMut = "[appearance]\nscheme = \"dusk\" # my favourite\n"
			.parse()
			.unwrap();
		set(
			&mut doc,
			&order(),
			"appearance.scheme",
			Value::from("ember"),
		);
		assert!(
			doc.to_string()
				.contains("scheme = \"ember\" # my favourite")
		);
	}

	#[test]
	fn unset_drops_a_table_it_empties_and_keeps_the_rest() {
		let mut doc: DocumentMut =
			"[appearance]\nscheme = \"dusk\"\n\n[settings]\nicon_size = 16\nx = 1\n"
				.parse()
				.unwrap();
		assert!(unset(&mut doc, "appearance.scheme"));
		assert!(!doc.to_string().contains("appearance"));
		assert!(unset(&mut doc, "settings.x"));
		assert!(doc.to_string().contains("icon_size = 16"));
		assert!(!unset(&mut doc, "settings.nope"));
	}

	#[test]
	fn entries_append_in_order_and_go_before_later_tables() {
		let mut doc: DocumentMut = "[recipe]\nextends = \"x\"\n\n[[shortcuts]]\nname = \"s\"\n"
			.parse()
			.unwrap();
		for name in ["a", "b"] {
			let mut table = Table::new();
			table.insert("destination", Item::Value(Value::from(name)));
			push_entry(&mut doc, &order(), "files", table);
		}
		let text = doc.to_string();
		let a = text.find("destination = \"a\"").unwrap();
		let b = text.find("destination = \"b\"").unwrap();
		let s = text.find("[[shortcuts]]").unwrap();
		assert!(a < b && b < s, "{text}");
	}

	#[test]
	fn a_nested_array_goes_after_its_parent_table_even_when_the_parent_is_made_later() {
		let order: Vec<String> = ["recipe", "wallpapers", "files"]
			.iter()
			.map(|s| s.to_string())
			.collect();
		let mut doc: DocumentMut = "[recipe]\nx = 1\n\n[[files]]\ndestination = \"a\"\n"
			.parse()
			.unwrap();
		let mut entry = Table::new();
		entry.insert("name", Item::Value(Value::from("Lake")));
		push_entry(&mut doc, &order, "wallpapers.extra", entry);
		set(&mut doc, &order, "wallpapers.default", Value::from("Lake"));
		let text = doc.to_string();
		let table = text.find("[wallpapers]").unwrap();
		let array = text.find("[[wallpapers.extra]]").unwrap();
		let files = text.find("[[files]]").unwrap();
		assert!(table < array && array < files, "{text}");
	}

	#[test]
	fn removing_the_last_entry_removes_the_array() {
		let mut doc: DocumentMut = "[recipe]\nx = 1\n\n[[files]]\ndestination = \"a\"\n"
			.parse()
			.unwrap();
		remove_entry(&mut doc, "files", 0);
		assert!(!doc.to_string().contains("files"));
	}
}
