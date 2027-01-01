// The pages, on every OS: wry web views (WebKitGTK, WKWebView, WebView2)
// hosted in the GPUI window by gpui-webview. What a page does is told to
// the browser through `Link`, as GPUI work queued after the web view's own
// event is done. What only one OS's engine can do lives in `native`.

use crate::lang::{fill, tr};
use crate::address;
use crate::browser::{Act, Browser};
use crate::keys;
use crate::native;
use crate::store::{self, Hidden};
use gpui_kit::*;
use gpui_webview::{WebView, WebViewHandle};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub const SHIELD: &str = include_str!("../shared/shield.json");
pub const READER: &str = include_str!("../shared/reader.js");
pub const VEIL: &str = include_str!("../shared/veil.js");
pub const FORMS: &str = include_str!("../shared/forms.js");
const PASSKEYS: &str = include_str!("../shared/passkeys.js");
/// This browser lists passkeys under a sign-in field.
fn passkeys_js() -> String {
    PASSKEYS.replacen("var underField = false;", "var underField = true;", 1)
}
pub const EASE: &str = include_str!("../shared/ease.js");
pub const PAGE: &str = include_str!("../shared/page.js");
pub const BRIDGE: &str = include_str!("../shared/bridge.js");
pub const AGENT: &str = include_str!("../shared/agent.js");
/// Says when a form is sent with POST: a download that answers one is fetched again only by the engine,
/// which still has the form's fields (the browser's own downloads would ask with a plain GET).
const SENT: &str = r#"(function () {
  if (window.__searchSent) return;
  window.__searchSent = 1;
  function note(f, by) {
    try {
      var m = ((by && by.getAttribute && by.getAttribute('formmethod')) || f.getAttribute('method') || 'get').toLowerCase();
      if (m === 'post' && window.__searchPost) window.__searchPost('searchSent', String((by && by.formAction) || f.action || location.href));
    } catch (e) {}
  }
  addEventListener('submit', function (e) { note(e.target, e.submitter); }, true);
  // Whether something typed is still there, so the page isn't put to sleep under it.
  var typed = false, boxes = new Set();
  addEventListener('input', function (e) {
    if (!e.isTrusted) return;
    boxes.add(e.composedPath()[0] || e.target);
    var now = false;
    boxes.forEach(function (el) { if (!el.isConnected) boxes.delete(el); else if ((el.value || el.textContent || '').trim()) now = true; });
    if (now !== typed && window.__searchPost) { typed = now; window.__searchPost('searchTyped', now ? '1' : ''); }
  }, true);
  var send = HTMLFormElement.prototype.submit;
  HTMLFormElement.prototype.submit = function () { note(this); return send.apply(this, arguments); };
})();"#;

/// GPUI work queued from a web view's event.
#[derive(Clone)]
pub struct Link {
    browser: WeakEntity<Browser>,
    cx: AsyncWindowContext,
}

impl Link {
    pub fn new(browser: WeakEntity<Browser>, cx: AsyncWindowContext) -> Link {
        Link { browser, cx }
    }

    pub fn send(&self, f: impl FnOnce(&mut Browser, &mut Window, &mut Context<Browser>) + 'static) {
        let b = self.browser.clone();
        self.cx
            .spawn(async move |cx| {
                let _ = b.update_in(cx, f);
            })
            .detach();
    }

    pub fn later(&self, wait: Duration, f: impl FnOnce(&mut Browser, &mut Window, &mut Context<Browser>) + 'static) {
        let b = self.browser.clone();
        self.cx
            .spawn(async move |cx| {
                cx.background_executor().timer(wait).await;
                let _ = b.update_in(cx, f);
            })
            .detach();
    }
}

pub struct Web {
    pub context: wry::WebContext,
    pub space_contexts: std::collections::HashMap<usize, wry::WebContext>,
    pub shield: native::Shield,
    pub settled: bool,
    pub held: Vec<(WebViewHandle, String)>,
    /// A card is open over the page, so Esc is the browser's, not the page's.
    pub overlay: Rc<std::cell::Cell<bool>>,
    /// A virtual typing session is active, so Esc cancels it immediately.
    pub vtyping: Rc<std::cell::Cell<bool>>,
    pub pending_eval: std::collections::HashMap<u64, Box<dyn FnOnce(Result<String, String>) + 'static>>,
    pub eval_seq: u64,
}

impl Web {
    pub fn new() -> Web {
        Web {
            context: wry::WebContext::new(Some(store::home().join("site-data"))),
            space_contexts: std::collections::HashMap::new(),
            shield: native::Shield::default(),
            settled: false,
            held: vec![],
            overlay: Rc::new(std::cell::Cell::new(false)),
            vtyping: Rc::new(std::cell::Cell::new(false)),
            pending_eval: std::collections::HashMap::new(),
            eval_seq: 1,
        }
    }
}

/// Evaluates a JS expression returning a JSON string in `tab_id` and sends the result to `done`.
pub fn eval_json(b: &mut Browser, tab_id: u64, expr: &str, cx: &Context<Browser>, done: impl FnOnce(Result<String, String>) + 'static) {
    let Some(view) = b.tab(tab_id).and_then(|t| t.view.clone()) else {
        done(Err("Tab has no loaded page yet.".into()));
        return;
    };
    let req_id = b.web.eval_seq;
    b.web.eval_seq += 1;
    b.web.pending_eval.insert(req_id, Box::new(done));
    let wrapped = format!(
        "(function(){{ try {{ var r = ({expr}); if (window.__searchPost) window.__searchPost('searchAgentRes', JSON.stringify({{id:{req_id},ok:true,data:String(r)}})); }} catch(e) {{ if (window.__searchPost) window.__searchPost('searchAgentRes', JSON.stringify({{id:{req_id},ok:false,error:String(e)}})); }} }})();"
    );
    let _ = view.read(cx).raw().evaluate_script(&wrapped);
}

/// Once per launch: the block list, compiled by the engine that can (WebKit's rule lists).
pub fn prepare(b: &mut Browser) {
    native::compile_shield(b);
    // A page that starts loading before the list is ready waits for it, at most a second.
    b.link.later(Duration::from_secs(1), |b, _, _| settle(b));
}

pub fn settle(b: &mut Browser) {
    if b.web.settled && b.web.held.is_empty() {
        return;
    }
    b.web.settled = true;
    tune_all(b);
    for (h, u) in std::mem::take(&mut b.web.held) {
        let _ = h.raw().load_url(&u);
    }
}

/// Loads `url`, after the block list if it is still being prepared.
pub fn open(b: &mut Browser, h: &WebViewHandle, url: &str) {
    if b.settings.shield && !b.web.settled {
        b.web.held.push((h.clone(), url.to_string()));
    } else {
        let _ = h.raw().load_url(url);
    }
}

/// What every page gets before its own scripts: the bridge (with this
/// browser's keys and each site's hidden things), then Search's page scripts.
fn setup_script(b: &Browser) -> String {
    let hidden: std::collections::BTreeMap<&String, String> = b
        .hidden
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(h, v)| (h, v.iter().map(|i| rule(&i.selector)).collect::<Vec<_>>().join("\n")))
        .collect();
    let setup = serde_json::json!({
        "keys": if native::PAGE_KEYS { keys::page_combos(keys::MAC) } else { vec![] },
        "hidden": if native::NATIVE_SHEETS { Default::default() } else { hidden },
        "shieldCss": if native::NATIVE_SHIELD_CSS { serde_json::Value::Null } else { shield_css() },
    });
    format!("window.__searchSetup = {setup};\n{BRIDGE}")
}

/// The ad blocker's hiding rules, for a page to apply itself where the web view has no rule lists.
fn shield_css() -> serde_json::Value {
    let rules: Vec<serde_json::Value> = serde_json::from_str(SHIELD).unwrap_or_default();
    rules
        .iter()
        .filter(|r| r["action"]["type"] == "css-display-none")
        .map(|r| serde_json::json!({ "selector": r["action"]["selector"], "domains": r["trigger"]["if-domain"] }))
        .collect()
}

pub fn make(b: &mut Browser, id: u64, private: bool, window: &mut Window, cx: &mut Context<Browser>) -> Option<Entity<WebView>> {
    let link = b.link.clone();
    let (l1, l2, l3, l4, l5, l6) = (link.clone(), link.clone(), link.clone(), link.clone(), link.clone(), link.clone());
    let dark = b.dark();
    // Where the engine has script worlds (Linux), extensions run in their own; elsewhere with the page's setup.
    let extensions = if native::NATIVE_CONTENT_SCRIPTS { String::new() } else { crate::ext::page_script(b, private, true) };
    // The sign-in script: in its own world where there are worlds (Linux), else with the page's, top frame only;
    // not at all when a password manager's extension keeps the passwords.
    let forms = crate::vault::keeper(&b.settings) != crate::vault::Keeper::Extension;
    let page_forms = if forms && !native::NATIVE_FORMS { FORMS } else { "" };
    let setup = format!("{}\n{EASE}\n{AGENT}\n{SENT}\n{extensions}", setup_script(b));
    // When this tab last sent a form with POST: set and read on the engine's own thread, as both come.
    let sent = std::sync::Arc::new(std::sync::Mutex::new(None::<std::time::Instant>));
    let sent2 = sent.clone();
    // Where the engine was told to put each of its downloads: on the Mac its "finished" doesn't say.
    let put = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, std::path::PathBuf)>::new()));
    let put2 = put.clone();
    let builder = if private {
        wry::WebViewBuilder::new().with_incognito(true)
    } else if b.settings.space_containers && b.space > 0 {
        let sp = b.space;
        let ctx = b.web.space_contexts.entry(sp).or_insert_with(|| wry::WebContext::new(Some(store::home().join(format!("site-data-space-{sp}")))));
        wry::WebViewBuilder::new_with_web_context(ctx)
    } else {
        wry::WebViewBuilder::new_with_web_context(&mut b.web.context)
    };
    let builder = crate::ext::page_scheme(&mut b.exts, builder, private);
    // Nothing there yet, in the dark: no white glare while the first page is on its way (it gets the engine's own ground, below).
    #[cfg(target_os = "linux")]
    let builder = if dark { builder.with_background_color((28, 28, 28, 255)) } else { builder };
    let builder = builder
        .with_devtools(true)
        .with_initialization_script(setup)
        .with_initialization_script_for_main_only(PAGE, true)
        .with_initialization_script_for_main_only(VEIL, true)
        .with_initialization_script_for_main_only(page_forms, true)
        .with_ipc_handler(move |req| {
            let body = req.body().clone();
            if body.starts_with(r#"{"h":"searchSent""#) {
                *sent.lock().unwrap() = Some(std::time::Instant::now());
                return;
            }
            l1.send(move |b, w, cx| message(b, id, &body, w, cx));
        })
        .with_document_title_changed_handler(move |title| {
            l2.send(move |b, w, cx| {
                if let Some(t) = b.tab_mut(id) {
                    t.title = title.clone();
                }
                if b.active() == id {
                    w.set_window_title(&format!("{} — Antarjāla", if title.is_empty() { tr("New tab") } else { &title }));
                }
                b.save_soon(cx);
                cx.notify();
            })
        })
        .with_on_page_load_handler(move |ev, url| {
            l3.send(move |b, _, cx| loaded(b, id, ev, url, cx));
        })
        .with_new_window_req_handler(move |url, _| {
            // A page's new window is a tab of its own, next to it.
            l4.send(move |b, w, cx| {
                let n = b.new_tab(&url, private, Some(id));
                b.select(n, w, cx);
            });
            wry::NewWindowResponse::Deny
        })
        .with_download_started_handler(move |url, path| {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or("download".into());
            *path = unique(&store::downloads(), &name);
            // A file from the web comes through the browser's own downloads, in parts and resumable; the
            // engine keeps only what it alone can fetch (a page's blob: or data: file, a form's answer).
            // A form's answer only the engine can ask for again, with the form's fields.
            let posted = sent2.lock().unwrap().take().is_some_and(|t| t.elapsed() < Duration::from_secs(20));
            if !posted && (url.starts_with("https://") || url.starts_with("http://")) {
                let to = path.clone();
                l5.send(move |b, _, cx| {
                    if !b.settings.download_ask {
                        return crate::fetch::start(b, id, url, to, private, cx);
                    }
                    crate::fetch::ask_place(b, to, cx, move |b, to, cx| {
                        if let Some(to) = to {
                            crate::fetch::start(b, id, url, to, private, cx);
                        }
                    });
                });
                return false;
            }
            put.lock().unwrap().push((url.clone(), path.clone()));
            l5.send(move |b, _, cx| {
                b.pill = Some(format!("↓ {name}"));
                cx.notify();
            });
            true
        })
        .with_download_completed_handler(move |url, path, ok| {
            let told = {
                let mut put = put2.lock().unwrap();
                put.iter().position(|(u, _)| *u == url).map(|i| put.remove(i).1)
            };
            // One the browser's own downloads took over: the engine says it stopped, but its row is theirs.
            if !ok && told.is_none() {
                return;
            }
            let path = path.or(told).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
            let came = move |b: &mut Browser, path: String, cx: &mut Context<Browser>| {
                let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                b.downloads.push(store::Download { private, url: if private { String::new() } else { url }, path: path.clone(), done: ok, ..Default::default() });
                b.pill = Some(if ok { format!("✓ {name}") } else { fill("Stopped: {name}", &[("name", &name)]) });
                b.save_soon(cx);
                b.link.later(Duration::from_secs(4), |b, _, cx| {
                    b.pill = None;
                    cx.notify();
                });
                cx.notify();
            };
            l6.send(move |b, _, cx| {
                if !(ok && b.settings.download_ask) {
                    return came(b, path, cx);
                }
                // The engine wants its place at once, so this one is asked about when it has come. Not answered, it stays.
                crate::fetch::ask_place(b, path.clone().into(), cx, move |b, to, cx| {
                    let to = to.filter(|to| crate::fetch::move_file(std::path::Path::new(&path), to));
                    came(b, to.map_or(path, |p| p.to_string_lossy().to_string()), cx);
                });
            });
        });
    let wv = match WebView::build(builder, window, cx) {
        Ok(wv) => wv,
        Err(e) => {
            b.note(&fill("The page couldn't open: {why}", &[("why", &e.to_string())]), cx);
            return None;
        }
    };
    let _ = wv.set_theme(if dark { wry::Theme::Dark } else { wry::Theme::Light });
    native::attach(b, id, wv.raw());
    if forms && native::NATIVE_FORMS {
        native::forms(b, id, wv.raw(), FORMS);
    }
    if passkeys_here(b) {
        native::passkeys(wv.raw(), &passkeys_js());
    }
    if native::NATIVE_CONTENT_SCRIPTS {
        let shim = crate::ext::page_script(b, private, false);
        native::content_scripts(b, id, wv.raw(), &shim, &crate::ext::injected(b, private));
    }
    Some(cx.new(|_| wv))
}

/// Whether pages get the browser's own passkeys: kept in Bitwarden, where the web view has none.
fn passkeys_here(b: &Browser) -> bool {
    !native::NATIVE_PASSKEYS && crate::vault::keeper(&b.settings) != crate::vault::Keeper::Extension
}

/// Bitwarden chosen while pages are open: they have passkeys from their next load.
pub fn passkeys_all(b: &Browser) {
    if passkeys_here(b) {
        for h in b.tabs_all().filter_map(|t| t.handle.as_ref()) {
            native::passkeys(h.raw(), &passkeys_js());
        }
    }
}

pub fn unique(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let mut path = dir.join(name);
    let p = std::path::Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut n = 1;
    while path.exists() || crate::fetch::part_file(&path).exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

fn loaded(b: &mut Browser, id: u64, ev: wry::PageLoadEvent, url: String, cx: &mut Context<Browser>) {
    if let Some(t) = b.tab_mut(id) {
        match ev {
            wry::PageLoadEvent::Started => {
                t.read = 0.;
                t.typed = 0;
                t.loaded = url.clone();
            }
            wry::PageLoadEvent::Finished => t.loads += 1,
        }
        if !url.is_empty() && url != "about:blank" {
            t.url = url.clone();
        }
        // Gone on from the translation: nothing to show the original of.
        let h = address::host(&url);
        if t.original.is_some() && !h.ends_with(".translate.goog") && h != "translate.google.com" && !url.is_empty() {
            t.original = None;
        }
    }
    match ev {
        wry::PageLoadEvent::Started => {
            if let Some(t) = b.tab_mut(id) {
                t.bg = None;
            }
            // A page that sets no colour counts on white under it (the engine makes it dark for one that says it can be).
            #[cfg(target_os = "linux")]
            if let Some(v) = b.view(id) {
                let _ = v.read(cx).set_background_color((255, 255, 255, 255));
            }
            if b.vtype.as_ref().is_some_and(|v| v.tab == id) {
                crate::vault::virtual_type_cancel(b, true, cx);
            }
            native::tune(b, id, &address::host(&url));
            crate::vault::passkey_gone(b, id, cx);
            crate::vault::moved_on(b, id, cx);
        }
        wry::PageLoadEvent::Finished => {
            let Some((url, title, private)) = b.tab(id).map(|t| (t.url.clone(), t.title.clone(), t.private)) else { return };
            if !private {
                let info = crate::ext::tab_info(b, id);
                crate::ext::broadcast(b, "tabs.onUpdated", serde_json::json!([id, { "status": "complete", "url": url }, info]));
            }
            if !private {
                store::remember(&mut b.history, &url, &title, store::now());
            }
            if !native::NATIVE_SHEETS {
                apply_sheet(b, id);
            }
            dusk(b, id);
            ease(b, id);
        }
    }
    b.save_soon(cx);
    cx.notify();
}

/// What a page's scripts say, through the bridge.
fn message(b: &mut Browser, id: u64, body: &str, w: &mut Window, cx: &mut Context<Browser>) {
    let Ok(env) = serde_json::from_str::<serde_json::Value>(body) else { return };
    let m = env["m"].as_str().unwrap_or("").to_string();
    match env["h"].as_str().unwrap_or("") {
        "searchVeil" => veiled(b, id, &m, cx),
        "searchAgentRes" => {
            if let Ok(p) = serde_json::from_str::<serde_json::Value>(&m) {
                if let Some(req_id) = p["id"].as_u64() {
                    if let Some(cb) = b.web.pending_eval.remove(&req_id) {
                        if p["ok"] == true {
                            cb(Ok(p["data"].as_str().unwrap_or("").to_string()));
                        } else {
                            cb(Err(p["error"].as_str().unwrap_or("script error").to_string()));
                        }
                    }
                }
            }
        }
        // Where the sign-in script has its own world, the page's bridge never speaks for it.
        "searchForms" if !native::NATIVE_FORMS => crate::vault::message(b, id, &m, cx),
        "searchPasskey" if !native::NATIVE_PASSKEYS => crate::vault::passkey_message(b, id, &m, w, cx),
        "searchExt" => crate::ext::message(b, crate::ext::Ctx::Tab(id), &m, w, cx),
        "searchTyped" => {
            if let Some(t) = b.tab_mut(id) {
                // Each frame says it once when it has something, and once when it has nothing left.
                t.typed = if m == "1" { t.typed.saturating_add(1) } else { t.typed.saturating_sub(1) };
            }
        }
        "searchDown" => {
            b.stop_editing(cx);
            // A press in another page of the split puts the keyboard there.
            if id != b.active() && b.shown().contains(&id) {
                b.cur_mut().active = id;
                b.close_field(cx);
                b.save_soon(cx);
                cx.notify();
            } else if id == b.active() && b.field_open {
                b.close_field(cx);
            }
            crate::ext::close_popup(b, cx)
        }
        "searchPeek" => {
            let Ok(p) = serde_json::from_str::<serde_json::Value>(&m) else { return };
            let url = p["url"].as_str().unwrap_or("");
            if url.starts_with("http://") || url.starts_with("https://") {
                let url = url.to_string();
                b.open_peek(&url, id, w, cx);
            }
        }
        "searchKey" => {
            let Ok(k) = serde_json::from_str::<serde_json::Value>(&m) else { return };
            if let Some(c) = keys::from_combo(keys::MAC, k["combo"].as_str().unwrap_or("")) {
                if c != keys::Cmd::Escape || b.web.overlay.get() || b.web.vtyping.get() {
                    b.run(c, w, cx);
                }
            }
        }
        "searchPage" => {
            let Ok(p) = serde_json::from_str::<serde_json::Value>(&m) else { return };
            if let Some(t) = b.tab_mut(id) {
                if p["heard"] == true {
                    t.used = store::now();
                }
                if let Some(r) = p["read"].as_f64() {
                    t.read = r as f32;
                }
                // Moved without loading: within the site it was loaded from, and nowhere else.
                if let Some(url) = p["url"].as_str().filter(|u| address::same_place(u, &t.loaded)) {
                    t.url = url.to_string();
                }
                if let Some(c) = p["bg"].as_str() {
                    // "rgb(24, 26, 27)", as the page's computed style writes it.
                    let n: Vec<f32> = c.split(|ch: char| !ch.is_ascii_digit() && ch != '.').filter_map(|x| x.parse().ok()).collect();
                    if n.len() >= 3 {
                        t.bg = Some(Rgba { r: n[0] / 255., g: n[1] / 255., b: n[2] / 255., a: 1. });
                    }
                }
                if let (Some(data), Some(kind)) = (p["icon"].as_str(), p["type"].as_str()) {
                    if !native::NATIVE_ICONS || t.icon.is_none() {
                        if let (Some(bytes), Some(format)) = (unbase64(data), ImageFormat::from_mime_type(kind)) {
                            t.icon = Some(Arc::new(Image::from_bytes(format, bytes)));
                        }
                    }
                }
            }
            b.save_soon(cx);
            cx.notify();
        }
        "searchResult" => {
            let Ok(r) = serde_json::from_str::<serde_json::Value>(&m) else { return };
            match (r["what"].as_str().unwrap_or(""), r["r"].as_str().unwrap_or("")) {
                ("read", "read") => b.reading.push(id),
                ("read", _) => b.note("This page has no article to read.", cx),
                ("test", r) => {
                    if let Some(t) = b.selftest.as_mut() {
                        t.answer = Some(r.to_string());
                    }
                }
                ("float", "ok") => native::floated(b, id, cx),
                ("float", "off") => {}
                ("float", _) => b.note("There's no video on this page to float.", cx),
                ("find", n) => {
                    b.find_count = match n {
                        "0" => "Not found".into(),
                        "1" => "1 match".into(),
                        n => format!("{n} matches"),
                    };
                    cx.notify();
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// Standard base64, as the page's btoa writes it.
fn unbase64(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let clean: Vec<u8> = s.bytes().filter(|c| *c != b'=' && !c.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    for chunk in clean.chunks(4) {
        let v: Option<Vec<u8>> = chunk.iter().map(|c| val(*c)).collect();
        let v = v?;
        let n = v.iter().enumerate().fold(0u32, |n, (i, x)| n | (*x as u32) << (18 - 6 * i));
        out.extend_from_slice(&n.to_be_bytes()[1..chunk.len()]);
    }
    Some(out)
}

pub fn paused(sites: &[String], host: &str) -> bool {
    store::holds(sites, host)
}

pub fn tune_all(b: &mut Browser) {
    let tabs: Vec<(u64, String)> = b.tabs_all().filter(|t| t.handle.is_some()).map(|t| (t.id, address::host(&t.url))).collect();
    for (id, host) in tabs {
        native::tune(b, id, &host);
    }
}

/// Search's Curtain rule: one rule per thing, weighty enough to beat the page's own !important.
pub fn rule(selector: &str) -> String {
    format!(":is({selector}):not(#office-veiled):not(#office-veiled):not(#office-veiled) {{ display: none !important; }}")
}

pub fn css_for(b: &Browser, host: &str) -> String {
    b.hidden
        .iter()
        .filter(|(h, _)| host == h.as_str() || host.ends_with(&format!(".{h}")))
        .flat_map(|(_, items)| items.iter().map(|i| rule(&i.selector)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn apply_sheet(b: &Browser, id: u64) {
    let host = b.tab(id).map(|t| address::host(&t.url)).unwrap_or_default();
    let css = serde_json::to_string(&css_for(b, &host)).unwrap();
    run_js(b, id, &format!("window.__searchSheet && window.__searchSheet('search-veil', {css})"));
}

pub fn sheets_all(b: &Browser) {
    if native::NATIVE_SHEETS {
        native::sheets_all(b);
    } else {
        let ids: Vec<u64> = b.tabs_all().filter(|t| t.handle.is_some()).map(|t| t.id).collect();
        for id in ids {
            apply_sheet(b, id);
        }
    }
}

pub fn run_js(b: &Browser, id: u64, js: &str) {
    if let Some(h) = b.tab(id).and_then(|t| t.handle.as_ref()) {
        let _ = h.raw().evaluate_script(js);
    }
}

/// The self-test's question to the page; the answer comes back as a `searchResult` "test".
pub fn ask_test(b: &Browser, id: u64, js: &str) {
    run_js(b, id, &format!("(function(){{ var post = function(v){{ window.__searchPost && window.__searchPost('searchResult', {{ what: 'test', r: String(v) }}) }}; try {{ Promise.resolve((function(){{ return {js}; }})()).then(post, function(e){{ post('error: ' + e) }}) }} catch (e) {{ post('error: ' + e) }} }})()"));
}

/// Runs `js` and hands its answer back through the bridge as a `searchResult`.
fn ask(b: &Browser, id: u64, what: &str, js: &str) {
    run_js(b, id, &format!("window.__searchPost && window.__searchPost('searchResult', {{ what: '{what}', r: String({js}) }})"));
}

// ---- hiding ----

pub fn pick(b: &mut Browser, cx: &mut Context<Browser>) {
    let id = b.active();
    if b.tab(id).map_or(true, |t| t.handle.is_none()) {
        return;
    }
    run_js(b, id, "window.__searchVeil && window.__searchVeil.on()");
    let done: Act = Rc::new(|b: &mut Browser, _: &mut Window, _: &mut Context<Browser>| {
        run_js(b, b.active(), "window.__searchVeil && window.__searchVeil.off()");
    });
    b.offer("Click what to hide. Alt: everything like it. ↑ wider. Esc when done.", Some(("Done", done)), cx);
    b.focus_page(cx);
}

fn veiled(b: &mut Browser, id: u64, text: &str, cx: &mut Context<Browser>) {
    let Ok(m) = serde_json::from_str::<serde_json::Value>(text) else { return };
    if let Some(t) = m.get("trouble").and_then(|t| t.as_str()) {
        b.note(&fill("Couldn't hide that: {why}", &[("why", &t)]), cx);
        return;
    }
    if m.get("off").is_some() {
        b.offer = None;
        cx.notify();
        return;
    }
    let (Some(sel), Some(label)) = (m.get("selector").and_then(|s| s.as_str()), m.get("label").and_then(|s| s.as_str())) else {
        return;
    };
    let host = b.tab(id).map(|t| address::host(&t.url)).unwrap_or_default();
    if host.is_empty() {
        return;
    }
    let list = b.hidden.entry(host).or_default();
    list.retain(|h| h.selector != sel);
    list.push(Hidden { selector: sel.into(), label: label.into(), date: store::now() });
    sheets_all(b);
    b.save_soon(cx);
    b.note(&fill("Hidden “{what}”. {keys} shows what is hidden here.", &[("what", &label), ("keys", if keys::MAC { "⇧⌘U" } else { "Ctrl+Shift+U" })]), cx);
}

pub fn show_hidden(b: &mut Browser, host: &str, selector: Option<&str>, cx: &mut Context<Browser>) {
    match selector {
        Some(sel) => {
            if let Some(l) = b.hidden.get_mut(host) {
                l.retain(|i| i.selector != sel);
            }
        }
        None => {
            b.hidden.remove(host);
        }
    }
    sheets_all(b);
    b.save_soon(cx);
    if let Some(h) = b.tab(b.active()).and_then(|t| t.handle.clone()) {
        let _ = h.raw().reload();
    }
    cx.notify();
}

// ---- reading, darkening, zoom, floating ----

pub fn read(b: &mut Browser, cx: &mut Context<Browser>) {
    let id = b.active();
    let Some(h) = b.tab(id).and_then(|t| t.handle.clone()) else { return };
    if b.reading.contains(&id) {
        b.reading.retain(|x| *x != id);
        let _ = h.raw().reload();
        return;
    }
    let _ = cx;
    ask(b, id, "read", READER.trim_end().trim_end_matches(';'));
}

fn dusk_on(b: &Browser, url: &str) -> bool {
    b.dark() && b.settings.dusk && !b.dusk_paused && !paused(&b.settings.dusk_off, &address::host(url))
}

fn dusk(b: &Browser, id: u64) {
    let url = b.tab(id).map(|t| t.url.clone()).unwrap_or_default();
    run_js(b, id, &format!("window.__searchDusk && window.__searchDusk({})", dusk_on(b, &url)));
}

fn ease_percent(text_size: &str) -> u32 {
    match text_size {
        "large" => 115,
        "larger" => 130,
        "largest" => 150,
        _ => 100,
    }
}

fn ease(b: &Browser, id: u64) {
    let pct = ease_percent(&b.settings.text_size);
    run_js(b, id, &format!("window.__antarjalaEase && window.__antarjalaEase({}, {}, {pct})", b.settings.easy_read, b.settings.calm));
}

pub fn dusk_all(b: &Browser) {
    let ids: Vec<u64> = b.tabs_all().filter(|t| t.handle.is_some()).map(|t| t.id).collect();
    for id in ids {
        dusk(b, id);
        ease(b, id);
    }
}

pub fn dusk_here(b: &mut Browser, cx: &mut Context<Browser>) {
    let host = b.tab(b.active()).map(|t| address::host(&t.url)).unwrap_or_default();
    if !b.settings.dusk {
        b.note("Turn on Darken pages in Settings › Appearance", cx);
        return;
    }
    if host.is_empty() {
        return;
    }
    let off = !b.settings.dusk_off.contains(&host);
    set_site(&mut b.settings.dusk_off, &host, off);
    dusk_all(b);
    b.save_soon(cx);
    b.note(if off { "Not darkened here" } else { "Darkened here" }, cx);
}

/// Adds or takes `host` out of a per-site list.
pub fn set_site(list: &mut Vec<String>, host: &str, on: bool) {
    list.retain(|h| h != host);
    if on {
        list.push(host.to_string());
    }
}

pub fn theme(b: &Browser, cx: &App) {
    let theme = if b.dark() { wry::Theme::Dark } else { wry::Theme::Light };
    for t in b.tabs_all() {
        if let Some(v) = &t.view {
            let _ = v.read(cx).set_theme(theme);
        }
    }
}

pub fn zoom(b: &mut Browser, by: f64, cx: &mut Context<Browser>) {
    let Some(v) = b.view(b.active()) else { return };
    let now = v.read(cx).zoom();
    let z = if by == 0.0 { 1.0 } else { (((now + by) * 10.0).round() / 10.0).clamp(0.3, 3.0) };
    let _ = v.read(cx).set_zoom(z);
    b.note(&format!("{:.0}%", z * 100.0), cx);
}

pub fn reload_origin(b: &Browser, id: u64) {
    if !native::reload_origin(b, id) {
        run_js(b, id, "location.reload()");
    }
}

pub fn inspect(b: &Browser, id: u64) {
    if let Some(h) = b.tab(id).and_then(|t| t.handle.as_ref()) {
        let page = h.raw();
        if page.is_devtools_open() { page.close_devtools() } else { page.open_devtools() }
    }
}

/// Ctrl+Shift+P (⇧⌘P): the page's largest video, floated above everything.
pub fn float(b: &mut Browser, cx: &mut Context<Browser>) {
    if b.floating.is_some() {
        native::unfloat(b, cx);
        return;
    }
    let id = b.active();
    if native::FLOAT_IN_WINDOW {
        ask(b, id, "float", "window.__searchFloat ? window.__searchFloat(true) : 'none'");
    } else {
        ask(b, id, "float", "window.__searchPip ? window.__searchPip() : 'none'");
    }
}

// ---- find ----

pub fn find(b: &mut Browser, text: &str, cx: &mut Context<Browser>) {
    if native::find(b, text) {
        return;
    }
    let id = b.active();
    let q = serde_json::to_string(text).unwrap();
    b.find_count = String::new();
    run_js(b, id, &format!("window.__searchFind && window.__searchPost('searchResult', {{ what: 'find', r: window.__searchFind({q}, false) }})"));
    cx.notify();
}

pub fn find_step(b: &mut Browser, forward: bool, cx: &mut Context<Browser>) {
    if native::find_step(b, forward) {
        return;
    }
    let text = b.find.read(cx).value().to_string();
    let q = serde_json::to_string(&text).unwrap();
    run_js(b, b.active(), &format!("window.__searchFind && window.__searchFind({q}, {})", !forward));
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_as_btoa_writes_it() {
        assert_eq!(super::unbase64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(super::unbase64("AAEC/w=="), Some(vec![0, 1, 2, 255]));
        assert_eq!(super::unbase64("@@@@"), None);
    }
}
