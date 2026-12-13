use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::UNIX_EPOCH;

use crate::model::page_file_name;

const RELOAD_PATH: &str = "/__siteforge/reload";
const FOLLOW_PATH: &str = "/__siteforge/follow";
const FRAME_PATH: &str = "/__siteforge/frame";
const FOCUS_PATH: &str = "/__siteforge/focus";
const PICK_PATH: &str = "/__siteforge/pick";
const RELOAD_SNIPPET: &str = r#"<script>
(function(){
  var last=null;
  var scrollKey="siteforge-scroll:"+location.pathname;
  try {
    var saved=sessionStorage.getItem(scrollKey);
    if(saved){
      var y=parseInt(saved,10)||0;
      requestAnimationFrame(function(){ window.scrollTo(0, y); });
    }
  } catch(e){}
  window.addEventListener("pagehide", function(){
    try { sessionStorage.setItem(scrollKey, String(window.scrollY||0)); } catch(e){}
  });
  function norm(p){
    p=(p||"").replace(/^\/+/,"").replace(/\/+$/,"");
    if(p.slice(-11)==="/index.html") p=p.slice(0,-11).replace(/\/+$/,"");
    else if(p==="index.html") p="";
    else if(p.slice(-5)===".html") p=p.slice(0,-5);
    return p;
  }
  function applyFrame(px){
    var n=parseInt(px,10);
    if(!n) return;
    var body=document.body;
    if(!body) return;
    body.style.maxWidth=n+"px";
    body.style.marginLeft="auto";
    body.style.marginRight="auto";
  }
  function safeId(id){
    return /^[a-z0-9.]{1,80}$/.test(id||"") ? id : "";
  }
  var shown="";
  function showFocus(id){
    id=safeId((id||"").trim());
    var prev=document.querySelector("[data-siteforge-focus]");
    if(prev && prev.getAttribute("data-siteforge")!==id) prev.removeAttribute("data-siteforge-focus");
    if(!id){ shown=""; return; }
    var el=document.querySelector('[data-siteforge="'+id+'"]');
    if(!el) return;
    el.setAttribute("data-siteforge-focus","1");
    if(shown!==id){
      shown=id;
      try { el.scrollIntoView({block:"center", inline:"nearest"}); } catch(e){}
    }
  }
  if(!document.getElementById("siteforge-focus-style")){
    var style=document.createElement("style");
    style.id="siteforge-focus-style";
    style.textContent="[data-siteforge-focus]{outline:2px solid rgba(61,139,253,.85);outline-offset:3px}";
    (document.head||document.documentElement).appendChild(style);
  }
  document.addEventListener("click", function(ev){
    var node=ev.target && ev.target.closest ? ev.target.closest("[data-siteforge]") : null;
    if(!node) return;
    var id=safeId(node.getAttribute("data-siteforge"));
    if(!id) return;
    var path=location.pathname||"/";
    fetch("/__siteforge/pick",{method:"POST",cache:"no-store",headers:{"Content-Type":"text/plain"},body:path+"\n"+id}).catch(function(){});
  }, true);
  function tick(){
    fetch("/__siteforge/frame",{cache:"no-store"}).then(function(r){return r.text();}).then(applyFrame).catch(function(){});
    fetch("/__siteforge/focus",{cache:"no-store"}).then(function(r){return r.text();}).then(showFocus).catch(function(){});
    fetch("/__siteforge/follow",{cache:"no-store"}).then(function(r){return r.text();}).then(function(path){
      if(!path) return;
      if(norm(location.pathname)!==norm(path)) location.assign("/"+path);
    }).catch(function(){}).then(function(){
      return fetch("/__siteforge/reload",{cache:"no-store"});
    }).then(function(r){return r&&r.text?r.text():"";}).then(function(t){
      if(!t) return;
      if(last===null) last=t;
      else if(t!==last){
        try { sessionStorage.setItem(scrollKey, String(window.scrollY||0)); } catch(e){}
        location.reload();
      }
    }).catch(function(){});
    setTimeout(tick,300);
  }
  tick();
})();
</script>"#;

/// Browser path and follow target name the same page, including pretty
/// `/blog/` and file `blog/index.html` or `blog.html`.
pub fn follow_same(here: &str, target: &str) -> bool {
    normalize_follow(here) == normalize_follow(target)
}

fn normalize_follow(path: &str) -> String {
    let mut text = path
        .trim()
        .trim_start_matches('/')
        .trim_end_matches('/')
        .to_string();
    if let Some(rest) = text.strip_suffix("/index.html") {
        text = rest.trim_end_matches('/').to_string();
    } else if text == "index.html" {
        text.clear();
    } else if let Some(rest) = text.strip_suffix(".html") {
        text = rest.to_string();
    }
    text
}

pub struct StaticServer {
    pub port: u16,
    root: Arc<Mutex<PathBuf>>,
    generation: Arc<AtomicU64>,
    follow: Arc<Mutex<String>>,
    frame: Arc<Mutex<u32>>,
    focus: Arc<Mutex<String>>,
    picked: Arc<Mutex<String>>,
}

impl StaticServer {
    pub fn start(root: PathBuf) -> std::io::Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let port = listener.local_addr()?.port();
        let root = Arc::new(Mutex::new(root));
        let generation = Arc::new(AtomicU64::new(0));
        let follow = Arc::new(Mutex::new(String::new()));
        let frame = Arc::new(Mutex::new(1280u32));
        let focus = Arc::new(Mutex::new(String::new()));
        let picked = Arc::new(Mutex::new(String::new()));
        let serve_root = Arc::clone(&root);
        let serve_gen = Arc::clone(&generation);
        let serve_follow = Arc::clone(&follow);
        let serve_frame = Arc::clone(&frame);
        let serve_focus = Arc::clone(&focus);
        let serve_picked = Arc::clone(&picked);
        thread::spawn(move || {
            for stream in listener.incoming() {
                if let Ok(stream) = stream {
                    let serve_root = Arc::clone(&serve_root);
                    let serve_gen = Arc::clone(&serve_gen);
                    let serve_follow = Arc::clone(&serve_follow);
                    let serve_frame = Arc::clone(&serve_frame);
                    let serve_focus = Arc::clone(&serve_focus);
                    let serve_picked = Arc::clone(&serve_picked);
                    thread::spawn(move || {
                        let _ = handle_client(
                            stream,
                            &serve_root,
                            &serve_gen,
                            &serve_follow,
                            &serve_frame,
                            &serve_focus,
                            &serve_picked,
                        );
                    });
                }
            }
        });
        Ok(Self {
            port,
            root,
            generation,
            follow,
            frame,
            focus,
            picked,
        })
    }

    pub fn set_root(&self, root: PathBuf) {
        if let Ok(mut guard) = self.root.lock() {
            *guard = root;
        }
        self.bump_generation();
    }

    pub fn bump_generation(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    /// Page file the open browser should show. Empty leaves the tab where it is.
    /// The injected script reads `/__siteforge/follow`. The TUI never sets this.
    pub fn set_follow(&self, path: &str) {
        if let Ok(mut guard) = self.follow.lock() {
            *guard = path.trim_start_matches('/').to_string();
        }
    }

    /// CSS pixel width the preview page should use. Desktop is 1280.
    pub fn set_frame(&self, px: u32) {
        if let Ok(mut guard) = self.frame.lock() {
            *guard = px.max(1);
        }
    }

    /// Element id the open page should scroll to and highlight. Empty clears it.
    pub fn set_focus(&self, id: &str) {
        let id = id.trim();
        if !id.is_empty() && crate::anchor::parse(id).is_none() {
            return;
        }
        if let Ok(mut guard) = self.focus.lock() {
            *guard = id.to_string();
        }
    }

    /// Record a click from the preview page. `path` is the browser pathname.
    pub fn note_pick(&self, path: &str, id: &str) -> bool {
        let Some(body) = encode_pick(path, id) else {
            return false;
        };
        if let Ok(mut guard) = self.picked.lock() {
            *guard = body;
        }
        true
    }

    /// The latest click, if the browser reported one since the last take.
    pub fn take_pick(&self) -> Option<(String, String)> {
        let mut guard = self.picked.lock().ok()?;
        if guard.is_empty() {
            return None;
        }
        let body = std::mem::take(&mut *guard);
        decode_pick(&body)
    }

    pub fn url_for(&self, slug: &str, pretty: bool) -> String {
        format!(
            "http://127.0.0.1:{}/{}",
            self.port,
            page_file_name(slug, pretty)
        )
    }
}

pub fn serve_dir_blocking(root: PathBuf, port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", port))?;
    let root = Arc::new(Mutex::new(root));
    let generation = Arc::new(AtomicU64::new(0));
    eprintln!(
        "Serving {} at http://127.0.0.1:{}/",
        root.lock().unwrap().display(),
        port
    );
    for stream in listener.incoming() {
        if let Ok(stream) = stream {
            let root = Arc::clone(&root);
            let generation = Arc::clone(&generation);
            thread::spawn(move || {
                let follow = Arc::new(Mutex::new(String::new()));
                let frame = Arc::new(Mutex::new(1280u32));
                let focus = Arc::new(Mutex::new(String::new()));
                let picked = Arc::new(Mutex::new(String::new()));
                let _ = handle_client(stream, &root, &generation, &follow, &frame, &focus, &picked);
            });
        }
    }
    Ok(())
}

fn handle_client(
    mut stream: TcpStream,
    root: &Arc<Mutex<PathBuf>>,
    generation: &Arc<AtomicU64>,
    follow: &Arc<Mutex<String>>,
    frame: &Arc<Mutex<u32>>,
    focus: &Arc<Mutex<String>>,
    picked: &Arc<Mutex<String>>,
) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(5)))?;
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf)?;
    if n == 0 {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    if !request_host_allowed(&req) {
        let body = b"Bad Request";
        let header = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        stream.write_all(body)?;
        return Ok(());
    }
    let head = request_is_head(&req);
    let path = parse_path(&req).unwrap_or("/");
    let root_path = root
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|e| e.into_inner().clone());

    if path == RELOAD_PATH {
        let token = reload_token(&root_path, generation.load(Ordering::Relaxed));
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            token.len()
        );
        stream.write_all(header.as_bytes())?;
        if !head {
            stream.write_all(token.as_bytes())?;
        }
        return Ok(());
    }
    if path == FOLLOW_PATH {
        let body = follow.lock().map(|guard| guard.clone()).unwrap_or_default();
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        if !head {
            stream.write_all(body.as_bytes())?;
        }
        return Ok(());
    }
    if path == FOCUS_PATH {
        let body = focus.lock().map(|guard| guard.clone()).unwrap_or_default();
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        if !head {
            stream.write_all(body.as_bytes())?;
        }
        return Ok(());
    }
    if request_targets(path_of(&req).as_deref(), PICK_PATH) && request_is_post(&req) {
        let raw = req.split("\r\n\r\n").nth(1).unwrap_or("").trim();
        if let Some(body) = accept_pick(raw) {
            if let Ok(mut guard) = picked.lock() {
                *guard = body;
            }
        }
        let header =
            "HTTP/1.1 204 No Content\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
        stream.write_all(header.as_bytes())?;
        return Ok(());
    }
    if path == FRAME_PATH {
        let px = frame.lock().map(|guard| *guard).unwrap_or(1280);
        let body = px.to_string();
        let header = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(header.as_bytes())?;
        if !head {
            stream.write_all(body.as_bytes())?;
        }
        return Ok(());
    }

    let (status, mut body, ctype, extra_cache) = match resolve_file(&root_path, path) {
        Some((bytes, mime)) => ("200 OK", bytes, mime, html_cache_header(mime)),
        None => {
            let fallback = root_path.join("404.html");
            if let Some(bytes) = read_confined(&root_path, &fallback) {
                (
                    "404 Not Found",
                    bytes,
                    "text/html; charset=utf-8",
                    "Cache-Control: no-cache\r\n",
                )
            } else {
                (
                    "404 Not Found",
                    b"Not Found".to_vec(),
                    "text/plain; charset=utf-8",
                    "",
                )
            }
        }
    };
    if ctype.starts_with("text/html") {
        inject_reload_script(&mut body);
    }
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\n{extra_cache}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    if !head {
        stream.write_all(&body)?;
    }
    Ok(())
}

fn request_is_head(req: &str) -> bool {
    req.lines()
        .next()
        .and_then(|line| line.split_whitespace().next())
        == Some("HEAD")
}

fn html_cache_header(mime: &str) -> &'static str {
    if mime.starts_with("text/html") {
        "Cache-Control: no-cache\r\n"
    } else {
        ""
    }
}

fn reload_token(root: &Path, generation: u64) -> String {
    let mtime = std::fs::metadata(root.join("index.html"))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{generation}-{mtime}")
}

fn inject_reload_script(body: &mut Vec<u8>) {
    let Ok(html) = std::str::from_utf8(body) else {
        return;
    };
    if html.contains(RELOAD_PATH) {
        return;
    }
    if let Some(idx) = html.rfind("</body>") {
        let mut out = String::with_capacity(html.len() + RELOAD_SNIPPET.len());
        out.push_str(&html[..idx]);
        out.push_str(RELOAD_SNIPPET);
        out.push_str(&html[idx..]);
        *body = out.into_bytes();
    } else {
        body.extend_from_slice(RELOAD_SNIPPET.as_bytes());
    }
}

fn encode_pick(path: &str, id: &str) -> Option<String> {
    let path = path.trim().trim_start_matches('/');
    let id = id.trim();
    if crate::anchor::parse(id).is_none() || !pick_path_ok(path) {
        return None;
    }
    Some(format!("{path}\n{id}"))
}

fn decode_pick(body: &str) -> Option<(String, String)> {
    let (path, id) = body.split_once('\n')?;
    if crate::anchor::parse(id.trim()).is_none() || !pick_path_ok(path.trim()) {
        return None;
    }
    Some((path.trim().to_string(), id.trim().to_string()))
}

fn accept_pick(raw: &str) -> Option<String> {
    let (path, id) = raw.split_once('\n').unwrap_or(("", raw));
    encode_pick(path, id)
}

fn pick_path_ok(path: &str) -> bool {
    if path.contains("..") || path.contains('\\') || path.contains('\n') {
        return false;
    }
    path.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

fn path_of(req: &str) -> Option<String> {
    let line = req.lines().next()?;
    let mut parts = line.split_whitespace();
    let _method = parts.next()?;
    let target = parts.next()?;
    Some(target.split('?').next().unwrap_or(target).to_string())
}

fn request_targets(path: Option<&str>, expected: &str) -> bool {
    path == Some(expected)
}

fn request_is_post(req: &str) -> bool {
    req.lines()
        .next()
        .and_then(|line| line.split_whitespace().next())
        == Some("POST")
}

fn parse_path(req: &str) -> Option<&str> {
    let line = req.lines().next()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?;
    if method != "GET" && method != "HEAD" {
        return None;
    }
    let target = parts.next()?;
    Some(target.split('?').next().unwrap_or(target))
}

fn resolve_file(root: &Path, url_path: &str) -> Option<(Vec<u8>, &'static str)> {
    let decoded = percent_decode(url_path)?;
    let trimmed = decoded.trim_start_matches('/');
    let rel = if trimmed.is_empty() {
        PathBuf::from("index.html")
    } else {
        PathBuf::from(trimmed)
    };
    if !rel_is_safe(&rel) {
        return None;
    }
    let mut candidate = root.join(&rel);
    if candidate.is_dir() {
        candidate = candidate.join("index.html");
    }
    if let Some(bytes) = read_confined(root, &candidate) {
        return Some((bytes, mime_for(&candidate)));
    }
    let name = rel.file_name()?.to_string_lossy();
    if name.contains('.') {
        return None;
    }
    let html_rel = PathBuf::from(format!("{trimmed}.html"));
    if !rel_is_safe(&html_rel) {
        return None;
    }
    let candidate = root.join(&html_rel);
    let bytes = read_confined(root, &candidate)?;
    Some((bytes, mime_for(&candidate)))
}

fn rel_is_safe(rel: &Path) -> bool {
    rel.components().all(|component| {
        matches!(
            component,
            std::path::Component::Normal(_) | std::path::Component::CurDir
        )
    })
}

fn read_confined(root: &Path, file: &Path) -> Option<Vec<u8>> {
    let root = root.canonicalize().ok()?;
    let file = file.canonicalize().ok()?;
    if !file.starts_with(&root) || !file.is_file() {
        return None;
    }
    std::fs::read(file).ok()
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            0 => return None,
            b'%' => {
                if i + 2 >= bytes.len() {
                    return None;
                }
                let hi = hex_val(bytes[i + 1])?;
                let lo = hex_val(bytes[i + 2])?;
                let decoded = (hi << 4) | lo;
                if decoded == 0 {
                    return None;
                }
                out.push(decoded);
                i += 3;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn request_host_allowed(req: &str) -> bool {
    for line in req.lines().skip(1) {
        let line = line.trim();
        if line.is_empty() {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("host") && !host_is_local(value.trim()) {
            return false;
        }
    }
    true
}

fn host_is_local(host: &str) -> bool {
    let host = host.trim();
    if host.is_empty() {
        return false;
    }
    if let Some(inner) = host.strip_prefix('[') {
        let Some(end) = inner.find(']') else {
            return false;
        };
        let after = &inner[end + 1..];
        if !(after.is_empty() || after.starts_with(':')) {
            return false;
        }
        return inner[..end].eq_ignore_ascii_case("::1");
    }
    let name = if let Some((name, _)) = host.rsplit_once(':') {
        if name.contains(':') {
            return false;
        }
        name
    } else {
        host
    };
    name.eq_ignore_ascii_case("localhost") || name == "127.0.0.1"
}

fn mime_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" | "webmanifest" => "application/json",
        "xml" => "application/xml",
        "txt" => "text/plain; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn serves_index_and_blocks_parent_dir() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dd_serve_{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), b"<h1>hi</h1>").unwrap();
        let server = StaticServer::start(dir.clone()).expect("bind");
        let body = http_get(server.port, "/");
        assert!(body.contains("<h1>hi</h1>"), "got: {body}");
        assert!(
            body.contains("/__siteforge/reload"),
            "preview HTML should inject live-reload: {body}"
        );
        assert!(
            body.contains("/__siteforge/follow"),
            "preview HTML should inject follow: {body}"
        );
        server.set_follow("about/index.html");
        let follow = http_get(server.port, "/__siteforge/follow");
        let follow_body = follow.split("\r\n\r\n").nth(1).unwrap_or("");
        assert_eq!(follow_body, "about/index.html");
        let denied = http_get(server.port, "/../Cargo.toml");
        assert!(denied.contains("Not Found") || denied.contains("404"));
        let reload = http_get(server.port, "/__siteforge/reload");
        assert!(reload.contains("\r\n\r\n"), "{reload}");
        let token = reload.split("\r\n\r\n").nth(1).unwrap_or("");
        assert!(token.contains('-'), "token={token}");
        server.bump_generation();
        let reload2 = http_get(server.port, "/__siteforge/reload");
        let token2 = reload2.split("\r\n\r\n").nth(1).unwrap_or("");
        assert_ne!(token, token2, "generation bump should change reload token");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn preview_rejects_encoded_parent_bad_host_and_outside_symlink() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dd_serve_confine_{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), b"<h1>hi</h1>").unwrap();
        std::fs::write(dir.join("about"), b"about-page").unwrap();
        let parent_secret = dir
            .parent()
            .unwrap()
            .join(format!("dd_serve_parent_{n}.txt"));
        std::fs::write(&parent_secret, b"PARENTSECRET").unwrap();
        let outside = std::env::temp_dir().join(format!("dd_serve_outside_{n}"));
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), b"TOPSECRET").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.join("secret.txt"), dir.join("leak.txt")).unwrap();
            std::os::unix::fs::symlink(outside.join("secret.txt"), dir.join("404.html")).unwrap();
        }
        let server = StaticServer::start(dir.clone()).expect("bind");

        let encoded_name = parent_secret.file_name().unwrap().to_string_lossy();
        let encoded = http_get(server.port, &format!("/%2e%2e/{encoded_name}"));
        assert!(
            !encoded.contains("PARENTSECRET"),
            "percent-decoded .. must not leave the export dir: {encoded}"
        );
        assert!(encoded.contains("404") || encoded.contains("Not Found"));
        let encoded_slash = http_get(server.port, &format!("/%2e%2e%2f{encoded_name}"));
        assert!(!encoded_slash.contains("PARENTSECRET"), "{encoded_slash}");

        let null_path = http_get(server.port, "/%00");
        assert!(null_path.contains("404") || null_path.contains("Not Found"));

        let extensionless = http_get(server.port, "/about");
        assert!(extensionless.contains("about-page"), "{extensionless}");

        let missing_host = http_get_host(server.port, "/", None);
        assert!(missing_host.contains("<h1>hi</h1>"), "{missing_host}");
        let local_host = http_get_host(server.port, "/", Some("localhost:9"));
        assert!(local_host.contains("<h1>hi</h1>"), "{local_host}");
        let v6 = http_get_host(server.port, "/", Some("[::1]:9"));
        assert!(v6.contains("<h1>hi</h1>"), "{v6}");

        let evil = http_get_host(server.port, "/", Some("evil.example"));
        assert!(evil.starts_with("HTTP/1.1 400"), "{evil}");
        assert!(!evil.contains("evil.example"), "{evil}");
        assert!(!evil.contains("<h1>hi</h1>"), "{evil}");

        #[cfg(unix)]
        {
            let leak = http_get(server.port, "/leak.txt");
            assert!(!leak.contains("TOPSECRET"), "{leak}");
            let missing = http_get(server.port, "/missing.html");
            assert!(!missing.contains("TOPSECRET"), "{missing}");
            assert!(missing.contains("Not Found"), "{missing}");
        }

        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&outside).ok();
        std::fs::remove_file(&parent_secret).ok();
    }

    #[test]
    fn follow_treats_pretty_and_file_paths_as_the_same_page() {
        assert!(super::follow_same("/blog/", "blog/index.html"));
        assert!(super::follow_same("/blog.html", "blog/index.html"));
        assert!(super::follow_same("/", "index.html"));
        assert!(!super::follow_same("/blog/", "about/index.html"));
        assert!(RELOAD_SNIPPET.contains("setTimeout(tick,300)"));
        assert_eq!(RELOAD_SNIPPET.matches("setTimeout(tick,300)").count(), 1);
        assert!(RELOAD_SNIPPET.contains("index.html"));
        assert!(RELOAD_SNIPPET.contains("siteforge-scroll:"));
        assert!(RELOAD_SNIPPET.contains("/__siteforge/frame"));
        assert!(RELOAD_SNIPPET.contains("/__siteforge/focus"));
        assert!(RELOAD_SNIPPET.contains("/__siteforge/pick"));
        assert!(RELOAD_SNIPPET.contains("scrollIntoView"));
        assert!(RELOAD_SNIPPET.contains("data-siteforge"));
    }

    #[test]
    fn focus_and_pick_round_trip_through_the_preview_server() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dd_serve_focus_{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), b"<h1>hi</h1>").unwrap();
        let server = StaticServer::start(dir.clone()).expect("bind");
        server.set_focus("section.1");
        let focus = http_get(server.port, "/__siteforge/focus");
        let body = focus.split("\r\n\r\n").nth(1).unwrap_or("");
        assert_eq!(body, "section.1");
        server.set_focus("nope");
        let kept = http_get(server.port, "/__siteforge/focus");
        assert_eq!(kept.split("\r\n\r\n").nth(1).unwrap_or(""), "section.1");
        let body = b"/index.html\nhero.0";
        let mut stream = TcpStream::connect(("127.0.0.1", server.port)).expect("connect");
        let request = format!(
            "POST /__siteforge/pick HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        stream.write_all(body).unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        assert!(buf.starts_with("HTTP/1.1 204"), "{buf}");
        assert_eq!(
            server.take_pick(),
            Some(("index.html".to_string(), "hero.0".to_string()))
        );
        assert!(server.note_pick("blog/index.html", "component.1.0.2"));
        assert!(!server.note_pick("../secret", "hero.0"));
        assert_eq!(
            server.take_pick(),
            Some(("blog/index.html".to_string(), "component.1.0.2".to_string()))
        );
        assert!(server.take_pick().is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn frame_endpoint_reports_the_preview_width() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dd_serve_frame_{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), b"<h1>hi</h1>").unwrap();
        let server = StaticServer::start(dir.clone()).expect("bind");
        let first = http_get(server.port, "/__siteforge/frame");
        let body = first.split("\r\n\r\n").nth(1).unwrap_or("");
        assert_eq!(body, "1280");
        server.set_frame(390);
        let next = http_get(server.port, "/__siteforge/frame");
        let body = next.split("\r\n\r\n").nth(1).unwrap_or("");
        assert_eq!(body, "390");
        let html = http_get(server.port, "/");
        assert!(html.contains("siteforge-scroll:"), "{html}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn head_returns_headers_and_an_empty_body() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("dd_serve_head_{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), b"<h1>hi</h1>").unwrap();
        let server = StaticServer::start(dir.clone()).expect("bind");
        let mut stream = TcpStream::connect(("127.0.0.1", server.port)).expect("connect");
        stream
            .write_all(b"HEAD / HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        assert!(buf.starts_with("HTTP/1.1 200"), "{buf}");
        assert!(buf.contains("Content-Length:"), "{buf}");
        let body = buf.split("\r\n\r\n").nth(1).unwrap_or("missing");
        assert!(body.is_empty(), "{buf}");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn http_get(port: u16, path: &str) -> String {
        http_get_host(port, path, Some("127.0.0.1"))
    }

    fn http_get_host(port: u16, path: &str, host: Option<&str>) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let host_line = host
            .map(|value| format!("Host: {value}\r\n"))
            .unwrap_or_default();
        stream
            .write_all(
                format!("GET {path} HTTP/1.1\r\n{host_line}Connection: close\r\n\r\n").as_bytes(),
            )
            .unwrap();
        let mut buf = String::new();
        stream.read_to_string(&mut buf).unwrap();
        buf
    }
}
