// The QEMU monitor (HMP, the human monitor) over an `AF_UNIX` socket.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! The driver sends `screendump`, `sendkey` and `quit` as text lines and reads what the monitor prints. The socket is
//! `std::os::unix::net::UnixStream` on Unix and `uds_windows::UnixStream` on Windows (QEMU's Windows build accepts `unix:`
//! monitors; the R0 survey ran 11.1.0 and 11.1.4). Every read and write has a timeout.

use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

#[cfg(unix)]
pub use std::os::unix::net::UnixStream;
#[cfg(windows)]
pub use uds_windows::UnixStream;

/// Connects to the monitor at `socket`, with read and write timeouts of `timeout`.
pub fn connect(socket: &Path, timeout: Duration) -> io::Result<UnixStream> {
	let stream = UnixStream::connect(socket)?;
	stream.set_read_timeout(Some(timeout))?;
	stream.set_write_timeout(Some(timeout))?;
	Ok(stream)
}

fn read_some(stream: &mut UnixStream, limit: usize) -> String {
	let mut buffer = vec![0u8; limit];
	// A timeout or a closed socket means the monitor said nothing more; that is not an error here.
	let count = stream.read(&mut buffer).unwrap_or(0);
	String::from_utf8_lossy(&buffer[..count]).into_owned()
}

/// Connects once, reads the banner, sends each command in order, waits `pause` after each (through `sleep`) and returns everything
/// the monitor printed. A connection that cannot be made is an error; a monitor that goes quiet is not.
pub fn exchange(
	socket: &Path,
	commands: &[&str],
	pause: f64,
	sleep: &dyn Fn(f64),
) -> io::Result<String> {
	let mut stream = connect(socket, Duration::from_millis(300))?;
	let mut output = read_some(&mut stream, 4096);
	for command in commands {
		stream.write_all(format!("{command}\n").as_bytes())?;
		sleep(pause);
		output.push_str(&read_some(&mut stream, 65536));
	}
	Ok(output)
}

/// The monitor's name for a character in `sendkey`.
pub fn key_for(character: char) -> String {
	let named = match character {
		' ' => "spc",
		'\\' => "backslash",
		'.' => "dot",
		':' => "shift-semicolon",
		'/' => "slash",
		'-' => "minus",
		'_' => "shift-minus",
		',' => "comma",
		'>' => "shift-dot",
		'&' => "shift-7",
		'"' => "shift-apostrophe",
		'=' => "equal",
		'(' => "shift-9",
		')' => "shift-0",
		'%' => "shift-5",
		';' => "semicolon",
		_ => "",
	};
	if !named.is_empty() {
		named.to_string()
	} else if character.is_uppercase() {
		format!("shift-{}", character.to_lowercase())
	} else {
		character.to_string()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn key_names() {
		assert_eq!(key_for('a'), "a");
		assert_eq!(key_for('A'), "shift-a");
		assert_eq!(key_for(' '), "spc");
		assert_eq!(key_for('\\'), "backslash");
		assert_eq!(key_for(':'), "shift-semicolon");
	}

	#[test]
	fn nothing_listens_where_there_is_no_socket() {
		let dir = tempfile::tempdir().unwrap();
		assert!(exchange(&dir.path().join("mon.sock"), &["info status"], 0.0, &|_| {}).is_err());
	}
}
