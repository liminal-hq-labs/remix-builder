// Progress output on standard error, so standard output stays for results, and the clock behind its times.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! `[tag HH:MM:SS] text` lines on standard error in local time, and the [`Clock`] a command takes so
//! a test can run without waiting. The standard library has no time zone database, so the offset from
//! UTC is asked of the host once (`date +%z` on Unix, the console's own clock on Windows) and kept.

use std::io::Write as _;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Time as a command sees it. Tests pass a fake that never sleeps.
pub trait Clock: Send + Sync {
	/// Seconds since the Unix epoch.
	fn now(&self) -> f64;
	/// Seconds from an arbitrary start that only ever grows, for timeouts.
	fn monotonic(&self) -> f64;
	/// Waits.
	fn sleep(&self, seconds: f64);
	/// The local time's offset from UTC in seconds at `unix` (zero when the host does not say).
	fn local_offset(&self, unix: i64) -> i64;
}

/// The real clock.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemClock;

impl Clock for SystemClock {
	fn now(&self) -> f64 {
		SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.map_or(0.0, |elapsed| elapsed.as_secs_f64())
	}

	fn monotonic(&self) -> f64 {
		static START: OnceLock<std::time::Instant> = OnceLock::new();
		START
			.get_or_init(std::time::Instant::now)
			.elapsed()
			.as_secs_f64()
	}

	fn sleep(&self, seconds: f64) {
		std::thread::sleep(Duration::from_secs_f64(seconds.max(0.0)));
	}

	fn local_offset(&self, _unix: i64) -> i64 {
		static OFFSET: OnceLock<i64> = OnceLock::new();
		*OFFSET.get_or_init(host_offset)
	}
}

/// The offset a `date +%z` style text names: `+0530`, `-0800`, `+00:00`.
pub fn parse_zone_offset(text: &str) -> Option<i64> {
	let text = text.trim();
	let sign = match text.chars().next()? {
		'+' => 1,
		'-' => -1,
		_ => return None,
	};
	let digits: String = text[1..].chars().filter(char::is_ascii_digit).collect();
	if digits.len() != 4 || text.len() > 6 {
		return None;
	}
	let hours: i64 = digits[..2].parse().ok()?;
	let minutes: i64 = digits[2..].parse().ok()?;
	Some(sign * (hours * 3600 + minutes * 60))
}

/// The offset implied by a local `H:MM:SS` reading taken at `unix` (a Windows console prints `%TIME%` this way),
/// rounded to a quarter of an hour because the two readings are not taken at the same instant.
pub fn offset_from_local_reading(reading: &str, unix: i64) -> Option<i64> {
	let reading = reading.trim();
	let reading = reading.split(['.', ',']).next()?;
	let mut parts = reading.split(':').map(|part| part.trim().parse::<i64>());
	let (hours, minutes, seconds) = (
		parts.next()?.ok()?,
		parts.next()?.ok()?,
		parts.next()?.ok()?,
	);
	let local = hours * 3600 + minutes * 60 + seconds;
	let mut difference = (local - unix.rem_euclid(86_400)).rem_euclid(86_400);
	if difference >= 43_200 {
		difference -= 86_400;
	}
	Some((difference + 450).div_euclid(900) * 900)
}

fn host_offset() -> i64 {
	let unix = SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map_or(0, |elapsed| elapsed.as_secs() as i64);
	let asked = |program: &str, args: &[&str]| {
		Command::new(program)
			.args(args)
			.stdin(Stdio::null())
			.stderr(Stdio::null())
			.output()
			.ok()
			.and_then(|output| String::from_utf8(output.stdout).ok())
	};
	if cfg!(windows) {
		asked("cmd", &["/C", "echo %TIME%"])
			.and_then(|text| offset_from_local_reading(&text, unix))
			.unwrap_or(0)
	} else {
		asked("date", &["+%z"])
			.and_then(|text| parse_zone_offset(&text))
			.unwrap_or(0)
	}
}

/// Year, month, day, hour, minute and second of `unix` seconds shifted by `offset`.
pub fn civil(unix: i64, offset: i64) -> (i64, u32, u32, u32, u32, u32) {
	let shifted = unix + offset;
	let days = shifted.div_euclid(86_400);
	let seconds = shifted.rem_euclid(86_400);
	// Days since 1970-01-01 to a calendar date (the proleptic Gregorian calendar).
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let day_of_era = z.rem_euclid(146_097);
	let year_of_era =
		(day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
	let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
	let month_index = (5 * day_of_year + 2) / 153;
	let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
	let month = if month_index < 10 {
		month_index + 3
	} else {
		month_index - 9
	} as u32;
	let year = year_of_era + era * 400 + i64::from(month <= 2);
	(
		year,
		month,
		day,
		(seconds / 3600) as u32,
		(seconds % 3600 / 60) as u32,
		(seconds % 60) as u32,
	)
}

/// `HH:MM:SS` of `unix` in the clock's local time.
pub fn local_time(clock: &dyn Clock, unix: i64) -> String {
	let (_, _, _, hour, minute, second) = civil(unix, clock.local_offset(unix));
	format!("{hour:02}:{minute:02}:{second:02}")
}

/// `YYYY-MM-DD HH:MM:SS` of `unix` in the clock's local time.
pub fn local_datetime(clock: &dyn Clock, unix: i64) -> String {
	let (year, month, day, hour, minute, second) = civil(unix, clock.local_offset(unix));
	format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

/// The line `log` writes, without its newline.
pub fn format_line(clock: &dyn Clock, tag: &str, message: &str) -> String {
	format!(
		"[{tag} {}] {message}",
		local_time(clock, clock.now() as i64)
	)
}

/// Writes `[tag HH:MM:SS] message` to standard error. A closed standard error is ignored.
pub fn log(tag: &str, message: &str) {
	let line = format_line(&SystemClock, tag, message);
	let mut stderr = std::io::stderr().lock();
	let _ = writeln!(stderr, "{line}");
	let _ = stderr.flush();
}

#[cfg(test)]
mod tests {
	use super::*;

	struct Fixed(f64, i64);

	impl Clock for Fixed {
		fn now(&self) -> f64 {
			self.0
		}
		fn monotonic(&self) -> f64 {
			0.0
		}
		fn sleep(&self, _: f64) {}
		fn local_offset(&self, _: i64) -> i64 {
			self.1
		}
	}

	#[test]
	fn a_line_has_the_tag_and_the_local_time() {
		// 2023-11-14 22:13:20 UTC.
		assert_eq!(
			format_line(&Fixed(1_700_000_000.4, 0), "safe", "hello"),
			"[safe 22:13:20] hello"
		);
		assert_eq!(
			format_line(&Fixed(1_700_000_000.4, -5 * 3600), "safe", "hello"),
			"[safe 17:13:20] hello"
		);
	}

	#[test]
	fn dates_come_out_right_across_the_calendar() {
		assert_eq!(civil(0, 0), (1970, 1, 1, 0, 0, 0));
		assert_eq!(civil(1_700_000_000, 0), (2023, 11, 14, 22, 13, 20));
		assert_eq!(civil(951_782_400, 0), (2000, 2, 29, 0, 0, 0));
		assert_eq!(civil(-1, 0), (1969, 12, 31, 23, 59, 59));
		assert_eq!(
			local_datetime(&Fixed(0.0, 3600), 1_700_000_000),
			"2023-11-14 23:13:20"
		);
	}

	#[test]
	fn zone_offsets_are_read_from_date_and_the_console_clock() {
		assert_eq!(parse_zone_offset("+0530\n"), Some(19_800));
		assert_eq!(parse_zone_offset("-0800"), Some(-28_800));
		assert_eq!(parse_zone_offset("+00:00"), Some(0));
		assert_eq!(parse_zone_offset("EST"), None);
		// 22:13:20 UTC read as 17:13:21 local a moment later: five hours behind.
		assert_eq!(
			offset_from_local_reading("17:13:21.40\r\n", 1_700_000_000),
			Some(-18_000)
		);
		assert_eq!(
			offset_from_local_reading(" 3:13:20,05", 1_700_000_000),
			Some(18_000)
		);
		assert_eq!(offset_from_local_reading("nonsense", 0), None);
	}
}
