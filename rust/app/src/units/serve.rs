//! Local preview. Only files emitted by this process are exposed.
use super::metadata::discovery;
use base64::{Engine, engine::general_purpose::STANDARD};
use clap::ArgMatches;
use std::{
    collections::HashSet,
    fs,
    io::{self, BufRead, BufReader, Read, Seek, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, RwLock},
    thread,
    time::{Duration, SystemTime},
};

fn mime(p: &Path) -> &'static str {
    match p
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript",
        "json" | "map" => "application/json",
        "xml" => "application/xml",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "jpeg" | "jpg" => "image/jpeg",
        "gif" => "image/gif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "txt" | "md" => "text/plain; charset=utf-8",
        "pdf" => "application/pdf",
        "webmanifest" => "application/manifest+json",
        "wasm" => "application/wasm",
        "bmp" => "image/bmp",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "3gp" => "audio/3gpp",
        "aac" => "audio/aac",
        "flac" => "audio/flac",
        "m4a" => "audio/mp4",
        "mp3" => "audio/mpeg",
        "ogg" | "oga" => "audio/ogg",
        "wav" => "audio/wav",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}

fn decode(path: &str) -> Option<String> {
    let mut bytes = path.bytes();
    let mut out = Vec::new();
    while let Some(b) = bytes.next() {
        out.push(if b == b'%' {
            let mut hex = || (bytes.next()? as char).to_digit(16);
            (16 * hex()? + hex()?) as u8
        } else {
            b
        });
    }
    let s = String::from_utf8(out).ok()?;
    if s.contains(['\\', ':'])
        || s.chars().any(char::is_control)
        || s.split('/').any(|p| matches!(p, "." | ".."))
    {
        return None;
    }
    Some(s)
}

#[derive(Debug, PartialEq)]
enum Route {
    File(PathBuf),
    Redirect(String),
    Missing,
}
struct Site {
    root: PathBuf,
    prefix: String,
    files: HashSet<PathBuf>,
}
impl Site {
    fn file(&self, rel: &str) -> Option<PathBuf> {
        if !self.files.contains(Path::new(rel)) {
            return None;
        }
        let path = self.root.join(rel);
        // Never serve or remove a replacement symlink, even to another generated file.
        if path.canonicalize().ok()? != path {
            return None;
        }
        (path.starts_with(&self.root) && path.is_file()).then_some(path)
    }
    fn route(&self, target: &str) -> Route {
        let url = target.split('?').next().unwrap_or("");
        let Some(raw) = url.strip_prefix(&self.prefix) else {
            return Route::Missing;
        };
        if !url.starts_with('/') || url.contains("//") || (!raw.is_empty() && !raw.starts_with('/'))
        {
            return Route::Missing;
        }
        let Some(path) = decode(raw.trim_matches('/')) else {
            return Route::Missing;
        };
        if path.starts_with('/') || path.contains("//") {
            return Route::Missing;
        }
        let index = if path.is_empty() {
            "index.html".into()
        } else {
            format!("{path}/index.html")
        };
        let html = format!("{path}.html");
        if raw.ends_with('/') {
            if let Some(p) = self.file(&index) {
                return Route::File(p);
            }
            if !path.is_empty() && (self.file(&html).is_some() || self.file(&path).is_some()) {
                return Route::Redirect(url.trim_end_matches('/').into());
            }
        } else {
            if !path.is_empty()
                && let Some(p) = self.file(&path).or_else(|| self.file(&html))
            {
                return Route::File(p);
            }
            if self.file(&index).is_some() {
                return Route::Redirect(format!("{url}/"));
            }
        }
        Route::Missing
    }
}

fn headers(socket: &TcpStream) -> io::Result<String> {
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(socket.take(16384));
    let mut s = String::new();
    while reader.read_line(&mut s)? > 0 {
        if s.ends_with("\r\n\r\n") {
            return Ok(s);
        }
    }
    Err(io::ErrorKind::InvalidData.into())
}
/// First and last byte of a single range. `None` ignores the header, as HTTP permits
/// for several ranges or an unknown form. `Some(None)` starts after the end of the file.
fn byte_range(value: &str, size: u64) -> Option<Option<(u64, u64)>> {
    let (from, to) = value.trim().strip_prefix("bytes=")?.split_once('-')?;
    if from.is_empty() {
        let last: u64 = to.parse().ok()?;
        return Some((last > 0 && size > 0).then(|| (size.saturating_sub(last), size - 1)));
    }
    let start: u64 = from.parse().ok()?;
    let end: u64 = if to.is_empty() {
        u64::MAX
    } else {
        to.parse().ok()?
    };
    if end < start {
        return None;
    }
    Some((start < size).then(|| (start, end.min(size - 1))))
}
fn http(mut socket: TcpStream, site: &RwLock<Site>) -> io::Result<()> {
    let request = headers(&socket)?;
    let mut parts = request
        .lines()
        .next()
        .unwrap_or("")
        .split_ascii_whitespace();
    let method = parts.next().unwrap_or("");
    let url = parts.next().unwrap_or("");
    if !matches!(method, "GET" | "HEAD") || url.chars().any(char::is_control) {
        return socket.write_all(
            b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
        );
    }
    let site = site.read().unwrap();
    let (status, path) = match site.route(url) {
        Route::Redirect(to) => {
            return write!(
                socket,
                "HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
        }
        Route::File(p) => ("200 OK", Some(p)),
        Route::Missing => ("404 Not Found", site.file("404.html")),
    };
    let mut file = path.as_ref().map(fs::File::open).transpose()?;
    drop(site);
    let size = match &file {
        Some(f) => f.metadata()?.len(),
        None => 0,
    };
    // Media players seek with byte ranges, and Safari does not play without them.
    let asked = request
        .lines()
        .find_map(|line| {
            line.split_once(':')
                .filter(|(k, _)| k.eq_ignore_ascii_case("range"))
        })
        .filter(|_| status.starts_with("200"))
        .and_then(|(_, value)| byte_range(value, size));
    let (status, range, start, length) = match asked {
        Some(Some((start, end))) => (
            "206 Partial Content",
            format!("Content-Range: bytes {start}-{end}/{size}\r\n"),
            start,
            end - start + 1,
        ),
        Some(None) => (
            "416 Range Not Satisfiable",
            format!("Content-Range: bytes */{size}\r\n"),
            0,
            0,
        ),
        None => (status, "Accept-Ranges: bytes\r\n".into(), 0, size),
    };
    let ty = path.as_deref().map(mime).unwrap_or("text/plain");
    write!(
        socket,
        "HTTP/1.1 {status}\r\nContent-Type: {ty}\r\nContent-Disposition: inline\r\nCache-Control: no-store\r\n{range}Content-Length: {length}\r\nConnection: close\r\n\r\n"
    )?;
    if method == "GET"
        && let Some(f) = &mut file
    {
        f.seek(io::SeekFrom::Start(start))?;
        io::copy(&mut f.take(length), &mut socket)?;
    }
    Ok(())
}

// RFC 6455 uses SHA-1 solely for the public handshake challenge.
fn accept_key(key: &str) -> String {
    let mut bytes = format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").into_bytes();
    let bits = bytes.len() as u64 * 8;
    bytes.push(128);
    while bytes.len() % 64 != 56 {
        bytes.push(0)
    }
    bytes.extend(bits.to_be_bytes());
    let mut h = [
        0x67452301u32,
        0xefcdab89,
        0x98badcfe,
        0x10325476,
        0xc3d2e1f0,
    ];
    for block in bytes.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*chunk)
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1)
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, x) in w.into_iter().enumerate() {
            let (f, k) = match i {
                0..20 => ((b & c) | (!b & d), 0x5a827999),
                20..40 => (b ^ c ^ d, 0x6ed9eba1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(x);
            [a, b, c, d, e] = [t, a, b.rotate_left(30), c, d];
        }
        for (v, x) in h.iter_mut().zip([a, b, c, d, e]) {
            *v = v.wrapping_add(x)
        }
    }
    STANDARD.encode(h.map(u32::to_be_bytes).concat())
}
const REBUILD: &[u8] = b"\x81\x07rebuild";
type Clients = Mutex<Vec<TcpStream>>;
fn upgrade(mut socket: TcpStream, clients: &Clients) -> io::Result<()> {
    let req = headers(&socket)?;
    let header = |name: &str| {
        req.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map_or("", |(_, v)| v.trim())
    };
    let key = header("Sec-WebSocket-Key");
    if !req.starts_with("GET ")
        || !header("Upgrade").eq_ignore_ascii_case("websocket")
        || !header("Connection")
            .split(',')
            .any(|s| s.trim().eq_ignore_ascii_case("upgrade"))
        || header("Sec-WebSocket-Version") != "13"
        || !STANDARD.decode(key).is_ok_and(|b| b.len() == 16)
    {
        return socket.write_all(b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n");
    }
    let mut peers = clients.lock().unwrap();
    write!(
        socket,
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
        accept_key(key)
    )?;
    socket.set_nonblocking(true)?;
    peers.push(socket);
    Ok(())
}
fn notify(clients: &Clients) {
    clients
        .lock()
        .unwrap()
        .retain_mut(|s| s.write_all(REBUILD).is_ok());
}
fn bind(port: u16, name: &str) -> io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port)).inspect_err(|err| {
        if err.kind() == io::ErrorKind::AddrInUse {
            eprintln!("{name} port {port} is already in use")
        }
    })
}
fn listen(
    listener: TcpListener,
    handler: impl Fn(TcpStream) -> io::Result<()> + Send + Sync + 'static,
) {
    let handler = Arc::new(handler);
    thread::spawn(move || {
        for socket in listener.incoming().flatten() {
            let handler = handler.clone();
            thread::spawn(move || {
                let _ = handler(socket);
            });
        }
    });
}

mod watcher;
pub(crate) use watcher::ChangedPaths;
use watcher::snapshot;

fn reload(host: &str, port: u16) -> String {
    format!(
        r#"(()=>{{const wsProtocol=window.location.protocol==="https:"?"wss:":"ws:";const socket=new WebSocket(wsProtocol+"//{host}:{port}");socket.addEventListener("message",()=>document.location.reload(true));}})();"#
    )
}

pub(super) fn collect(dir: &Path, rel: &Path, files: &mut HashSet<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir.join(rel))? {
        let entry = entry?;
        let path = rel.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            collect(dir, &path, files)?
        } else if kind.is_file() {
            files.insert(path);
        }
    }
    Ok(())
}

fn publish(
    site: &RwLock<Site>,
    stage: &Path,
    patch: Option<(&str, &str)>,
    retained: HashSet<PathBuf>,
) -> io::Result<()> {
    let mut files = HashSet::new();
    collect(stage, Path::new(""), &mut files)?;
    let mut site = site.write().unwrap();
    for rel in &files {
        let from = stage.join(rel);
        if let Some((old, new)) = patch
            && rel.extension().is_some_and(|e| e == "html")
        {
            let text = fs::read_to_string(&from)?;
            fs::write(&from, text.replace(old, new))?;
        }
        let dest = site.root.join(rel);
        let parent = dest.parent().unwrap();
        fs::create_dir_all(parent)?;
        if parent.canonicalize()? != parent {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if site.files.contains(rel)
            && fs::symlink_metadata(&dest).is_ok_and(|m| m.is_file())
            && fs::metadata(&from)?.len() == fs::metadata(&dest)?.len()
            && fs::read(&from)? == fs::read(&dest)?
        {
            continue;
        }
        fs::rename(from, dest)?;
    }
    files.extend(retained);
    for stale in site.files.difference(&files) {
        if let Some(p) = site.file(stale.to_str().ok_or(io::ErrorKind::InvalidData)?) {
            fs::remove_file(p)?
        }
    }
    site.files = files;
    Ok(())
}

#[cfg(test)]
pub(super) fn run(
    m: &ArgMatches,
    fixture: &Path,
    input: &Path,
    output: &Path,
    emit: impl Fn(&Path, Option<String>) -> io::Result<()>,
) -> io::Result<()> {
    run_portable(
        m,
        &fixture.join("glint.config.yaml"),
        Some(&fixture.join("overrides")),
        input,
        output,
        emit,
    )
}

pub fn run_portable(
    m: &ArgMatches,
    config_path: &Path,
    overrides_dir: Option<&Path>,
    input: &Path,
    output: &Path,
    mut emit: impl FnMut(&Path, Option<String>) -> io::Result<()>,
) -> io::Result<()> {
    run_incremental(
        m,
        config_path,
        overrides_dir,
        input,
        output,
        |out, script, _| {
            emit(out, script)?;
            Ok(HashSet::new())
        },
    )
}

pub(crate) fn preview_base_path(m: &ArgMatches) -> io::Result<String> {
    let base = m.get_one::<String>("baseDir").unwrap().trim_matches('/');
    let prefix = if base.is_empty() {
        String::new()
    } else {
        format!("/{base}")
    };
    if decode(&prefix).is_none() || prefix.contains(['?', '#', ' ']) || prefix.contains("//") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid --baseDir",
        ));
    }
    Ok(prefix)
}

pub(crate) fn run_incremental(
    m: &ArgMatches,
    config_path: &Path,
    overrides_dir: Option<&Path>,
    input: &Path,
    output: &Path,
    mut emit: impl FnMut(&Path, Option<String>, ChangedPaths) -> io::Result<HashSet<PathBuf>>,
) -> io::Result<()> {
    let serve = m.get_flag("serve");
    let port = *m.get_one::<u16>("port").unwrap();
    let mut ws_port = *m.get_one::<u16>("wsPort").unwrap();
    let host = m.get_one::<String>("remoteDevHost").unwrap().as_str();
    let host = if host.is_empty() { "localhost" } else { host };
    if !host
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b".-_:[]".contains(&b))
    {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let prefix = preview_base_path(m)?;
    fs::create_dir_all(output)?;
    super::assets::local::protect_output(config_path, output)?;
    let root = output.canonicalize()?;
    let source = input.canonicalize()?;
    if root.starts_with(&source) || source.starts_with(&root) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let site = Arc::new(RwLock::new(Site {
        root,
        prefix: prefix.clone(),
        files: HashSet::new(),
    }));
    let clients = Arc::new(Clients::default());
    let mut previous = snapshot(config_path, overrides_dir, input)?;
    let stage = output.join(format!(".glint-preview-{}", std::process::id()));
    // This loop is the only writer. The site lock excludes HTTP opens during publication.
    let mut initial = true;
    let mut force_full = false;
    let mut delay = 500;
    loop {
        let mut changes = ChangedPaths::default();
        if !initial {
            thread::sleep(Duration::from_millis(delay));
            clients.lock().unwrap().retain(
                |s| matches!(s.peek(&mut [0]),Err(e) if e.kind()==io::ErrorKind::WouldBlock),
            );
            let Ok(next) = previous.poll(config_path, overrides_dir, input) else {
                continue;
            };
            if !next.any() {
                delay = (delay + 100).min(1500);
                continue;
            }
            delay = 500;
            changes = next;
            changes.config |= force_full;
        }
        fs::create_dir(&stage)?;
        let script = serve.then(|| reload(host, ws_port));
        let result = crate::progress::timed(!initial, || {
            let retained = emit(&stage, script.clone(), changes)?;
            if initial && serve {
                let http_listener = bind(port, "HTTP")?;
                let ws_listener = bind(ws_port, "WebSocket")?;
                let actual = ws_listener.local_addr()?.port();
                let replacement = reload(host, actual);
                let patch = if ws_port == 0 {
                    Some((script.as_deref().unwrap(), replacement.as_str()))
                } else {
                    None
                };
                ws_port = actual;
                publish(&site, &stage, patch, retained)?;
                let addr = http_listener.local_addr()?;
                let shared = clients.clone();
                listen(ws_listener, move |s| upgrade(s, &shared));
                let shared = site.clone();
                listen(http_listener, move |s| http(s, &shared));
                if crate::terminal::out() {
                    crate::terminal::row(
                        "Local",
                        crate::terminal::paint("36", format_args!("http://{addr}{prefix}")),
                    );
                    if m.get_flag("verbose") {
                        crate::terminal::row("WebSocket port", ws_port);
                    }
                } else {
                    println!(
                        "Started a Glint server listening at http://{addr}{prefix} (WebSocket port {ws_port})"
                    );
                }
            } else {
                publish(&site, &stage, None, retained)?;
                notify(&clients);
            }
            Ok(())
        });
        force_full = result.is_err();
        fs::remove_dir_all(&stage)?;
        if initial {
            result?;
            if crate::terminal::out() {
                println!("  Watching for changes. Press Ctrl+C to stop.");
            }
            initial = false;
        } else if let Err(error) = result
            && crate::terminal::err()
        {
            eprintln!("    {error}");
        }
    }
}

#[cfg(test)]
mod incremental_tests;
#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};

    pub(super) struct Temp(pub(super) PathBuf);
    impl Temp {
        pub(super) fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("quartz-{name}-{}", std::process::id()));
            fs::create_dir(&root).unwrap();
            Self(root.canonicalize().unwrap())
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn routes() {
        let tmp = Temp::new("routes");
        let mut site = Site {
            root: tmp.0.clone(),
            prefix: String::new(),
            files: HashSet::new(),
        };
        fs::create_dir(tmp.0.join("dir")).unwrap();
        for file in [
            "foo.html",
            "dir/index.html",
            "a b.html",
            "404.html",
            "dir/table.base.html",
            "dir/map.canvas.html",
            "asset.css",
            "asset.css.html",
            "topics/cargo.lock.html",
        ] {
            if let Some(parent) = tmp.0.join(file).parent() {
                fs::create_dir_all(parent).unwrap();
            }
            fs::write(tmp.0.join(file), "test").unwrap();
            site.files.insert(file.into());
        }
        for slug in ["dir/map.canvas", "dir/table.base", "topics/cargo.lock"] {
            let file = Route::File(tmp.0.join(format!("{slug}.html")));
            assert_eq!(site.route(&format!("/{slug}?v=1")), file);
            assert_eq!(site.route(&format!("/{slug}.html")), file);
            assert_eq!(
                site.route(&format!("/{slug}/")),
                Route::Redirect(format!("/{slug}"))
            );
        }
        assert_eq!(
            site.route("/asset.css"),
            Route::File(tmp.0.join("asset.css"))
        );
        assert_eq!(site.route("/foo"), Route::File(tmp.0.join("foo.html")));
        assert_eq!(
            site.route("/a%20b?q=1"),
            Route::File(tmp.0.join("a b.html"))
        );
        assert_eq!(site.route("/dir"), Route::Redirect("/dir/".into()));
        assert_eq!(
            site.route("/dir/"),
            Route::File(tmp.0.join("dir/index.html"))
        );
        fs::write(tmp.0.join("dir.html"), "flat").unwrap();
        site.files.insert("dir.html".into());
        assert_eq!(
            site.route("/dir/"),
            Route::File(tmp.0.join("dir/index.html"))
        );
        fs::remove_file(tmp.0.join("dir/index.html")).unwrap();
        assert_eq!(site.route("/dir/"), Route::Redirect("/dir".into()));
        for bad in [
            "/bad",
            "/../foo",
            "/%2e%2e/foo",
            "/foo%5c..",
            "//foo",
            "/%2ffoo",
        ] {
            assert_eq!(site.route(bad), Route::Missing)
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("../", tmp.0.join("escape")).unwrap();
            site.files.insert("escape/test.html".into());
            assert_eq!(site.route("/escape/test"), Route::Missing);
            std::os::unix::fs::symlink("foo.html", tmp.0.join("alias.html")).unwrap();
            site.files.insert("alias.html".into());
            assert_eq!(site.route("/alias"), Route::Missing);
        }
        site.prefix = "/blog".into();
        assert_eq!(
            site.route("/blog/foo/"),
            Route::Redirect("/blog/foo".into())
        );
        assert_eq!(site.route("/blogger/foo"), Route::Missing);
        assert_eq!(site.route("/foo"), Route::Missing);
        for (ext, ty) in [
            ("webp", "image/webp"),
            ("avif", "image/avif"),
            ("woff2", "font/woff2"),
            ("svg", "image/svg+xml"),
            ("ico", "image/x-icon"),
        ] {
            assert_eq!(mime(Path::new(&format!("file.{ext}"))), ty);
        }
    }

    #[test]
    fn byte_ranges() {
        for (value, size, expected) in [
            ("bytes=0-", 10, Some(Some((0, 9)))),
            ("bytes=2-3", 10, Some(Some((2, 3)))),
            ("bytes=8-99", 10, Some(Some((8, 9)))),
            ("bytes=-4", 10, Some(Some((6, 9)))),
            ("bytes=-40", 10, Some(Some((0, 9)))),
            ("bytes=10-", 10, Some(None)),
            ("bytes=0-", 0, Some(None)),
            ("bytes=-0", 10, Some(None)),
            ("bytes=5-2", 10, None),
            ("bytes=0-1,4-5", 10, None),
            ("items=0-1", 10, None),
        ] {
            assert_eq!(byte_range(value, size), expected, "{value}");
        }
    }
    #[test]
    fn rfc6455() {
        assert_eq!(
            accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        assert_eq!(REBUILD, [&[0x81, 7][..], b"rebuild"].concat());
        let listener = bind(0, "test").unwrap();
        assert_eq!(
            bind(listener.local_addr().unwrap().port(), "HTTP")
                .unwrap_err()
                .kind(),
            io::ErrorKind::AddrInUse
        );
    }

    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    #[test]

    fn watch_overrides() {
        let temp = Temp::new("watch-overrides");
        let root = &temp.0;
        let input = root.join("content");
        fs::create_dir(&input).unwrap();
        fs::write(
            root.join("glint.config.yaml"),
            "configuration: {ignorePatterns: []}\nplugins: []",
        )
        .unwrap();
        let config_path = root.join("glint.config.yaml");
        let ovr_path = root.join("overrides");
        let initial = snapshot(&config_path, Some(&ovr_path), &input).unwrap();
        let styles = root.join("overrides/styles");
        fs::create_dir_all(&styles).unwrap();
        let custom = styles.join("custom.scss");
        fs::write(&custom, "a{}").unwrap();
        let added = snapshot(&config_path, Some(&ovr_path), &input).unwrap();
        assert_ne!(initial, added);
        fs::write(&custom, "a{color:red}").unwrap();
        assert_ne!(
            added,
            snapshot(&config_path, Some(&ovr_path), &input).unwrap()
        );
        fs::remove_file(custom).unwrap();
        assert_eq!(
            initial.overrides,
            snapshot(&config_path, Some(&ovr_path), &input)
                .unwrap()
                .overrides
        );
        let mut current = snapshot(&config_path, Some(&ovr_path), &input).unwrap();
        let markup = root.join("components/search/template.html");
        fs::create_dir_all(markup.parent().unwrap()).unwrap();
        fs::write(&markup, "{{{default}}}").unwrap();
        let changes = current.poll(&config_path, Some(&ovr_path), &input).unwrap();
        assert!(changes.config);
        assert!(changes.overrides.contains(&markup));
        fs::write(&markup, "<div>{{{default}}}</div>").unwrap();
        assert!(
            current
                .poll(&config_path, Some(&ovr_path), &input)
                .unwrap()
                .config
        );
    }

    #[test]
    fn live_preview() {
        // Run the blocking watcher in a child so the test can shut down both listeners.
        const ENV: &str = "GLINT_TEST_PREVIEW_ROOT";
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        if let Some(dir) = std::env::var_os(ENV) {
            let dir = PathBuf::from(dir);
            let input = dir.join("content");
            let args = crate::standalone_cli::command()
                .try_get_matches_from([
                    "quartz",
                    "build",
                    "--serve",
                    "--baseDir",
                    "blog",
                    "--port",
                    "0",
                    "--wsPort",
                    "0",
                    "--remoteDevHost",
                    "dev.test",
                ])
                .unwrap();
            run(
                args.subcommand_matches("build").unwrap(),
                &repo.join("fixtures/site"),
                &input,
                &dir.join("site"),
                |out, script| {
                    super::super::pipeline_emit::build_site_end_to_end(&repo, &input, out, script)
                        .map(|_| ())
                },
            )
            .unwrap();
            return;
        }
        let temp = Temp::new("live");
        fs::create_dir(temp.0.join("content")).unwrap();
        fs::create_dir(temp.0.join("content/01. demo")).unwrap();
        fs::write(
            temp.0.join("content/01. demo/Map.canvas"),
            r#"{"nodes":[],"edges":[]}"#,
        )
        .unwrap();
        let note = temp.0.join("content/index.md");
        fs::write(
            &note,
            "---\npublish: true\ntitle: Example\n---\nFirst version\n\n[[01. demo/Map.canvas]]",
        )
        .unwrap();
        let mut server = Server(
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "units::serve::tests::live_preview",
                    "--nocapture",
                ])
                .env(ENV, &temp.0)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let stdout = server.0.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if let Some((_, rest)) = line.split_once("http://127.0.0.1:") {
                    let (port, ws) = rest.split_once("/blog (WebSocket port ").unwrap();
                    tx.send((
                        port.parse::<u16>().unwrap(),
                        ws.trim_end_matches(')').parse::<u16>().unwrap(),
                    ))
                    .unwrap();
                    break;
                }
            }
        });
        let (port, ws) = rx.recv_timeout(Duration::from_secs(60)).unwrap();
        let get = |url: &str| {
            let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
            write!(s, "GET {url} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
            let mut body = String::new();
            s.read_to_string(&mut body).unwrap();
            body
        };
        let body = get("/blog/");
        assert!(body.starts_with("HTTP/1.1 200") && body.contains("First version"));
        assert!(
            body.contains("Content-Disposition: inline")
                && body.contains("Content-Type: text/html")
        );
        assert!(body.contains(&reload("dev.test", ws)));
        for suffix in ["", ".html"] {
            let canvas = get(&format!("/blog/01.-demo/map.canvas{suffix}"));
            assert!(canvas.starts_with("HTTP/1.1 200") && canvas.contains("canvas-frame"));
        }
        assert!(get("/blog").contains("Location: /blog/"));
        assert!(get("/other").starts_with("HTTP/1.1 404"));
        assert!(get("/blog/%2e%2e/index").starts_with("HTTP/1.1 404"));
        assert!(
            get("/blog/missing")
                .ends_with(&fs::read_to_string(temp.0.join("site/404.html")).unwrap())
        );
        let mut socket = TcpStream::connect(("127.0.0.1", ws)).unwrap();
        socket.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: keep-alive, Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n").unwrap();
        assert!(
            headers(&socket)
                .unwrap()
                .contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")
        );
        socket
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        fs::write(
            &note,
            "---\npublish: true\ntitle: Example\n---\nSecond version!",
        )
        .unwrap();
        let mut frame = [0; 9];
        socket.read_exact(&mut frame).unwrap();
        assert_eq!(frame, REBUILD);
        assert!(get("/blog/").contains("Second version!"));
        let asset = temp.0.join("content/check.txt");
        fs::write(&asset, "Synthetic asset").unwrap();
        socket.read_exact(&mut frame).unwrap();
        assert_eq!(frame, REBUILD);
        assert!(get("/blog/check.txt").ends_with("Synthetic asset"));
        fs::remove_file(asset).unwrap();
        socket.read_exact(&mut frame).unwrap();
        assert_eq!(frame, REBUILD);
        assert!(get("/blog/check.txt").starts_with("HTTP/1.1 404"));
        assert!(!temp.0.join("site/check.txt").exists());
    }
}
