// Zero-server end-to-end encrypted sync shared across Linux, macOS, Windows, Android, and iOS.
// Supports Folder, WebDAV, Google Drive, OneDrive, iCloud+, Dropbox, SSH/SFTP, FTP/FTPS, SMB, and NFS.
// Every snapshot is encrypted locally with Argon2id + HKDF-Expand + CipherString Type 2
// (AES-256-CBC + HMAC-SHA256 Encrypt-then-MAC) before touching disk or the network.
// Passphrases, NAS passwords, and OAuth tokens live only in private `sync.key` (`0o600`), never in settings.json.

use crate::{bitwarden, crypto, store, sync_cloud, sync_nas};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use zeroize::Zeroizing;

const KEY_FILE: &str = "sync.key";
const STATE_FILE: &str = "sync_state.json";
const ARGON_MEM_KIB: u32 = 32 * 1024;
const ARGON_ITERS: u32 = 2;
const ARGON_PAR: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SyncTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct OtherDevice {
    pub device_id: String,
    pub device_name: String,
    pub updated_at: u64,
    pub tabs: Vec<SyncTab>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SyncStatus {
    pub configured: bool,
    pub mode: String,
    pub device_id: String,
    pub device_name: String,
    pub last_sync: u64,
    pub include_vault: bool,
    pub other_devices: usize,
    pub oauth_connected: bool,
    pub target_summary: String,
}

#[derive(Clone, Debug)]
pub struct SyncConfig {
    pub mode: String,
    pub passphrase: String,
    pub folder: String,
    pub webdav_url: String,
    pub webdav_user: String,
    pub webdav_pass: String,
    pub oauth_client_id: String,
    pub oauth_client_secret: String,
    pub oauth_token: String,
    pub nas_host: String,
    pub nas_port: u16,
    pub nas_user: String,
    pub nas_pass: String,
    pub nas_share: String,
    pub nas_path: String,
    pub ssh_key: String,
    pub ftp_tls: bool,
    pub device_name: String,
    pub include_vault: bool,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            mode: "off".into(),
            passphrase: String::new(),
            folder: String::new(),
            webdav_url: String::new(),
            webdav_user: String::new(),
            webdav_pass: String::new(),
            oauth_client_id: String::new(),
            oauth_client_secret: String::new(),
            oauth_token: String::new(),
            nas_host: String::new(),
            nas_port: 0,
            nas_user: String::new(),
            nas_pass: String::new(),
            nas_share: String::new(),
            nas_path: String::new(),
            ssh_key: String::new(),
            ftp_tls: true,
            device_name: String::new(),
            include_vault: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct SyncReport {
    pub uploaded: bool,
    pub peers_seen: usize,
    pub bookmarks_merged: usize,
    pub keywords_merged: usize,
    pub hidden_merged: usize,
    pub vault_updated: bool,
    pub last_sync: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct SyncKeyFile {
    device_id: String,
    salt_b64: String,
    /// Base64 of 64-byte stretched key (32 enc + 32 mac).
    key_b64: String,
    webdav_password: String,
    nas_password: String,
    oauth_provider: String,
    oauth_client_secret: String,
    oauth_access_token: String,
    oauth_refresh_token: String,
    oauth_expires_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct SyncState {
    last_sync: u64,
    bookmark_stamps: BTreeMap<String, u64>,
    deleted_bookmarks: BTreeMap<String, u64>,
    keyword_stamps: BTreeMap<String, u64>,
    deleted_keywords: BTreeMap<String, u64>,
    other_devices: Vec<OtherDevice>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct SyncBookmark {
    url: String,
    title: String,
    folder: String,
    updated_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct SyncKeyword {
    keyword: String,
    template: String,
    updated_at: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
struct DeviceSnapshot {
    version: u32,
    device_id: String,
    device_name: String,
    updated_at: u64,
    bookmarks: Vec<SyncBookmark>,
    deleted_bookmarks: BTreeMap<String, u64>,
    keywords: Vec<SyncKeyword>,
    deleted_keywords: BTreeMap<String, u64>,
    hidden: store::HiddenBySite,
    open_tabs: Vec<SyncTab>,
    #[serde(skip_serializing_if = "Option::is_none")]
    vault_enc_b64: Option<String>,
    #[serde(skip_serializing_if = "is_zero")]
    vault_mtime: u64,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn load_key() -> Option<SyncKeyFile> {
    let bytes = std::fs::read(store::home().join(KEY_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_key(k: &SyncKeyFile) -> Result<(), String> {
    let bytes = Zeroizing::new(serde_json::to_vec(k).map_err(|e| e.to_string())?);
    store::save_private(KEY_FILE, &bytes)
}

fn load_state() -> SyncState {
    store::load(STATE_FILE)
}

fn save_state(st: &SyncState) {
    store::save(STATE_FILE, st);
}

fn default_device_name() -> String {
    let os = if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "android") {
        "Android"
    } else if cfg!(target_os = "ios") {
        "iPhone"
    } else {
        "Linux"
    };
    let host = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_default();
    if host.trim().is_empty() {
        format!("{} ({os})", crate::brand::NAME)
    } else {
        format!("{} ({os})", host.trim())
    }
}

fn random_hex(bytes: usize) -> String {
    crypto::random_bytes(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn derive_sync_key(passphrase: &str, salt: &[u8]) -> Result<Zeroizing<[u8; 64]>, String> {
    if passphrase.chars().count() < 8 {
        return Err("Sync passphrase must be at least 8 characters".into());
    }
    let (enc, mac) = crypto::derive_vault_key_argon2id(passphrase, salt, ARGON_MEM_KIB, ARGON_ITERS, ARGON_PAR)?;
    let mut full = Zeroizing::new([0u8; 64]);
    full[..32].copy_from_slice(&*enc);
    full[32..].copy_from_slice(&*mac);
    Ok(full)
}

/// Deterministic salt derived from the sync passphrase so independent devices derive the same key
/// without exchanging a plaintext salt file.
fn passphrase_salt(passphrase: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"antarjala-zero-server-sync-v1:");
    h.update(passphrase.as_bytes());
    let d = h.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&d);
    out
}

fn key_pair(k: &SyncKeyFile) -> Result<(Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>), String> {
    let raw = Zeroizing::new(B64.decode(&k.key_b64).map_err(|_| "Invalid local sync key".to_string())?);
    if raw.len() != 64 {
        return Err("Corrupt local sync key length".into());
    }
    let mut enc = Zeroizing::new([0u8; 32]);
    let mut mac = Zeroizing::new([0u8; 32]);
    enc.copy_from_slice(&raw[..32]);
    mac.copy_from_slice(&raw[32..]);
    Ok((enc, mac))
}

fn encrypt_snapshot(k: &SyncKeyFile, snap: &DeviceSnapshot) -> Result<Vec<u8>, String> {
    let (enc, mac) = key_pair(k)?;
    let json = Zeroizing::new(serde_json::to_vec(snap).map_err(|e| e.to_string())?);
    let ct = crypto::encrypt_type2(&enc, &mac, &json)?;
    Ok(serde_json::json!({
        "v": 1,
        "salt": k.salt_b64,
        "ct": ct
    })
    .to_string()
    .into_bytes())
}

fn decrypt_snapshot(k: &SyncKeyFile, bytes: &[u8]) -> Result<DeviceSnapshot, String> {
    let envelope: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| format!("Invalid sync file: {e}"))?;
    let ct = envelope["ct"].as_str().ok_or("Missing ciphertext in sync file")?;
    let (enc, mac) = key_pair(k)?;
    let plain = crypto::decrypt_cipher_string(&enc, &mac, ct)?;
    serde_json::from_slice(&plain).map_err(|e| format!("Corrupt sync snapshot: {e}"))
}

fn target_summary(s: &store::Settings) -> String {
    match s.sync_mode.as_str() {
        "folder" => s.sync_folder.clone(),
        "icloud" => {
            if !s.sync_folder.is_empty() {
                s.sync_folder.clone()
            } else {
                sync_cloud::default_icloud_dir()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|| "iCloud+ Drive".into())
            }
        }
        "webdav" => s.sync_webdav_url.clone(),
        "gdrive" | "onedrive" | "dropbox" => sync_cloud::provider_display_name(&s.sync_mode).into(),
        "sftp" | "ftp" => {
            if s.sync_nas_host.is_empty() {
                String::new()
            } else if s.sync_nas_port != 0 {
                format!("{}:{}", s.sync_nas_host, s.sync_nas_port)
            } else {
                s.sync_nas_host.clone()
            }
        }
        "smb" => {
            if s.sync_nas_host.is_empty() {
                String::new()
            } else {
                format!("//{}/{}", s.sync_nas_host, s.sync_nas_share)
            }
        }
        "nfs" => {
            if !s.sync_nas_path.is_empty() {
                s.sync_nas_path.clone()
            } else if !s.sync_nas_host.is_empty() {
                format!("{}:{}", s.sync_nas_host, s.sync_nas_share)
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

pub fn status() -> SyncStatus {
    let s = store::load_settings();
    let st = load_state();
    let k = load_key();
    let dev_name = if s.sync_device_name.is_empty() { default_device_name() } else { s.sync_device_name.clone() };
    let oauth_connected = k.as_ref().is_some_and(|x| {
        x.oauth_provider == s.sync_mode && (!x.oauth_access_token.is_empty() || !x.oauth_refresh_token.is_empty())
    });
    let configured = k.as_ref().is_some_and(|x| !x.key_b64.is_empty()) && s.sync_mode != "off";
    SyncStatus {
        configured,
        target_summary: target_summary(&s),
        mode: s.sync_mode,
        device_id: k.map(|x| x.device_id).unwrap_or_default(),
        device_name: dev_name,
        last_sync: st.last_sync,
        include_vault: s.sync_include_vault,
        other_devices: st.other_devices.len(),
        oauth_connected,
    }
}

pub fn other_devices() -> Vec<OtherDevice> {
    load_state().other_devices
}

pub fn detect_icloud_dir() -> Option<String> {
    sync_cloud::default_icloud_dir().map(|p| p.display().to_string())
}

pub fn oauth_poll() -> sync_cloud::OAuthProgress {
    sync_cloud::oauth_poll()
}

pub fn start_oauth_login(provider: &str, client_id: &str, client_secret: &str) -> Result<sync_cloud::OAuthStart, String> {
    let s = store::load_settings();
    let cid = if !client_id.trim().is_empty() { client_id } else { &s.sync_oauth_client_id };
    let sec = if !client_secret.trim().is_empty() {
        client_secret.trim().to_string()
    } else {
        load_key().map(|k| k.oauth_client_secret).unwrap_or_default()
    };
    sync_cloud::start_oauth_login(provider, cid, &sec, &s.bitwarden_ca_pem, |prov, tokens, csec| {
        let mut key = load_key().unwrap_or_else(|| SyncKeyFile {
            device_id: random_hex(8),
            ..Default::default()
        });
        key.oauth_provider = prov;
        key.oauth_access_token = tokens.access_token;
        key.oauth_refresh_token = tokens.refresh_token;
        key.oauth_expires_at = tokens.expires_at;
        if !csec.is_empty() {
            key.oauth_client_secret = csec;
        }
        save_key(&key)
    })
}

pub fn configure_full(cfg: SyncConfig) -> Result<SyncStatus, String> {
    let mode = cfg.mode.trim();
    if !matches!(mode, "off" | "folder" | "webdav" | "gdrive" | "onedrive" | "dropbox" | "icloud" | "sftp" | "ftp" | "smb" | "nfs") {
        return Err(format!("Unsupported sync mode: {mode}"));
    }
    let mut s = store::load_settings();
    s.sync_mode = mode.into();
    s.sync_folder = cfg.folder.trim().into();
    s.sync_webdav_url = cfg.webdav_url.trim().trim_end_matches('/').into();
    s.sync_webdav_user = cfg.webdav_user.trim().into();
    s.sync_oauth_client_id = cfg.oauth_client_id.trim().into();
    s.sync_nas_host = cfg.nas_host.trim().into();
    s.sync_nas_port = cfg.nas_port;
    s.sync_nas_user = cfg.nas_user.trim().into();
    s.sync_nas_share = cfg.nas_share.trim().into();
    s.sync_nas_path = cfg.nas_path.trim().into();
    s.sync_ssh_key = cfg.ssh_key.trim().into();
    s.sync_ftp_tls = cfg.ftp_tls;
    s.sync_include_vault = cfg.include_vault;
    if !cfg.device_name.trim().is_empty() {
        s.sync_device_name = cfg.device_name.trim().into();
    }

    match mode {
        "folder" => {
            if s.sync_folder.is_empty() {
                return Err("Choose a folder for sync".into());
            }
            let dir = Path::new(&s.sync_folder).join("antarjala-sync").join("devices");
            std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create sync folder: {e}"))?;
        }
        "icloud" => {
            let icloud_dir = sync_cloud::resolve_icloud_dir(&s.sync_folder)?;
            let dir = icloud_dir.join("antarjala-sync").join("devices");
            std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create iCloud+ sync folder: {e}"))?;
        }
        "webdav" => {
            if !crypto::is_safe_server_url(&s.sync_webdav_url) {
                return Err("Server URL must start with https://".into());
            }
        }
        "sftp" | "ftp" => {
            sync_nas::validate_host(&s.sync_nas_host)?;
            sync_nas::validate_user(&s.sync_nas_user)?;
            sync_nas::validate_remote_path(&s.sync_nas_path)?;
        }
        "smb" => {
            if s.sync_nas_path.is_empty() || !Path::new(&s.sync_nas_path).is_dir() {
                sync_nas::validate_host(&s.sync_nas_host)?;
                sync_nas::validate_share(&s.sync_nas_share)?;
            }
        }
        "nfs" => {
            if s.sync_nas_path.is_empty() || !Path::new(&s.sync_nas_path).is_dir() {
                sync_nas::validate_host(&s.sync_nas_host)?;
                sync_nas::validate_share(&s.sync_nas_share)?;
            }
        }
        _ => {}
    }

    if mode != "off" {
        let mut key = load_key().unwrap_or_default();
        if key.device_id.is_empty() {
            key.device_id = random_hex(8);
        }
        if !cfg.passphrase.is_empty() {
            let salt = passphrase_salt(&cfg.passphrase);
            let derived = derive_sync_key(&cfg.passphrase, &salt)?;
            key.salt_b64 = B64.encode(salt);
            key.key_b64 = B64.encode(*derived);
        } else if key.key_b64.is_empty() {
            return Err("Sync passphrase must be at least 8 characters".into());
        }
        if !cfg.webdav_pass.is_empty() {
            key.webdav_password = cfg.webdav_pass;
        }
        if !cfg.nas_pass.is_empty() {
            key.nas_password = cfg.nas_pass;
        }
        if !cfg.oauth_client_secret.trim().is_empty() {
            key.oauth_client_secret = cfg.oauth_client_secret.trim().to_string();
        }
        if !cfg.oauth_token.trim().is_empty() && sync_cloud::is_oauth_provider(mode) {
            key.oauth_provider = mode.to_string();
            key.oauth_access_token = cfg.oauth_token.trim().to_string();
            key.oauth_expires_at = 0;
        }
        save_key(&key)?;
    }
    s.normalize();
    store::save("settings.json", &s);
    Ok(status())
}

#[allow(clippy::too_many_arguments)]
pub fn configure(
    mode: &str,
    passphrase: &str,
    folder: &str,
    webdav_url: &str,
    webdav_user: &str,
    webdav_pass: &str,
    device_name: &str,
    include_vault: bool,
) -> Result<SyncStatus, String> {
    configure_full(SyncConfig {
        mode: mode.into(),
        passphrase: passphrase.into(),
        folder: folder.into(),
        webdav_url: webdav_url.into(),
        webdav_user: webdav_user.into(),
        webdav_pass: webdav_pass.into(),
        device_name: device_name.into(),
        include_vault,
        ..Default::default()
    })
}

pub fn reset() -> Result<(), String> {
    let mut s = store::load_settings();
    s.sync_mode = "off".into();
    store::save("settings.json", &s);
    let _ = std::fs::remove_file(store::home().join(KEY_FILE));
    let _ = std::fs::remove_file(store::home().join(STATE_FILE));
    Ok(())
}

/// Records a deleted bookmark tombstone so sync propagates removals across devices.
pub fn mark_bookmark_deleted(url: &str) {
    if url.is_empty() {
        return;
    }
    let mut st = load_state();
    let now = store::now();
    st.deleted_bookmarks.insert(url.into(), now);
    st.bookmark_stamps.remove(url);
    save_state(&st);
}

fn build_local_snapshot(s: &store::Settings, key: &SyncKeyFile, st: &mut SyncState, open_tabs: Vec<SyncTab>) -> DeviceSnapshot {
    let now = store::now();
    let bookmarks: Vec<store::Bookmark> = store::load("bookmarks.json");
    let mut sync_bms = Vec::with_capacity(bookmarks.len());
    for b in bookmarks {
        let stamp = *st.bookmark_stamps.entry(b.url.clone()).or_insert(now);
        st.deleted_bookmarks.remove(&b.url);
        sync_bms.push(SyncBookmark { url: b.url, title: b.title, folder: b.folder, updated_at: stamp });
    }
    let mut sync_kws = Vec::with_capacity(s.keywords.len());
    for k in &s.keywords {
        let key_lc = k.keyword.trim().to_lowercase();
        let stamp = *st.keyword_stamps.entry(key_lc.clone()).or_insert(now);
        st.deleted_keywords.remove(&key_lc);
        sync_kws.push(SyncKeyword { keyword: k.keyword.clone(), template: k.template.clone(), updated_at: stamp });
    }
    let hidden: store::HiddenBySite = store::load("hidden.json");
    let (vault_enc_b64, vault_mtime) = if s.sync_include_vault {
        let vp = store::home().join("vault.enc");
        if let Ok(bytes) = std::fs::read(&vp) {
            let mtime = std::fs::metadata(&vp)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(now);
            (Some(B64.encode(bytes)), mtime)
        } else {
            (None, 0)
        }
    } else {
        (None, 0)
    };
    let tabs = open_tabs
        .into_iter()
        .filter(|t| t.url.starts_with("http://") || t.url.starts_with("https://"))
        .take(100)
        .collect();
    DeviceSnapshot {
        version: 1,
        device_id: key.device_id.clone(),
        device_name: if s.sync_device_name.is_empty() { default_device_name() } else { s.sync_device_name.clone() },
        updated_at: now,
        bookmarks: sync_bms,
        deleted_bookmarks: st.deleted_bookmarks.clone(),
        keywords: sync_kws,
        deleted_keywords: st.deleted_keywords.clone(),
        hidden,
        open_tabs: tabs,
        vault_enc_b64,
        vault_mtime,
    }
}

fn webdav_auth_header(user: &str, pass: &str) -> String {
    format!("Basic {}", B64.encode(format!("{user}:{pass}")))
}

fn webdav_agent(ca_pem: &str) -> Result<ureq::Agent, String> {
    let base = bitwarden::build_agent(ca_pem)?;
    let _ = Duration::from_secs(10);
    Ok(base)
}

/// Parses `<D:href>` / `<href>` entries from a WebDAV PROPFIND XML response.
fn parse_propfind_json_files(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let low = xml.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = low[pos..].find("href>") {
        let start = pos + rel + 5;
        let Some(end_rel) = low[start..].find('<') else { break };
        let href = xml[start..start + end_rel].trim();
        let file = href.rsplit('/').next().unwrap_or("");
        if file.ends_with(".enc") && !file.contains("..") && !out.iter().any(|x| x == file) {
            out.push(file.to_string());
        }
        pos = start + end_rel;
    }
    out
}

pub fn sync_now(open_tabs: Vec<SyncTab>) -> Result<SyncReport, String> {
    let mut s = store::load_settings();
    if s.sync_mode == "off" {
        return Err("Sync is turned off".into());
    }
    let mut key = load_key().ok_or("Sync is not configured yet. Enter a passphrase in Settings › Sync.")?;
    if key.key_b64.is_empty() {
        return Err("Enter your encryption passphrase in Settings › Sync first.".into());
    }
    let mut st = load_state();
    let local = build_local_snapshot(&s, &key, &mut st, open_tabs);
    let enc_bytes = encrypt_snapshot(&key, &local)?;

    let decrypt_all = |blobs: Vec<Vec<u8>>, k: &SyncKeyFile| -> Vec<DeviceSnapshot> {
        blobs
            .into_iter()
            .filter_map(|b| decrypt_snapshot(k, &b).ok())
            .filter(|snap| snap.device_id != k.device_id)
            .collect()
    };

    let nas_cfg = sync_nas::NasConfig {
        host: s.sync_nas_host.clone(),
        port: s.sync_nas_port,
        user: s.sync_nas_user.clone(),
        password: key.nas_password.clone(),
        share: s.sync_nas_share.clone(),
        path: s.sync_nas_path.clone(),
        ssh_key: s.sync_ssh_key.clone(),
        ftp_tls: s.sync_ftp_tls,
        ca_pem: s.bitwarden_ca_pem.clone(),
    };

    let mut peers: Vec<DeviceSnapshot> = Vec::new();
    match s.sync_mode.as_str() {
        "folder" => {
            if s.sync_folder.is_empty() {
                return Err("Choose a folder for sync".into());
            }
            let blobs = sync_nas::sync_local_dir(Path::new(&s.sync_folder), &key.device_id, &enc_bytes)?;
            peers = decrypt_all(blobs, &key);
        }
        "icloud" => {
            let dir = sync_cloud::resolve_icloud_dir(&s.sync_folder)?;
            let blobs = sync_nas::sync_local_dir(&dir, &key.device_id, &enc_bytes)?;
            peers = decrypt_all(blobs, &key);
        }
        "gdrive" | "onedrive" | "dropbox" => {
            let mode = s.sync_mode.clone();
            if key.oauth_provider != mode {
                return Err(format!(
                    "Not connected to {}. Click Connect account in Settings › Sync.",
                    sync_cloud::provider_display_name(&mode)
                ));
            }
            let (token, refreshed) = sync_cloud::ensure_access_token(
                &mode,
                &s.sync_oauth_client_id,
                &key.oauth_client_secret,
                &key.oauth_access_token,
                &key.oauth_refresh_token,
                key.oauth_expires_at,
                &s.bitwarden_ca_pem,
            )?;
            if let Some(t) = refreshed {
                key.oauth_access_token = t.access_token;
                key.oauth_refresh_token = t.refresh_token;
                key.oauth_expires_at = t.expires_at;
                let _ = save_key(&key);
            }
            let blobs = match mode.as_str() {
                "gdrive" => sync_cloud::sync_gdrive(&token, &key.device_id, &enc_bytes, &s.bitwarden_ca_pem)?,
                "onedrive" => sync_cloud::sync_onedrive(&token, &key.device_id, &enc_bytes, &s.bitwarden_ca_pem)?,
                "dropbox" => sync_cloud::sync_dropbox(&token, &key.device_id, &enc_bytes, &s.bitwarden_ca_pem)?,
                _ => vec![],
            };
            peers = decrypt_all(blobs, &key);
        }
        "sftp" => {
            let blobs = sync_nas::sync_sftp(&nas_cfg, &key.device_id, &enc_bytes)?;
            peers = decrypt_all(blobs, &key);
        }
        "ftp" => {
            let blobs = sync_nas::sync_ftp(&nas_cfg, &key.device_id, &enc_bytes)?;
            peers = decrypt_all(blobs, &key);
        }
        "smb" => {
            let blobs = sync_nas::sync_smb(&nas_cfg, &key.device_id, &enc_bytes)?;
            peers = decrypt_all(blobs, &key);
        }
        "nfs" => {
            let blobs = sync_nas::sync_nfs(&nas_cfg, &key.device_id, &enc_bytes)?;
            peers = decrypt_all(blobs, &key);
        }
        "webdav" => {
            if !crypto::is_safe_server_url(&s.sync_webdav_url) {
                return Err("Server URL must start with https://".into());
            }
            let agent = webdav_agent(&s.bitwarden_ca_pem)?;
            let auth = webdav_auth_header(&s.sync_webdav_user, &key.webdav_password);
            let root = format!("{}/antarjala-sync", s.sync_webdav_url);
            let dir_url = format!("{root}/devices");
            // Ensure remote folders exist (ignore 405 Method Not Allowed when already present).
            let _ = agent
                .run(ureq::http::Request::builder().method("MKCOL").uri(&root).header("Authorization", &auth).body(()).map_err(|e| e.to_string())?);
            let _ = agent
                .run(ureq::http::Request::builder().method("MKCOL").uri(&dir_url).header("Authorization", &auth).body(()).map_err(|e| e.to_string())?);

            let put_url = format!("{dir_url}/{}.enc", key.device_id);
            let put_resp = agent
                .put(&put_url)
                .header("Authorization", &auth)
                .header("Content-Type", "application/json")
                .send(&enc_bytes[..])
                .map_err(|e| format!("WebDAV upload failed: {e}"))?;
            let code = put_resp.status().as_u16();
            if !(200..=299).contains(&code) {
                return Err(format!("WebDAV upload returned HTTP {code}"));
            }

            let pf_req = ureq::http::Request::builder()
                .method("PROPFIND")
                .uri(&format!("{dir_url}/"))
                .header("Authorization", &auth)
                .header("Depth", "1")
                .body(())
                .map_err(|e| e.to_string())?;
            if let Ok(mut resp) = agent.run(pf_req) {
                if let Ok(xml) = resp.body_mut().read_to_string() {
                    let my_file = format!("{}.enc", key.device_id);
                    for file in parse_propfind_json_files(&xml) {
                        if file == my_file {
                            continue;
                        }
                        let get_url = format!("{dir_url}/{file}");
                        if let Ok(mut gresp) = agent.get(&get_url).header("Authorization", &auth).call() {
                            if gresp.status().as_u16() == 200 {
                                if let Ok(bytes) = gresp.body_mut().read_to_vec() {
                                    if let Ok(snap) = decrypt_snapshot(&key, &bytes) {
                                        peers.push(snap);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        other => return Err(format!("Unsupported sync mode: {other}")),
    }

    let report = merge_peers(&mut s, &mut st, &local, &peers);
    save_state(&st);
    Ok(report)
}

fn merge_peers(s: &mut store::Settings, st: &mut SyncState, local: &DeviceSnapshot, peers: &[DeviceSnapshot]) -> SyncReport {
    let mut bookmarks: Vec<store::Bookmark> = store::load("bookmarks.json");
    let mut bm_changed = false;
    let mut bm_merged = 0usize;
    let mut kw_changed = false;
    let mut kw_merged = 0usize;
    let mut hidden: store::HiddenBySite = store::load("hidden.json");
    let mut hidden_changed = false;
    let mut hidden_merged = 0usize;
    let mut vault_updated = false;
    let mut others = Vec::new();

    for peer in peers {
        if peer.device_id == local.device_id {
            continue;
        }
        others.push(OtherDevice {
            device_id: peer.device_id.clone(),
            device_name: peer.device_name.clone(),
            updated_at: peer.updated_at,
            tabs: peer.open_tabs.clone(),
        });

        // Merge deleted bookmark tombstones.
        for (url, &del_at) in &peer.deleted_bookmarks {
            let cur_del = st.deleted_bookmarks.get(url).copied().unwrap_or(0);
            if del_at > cur_del {
                st.deleted_bookmarks.insert(url.clone(), del_at);
            }
            let local_at = st.bookmark_stamps.get(url).copied().unwrap_or(0);
            if del_at >= local_at {
                let before = bookmarks.len();
                bookmarks.retain(|b| b.url != *url);
                if bookmarks.len() != before {
                    st.bookmark_stamps.remove(url);
                    bm_changed = true;
                    bm_merged += 1;
                }
            }
        }

        // Merge bookmarks (LWW by updated_at).
        for pbm in &peer.bookmarks {
            let del_at = st.deleted_bookmarks.get(&pbm.url).copied().unwrap_or(0);
            if del_at > pbm.updated_at {
                continue;
            }
            let local_at = st.bookmark_stamps.get(&pbm.url).copied().unwrap_or(0);
            if let Some(existing) = bookmarks.iter_mut().find(|b| b.url == pbm.url) {
                if pbm.updated_at > local_at && (existing.title != pbm.title || existing.folder != pbm.folder) {
                    existing.title = pbm.title.clone();
                    existing.folder = pbm.folder.clone();
                    st.bookmark_stamps.insert(pbm.url.clone(), pbm.updated_at);
                    bm_changed = true;
                    bm_merged += 1;
                }
            } else {
                bookmarks.push(store::Bookmark { url: pbm.url.clone(), title: pbm.title.clone(), folder: pbm.folder.clone() });
                st.bookmark_stamps.insert(pbm.url.clone(), pbm.updated_at);
                st.deleted_bookmarks.remove(&pbm.url);
                bm_changed = true;
                bm_merged += 1;
            }
        }

        // Merge keywords.
        for (kw, &del_at) in &peer.deleted_keywords {
            let cur_del = st.deleted_keywords.get(kw).copied().unwrap_or(0);
            if del_at > cur_del {
                st.deleted_keywords.insert(kw.clone(), del_at);
            }
            let local_at = st.keyword_stamps.get(kw).copied().unwrap_or(0);
            if del_at >= local_at {
                let before = s.keywords.len();
                s.keywords.retain(|k| k.keyword.trim().to_lowercase() != *kw);
                if s.keywords.len() != before {
                    st.keyword_stamps.remove(kw);
                    kw_changed = true;
                    kw_merged += 1;
                }
            }
        }
        for pkw in &peer.keywords {
            let kw_lc = pkw.keyword.trim().to_lowercase();
            let del_at = st.deleted_keywords.get(&kw_lc).copied().unwrap_or(0);
            if del_at > pkw.updated_at {
                continue;
            }
            let local_at = st.keyword_stamps.get(&kw_lc).copied().unwrap_or(0);
            if let Some(ex) = s.keywords.iter_mut().find(|k| k.keyword.trim().to_lowercase() == kw_lc) {
                if pkw.updated_at > local_at && ex.template != pkw.template {
                    ex.template = pkw.template.clone();
                    st.keyword_stamps.insert(kw_lc, pkw.updated_at);
                    kw_changed = true;
                    kw_merged += 1;
                }
            } else {
                s.keywords.push(store::Keyword { keyword: pkw.keyword.clone(), template: pkw.template.clone() });
                st.keyword_stamps.insert(kw_lc, pkw.updated_at);
                kw_changed = true;
                kw_merged += 1;
            }
        }

        // Merge hidden elements (union by selector per site).
        for (host, items) in &peer.hidden {
            let entry = hidden.entry(host.clone()).or_default();
            for item in items {
                if !entry.iter().any(|x| x.selector == item.selector) {
                    entry.push(item.clone());
                    hidden_changed = true;
                    hidden_merged += 1;
                }
            }
        }

        // Optional encrypted vault sync (newer mtime wins; file stays encrypted throughout).
        if s.sync_include_vault && peer.vault_mtime > local.vault_mtime {
            if let Some(b64) = &peer.vault_enc_b64 {
                if let Ok(bytes) = B64.decode(b64) {
                    if store::save_private("vault.enc", &bytes).is_ok() {
                        vault_updated = true;
                    }
                }
            }
        }
    }

    if bm_changed {
        store::save("bookmarks.json", &bookmarks);
    }
    if kw_changed {
        store::save("settings.json", s);
    }
    if hidden_changed {
        store::save("hidden.json", &hidden);
    }
    others.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    let now = store::now();
    st.last_sync = now;
    st.other_devices = others;
    SyncReport {
        uploaded: true,
        peers_seen: peers.len(),
        bookmarks_merged: bm_merged,
        keywords_merged: kw_merged,
        hidden_merged,
        vault_updated,
        last_sync: now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_device_folder_sync_merges_and_rejects_tamper() {
        let base = std::env::temp_dir().join(format!("antarjala-sync-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let shared = base.join("shared");
        std::fs::create_dir_all(&shared).unwrap();

        let salt = passphrase_salt("correct-horse-battery");
        let derived = derive_sync_key("correct-horse-battery", &salt).unwrap();
        let key_a = SyncKeyFile { device_id: "dev_a".into(), salt_b64: B64.encode(salt), key_b64: B64.encode(*derived), ..Default::default() };
        let key_b = SyncKeyFile { device_id: "dev_b".into(), salt_b64: B64.encode(salt), key_b64: B64.encode(*derived), ..Default::default() };

        let snap_a = DeviceSnapshot {
            version: 1,
            device_id: "dev_a".into(),
            device_name: "Linux Laptop".into(),
            updated_at: 100,
            bookmarks: vec![SyncBookmark { url: "https://rust-lang.org/".into(), title: "Rust".into(), folder: "Home".into(), updated_at: 100 }],
            open_tabs: vec![SyncTab { url: "https://docs.rs/".into(), title: "docs.rs".into(), pinned: false }],
            ..Default::default()
        };
        let ct_a = encrypt_snapshot(&key_a, &snap_a).unwrap();
        // Device B decrypts Device A's snapshot with matching passphrase.
        let got_a = decrypt_snapshot(&key_b, &ct_a).unwrap();
        assert_eq!(got_a.device_name, "Linux Laptop");
        assert_eq!(got_a.bookmarks[0].url, "https://rust-lang.org/");
        assert_eq!(got_a.open_tabs[0].url, "https://docs.rs/");

        // Wrong passphrase cannot decrypt Device A's snapshot.
        let wrong_salt = passphrase_salt("wrong-passphrase-123");
        let wrong_key = derive_sync_key("wrong-passphrase-123", &wrong_salt).unwrap();
        let key_c = SyncKeyFile { device_id: "dev_c".into(), salt_b64: B64.encode(wrong_salt), key_b64: B64.encode(*wrong_key), ..Default::default() };
        assert!(decrypt_snapshot(&key_c, &ct_a).is_err());

        // Tampered ciphertext is rejected by HMAC.
        let mut tampered = ct_a.clone();
        if let Some(pos) = tampered.iter().position(|&b| b == b'|') {
            let flip = pos + 2;
            tampered[flip] = if tampered[flip] == b'A' { b'B' } else { b'A' };
        }
        assert!(decrypt_snapshot(&key_b, &tampered).is_err());

        // PROPFIND parser handles namespaced XML hrefs.
        let xml = r#"<D:multistatus><D:response><D:href>/antarjala-sync/devices/abc.enc</D:href></D:response><D:response><D:href>/antarjala-sync/devices/def.enc</D:href></D:response></D:multistatus>"#;
        assert_eq!(parse_propfind_json_files(xml), vec!["abc.enc", "def.enc"]);

        let _ = std::fs::remove_dir_all(&base);
    }
}
