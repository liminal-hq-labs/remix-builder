// The names of the files and folders in a remix folder.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The names of the files and folders in a remix folder (SPEC "The remix folder").

/// The recipe: extends the published disc's recipe and changes only what the model allows.
pub const RECIPE: &str = "remix.toml";
/// The lock: `rl lock`'s document plus the `base`, `remix` and `components` blocks.
pub const LOCK: &str = "remix.lock.json";
/// The user's files, by destination path (`files/Quill/QUILL32.EXE`).
pub const FILES: &str = "files";
/// The user's source images, as given (PNG, JPEG or BMP).
pub const WALLPAPERS: &str = "wallpapers";
/// Shortcut icons (`.ico`).
pub const ICONS: &str = "icons";
/// The user's own `.reg` files and the generated `remix-run.reg`.
pub const REG: &str = "reg";
/// Licence texts the user's components bring.
pub const LICENCES: &str = "licences";
/// The tool's own state: the ownership marker, the journal and the schema digest.
pub const STATE: &str = ".remix";
/// The ownership marker inside [`STATE`], as `.rl-owned` was in the retired `rl` (RL-74.1).
pub const OWNED: &str = ".remix/owned";
/// The edits as `remix` commands, in order.
pub const JOURNAL: &str = ".remix/journal.toml";
/// The build lock, held for the life of a build and holding its process id.
pub const BUILD_LOCK: &str = ".remix/build.lock";
/// The SHA-256 of the recipe schema the folder was written against.
pub const SCHEMA_DIGEST: &str = ".remix/schema.sha256";
/// The build output. Written only by `remix build`, staged and promoted whole.
pub const OUT: &str = "out";
/// Where a staged `out/` is built before it is promoted.
pub const OUT_STAGE_PREFIX: &str = ".out.rmx-stage-";
/// Where the previous `out/` waits while a promotion finishes.
pub const OUT_PREVIOUS: &str = ".out.rmx-previous";

/// The folders `remix init` creates, in the order it creates them. `out/` is not one of them.
pub const INIT_FOLDERS: [&str; 6] = [FILES, WALLPAPERS, ICONS, REG, LICENCES, STATE];

/// What the `remix-folder` source holds when the user packages it (RMX-41): the recipe, the lock
/// and the user's folders, never `out/` or `.remix/`.
pub const SOURCE_FOLDER_CONTENTS: [&str; 7] =
	[RECIPE, LOCK, FILES, WALLPAPERS, ICONS, REG, LICENCES];

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_packaged_folder_leaves_out_state_and_output() {
		assert!(!SOURCE_FOLDER_CONTENTS.contains(&STATE));
		assert!(!SOURCE_FOLDER_CONTENTS.contains(&OUT));
	}

	#[test]
	fn init_never_creates_the_output_folder() {
		assert!(!INIT_FOLDERS.contains(&OUT));
	}

	#[test]
	fn state_files_live_in_the_state_folder() {
		for path in [OWNED, JOURNAL, SCHEMA_DIGEST] {
			assert!(path.starts_with(".remix/"), "{path}");
		}
	}
}
