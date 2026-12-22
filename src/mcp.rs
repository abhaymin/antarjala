// Built-in JSON-RPC 2.0 MCP Server for Antarjāla (`antarjala --mcp`).
// Off by default (`settings.mcp_enabled == false`). Every agent action is visible inside
// a dedicated "Agent" tab group with a Stop banner, and private tabs, Settings, vault data,
// and password inputs are strictly firewalled at the engine boundary.

#[cfg(unix)]
use crate::store;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
#[cfg(unix)]
use std::io::BufReader;
use std::sync::mpsc;
use std::time::Duration;

#[derive(Clone, Debug)]
pub struct AgentBanner {
    pub client: String,
    pub last_action: String,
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
                "name": "browser_tabs_list",
                "description": "List open non-private browser tabs (private tabs, Settings, and extension pages are excluded).",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "browser_tab_open",
                "description": "Open an http(s) URL in a visible tab inside the Agent tab group.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "url": { "type": "string" } },
                    "required": ["url"]
                }
            },
            {
                "name": "browser_tab_navigate",
                "description": "Navigate a non-private tab to an http(s) URL.",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" }, "url": { "type": "string" } },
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
                "name": "browser_page_text",
                "description": "Read clean visible text of a non-private tab (tagged as untrusted page content).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" } }
                }
            },
            {
                "name": "browser_page_outline",
                "description": "Return interactive elements with ref IDs (password and payment inputs excluded).",
                "inputSchema": {
                    "type": "object",
                    "properties": { "tab_id": { "type": "integer" } }
                }
            },
            {
                "name": "browser_act",
                "description": "Click, type, or scroll on a non-private page using ref IDs (requires mcp_allow_interact).",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "tab_id": { "type": "integer" },
                        "op": { "type": "string", "enum": ["click", "type", "scroll"] },
                        "ref": { "type": "string" },
                        "value": { "type": "string" }
                    },
                    "required": ["op"]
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

pub fn handle_rpc(req: &Value, live: bool) -> Option<Value> {
    let method = req["method"].as_str().unwrap_or("");
    let id = req.get("id").cloned();
    match method {
        "notifications/initialized" | "initialized" => None,
        "initialize" => Some(mcp_ok(
            id.unwrap_or(Value::Null),
            json!({
                "protocolVersion": "2024-11-05",
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "antarjala", "version": env!("CARGO_PKG_VERSION") }
            }),
        )),
        "tools/list" => Some(mcp_ok(id.unwrap_or(Value::Null), tools_list())),
        "tools/call" => {
            let id_v = id.unwrap_or(Value::Null);
            let name = req["params"]["name"].as_str().unwrap_or("").to_string();
            let args = req["params"]["arguments"].clone();
            if !live {
                return Some(mcp_ok(id_v, tool_text("Antarjāla desktop window is not running.".into(), true)));
            }
            let (tx, rx) = mpsc::channel::<Result<Value, String>>();
            crate::ipc::post_ui(move |b, w, cx| {
                if !b.settings.mcp_enabled {
                    let _ = tx.send(Err("MCP server is turned off in Settings › AI & Agent.".into()));
                    return;
                }
                match name.as_str() {
                    "browser_tabs_list" => {
                        let list: Vec<Value> = b
                            .cur()
                            .tabs
                            .iter()
                            .filter(|t| is_tab_visible_to_agent(t.private, &t.url))
                            .map(|t| json!({ "id": t.id, "title": t.title, "url": t.url, "pinned": t.pinned, "active": t.id == b.active() }))
                            .collect();
                        let _ = tx.send(Ok(json!({ "tabs": list })));
                    }
                    "browser_tab_open" => {
                        let url = args["url"].as_str().unwrap_or("").trim().to_string();
                        if !is_url_allowed(&url) {
                            let _ = tx.send(Err("Only http:// and https:// URLs are allowed.".into()));
                            return;
                        }
                        let tid = b.new_tab("", false, None);
                        // Place inside dedicated visible "Agent" group.
                        let gid = b.cur().groups.iter().find(|g| g.name == "Agent").map(|g| g.id);
                        let gid = match gid {
                            Some(g) => {
                                if let Some(t) = b.tab_mut(tid) { t.group = g; }
                                b.cur_mut().tidy();
                                g
                            }
                            None => {
                                let new_id = b.next;
                                b.next += 1;
                                if let Some(g) = b.cur_mut().new_group(tid, new_id) {
                                    if let Some(gr) = b.cur_mut().groups.iter_mut().find(|x| x.id == g) {
                                        gr.name = "Agent".into();
                                        gr.colour = 2;
                                    }
                                }
                                new_id
                            }
                        };
                        let _ = gid;
                        b.agent_active = Some(AgentBanner { client: "MCP Agent".into(), last_action: format!("Opened {url}") });
                        b.load(tid, &url, w, cx);
                        let _ = tx.send(Ok(json!({ "tab_id": tid, "url": url })));
                    }
                    "browser_tab_navigate" => {
                        let tid = args["tab_id"].as_u64().unwrap_or_else(|| b.active());
                        let url = args["url"].as_str().unwrap_or("").trim().to_string();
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
                        b.agent_active = Some(AgentBanner { client: "MCP Agent".into(), last_action: format!("Navigated to {url}") });
                        b.load(tid, &url, w, cx);
                        let _ = tx.send(Ok(json!({ "ok": true, "tab_id": tid, "url": url })));
                    }
                    "browser_tab_close" => {
                        let tid = args["tab_id"].as_u64().unwrap_or(0);
                        let Some(t) = b.tab(tid) else {
                            let _ = tx.send(Err("Tab not found.".into()));
                            return;
                        };
                        if !is_tab_visible_to_agent(t.private, &t.url) {
                            let _ = tx.send(Err("Refused: protected or private tab.".into()));
                            return;
                        }
                        b.close(tid, w, cx);
                        let _ = tx.send(Ok(json!({ "ok": true })));
                    }
                    "browser_page_text" | "browser_page_outline" => {
                        let tid = args["tab_id"].as_u64().unwrap_or_else(|| b.active());
                        let Some(t) = b.tab(tid) else {
                            let _ = tx.send(Err("Tab not found.".into()));
                            return;
                        };
                        if !is_tab_visible_to_agent(t.private, &t.url) {
                            let _ = tx.send(Err("Refused: protected or private tab.".into()));
                            return;
                        }
                        let expr = if name == "browser_page_text" {
                            "window.__searchAgentText ? window.__searchAgentText() : JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})"
                        } else {
                            "window.__searchAgentOutline ? window.__searchAgentOutline() : JSON.stringify({elements:[]})"
                        };
                        b.agent_active = Some(AgentBanner {
                            client: "MCP Agent".into(),
                            last_action: if name == "browser_page_text" { "Reading page text".into() } else { "Inspecting page outline".into() },
                        });
                        cx.notify();
                        let tx2 = tx.clone();
                        crate::web::eval_json(b, tid, expr, cx, move |res| {
                            let _ = tx2.send(res.map(|s| json!({ "untrusted_page_data": s })));
                        });
                    }
                    "browser_act" => {
                        if !b.settings.mcp_allow_interact {
                            let _ = tx.send(Err("Page interaction is off. Enable 'Allow page clicks and typing' in Settings › AI & Agent.".into()));
                            return;
                        }
                        let tid = args["tab_id"].as_u64().unwrap_or_else(|| b.active());
                        let Some(t) = b.tab(tid) else {
                            let _ = tx.send(Err("Tab not found.".into()));
                            return;
                        };
                        if !is_tab_visible_to_agent(t.private, &t.url) {
                            let _ = tx.send(Err("Refused: protected or private tab.".into()));
                            return;
                        }
                        let op = args["op"].as_str().unwrap_or("");
                        let rref = args["ref"].as_str().unwrap_or("");
                        let val = args["value"].as_str().unwrap_or("");
                        let op_j = serde_json::to_string(op).unwrap_or_else(|_| "\"\"".into());
                        let ref_j = serde_json::to_string(rref).unwrap_or_else(|_| "\"\"".into());
                        let val_j = serde_json::to_string(val).unwrap_or_else(|_| "\"\"".into());
                        let expr = format!("window.__searchAgentAct ? window.__searchAgentAct({op_j},{ref_j},{val_j}) : JSON.stringify({{ok:false,error:'agent helper unavailable'}})");
                        b.agent_active = Some(AgentBanner { client: "MCP Agent".into(), last_action: format!("Action: {op} {rref}") });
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
            match rx.recv_timeout(Duration::from_secs(12)) {
                Ok(Ok(val)) => Some(mcp_ok(id_v, tool_text(val.to_string(), false))),
                Ok(Err(e)) => Some(mcp_ok(id_v, tool_text(e, true))),
                Err(_) => Some(mcp_ok(id_v, tool_text("Timed out waiting for browser response".into(), true))),
            }
        }
        other => Some(mcp_error(id.unwrap_or(Value::Null), -32601, &format!("Method not found: {other}"))),
    }
}

#[cfg(unix)]
fn sock_path() -> std::path::PathBuf {
    store::home().join("mcp.sock")
}

#[cfg(unix)]
pub fn start_live_server() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    if std::env::var_os("SEARCH_TEST").is_some() {
        return;
    }
    let path = sock_path();
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    let Ok(listener) = UnixListener::bind(&path) else {
        return;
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
        let Ok(req) = serde_json::from_str::<Value>(&line) else {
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
        match UnixStream::connect(sock_path()) {
            Ok(mut sock) => {
                let _ = sock.set_read_timeout(Some(Duration::from_secs(15)));
                if writeln!(sock, "{line}").is_ok() {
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
pub fn start_live_server() {}

#[cfg(not(unix))]
pub fn run_stdio_bridge() {
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines().map_while(Result::ok) {
        if let Ok(req) = serde_json::from_str::<Value>(&line) {
            if let Some(resp) = handle_rpc(&req, false) {
                let _ = writeln!(out, "{resp}");
                let _ = out.flush();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mcp_initialize_list_and_secret_firewall() {
        let init = handle_rpc(&json!({"jsonrpc":"2.0","id":1,"method":"initialize"}), false).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "antarjala");

        let list = handle_rpc(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}), false).unwrap();
        assert!(list["result"]["tools"].as_array().unwrap().len() >= 7);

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
