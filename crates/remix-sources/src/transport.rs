// Getting bytes from a URL: the real client and the one that refuses.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! Transports. [`HttpTransport`] is the only type that may open a socket; [`Offline`] returns
//! `download.refused` and never connects.

use std::io::Read;
use std::time::Duration;

use crate::error::FetchError;

/// The buffer ureq reads and writes with: 64 KiB, so a download's memory stays small.
const BUFFER: usize = 64 * 1024;

/// The answer to a request.
pub struct Body {
	/// The bytes, from `start` on.
	pub reader: Box<dyn Read>,
	/// The offset the first byte belongs at: what was asked for when the server honoured the
	/// `Range` request, 0 when it sent the whole file.
	pub start: u64,
	/// The whole file's size, when the server said.
	pub total: Option<u64>,
}

/// A way to get bytes.
pub trait Transport {
	/// Gets `url` from byte `from` on (a `Range` request when `from` is not 0).
	fn get(&self, url: &str, from: u64) -> Result<Body, FetchError>;
}

/// The transport for `--offline`: it never connects.
pub struct Offline;

impl Transport for Offline {
	fn get(&self, _url: &str, _from: u64) -> Result<Body, FetchError> {
		Err(FetchError::Refused)
	}
}

/// HTTP and HTTPS over ureq with rustls. The only code that opens a socket.
pub struct HttpTransport {
	agent: ureq::Agent,
}

impl Default for HttpTransport {
	fn default() -> Self {
		HttpTransport::new()
	}
}

impl HttpTransport {
	/// A client with 64 KiB buffers, a connection time-out and no overall time-out (a source is
	/// large and the connection's own stalls are caught by the read time-out).
	pub fn new() -> HttpTransport {
		// Another part of the process may have installed a provider already; either is fine.
		#[allow(deprecated)]
		let _ = rustls::crypto::ring::default_provider().install_default();
		let config = ureq::Agent::config_builder()
			.http_status_as_error(false)
			.input_buffer_size(BUFFER)
			.output_buffer_size(BUFFER)
			.timeout_connect(Some(Duration::from_secs(30)))
			.timeout_recv_body(Some(Duration::from_secs(60)))
			.user_agent("remix-builder")
			.build();
		HttpTransport {
			agent: ureq::Agent::new_with_config(config),
		}
	}
}

impl Transport for HttpTransport {
	fn get(&self, url: &str, from: u64) -> Result<Body, FetchError> {
		let mut request = self.agent.get(url);
		if from > 0 {
			request = request.header("Range", format!("bytes={from}-"));
		}
		let response = request
			.call()
			.map_err(|error| FetchError::failed(error.to_string()))?;
		let status = response.status().as_u16();
		let content_range = response
			.headers()
			.get("content-range")
			.and_then(|value| value.to_str().ok())
			.map(str::to_string);
		let length = response.body().content_length();
		match status {
			206 => {
				let (start, total) =
					parse_content_range(content_range.as_deref()).ok_or_else(|| {
						FetchError::failed("the server's Content-Range is not usable")
					})?;
				if start != from {
					return Err(FetchError::failed(format!(
						"the server resumed at byte {start}, not {from}"
					)));
				}
				Ok(Body {
					reader: Box::new(
						response
							.into_body()
							.into_with_config()
							.limit(u64::MAX)
							.reader(),
					),
					start,
					total: total.or(length.map(|length| start + length)),
				})
			}
			200 => Ok(Body {
				reader: Box::new(
					response
						.into_body()
						.into_with_config()
						.limit(u64::MAX)
						.reader(),
				),
				start: 0,
				total: length,
			}),
			416 if from > 0 => self.get(url, 0),
			other => Err(FetchError::failed(format!("the server answered {other}"))),
		}
	}
}

/// `bytes 100-199/200` → (100, Some(200)).
fn parse_content_range(value: Option<&str>) -> Option<(u64, Option<u64>)> {
	let rest = value?.trim().strip_prefix("bytes ")?;
	let (range, total) = rest.split_once('/')?;
	let (start, _) = range.split_once('-')?;
	Some((start.trim().parse().ok()?, total.trim().parse().ok()))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn content_range_is_read() {
		assert_eq!(
			parse_content_range(Some("bytes 100-199/200")),
			Some((100, Some(200)))
		);
		assert_eq!(parse_content_range(Some("bytes 5-9/*")), Some((5, None)));
		assert_eq!(parse_content_range(Some("items 1-2/3")), None);
		assert_eq!(parse_content_range(None), None);
	}

	#[test]
	fn offline_refuses() {
		assert!(matches!(
			Offline.get("http://127.0.0.1:1/x", 0),
			Err(FetchError::Refused)
		));
	}
}
