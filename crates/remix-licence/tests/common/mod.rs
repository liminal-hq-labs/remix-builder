// Helpers shared by the checker's integration tests: fixture loading, folder copies and a tiny PE.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use remix_licence::{PackageInput, RecipeFacts, Report};

/// The fixtures folder at the repository root.
pub fn fixtures() -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/licences")
}

/// A fixture folder, copied or in place, with the facts it carries.
pub struct Fixture {
	pub root: PathBuf,
	pub facts: RecipeFacts,
}

impl Fixture {
	pub fn open(root: PathBuf) -> Fixture {
		let facts = serde_json::from_slice(&fs::read(root.join("facts.json")).unwrap()).unwrap();
		Fixture { root, facts }
	}

	pub fn named(name: &str) -> Fixture {
		Fixture::open(fixtures().join(name))
	}

	/// A copy of a fixture in a temporary folder, to change.
	pub fn copied(name: &str, into: &Path) -> Fixture {
		copy_dir(&fixtures().join(name), into);
		Fixture::open(into.to_path_buf())
	}

	pub fn package(&self) -> PathBuf {
		self.root.join("package")
	}

	pub fn run(&self) -> Report {
		let package = self.package();
		let disc_tree = self.root.join("disc-tree.json");
		let cab_tree = self.root.join("cab-tree.json");
		let notices = self.root.join("disc-notices");
		remix_licence::check(&PackageInput {
			package: &package,
			disc_tree: Some(&disc_tree),
			cab_tree: Some(&cab_tree),
			disc_notices: Some(&notices),
			facts: &self.facts,
		})
	}

	/// Rewrites `SHA256SUMS` from what is in the package, so a change fails only the check under test.
	pub fn resum(&self) {
		use sha2::{Digest, Sha256};
		let package = self.package();
		let mut names = Vec::new();
		collect(&package, &package, &mut names);
		names.sort();
		let mut text = String::new();
		for name in names.iter().filter(|name| *name != "SHA256SUMS") {
			let bytes = fs::read(package.join(name)).unwrap();
			let sum: String = Sha256::digest(&bytes)
				.iter()
				.map(|b| format!("{b:02x}"))
				.collect();
			text.push_str(&format!("{sum}  {name}\n"));
		}
		fs::write(package.join("SHA256SUMS"), text).unwrap();
	}
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<String>) {
	for entry in fs::read_dir(dir).unwrap().flatten() {
		let path = entry.path();
		if path.is_dir() {
			collect(root, &path, out);
		} else {
			out.push(
				path.strip_prefix(root)
					.unwrap()
					.to_string_lossy()
					.replace('\\', "/"),
			);
		}
	}
}

pub fn copy_dir(from: &Path, to: &Path) {
	fs::create_dir_all(to).unwrap();
	for entry in fs::read_dir(from).unwrap().flatten() {
		let target = to.join(entry.file_name());
		if entry.path().is_dir() {
			copy_dir(&entry.path(), &target);
		} else {
			fs::copy(entry.path(), target).unwrap();
		}
	}
}

pub fn codes(findings: &[remix_licence::Finding]) -> Vec<&'static str> {
	findings.iter().map(|finding| finding.code).collect()
}

/// A minimal 32-bit PE built from bytes, whose version resource names `company`.
pub fn tiny_pe(company: &str) -> Vec<u8> {
	fn put16(out: &mut [u8], at: usize, value: u16) {
		out[at..at + 2].copy_from_slice(&value.to_le_bytes());
	}
	fn put32(out: &mut [u8], at: usize, value: u32) {
		out[at..at + 4].copy_from_slice(&value.to_le_bytes());
	}
	let utf16 =
		|text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
	// The version block: three words of header, the key, a NUL, padding to a 4-byte boundary, the value.
	let mut blob = vec![0u8; 6];
	blob.extend(utf16("CompanyName"));
	blob.extend([0, 0]);
	while !blob.len().is_multiple_of(4) {
		blob.push(0);
	}
	blob.extend(utf16(company));
	blob.extend([0, 0]);

	let rsrc_raw = 0x200usize;
	let mut file = vec![0u8; rsrc_raw + 0x58 + blob.len()];
	file[0..2].copy_from_slice(b"MZ");
	put32(&mut file, 0x3c, 0x40);
	file[0x40..0x44].copy_from_slice(b"PE\0\0");
	put16(&mut file, 0x44, 0x14c);
	put16(&mut file, 0x46, 1);
	put16(&mut file, 0x54, 0xe0);
	put16(&mut file, 0x56, 0x0102);
	put16(&mut file, 0x58, 0x10b);
	put32(&mut file, 0x58 + 92, 16);
	put32(&mut file, 0x58 + 96 + 16, 0x1000);
	put32(&mut file, 0x58 + 96 + 20, (0x58 + blob.len()) as u32);
	let section = 0x58 + 0xe0;
	file[section..section + 5].copy_from_slice(b".rsrc");
	put32(&mut file, section + 8, (0x58 + blob.len()) as u32);
	put32(&mut file, section + 12, 0x1000);
	put32(&mut file, section + 16, (0x58 + blob.len()) as u32);
	put32(&mut file, section + 20, rsrc_raw as u32);
	// Resource directories: type 16 (version), name 1, language 0x409, then the data entry.
	put16(&mut file, rsrc_raw + 14, 1);
	put32(&mut file, rsrc_raw + 16, 16);
	put32(&mut file, rsrc_raw + 20, 0x8000_0018);
	put16(&mut file, rsrc_raw + 0x18 + 14, 1);
	put32(&mut file, rsrc_raw + 0x18 + 16, 1);
	put32(&mut file, rsrc_raw + 0x18 + 20, 0x8000_0030);
	put16(&mut file, rsrc_raw + 0x30 + 14, 1);
	put32(&mut file, rsrc_raw + 0x30 + 16, 0x409);
	put32(&mut file, rsrc_raw + 0x30 + 20, 0x48);
	put32(&mut file, rsrc_raw + 0x48, 0x1058);
	put32(&mut file, rsrc_raw + 0x48 + 4, blob.len() as u32);
	file[rsrc_raw + 0x58..].copy_from_slice(&blob);
	file
}
