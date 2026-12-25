// Chrome extensions (Search's Extensions.swift and Crx.swift). Search runs
// them on Apple's WKWebExtension; the engines here have no extension runtime
// that wry reaches on every OS, so this is one: `shared/ext.js` is the page
// half (chrome.*), this is the browser's half — the Chrome Web Store install
// with Crx.swift's checks, the extension's files served from `search-ext://`,
// storage, and the routes messages, ports and events take between pages, the
// background page and the popup.

use crate::lang::fill;
use crate::address;
use crate::browser::Browser;
use crate::store;
use crate::web;
use gpui_kit::*;
use gpui_webview::WebView;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const EXT_JS: &str = include_str!("../shared/ext.js");
/// The Chrome the store is told it is talking to (Crx.chromeVersion).
const CHROME: &str = "156.0.0.0";

/// Chrome's user agent on this system, for extensions' own pages.
pub fn chrome_user_agent() -> String {
    let os = match std::env::consts::OS {
        "macos" => "Macintosh; Intel Mac OS X 10_15_7",
        "windows" => "Windows NT 10.0; Win64; x64",
        _ => "X11; Linux x86_64",
    };
    format!("Mozilla/5.0 ({os}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{CHROME} Safari/537.36")
}
pub const SCHEME: &str = "search-ext";

/// One installed extension, as extensions.json keeps it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Installed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub from_store: bool,
    pub pinned: bool,
    /// For one loaded from a folder: that folder, for Reload.
    pub source: String,
}

/// A running extension.
pub struct Ext {
    pub info: Installed,
    pub manifest: Value,
    pub messages: Value,
    pub lang: String,
    pub badge: String,
    pub title: String,
    pub popup: String,
    pub icon: Option<Arc<Image>>,
    pub background: Option<Entity<WebView>>,
    /// Just installed: its background hears runtime.onInstalled once it has loaded.
    pub fresh: bool,
    /// The content scripts, read once: (entry, its js, its css).
    scripts: Vec<(Value, String, String)>,
}

/// What a page's or an extension page's message came from, and so where an answer goes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ctx {
    Tab(u64),
    Bg(String),
    Popup(String),
}

pub struct Popup {
    pub ext: String,
    pub view: Entity<WebView>,
    pub size: (f32, f32),
}

/// What `search-ext://` serves, read by the scheme's handler on any thread.
#[derive(Clone, Default)]
struct Served {
    dir: PathBuf,
    /// web_accessible_resources: what a web page may load.
    open: Vec<String>,
    background: Option<String>,
}

pub struct Exts {
    pub list: Vec<Ext>,
    pub token: String,
    pub popup: Option<Popup>,
    pub busy: Vec<String>,
    /// Made when an extension's first page is: on Linux it brings a WebKit network process with it.
    context: Option<wry::WebContext>,
    served: Arc<Mutex<HashMap<String, Served>>>,
    /// WebKitGTK keeps one handler per scheme per context: registered once there.
    pages_have_scheme: bool,
    ext_pages_have_scheme: bool,
    storage: HashMap<String, Value>,
    ports: HashMap<String, (Ctx, Ctx)>,
    /// Ports whose other end is a native messaging host: the app's stdin, and the process.
    natives: HashMap<String, (std::process::ChildStdin, std::process::Child)>,
}

pub fn dir() -> PathBuf {
    store::home().join("extensions")
}

impl Exts {
    pub fn new() -> Exts {
        let installed: Vec<Installed> = store::load("extensions.json");
        let served = Arc::new(Mutex::new(HashMap::new()));
        let mut exts = Exts {
            list: vec![],
            token: token(),
            popup: None,
            busy: vec![],
            context: None,
            served,
            pages_have_scheme: false,
            ext_pages_have_scheme: false,
            storage: HashMap::new(),
            ports: HashMap::new(),
            natives: HashMap::new(),
        };
        for info in installed {
            if let Some(e) = read(info) {
                exts.serve(&e);
                exts.list.push(e);
            }
        }
        exts
    }

    pub fn get(&self, id: &str) -> Option<&Ext> {
        self.list.iter().find(|e| e.info.id == id)
    }

    fn get_mut(&mut self, id: &str) -> Option<&mut Ext> {
        self.list.iter_mut().find(|e| e.info.id == id)
    }

    pub fn save(&self) {
        store::save("extensions.json", &self.list.iter().map(|e| e.info.clone()).collect::<Vec<_>>());
    }

    fn serve(&self, e: &Ext) {
        let open = e.manifest["web_accessible_resources"]
            .as_array()
            .map(|list| {
                list.iter()
                    .flat_map(|r| match r {
                        Value::String(s) => vec![s.clone()],
                        _ => r["resources"].as_array().map(|x| x.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default(),
                    })
                    .map(|s| s.trim_start_matches('/').to_string())
                    .collect()
            })
            .unwrap_or_default();
        let served = Served { dir: dir().join(&e.info.id), open, background: background_page(&e.manifest) };
        self.served.lock().unwrap().insert(e.info.id.clone(), served);
    }

    /// The extension's storage areas (local, sync), kept in a file of its own.
    fn area(&mut self, id: &str, area: &str) -> &mut Map<String, Value> {
        let key = format!("{id}/{area}");
        if !self.storage.contains_key(&key) {
            let kept: Value = if area == "session" || area == "managed" {
                Value::Object(Map::new())
            } else {
                store::load::<Value>(&format!("extensions/{id}.{area}.json"))
            };
            self.storage.insert(key.clone(), if kept.is_object() { kept } else { Value::Object(Map::new()) });
        }
        self.storage.get_mut(&key).unwrap().as_object_mut().unwrap()
    }

    fn keep(&mut self, id: &str, area: &str) {
        if area == "local" || area == "sync" {
            let value = Value::Object(self.area(id, area).clone());
            store::save(&format!("extensions/{id}.{area}.json"), &value);
        }
    }
}

fn token() -> String {
    let mut h = Sha256::new();
    h.update(format!("{:?}{}{:?}", std::time::SystemTime::now(), std::process::id(), &h as *const _).as_bytes());
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        let mut b = [0u8; 32];
        if std::io::Read::read_exact(&mut f, &mut b).is_ok() {
            h.update(b);
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// An extension's id from 16 bytes, Chrome's way: each nibble a letter, a to p.
pub fn letters(bytes: &[u8]) -> String {
    bytes.iter().flat_map(|b| [b >> 4, b & 15]).map(|n| (b'a' + n) as char).collect()
}

/// An extension's own page on the Chrome Web Store: its id.
pub fn store_page(url: &str) -> Option<String> {
    let host = crate::address::host(url);
    let on_store = host == "chromewebstore.google.com" && url.contains("/detail/")
        || host == "chrome.google.com" && url.contains("/webstore/detail/");
    on_store.then(|| store_id(url.split(['?', '#']).next().unwrap_or(""))).flatten()
}

/// The id in a Chrome Web Store link, or an id typed bare.
pub fn store_id(typed: &str) -> Option<String> {
    typed
        .split(|c: char| !c.is_ascii_alphanumeric())
        .find(|w| w.len() == 32 && w.bytes().all(|b| (b'a'..=b'p').contains(&b)))
        .map(String::from)
}

// ---- reading an extension ----

fn read(info: Installed) -> Option<Ext> {
    let root = dir().join(&info.id);
    let manifest: Value = serde_json::from_slice(strip_bom(&std::fs::read(root.join("manifest.json")).ok()?)).ok()?;
    let lang = crate::browser::language("");
    let messages = locale(&root, &manifest, &lang);
    let mut e = Ext {
        info,
        title: String::new(),
        badge: String::new(),
        popup: String::new(),
        icon: None,
        background: None,
        fresh: false,
        scripts: vec![],
        manifest,
        messages,
        lang,
    };
    let name = text(&e, e.manifest["name"].as_str().unwrap_or(""));
    e.info.name = if name.is_empty() { e.info.id.clone() } else { name };
    e.info.version = e.manifest["version"].as_str().unwrap_or("").to_string();
    let action = if e.manifest["action"].is_object() { &e.manifest["action"] } else { &e.manifest["browser_action"] };
    e.popup = action["default_popup"].as_str().unwrap_or("").trim_start_matches('/').to_string();
    e.title = text(&e, action["default_title"].as_str().unwrap_or(&e.info.name));
    let icon = icon_path(&action["default_icon"]).or_else(|| icon_path(&e.manifest["icons"]));
    e.icon = icon.and_then(|p| image(&root.join(p.trim_start_matches('/'))));
    let base = base(&e.info.id);
    for entry in e.manifest["content_scripts"].as_array().cloned().unwrap_or_default() {
        let files = |k: &str| entry[k].as_array().cloned().unwrap_or_default();
        let js: Vec<String> = files("js").iter().filter_map(|f| f.as_str()).filter_map(|f| file_text(&root, f)).collect();
        let css: Vec<String> = files("css").iter().filter_map(|f| f.as_str()).filter_map(|f| file_text(&root, f)).collect();
        let css = css.join("\n").replace("chrome-extension://__MSG_@@extension_id__/", &base);
        e.scripts.push((entry, js.join("\n;\n"), css));
    }
    Some(e)
}

fn strip_bom(b: &[u8]) -> &[u8] {
    b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(b)
}

fn file_text(root: &Path, f: &str) -> Option<String> {
    let path = inside(root, f)?;
    std::fs::read(path).ok().map(|b| String::from_utf8_lossy(strip_bom(&b)).into_owned())
}

/// `rel` under `root`, refused if it would climb out.
fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel.trim_start_matches('/'));
    if rel.components().any(|c| !matches!(c, Component::Normal(_) | Component::CurDir)) {
        return None;
    }
    Some(root.join(rel))
}

fn icon_path(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Object(m) => {
            let mut sizes: Vec<(u32, &Value)> = m.iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect();
            sizes.sort_by_key(|(k, _)| (*k as i64 - 32).abs());
            sizes.first().and_then(|(_, v)| v.as_str().map(String::from))
        }
        _ => None,
    }
}

fn image(path: &Path) -> Option<Arc<Image>> {
    let bytes = std::fs::read(path).ok()?;
    let format = match path.extension()?.to_str()?.to_lowercase().as_str() {
        "png" => ImageFormat::Png,
        "jpg" | "jpeg" => ImageFormat::Jpeg,
        "gif" => ImageFormat::Gif,
        "webp" => ImageFormat::Webp,
        "svg" => ImageFormat::Svg,
        _ => return None,
    };
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// _locales/<lang>/messages.json, else the default locale's; keys as chrome.i18n looks them up.
fn locale(root: &Path, manifest: &Value, lang: &str) -> Value {
    let default = manifest["default_locale"].as_str().unwrap_or("en");
    let short = lang.split(['-', '_']).next().unwrap_or(lang);
    for l in [lang.replace('-', "_"), short.to_string(), default.to_string()] {
        if let Ok(b) = std::fs::read(root.join("_locales").join(&l).join("messages.json")) {
            if let Ok(Value::Object(m)) = serde_json::from_slice::<Value>(strip_bom(&b)) {
                return Value::Object(m.into_iter().map(|(k, v)| (k.to_lowercase(), v)).collect());
            }
        }
    }
    Value::Object(Map::new())
}

/// "__MSG_name__" as the extension's messages say it.
fn text(e: &Ext, s: &str) -> String {
    match s.strip_prefix("__MSG_").and_then(|r| r.strip_suffix("__")) {
        Some(name) => e.messages[name.to_lowercase()]["message"].as_str().unwrap_or(s).to_string(),
        None => s.to_string(),
    }
}

/// Where the extension's files are, as a page asks for them on this OS.
pub fn base(id: &str) -> String {
    if cfg!(windows) {
        format!("http://{SCHEME}.{id}/")
    } else {
        format!("{SCHEME}://{id}/")
    }
}

/// The page a background runs in: MV2's own page, or one made for its scripts or service worker.
fn background_page(m: &Value) -> Option<String> {
    let bg = &m["background"];
    if bg["page"].is_string() {
        return None;
    }
    let tag = |src: &str, module: bool| format!("<script src=\"/{}\"{}></script>", src.trim_start_matches('/'), if module { " type=\"module\"" } else { "" });
    if let Some(sw) = bg["service_worker"].as_str() {
        return Some(format!("<!doctype html><meta charset=utf-8>{}", tag(sw, bg["type"] == "module")));
    }
    let scripts: Vec<String> = bg["scripts"].as_array()?.iter().filter_map(|s| s.as_str()).map(|s| tag(s, false)).collect();
    Some(format!("<!doctype html><meta charset=utf-8>{}", scripts.join("")))
}

fn background_url(e: &Ext) -> Option<String> {
    let bg = &e.manifest["background"];
    if let Some(page) = bg["page"].as_str() {
        return Some(format!("{}{}", base(&e.info.id), page.trim_start_matches('/')));
    }
    background_page(&e.manifest).map(|_| format!("{}_search_background.html", base(&e.info.id)))
}

// ---- the scheme ----

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "wasm" => "application/wasm",
        _ => "text/plain; charset=utf-8",
    }
}

/// `search-ext://id/path` (on Windows `http://search-ext.id/path`): the extension's file.
/// To a web page's web view (`pages`), only what the extension lets pages load
/// (web_accessible_resources). The engine tells the handler nothing reliable about who
/// asks (WebKit sends no Referer to a custom scheme), so it goes by which web view it is:
/// an extension's own pages live in web views of their own, where everything is served.
fn answer(served: &Mutex<HashMap<String, Served>>, req: wry::http::Request<Vec<u8>>, pages: bool) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    let refuse = |code: u16| wry::http::Response::builder().status(code).body(std::borrow::Cow::Borrowed(&b""[..])).unwrap();
    let uri = req.uri();
    let host = uri.host().unwrap_or("").trim_start_matches(&format!("{SCHEME}.")).to_string();
    let path = percent_decode(uri.path().trim_start_matches('/'));
    let Some(s) = served.lock().unwrap().get(&host).cloned() else { return refuse(404) };
    if pages && !s.open.iter().any(|g| glob(g, &path)) {
        return refuse(403);
    }
    let body = if path == "_search_background.html" {
        s.background.clone().map(|h| h.into_bytes())
    } else {
        inside(&s.dir, &path).and_then(|p| std::fs::read(p).ok())
    };
    match body {
        Some(b) => wry::http::Response::builder()
            .header("Content-Type", mime(&path))
            .header("Access-Control-Allow-Origin", "*")
            .body(std::borrow::Cow::Owned(b))
            .unwrap(),
        None => refuse(404),
    }
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// web_accessible_resources' globs: * is anything.
fn glob(pattern: &str, path: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == path;
    }
    let mut rest = path;
    for (i, part) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(part) else { return false };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(part);
        } else {
            let Some(at) = rest.find(part) else { return false };
            rest = &rest[at + part.len()..];
        }
    }
    true
}

/// The scheme for web pages' web views, once per context where the engine wants that.
pub fn page_scheme<'a>(exts: &mut Exts, builder: wry::WebViewBuilder<'a>, private: bool) -> wry::WebViewBuilder<'a> {
    // A private tab runs no extension, and WebKitGTK keeps one handler per scheme per context.
    if private || (cfg!(target_os = "linux") && exts.pages_have_scheme) {
        return builder;
    }
    exts.pages_have_scheme = true;
    let served = exts.served.clone();
    builder.with_custom_protocol(SCHEME.into(), move |_, req| answer(&served, req, true))
}

// ---- in every page ----

/// A content script for the engine to inject itself, only where its patterns match.
pub struct Injected {
    pub source: String,
    /// "world": "MAIN": in the page's own world, without chrome.*, as Chrome runs it.
    pub main: bool,
    pub all_frames: bool,
    pub start: bool,
    pub allow: Vec<String>,
    pub block: Vec<String>,
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default()
}

/// Every enabled extension's content scripts, as the engine's user scripts (WebKitGTK's allow lists).
pub fn injected(b: &Browser, private: bool) -> Vec<Injected> {
    if private {
        return vec![];
    }
    let mut out = vec![];
    for e in b.exts.list.iter().filter(|e| e.info.enabled) {
        for (entry, js, css) in &e.scripts {
            let run_at = entry["run_at"].as_str().unwrap_or("document_idle");
            let info = json!({ "token": b.exts.token, "ext": e.info.id, "run_at": run_at, "css": css });
            let run = if js.trim().is_empty() { "null".to_string() } else { format!("function (chrome, browser) {{\n{js}\n}}") };
            let allow = strings(&entry["matches"]);
            let main = entry["world"] == "MAIN";
            out.push(Injected {
                source: if main { js.clone() } else { format!("window.__searchExt && window.__searchExt.runScript({info}, {run});") },
                main,
                all_frames: entry["all_frames"].as_bool().unwrap_or(false),
                start: run_at == "document_start",
                allow: if allow.iter().any(|m| m == "<all_urls>") { vec![] } else { allow },
                block: strings(&entry["exclude_matches"]),
            });
        }
    }
    out
}

/// What a page gets for the extensions' content scripts: their setup and the shim, and
/// (where the engine can't inject them by pattern itself, `inline`) their code as
/// functions, injected with the page's setup so no page's CSP stops them.
/// ponytail: inline, every page parses every content script; per-pattern injection
/// is only Linux's (WebKitGTK user scripts) until wry offers it elsewhere.
pub fn page_script(b: &Browser, private: bool, inline: bool) -> String {
    let live: Vec<&Ext> = b.exts.list.iter().filter(|e| e.info.enabled && !e.scripts.is_empty()).collect();
    if private || live.is_empty() {
        return String::new();
    }
    let setup = json!({
        "token": b.exts.token,
        "os": std::env::consts::OS,
        "exts": live.iter().map(|e| setup_of(e)).collect::<Vec<_>>(),
    });
    let mut out = format!("window.__searchExtSetup = {setup};\nwindow.__searchExtScripts = [");
    for e in live.iter().filter(|_| inline) {
        for (entry, js, css) in &e.scripts {
            let info = json!({
                "ext": e.info.id,
                "matches": entry["matches"],
                "exclude": entry["exclude_matches"],
                "all_frames": entry["all_frames"].as_bool().unwrap_or(false),
                "run_at": entry["run_at"].as_str().unwrap_or("document_idle"),
                "css": css,
            });
            let info = info.to_string();
            let run = if js.trim().is_empty() { "null".to_string() } else { format!("function (chrome, browser) {{\n{js}\n}}") };
            out.push_str(&format!("Object.assign({info}, {{ run: {run} }}),\n"));
        }
    }
    out.push_str("];\n");
    out.push_str(EXT_JS);
    out
}

fn setup_of(e: &Ext) -> Value {
    json!({ "id": e.info.id, "base": base(&e.info.id), "manifest": e.manifest, "messages": e.messages, "lang": e.lang })
}

// ---- an extension's own pages ----

/// The hosts an extension was granted (MV3 `host_permissions`, MV2 URL patterns among `permissions`),
/// as WebKit's CORS allowlist patterns: Chrome lets an extension's own pages reach them without CORS.
pub fn cors_allowlist(m: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["host_permissions", "permissions", "optional_host_permissions"] {
        for p in m[key].as_array().into_iter().flatten().filter_map(|p| p.as_str()) {
            let (scheme, rest) = match p {
                "<all_urls>" => ("*", "*/*"),
                _ => match p.split_once("://") {
                    Some((s, r)) if ["*", "http", "https"].contains(&s) && r.contains('/') => (s, r),
                    _ => continue,
                },
            };
            let schemes: &[&str] = if scheme == "*" { &["http", "https"] } else { &[scheme] };
            for s in schemes {
                let pat = format!("{s}://{rest}");
                if !out.contains(&pat) {
                    out.push(pat);
                }
            }
        }
    }
    out
}

fn ext_page(b: &mut Browser, id: &str, ctx: Ctx, url: &str, window: &mut Window, cx: &mut Context<Browser>) -> Option<Entity<WebView>> {
    let e = b.exts.get(id)?;
    let e_manifest = e.manifest.clone();
    let kind = match ctx {
        Ctx::Bg(_) => "background",
        _ => "popup",
    };
    let setup = json!({ "token": b.exts.token, "os": std::env::consts::OS, "kind": kind, "id": id, "exts": [setup_of(e)] });
    let script = format!("window.__searchExtSetup = {setup};\n{EXT_JS}");
    let (l1, l2, l3) = (b.link.clone(), b.link.clone(), b.link.clone());
    let (c1, c2) = (ctx.clone(), ctx.clone());
    let served = b.exts.served.clone();
    let register = !(cfg!(target_os = "linux") && b.exts.ext_pages_have_scheme);
    b.exts.ext_pages_have_scheme = true;
    let context = b.exts.context.get_or_insert_with(|| wry::WebContext::new(Some(store::home().join("extension-data"))));
    let mut builder = wry::WebViewBuilder::new_with_web_context(context)
        .with_devtools(true)
        .with_initialization_script(script)
        .with_url(url)
        .with_ipc_handler(move |req| {
            let body = req.body().clone();
            let c = c1.clone();
            l1.send(move |b, w, cx| {
                if let Ok(env) = serde_json::from_str::<Value>(&body) {
                    if env["h"] == "searchExt" {
                        message(b, c, env["m"].as_str().unwrap_or(""), w, cx);
                    }
                }
            });
        })
        .with_on_page_load_handler(move |ev, _| {
            if matches!(ev, wry::PageLoadEvent::Finished) {
                let c = c2.clone();
                l2.send(move |b, _, _| loaded(b, &c));
            }
        })
        .with_new_window_req_handler(move |url, _| {
            l3.send(move |b, w, cx| {
                let n = b.new_tab(&url, false, None);
                b.select(n, w, cx);
            });
            wry::NewWindowResponse::Deny
        });
    if register {
        builder = builder.with_custom_protocol(SCHEME.into(), move |_, req| answer(&served, req, false));
    }
    match WebView::build(builder, window, cx) {
        Ok(wv) => {
            let _ = wv.set_theme(if b.dark() { wry::Theme::Dark } else { wry::Theme::Light });
            crate::native::console(wv.raw());
            crate::native::ext_page(wv.raw(), &cors_allowlist(&e_manifest));
            Some(cx.new(|_| wv))
        }
        Err(err) => {
            b.note(&fill("The extension's page couldn't open: {why}", &[("why", &err.to_string())]), cx);
            None
        }
    }
}

/// A background page has loaded: tell it whether it was just installed.
fn loaded(b: &mut Browser, ctx: &Ctx) {
    let Ctx::Bg(id) = ctx else { return };
    let fresh = b.exts.get_mut(id).map_or(false, |e| std::mem::take(&mut e.fresh));
    if fresh {
        event(b, id, "runtime.onInstalled", json!([{ "reason": "install" }]));
    } else {
        event(b, id, "runtime.onStartup", json!([]));
    }
}

/// Every enabled extension's background, once the window is up.
pub fn start(b: &mut Browser, window: &mut Window, cx: &mut Context<Browser>) {
    let ids: Vec<String> = b.exts.list.iter().filter(|e| e.info.enabled).map(|e| e.info.id.clone()).collect();
    for id in ids {
        run_background(b, &id, window, cx);
    }
}

fn run_background(b: &mut Browser, id: &str, window: &mut Window, cx: &mut Context<Browser>) {
    let Some(url) = b.exts.get(id).and_then(background_url) else { return };
    let view = ext_page(b, id, Ctx::Bg(id.into()), &url, window, cx);
    if let Some(v) = &view {
        v.update(cx, |w, _| w.hide());
    }
    if let Some(e) = b.exts.get_mut(id) {
        e.background = view;
    }
}

/// The extension's button: its popup, or action.onClicked in its background.
pub fn click(b: &mut Browser, id: &str, window: &mut Window, cx: &mut Context<Browser>) {
    if b.exts.popup.as_ref().map_or(false, |p| p.ext == id) {
        close_popup(b, cx);
        return;
    }
    close_popup(b, cx);
    let Some(e) = b.exts.get(id) else { return };
    if e.popup.is_empty() {
        let tab = tab_info(b, b.active());
        event(b, id, "action.onClicked", json!([tab]));
        return;
    }
    let url = format!("{}{}", base(id), e.popup);
    open_card(b, id, &url, (360., 480.), window, cx);
}

fn open_card(b: &mut Browser, id: &str, url: &str, size: (f32, f32), window: &mut Window, cx: &mut Context<Browser>) {
    if let Some(view) = ext_page(b, id, Ctx::Popup(id.into()), url, window, cx) {
        b.exts.popup = Some(Popup { ext: id.into(), view, size });
        b.overlay();
        cx.notify();
    }
}

pub fn close_popup(b: &mut Browser, cx: &mut Context<Browser>) {
    if b.exts.popup.take().is_some() {
        b.refocus = true;
        b.overlay();
        cx.notify();
    }
}

// ---- messages from the shim ----

fn deliver(b: &Browser, cx: &App, ctx: &Ctx, mut packet: Value) {
    packet["token"] = json!(b.exts.token);
    let js = format!("window.__searchExt && window.__searchExt.deliver({packet})");
    run_in(b, cx, ctx, &js);
}

fn run_in(b: &Browser, cx: &App, ctx: &Ctx, js: &str) {
    match ctx {
        Ctx::Tab(id) if crate::native::NATIVE_CONTENT_SCRIPTS => crate::native::run_in_world(b, *id, js),
        Ctx::Tab(id) => web::run_js(b, *id, js),
        Ctx::Bg(e) => {
            if let Some(v) = b.exts.get(e).and_then(|e| e.background.as_ref()) {
                let _ = v.read(cx).raw().evaluate_script(js);
            }
        }
        Ctx::Popup(e) => {
            if let Some(p) = b.exts.popup.as_ref().filter(|p| &p.ext == e) {
                let _ = p.view.read(cx).raw().evaluate_script(js);
            }
        }
    }
}

/// An event for an extension's background (and its popup), as Chrome fires it.
pub fn event(b: &Browser, id: &str, name: &str, args: Value) {
    b.link.send({
        let (id, name) = (id.to_string(), name.to_string());
        move |b, _, cx| {
            let packet = json!({ "kind": "event", "ext": id, "name": name, "args": args });
            deliver(b, cx, &Ctx::Bg(id.clone()), packet.clone());
            deliver(b, cx, &Ctx::Popup(id), packet);
        }
    });
}

/// Every running background hears it (tabs.onUpdated and the like).
pub fn broadcast(b: &Browser, name: &str, args: Value) {
    for e in b.exts.list.iter().filter(|e| e.background.is_some()) {
        event(b, &e.info.id, name, args.clone());
    }
}

fn reply(b: &Browser, cx: &App, to: &Ctx, n: &Value, value: Value, error: Option<String>) {
    let mut packet = json!({ "kind": "answer", "n": n, "value": value });
    if value.is_null() {
        packet["none"] = json!(true);
    }
    if let Some(e) = error {
        packet["error"] = json!(e);
    }
    deliver(b, cx, to, packet);
}

pub fn tab_info(b: &Browser, id: u64) -> Value {
    let shown = b.shown();
    let Some(t) = b.tab(id) else { return Value::Null };
    let index = b.cur().order().iter().position(|x| *x == id).unwrap_or(0);
    json!({
        "id": id, "index": index, "windowId": 1, "active": shown.contains(&id), "highlighted": shown.contains(&id),
        "pinned": t.pinned, "incognito": t.private, "url": t.url, "pendingUrl": t.url, "title": t.title,
        "status": "complete", "favIconUrl": "", "discarded": t.view.is_none(), "autoDiscardable": true,
        "groupId": if t.group == 0 { -1 } else { t.group as i64 }, "audible": false, "mutedInfo": { "muted": false },
        "width": 1280, "height": 800, "selected": shown.contains(&id),
    })
}

/// A tab's address against Chrome's match patterns (tabs.query's url).
fn matches_pattern(p: &str, url: &str) -> bool {
    if p == "<all_urls>" {
        return url.starts_with("http") || url.starts_with("file:");
    }
    let Some((scheme, rest)) = p.split_once("://") else { return false };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let Some((us, urest)) = url.split_once("://") else { return false };
    let uhost = address::host(url);
    let upath = &urest[urest.find('/').unwrap_or(urest.len())..];
    let scheme_ok = if scheme == "*" { us == "http" || us == "https" } else { scheme == us };
    let host_ok = host == "*" || host == uhost || host.strip_prefix("*.").map_or(false, |h| uhost == h || uhost.ends_with(&format!(".{h}")));
    scheme_ok && host_ok && glob(if path.is_empty() { "/*" } else { path }, if upath.is_empty() { "/" } else { upath })
}

/// One packet from ext.js, from a tab (content scripts) or an extension's own page.
pub fn message(b: &mut Browser, from: Ctx, body: &str, window: &mut Window, cx: &mut Context<Browser>) {
    let Ok(p) = serde_json::from_str::<Value>(body) else { return };
    if p["token"].as_str() != Some(b.exts.token.as_str()) {
        return;
    }
    let id = p["ext"].as_str().unwrap_or("").to_string();
    // An extension's page speaks only for itself; a tab only for what is running in it.
    match &from {
        Ctx::Bg(e) | Ctx::Popup(e) if *e != id => return,
        Ctx::Tab(t) if b.tab(*t).map_or(true, |t| t.private) => return,
        _ => {}
    }
    if !b.exts.get(&id).map_or(false, |e| e.info.enabled) {
        return;
    }
    let own = !matches!(from, Ctx::Tab(_));
    let n = p["n"].clone();
    let op = p["op"].as_str().unwrap_or("");
    let ok = |b: &Browser, cx: &App, v: Value| reply(b, cx, &from, &n, v, None);
    match op {
        "storage.get" => {
            let area = p["area"].as_str().unwrap_or("local").to_string();
            let all = b.exts.area(&id, &area).clone();
            let keys = &p["keys"];
            let out: Map<String, Value> = match keys {
                Value::Null => all,
                Value::String(k) => all.get(k).map(|v| (k.clone(), v.clone())).into_iter().collect(),
                Value::Array(ks) => ks.iter().filter_map(|k| k.as_str()).filter_map(|k| all.get(k).map(|v| (k.to_string(), v.clone()))).collect(),
                Value::Object(defaults) => defaults.iter().map(|(k, d)| (k.clone(), all.get(k).cloned().unwrap_or(d.clone()))).collect(),
                _ => Map::new(),
            };
            ok(b, cx, Value::Object(out));
        }
        "storage.set" | "storage.remove" | "storage.clear" => {
            let area = p["area"].as_str().unwrap_or("local").to_string();
            if area == "managed" {
                return reply(b, cx, &from, &n, Value::Null, Some("This storage area is read-only".into()));
            }
            let store = b.exts.area(&id, &area);
            let mut changes = Map::new();
            let mut change = |k: &str, old: Option<Value>, new: Option<Value>| {
                if old == new {
                    return;
                }
                let mut c = Map::new();
                if let Some(o) = old {
                    c.insert("oldValue".into(), o);
                }
                if let Some(v) = new {
                    c.insert("newValue".into(), v);
                }
                changes.insert(k.to_string(), Value::Object(c));
            };
            match op {
                "storage.set" => {
                    for (k, v) in p["items"].as_object().cloned().unwrap_or_default() {
                        let old = store.insert(k.clone(), v.clone());
                        change(&k, old, Some(v));
                    }
                }
                "storage.remove" => {
                    for k in p["keys"].as_array().cloned().unwrap_or_default().iter().filter_map(|k| k.as_str()) {
                        let old = store.remove(k);
                        change(k, old, None);
                    }
                }
                _ => {
                    for (k, old) in std::mem::take(store) {
                        change(&k, Some(old), None);
                    }
                }
            }
            b.exts.keep(&id, &area);
            ok(b, cx, Value::Null);
            if !changes.is_empty() {
                let packet = json!({ "kind": "changed", "ext": id, "area": area, "changes": changes });
                for ctx in contexts(b, &id) {
                    deliver(b, cx, &ctx, packet.clone());
                }
            }
        }
        "storage.bytes" => {
            let area = p["area"].as_str().unwrap_or("local").to_string();
            let size = Value::Object(b.exts.area(&id, &area).clone()).to_string().len();
            ok(b, cx, json!(size));
        }
        "storage.keys" => {
            let area = p["area"].as_str().unwrap_or("local").to_string();
            let keys: Vec<String> = b.exts.area(&id, &area).keys().cloned().collect();
            ok(b, cx, json!(keys));
        }
        // runtime.sendMessage: from a tab or the popup to the background; from the background to the popup.
        "send" => {
            let to = match &from {
                Ctx::Bg(_) => Ctx::Popup(id.clone()),
                _ if b.exts.get(&id).map_or(false, |e| e.background.is_some()) => Ctx::Bg(id.clone()),
                _ => Ctx::Popup(id.clone()),
            };
            let live = match &to {
                Ctx::Bg(_) => true,
                Ctx::Popup(e) => b.exts.popup.as_ref().map_or(false, |p| &p.ext == e) && to != from,
                Ctx::Tab(_) => true,
            };
            if !live {
                return reply(b, cx, &from, &n, Value::Null, Some("Could not establish connection. Receiving end does not exist.".into()));
            }
            let packet = json!({ "kind": "message", "ext": id, "msg": p["msg"], "sender": sender(b, &id, &from, &p), "reply": { "to": from, "n": n } });
            deliver(b, cx, &to, packet);
        }
        "tabs.send" if own => {
            let Some(tab) = p["tab"].as_u64().filter(|t| b.tab(*t).map_or(false, |t| t.view.is_some())) else {
                return reply(b, cx, &from, &n, Value::Null, Some("Could not establish connection. Receiving end does not exist.".into()));
            };
            let packet = json!({ "kind": "message", "ext": id, "msg": p["msg"], "sender": sender(b, &id, &from, &p), "reply": { "to": from, "n": n } });
            deliver(b, cx, &Ctx::Tab(tab), packet);
        }
        "reply" => {
            let Ok(to) = serde_json::from_value::<Ctx>(p["reply"]["to"].clone()) else { return };
            let error = p["error"].as_str().map(String::from);
            let value = if p["none"] == true { Value::Null } else { p["value"].clone() };
            reply(b, cx, &to, &p["reply"]["n"], value, error);
        }
        "connect" => {
            let port = p["port"].as_str().unwrap_or("").to_string();
            let to = match (&from, p["tab"].as_u64()) {
                (Ctx::Bg(_) | Ctx::Popup(_), Some(tab)) => Ctx::Tab(tab),
                (Ctx::Bg(_), None) => Ctx::Popup(id.clone()),
                _ => Ctx::Bg(id.clone()),
            };
            b.exts.ports.insert(port.clone(), (from.clone(), to.clone()));
            let packet = json!({ "kind": "connect", "ext": id, "port": port, "name": p["name"], "sender": sender(b, &id, &from, &p) });
            deliver(b, cx, &to, packet);
        }
        // Only an extension's own pages, as in Chrome; not content scripts.
        // ponytail: hosts live until their port closes or the browser quits, not tied to a page's life.
        "native.connect" | "native.send" if own => native_open(b, &id, &from, op, &p, cx),
        "port.post" | "port.close" if b.exts.natives.contains_key(p["port"].as_str().unwrap_or("")) => {
            let port = p["port"].as_str().unwrap_or("").to_string();
            if op == "port.close" {
                native_close(b, &port);
            } else if native_write(b, &port, &p["msg"]).is_err() {
                native_close(b, &port);
                deliver(b, cx, &from, json!({ "kind": "portClosed", "ext": id, "port": port, "error": "Error when communicating with the native messaging host." }));
            }
        }
        "port.post" | "port.close" => {
            let port = p["port"].as_str().unwrap_or("").to_string();
            let Some((a, z)) = b.exts.ports.get(&port).cloned() else { return };
            let to = if a == from { z } else { a };
            if op == "port.close" {
                b.exts.ports.remove(&port);
                deliver(b, cx, &to, json!({ "kind": "portClosed", "ext": id, "port": port }));
            } else {
                deliver(b, cx, &to, json!({ "kind": "port", "ext": id, "port": port, "msg": p["msg"] }));
            }
        }
        "tabs.query" if own => {
            let info = &p["info"];
            let shown = b.shown();
            let urls: Vec<String> = match &info["url"] {
                Value::String(s) => vec![s.clone()],
                Value::Array(a) => a.iter().filter_map(|s| s.as_str().map(String::from)).collect(),
                _ => vec![],
            };
            let ids: Vec<u64> = b.cur().order();
            let found: Vec<Value> = ids
                .into_iter()
                .filter(|t| info["active"].as_bool().map_or(true, |a| a == shown.contains(t)))
                .filter(|t| info["pinned"].as_bool().map_or(true, |pin| b.tab(*t).map_or(false, |x| x.pinned == pin)))
                .filter(|t| urls.is_empty() || b.tab(*t).map_or(false, |x| urls.iter().any(|u| matches_pattern(u, &x.url))))
                .filter(|t| info["id"].as_u64().map_or(true, |i| i == *t))
                .map(|t| tab_info(b, t))
                .collect();
            ok(b, cx, json!(found));
        }
        "tabs.get" if own => {
            let t = tab_info(b, p["tab"].as_u64().unwrap_or(0));
            if t.is_null() {
                reply(b, cx, &from, &n, Value::Null, Some("No tab with that id".into()))
            } else {
                ok(b, cx, t)
            }
        }
        "tabs.create" if own => {
            let url = absolute(&id, p["props"]["url"].as_str().unwrap_or(""));
            // The extension's own page needs its chrome.*: it opens in the extension's card, not a tab.
            if url.starts_with(&base(&id)) {
                close_popup(b, cx);
                open_card(b, &id, &url, (720., 560.), window, cx);
                return ok(b, cx, json!({ "id": -1, "url": url, "windowId": 1, "active": true }));
            }
            let t = b.new_tab(&url, false, None);
            if p["props"]["active"].as_bool().unwrap_or(true) {
                b.select(t, window, cx);
            }
            ok(b, cx, tab_info(b, t));
        }
        "tabs.update" if own => {
            let t = p["tab"].as_u64().unwrap_or_else(|| b.active());
            if let Some(url) = p["props"]["url"].as_str() {
                let url = absolute(&id, url);
                if url.starts_with(&base(&id)) {
                    close_popup(b, cx);
                    open_card(b, &id, &url, (720., 560.), window, cx);
                    return ok(b, cx, tab_info(b, t));
                }
                b.load(t, &url, window, cx);
            } else if p["props"]["active"] == true {
                b.select(t, window, cx);
            }
            if let Some(pin) = p["props"]["pinned"].as_bool() {
                if b.tab(t).map_or(false, |x| x.pinned != pin) {
                    b.toggle_pin(t, cx);
                }
            }
            ok(b, cx, tab_info(b, t));
        }
        "tabs.remove" if own => {
            for t in p["tabs"].as_array().cloned().unwrap_or_default().iter().filter_map(|t| t.as_u64()) {
                b.close(t, window, cx);
            }
            ok(b, cx, Value::Null);
        }
        "tabs.reload" if own => {
            let t = p["tab"].as_u64().unwrap_or_else(|| b.active());
            web::run_js(b, t, "location.reload()");
            ok(b, cx, Value::Null);
        }
        "action.set" if own => {
            let value = p["value"].as_str().unwrap_or("").to_string();
            if let Some(e) = b.exts.get_mut(&id) {
                match p["what"].as_str().unwrap_or("") {
                    "badge" => e.badge = value,
                    "title" => e.title = value,
                    "popup" => e.popup = value.trim_start_matches('/').to_string(),
                    "icon" => {
                        let root = dir().join(&id);
                        if let Some(img) = inside(&root, &value).and_then(|p| image(&p)) {
                            e.icon = Some(img);
                        }
                    }
                    _ => {}
                }
            }
            ok(b, cx, Value::Null);
            cx.notify();
        }
        "action.get" if own => {
            let e = b.exts.get(&id).unwrap();
            let v = match p["what"].as_str().unwrap_or("") {
                "badge" => json!(e.badge),
                "title" => json!(e.title),
                "popup" => json!(if e.popup.is_empty() { String::new() } else { format!("{}{}", base(&id), e.popup) }),
                _ => Value::Null,
            };
            ok(b, cx, v);
        }
        "action.open" if own => {
            ok(b, cx, Value::Null);
            if b.exts.popup.is_none() {
                click(b, &id, window, cx);
            }
        }
        "scripting.run" if own => {
            let Some(tab) = p["tab"].as_u64() else { return reply(b, cx, &from, &n, Value::Null, Some("No tab".into())) };
            let root = dir().join(&id);
            let body = match p["func"].as_str() {
                Some(f) => format!("return ({f}).apply(null, {});", p["args"]),
                None => {
                    let files: Vec<String> = p["files"].as_array().cloned().unwrap_or_default().iter().filter_map(|f| f.as_str()).filter_map(|f| file_text(&root, f)).collect();
                    format!("{}\n;return undefined;", files.join("\n;\n"))
                }
            };
            // Answered as a list of frames, Chrome's shape, by the reply route below.
            let packet = json!({ "kind": "run", "ext": id, "token": b.exts.token, "reply": { "to": from, "n": n } });
            let js = format!("window.__searchExt && window.__searchExt.deliver(Object.assign({packet}, {{ run: function (chrome, browser) {{\n{body}\n}} }}))");
            run_in(b, cx, &Ctx::Tab(tab), &js);
        }
        "scripting.css" if own => {
            let Some(tab) = p["tab"].as_u64() else { return ok(b, cx, Value::Null) };
            let root = dir().join(&id);
            let mut css = p["css"].as_str().unwrap_or("").to_string();
            for f in p["files"].as_array().cloned().unwrap_or_default().iter().filter_map(|f| f.as_str()) {
                css.push_str(&file_text(&root, f).unwrap_or_default());
            }
            deliver(b, cx, &Ctx::Tab(tab), json!({ "kind": "css", "ext": id, "css": css }));
            ok(b, cx, Value::Null);
        }
        "notify" if own => {
            let (t, m) = (p["title"].as_str().unwrap_or(""), p["text"].as_str().unwrap_or(""));
            let name = b.exts.get(&id).map(|e| e.info.name.clone()).unwrap_or_default();
            b.note(&format!("{name}: {t}{}{m}", if t.is_empty() || m.is_empty() { "" } else { " — " }), cx);
            ok(b, cx, p["id"].clone());
        }
        "runtime.options" => {
            let page = b.exts.get(&id).and_then(|e| e.manifest["options_ui"]["page"].as_str().or(e.manifest["options_page"].as_str()).map(String::from));
            ok(b, cx, Value::Null);
            if let Some(page) = page {
                close_popup(b, cx);
                let url = format!("{}{}", base(&id), page.trim_start_matches('/'));
                open_card(b, &id, &url, (720., 560.), window, cx);
            }
        }
        "runtime.reload" if own => {
            if let Some(e) = b.exts.get_mut(&id) {
                e.background = None;
            }
            run_background(b, &id, window, cx);
        }
        "popup.size" => {
            if let Some(pp) = b.exts.popup.as_mut().filter(|pp| pp.ext == id) {
                let w = p["w"].as_f64().unwrap_or(360.).clamp(25., 800.) as f32;
                let h = p["h"].as_f64().unwrap_or(480.).clamp(25., 600.) as f32;
                if (w, h) != pp.size {
                    pp.size = (w, h);
                    cx.notify();
                }
            }
        }
        "popup.close" => close_popup(b, cx),
        _ => {
            if std::env::var_os("SEARCH_CONSOLE").is_some() {
                eprintln!("[extension {id}] unsupported call: {op}");
            }
            reply(b, cx, &from, &n, Value::Null, Some(format!("{op} isn't supported in Search")))
        }
    }
}

/// Where a change to an extension's storage is heard: its background, its popup, every page.
fn contexts(b: &Browser, id: &str) -> Vec<Ctx> {
    let mut out = vec![Ctx::Bg(id.into()), Ctx::Popup(id.into())];
    out.extend(b.tabs_all().filter(|t| t.view.is_some() && !t.private).map(|t| Ctx::Tab(t.id)));
    out
}

/// chrome.runtime.MessageSender for a packet `p` from `from`: a tab's page, or which of the
/// extension's own pages (its address, kept only when it is the extension's).
fn sender(b: &Browser, id: &str, from: &Ctx, p: &Value) -> Value {
    match from {
        Ctx::Tab(t) => {
            let url = b.tab(*t).map(|x| x.url.clone()).unwrap_or_default();
            json!({ "id": id, "tab": tab_info(b, *t), "frameId": 0, "url": url, "origin": origin(&url) })
        }
        _ => {
            let own = base(id);
            let url = p["url"].as_str().filter(|u| u.starts_with(&own)).unwrap_or(&own).to_string();
            json!({ "id": id, "url": url, "origin": own.trim_end_matches('/') })
        }
    }
}

fn origin(url: &str) -> String {
    match url.split_once("://") {
        Some((s, rest)) => format!("{s}://{}", &rest[..rest.find('/').unwrap_or(rest.len())]),
        None => String::new(),
    }
}

/// An address an extension gives relative to itself, made whole.
fn absolute(id: &str, url: &str) -> String {
    if url.contains("://") || url.starts_with("about:") || url.starts_with("data:") || url.is_empty() {
        url.to_string()
    } else {
        format!("{}{}", base(id), url.trim_start_matches('/'))
    }
}

// ---- installing ----

/// The Chrome Web Store's package for `id`, fetched as every Chromium browser fetches it.
/// ponytail: curl, which every OS here ships (Windows since 10 1803), rather than an HTTP stack.
pub fn fetch(id: &str) -> Result<Vec<u8>, String> {
    let url = format!(
        "https://clients2.google.com/service/update2/crx?response=redirect&prodversion={CHROME}&acceptformat=crx2,crx3&x=id%3D{id}%26uc"
    );
    let out = std::process::Command::new("curl")
        .args(["-fsSL", "--max-time", "120", &url])
        .output()
        .map_err(|e| fill("Couldn't reach the Chrome Web Store: {why}", &[("why", &e.to_string())]))?;
    if !out.status.success() {
        return Err(fill("The Chrome Web Store answered: {why}", &[("why", String::from_utf8_lossy(&out.stderr).trim())]));
    }
    if out.stdout.is_empty() {
        return Err("The Chrome Web Store has nothing for that id. It may have been taken down".into());
    }
    Ok(out.stdout)
}

/// Protobuf's length-delimited fields, which is all a CRX3 header holds that matters.
fn fields(mut b: &[u8]) -> Vec<(u64, &[u8])> {
    fn varint(b: &mut &[u8]) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = b.split_first()?;
            *b = rest;
            v |= ((byte & 0x7f) as u64) << shift;
            if byte & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    let mut out = vec![];
    while !b.is_empty() {
        let Some(key) = varint(&mut b) else { break };
        match key & 7 {
            0 => {
                if varint(&mut b).is_none() {
                    break;
                }
            }
            2 => {
                let Some(len) = varint(&mut b) else { break };
                let len = len as usize;
                if len > b.len() {
                    break;
                }
                out.push((key >> 3, &b[..len]));
                b = &b[len..];
            }
            5 if b.len() >= 4 => b = &b[4..],
            1 if b.len() >= 8 => b = &b[8..],
            _ => break,
        }
    }
    out
}

/// Crx.swift's check, the one that matters: the header carries a key that hashes to
/// the id asked for, and that key's signature over the zip that came with it.
/// Then the zip, whose entries may not climb out of the folder.
pub fn unpack(id: &str, crx: &[u8], into: &Path) -> Result<(), String> {
    let bad = || "What came back isn't a Chrome extension".to_string();
    if crx.len() < 12 || &crx[..4] != b"Cr24" {
        return Err(bad());
    }
    let version = u32::from_le_bytes(crx[4..8].try_into().unwrap());
    if version != 3 {
        return Err("Only CRX3 packages are taken".into());
    }
    let len = u32::from_le_bytes(crx[8..12].try_into().unwrap()) as usize;
    let header = crx.get(12..12 + len).ok_or_else(bad)?;
    let zip = &crx[12 + len..];
    let head = fields(header);
    let signed = head.iter().find(|(f, _)| *f == 10000).map(|(_, v)| *v).ok_or("The extension's signature doesn't hold up")?;
    let crx_id = fields(signed).into_iter().find(|(f, _)| *f == 1).map(|(_, v)| v).ok_or("The extension's signature doesn't hold up")?;
    if letters(crx_id) != id {
        return Err("The extension's signature doesn't hold up".into());
    }
    let mut message = b"CRX3 SignedData\x00".to_vec();
    message.extend_from_slice(&(signed.len() as u32).to_le_bytes());
    message.extend_from_slice(signed);
    message.extend_from_slice(zip);
    let holds = head.iter().filter(|(f, _)| *f == 2).any(|(_, proof)| {
        let parts = fields(proof);
        let key = parts.iter().find(|(f, _)| *f == 1).map(|(_, v)| *v);
        let sig = parts.iter().find(|(f, _)| *f == 2).map(|(_, v)| *v);
        let (Some(key), Some(sig)) = (key, sig) else { return false };
        if letters(&Sha256::digest(key)[..16]) != id {
            return false;
        }
        use rsa::pkcs8::DecodePublicKey;
        use rsa::signature::Verifier;
        let Ok(pk) = rsa::PublicKey::from_public_key_der(key) else { return false };
        let Ok(sig) = rsa::pkcs1v15::Signature::try_from(sig) else { return false };
        rsa::pkcs1v15::VerifyingKey::<rsa::sha2::Sha256>::new(pk).verify(&message, &sig).is_ok()
    });
    if !holds {
        return Err("The extension's signature doesn't hold up".into());
    }
    unzip(zip, into)
}

fn unzip(zip: &[u8], into: &Path) -> Result<(), String> {
    let refuse = || "The extension couldn't be unpacked".to_string();
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip)).map_err(|_| refuse())?;
    let _ = std::fs::remove_dir_all(into);
    std::fs::create_dir_all(into).map_err(|_| refuse())?;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|_| refuse())?;
        let Some(rel) = f.enclosed_name() else { return Err(refuse()) };
        let path = into.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&path).map_err(|_| refuse())?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|_| refuse())?;
        }
        let mut out = std::fs::File::create(&path).map_err(|_| refuse())?;
        std::io::copy(&mut f, &mut out).map_err(|_| refuse())?;
    }
    Ok(())
}

/// The id Chrome gives a folder loaded unpacked: from its real path.
pub fn unpacked_id(folder: &Path) -> String {
    let real = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    letters(&Sha256::digest(real.to_string_lossy().as_bytes())[..16])
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_symlink() {
            continue;
        }
        let dest = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

/// A folder unpacked into place, checked to be an extension and not a theme.
fn check(folder: &Path) -> Result<Value, String> {
    let manifest: Value = std::fs::read(folder.join("manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(strip_bom(&b)).ok())
        .ok_or("There's no manifest.json in it")?;
    if manifest["theme"].is_object() {
        return Err("Chrome themes aren't supported: choose a background in Settings › Appearance".into());
    }
    if !matches!(manifest["manifest_version"].as_u64(), Some(2) | Some(3)) {
        return Err("Its manifest isn't one Chrome reads (manifest_version 2 or 3)".into());
    }
    Ok(manifest)
}

// ---- native messaging: a password manager's desktop app, reached as Chrome reaches it ----

/// Where Chrome looks for native host manifests, then this browser's own folder. A manager
/// that registered itself with Chrome or Chromium is found without a second setup.
fn native_dirs() -> Vec<PathBuf> {
    let home = store::user_home();
    let mut dirs = vec![store::home().join("NativeMessagingHosts")];
    if cfg!(target_os = "macos") {
        let sup = home.join("Library/Application Support");
        dirs.extend([sup.join("Google/Chrome/NativeMessagingHosts"), sup.join("Chromium/NativeMessagingHosts")]);
        dirs.extend([PathBuf::from("/Library/Google/Chrome/NativeMessagingHosts"), PathBuf::from("/Library/Application Support/Chromium/NativeMessagingHosts")]);
    } else {
        let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or(home.join(".config"));
        dirs.extend([config.join("google-chrome/NativeMessagingHosts"), config.join("chromium/NativeMessagingHosts")]);
        dirs.extend([PathBuf::from("/etc/opt/chrome/native-messaging-hosts"), PathBuf::from("/etc/chromium/native-messaging-hosts")]);
    }
    dirs
}

/// The host's program, if `name` is a host this extension may reach: Chrome's rules for
/// the name, the manifest's own name and type, an absolute path, and the extension's
/// origin among `allowed_origins`.
pub fn native_host(name: &str, ext: &str, dirs: &[PathBuf]) -> Result<PathBuf, &'static str> {
    const NOT_FOUND: &str = "Specified native messaging host not found.";
    let ok_name = !name.is_empty()
        && name.split('.').all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_'));
    if !ok_name {
        return Err("Invalid native messaging host name specified.");
    }
    let origin = format!("chrome-extension://{ext}/");
    for dir in dirs {
        let Ok(text) = std::fs::read_to_string(dir.join(format!("{name}.json"))) else { continue };
        let Ok(m) = serde_json::from_str::<Value>(&text) else { continue };
        if m["name"].as_str() != Some(name) || m["type"].as_str() != Some("stdio") {
            continue;
        }
        let path = PathBuf::from(m["path"].as_str().unwrap_or(""));
        if !path.is_absolute() {
            continue;
        }
        let allowed = m["allowed_origins"].as_array().map_or(false, |a| a.iter().any(|o| o.as_str() == Some(origin.as_str())));
        return if allowed { Ok(path) } else { Err("Access to the specified native messaging host is forbidden.") };
    }
    Err(NOT_FOUND)
}

/// Chrome's framing: a 4-byte length in the machine's byte order, then UTF-8 JSON.
fn frame(v: &Value) -> Vec<u8> {
    let body = v.to_string().into_bytes();
    let mut out = (body.len() as u32).to_ne_bytes().to_vec();
    out.extend(body);
    out
}

fn native_write(b: &mut Browser, port: &str, msg: &Value) -> std::io::Result<()> {
    use std::io::Write;
    let (stdin, _) = b.exts.natives.get_mut(port).ok_or(std::io::ErrorKind::NotConnected)?;
    stdin.write_all(&frame(msg))?;
    stdin.flush()
}

fn native_close(b: &mut Browser, port: &str) {
    if let Some((stdin, mut child)) = b.exts.natives.remove(port) {
        drop(stdin);
        let _ = child.kill();
        std::thread::spawn(move || child.wait());
    }
}

fn native_failed(b: &Browser, cx: &App, one: bool, from: &Ctx, n: &Value, id: &str, port: &str, e: &str) {
    if one {
        reply(b, cx, from, n, Value::Null, Some(e.into()));
    } else {
        deliver(b, cx, from, json!({ "kind": "portClosed", "ext": id, "port": port, "error": e }));
    }
}

/// connectNative (a port) or sendNativeMessage (one message, the first answer back).
fn native_open(b: &mut Browser, id: &str, from: &Ctx, op: &str, p: &Value, cx: &mut Context<Browser>) {
    let one = op == "native.send";
    let n = p["n"].clone();
    let port = if one { format!("native-once-{}", token()) } else { p["port"].as_str().unwrap_or("").to_string() };
    let fail = |b: &Browser, cx: &App, e: &str| native_failed(b, cx, one, from, &n, id, &port, e);
    let asked = b.exts.get(id).map_or(false, |e| e.manifest["permissions"].as_array().map_or(false, |a| a.iter().any(|x| x == "nativeMessaging")));
    if !asked {
        return fail(b, cx, "Access to the specified native messaging host is forbidden.");
    }
    let path = match native_host(p["name"].as_str().unwrap_or(""), id, &native_dirs()) {
        Ok(path) => path,
        Err(e) => return fail(b, cx, e),
    };
    let spawned = std::process::Command::new(&path)
        .arg(format!("chrome-extension://{id}/"))
        .current_dir(path.parent().unwrap_or(Path::new("/")))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::inherit())
        .spawn();
    let Ok(mut child) = spawned else { return fail(b, cx, "Failed to start native messaging host.") };
    let (Some(stdin), Some(mut stdout)) = (child.stdin.take(), child.stdout.take()) else { return fail(b, cx, "Failed to start native messaging host.") };
    b.exts.natives.insert(port.clone(), (stdin, child));
    if one && native_write(b, &port, &p["msg"]).is_err() {
        native_close(b, &port);
        return fail(b, cx, "Error when communicating with the native messaging host.");
    }
    // The host's messages, read off the window's thread; at most 1 MB each, as in Chrome.
    let (tx, rx) = async_channel::unbounded::<Value>();
    std::thread::spawn(move || {
        use std::io::Read;
        loop {
            let mut len = [0u8; 4];
            if stdout.read_exact(&mut len).is_err() {
                break;
            }
            let len = u32::from_ne_bytes(len) as usize;
            if len > 1024 * 1024 {
                break;
            }
            let mut body = vec![0u8; len];
            if stdout.read_exact(&mut body).is_err() {
                break;
            }
            let Ok(v) = serde_json::from_slice::<Value>(&body) else { break };
            if tx.send_blocking(v).is_err() {
                break;
            }
        }
    });
    let (id, from) = (id.to_string(), from.clone());
    cx.spawn(async move |this, cx| {
        while let Ok(msg) = rx.recv().await {
            let open = this
                .update(cx, |b, cx| {
                    if !b.exts.natives.contains_key(&port) {
                        return false;
                    }
                    if one {
                        native_close(b, &port);
                        reply(b, cx, &from, &n, msg, None);
                        return false;
                    }
                    deliver(b, cx, &from, json!({ "kind": "port", "ext": id, "port": port, "msg": msg }));
                    true
                })
                .unwrap_or(false);
            if !open {
                return;
            }
        }
        // The host went away (or broke the framing): the port closes with Chrome's words.
        let _ = this.update(cx, |b, cx| {
            if b.exts.natives.contains_key(&port) {
                native_close(b, &port);
                native_failed(b, cx, one, &from, &n, &id, &port, "Native host has exited.");
            }
        });
    })
    .detach();
}

/// Settings › Extensions › Add: a store link or id, fetched off the window's thread.
pub fn add_from_store(b: &mut Browser, typed: &str, cx: &mut Context<Browser>) {
    let Some(id) = store_id(typed) else {
        b.note("That isn't a Chrome Web Store link or extension id", cx);
        return;
    };
    if b.exts.busy.contains(&id) {
        return;
    }
    b.exts.busy.push(id.clone());
    b.note("Fetching from the Chrome Web Store…", cx);
    let task = cx.background_executor().spawn({
        let id = id.clone();
        async move {
            let crx = fetch(&id)?;
            let into = dir().join(&id);
            unpack(&id, &crx, &into)?;
            check(&into).map_err(|e| {
                let _ = std::fs::remove_dir_all(&into);
                e
            })?;
            Ok::<(), String>(())
        }
    });
    cx.spawn(async move |this, cx| {
        let result = task.await;
        let _ = this.update(cx, |b, cx| {
            b.exts.busy.retain(|x| *x != id);
            match result {
                Ok(()) => b.link.send(move |b, w, cx| installed(b, Installed { id, enabled: true, from_store: true, pinned: true, ..Default::default() }, w, cx)),
                Err(e) => b.note(&e, cx),
            }
        });
    })
    .detach();
}

/// Settings › Extensions › Load: a folder of an unpacked extension, copied in.
pub fn add_folder(b: &mut Browser, typed: &str, window: &mut Window, cx: &mut Context<Browser>) {
    let typed = typed.trim();
    let folder = if let Some(rest) = typed.strip_prefix("~/") { store::user_home().join(rest) } else { PathBuf::from(typed) };
    if let Err(e) = check(&folder) {
        b.note(&e, cx);
        return;
    }
    let id = unpacked_id(&folder);
    let into = dir().join(&id);
    let _ = std::fs::remove_dir_all(&into);
    if copy_dir(&folder, &into).is_err() {
        b.note("The folder couldn't be copied in", cx);
        return;
    }
    let source = std::fs::canonicalize(&folder).unwrap_or(folder).to_string_lossy().to_string();
    installed(b, Installed { id, enabled: true, pinned: true, source, ..Default::default() }, window, cx);
}

fn installed(b: &mut Browser, info: Installed, window: &mut Window, cx: &mut Context<Browser>) {
    let id = info.id.clone();
    remove(b, &id, false, cx);
    let Some(mut e) = read(info) else {
        b.note("The extension couldn't be read", cx);
        return;
    };
    e.fresh = true;
    let name = e.info.name.clone();
    b.exts.serve(&e);
    b.exts.list.push(e);
    b.exts.save();
    run_background(b, &id, window, cx);
    b.note(&fill("Added {name}. Pages opened from now on have it; reload one to use it there.", &[("name", &name)]), cx);
    cx.notify();
}

pub fn set_enabled(b: &mut Browser, id: &str, on: bool, window: &mut Window, cx: &mut Context<Browser>) {
    if let Some(e) = b.exts.get_mut(id) {
        e.info.enabled = on;
        if !on {
            e.background = None;
        }
    }
    if on {
        run_background(b, id, window, cx);
    } else if b.exts.popup.as_ref().map_or(false, |p| p.ext == id) {
        close_popup(b, cx);
    }
    b.exts.save();
    cx.notify();
}

pub fn set_pinned(b: &mut Browser, id: &str, cx: &mut Context<Browser>) {
    if let Some(e) = b.exts.get_mut(id) {
        e.info.pinned = !e.info.pinned;
    }
    b.exts.save();
    cx.notify();
}

/// Remove: its files, its storage and its pages go.
pub fn remove(b: &mut Browser, id: &str, files: bool, cx: &mut Context<Browser>) {
    if b.exts.popup.as_ref().map_or(false, |p| p.ext == id) {
        close_popup(b, cx);
    }
    b.exts.list.retain(|e| e.info.id != id);
    b.exts.served.lock().unwrap().remove(id);
    if files {
        let _ = std::fs::remove_dir_all(dir().join(id));
        for area in ["local", "sync"] {
            let _ = std::fs::remove_file(dir().join(format!("{id}.{area}.json")));
        }
        b.exts.storage.retain(|k, _| !k.starts_with(&format!("{id}/")));
        b.exts.save();
    }
    cx.notify();
}

/// Every extension page goes before the window does.
pub fn release(b: &mut Browser) {
    b.exts.popup = None;
    for e in b.exts.list.iter_mut() {
        e.background = None;
    }
}

#[cfg(test)]
mod cors_tests {
    #[test]
    fn granted_hosts_become_cors_patterns_and_nothing_else() {
        let m = serde_json::json!({
            "host_permissions": ["<all_urls>", "https://*.example.com/*"],
            "permissions": ["storage", "tabs", "*://api.test/*", "file:///*"],
        });
        assert_eq!(
            super::cors_allowlist(&m),
            vec!["http://*/*", "https://*/*", "https://*.example.com/*", "http://api.test/*", "https://api.test/*"]
        );
        assert!(super::cors_allowlist(&serde_json::json!({"permissions": ["storage"]})).is_empty());
        assert!(super::chrome_user_agent().contains(" Chrome/") && super::chrome_user_agent().contains(" Safari/"));
    }
}

#[cfg(test)]
mod store_page_tests {
    #[test]
    fn store_pages_are_recognised_and_nothing_else() {
        let id = "eimadpbcbfnmbkopoojfekhnkhdbieeh";
        assert_eq!(super::store_page(&format!("https://chromewebstore.google.com/detail/dark-reader/{id}")).as_deref(), Some(id));
        assert_eq!(super::store_page(&format!("https://chromewebstore.google.com/detail/dark-reader/{id}?hl=en&pli=1")).as_deref(), Some(id));
        assert_eq!(super::store_page(&format!("https://chrome.google.com/webstore/detail/dark-reader/{id}")).as_deref(), Some(id));
        assert_eq!(super::store_page("https://chromewebstore.google.com/"), None);
        assert_eq!(super::store_page(&format!("https://evil.example/detail/{id}")), None);
        assert_eq!(super::store_page(&format!("https://chromewebstore.google.com.evil.example/detail/x/{id}")), None);
    }
}

#[cfg(test)]
mod tests {
    use super::{glob, inside, letters, matches_pattern, native_host, percent_decode, store_id, unpack};
    use std::path::{Path, PathBuf};

    #[test]
    fn native_hosts_follow_chromes_rules() {
        let dir = std::env::temp_dir().join(format!("search-nm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ext = "oboonakemofpalcgghocfoadofidjkkk";
        let write = |name: &str, v: serde_json::Value| std::fs::write(dir.join(format!("{name}.json")), v.to_string()).unwrap();
        write("org.keepassxc.keepassxc_browser", serde_json::json!({
            "name": "org.keepassxc.keepassxc_browser", "type": "stdio", "path": "/usr/bin/keepassxc-proxy",
            "allowed_origins": [format!("chrome-extension://{ext}/")] }));
        write("rel.host", serde_json::json!({ "name": "rel.host", "type": "stdio", "path": "proxy", "allowed_origins": [format!("chrome-extension://{ext}/")] }));
        let dirs = vec![dir.clone()];
        assert_eq!(native_host("org.keepassxc.keepassxc_browser", ext, &dirs), Ok(PathBuf::from("/usr/bin/keepassxc-proxy")));
        assert!(native_host("org.keepassxc.keepassxc_browser", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &dirs).unwrap_err().contains("forbidden"));
        assert!(native_host("../../etc/passwd", ext, &dirs).unwrap_err().contains("Invalid"));
        assert!(native_host("Org.Upper", ext, &dirs).unwrap_err().contains("Invalid"));
        assert!(native_host("rel.host", ext, &dirs).unwrap_err().contains("not found"));
        assert!(native_host("com.missing", ext, &dirs).unwrap_err().contains("not found"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_links_and_patterns_read_as_chrome_reads_them() {
        assert_eq!(letters(&[0x01, 0xfe]), "abpo");
        assert_eq!(
            store_id("https://chromewebstore.google.com/detail/unhook-remove-youtube-rec/khncfooichmfjbepaaaebmommgaepoid?hl=en").as_deref(),
            Some("khncfooichmfjbepaaaebmommgaepoid")
        );
        assert_eq!(store_id("gebbhagfogifgggkldgodflihgfeippi").as_deref(), Some("gebbhagfogifgggkldgodflihgfeippi"));
        assert_eq!(store_id("https://example.com/"), None);
        assert!(matches_pattern("*://*.youtube.com/*", "https://www.youtube.com/watch?v=1"));
        assert!(matches_pattern("*://*.youtube.com/*", "https://youtube.com/"));
        assert!(!matches_pattern("*://*.youtube.com/*", "https://notyoutube.com/"));
        assert!(matches_pattern("https://m.youtube.com/*", "https://m.youtube.com/feed"));
        assert!(!matches_pattern("https://m.youtube.com/*", "http://m.youtube.com/feed"));
        assert!(matches_pattern("<all_urls>", "http://example.org/"));
        assert!(glob("js/*.js", "js/unhook-yt.js") && !glob("js/*.js", "css/a.css") && glob("*", "anything"));
        assert_eq!(inside(Path::new("/x"), "../etc/passwd"), None);
        assert_eq!(inside(Path::new("/x"), "/a/b.js"), Some(PathBuf::from("/x/a/b.js")));
        assert_eq!(percent_decode("a%20b%2Fc"), "a b/c");
    }

    // A real package, when one is lying about from a manual run (scratch, not shipped).
    #[test]
    fn a_tampered_package_is_refused() {
        let Ok(crx) = std::fs::read(std::env::var("SEARCH_TEST_CRX").unwrap_or_default()) else { return };
        let id = std::env::var("SEARCH_TEST_CRX_ID").unwrap();
        let into = std::env::temp_dir().join(format!("search-crx-{}", std::process::id()));
        unpack(&id, &crx, &into).expect("the real package holds up");
        assert!(into.join("manifest.json").exists());
        let mut bad = crx.clone();
        let last = bad.len() - 10;
        bad[last] ^= 0xff;
        assert!(unpack(&id, &bad, &into).is_err());
        assert!(unpack("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", &crx, &into).is_err());
        let _ = std::fs::remove_dir_all(&into);
    }
}
