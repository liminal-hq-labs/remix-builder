// The core every command uses: canonical JSON, events, errors, the log, the work folder, hashing and safe paths.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Pure engine code with no host differences beyond paths.

pub mod canonical;
pub mod errors;
pub mod events;
pub mod hashing;
pub mod log;
pub mod safepaths;
pub mod work;
