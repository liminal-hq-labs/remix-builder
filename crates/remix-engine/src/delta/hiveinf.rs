// `i386/remixreg.inf`: the hive INF text-mode Setup applies after the disc's own, holding every registry value the remix writes.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A port of `delta/hiveinf.py`. UTF-16LE with a byte order mark and CRLF, like the disc's `registry.inf`.
//!
//! The lines, in order: the keys of the schema that write values (desktop, mouse, typography, the welcome tour; a key at its default writes
//! none), each `[[startup]]` row's `Run` value, the `OfferAddons` switch when the trim leaves an add-on group off and the kit has the fork's
//! `addons-switch`, every `[registry] files` `.reg` converted, the `[registry] logon_files` ones and, when the plan has a first-logon
//! action, the `RunOnce` value that starts `REMIX.CMD`. `HKCU` lines reach `.DEFAULT`, which Setup saves as the Default User hive, so
//! every new user starts with them.

use serde_json::{Value, json};

use super::regtoinf::{Data, REG_DWORD, REG_EXPAND_SZ, RegOp, addreg_line, decode_reg, reg_ops};
use crate::core::errors::EngineError;
use crate::disc::inf::py_path;
use crate::recipe::recipe::Resolved;
use crate::recipe::schema::{registry_writes, schema};
use crate::recipe::trim_resolve::{ADDONS_KEY, ADDONS_VALUE};

/// The `RunOnce` key.
pub const RUN_ONCE_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\RunOnce";
/// The `RunOnce` value's name.
pub const RUN_ONCE_NAME: &str = "RemixSetup";
/// `cmd /c` as the old pipeline's proven RunOnce did; REG_EXPAND_SZ and a single `%` as the disc's own `registry.inf` stores such a path.
pub const RUN_ONCE_COMMAND: &str = "cmd /c %SystemRoot%\\Remix\\REMIX.CMD";
const BOM: [u8; 2] = [0xff, 0xfe];
/// The source label of the add-on switch.
pub const ADDONS_SOURCE: &str = "trim.addons";

fn op(write: &Value) -> Result<RegOp, EngineError> {
	let text = |key: &str| write[key].as_str().unwrap_or("").to_string();
	let kind = text("type");
	let data = &write["data"];
	let value = if kind == REG_DWORD {
		let number = match data {
			Value::Number(number) => number.as_u64(),
			Value::String(text) => crate::recipe::trim_apply::int_base0(text).map(|n| n as u64),
			_ => None,
		};
		Data::Number(number.ok_or_else(|| {
			EngineError::new(
				"key.invalid",
				format!(
					"{}: {data} is not a number a DWORD can hold",
					text("source")
				),
			)
		})?)
	} else {
		Data::Text(match data {
			Value::String(text) => text.clone(),
			other => other.to_string(),
		})
	};
	Ok(RegOp::new(
		&text("root"),
		&text("key"),
		&text("name"),
		&kind,
		value,
		&text("source"),
	))
}

/// The values the schema's scalar keys write at their resolved values, then one `Run` value for each `[[startup]]` row.
pub fn key_ops(resolved: &Resolved) -> Result<Vec<RegOp>, EngineError> {
	let mut ops = Vec::new();
	for spec in &schema().scalars {
		if !spec.regs.is_empty() {
			for write in registry_writes(
				&spec.key,
				&resolved.value(&spec.key),
				Some(&|key: &str| resolved.value(key)),
			) {
				ops.push(op(&write)?);
			}
		}
	}
	for write in registry_writes("startup", &Value::Array(resolved.tables("startup")), None) {
		ops.push(op(&write)?);
	}
	Ok(ops)
}

fn read_reg_files(resolved: &Resolved, key: &str) -> Result<Vec<(String, String)>, EngineError> {
	let mut texts = Vec::new();
	for name in resolved
		.value(key)
		.as_array()
		.into_iter()
		.flatten()
		.filter_map(Value::as_str)
	{
		let path = resolved.folder.join(name);
		let raw = std::fs::read(&path).map_err(|error| {
			EngineError::new(
				"file.missing",
				format!("{} cannot be read: {error}", py_path(&path)),
			)
			.with_subject(name)
		})?;
		texts.push((name.to_string(), decode_reg(&raw, name)?));
	}
	Ok(texts)
}

/// The operations of the remix's own `.reg` files, applied in the order the recipe lists them.
pub fn file_ops(resolved: &Resolved) -> Result<Vec<RegOp>, EngineError> {
	reg_ops(&read_reg_files(resolved, "registry.files")?)
}

/// The operations of `[registry] logon_files`: written into the INF like the others and done again by the first-logon script, for the
/// values and Run entries Setup writes after text-mode Setup has applied the INF.
pub fn logon_ops(resolved: &Resolved) -> Result<Vec<RegOp>, EngineError> {
	Ok(reg_ops(&read_reg_files(resolved, "registry.logon_files")?)?
		.into_iter()
		.map(|mut op| {
			op.at_logon = true;
			op
		})
		.collect())
}

/// The `RunOnce` value that starts `REMIX.CMD`.
pub fn run_once_op() -> RegOp {
	RegOp::new(
		"HKLM",
		RUN_ONCE_KEY,
		RUN_ONCE_NAME,
		REG_EXPAND_SZ,
		Data::Text(RUN_ONCE_COMMAND.into()),
		"first-logon",
	)
}

/// `OfferAddons = 0`: the fork's Setup then skips an add-on whose installer the remix left off, without asking.
pub fn addons_op() -> RegOp {
	RegOp::new(
		"HKLM",
		ADDONS_KEY,
		ADDONS_VALUE,
		REG_DWORD,
		Data::Number(0),
		ADDONS_SOURCE,
	)
}

/// Every operation `remixreg.inf` holds, in order. `addons_off` adds the `OfferAddons` switch after the keys' values.
pub fn operations(
	resolved: &Resolved,
	first_logon: bool,
	addons_off: bool,
) -> Result<Vec<RegOp>, EngineError> {
	let mut ops = key_ops(resolved)?;
	if addons_off {
		ops.push(addons_op());
	}
	ops.extend(file_ops(resolved)?);
	ops.extend(logon_ops(resolved)?);
	if first_logon {
		ops.push(run_once_op());
	}
	Ok(ops)
}

/// The bytes of `remixreg.inf`. With no operations the `[AddReg]` section is empty, which Setup accepts.
pub fn render(ops: &[RegOp]) -> Result<Vec<u8>, EngineError> {
	let mut lines: Vec<String> = vec![
		"[Version]".into(),
		"Signature = \"$Windows NT$\"".into(),
		String::new(),
		"[AddReg]".into(),
	];
	for op in ops {
		lines.push(addreg_line(op)?);
	}
	let text = format!("{}\r\n", lines.join("\r\n"));
	let mut out = BOM.to_vec();
	out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
	Ok(out)
}

/// The operations as the payload manifest's `install.registry` rows.
pub fn records(ops: &[RegOp]) -> Vec<Value> {
	ops.iter()
		.map(|op| {
			let mut row = json!({
				"hive": op.hive(),
				"root": op.root,
				"key": op.key,
				"name": op.name,
				"type": op.kind,
				"data": op.data_text(),
				"source": op.source,
			});
			if op.at_logon {
				row["at_logon"] = json!(true);
			}
			row
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_hive_inf_is_utf16_with_a_bom_and_crlf() {
		let bytes = render(&[addons_op()]).unwrap();
		assert_eq!(&bytes[..2], &[0xff, 0xfe]);
		let units: Vec<u16> = bytes[2..]
			.as_chunks::<2>()
			.0
			.iter()
			.map(|pair| u16::from_le_bytes(*pair))
			.collect();
		assert_eq!(
			String::from_utf16(&units).unwrap(),
			"[Version]\r\nSignature = \"$Windows NT$\"\r\n\r\n[AddReg]\r\nHKLM,\"Software\\Liminal HQ\\Afterglow Setup\",\"OfferAddons\",0x00010001,0x00000000\r\n"
		);
		assert_eq!(
			render(&[]).unwrap().len(),
			2 + 2 * "[Version]\r\nSignature = \"$Windows NT$\"\r\n\r\n[AddReg]\r\n".len()
		);
	}

	#[test]
	fn the_records_are_the_payloads_rows() {
		let rows = records(&[addons_op(), run_once_op()]);
		assert_eq!(
			rows[0],
			json!({"hive": "machine", "root": "HKLM", "key": "Software\\Liminal HQ\\Afterglow Setup", "name": "OfferAddons", "type": "REG_DWORD", "data": "0", "source": "trim.addons"})
		);
		assert_eq!(rows[1]["source"], "first-logon");
		let mut logon = addons_op();
		logon.at_logon = true;
		assert_eq!(records(&[logon])[0]["at_logon"], true);
	}
}
