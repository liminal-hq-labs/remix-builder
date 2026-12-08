// Walks the directories of a checked FAT32 volume in a raw disk image.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Every directory's raw bytes and entries, long names joined, and the cluster chain of every file. It reads and writes directory
//! clusters in place, never the FAT, so a caller can normalise what an entry says without moving anything. A port of
//! `image/fatwalk.py`.

use std::collections::{HashSet, VecDeque};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};

use crate::vm::fatcheck::Volume;

/// The bytes of one directory slot.
pub const ENTRY_BYTES: usize = 32;
/// A deleted slot's first byte.
pub const DELETED: u8 = 0xE5;
/// A slot that ends the directory.
pub const END_OF_DIRECTORY: u8 = 0x00;
/// The attribute byte of a long-name slot.
pub const ATTRIBUTE_LONG_NAME: u8 = 0x0F;
/// The volume-label attribute.
pub const ATTRIBUTE_VOLUME_LABEL: u8 = 0x08;
/// The directory attribute.
pub const ATTRIBUTE_DIRECTORY: u8 = 0x10;
/// The low 28 bits of a FAT32 entry.
const FAT32_ENTRY_MASK: u32 = 0x0FFF_FFFF;
/// A bad-cluster mark.
const BAD_CLUSTER: u32 = 0x0FFF_FFF7;

/// The clusters of a chain in order. A chain that loops or leaves the data area ends there, so a damaged FAT cannot hang a walk.
pub fn cluster_chain(fat: &[u32], first: u32, cluster_count: u64) -> Vec<u32> {
	let mut chain = Vec::new();
	let mut seen = HashSet::new();
	let mut cluster = first;
	while (2..=cluster_count + 1).contains(&u64::from(cluster)) && !seen.contains(&cluster) {
		seen.insert(cluster);
		chain.push(cluster);
		cluster = fat
			.get(cluster as usize)
			.map_or(0, |entry| entry & FAT32_ENTRY_MASK);
		if cluster >= BAD_CLUSTER {
			break;
		}
	}
	chain
}

/// The bytes of the clusters in order (a cluster past the end of the file is as short as the file).
pub fn read_clusters(disk: &mut File, volume: &Volume, clusters: &[u32]) -> io::Result<Vec<u8>> {
	let mut data = Vec::new();
	for cluster in clusters {
		disk.seek(SeekFrom::Start(volume.cluster_offset(*cluster)))?;
		(&*disk)
			.take(volume.cluster_bytes())
			.read_to_end(&mut data)?;
	}
	Ok(data)
}

/// Writes `data` over the start of the chain, a cluster at a time; clusters beyond the end of `data` are left as they are.
pub fn write_clusters(
	disk: &mut File,
	volume: &Volume,
	clusters: &[u32],
	data: &[u8],
) -> io::Result<()> {
	let size = volume.cluster_bytes() as usize;
	for (index, cluster) in clusters.iter().enumerate() {
		let start = (index * size).min(data.len());
		let piece = &data[start..((index + 1) * size).min(data.len())];
		if !piece.is_empty() {
			disk.seek(SeekFrom::Start(volume.cluster_offset(*cluster)))?;
			disk.write_all(piece)?;
		}
	}
	Ok(())
}

/// One 32-byte directory slot. A long-name slot has `attributes == 0x0F`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
	/// The slot's position in its directory's bytes.
	pub offset: usize,
	/// The attribute byte.
	pub attributes: u8,
	/// Whether the slot is deleted.
	pub deleted: bool,
	/// The long name when there is one, else the short name as `NAME.EXT`.
	pub name: String,
	/// The first cluster.
	pub first_cluster: u32,
	/// The size in bytes.
	pub size: u32,
}

impl Entry {
	/// Whether this slot is a piece of a long name.
	pub fn is_long_name_part(&self) -> bool {
		self.attributes == ATTRIBUTE_LONG_NAME
	}

	/// Whether this is the volume label.
	pub fn is_label(&self) -> bool {
		self.attributes & ATTRIBUTE_VOLUME_LABEL != 0 && !self.is_long_name_part()
	}

	/// Whether this is a live directory.
	pub fn is_directory(&self) -> bool {
		self.attributes & ATTRIBUTE_DIRECTORY != 0 && !self.is_long_name_part() && !self.deleted
	}

	/// Whether this is `.` or `..`.
	pub fn is_dot(&self) -> bool {
		self.name == "." || self.name == ".."
	}
}

/// A directory's bytes and clusters. Edit `data` in place and call [`save`](Self::save).
#[derive(Debug, Clone)]
pub struct Directory {
	/// The folder as `Folder/Sub` from the root (empty for the root).
	pub path: String,
	/// Its clusters.
	pub clusters: Vec<u32>,
	/// Its bytes.
	pub data: Vec<u8>,
	/// Its slots, read when it was walked.
	pub entries: Vec<Entry>,
}

impl Directory {
	/// Writes the (edited) bytes back over its clusters.
	pub fn save(&self, disk: &mut File, volume: &Volume) -> io::Result<()> {
		write_clusters(disk, volume, &self.clusters, &self.data)
	}
}

/// Python's `str.strip` set for the characters a Latin-1 decode can give.
fn is_python_space(byte: u8) -> bool {
	matches!(byte, 0x09..=0x0D | 0x1C..=0x20 | 0x85 | 0xA0)
}

fn latin1(bytes: &[u8]) -> String {
	bytes.iter().map(|byte| char::from(*byte)).collect()
}

fn latin1_trimmed_end(bytes: &[u8]) -> String {
	let end = bytes
		.iter()
		.rposition(|byte| !is_python_space(*byte))
		.map_or(0, |at| at + 1);
	latin1(&bytes[..end])
}

fn long_name_text(parts: &[[u8; ENTRY_BYTES]]) -> String {
	let mut text: Vec<u8> = Vec::new();
	for part in parts.iter().rev() {
		// the slots come last piece first
		text.extend_from_slice(&part[1..11]);
		text.extend_from_slice(&part[14..26]);
		text.extend_from_slice(&part[28..32]);
	}
	let mut name = String::new();
	for unit in text.chunks(2) {
		let value = u16::from_le_bytes([unit[0], unit.get(1).copied().unwrap_or(0)]);
		if value == 0 || value == 0xFFFF {
			break;
		}
		name.push(
			char::decode_utf16([value])
				.next()
				.and_then(Result::ok)
				.unwrap_or('\u{FFFD}'),
		);
	}
	name
}

/// Every slot up to the first unused one (a first byte of 0), with long names joined to the short entry they belong to.
pub fn read_entries(data: &[u8]) -> Vec<Entry> {
	let mut entries = Vec::new();
	let mut long_parts: Vec<[u8; ENTRY_BYTES]> = Vec::new();
	let mut offset = 0;
	while offset + ENTRY_BYTES <= data.len() {
		let raw: [u8; ENTRY_BYTES] = data[offset..offset + ENTRY_BYTES]
			.try_into()
			.unwrap_or_default();
		if raw[0] == END_OF_DIRECTORY {
			break;
		}
		let attributes = raw[11];
		let deleted = raw[0] == DELETED;
		if attributes == ATTRIBUTE_LONG_NAME {
			if deleted {
				long_parts.clear();
			} else {
				long_parts.push(raw);
			}
			entries.push(Entry {
				offset,
				attributes,
				deleted,
				name: String::new(),
				first_cluster: 0,
				size: 0,
			});
			offset += ENTRY_BYTES;
			continue;
		}
		let first = (u32::from(u16::from_le_bytes([raw[20], raw[21]])) << 16)
			| u32::from(u16::from_le_bytes([raw[26], raw[27]]));
		let size = u32::from_le_bytes([raw[28], raw[29], raw[30], raw[31]]);
		let name = if deleted {
			latin1(&raw[1..11])
		} else {
			let short = latin1_trimmed_end(&raw[..8]);
			let extension = latin1_trimmed_end(&raw[8..11]);
			if long_parts.is_empty() {
				if extension.is_empty() {
					short
				} else {
					format!("{short}.{extension}")
				}
			} else {
				long_name_text(&long_parts)
			}
		};
		long_parts.clear();
		entries.push(Entry {
			offset,
			attributes,
			deleted,
			name,
			first_cluster: first,
			size,
		});
		offset += ENTRY_BYTES;
	}
	entries
}

/// Visits every directory, the root first and each folder's children after it (breadth first), with each name path as `Folder/Sub`
/// from the root. `visit` may edit `data` and save it before the walk goes on. A cluster reached twice (a damaged FAT) is walked once.
pub fn walk_directories(
	disk: &mut File,
	volume: &Volume,
	fat: &[u32],
	visit: &mut dyn FnMut(&mut File, &mut Directory) -> io::Result<()>,
) -> io::Result<()> {
	let mut pending: VecDeque<(String, u32)> =
		VecDeque::from([(String::new(), volume.root_cluster)]);
	let mut visited: HashSet<u32> = HashSet::new();
	while let Some((path, first)) = pending.pop_front() {
		let clusters = cluster_chain(fat, first, volume.cluster_count);
		if clusters.is_empty() || visited.contains(&first) {
			continue;
		}
		visited.extend(clusters.iter().copied());
		let data = read_clusters(disk, volume, &clusters)?;
		let entries = read_entries(&data);
		let mut directory = Directory {
			path: path.clone(),
			clusters,
			data,
			entries,
		};
		visit(disk, &mut directory)?;
		for entry in &directory.entries {
			if entry.is_directory() && !entry.is_dot() && entry.first_cluster != 0 {
				let child = if path.is_empty() {
					entry.name.clone()
				} else {
					format!("{path}/{}", entry.name)
				};
				pending.push_back((child, entry.first_cluster));
			}
		}
	}
	Ok(())
}
