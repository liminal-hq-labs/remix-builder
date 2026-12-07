// The version the app reports: the packaged one when the build names it, the crate's otherwise.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The version `--version` and the About window show.
//!
//! The packaging scripts build the app with `REMIX_BUILDER_VERSION` set to their `VERSION` argument, so the tarball, the
//! AppImage and the app all say the same thing. A plain `cargo build` has no such variable and reports the crate's own
//! version, which is kept equal to the root workspace's (a test reads both).

/// The version of this build.
pub const VERSION: &str = choose(
	option_env!("REMIX_BUILDER_VERSION"),
	env!("CARGO_PKG_VERSION"),
);

/// The packaged version when there is one and it is not empty, the crate's version otherwise.
pub const fn choose(packaged: Option<&'static str>, package: &'static str) -> &'static str {
	match packaged {
		Some(version) if !version.is_empty() => version,
		_ => package,
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_packaged_version_wins() {
		assert_eq!(choose(Some("1.2.3"), "0.0.0"), "1.2.3");
	}

	#[test]
	fn no_packaged_version_or_an_empty_one_is_the_crates() {
		assert_eq!(choose(None, "0.1.0"), "0.1.0");
		assert_eq!(choose(Some(""), "0.1.0"), "0.1.0");
	}

	#[test]
	fn the_crates_version_is_the_workspaces() {
		let root =
			std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml"))
				.unwrap();
		let workspace = root
			.lines()
			.skip_while(|line| line.trim() != "[workspace.package]")
			.find_map(|line| line.strip_prefix("version = "))
			.unwrap()
			.trim_matches('"');
		assert_eq!(env!("CARGO_PKG_VERSION"), workspace);
	}
}
