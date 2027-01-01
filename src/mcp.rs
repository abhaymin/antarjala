// Built-in JSON-RPC 2.0 MCP Server for Antarjāla (`antarjala --mcp`).
// Off by default (`settings.mcp_enabled == false`).
// Background-first by default (`background: true`): agents open, read, snapshot, grep, wait, and
// batch-act inside hidden WebViews grouped under `<client>/<session>` (or `Agent`), while the
// user's foreground tab and focus stay 100% uninterrupted. Private tabs, Settings, extensions,
// password fields, and payment fields are strictly firewalled at the engine boundary.

use crate::lang::{fill, tr};
use crate::store;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

static LAST_ACTIVITY: AtomicU64 = AtomicU64::new(0);

pub fn last_agent_activity() -> u64 {
    LAST_ACTIVITY.load(Ordering::Relaxed)
}

fn touch_activity() {
    LAST_ACTIVITY.store(store::now(), Ordering::Relaxed);
}

#[derive(Clone, Debug, Default)]
pub struct AgentBanner {
    pub client: String,
    pub session: String,
    pub bg_tabs: usize,
    pub last_action: String,
}

#[derive(Clone, Debug)]
struct AgentSession {
    client: String,
    /// Who the last call came from, by its own program's name; `client` can be a name it asked for.
    from: String,
    session_name: String,
    summary: String,
    group_id: Option<u64>,
}

impl Default for AgentSession {
    fn default() -> Self {
        Self {
            client: "MCP Agent".into(),
            from: String::new(),
            session_name: String::new(),
            summary: String::new(),
            group_id: None,
        }
    }
}

impl AgentSession {
    fn group_label(&self) -> String {
        let name = self.session_name.trim();
        if name.is_empty() {
            "Agent".into()
        } else {
            let cli = self.client.trim();
            if cli.is_empty() {
                name.to_string()
            } else {
                format!("{cli}/{name}")
            }
        }
    }
}

static SESSION: OnceLock<Mutex<AgentSession>> = OnceLock::new();

fn session_cell() -> &'static Mutex<AgentSession> {
    SESSION.get_or_init(|| Mutex::new(AgentSession::default()))
}

/// Every call says which program it is from: a name that program gave its session stays until another calls.
fn called_by(from: String) {
    update_session(|s| {
        if s.from != from {
            s.client = from.clone();
            s.from = from;
        }
    });
}

fn current_session() -> AgentSession {
    session_cell().lock().map(|g| g.clone()).unwrap_or_default()
}

fn update_session(f: impl FnOnce(&mut AgentSession)) -> AgentSession {
    if let Ok(mut g) = session_cell().lock() {
        f(&mut g);
        return g.clone();
    }
    AgentSession::default()
}

pub fn is_url_allowed(url: &str) -> bool {
    let low = url.trim().to_ascii_lowercase();
    low.starts_with("https://") || low.starts_with("http://")
}

pub fn is_tab_visible_to_agent(private: bool, url: &str) -> bool {
    if private {
        return false;
    }
    let low = url.trim().to_ascii_lowercase();
    !low.starts_with("search://")
        && !low.starts_with("chrome-extension://")
        && !low.starts_with("file://")
        && !low.starts_with("javascript:")
}

pub fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "browser_name_session",
                "description": "Name this agent session so its background tabs group cleanly as <client>/<name> in the sidebar.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "Short 2-3 word task label" },
                        "client": { "type": "string", "description": "Optional client label (claude, cursor, antigravity, etc.)" },
                        "summary": { "type": "string", "description": "Optional short PII-free summary" }
                    },
                    "required": ["name"]
                }
            },
            {
                "name": "browser_tabs_list",
                "description": "List open non-private browser tabs with active/background/ownership metadata (private tabs, Settings, and extensions excluded).",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "browser_tab_open",
                "description": "Open an http(s) URL in a tab inside the agent session group. Defaults to background=true so the user's foreground tab and focus are never disturbed.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string" },
                        "background": { "type": "boolean", "default": true },
                        "settle": { "type": "boolean", "default": true },
                        "timeout_ms": { "type": "integer", "default": 8000 }
                    },
                    "required": ["url"]
                }
            },
            {
                "name": "browser_tab_navigate",
                "description": "Navigate a non-private tab to an http(s) URL (defaults to background=true, settle=true). Refuses tabs the user took over unless force=true.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "tab_id": { "type": "integer" },
                        "url": { "type": "string" },
                        "background": { "type": "boolean", "default": true },
                        "settle": { "type": "boolean", "default": true },
                        "timeout_ms": { "type": "integer", "default": 8000 },
                        "force": { "type": "boolean", "default": false }
                    },
                    "required": ["tab_id", "url"]
                }
            },
            {
                "name": "browser_tab_close",
                "description": "Close a non-private tab by id.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" } },
                    "required": ["tab_id"]
                }
            },
            {
                "name": "browser_snapshot",
                "description": "Return a semantic accessibility tree with ref IDs (r1, r2, ...). Works in background tabs; password and payment fields are excluded.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" } }
                }
            },
            {
                "name": "browser_read",
                "description": "Extract clean Markdown content from a tab (works in background tabs, tagged as untrusted page data).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "tab_id": { "type": "integer" },
                        "max_chars": { "type": "integer", "default": 24000 }
                    }
                }
            },
            {
                "name": "browser_grep",
                "description": "Search visible text of a tab line-by-line (regex or substring) without returning the full page.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "tab_id": { "type": "integer" },
                        "pattern": { "type": "string" },
                        "ignore_case": { "type": "boolean", "default": true },
                        "max_matches": { "type": "integer", "default": 40 }
                    },
                    "required": ["pattern"]
                }
            },
            {
                "name": "browser_wait",
                "description": "Wait until expected text and/or a CSS selector appears inside a tab (bounded by timeout_ms).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "tab_id": { "type": "integer" },
                        "text": { "type": "string" },
                        "selector": { "type": "string" },
                        "timeout_ms": { "type": "integer", "default": 8000 }
                    }
                }
            },
            {
                "name": "browser_act",
                "description": "Click, type, select, press, scroll, or batch-fill fields[] using ref IDs and return a settled DOM diff (requires mcp_allow_interact).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "tab_id": { "type": "integer" },
                        "op": { "type": "string", "enum": ["click", "type", "select", "press", "scroll", "batch"] },
                        "ref": { "type": "string" },
                        "value": { "type": "string" },
                        "key": { "type": "string" },
                        "fields": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "ref": { "type": "string" },
                                    "op": { "type": "string" },
                                    "value": { "type": "string" }
                                },
                                "required": ["ref"]
                            }
                        },
                        "diff": { "type": "string", "enum": ["summary", "full", "none"], "default": "summary" },
                        "force": { "type": "boolean", "default": false }
                    },
                    "required": ["op"]
                }
            },
            {
                "name": "browser_page_text",
                "description": "Read clean visible text of a non-private tab (tagged as untrusted page content).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" } }
                }
            },
            {
                "name": "browser_page_outline",
                "description": "Return interactive elements with ref IDs (works in background tabs; password and payment inputs excluded).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" } }
                }
            },
            {
                "name": "browser_run",
                "description": "Run a sequence of browser tool steps in one call (supports \"$last_tab_id\" in args.tab_id; hard-capped at 25 steps / timeout_ms).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "steps": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "tool": { "type": "string" },
                                    "args": { "type": "object" }
                                },
                                "required": ["tool"]
                            }
                        },
                        "timeout_ms": { "type": "integer", "default": 25000 }
                    },
                    "required": ["steps"]
                }
            },
            {
                "name": "browser_download",
                "description": "Download an http(s) URL into the browser's Downloads folder (max 50 MB) and record it in Downloads.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "url": { "type": "string" },
                        "filename": { "type": "string" }
                    },
                    "required": ["url"]
                }
            },
            {
                "name": "browser_screenshot",
                "description": "Capture a PNG of what a tab's page shows, without the browser around it (works in background tabs; refuses private/protected tabs), and return its saved file path.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" } }
                }
            }
        ]
    })
}

fn mcp_error(id: Value, code: i32, msg: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": msg } })
}

fn mcp_ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn tool_text(text: String, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error
    })
}

fn ensure_agent_group(b: &mut crate::browser::Browser, tid: u64, sess: &AgentSession) -> u64 {
    let label = sess.group_label();
    let existing = sess
        .group_id
        .filter(|id| b.cur().groups.iter().any(|g| g.id == *id))
        .or_else(|| b.cur().groups.iter().find(|g| g.name == label || g.name == "Agent").map(|g| g.id));
    match existing {
        Some(gid) => {
            if let Some(gr) = b.cur_mut().groups.iter_mut().find(|g| g.id == gid) {
                gr.name = label;
            }
            if let Some(t) = b.tab_mut(tid) {
                t.group = gid;
            }
            b.cur_mut().tidy();
            gid
        }
        None => {
            let new_id = b.next;
            b.next += 1;
            let made = b.cur_mut().new_group(tid, new_id).unwrap_or(new_id);
            if let Some(gr) = b.cur_mut().groups.iter_mut().find(|x| x.id == made) {
                gr.name = label;
                gr.colour = 2;
            }
            let _ = update_session(|s| s.group_id = Some(made));
            made
        }
    }
}

/// What an agent did, by the site's name: a whole address would run off the bar.
fn on_site(did: &str, url: &str) -> String {
    let full = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let host = crate::address::host(&full);
    fill(did, &[("site", if host.is_empty() { url } else { host.trim_start_matches("www.") })])
}

fn set_banner(b: &mut crate::browser::Browser, action: impl Into<String>) {
    let sess = current_session();
    let bg_tabs = b
        .tabs_all()
        .filter(|t| t.agent_owned && !t.private)
        .count();
    b.agent_active = Some(AgentBanner {
        client: sess.client.clone(),
        session: sess.session_name.clone(),
        bg_tabs,
        last_action: action.into(),
    });
}

fn wait_for_tab_settle(tid: u64, min_loads: u32, text: &str, selector: &str, timeout_ms: u64) -> (bool, String, String, u64) {
    let start = Instant::now();
    let deadline = start + Duration::from_millis(timeout_ms.clamp(200, 25_000));
    let mut last_url = String::new();
    let mut last_title = String::new();
    loop {
        let (tx, rx) = mpsc::channel::<Option<(u32, String, String)>>();
        let t_check = text.to_string();
        let s_check = selector.to_string();
        crate::ipc::post_ui(move |b, _, cx| {
            let Some(t) = b.tab(tid) else {
                let _ = tx.send(None);
                return;
            };
            let loads = t.loads;
            let url = t.url.clone();
            let title = t.title.clone();
            if loads >= min_loads && t.view.is_some() {
                let t_j = serde_json::to_string(&t_check).unwrap_or_else(|_| "\"\"".into());
                let s_j = serde_json::to_string(&s_check).unwrap_or_else(|_| "\"\"".into());
                let expr = format!(
                    "window.__searchAgentCheck ? window.__searchAgentCheck({t_j},{s_j}) : JSON.stringify({{ready:document.readyState!=='loading',matched:true,url:location.href,title:document.title||''}})"
                );
                let tx2 = tx.clone();
                crate::web::eval_json(b, tid, &expr, cx, move |res| {
                    if let Ok(raw) = res {
                        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                            let ready = v["ready"].as_bool().unwrap_or(false);
                            let matched = v["matched"].as_bool().unwrap_or(false);
                            let u = v["url"].as_str().unwrap_or(&url).to_string();
                            let ti = v["title"].as_str().unwrap_or(&title).to_string();
                            let _ = tx2.send(Some((if ready && matched { u32::MAX } else { loads }, u, ti)));
                            return;
                        }
                    }
                    let _ = tx2.send(Some((loads, url, title)));
                });
            } else {
                let _ = tx.send(Some((loads, url, title)));
            }
        });
        match rx.recv_timeout(Duration::from_millis(900)) {
            Ok(Some((code, u, ti))) => {
                last_url = u;
                last_title = ti;
                if code == u32::MAX {
                    return (true, last_url, last_title, start.elapsed().as_millis() as u64);
                }
            }
            Ok(None) => return (false, last_url, last_title, start.elapsed().as_millis() as u64),
            Err(_) => {}
        }
        if Instant::now() >= deadline {
            return (false, last_url, last_title, start.elapsed().as_millis() as u64);
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

fn sanitize_download_name(url: &str, requested: &str) -> String {
    let raw = if !requested.trim().is_empty() {
        requested.trim()
    } else {
        url.split(['?', '#']).next().unwrap_or("").rsplit('/').next().unwrap_or("")
    };
    let clean: String = raw
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0') && !c.is_control())
        .collect();
    let trimmed = clean.replace("..", "").trim().trim_start_matches('.').to_string();
    if trimmed.is_empty() { "download".into() } else { trimmed }
}

fn unique_download_path(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let mut path = dir.join(name);
    let p = std::path::Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "download".into());
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

fn run_single_tool(name: &str, args: &Value) -> Result<Value, String> {
    touch_activity();
    let timeout_ms = args["timeout_ms"].as_u64().unwrap_or(8_000).clamp(200, 25_000);

    if name == "browser_download" {
        let url = args["url"].as_str().unwrap_or("").trim().to_string();
        if !is_url_allowed(&url) {
            return Err("Only http:// and https:// URLs are allowed.".into());
        }
        let (etx, erx) = mpsc::channel::<Result<(), String>>();
        crate::ipc::post_ui(move |b, _, _| {
            if !b.settings.mcp_enabled {
                let _ = etx.send(Err("MCP server is turned off in Settings › AI & Agent.".into()));
            } else {
                let _ = etx.send(Ok(()));
            }
        });
        erx.recv_timeout(Duration::from_secs(5)).map_err(|_| "Timed out waiting for browser response".to_string())??;

        let req_name = args["filename"].as_str().unwrap_or("");
        let fname = sanitize_download_name(&url, req_name);
        let dir = store::downloads();
        let _ = std::fs::create_dir_all(&dir);
        let dest = unique_download_path(&dir, &fname);
        let agent = antarjala_core::bitwarden::build_agent("")?;
        let mut resp = agent.get(&url).call().map_err(|e| format!("Download failed: {e}"))?;
        let status = resp.status().as_u16();
        if !(200..=299).contains(&status) {
            return Err(format!("Download returned HTTP {status}"));
        }
        const MAX_BYTES: usize = 50 * 1024 * 1024;
        use std::io::Read;
        let mut buf = Vec::new();
        resp.body_mut().as_reader().take((MAX_BYTES + 1) as u64).read_to_end(&mut buf).map_err(|e| format!("Read download: {e}"))?;
        if buf.len() > MAX_BYTES {
            return Err("Download exceeds 50 MB MCP limit.".into());
        }
        std::fs::write(&dest, &buf).map_err(|e| format!("Save download failed: {e}"))?;
        let path_str = dest.to_string_lossy().to_string();
        let out_name = dest.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or(fname);
        let bytes_len = buf.len();
        let p_copy = path_str.clone();
        let u_copy = url.clone();
        let n_copy = out_name.clone();
        crate::ipc::post_ui(move |b, _, cx| {
            b.downloads.push(store::Download { url: u_copy, path: p_copy, done: true, ..Default::default() });
            b.pill = Some(format!("✓ {n_copy}"));
            set_banner(b, format!("Downloaded {n_copy}"));
            b.save_soon(cx);
            cx.notify();
        });
        return Ok(json!({ "path": path_str, "filename": out_name, "bytes": bytes_len, "url": url }));
    }

    if name == "browser_screenshot" {
        let want_tid = args["tab_id"].as_u64();
        let (tx, rx) = mpsc::channel::<Result<_, String>>();
        crate::ipc::post_ui(move |b, _, cx| {
            if !b.settings.mcp_enabled {
                let _ = tx.send(Err("MCP server is turned off in Settings › AI & Agent.".into()));
                return;
            }
            let tid = want_tid.unwrap_or_else(|| b.active());
            let Some(t) = b.tab(tid) else {
                let _ = tx.send(Err("Tab not found.".into()));
                return;
            };
            if !is_tab_visible_to_agent(t.private, &t.url) {
                let _ = tx.send(Err("Refused: protected or private tab.".into()));
                return;
            }
            let (url, title) = (t.url.clone(), t.title.clone());
            set_banner(b, "Captured screenshot");
            cx.notify();
            crate::native::picture(b, tid, move |drawn| drop(tx.send(drawn.map(|d| (d, url, title)))));
        });
        let ((w, h, rgba), url, title) = rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "Timed out waiting for the page's picture".to_string())??;
        let dir = store::home().join("agent-shots");
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create agent-shots dir: {e}"))?;
        let path = dir.join(format!("shot-{}.png", store::now()));
        image::save_buffer(&path, &rgba, w, h, image::ColorType::Rgba8).map_err(|e| format!("Cannot save the screenshot: {e}"))?;
        return Ok(json!({ "path": path.to_string_lossy(), "url": url, "title": title, "width": w, "height": h }));
    }

    if name == "browser_run" {
        let start = Instant::now();
        let cap = Duration::from_millis(timeout_ms.min(30_000));
        let Some(steps) = args["steps"].as_array() else {
            return Err("browser_run requires a `steps` array.".into());
        };
        if steps.len() > 25 {
            return Err("browser_run accepts at most 25 steps per call.".into());
        }
        let mut last_tab_id: Option<u64> = None;
        let mut out_steps = Vec::with_capacity(steps.len());
        let mut all_ok = true;
        for (idx, step) in steps.iter().enumerate() {
            if start.elapsed() >= cap {
                all_ok = false;
                out_steps.push(json!({ "step": idx, "ok": false, "error": "browser_run timeout reached" }));
                break;
            }
            let tool = step["tool"].as_str().unwrap_or("");
            if tool == "browser_run" {
                all_ok = false;
                out_steps.push(json!({ "step": idx, "tool": tool, "ok": false, "error": "Nested browser_run is not allowed." }));
                break;
            }
            let mut sargs = step.get("args").cloned().unwrap_or_else(|| json!({}));
            if let Some(obj) = sargs.as_object_mut() {
                if obj.get("tab_id").and_then(Value::as_str) == Some("$last_tab_id") {
                    if let Some(tid) = last_tab_id {
                        obj.insert("tab_id".into(), json!(tid));
                    }
                }
            }
            match run_single_tool(tool, &sargs) {
                Ok(res) => {
                    if tool == "browser_tab_open" {
                        last_tab_id = res["tab_id"].as_u64();
                    }
                    out_steps.push(json!({ "step": idx, "tool": tool, "ok": true, "result": res }));
                }
                Err(e) => {
                    all_ok = false;
                    out_steps.push(json!({ "step": idx, "tool": tool, "ok": false, "error": e }));
                    break;
                }
            }
        }
        return Ok(json!({ "ok": all_ok, "steps": out_steps, "elapsed_ms": start.elapsed().as_millis() as u64 }));
    }

    let (tx, rx) = mpsc::channel::<Result<Value, String>>();

    if name == "browser_wait" {
        let text = args["text"].as_str().unwrap_or("").to_string();
        let selector = args["selector"].as_str().unwrap_or("").to_string();
        let want_tid = args["tab_id"].as_u64();
        let (ttx, trx) = mpsc::channel::<Result<u64, String>>();
        crate::ipc::post_ui(move |b, _, _| {
            if !b.settings.mcp_enabled {
                let _ = ttx.send(Err("MCP server is turned off in Settings › AI & Agent.".into()));
                return;
            }
            let tid = want_tid.unwrap_or_else(|| b.active());
            let Some(t) = b.tab(tid) else {
                let _ = ttx.send(Err("Tab not found.".into()));
                return;
            };
            if !is_tab_visible_to_agent(t.private, &t.url) {
                let _ = ttx.send(Err("Refused: protected or private tab.".into()));
                return;
            }
            set_banner(b, "Waiting on page condition");
            let _ = ttx.send(Ok(tid));
        });
        let tid = trx.recv_timeout(Duration::from_secs(5)).map_err(|_| "Timed out waiting for browser response".to_string())??;
        let (matched, url, title, elapsed_ms) = wait_for_tab_settle(tid, 0, &text, &selector, timeout_ms);
        return Ok(json!({ "matched": matched, "tab_id": tid, "url": url, "title": title, "elapsed_ms": elapsed_ms }));
    }

    let is_open_or_nav = name == "browser_tab_open" || name == "browser_tab_navigate";
    let settle = args["settle"].as_bool().unwrap_or(true);
    let name_owned = name.to_string();
    let args_owned = args.clone();

    crate::ipc::post_ui(move |b, w, cx| {
        if !b.settings.mcp_enabled {
            let _ = tx.send(Err("MCP server is turned off in Settings › AI & Agent.".into()));
            return;
        }
        match name_owned.as_str() {
            "browser_name_session" => {
                let sname = args_owned["name"].as_str().unwrap_or("").trim().chars().take(40).collect::<String>();
                if sname.is_empty() {
                    let _ = tx.send(Err("Session name cannot be empty.".into()));
                    return;
                }
                let cli = args_owned["client"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(|s| s.chars().take(32).collect::<String>());
                let sum = args_owned["summary"].as_str().unwrap_or("").trim().chars().take(160).collect::<String>();
                let sess = update_session(|s| {
                    s.session_name = sname.clone();
                    if let Some(c) = cli {
                        s.client = c;
                    }
                    if !sum.is_empty() {
                        s.summary = sum.clone();
                    }
                });
                if let Some(gid) = sess.group_id {
                    if let Some(gr) = b.cur_mut().groups.iter_mut().find(|g| g.id == gid) {
                        gr.name = sess.group_label();
                    }
                }
                set_banner(b, format!("Session: {}", sess.group_label()));
                cx.notify();
                let _ = tx.send(Ok(json!({ "group": sess.group_label(), "client": sess.client, "session": sess.session_name })));
            }
            "browser_tabs_list" => {
                let active_id = b.active();
                let list: Vec<Value> = b
                    .cur()
                    .tabs
                    .iter()
                    .filter(|t| is_tab_visible_to_agent(t.private, &t.url))
                    .map(|t| {
                        let gname = if t.group == 0 {
                            String::new()
                        } else {
                            b.cur().groups.iter().find(|g| g.id == t.group).map(|g| g.name.clone()).unwrap_or_default()
                        };
                        json!({
                            "id": t.id,
                            "title": t.title,
                            "url": t.url,
                            "pinned": t.pinned,
                            "active": t.id == active_id,
                            "background": t.id != active_id,
                            "group": gname,
                            "agent_owned": t.agent_owned,
                            "human_took_over": t.human_took_over,
                            "loads": t.loads
                        })
                    })
                    .collect();
                let _ = tx.send(Ok(json!({ "tabs": list })));
            }
            "browser_tab_open" => {
                let url = args_owned["url"].as_str().unwrap_or("").trim().to_string();
                if !is_url_allowed(&url) {
                    let _ = tx.send(Err("Only http:// and https:// URLs are allowed.".into()));
                    return;
                }
                let background = args_owned["background"].as_bool().unwrap_or(true);
                let sess = current_session();
                let tid = b.new_tab("", false, None);
                if let Some(t) = b.tab_mut(tid) {
                    t.agent_owned = true;
                }
                let _gid = ensure_agent_group(b, tid, &sess);
                if background {
                    b.load_background(tid, &url, w, cx);
                } else {
                    b.load(tid, &url, w, cx);
                }
                set_banner(b, on_site("Opened {site}", &url));
                cx.notify();
                let _ = tx.send(Ok(json!({
                    "tab_id": tid,
                    "url": url,
                    "background": background,
                    "group": sess.group_label(),
                    "min_loads": 1
                })));
            }
            "browser_tab_navigate" => {
                let tid = args_owned["tab_id"].as_u64().unwrap_or_else(|| b.active());
                let url = args_owned["url"].as_str().unwrap_or("").trim().to_string();
                let background = args_owned["background"].as_bool().unwrap_or(true);
                let force = args_owned["force"].as_bool().unwrap_or(false);
                if !is_url_allowed(&url) {
                    let _ = tx.send(Err("Only http:// and https:// URLs are allowed.".into()));
                    return;
                }
                let Some(t) = b.tab(tid) else {
                    let _ = tx.send(Err("Tab not found.".into()));
                    return;
                };
                if !is_tab_visible_to_agent(t.private, &t.url) {
                    let _ = tx.send(Err("Refused: protected or private tab.".into()));
                    return;
                }
                if t.human_took_over && !force {
                    let _ = tx.send(Err("User took over this tab. Check with the user before acting on it again (or pass force=true).".into()));
                    return;
                }
                let next_loads = t.loads.saturating_add(1);
                if background {
                    b.load_background(tid, &url, w, cx);
                } else {
                    b.load(tid, &url, w, cx);
                }
                set_banner(b, if background { format!("Bg navigate {url}") } else { format!("Navigated to {url}") });
                cx.notify();
                let _ = tx.send(Ok(json!({ "ok": true, "tab_id": tid, "url": url, "background": background, "min_loads": next_loads })));
            }
            "browser_tab_close" => {
                let tid = args_owned["tab_id"].as_u64().unwrap_or(0);
                let Some(t) = b.tab(tid) else {
                    let _ = tx.send(Err("Tab not found.".into()));
                    return;
                };
                if !is_tab_visible_to_agent(t.private, &t.url) {
                    let _ = tx.send(Err("Refused: protected or private tab.".into()));
                    return;
                }
                // The tab that comes forward was brought by the agent, not by the person: it is not theirs yet.
                let agents: Vec<u64> = b.tabs_all().filter(|t| t.agent_owned && !t.human_took_over).map(|t| t.id).collect();
                b.close(tid, w, cx);
                for id in agents {
                    if let Some(t) = b.tab_mut(id) {
                        t.human_took_over = false;
                    }
                }
                set_banner(b, tr("Closed a tab"));
                cx.notify();
                let _ = tx.send(Ok(json!({ "ok": true })));
            }
            "browser_page_text" | "browser_page_outline" | "browser_snapshot" | "browser_read" | "browser_grep" => {
                let tid = args_owned["tab_id"].as_u64().unwrap_or_else(|| b.active());
                let Some(t) = b.tab(tid) else {
                    let _ = tx.send(Err("Tab not found.".into()));
                    return;
                };
                if !is_tab_visible_to_agent(t.private, &t.url) {
                    let _ = tx.send(Err("Refused: protected or private tab.".into()));
                    return;
                }
                let expr = match name_owned.as_str() {
                    "browser_page_text" => "window.__searchAgentText ? window.__searchAgentText() : JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})".into(),
                    "browser_page_outline" => "window.__searchAgentOutline ? window.__searchAgentOutline() : JSON.stringify({elements:[]})".into(),
                    "browser_snapshot" => "window.__searchAgentSnapshot ? window.__searchAgentSnapshot() : JSON.stringify({tree:[]})".into(),
                    "browser_read" => {
                        let mc = args_owned["max_chars"].as_u64().unwrap_or(24_000).clamp(500, 100_000);
                        format!("window.__searchAgentRead ? window.__searchAgentRead({mc}) : JSON.stringify({{markdown:''}})")
                    }
                    _ => {
                        let pat = serde_json::to_string(args_owned["pattern"].as_str().unwrap_or("")).unwrap_or_else(|_| "\"\"".into());
                        let ic = args_owned["ignore_case"].as_bool().unwrap_or(true);
                        let mm = args_owned["max_matches"].as_u64().unwrap_or(40).clamp(1, 200);
                        format!("window.__searchAgentGrep ? window.__searchAgentGrep({pat},{ic},{mm}) : JSON.stringify({{matches:[],total:0}})")
                    }
                };
                set_banner(b, match name_owned.as_str() {
                    "browser_snapshot" => "Snapshotting page",
                    "browser_read" => "Reading Markdown",
                    "browser_grep" => "Searching page text",
                    "browser_page_outline" => "Inspecting page outline",
                    _ => "Reading page text",
                });
                cx.notify();
                let tx2 = tx.clone();
                crate::web::eval_json(b, tid, &expr, cx, move |res| {
                    let _ = tx2.send(res.map(|s| json!({ "untrusted_page_data": s })));
                });
            }
            "browser_act" => {
                if !b.settings.mcp_allow_interact {
                    let _ = tx.send(Err("Page interaction is off. Enable 'Allow page clicks and typing' in Settings › AI & Agent.".into()));
                    return;
                }
                let tid = args_owned["tab_id"].as_u64().unwrap_or_else(|| b.active());
                let force = args_owned["force"].as_bool().unwrap_or(false);
                let Some(t) = b.tab(tid) else {
                    let _ = tx.send(Err("Tab not found.".into()));
                    return;
                };
                if !is_tab_visible_to_agent(t.private, &t.url) {
                    let _ = tx.send(Err("Refused: protected or private tab.".into()));
                    return;
                }
                if t.human_took_over && !force {
                    let _ = tx.send(Err("User took over this tab. Check with the user before acting on it again (or pass force=true).".into()));
                    return;
                }
                let op = args_owned["op"].as_str().unwrap_or("");
                let rref = args_owned["ref"].as_str().unwrap_or("");
                let val = if op == "press" {
                    args_owned["key"].as_str().or_else(|| args_owned["value"].as_str()).unwrap_or("Enter")
                } else {
                    args_owned["value"].as_str().unwrap_or("")
                };
                let extra = json!({
                    "diff": args_owned["diff"].as_str().unwrap_or("summary"),
                    "fields": args_owned.get("fields").cloned().unwrap_or(Value::Null),
                });
                let op_j = serde_json::to_string(op).unwrap_or_else(|_| "\"\"".into());
                let ref_j = serde_json::to_string(rref).unwrap_or_else(|_| "\"\"".into());
                let val_j = serde_json::to_string(val).unwrap_or_else(|_| "\"\"".into());
                let extra_j = serde_json::to_string(&extra).unwrap_or_else(|_| "{}".into());
                let expr = format!(
                    "window.__searchAgentAct ? window.__searchAgentAct({op_j},{ref_j},{val_j},{extra_j}) : JSON.stringify({{ok:false,error:'agent helper unavailable'}})"
                );
                let did = match op {
                    "click" | "select" => "Clicked on {site}",
                    "scroll" => "Scrolled {site}",
                    _ => "Typed on {site}",
                };
                let at = b.tab(tid).map(|t| t.url.clone()).unwrap_or_default();
                set_banner(b, on_site(did, &at));
                cx.notify();
                let tx2 = tx.clone();
                crate::web::eval_json(b, tid, &expr, cx, move |res| {
                    let _ = tx2.send(res.map(|s| json!({ "result": s })));
                });
            }
            other => {
                let _ = tx.send(Err(format!("Unknown tool: {other}")));
            }
        }
    });

    let mut val = rx.recv_timeout(Duration::from_secs(12)).map_err(|_| "Timed out waiting for browser response".to_string())??;
    if is_open_or_nav && settle {
        let tid = val["tab_id"].as_u64().unwrap_or(0);
        let min_loads = val["min_loads"].as_u64().unwrap_or(1) as u32;
        let (settled, url, title, elapsed_ms) = wait_for_tab_settle(tid, min_loads, "", "", timeout_ms);
        if let Some(obj) = val.as_object_mut() {
            obj.remove("min_loads");
            obj.insert("settled".into(), json!(settled));
            if !url.is_empty() {
                obj.insert("url".into(), json!(url));
            }
            if !title.is_empty() {
                obj.insert("title".into(), json!(title));
            }
            obj.insert("elapsed_ms".into(), json!(elapsed_ms));
        }
    } else if let Some(obj) = val.as_object_mut() {
        obj.remove("min_loads");
    }
    Ok(val)
}

pub fn handle_rpc(req: &Value, live: bool) -> Option<Value> {
    let method = req["method"].as_str().unwrap_or("");
    let id = req.get("id").cloned();
    match method {
        "notifications/initialized" | "initialized" => None,
        "initialize" => {
            if let Some(cname) = req["params"]["clientInfo"]["name"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                let cname = cname.chars().take(32).collect::<String>();
                update_session(|s| s.client = cname);
            }
            Some(mcp_ok(
                id.unwrap_or(Value::Null),
                json!({
                    // The client's own version where this server speaks it: they differ in nothing it uses.
                    "protocolVersion": req["params"]["protocolVersion"].as_str().filter(|v| matches!(*v, "2025-03-26" | "2025-06-18")).unwrap_or("2024-11-05"),
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "antarjala", "version": env!("CARGO_PKG_VERSION") }
                }),
            ))
        }
        "ping" => Some(mcp_ok(id.unwrap_or(Value::Null), json!({}))),
        "tools/list" => Some(mcp_ok(id.unwrap_or(Value::Null), tools_list())),
        "tools/call" => {
            let id_v = id.unwrap_or(Value::Null);
            let name = req["params"]["name"].as_str().unwrap_or("");
            let args = &req["params"]["arguments"];
            if let Some(cname) = req["params"]["_client"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
                called_by(cname.chars().take(32).collect());
            }
            if !live {
                return Some(mcp_ok(id_v, tool_text("Antarjāla desktop window is not running.".into(), true)));
            }
            match run_single_tool(name, args) {
                Ok(val) => Some(mcp_ok(id_v, tool_text(val.to_string(), false))),
                Err(e) => Some(mcp_ok(id_v, tool_text(e, true))),
            }
        }
        other => Some(mcp_error(id.unwrap_or(Value::Null), -32601, &format!("Method not found: {other}"))),
    }
}

/// Where programs that connect by address find the server, and the key they must send.
static HTTP: Mutex<Option<(u16, String)>> = Mutex::new(None);

pub fn http_address() -> Option<String> {
    HTTP.lock().ok()?.as_ref().map(|(port, _)| format!("http://127.0.0.1:{port}/mcp"))
}

/// What such a program is given to connect with.
pub fn http_config() -> Option<String> {
    let (port, key) = HTTP.lock().ok()?.clone()?;
    serde_json::to_string_pretty(&json!({ "mcpServers": { "antarjala": {
        "type": "http",
        "url": format!("http://127.0.0.1:{port}/mcp"),
        "headers": { "Authorization": format!("Bearer {key}") }
    } } }))
    .ok()
}

/// The same server at an address on this computer. The port and the key stay from one start to the next, so a
/// program's settings keep working.
fn start_http() {
    const KEPT: &str = "mcp.http";
    let Ok(mut at) = HTTP.lock() else { return };
    if at.is_some() {
        return;
    }
    let kept = std::fs::read_to_string(store::home().join(KEPT)).unwrap_or_default();
    let (port, key) = kept.trim().split_once(':').unwrap_or_default();
    let port: u16 = port.parse().unwrap_or(0);
    let key = if key.len() == 64 { key.to_string() } else { antarjala_core::crypto::random_bytes(32).iter().map(|b| format!("{b:02x}")).collect() };
    let Ok(listener) = std::net::TcpListener::bind(("127.0.0.1", port)).or_else(|_| std::net::TcpListener::bind("127.0.0.1:0")) else {
        return;
    };
    let Ok(port) = listener.local_addr().map(|a| a.port()) else { return };
    let line = format!("{port}:{key}");
    if line != kept.trim() && store::save_private(KEPT, line.as_bytes()).is_err() {
        return;
    }
    *at = Some((port, key.clone()));
    serve_http(listener, port, key, || store::load_settings().mcp_enabled);
}

fn serve_http(listener: std::net::TcpListener, port: u16, key: String, on: fn() -> bool) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let key = key.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let (status, more, body) = http_answer(&mut stream, port, &key, on);
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n{more}\r\n{body}",
                    body.len()
                );
                // What a refused request still had to say is read first: hung up on, the program would see the
                // connection break and not the answer.
                let _ = stream.shutdown(std::net::Shutdown::Write);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let _ = std::io::copy(&mut std::io::Read::take(&mut stream, 8 << 20), &mut std::io::sink());
            });
        }
    });
}

/// One request of MCP's "streamable HTTP": a message posted, its answer returned. Status, more headers, body.
fn http_answer(stream: &mut std::net::TcpStream, port: u16, key: &str, on: fn() -> bool) -> (&'static str, String, String) {
    use std::io::Read;
    let no = |status: &'static str| (status, String::new(), String::new());
    let mut reader = BufReader::new(stream);
    let mut head = String::new();
    // A head that never ends isn't read for ever.
    while !head.ends_with("\r\n\r\n") {
        if head.len() > 16_384 || (&mut reader).take(16_385).read_line(&mut head).map_or(true, |n| n == 0) {
            return no("400 Bad Request");
        }
    }
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("").to_string();
    let heads: Vec<(String, String)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect();
    let head = |k: &str| heads.iter().find(|h| h.0 == k).map(|h| h.1.as_str());
    // Only a web page sends an Origin, and only one that had its own name point here asks for another host.
    let here = [format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if head("origin").is_some() || !head("host").is_some_and(|h| here.iter().any(|x| x == h)) {
        return no("403 Forbidden");
    }
    let given = head("authorization").and_then(|a| a.strip_prefix("Bearer ")).unwrap_or("");
    // Every byte is looked at, so the time it takes tells nothing about the key.
    if given.len() != key.len() || given.bytes().zip(key.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) != 0 {
        return ("401 Unauthorized", "WWW-Authenticate: Bearer\r\n".into(), String::new());
    }
    if !on() {
        return no("503 Service Unavailable");
    }
    let mut words = first.split(' ');
    match (words.next(), words.next()) {
        (Some("POST"), Some("/mcp")) => {}
        (_, Some("/mcp")) => return ("405 Method Not Allowed", "Allow: POST\r\n".into(), String::new()),
        _ => return no("404 Not Found"),
    }
    let Some(len) = head("content-length").and_then(|n| n.parse::<usize>().ok()) else { return no("411 Length Required") };
    if len > 4 << 20 {
        return no("413 Content Too Large");
    }
    let mut body = vec![0; len];
    if reader.read_exact(&mut body).is_err() {
        return no("400 Bad Request");
    }
    let Ok(mut req) = serde_json::from_slice::<Value>(&body) else {
        return ("400 Bad Request", String::new(), mcp_error(Value::Null, -32700, "Parse error").to_string());
    };
    // Several programs can be connected at once: each is known by the session it was given.
    static CLIENTS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
    let mut more = String::new();
    if req["method"] == "initialize" {
        let id: String = antarjala_core::crypto::random_bytes(16).iter().map(|b| format!("{b:02x}")).collect();
        more = format!("Mcp-Session-Id: {id}\r\n");
        if let Ok(mut c) = CLIENTS.lock() {
            if c.len() >= 64 {
                c.remove(0);
            }
            c.push((id, req["params"]["clientInfo"]["name"].as_str().unwrap_or("").to_string()));
        }
    } else if let Some(id) = head("mcp-session-id") {
        // Not one of these (the browser was started again): the client begins a new one, as MCP has it.
        let Some(name) = CLIENTS.lock().ok().and_then(|c| c.iter().find(|x| x.0 == id).map(|x| x.1.clone())) else { return no("404 Not Found") };
        if let Some(p) = req.get_mut("params").and_then(Value::as_object_mut) {
            p.insert("_client".into(), json!(name));
        }
    }
    match handle_rpc(&req, true).filter(|_| req.get("id").is_some()) {
        Some(answer) => ("200 OK", more, answer.to_string()),
        None => no("202 Accepted"),
    }
}

#[cfg(unix)]
fn sock_path() -> std::path::PathBuf {
    store::socket("mcp.sock")
}

#[cfg(unix)]
pub fn start_live_server() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    start_http();
    if std::env::var_os("SEARCH_TEST").is_some() {
        return;
    }
    let path = sock_path();
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(e) => return eprintln!("antarjala: could not open mcp.sock: {e}"),
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let Ok(clone) = stream.try_clone() else { return };
                let mut reader = BufReader::new(clone);
                let mut out = stream;
                let mut line = String::new();
                while reader.read_line(&mut line).ok().filter(|&n| n > 0).is_some() {
                    if let Ok(req) = serde_json::from_str::<Value>(&line) {
                        if let Some(resp) = handle_rpc(&req, true) {
                            let _ = writeln!(out, "{resp}");
                            let _ = out.flush();
                        }
                    }
                    line.clear();
                }
            });
        }
    });
}

#[cfg(unix)]
pub fn run_stdio_bridge() {
    use std::os::unix::net::UnixStream;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(mut req) = serde_json::from_str::<Value>(&line) else {
            let _ = writeln!(out, "{}", mcp_error(Value::Null, -32700, "Parse error"));
            let _ = out.flush();
            continue;
        };
        let method = req["method"].as_str().unwrap_or("");
        if matches!(method, "initialize" | "notifications/initialized" | "initialized" | "tools/list") {
            if let Some(resp) = handle_rpc(&req, false) {
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
            }
            continue;
        }
        // Forward client name learned during `initialize` so the browser shows `<client>/<session>`.
        let cli = current_session().client;
        if let Some(params) = req.get_mut("params").and_then(Value::as_object_mut) {
            if !params.contains_key("_client") && cli != "MCP Agent" {
                params.insert("_client".into(), json!(cli));
            }
        }
        let payload = serde_json::to_string(&req).unwrap_or(line);
        match UnixStream::connect(sock_path()) {
            Ok(mut sock) => {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(30)));
                if writeln!(sock, "{payload}").is_ok() {
                    let mut reply = String::new();
                    if BufReader::new(sock).read_line(&mut reply).is_ok() && !reply.trim().is_empty() {
                        let _ = write!(out, "{reply}");
                        let _ = out.flush();
                        continue;
                    }
                }
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                let _ = writeln!(out, "{}", mcp_ok(id, tool_text("Could not reach running Antarjāla browser.".into(), true)));
                let _ = out.flush();
            }
            Err(_) => {
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                let _ = writeln!(out, "{}", mcp_ok(id, tool_text("Antarjāla is not running or MCP is disabled in Settings › AI & Agent.".into(), true)));
                let _ = out.flush();
            }
        }
    }
}

#[cfg(not(unix))]
fn port_file() -> std::path::PathBuf {
    store::home().join("mcp.port")
}

#[cfg(not(unix))]
pub fn start_live_server() {
    start_http();
    if std::env::var_os("SEARCH_TEST").is_some() {
        return;
    }
    let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") else {
        return;
    };
    let Ok(addr) = listener.local_addr() else {
        return;
    };
    let token: String = antarjala_core::crypto::random_bytes(16).iter().map(|b| format!("{b:02x}")).collect();
    let _ = store::save_private("mcp.port", format!("{}:{token}", addr.port()).as_bytes());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let token = token.clone();
            std::thread::spawn(move || {
                let Ok(clone) = stream.try_clone() else { return };
                let mut reader = BufReader::new(clone);
                let mut out = stream;
                let mut line = String::new();
                while reader.read_line(&mut line).ok().filter(|&n| n > 0).is_some() {
                    if let Ok(env) = serde_json::from_str::<Value>(&line) {
                        if env["token"].as_str() == Some(token.as_str()) {
                            if let Some(resp) = handle_rpc(&env["rpc"], true) {
                                let _ = writeln!(out, "{resp}");
                                let _ = out.flush();
                            }
                        }
                    }
                    line.clear();
                }
            });
        }
    });
}

#[cfg(not(unix))]
pub fn run_stdio_bridge() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines().map_while(Result::ok) {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(mut req) = serde_json::from_str::<Value>(&line) else {
            let _ = writeln!(out, "{}", mcp_error(Value::Null, -32700, "Parse error"));
            let _ = out.flush();
            continue;
        };
        let method = req["method"].as_str().unwrap_or("");
        if matches!(method, "initialize" | "notifications/initialized" | "initialized" | "tools/list") {
            if let Some(resp) = handle_rpc(&req, false) {
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
            }
            continue;
        }
        let cli = current_session().client;
        if let Some(params) = req.get_mut("params").and_then(Value::as_object_mut) {
            if !params.contains_key("_client") && cli != "MCP Agent" {
                params.insert("_client".into(), json!(cli));
            }
        }
        let Ok(text) = std::fs::read_to_string(port_file()) else {
            let id = req.get("id").cloned().unwrap_or(Value::Null);
            let _ = writeln!(out, "{}", mcp_ok(id, tool_text("Antarjāla is not running or MCP is disabled in Settings › AI & Agent.".into(), true)));
            let _ = out.flush();
            continue;
        };
        let mut parts = text.trim().split(':');
        let (Some(port), Some(token)) = (parts.next(), parts.next()) else { continue };
        match std::net::TcpStream::connect(format!("127.0.0.1:{port}")) {
            Ok(mut sock) => {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(30)));
                let env = json!({ "token": token, "rpc": req });
                if writeln!(sock, "{env}").is_ok() {
                    let mut reply = String::new();
                    if BufReader::new(sock).read_line(&mut reply).is_ok() && !reply.trim().is_empty() {
                        let _ = write!(out, "{reply}");
                        let _ = out.flush();
                        continue;
                    }
                }
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                let _ = writeln!(out, "{}", mcp_ok(id, tool_text("Could not reach running Antarjāla browser.".into(), true)));
                let _ = out.flush();
            }
            Err(_) => {
                let id = req.get("id").cloned().unwrap_or(Value::Null);
                let _ = writeln!(out, "{}", mcp_ok(id, tool_text("Antarjāla is not running or MCP is disabled in Settings › AI & Agent.".into(), true)));
                let _ = out.flush();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_answers_only_programs_with_the_key() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let key = "k".repeat(64);
        serve_http(listener, port, key.clone(), || true);
        let ask = |line: &str, host: &str, heads: &str, body: &str| {
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(s, "{line} HTTP/1.1\r\nHost: {host}\r\n{heads}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            let mut all = String::new();
            s.read_to_string(&mut all).unwrap();
            all
        };
        let (host, good) = (format!("127.0.0.1:{port}"), format!("Authorization: Bearer {key}\r\n"));
        let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
        let code = |r: &str| r[9..12].to_string();
        assert_eq!(code(&ask("POST /mcp", &host, "", list)), "401");
        assert_eq!(code(&ask("POST /mcp", &host, &good.replace("kk\r", "kx\r"), list)), "401");
        assert_eq!(code(&ask("POST /mcp", "evil.example", &good, list)), "403");
        assert_eq!(code(&ask("POST /mcp", &host, &format!("{good}Origin: https://evil.example\r\n"), list)), "403");
        assert_eq!(code(&ask("GET /mcp", &host, &good, "")), "405");
        assert_eq!(code(&ask("POST /", &host, &good, list)), "404");
        assert_eq!(code(&ask("POST /mcp", &host, &good, "{")), "400");
        let begun = ask("POST /mcp", &host, &good, r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","clientInfo":{"name":"t"}}}"#);
        assert!(code(&begun) == "200" && begun.contains("2025-06-18"), "{begun}");
        let id = begun.split("Mcp-Session-Id: ").nth(1).unwrap().split("\r\n").next().unwrap();
        let with = format!("{good}Mcp-Session-Id: {id}\r\n");
        assert_eq!(code(&ask("POST /mcp", &host, &with, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#)), "202");
        assert!(ask("POST /mcp", &host, &with, list).contains("browser_snapshot"));
        assert_eq!(code(&ask("POST /mcp", &host, &format!("{good}Mcp-Session-Id: gone\r\n"), list)), "404");
    }

    #[test]
    fn mcp_initialize_list_and_secret_firewall() {
        let init = handle_rpc(
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"clientInfo":{"name":"antigravity"}}}),
            false,
        )
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "antarjala");

        let list = handle_rpc(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), false).unwrap();
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 15);
        let open_tool = tools.iter().find(|t| t["name"] == "browser_tab_open").unwrap();
        assert_eq!(open_tool["inputSchema"]["properties"]["background"]["default"], true);
        assert!(tools.iter().any(|t| t["name"] == "browser_name_session"));
        assert!(tools.iter().any(|t| t["name"] == "browser_snapshot"));
        assert!(tools.iter().any(|t| t["name"] == "browser_read"));
        assert!(tools.iter().any(|t| t["name"] == "browser_grep"));
        assert!(tools.iter().any(|t| t["name"] == "browser_wait"));
        assert!(tools.iter().any(|t| t["name"] == "browser_run"));
        assert!(tools.iter().any(|t| t["name"] == "browser_download"));
        assert!(tools.iter().any(|t| t["name"] == "browser_screenshot"));
        assert_eq!(sanitize_download_name("https://example.com/a/b/../../evil.pdf?tok=1", ""), "evil.pdf");

        let sess = update_session(|s| {
            s.client = "antigravity".into();
            s.session_name = "Research".into();
        });
        assert_eq!(sess.group_label(), "antigravity/Research");
        called_by("some-host".into());
        update_session(|s| s.client = "claude".into());
        called_by("some-host".into());
        assert_eq!(current_session().group_label(), "claude/Research", "the name it asked for stays");
        called_by("cursor".into());
        assert_eq!(current_session().group_label(), "cursor/Research");

        assert!(is_url_allowed("https://example.com"));
        assert!(!is_url_allowed("file:///etc/passwd"));
        assert!(!is_url_allowed("javascript:alert(1)"));
        assert!(!is_url_allowed("search://settings"));

        assert!(is_tab_visible_to_agent(false, "https://example.com"));
        assert!(!is_tab_visible_to_agent(true, "https://example.com"));
        assert!(!is_tab_visible_to_agent(false, "search://settings"));
        assert!(!is_tab_visible_to_agent(false, "chrome-extension://abc/popup.html"));
    }
}
