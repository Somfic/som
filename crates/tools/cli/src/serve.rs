//! `som run --target web`: a folder over HTTP, on this machine only, for a browser to run a program
//! built for the web from. Browsers won't load WebAssembly from a `file://` page.

use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// How many ports after the one asked for are tried, if it's taken.
const TRIES: u16 = 20;

/// Listens on `port`, or the first free one after it: the listener and its port.
pub fn listen(port: u16) -> std::io::Result<(TcpListener, u16)> {
    let mut last = None;
    for port in port..port.saturating_add(TRIES) {
        match TcpListener::bind((Ipv4Addr::LOCALHOST, port)) {
            Ok(listener) => return Ok((listener, port)),
            Err(e) => last = Some(e),
        }
    }
    Err(last.unwrap_or_else(|| std::io::Error::other("no port to listen on")))
}

/// Serves `dir`'s files to whoever connects to `listener`, until the process is stopped.
pub fn serve(listener: TcpListener, dir: PathBuf) {
    for stream in listener.incoming().flatten() {
        let dir = dir.clone();
        std::thread::spawn(move || {
            let _ = respond(stream, &dir);
        });
    }
}

/// Answers one request: the file it asks for, `index.html` for a folder.
fn respond(mut stream: TcpStream, dir: &Path) -> std::io::Result<()> {
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let (Some(method), Some(target)) = (words.next(), words.next()) else {
        return reply(&mut stream, "400 Bad Request", "text/plain", b"bad request");
    };
    if method != "GET" && method != "HEAD" {
        return reply(
            &mut stream,
            "405 Method Not Allowed",
            "text/plain",
            b"only GET",
        );
    }
    let Some(path) = file(dir, target) else {
        return reply(&mut stream, "404 Not Found", "text/plain", b"not found");
    };
    match std::fs::read(&path) {
        Ok(body) => {
            let body = if method == "HEAD" { &[][..] } else { &body[..] };
            reply(&mut stream, "200 OK", content_type(&path), body)
        }
        Err(_) => reply(&mut stream, "404 Not Found", "text/plain", b"not found"),
    }
}

/// The file in `dir` that request target `target` names, or `None` for one outside it.
fn file(dir: &Path, target: &str) -> Option<PathBuf> {
    let path = target.split(['?', '#']).next().unwrap_or("");
    let path = percent_decoded(path)?;
    let relative = Path::new(path.trim_start_matches('/'));
    // `..` would leave the folder.
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let path = dir.join(relative);
    Some(if path.is_dir() {
        path.join("index.html")
    } else {
        path
    })
}

/// `text` with its `%20`s turned back into what they stand for.
fn percent_decoded(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        if b == b'%' {
            let hex = [rest.next()?, rest.next()?];
            bytes.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8(bytes).ok()
}

/// `text` as it can be written in an address, `%20` for a space.
pub fn percent_encoded(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

fn reply(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    // Never cached: a rebuild shows on the next reload.
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)
}

/// Opens `url` in the default browser, if this system has a way to.
pub fn open(url: &str) -> bool {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.args(["/C", "start", ""]);
        command
    } else {
        Command::new("xdg-open")
    };
    command.arg(url).status().is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_stay_in_the_folder() {
        let dir = Path::new("/srv");
        assert_eq!(file(dir, "/som.js"), Some(dir.join("som.js")));
        assert_eq!(file(dir, "/a%20b.wasm?x=1"), Some(dir.join("a b.wasm")));
        assert_eq!(file(dir, "/../secret"), None);
        assert_eq!(file(dir, "/%2e%2e/secret"), None);
        assert_eq!(file(dir, "/a/../../secret"), None);
    }

    #[test]
    fn arguments_go_through_the_address() {
        assert_eq!(percent_encoded("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
        assert_eq!(
            percent_decoded(&percent_encoded("a b&c=d/é")).unwrap(),
            "a b&c=d/é"
        );
    }
}
