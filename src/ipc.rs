// Single-instance IPC and thread-safe UI dispatch queue.
// Skipped when SEARCH_TEST is set so automated selftests stay isolated.

use crate::browser::Browser;
use crate::store;
use gpui_kit::{Context, Window};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

pub type UiJob = Box<dyn FnOnce(&mut Browser, &mut Window, &mut Context<Browser>) + Send>;

static QUEUE: OnceLock<(mpsc::Sender<UiJob>, Mutex<mpsc::Receiver<UiJob>>)> = OnceLock::new();

fn queue() -> &'static (mpsc::Sender<UiJob>, Mutex<mpsc::Receiver<UiJob>>) {
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        (tx, Mutex::new(rx))
    })
}

/// Posts a closure from any background thread to run on the GPUI window thread.
pub fn post_ui(job: impl FnOnce(&mut Browser, &mut Window, &mut Context<Browser>) + Send + 'static) {
    let _ = queue().0.send(Box::new(job));
}

/// Drains queued background UI jobs on the GPUI window thread.
pub fn drain_ui(b: &mut Browser, w: &mut Window, cx: &mut Context<Browser>) {
    let jobs: Vec<UiJob> = match queue().1.try_lock() {
        Ok(rx) => rx.try_iter().collect(),
        Err(_) => return,
    };
    for job in jobs {
        job(b, w, cx);
    }
}

#[derive(Serialize, Deserialize)]
struct IpcReq {
    op: String,
    #[serde(default)]
    urls: Vec<String>,
    #[serde(default)]
    token: String,
}

#[cfg(unix)]
fn sock_path() -> std::path::PathBuf {
    store::socket("instance.sock")
}

#[cfg(unix)]
pub fn try_handoff(urls: &[String]) -> bool {
    use std::os::unix::net::UnixStream;
    let Ok(mut stream) = UnixStream::connect(sock_path()) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let msg = serde_json::to_string(&IpcReq { op: "open".into(), urls: urls.to_vec(), token: String::new() }).unwrap_or_default();
    if writeln!(stream, "{msg}").is_err() {
        return false;
    }
    let mut line = String::new();
    let _ = BufReader::new(stream).read_line(&mut line);
    line.contains("\"ok\"")
}

#[cfg(unix)]
pub fn start_server() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;
    if std::env::var_os("SEARCH_TEST").is_some() {
        return;
    }
    let path = sock_path();
    let _ = std::fs::remove_file(&path);
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(e) => return eprintln!("antarjala: could not open instance.sock: {e}"),
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(match stream.try_clone() {
                Ok(s) => s,
                Err(_) => continue,
            });
            let mut line = String::new();
            if reader.read_line(&mut line).is_ok() {
                if let Ok(req) = serde_json::from_str::<IpcReq>(&line) {
                    if req.op == "open" {
                        let urls = req.urls;
                        post_ui(move |b, w, cx| {
                            w.activate_window();
                            let template = b.template();
                            for raw in urls {
                                if let Some(url) = crate::address::destination(&raw, &template, &b.settings.keywords) {
                                    let here = b.active();
                                    let blank = b.tab(here).map_or(false, |t| t.url.is_empty());
                                    let id = if blank { here } else { b.new_tab("", false, None) };
                                    b.load(id, &url, w, cx);
                                }
                            }
                            cx.notify();
                        });
                    }
                }
            }
            let mut out = stream;
            let _ = writeln!(out, r#"{{"ok":true}}"#);
        }
    });
}

#[cfg(not(unix))]
fn port_file() -> std::path::PathBuf {
    store::home().join("instance.port")
}

#[cfg(not(unix))]
pub fn try_handoff(urls: &[String]) -> bool {
    let Ok(text) = std::fs::read_to_string(port_file()) else {
        return false;
    };
    let mut parts = text.trim().split(':');
    let (Some(port), Some(token)) = (parts.next(), parts.next()) else {
        return false;
    };
    let Ok(mut stream) = std::net::TcpStream::connect(format!("127.0.0.1:{port}")) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let msg = serde_json::to_string(&IpcReq { op: "open".into(), urls: urls.to_vec(), token: token.into() }).unwrap_or_default();
    if writeln!(stream, "{msg}").is_err() {
        return false;
    }
    let mut line = String::new();
    let _ = BufReader::new(stream).read_line(&mut line);
    line.contains("\"ok\"")
}

#[cfg(not(unix))]
pub fn start_server() {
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
    let _ = store::save_private("instance.port", format!("{}:{token}", addr.port()).as_bytes());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(match stream.try_clone() {
                Ok(s) => s,
                Err(_) => continue,
            });
            let mut line = String::new();
            let mut ok = false;
            if reader.read_line(&mut line).is_ok() {
                if let Ok(req) = serde_json::from_str::<IpcReq>(&line) {
                    if req.token == token && req.op == "open" {
                        ok = true;
                        let urls = req.urls;
                        post_ui(move |b, w, cx| {
                            w.activate_window();
                            let template = b.template();
                            for raw in urls {
                                if let Some(url) = crate::address::destination(&raw, &template, &b.settings.keywords) {
                                    let here = b.active();
                                    let blank = b.tab(here).map_or(false, |t| t.url.is_empty());
                                    let id = if blank { here } else { b.new_tab("", false, None) };
                                    b.load(id, &url, w, cx);
                                }
                            }
                            cx.notify();
                        });
                    }
                }
            }
            let mut out = stream;
            let _ = writeln!(out, "{}", if ok { r#"{"ok":true}"# } else { r#"{"ok":false}"# });
        }
    });
}
