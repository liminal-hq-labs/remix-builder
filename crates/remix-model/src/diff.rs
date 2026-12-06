// The recipe diff: what the folder sets compared with the schema's defaults.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The recipe part of `remix diff`, computed in Rust from `remix.toml` and the schema (the file
//! part comes from the last build's payload manifest).

use serde_json::{Value, json};
use toml_edit::{DocumentMut, Item};

use crate::schema::{KeyKind, Schema};

fn to_json(item: &Item) -> Value {
	match item {
		Item::Value(value) => match value {
			toml_edit::Value::String(s) => json!(s.value()),
			toml_edit::Value::Integer(n) => json!(n.value()),
			toml_edit::Value::Boolean(b) => json!(b.value()),
			toml_edit::Value::Float(f) => json!(f.value()),
			toml_edit::Value::Array(array) => Value::Array(
				array
					.iter()
					.map(|v| to_json(&Item::Value(v.clone())))
					.collect(),
			),
			other => json!(other.to_string().trim()),
		},
		_ => Value::Null,
	}
}

/// The operations that turn the base (or `other`, another remix's recipe) into this recipe:
/// `set` for a value key that differs from its default, `add` for an entry of an array-table key.
pub fn recipe_diff(schema: &Schema, doc: &DocumentMut, other: Option<&DocumentMut>) -> Vec<Value> {
	let mut ops = Vec::new();
	for spec in &schema.keys {
		match spec.kind {
			KeyKind::Value => {
				let mine = crate::tomledit::get(doc, &spec.key).map(to_json);
				let base = match other {
					Some(other) => crate::tomledit::get(other, &spec.key).map(to_json),
					None => spec.default.clone(),
				};
				if let Some(mine) = mine
					&& Some(&mine) != base.as_ref()
				{
					ops.push(json!({"op": "set", "key": spec.key, "base": base, "remix": mine}));
				}
			}
			KeyKind::ArrayTable => {
				let identity = spec.identity.as_deref().unwrap_or("name");
				let names = |doc: &DocumentMut| -> Vec<String> {
					crate::tomledit::entries(doc, &spec.key)
						.iter()
						.filter_map(|entry| entry.get(identity).and_then(Item::as_str))
						.map(str::to_string)
						.collect()
				};
				let theirs = other.map(names).unwrap_or_default();
				let mine = names(doc);
				for name in &mine {
					if !theirs.contains(name) {
						ops.push(json!({"op": "add", "key": spec.key, "name": name}));
					}
				}
				for name in &theirs {
					if !mine.contains(name) {
						ops.push(json!({"op": "remove", "key": spec.key, "name": name}));
					}
				}
			}
		}
	}
	ops
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_what_differs_from_the_default_shows() {
		let schema = Schema::embedded();
		let doc: DocumentMut = "[appearance]\nscheme = \"ember\"\n[settings]\nicon_size = 32\n\n[[startup]]\nname = \"K\"\ncommand = \"c\"\n"
			.parse()
			.unwrap();
		let ops = recipe_diff(&schema, &doc, None);
		assert_eq!(
			ops,
			vec![
				json!({"op":"set","key":"appearance.scheme","base":"dusk","remix":"ember"}),
				json!({"op":"add","key":"startup","name":"K"}),
			]
		);
	}

	#[test]
	fn another_remix_is_the_base_when_given() {
		let schema = Schema::embedded();
		let mine: DocumentMut = "[appearance]\nscheme = \"ember\"\n".parse().unwrap();
		let theirs: DocumentMut = "[appearance]\nscheme = \"aurora\"\n".parse().unwrap();
		let ops = recipe_diff(&schema, &mine, Some(&theirs));
		assert_eq!(ops[0]["base"], "aurora");
	}
}
