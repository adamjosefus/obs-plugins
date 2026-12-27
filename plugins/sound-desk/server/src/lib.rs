//! A tiny local web server: serves the panel, streams live data to it and
//! takes changes back. It knows nothing about OBS, see [`Desk`].
//!
//! Only this computer can connect. Other web pages open in a browser cannot
//! control it either: their requests carry a foreign `Host` or lack our header.

mod model;
mod request;

pub use model::{Filter, Meters, State};

use request::Request;
use std::io::{self, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// First port to try. The next ones serve further copies of OBS.
pub const PORT: u16 = 47830;
const PORTS: u16 = 5;
const MAX_CONNECTIONS: usize = 24;
const FRAME: Duration = Duration::from_millis(40);
/// Compare settings on every n-th frame only.
const FRAMES_PER_STATE: u32 = 5;
/// For a whole request, and for a client that stops reading.
const TIMEOUT: Duration = Duration::from_secs(2);
/// How often a waiting connection checks whether the server stops.
const PATIENCE: Duration = Duration::from_millis(50);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Eq,
    Comp,
}

/// What the panel controls. `source` is the id of a sound source, or empty.
pub trait Desk: Send + Sync + 'static {
    /// Sources and settings as JSON.
    fn state(&self, source: &str) -> String;
    /// Spectrum and levels as JSON.
    fn meters(&self, source: &str) -> String;
    fn set(&self, source: &str, kind: Kind, values: &[(String, f32)]) -> bool;
    fn enable(&self, source: &str, kind: Kind, on: bool) -> bool;
    fn add(&self, source: &str, kind: Kind) -> bool;
}

pub struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    pub fn start(desk: Arc<dyn Desk>, page: &'static str) -> io::Result<Self> {
        let listener = (PORT..PORT + PORTS)
            .find_map(|port| TcpListener::bind((Ipv4Addr::LOCALHOST, port)).ok())
            .ok_or(io::ErrorKind::AddrInUse)?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let context = Context { desk, page, port, stop: stop.clone() };
        let thread = thread::Builder::new().name("sound-desk".into()).spawn(move || accept(&listener, &context))?;
        Ok(Self { port, stop, thread: Some(thread) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

/// Waits for every thread: after that the plugin can be unloaded.
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[derive(Clone)]
struct Context {
    desk: Arc<dyn Desk>,
    page: &'static str,
    port: u16,
    stop: Arc<AtomicBool>,
}

fn accept(listener: &TcpListener, context: &Context) {
    let mut connections: Vec<(JoinHandle<()>, TcpStream)> = Vec::new();
    while !context.stop.load(Ordering::Relaxed) {
        connections.retain(|(thread, _)| !thread.is_finished());
        match listener.accept() {
            Ok((stream, _)) if connections.len() < MAX_CONNECTIONS => {
                let context = context.clone();
                let Ok(handle) = stream.try_clone() else { continue };
                let connection = thread::Builder::new().name("sound-desk-client".into());
                // A panel that goes away mid-answer is not an error worth telling.
                let thread = connection.spawn(move || {
                    let _ = serve(&stream, &context);
                    // Our copy in `connections` would keep it open.
                    let _ = stream.shutdown(Shutdown::Both);
                });
                connections.extend(thread.map(|thread| (thread, handle)));
            }
            Ok(_) => {}
            Err(_) => thread::sleep(Duration::from_millis(15)),
        }
    }
    // OBS waits for this when it closes, so do not wait for slow clients.
    for (_, stream) in &connections {
        let _ = stream.shutdown(Shutdown::Both);
    }
    connections.into_iter().for_each(|(thread, _)| drop(thread.join()));
}

fn serve(mut stream: &TcpStream, context: &Context) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_nodelay(true)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let start = Instant::now();
    let give_up = || start.elapsed() > TIMEOUT || context.stop.load(Ordering::Relaxed);
    let Some(request) = Request::read(&mut stream, give_up)? else {
        return respond(&mut stream, "400 Bad Request", "text/plain", "bad request");
    };
    if !request.is_for(context.port) {
        return respond(&mut stream, "403 Forbidden", "text/plain", "forbidden");
    }
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => respond(&mut stream, "200 OK", "text/html; charset=utf-8", context.page),
        ("GET", "/events") => events(&mut stream, context, request.get("source")),
        ("POST", _) if !request.from_panel => respond(&mut stream, "403 Forbidden", "text/plain", "forbidden"),
        ("POST", path) => match command(&*context.desk, path, &request) {
            Some(true) => respond(&mut stream, "204 No Content", "text/plain", ""),
            Some(false) => respond(&mut stream, "409 Conflict", "text/plain", "source or filter is gone"),
            None => respond(&mut stream, "400 Bad Request", "text/plain", "bad request"),
        },
        _ => respond(&mut stream, "404 Not Found", "text/plain", "not found"),
    }
}

fn command(desk: &dyn Desk, path: &str, request: &Request) -> Option<bool> {
    let source = request.get("source");
    let kind = match request.get("kind") {
        "eq" => Kind::Eq,
        "comp" => Kind::Comp,
        _ => return None,
    };
    match path {
        "/add" => Some(desk.add(source, kind)),
        "/enable" => Some(desk.enable(source, kind, request.get("on") == "1")),
        "/set" => {
            let values: Option<Vec<_>> = request
                .query
                .iter()
                .filter(|(key, _)| key != "source" && key != "kind")
                .map(|(key, value)| Some((key.clone(), value.parse().ok().filter(|v: &f32| v.is_finite())?)))
                .collect();
            Some(desk.set(source, kind, &values?))
        }
        _ => None,
    }
}

fn respond(stream: &mut impl Write, status: &str, kind: &str, body: &str) -> io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; \
         connect-src 'self'; frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body.as_bytes())
}

/// Server-sent events: `meters` on every frame, `state` whenever it changes.
fn events(stream: &mut impl Write, context: &Context, source: &str) -> io::Result<()> {
    stream.write_all(
        b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n\
          retry: 1000\n\n",
    )?;
    let mut sent = String::new();
    for frame in (0..FRAMES_PER_STATE).cycle() {
        if context.stop.load(Ordering::Relaxed) {
            break;
        }
        if frame == 0 {
            let state = context.desk.state(source);
            if state != sent {
                stream.write_all(format!("event: state\ndata: {state}\n\n").as_bytes())?;
                sent = state;
            }
        }
        let meters = context.desk.meters(source);
        stream.write_all(format!("event: meters\ndata: {meters}\n\n").as_bytes())?;
        thread::sleep(FRAME);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::sync::Mutex;
    use std::time::Instant;

    #[derive(Default)]
    struct Fake(Mutex<Vec<String>>);

    impl Desk for Fake {
        fn state(&self, source: &str) -> String {
            format!("{{\"source\":{}}}", model::json_string(source))
        }
        fn meters(&self, _: &str) -> String {
            "{}".into()
        }
        fn set(&self, source: &str, kind: Kind, values: &[(String, f32)]) -> bool {
            self.0.lock().unwrap().push(format!("set {source} {kind:?} {values:?}"));
            true
        }
        fn enable(&self, source: &str, kind: Kind, on: bool) -> bool {
            self.0.lock().unwrap().push(format!("enable {source} {kind:?} {on}"));
            true
        }
        fn add(&self, _: &str, _: Kind) -> bool {
            false
        }
    }

    fn ask(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        stream.write_all(request.replace("PORT", &port.to_string()).as_bytes()).unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    #[test]
    fn serves_the_panel_and_takes_changes() {
        let desk = Arc::new(Fake::default());
        let server = Server::start(desk.clone(), "<p>panel</p>").unwrap();
        let port = server.port();
        let host = "Host: 127.0.0.1:PORT\r\n";
        let ours = "X-Sound-Desk: 1\r\n";

        assert!(ask(port, &format!("GET / HTTP/1.1\r\n{host}\r\n")).ends_with("<p>panel</p>"));
        assert!(ask(port, &format!("GET /x HTTP/1.1\r\n{host}\r\n")).starts_with("HTTP/1.1 404"));
        let set = "POST /set?source=a%20b&kind=eq&g1=-4.5&f1=200 HTTP/1.1\r\n";
        assert!(ask(port, &format!("{set}{host}{ours}\r\n")).starts_with("HTTP/1.1 204"));
        assert!(
            ask(port, &format!("POST /enable?source=x&kind=comp&on=0 HTTP/1.1\r\n{host}{ours}\r\n")).contains(" 204 ")
        );
        assert!(ask(port, &format!("POST /add?source=x&kind=comp HTTP/1.1\r\n{host}{ours}\r\n")).contains(" 409 "));
        assert!(ask(port, &format!("POST /set?kind=eq&g1=NaN HTTP/1.1\r\n{host}{ours}\r\n")).contains(" 400 "));

        // A foreign page: rebound host name, or a request without our header.
        assert!(ask(port, "GET / HTTP/1.1\r\nHost: evil.example\r\n\r\n").contains(" 403 "));
        assert!(ask(port, "GET / HTTP/1.1\r\n\r\n").contains(" 403 "));
        assert!(ask(port, &format!("{set}{host}\r\n")).contains(" 403 "));
        assert_eq!(
            *desk.0.lock().unwrap(),
            ["set a b Eq [(\"g1\", -4.5), (\"f1\", 200.0)]", "enable x Comp false"]
        );
    }

    #[test]
    fn slow_clients_do_not_hold_up_the_end() {
        let server = Server::start(Arc::new(Fake::default()), "").unwrap();
        let port = server.port();
        let idle = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        let mut slow = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        let drip = thread::spawn(move || {
            for _ in 0..40 {
                if slow.write_all(b"G").is_err() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        });
        thread::sleep(Duration::from_millis(300));
        let start = Instant::now();
        drop(server);
        assert!(start.elapsed() < Duration::from_millis(500), "took {:?} to stop", start.elapsed());
        drip.join().unwrap();
        drop(idle);
    }

    #[test]
    fn streams_until_stopped() {
        let server = Server::start(Arc::new(Fake::default()), "").unwrap();
        let port = server.port();
        let client = thread::spawn(move || {
            ask(port, "GET /events?source=%C5%BE%22 HTTP/1.1\r\nHost: localhost:PORT\r\n\r\n")
        });
        thread::sleep(Duration::from_millis(500));
        let start = Instant::now();
        drop(server);
        assert!(start.elapsed() < Duration::from_secs(1), "took {:?} to stop", start.elapsed());
        let stream = client.join().unwrap();
        assert_eq!(stream.matches("event: state\ndata: {\"source\":\"ž\\\"\"}\n\n").count(), 1);
        assert!(stream.matches("event: meters").count() >= 5);
    }
}
