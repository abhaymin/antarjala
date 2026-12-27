//! Explicit download checks. Nothing in this module runs on download completion.
use crate::browser::Browser;
use gpui_kit::*;
use sha2::{Digest, Sha256};
use std::{path::Path, sync::Arc, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultKind { Checking, Flagged, Unknown, NoDetections, Unavailable, MissingKey, Limited }

impl ResultKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Checking => "Checking…",
            Self::Flagged => "Detection reported · opening blocked",
            Self::Unknown => "No report · unverified",
            Self::NoDetections => "No detections reported · safety not guaranteed",
            Self::Unavailable => "Check failed · unverified",
            Self::MissingKey => "VirusTotal key missing from OS keyring",
            Self::Limited => "VirusTotal rate limit reached",
        }
    }
}

pub fn direct(path: &str) -> bool {
    let p = Path::new(path);
    if !p.is_absolute() || path.contains(['#', '?', '%', '\r', '\n', '\u{202e}']) { return false; }
    matches!(p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),
        "txt" | "pdf" | "jpg" | "jpeg" | "png" | "webp" | "gif" | "mp3" | "mp4" | "wav" | "webm")
}

fn regular(path: &str) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
}

pub fn open(b: &mut Browser, path: &str, cx: &mut Context<Browser>) {
    if direct(path) && regular(path) && b.downloads.iter().any(|d| d.done && d.path == path)
        && !matches!(b.download_checks.get(path), Some(ResultKind::Flagged | ResultKind::Checking)) {
        cx.open_url(&format!("file://{path}"));
    } else {
        b.note("Direct open blocked. Review this download in its folder.", cx);
    }
}

pub fn eligible(b: &Browser, path: &str) -> bool {
    b.tab(b.active()).is_some_and(|t| !t.private)
        && b.downloads.iter().any(|d| d.path == path && d.done)
        && !b.downloads.iter().any(|d| d.path == path && d.private)
}

fn fingerprint(path: &str) -> Option<String> {
    if !regular(path) { return None; }
    let mut f = std::fs::File::open(path).ok()?;
    let before = f.metadata().ok()?;
    let mut h = Sha256::new();
    let count = std::io::copy(&mut f, &mut h).ok()?;
    if count != before.len() || before.modified().ok()? != f.metadata().ok()?.modified().ok()? {
        return None;
    }
    Some(format!("{:x}", h.finalize()))
}

fn verdict(status: u16, bytes: &[u8], hash: &str) -> ResultKind {
    use ResultKind::*;
    match status {
        404 => return Unknown,
        429 => return Limited,
        200 => (),
        _ => return Unavailable,
    }
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(bytes) else { return Unavailable };
    if v["data"]["id"].as_str() != Some(hash) { return Unavailable; }
    let s = &v["data"]["attributes"]["last_analysis_stats"];
    match (s["malicious"].as_u64(), s["suspicious"].as_u64()) {
        (Some(1..), _) | (_, Some(1..)) => Flagged,
        (Some(0), Some(0)) if ["harmless", "undetected"].iter().any(|k| s[*k].as_u64().unwrap_or(0) > 0) => NoDetections,
        _ => Unknown,
    }
}

fn lookup(hash: &str) -> ResultKind {
    use ureq::tls::{RootCerts, TlsConfig};
    let Ok(key) = keyring::Entry::new(antarjala_core::brand::VIRUSTOTAL, "api-v3").and_then(|e| e.get_password())
        else { return ResultKind::MissingKey };
    if key.trim().is_empty() { return ResultKind::MissingKey; }
    let agent = ureq::Agent::config_builder().https_only(true).max_redirects(0)
        .http_status_as_error(false).timeout_global(Some(Duration::from_secs(15)))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(antarjala_core::tls_provider())).build())
        .build().new_agent();
    let Ok(mut response) = agent.get(format!("https://www.virustotal.com/api/v3/files/{hash}"))
        .header("x-apikey", key.trim()).call() else { return ResultKind::Unavailable };
    let status = response.status().as_u16();
    if status != 200 { return verdict(status, &[], hash); }
    match response.body_mut().with_config().limit(4 * 1024 * 1024).read_to_vec() {
        Ok(body) => verdict(status, &body, hash),
        Err(_) => ResultKind::Unavailable,
    }
}

fn local_scan(path: &str) -> ResultKind {
    use std::process::{Command, Stdio};
    use ResultKind::*;
    if !cfg!(target_os = "linux") || !Path::new(path).is_absolute() || !regular(path) { return Unavailable; }
    let Ok(mut child) = Command::new("/usr/bin/clamscan").args(["--quiet", "--no-summary", path])
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return Unavailable };
    for _ in 0..1200 {
        match child.try_wait() {
            Ok(Some(status)) => return match status.code() {
                Some(0) => NoDetections,
                Some(1) => Flagged,
                _ => Unavailable,
            },
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    Unavailable
}

pub fn check(b: &mut Browser, path: String, local: bool, cx: &mut Context<Browser>) {
    use ResultKind::*;
    if (!local && !eligible(b, &path)) || matches!(b.download_checks.get(&path), Some(Checking | Flagged)) { return; }
    b.download_checks.insert(path.clone(), Checking);
    let source = path.clone();
    let task = cx.background_executor().spawn(async move {
        if local { Err(local_scan(&source)) } else { fingerprint(&source).ok_or(Unavailable) }
    });
    cx.spawn(async move |this, cx| {
        let result = match task.await {
            Err(status) => status,
            Ok(hash) if this.update(cx, |b, _| eligible(b, &path)).unwrap_or(false) => {
                cx.background_executor().spawn(async move { lookup(&hash) }).await
            }
            _ => Unavailable,
        };
        let _ = this.update(cx, |b, cx| {
            if b.downloads.iter().any(|d| d.path == path) {
                b.download_checks.insert(path, result);
            } else {
                b.download_checks.remove(&path);
            }
            cx.notify();
        });
    }).detach();
}

#[cfg(test)]
mod tests {
    use super::{direct, fingerprint, verdict, ResultKind};
    #[test]
    fn hash_known_fixture() {
        let path = std::env::temp_dir().join(format!("antarjala-fixture-{}", std::process::id()));
        let mut f = std::fs::File::create_new(&path).unwrap();
        std::io::Write::write_all(&mut f, b"abc").unwrap();
        drop(f);
        let digest = fingerprint(path.to_str().unwrap());
        std::fs::remove_file(path).unwrap();
        assert_eq!(digest.as_deref(), Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"));
    }

    #[test]
    fn guard_and_reports() {
        use ResultKind::*;
        assert!(direct(if cfg!(windows) { r"C:\tmp\photo.JPG" } else { "/tmp/photo.JPG" }));
        for p in ["/tmp/x.pdf.EXE", "/tmp/app.desktop", "/tmp/x.exe#x.jpg", "/tmp/x.js", "/tmp/a.svg"] {
            assert!(!direct(p));
        }
        for (status, expected) in [(404, Unknown), (429, Limited), (302, Unavailable), (200, Unavailable)] {
            assert_eq!(verdict(status, b"", "abc"), expected);
        }
        for (m, s, n, expected) in [(0, 1, 0, Flagged), (1, 0, 0, Flagged), (0, 0, 0, Unknown), (0, 0, 5, NoDetections)] {
            let value = serde_json::json!({"data":{"id":"abc","attributes":{"last_analysis_stats":{
                "malicious":m,"suspicious":s,"undetected":n
            }}}});
            let bytes = serde_json::to_vec(&value).unwrap();
            assert_eq!(verdict(200, &bytes, "abc"), expected);
            assert_eq!(verdict(200, &bytes, "wrong"), Unavailable);
        }
    }
}
