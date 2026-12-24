//! `tessera-serve [folder] [--port N]`: serves a folder of static files on 127.0.0.1, to try the web
//! pages (`web/dist` by default). A development server, not for production.
//!
//! GET and HEAD, links followed, a listing for a folder without `index.html`, and `no-cache` so that
//! a browser never keeps the wasm of an earlier build.

use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

fn main() {
    let (mut folder, mut port) = (PathBuf::from("web/dist"), 8000u16);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => return println!("usage: tessera-serve [folder] [--port N]   (default: web/dist, 8000)"),
            "--port" => match args.next().and_then(|p| p.parse().ok()) {
                Some(p) => port = p,
                None => fail("--port needs a number"),
            },
            _ if arg.starts_with('-') => fail(&format!("unknown option `{arg}`")),
            _ => folder = PathBuf::from(arg),
        }
    }
    if !folder.is_dir() {
        fail(&format!("{}: no such folder (run `make web` first?)", folder.display()));
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).unwrap_or_else(|e| fail(&format!("port {port}: {e}")));
    println!("{} on http://127.0.0.1:{port}/ (Ctrl-C to stop)", folder.display());
    serve(listener, folder);
}

fn fail(message: &str) -> ! {
    eprintln!("error: {message}");
    std::process::exit(1);
}

fn serve(listener: TcpListener, folder: PathBuf) {
    for stream in listener.incoming().flatten() {
        let folder = folder.clone();
        std::thread::spawn(move || {
            // a browser that goes away in the middle of an answer is not an error worth printing
            let _ = answer(stream, &folder);
        });
    }
}

/// Reads one request and answers it; the connection is then closed.
fn answer(stream: TcpStream, folder: &Path) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(10)))?;
    let mut reader = BufReader::new((&stream).take(16 * 1024));
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let mut local = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("host") {
                // another name for this address is a web page trying to read the folder (DNS rebinding)
                let host = value.trim().rsplit_once(':').map_or(value.trim(), |h| h.0);
                local = host == "127.0.0.1" || host == "localhost";
            }
        }
    }
    let mut words = request.split_whitespace();
    let (method, url) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    let path = url.split(['?', '#']).next().unwrap_or("");
    if !local {
        return send(&stream, "403 Forbidden", "text/plain", b"local only", method);
    }
    if method != "GET" && method != "HEAD" {
        return send(&stream, "405 Method Not Allowed", "text/plain", b"GET or HEAD", method);
    }
    let Some(mut file) = resolve(folder, path) else {
        return send(&stream, "404 Not Found", "text/plain", b"not found", method);
    };
    if file.is_dir() {
        // without the final slash, the relative links of the page would point one folder up
        if !path.ends_with('/') {
            return write!(&stream, "HTTP/1.1 301 Moved Permanently\r\nLocation: {path}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        }
        let index = file.join("index.html");
        if !index.is_file() {
            return send(&stream, "200 OK", "text/html; charset=utf-8", listing(&file)?.as_bytes(), method);
        }
        file = index;
    }
    match fs::read(&file) {
        Ok(body) => send(&stream, "200 OK", content_type(&file), &body, method),
        Err(_) => send(&stream, "404 Not Found", "text/plain", b"not found", method),
    }
}

fn send(mut stream: &TcpStream, status: &str, kind: &str, body: &[u8], method: &str) -> io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n", body.len())?;
    if method != "HEAD" {
        stream.write_all(body)?;
    }
    Ok(())
}

/// The file of `folder` that `path` names; `None` if it does not exist or the path steps out.
fn resolve(folder: &Path, path: &str) -> Option<PathBuf> {
    let mut file = folder.to_path_buf();
    for part in decode(path.strip_prefix('/')?)?.split('/') {
        match part {
            "" | "." => {}
            ".." => return None,
            // (a backslash is a separator on Windows)
            _ if part.contains(['\\', '\0']) => return None,
            _ => file.push(part),
        }
    }
    file.exists().then_some(file)
}

/// `%xx` escapes undone.
fn decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(bytes.len()), 0);
    while i < bytes.len() {
        if bytes[i] == b'%' {
            out.push(u8::from_str_radix(text.get(i + 1..i + 3)?, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn listing(folder: &Path) -> io::Result<String> {
    let mut names: Vec<String> = fs::read_dir(folder)?
        .flatten()
        .filter_map(|e| Some(format!("{}{}", e.file_name().to_str()?, if e.path().is_dir() { "/" } else { "" })))
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    let mut page = String::from("<!doctype html>\n<meta charset=\"utf-8\">\n<ul>\n");
    for name in names {
        let href: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_./".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
        let text = name.replace('&', "&amp;").replace('<', "&lt;");
        page += &format!("<li><a href=\"{href}\">{text}</a></li>\n");
    }
    Ok(page + "</ul>\n")
}

fn content_type(file: &Path) -> &'static str {
    match file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "wasm" => "application/wasm",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "ico" => "image/x-icon",
        "txt" | "ldr" | "mpd" | "dat" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get(port: u16, path: &str, host: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
        let mut reply = String::new();
        stream.read_to_string(&mut reply).unwrap();
        reply
    }

    #[test]
    fn serves_the_folder_and_nothing_else() {
        let root = std::env::temp_dir().join(format!("tessera-serve-{}", std::process::id()));
        let folder = root.join("site");
        fs::create_dir_all(folder.join("models")).unwrap();
        fs::write(root.join("secret.txt"), "secret").unwrap();
        fs::write(folder.join("index.html"), "<p>home</p>").unwrap();
        fs::write(folder.join("models/a b.mpd"), "0 model").unwrap();
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let served = folder.clone();
        std::thread::spawn(move || serve(listener, served));

        assert!(get(port, "/?x=1", "localhost").ends_with("<p>home</p>"));
        assert!(get(port, "/models/", "127.0.0.1:1").contains("href=\"a%20b.mpd\""));
        assert!(get(port, "/models/a%20b.mpd", "localhost").ends_with("0 model"));
        assert!(get(port, "/models", "localhost").starts_with("HTTP/1.1 301"));
        for path in ["/../secret.txt", "/%2e%2e/secret.txt", "/models/..%2F..%2Fsecret.txt", "/nothing"] {
            assert!(get(port, path, "localhost").starts_with("HTTP/1.1 404"), "{path}");
        }
        assert!(get(port, "/", "example.com").starts_with("HTTP/1.1 403"));
        fs::remove_dir_all(root).unwrap();
    }
}
