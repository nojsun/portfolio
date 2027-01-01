//! Builds the portfolio into `dist/`:
//!
//! - `content/site.toml` and `content/projects/*.toml` → the pages, in Spanish
//!   at the root and in English under `en/`;
//! - `content/plans/*.toml` → drawings with their washes, and 3D models;
//! - `static/` → copied as it is.
//!
//! `cargo run` builds the site; `cargo run -- --serve [port]` also previews it.
//! Links are relative, so it works at a domain root and under `/portfolio/`.

mod gallery;
mod glb;
mod model;
mod pages;
mod plan;
mod towers;
mod wash;

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    net::TcpListener,
    path::Path,
};

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Files the build makes, by their path in the site.
pub type Made = BTreeMap<String, Vec<u8>>;

/// The modules a page loads name each other, so each import gets a version
/// too: a browser must never mix an old file with a new one.
fn versioned_js(made: &mut Made) -> Res<()> {
    for file in ["vendor/three.js", "painter.js", "main.js"] {
        let mut text = fs::read_to_string(Path::new("static").join(file))?;
        for (name, bytes) in made.iter().filter(|(n, _)| n.ends_with(".js")) {
            text = text.replace(&format!("\"./{name}\""), &format!("\"./{name}?v={}\"", version(bytes)));
        }
        made.insert(file.into(), text.into_bytes());
    }
    Ok(())
}

/// A short hash (FNV-1a) of a file's bytes.
pub fn version(bytes: &[u8]) -> String {
    let h = bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    format!("{:08x}", h >> 32)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

fn build() -> Res<()> {
    let mut made = Made::new();
    versioned_js(&mut made)?;
    let mut css = fs::read_to_string("static/style.css")?;
    for font in ["poiret-one", "jost-400", "jost-500"] {
        let file = format!("fonts/{font}.woff2");
        css = css.replace(&file, &format!("{file}?v={}", version(&fs::read(Path::new("static").join(&file))?)));
    }
    made.insert("style.css".into(), css.into_bytes());
    pages::write(&mut made)?;

    let dist = Path::new("dist");
    if dist.exists() {
        fs::remove_dir_all(dist)?;
    }
    copy_dir(Path::new("static"), dist)?;
    for (path, bytes) in &made {
        let to = dist.join(path);
        fs::create_dir_all(to.parent().unwrap_or(dist))?;
        fs::write(to, bytes)?;
    }
    println!("Built {} files into dist/", made.len());
    Ok(())
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("jpg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

fn serve(port: u16) -> io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    println!("Serving dist/ at http://localhost:{port}/ (Ctrl+C to stop)");
    for stream in listener.incoming() {
        let mut stream = stream?;
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap_or(0);
        let request = String::from_utf8_lossy(&buf[..n]);
        let path = request.split_whitespace().nth(1).unwrap_or("/").split(['?', '#']).next().unwrap_or("/");
        let mut file = Path::new("dist").join(path.trim_start_matches('/'));
        if file.is_dir() {
            file = file.join("index.html");
        }
        let body = if path.split('/').any(|s| s == "..") { None } else { fs::read(&file).ok() };
        let (status, kind, body) = match body {
            Some(b) => ("200 OK", content_type(&file), b),
            None => ("404 Not Found", "text/plain", b"Not found".to_vec()),
        };
        let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n", body.len());
        let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(&body));
    }
    Ok(())
}

fn main() -> Res<()> {
    // Work from the project folder, wherever this is run from.
    std::env::set_current_dir(env!("CARGO_MANIFEST_DIR"))?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [flag, file, name] = args.as_slice()
        && flag == "--import"
    {
        if file.ends_with(".json") {
            let bytes = model::thread(&towers::import(file.as_ref()).map_err(|e| format!("{file}: {e}"))?.to_bytes());
            fs::write(format!("content/models/{name}.bin"), &bytes)?;
            println!("content/models/{name}.bin: {} KB", bytes.len() / 1000);
            return Ok(());
        }
        let models = glb::import(&fs::read(file).map_err(|e| format!("{file}: {e}"))?)?;
        for (m, end) in models.iter().zip(["", "-outside"]) {
            let (to, bytes) = (format!("content/models/{name}{end}.bin"), m.to_bytes());
            fs::create_dir_all("content/models")?;
            fs::write(&to, &bytes)?;
            println!("{to}: {} KB", bytes.len() / 1000);
        }
        return Ok(());
    }
    build()?;
    if args.first().map(String::as_str) == Some("--serve") {
        serve(args.get(1).and_then(|p| p.parse().ok()).unwrap_or(8080))?;
    }
    Ok(())
}
