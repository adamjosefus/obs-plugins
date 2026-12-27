//! Just enough HTTP for our own panel.

use std::io::{self, ErrorKind, Read};

const MAX_HEAD: usize = 8 * 1024;

pub struct Request {
    pub method: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub from_panel: bool,
    host: String,
}

impl Request {
    /// `None` when the client does not speak our kind of HTTP. Calls `give_up`
    /// again and again, provided that reads of the stream time out.
    pub fn read(stream: &mut impl Read, give_up: impl Fn() -> bool) -> io::Result<Option<Self>> {
        let mut head = Vec::new();
        let mut buffer = [0; 1024];
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            if give_up() {
                return Err(ErrorKind::TimedOut.into());
            }
            let count = match stream.read(&mut buffer) {
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
                result => result?,
            };
            if count == 0 || head.len() + count > MAX_HEAD {
                return Ok(None);
            }
            head.extend_from_slice(&buffer[..count]);
        }
        Ok(Self::parse(&String::from_utf8_lossy(&head)))
    }

    fn parse(head: &str) -> Option<Self> {
        let mut lines = head.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, target) = (first.next()?.to_owned(), first.next()?);
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let headers: Vec<(String, &str)> = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.to_ascii_lowercase(), value.trim()))
            .collect();
        let header = |name: &str| headers.iter().find(|(n, _)| n == name).map_or("", |(_, value)| value);
        Some(Self {
            method,
            path: path.to_owned(),
            query: query
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .map(|(key, value)| (decode(key), decode(value)))
                .collect(),
            from_panel: header("x-sound-desk") == "1",
            host: header("host").to_owned(),
        })
    }

    pub fn get(&self, key: &str) -> &str {
        self.query.iter().find(|(k, _)| k == key).map_or("", |(_, value)| value)
    }

    pub fn is_for(&self, port: u16) -> bool {
        self.host == format!("127.0.0.1:{port}") || self.host == format!("localhost:{port}")
    }
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (b'+', _) => {
                out.push(b' ');
                i += 1;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
