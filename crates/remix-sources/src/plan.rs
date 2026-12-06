// The size plan: what an include list weighs, before anything is fetched.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! [`plan`]: the total, what is still to fetch, and the free space that leaves.

use crate::cache::{Cache, CacheState};
use crate::catalogue::SourceEntry;

/// What an include list costs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SizePlan {
	/// The sum of the measured sizes of the included sources.
	pub total: u64,
	/// What is still to download: the total less what the cache holds, a partial file counting by its size.
	pub to_fetch: u64,
	/// The free space after the downloads; negative when they do not fit.
	pub free_after: i64,
	/// Included fetchable sources whose size is not measured yet (they count as 0).
	pub unknown: Vec<String>,
}

/// Sizes `include` against `cache` and `free` bytes. The remix folder is made at build time and
/// has no size here.
pub fn plan(include: &[&SourceEntry], cache: &Cache, free: u64) -> SizePlan {
	let mut total = 0u64;
	let mut to_fetch = 0u64;
	let mut unknown = Vec::new();
	for entry in include {
		if entry.is_remix_folder() || !entry.is_fetchable() {
			continue;
		}
		let Some(size) = entry.size else {
			unknown.push(entry.id.clone());
			continue;
		};
		total = total.saturating_add(size);
		to_fetch = to_fetch.saturating_add(match cache.state(entry) {
			CacheState::Fetched => 0,
			CacheState::Partial(have) => size.saturating_sub(have),
			CacheState::Missing | CacheState::NotAvailable => size,
		});
	}
	let free_after = i64::try_from(i128::from(free) - i128::from(to_fetch))
		.unwrap_or(if free >= to_fetch { i64::MAX } else { i64::MIN });
	SizePlan {
		total,
		to_fetch,
		free_after,
		unknown,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn entry(id: &str, size: Option<u64>, sha: char) -> SourceEntry {
		SourceEntry {
			id: id.to_string(),
			name: id.to_string(),
			url: Some(format!("http://x/{id}")),
			sha256: Some(sha.to_string().repeat(64)),
			size,
			licence: String::new(),
			covers: Vec::new(),
			fetchable: true,
		}
	}

	#[test]
	fn the_plan_counts_the_cache_and_the_partials() {
		let dir = tempfile::tempdir().unwrap();
		let cache = Cache::new(dir.path());
		std::fs::create_dir_all(cache.root()).unwrap();
		let (a, b, c, d) = (
			entry("a", Some(100), 'a'),
			entry("b", Some(50), 'b'),
			entry("c", None, 'c'),
			entry("d", Some(10), 'd'),
		);
		std::fs::write(cache.file_path(&a).unwrap(), vec![0; 100]).unwrap();
		std::fs::write(cache.part_path(&b).unwrap(), vec![0; 20]).unwrap();
		let plan = plan(&[&a, &b, &c, &d], &cache, 25);
		assert_eq!(plan.total, 160);
		assert_eq!(plan.to_fetch, 40);
		assert_eq!(plan.free_after, -15);
		assert_eq!(plan.unknown, ["c"]);
	}
}
