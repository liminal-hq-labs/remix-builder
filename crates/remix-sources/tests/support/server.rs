// A local HTTP server for tests: counts connections, honours Range and can drop a connection half-way.
//
// (c) Copyright 2026 Liminal HQ, Scott Morris
// SPDX-License-Identifier: Apache-2.0 OR MIT

//! A test server on `127.0.0.1:0`. It is shared with the CLI's tests by `#[path]`, so it uses
//! only the standard library.

#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

/// What a route serves.
#[derive(Clone)]
pub enum Content {
	/// These bytes.
	Bytes(Vec<u8>),
	/// A generated stream of this many bytes (see [`generated_byte`]), never held in memory.
	Generated(u64),
}

impl Content {
	/// Its length.
	pub fn len(&self) -> u64 {
		match self {
			Content::Bytes(bytes) => bytes.len() as u64,
			Content::Generated(len) => *len,
		}
	}
}

/// The byte at `offset` of a generated stream.
pub fn generated_byte(offset: u64) -> u8 {
	(offset.wrapping_mul(31).wrapping_add(7) % 251) as u8
}

/// A request seen: its path and its `Range` header.
pub type Seen = (String, Option<String>);

/// One URL the server answers.
#[derive(Clone)]
pub struct Route {
	/// The path, such as `/reactos.tar`.
	pub path: String,
	/// What it serves.
	pub content: Content,
	/// Whether a `Range` request is honoured (answered 206); else the whole file is sent.
	pub ranges: bool,
	/// Drop the connection after this many body bytes, on the first request only.
	pub cut_first_at: Option<u64>,
}

impl Route {
	/// A route that honours ranges and never drops.
	pub fn bytes(path: &str, bytes: &[u8]) -> Route {
		Route {
			path: path.to_string(),
			content: Content::Bytes(bytes.to_vec()),
			ranges: true,
			cut_first_at: None,
		}
	}
}

/// The running server.
pub struct Server {
	/// `http://127.0.0.1:PORT`.
	pub base: String,
	accepts: Arc<AtomicUsize>,
	requests: Arc<Mutex<Vec<Seen>>>,
	stop: Arc<AtomicBool>,
	port: u16,
}

impl Server {
	/// Starts serving `routes` on a free port.
	pub fn start(routes: Vec<Route>) -> Server {
		let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
		let port = listener.local_addr().unwrap().port();
		let accepts = Arc::new(AtomicUsize::new(0));
		let requests = Arc::new(Mutex::new(Vec::new()));
		let stop = Arc::new(AtomicBool::new(false));
		let cuts = Arc::new(Mutex::new(Vec::<String>::new()));
		let routes = Arc::new(routes);
		{
			let (accepts, requests, stop) = (accepts.clone(), requests.clone(), stop.clone());
			thread::spawn(move || {
				for stream in listener.incoming() {
					if stop.load(Ordering::SeqCst) {
						break;
					}
					let Ok(stream) = stream else { continue };
					accepts.fetch_add(1, Ordering::SeqCst);
					let (routes, requests, cuts) = (routes.clone(), requests.clone(), cuts.clone());
					thread::spawn(move || {
						let _ = serve(stream, &routes, &requests, &cuts);
					});
				}
			});
		}
		Server {
			base: format!("http://127.0.0.1:{port}"),
			accepts,
			requests,
			stop,
			port,
		}
	}

	/// How many connections were accepted.
	pub fn accepts(&self) -> usize {
		self.accepts.load(Ordering::SeqCst)
	}

	/// Every request seen: its path and its `Range` header.
	pub fn requests(&self) -> Vec<Seen> {
		self.requests.lock().unwrap().clone()
	}

	/// The URL of a route.
	pub fn url(&self, path: &str) -> String {
		format!("{}{path}", self.base)
	}
}

impl Drop for Server {
	fn drop(&mut self) {
		self.stop.store(true, Ordering::SeqCst);
		let _ = TcpStream::connect(("127.0.0.1", self.port));
	}
}

fn serve(
	mut stream: TcpStream,
	routes: &[Route],
	requests: &Mutex<Vec<Seen>>,
	cuts: &Mutex<Vec<String>>,
) -> std::io::Result<()> {
	let mut head = Vec::new();
	let mut byte = [0u8; 1];
	while !head.ends_with(b"\r\n\r\n") {
		if stream.read(&mut byte)? == 0 {
			return Ok(());
		}
		head.push(byte[0]);
	}
	let text = String::from_utf8_lossy(&head).to_string();
	let path = text
		.lines()
		.next()
		.and_then(|line| line.split_whitespace().nth(1))
		.unwrap_or("/")
		.to_string();
	let range = text.lines().find_map(|line| {
		let (name, value) = line.split_once(':')?;
		name.eq_ignore_ascii_case("range")
			.then(|| value.trim().to_string())
	});
	requests.lock().unwrap().push((path.clone(), range.clone()));
	let Some(route) = routes.iter().find(|route| route.path == path) else {
		stream.write_all(
			b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
		)?;
		return Ok(());
	};
	let total = route.content.len();
	let start = range
		.as_deref()
		.filter(|_| route.ranges)
		.and_then(|value| value.strip_prefix("bytes="))
		.and_then(|value| value.split('-').next())
		.and_then(|value| value.parse::<u64>().ok());
	let mut limit = None;
	if let Some(cut) = route.cut_first_at {
		let mut done = cuts.lock().unwrap();
		if !done.contains(&path) {
			done.push(path.clone());
			limit = Some(cut);
		}
	}
	let from = start.unwrap_or(0).min(total);
	let length = total - from;
	if start.is_some() {
		write!(
			stream,
			"HTTP/1.1 206 Partial Content\r\nContent-Length: {length}\r\nContent-Range: bytes {from}-{}/{total}\r\nConnection: close\r\n\r\n",
			total.saturating_sub(1)
		)?;
	} else {
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
		)?;
	}
	let send = limit.unwrap_or(length).min(length);
	match &route.content {
		Content::Bytes(bytes) => stream.write_all(&bytes[from as usize..(from + send) as usize])?,
		Content::Generated(_) => {
			let mut buffer = vec![0u8; 64 * 1024];
			let mut at = 0u64;
			while at < send {
				let n = ((send - at) as usize).min(buffer.len());
				for (i, slot) in buffer[..n].iter_mut().enumerate() {
					*slot = generated_byte(from + at + i as u64);
				}
				stream.write_all(&buffer[..n])?;
				at += n as u64;
			}
		}
	}
	stream.flush()?;
	let _ = stream.shutdown(Shutdown::Both);
	Ok(())
}
