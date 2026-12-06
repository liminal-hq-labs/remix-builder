// The build driver: preflight, the engine's run, the licence package, the receipt and the promotion of out/.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The pieces `remix check`, `remix build` and `remix verify` share (SPEC "Command line", "Event
//! protocol"): the relay that numbers a whole run from 1, the engine supervisor with its cancel
//! path, the licence package, the receipt and the sums.

pub mod cancel;
pub mod driver;
pub mod facts;
pub mod package;
pub mod preflight;
pub mod receipt;
pub mod relay;
pub mod sources;
pub mod spawn;
pub mod sums;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::context::MEMORY_CAP_BYTES;

/// How a phase of a run stopped short.
#[derive(Debug)]
pub enum Stop {
	/// SIGINT or SIGTERM: leave the stage, never touch `out/`, exit 130.
	Cancelled,
	/// The run failed. `emitted` is true when the `error` event is already on the stream.
	Failed {
		/// What went wrong.
		error: crate::error::CliError,
		/// Whether the error event was already relayed.
		emitted: bool,
	},
}

impl From<crate::error::CliError> for Stop {
	fn from(error: crate::error::CliError) -> Self {
		Stop::Failed {
			error,
			emitted: false,
		}
	}
}

impl From<remix_model::ModelError> for Stop {
	fn from(error: remix_model::ModelError) -> Self {
		Stop::from(crate::error::CliError::from(error))
	}
}

/// The memory the engine may use: `REMIX_MEMORY_MAX` (bytes, or a number with a K, M or G
/// suffix), else 3 GiB (RMX-33, RMX-77).
pub fn memory_cap() -> u64 {
	std::env::var("REMIX_MEMORY_MAX")
		.ok()
		.and_then(|text| parse_size(&text))
		.filter(|bytes| *bytes > 0)
		.unwrap_or(MEMORY_CAP_BYTES)
}

/// `1024`, `512M` or `3G` as bytes.
pub fn parse_size(text: &str) -> Option<u64> {
	let text = text.trim();
	let (digits, factor) = match text.chars().last()? {
		'k' | 'K' => (&text[..text.len() - 1], 1024),
		'm' | 'M' => (&text[..text.len() - 1], 1024 * 1024),
		'g' | 'G' => (&text[..text.len() - 1], 1024 * 1024 * 1024),
		_ => (text, 1),
	};
	digits.trim().parse::<u64>().ok()?.checked_mul(factor)
}

/// How long a cancelled engine has to say `done` before its process group is killed: 25 seconds,
/// or `REMIX_CANCEL_GRACE` seconds.
pub fn cancel_grace() -> Duration {
	std::env::var("REMIX_CANCEL_GRACE")
		.ok()
		.and_then(|text| text.trim().parse::<f64>().ok())
		.filter(|seconds| *seconds >= 0.0)
		.map(Duration::from_secs_f64)
		.unwrap_or(Duration::from_secs(25))
}

/// Whether the engine can be put in a memory-limited scope here (checked once per process).
pub fn scope_available() -> bool {
	use std::sync::OnceLock;
	static AVAILABLE: OnceLock<bool> = OnceLock::new();
	*AVAILABLE.get_or_init(|| crate::engine::cap_method() == "systemd-run")
}

/// Seconds since the Unix epoch.
pub fn now_secs() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|d| d.as_secs())
		.unwrap_or(0)
}

/// `2026-12-05T14:00:00Z` for a Unix time.
pub fn rfc3339(secs: u64) -> String {
	let days = (secs / 86_400) as i64;
	let rest = secs % 86_400;
	// Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z.rem_euclid(146_097);
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let year = yoe + era * 400;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let day = doy - (153 * mp + 2) / 5 + 1;
	let month = if mp < 10 { mp + 3 } else { mp - 9 };
	let year = if month <= 2 { year + 1 } else { year };
	format!(
		"{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
		rest / 3600,
		rest % 3600 / 60,
		rest % 60
	)
}

/// The SHA-256 of some bytes, in hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
	use sha2::{Digest, Sha256};
	hex::encode(Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn times_are_utc_rfc3339() {
		assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
		assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
		assert_eq!(rfc3339(1_796_479_231), "2026-12-05T14:00:31Z");
	}

	#[test]
	fn sizes_take_suffixes() {
		assert_eq!(parse_size("1024"), Some(1024));
		assert_eq!(parse_size("2K"), Some(2048));
		assert_eq!(parse_size("3g"), Some(3 * 1024 * 1024 * 1024));
		assert_eq!(parse_size("many"), None);
		assert_eq!(parse_size(""), None);
	}
}
