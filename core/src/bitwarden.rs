// Direct zero-plugin Bitwarden / Vaultwarden REST + zero-knowledge crypto client.
// Works identically across Desktop (Linux, macOS, Windows), Android, iOS, and Jñānadvāra.
// Zero browser extensions, zero external `rbw` CLI, zero project-operated servers.

use crate::vault::{HealthReport, Passkey, VaultEntry, VaultSecret, VaultSummary, VaultUri};
use crate::{crypto, passkey, store, vault};
use base64::{engine::general_purpose::{STANDARD as B64, URL_SAFE_NO_PAD as B64URL}, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

pub const BW_META_FILE: &str = "bitwarden_meta.json";
pub const BW_CACHE_FILE: &str = "bitwarden_cache.enc";

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct BwMeta {
    pub server: String,
    pub email: String,
    pub user_id: String,
    pub device_id: String,
    pub kdf: u32,
    pub kdf_iterations: u32,
    pub kdf_memory: Option<u32>,
    pub kdf_parallelism: Option<u32>,
    pub last_sync: u64,
    /// Protected symmetric key (`Profile.Key` / `Key` from token response), still encrypted by stretched master key.
    pub protected_key: String,
    /// Encrypted PKCS#8 RSA private key (still encrypted by symmetric key).
    pub protected_private_key: String,
    /// Refresh token kept in memory / optional encrypted metadata (never logged).
    pub refresh_token: String,
    pub ca_pem: String,
}

#[derive(Clone, Debug, Default)]
pub struct Prelogin {
    pub kdf: u32,
    pub kdf_iterations: u32,
    pub kdf_memory: Option<u32>,
    pub kdf_parallelism: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct TwoFactorProvider {
    pub id: u8,
    pub name: String,
}

#[derive(Clone, Debug)]
pub enum LoginOutcome {
    Ok { count: usize },
    TwoFactorRequired { providers: Vec<TwoFactorProvider> },
}

#[derive(Clone, Debug, Default)]
pub struct BwStatus {
    pub connected: bool,
    pub unlocked: bool,
    pub server: String,
    pub email: String,
    pub last_sync: u64,
    pub count: usize,
    pub health: HealthReport,
}

struct BwState {
    unlocked: bool,
    meta: Option<BwMeta>,
    access_token: Option<Zeroizing<String>>,
    token_expires_at: Instant,
    sym_key: Option<Zeroizing<[u8; 64]>>,
    org_keys: HashMap<String, Zeroizing<[u8; 64]>>,
    entries: Vec<VaultEntry>,
    last_activity: Instant,
    /// When `OPEN` was last written.
    marked: Option<Instant>,
    /// When the master password was last given.
    verified: Option<Instant>,
    /// Open for one passkey call, with the key the computer keeps: to everything else it is locked.
    lent: bool,
    home_dir: String,
}

impl Default for BwState {
    fn default() -> Self {
        Self {
            unlocked: false,
            meta: None,
            access_token: None,
            token_expires_at: Instant::now(),
            sym_key: None,
            org_keys: HashMap::new(),
            entries: vec![],
            last_activity: Instant::now(),
            marked: None,
            verified: None,
            lent: false,
            home_dir: String::new(),
        }
    }
}

impl BwState {
    fn sync_home(&mut self) {
        let now_home = store::home().to_string_lossy().to_string();
        if self.home_dir != now_home {
            self.lock();
            self.home_dir = now_home;
            self.meta = load_meta();
        }
    }

    fn lock(&mut self) {
        for e in &mut self.entries {
            e.wipe();
        }
        self.entries.clear();
        self.sym_key = None;
        self.org_keys.clear();
        self.access_token = None;
        self.verified = None;
        self.lent = false;
        self.unlocked = false;
        self.marked = None;
    }

    fn check_auto_lock(&mut self, lock_minutes: u32) {
        if self.unlocked && lock_minutes > 0 && self.last_activity.elapsed() > Duration::from_secs(lock_minutes as u64 * 60) {
            self.lock();
            store::unmark_open(OPEN);
        }
    }

    fn touch(&mut self) {
        self.last_activity = Instant::now();
        // Written now and then: a minute more or less makes no difference to a restart.
        if self.unlocked && self.marked.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            self.marked = Some(Instant::now());
            store::mark_open(OPEN);
        }
    }
}

/// Here while this vault is open (`store::left_open`).
const OPEN: &str = "bitwarden.open";

fn state() -> &'static Mutex<BwState> {
    static STATE: OnceLock<Mutex<BwState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(BwState::default()))
}

fn load_meta() -> Option<BwMeta> {
    let bytes = std::fs::read(store::home().join(BW_META_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_meta(meta: &BwMeta) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(meta).map_err(|e| e.to_string())?;
    store::save_private(BW_META_FILE, &bytes)
}

pub(crate) fn new_uuid() -> String {
    let mut b = crypto::random_bytes(16);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

/// Derives `(identity_base, api_base)` for official US, EU, or self-hosted Vaultwarden servers.
pub fn endpoints(server: &str) -> Result<(String, String), String> {
    let base = server.trim().trim_end_matches('/');
    if !crypto::is_safe_server_url(base) {
        return Err("server URL must use https:// (or http://localhost for testing)".into());
    }
    let low = base.to_ascii_lowercase();
    if low == "https://vault.bitwarden.com" || low == "https://bitwarden.com" {
        Ok(("https://identity.bitwarden.com".into(), "https://api.bitwarden.com".into()))
    } else if low == "https://vault.bitwarden.eu" || low == "https://bitwarden.eu" {
        Ok(("https://identity.bitwarden.eu".into(), "https://api.bitwarden.eu".into()))
    } else {
        Ok((format!("{base}/identity"), format!("{base}/api")))
    }
}

/// Builds a TLS-verified `ureq::Agent` using `ring` + `webpki-roots` (+ optional custom CA PEM for self-hosted Vaultwarden).
pub fn build_agent(ca_pem_path: &str) -> Result<ureq::Agent, String> {
    // Ensure the configured TLS provider is registered as the process-level CryptoProvider on every platform.
    let _ = crate::tls_provider().install_default();
    let ca_trim = ca_pem_path.trim();
    if !ca_trim.is_empty() {
        let data = std::fs::read(ca_trim).map_err(|e| format!("failed to read CA cert: {e}"))?;
        let mut reader = std::io::Cursor::new(&data);
        let der_certs: Vec<ureq::tls::Certificate<'static>> = rustls_pemfile::certs(&mut reader)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("invalid CA PEM: {e}"))?
            .into_iter()
            .map(|c| ureq::tls::Certificate::from_der(c.as_ref()).to_owned())
            .collect();
        if der_certs.is_empty() {
            return Err("CA PEM file contained no certificates".into());
        }
        let cfg = ureq::Agent::config_builder()
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::Rustls)
                    .root_certs(ureq::tls::RootCerts::new_with_certs(&der_certs))
                    .build(),
            )
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_global(Some(Duration::from_secs(25)))
            .http_status_as_error(false)
            .build();
        return Ok(ureq::Agent::new_with_config(cfg));
    }
    let cfg = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::WebPki)
                .build(),
        )
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(25)))
        .http_status_as_error(false)
        .build();
    Ok(ureq::Agent::new_with_config(cfg))
}

fn device_type() -> &'static str {
    if cfg!(target_os = "macos") {
        "7"
    } else if cfg!(target_os = "windows") {
        "6"
    } else if cfg!(target_os = "ios") {
        "1"
    } else if cfg!(target_os = "android") {
        "0"
    } else {
        "8"
    }
}

fn read_json_body(resp: &mut ureq::http::Response<ureq::Body>) -> Result<(u16, Value), String> {
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().map_err(|e| format!("read body: {e}"))?;
    let val = if text.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }))
    };
    Ok((status, val))
}

fn server_error_msg(status: u16, body: &Value) -> String {
    for path in [
        body.get("ErrorModel").and_then(|e| e.get("Message")),
        body.get("error_description"),
        body.get("message"),
        body.get("error"),
    ] {
        if let Some(s) = path.and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                return s.to_string();
            }
        }
    }
    if let Some(raw) = body.get("raw").and_then(|v| v.as_str()) {
        if !raw.trim().is_empty() && raw.len() < 200 {
            return format!("server returned HTTP {status}: {}", raw.trim());
        }
    }
    format!("server returned HTTP {status}")
}

pub fn prelogin(server: &str, email: &str, ca_pem: &str) -> Result<Prelogin, String> {
    let (identity, _) = endpoints(server)?;
    let agent = build_agent(ca_pem)?;
    let mut resp = agent
        .post(&format!("{identity}/accounts/prelogin"))
        .header("User-Agent", crate::brand::AGENT)
        .header("Bitwarden-Client-Name", "desktop")
        .header("Bitwarden-Client-Version", "2026.1.0")
        .send_json(json!({ "email": email.trim().to_ascii_lowercase() }))
        .map_err(|e| format!("could not reach server: {e}"))?;
    let (status, body) = read_json_body(&mut resp)?;
    if status >= 400 {
        return Err(server_error_msg(status, &body));
    }
    Ok(Prelogin {
        kdf: body["kdf"].as_u64().or_else(|| body["Kdf"].as_u64()).unwrap_or(0) as u32,
        kdf_iterations: body["kdfIterations"]
            .as_u64()
            .or_else(|| body["KdfIterations"].as_u64())
            .unwrap_or(600_000) as u32,
        kdf_memory: body["kdfMemory"].as_u64().or_else(|| body["KdfMemory"].as_u64()).map(|v| v as u32),
        kdf_parallelism: body["kdfParallelism"].as_u64().or_else(|| body["KdfParallelism"].as_u64()).map(|v| v as u32),
    })
}

fn derive_master_key(password: &str, email_lower: &str, kdf: u32, iterations: u32, memory: Option<u32>, parallelism: Option<u32>) -> Result<Zeroizing<[u8; 32]>, String> {
    match kdf {
        0 => Ok(crypto::derive_master_key_pbkdf2(password, email_lower, iterations)),
        1 => crypto::derive_master_key_argon2id(password, email_lower, memory.unwrap_or(64), iterations.max(1), parallelism.unwrap_or(4)),
        other => Err(format!("unsupported KDF type: {other}")),
    }
}

fn unwrap_sym_key(master_key: &[u8; 32], protected_key: &str) -> Result<Zeroizing<[u8; 64]>, String> {
    let (enc, mac) = crypto::stretch_master_key(master_key);
    let raw = crypto::decrypt_cipher_string(&enc, &mac, protected_key)?;
    if raw.len() != 64 {
        return Err("invalid symmetric key length".into());
    }
    let mut out = Zeroizing::new([0u8; 64]);
    out.copy_from_slice(&raw);
    Ok(out)
}

fn provider_name(id: u8) -> &'static str {
    match id {
        0 => "Authenticator app (TOTP)",
        1 => "Email",
        2 => "Duo",
        3 => "YubiKey",
        7 => "WebAuthn",
        _ => "Two-factor code",
    }
}

fn form_encode(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// Authenticates directly against Bitwarden or self-hosted Vaultwarden, unwraps keys, and syncs ciphers.
pub fn login(
    server: &str,
    email: &str,
    master_password: &str,
    two_factor: Option<(u8, &str)>,
    ca_pem: &str,
) -> Result<LoginOutcome, String> {
    let server = server.trim().trim_end_matches('/');
    let email_clean = email.trim().to_ascii_lowercase();
    if email_clean.is_empty() || master_password.is_empty() {
        return Err("enter both email and master password".into());
    }
    let (identity, _) = endpoints(server)?;
    let pre = prelogin(server, &email_clean, ca_pem)?;
    let master_key = derive_master_key(master_password, &email_clean, pre.kdf, pre.kdf_iterations, pre.kdf_memory, pre.kdf_parallelism)?;
    let password_hash = crypto::derive_master_password_hash(&master_key, master_password);

    let device_id = load_meta()
        .map(|m| m.device_id)
        .filter(|d| !d.is_empty())
        .unwrap_or_else(new_uuid);

    let mut form_fields: Vec<(&str, &str)> = vec![
        ("grant_type", "password"),
        ("username", &email_clean),
        ("password", &password_hash),
        ("scope", "api offline_access"),
        ("client_id", "desktop"),
        ("deviceType", device_type()),
        ("deviceIdentifier", &device_id),
        ("deviceName", crate::brand::DEVICE),
    ];
    let provider_str;
    if let Some((prov, token)) = two_factor {
        provider_str = prov.to_string();
        form_fields.push(("twoFactorProvider", &provider_str));
        form_fields.push(("twoFactorToken", token.trim()));
        form_fields.push(("twoFactorRemember", "1"));
    }
    let body_str = Zeroizing::new(form_encode(&form_fields));
    let agent = build_agent(ca_pem)?;
    let mut resp = agent
        .post(&format!("{identity}/connect/token"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("User-Agent", crate::brand::AGENT)
        .header("Bitwarden-Client-Name", "desktop")
        .header("Bitwarden-Client-Version", "2026.1.0")
        .send(body_str.as_str())
        .map_err(|e| format!("could not sign in: {e}"))?;
    let (status, val) = read_json_body(&mut resp)?;
    if status == 400 {
        if let Some(map) = val.get("TwoFactorProviders2").and_then(|v| v.as_object()) {
            let mut providers: Vec<TwoFactorProvider> = map
                .keys()
                .filter_map(|k| k.parse::<u8>().ok())
                .map(|id| TwoFactorProvider { id, name: provider_name(id).into() })
                .collect();
            providers.sort_by_key(|p| p.id);
            if !providers.is_empty() {
                return Ok(LoginOutcome::TwoFactorRequired { providers });
            }
        }
    }
    if status >= 400 {
        return Err(server_error_msg(status, &val));
    }
    let access_token = val["access_token"].as_str().ok_or("missing access_token")?.to_string();
    let refresh_token = val["refresh_token"].as_str().unwrap_or("").to_string();
    let expires_in = val["expires_in"].as_u64().unwrap_or(3600);
    let protected_key = val["Key"].as_str().or_else(|| val["key"].as_str()).ok_or("missing vault Key in response")?.to_string();
    let protected_private_key = val["PrivateKey"].as_str().or_else(|| val["privateKey"].as_str()).unwrap_or("").to_string();

    let sym_key = unwrap_sym_key(&master_key, &protected_key)?;
    let meta = BwMeta {
        server: server.to_string(),
        email: email_clean.clone(),
        user_id: String::new(),
        device_id,
        kdf: pre.kdf,
        kdf_iterations: pre.kdf_iterations,
        kdf_memory: pre.kdf_memory,
        kdf_parallelism: pre.kdf_parallelism,
        last_sync: 0,
        protected_key,
        protected_private_key,
        refresh_token,
        ca_pem: ca_pem.trim().to_string(),
    };
    save_meta(&meta)?;
    {
        let mut st = state().lock().unwrap();
        st.sync_home();
        st.meta = Some(meta);
        st.access_token = Some(Zeroizing::new(access_token));
        st.token_expires_at = Instant::now() + Duration::from_secs(expires_in.saturating_sub(60));
        st.sym_key = Some(sym_key);
        st.unlocked = true;
        st.lent = false;
        st.verified = Some(Instant::now());
        st.touch();
    }
    // Persist server/email in settings.json for cross-platform consistency.
    let mut s = store::load_settings();
    s.bitwarden_server = server.to_string();
    s.bitwarden_email = email_clean;
    s.bitwarden_ca_pem = ca_pem.trim().to_string();
    store::save("settings.json", &s);

    let count = sync()?;
    Ok(LoginOutcome::Ok { count })
}

fn refresh_access_token(meta: &BwMeta) -> Result<(Zeroizing<String>, u64, String), String> {
    if meta.refresh_token.is_empty() {
        return Err("session expired; sign in again".into());
    }
    let (identity, _) = endpoints(&meta.server)?;
    let agent = build_agent(&meta.ca_pem)?;
    let body_str = Zeroizing::new(form_encode(&[
        ("grant_type", "refresh_token"),
        ("refresh_token", &meta.refresh_token),
        ("client_id", "desktop"),
    ]));
    let mut resp = agent
        .post(&format!("{identity}/connect/token"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("User-Agent", crate::brand::AGENT)
        .send(body_str.as_str())
        .map_err(|e| format!("token refresh failed: {e}"))?;
    let (status, val) = read_json_body(&mut resp)?;
    if status >= 400 {
        return Err(server_error_msg(status, &val));
    }
    let token = val["access_token"].as_str().ok_or("missing refreshed access_token")?.to_string();
    let expires_in = val["expires_in"].as_u64().unwrap_or(3600);
    let new_refresh = val["refresh_token"].as_str().unwrap_or(&meta.refresh_token).to_string();
    Ok((Zeroizing::new(token), expires_in, new_refresh))
}

fn ensure_token() -> Result<(BwMeta, Zeroizing<String>), String> {
    let (meta, need_refresh, existing) = {
        let mut st = state().lock().unwrap();
        st.sync_home();
        let meta = st.meta.clone().or_else(load_meta).ok_or("not signed in to Bitwarden")?;
        let need = st.access_token.is_none() || Instant::now() >= st.token_expires_at;
        (meta, need, st.access_token.clone())
    };
    if !need_refresh {
        if let Some(tok) = existing {
            return Ok((meta, tok));
        }
    }
    let (tok, expires_in, new_refresh) = refresh_access_token(&meta)?;
    let mut updated = meta.clone();
    updated.refresh_token = new_refresh;
    let _ = save_meta(&updated);
    let mut st = state().lock().unwrap();
    st.meta = Some(updated.clone());
    st.access_token = Some(tok.clone());
    st.token_expires_at = Instant::now() + Duration::from_secs(expires_in.saturating_sub(60));
    Ok((updated, tok))
}

fn decrypt_opt(enc: &[u8; 32], mac: &[u8; 32], val: &Value) -> String {
    match val.as_str() {
        Some(s) if !s.is_empty() => crypto::decrypt_string(enc, mac, s).map(|z| z.to_string()).unwrap_or_default(),
        _ => String::new(),
    }
}

/// The key an item is locked with: its own if it has one (itself locked with the organization's or the
/// user's), else that one. None when it can't be opened, so nothing is ever written with the wrong key.
fn key_for(
    sym_key: &[u8; 64],
    org_keys: &HashMap<String, Zeroizing<[u8; 64]>>,
    org_id: Option<&str>,
    item_key: Option<&str>,
) -> Option<Zeroizing<[u8; 64]>> {
    let outer = match org_id {
        Some(oid) => org_keys.get(oid)?.clone(),
        None => Zeroizing::new(*sym_key),
    };
    let Some(locked) = item_key.filter(|k| !k.is_empty()) else { return Some(outer) };
    let (enc, mac) = crypto::split_sym_key(&outer);
    let raw = crypto::decrypt_cipher_string(&enc, &mac, locked).ok()?;
    let mut own = Zeroizing::new([0u8; 64]);
    if raw.len() != own.len() {
        return None;
    }
    own.copy_from_slice(&raw);
    Some(own)
}

/// Older servers answer with `Login`, newer with `login`: every name with a small first letter.
fn small_names(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.into_iter()
                .map(|(k, v)| {
                    let mut c = k.chars();
                    let k = c.next().map(|f| f.to_ascii_lowercase().to_string() + c.as_str()).unwrap_or_default();
                    (k, small_names(v))
                })
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(small_names).collect()),
        v => v,
    }
}

/// An item as the server has it, with a new user name and password and nothing else changed. The server
/// replaces the whole item with what it is sent, so all it holds has to go back: name, notes, two-factor
/// key, folder, custom fields, passkeys, addresses, its own key. The password it had joins its history.
fn with_password(now: &Value, entry: &VaultEntry, key: &[u8; 64], when: &str) -> Result<Value, String> {
    let (enc, mac) = crypto::split_sym_key(key);
    let mut login = now["login"].clone();
    if !login.is_object() {
        return Err("this Bitwarden item is not a login".into());
    }
    let mut history = now["passwordHistory"].as_array().cloned().unwrap_or_default();
    let was = decrypt_opt(&enc, &mac, &login["password"]);
    if !entry.pass.is_empty() && entry.pass != was {
        if !was.is_empty() {
            history.insert(0, json!({ "password": login["password"], "lastUsedDate": when }));
            history.truncate(5);
        }
        login["password"] = encrypt_opt(&enc, &mac, &entry.pass)?;
        login["passwordRevisionDate"] = json!(when);
    }
    if !entry.user.is_empty() && entry.user != decrypt_opt(&enc, &mac, &login["username"]) {
        login["username"] = encrypt_opt(&enc, &mac, &entry.user)?;
    }
    let mut out = json!({ "type": 1, "login": login, "passwordHistory": history, "lastKnownRevisionDate": now["revisionDate"] });
    for k in ["name", "notes", "favorite", "reprompt", "folderId", "organizationId", "key", "fields", "archivedDate"] {
        if !now[k].is_null() {
            out[k] = now[k].clone();
        }
    }
    Ok(out)
}

/// The same, with everything a form shows. Only what differs from `was`, which the form was filled with,
/// is sent: a newer password or note on the server isn't undone by an edit of something else.
fn with_details(now: &Value, was: &VaultEntry, entry: &VaultEntry, key: &[u8; 64], when: &str) -> Result<Value, String> {
    let (enc, mac) = crypto::split_sym_key(key);
    let new = |a: &str, b: &str| if a == b { String::new() } else { b.to_string() };
    let changed = VaultEntry { user: new(&was.user, &entry.user), pass: new(&was.pass, &entry.pass), ..Default::default() };
    let mut out = with_password(now, &changed, key, when)?;
    if was.user != entry.user {
        out["login"]["username"] = encrypt_opt(&enc, &mac, &entry.user)?;
    }
    if was.totp != entry.totp {
        out["login"]["totp"] = encrypt_opt(&enc, &mac, &entry.totp)?;
    }
    if was.notes != entry.notes {
        out["notes"] = encrypt_opt(&enc, &mac, &entry.notes)?;
    }
    if was.name != entry.name && !entry.name.trim().is_empty() {
        out["name"] = encrypt_opt(&enc, &mac, &entry.name)?;
    }
    if was.uris != entry.uris {
        let mut uris = out["login"]["uris"].as_array().cloned().unwrap_or_default();
        // The one the form showed: found by what it says, as the server may have others before it now.
        let at = was.uris.first().and_then(|w| uris.iter().position(|u| decrypt_opt(&enc, &mac, &u["uri"]) == w.uri));
        if entry.uris.len() < was.uris.len() {
            if let Some(i) = at { uris.remove(i); }
        } else if let Some(u) = entry.uris.first() {
            use sha2::Digest;
            let mut one = at.map_or_else(|| json!({ "match": null }), |i| uris[i].clone());
            one["uri"] = json!(crypto::encrypt_type2(&enc, &mac, u.uri.as_bytes())?);
            // Bitwarden's apps leave out a site whose checksum isn't its own.
            one["uriChecksum"] = json!(crypto::encrypt_type2(&enc, &mac, B64.encode(sha2::Sha256::digest(u.uri.as_bytes())).as_bytes())?);
            match at { Some(i) => uris[i] = one, None => uris.insert(0, one) }
        }
        out["login"]["uris"] = json!(uris);
    }
    Ok(out)
}

/// A login's passkeys, opened. Bitwarden's own apps make P-256 keys; one of another kind is left out.
fn read_passkeys(enc: &[u8; 32], mac: &[u8; 32], login: &Value) -> Vec<Passkey> {
    let all = small_names(login.clone())["fido2Credentials"].take();
    let read = |c: &Value| {
        let x = |k: &str| Zeroizing::new(decrypt_opt(enc, mac, &c[k]));
        let bytes = |k: &str| B64URL.decode(x(k).trim_end_matches('=')).ok();
        if x("keyCurve").as_str() != "P-256" || x("keyAlgorithm").as_str() != "ECDSA" {
            return None;
        }
        let stored_id = x("credentialId").to_string();
        Some(Passkey {
            id: passkey::stored_bytes(&stored_id)?,
            stored_id,
            rp: x("rpId").to_string(),
            rp_name: x("rpName").to_string(),
            handle: bytes("userHandle")?,
            user: x("userName").to_string(),
            display: x("userDisplayName").to_string(),
            key: Zeroizing::new(bytes("keyValue")?),
            // One that can't be read must not start again from nought: a site takes that for a copy.
            counter: x("counter").parse().ok()?,
            discoverable: x("discoverable").as_str() == "true",
        })
    };
    all.as_array().into_iter().flatten().filter_map(read).collect()
}

/// Puts a passkey in a login as Bitwarden writes one. Of one that is there already only the count changes;
/// a new one takes the place of the same account's on the same site, and any other stays.
fn put_passkey(login: &mut Value, p: &Passkey, enc: &[u8; 32], mac: &[u8; 32], when: &str) -> Result<(), String> {
    let mut all = login["fido2Credentials"].as_array().cloned().unwrap_or_default();
    let is = |c: &Value, k: &str, v: &str| decrypt_opt(enc, mac, &c[k]) == v;
    let lock = |s: &str| encrypt_opt(enc, mac, s);
    if let Some(c) = all.iter_mut().find(|c| is(c, "credentialId", &p.stored_id)) {
        c["counter"] = lock(&p.counter.to_string())?;
    } else {
        let handle = B64URL.encode(&p.handle);
        all.retain(|c| !(is(c, "rpId", &p.rp) && decrypt_opt(enc, mac, &c["userHandle"]).trim_end_matches('=') == handle));
        all.insert(0, json!({
            "credentialId": lock(&p.stored_id)?, "keyType": lock("public-key")?, "keyAlgorithm": lock("ECDSA")?, "keyCurve": lock("P-256")?,
            "keyValue": lock(&Zeroizing::new(B64URL.encode(&*p.key)))?, "rpId": lock(&p.rp)?, "userHandle": lock(&handle)?, "userName": lock(&p.user)?,
            "counter": lock(&p.counter.to_string())?, "rpName": lock(&p.rp_name)?, "userDisplayName": lock(&p.display)?,
            "discoverable": lock(if p.discoverable { "true" } else { "false" })?, "creationDate": when,
        }));
    }
    login["fido2Credentials"] = json!(all);
    Ok(())
}

/// The unlocked logins, and whether the master password was given in the last five minutes.
pub(crate) fn peek<T>(f: impl FnOnce(&[VaultEntry], bool) -> T) -> Result<T, String> {
    let minutes = store::load_settings().vault_lock_minutes;
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(minutes);
    if !st.unlocked && !st.lent {
        return Err("locked".into());
    }
    st.touch();
    let verified = st.verified.is_some_and(|t| t.elapsed() < Duration::from_secs(300));
    Ok(f(&st.entries, verified))
}

/// A time as the server writes it: 2026-12-21T18:05:09.000Z.
pub(crate) fn iso(secs: u64) -> String {
    let (days, s) = ((secs / 86_400) as i64, secs % 86_400);
    // Days to a date, by Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.000Z", s / 3_600, s / 60 % 60, s % 60)
}

fn parse_sync_json(
    sync_val: &Value,
    sym_key: &[u8; 64],
) -> (HashMap<String, Zeroizing<[u8; 64]>>, Vec<VaultEntry>) {
    let (enc, mac) = crypto::split_sym_key(sym_key);
    let mut org_keys: HashMap<String, Zeroizing<[u8; 64]>> = HashMap::new();
    // Unwrap user RSA private key to decrypt any organization symmetric keys.
    let priv_key_b64 = sync_val["profile"]["privateKey"].as_str().or_else(|| sync_val["Profile"]["PrivateKey"].as_str());
    let priv_der = priv_key_b64.and_then(|s| crypto::decrypt_cipher_string(&enc, &mac, s).ok());
    if let (Some(der), Some(orgs)) = (
        priv_der.as_ref(),
        sync_val["profile"]["organizations"].as_array().or_else(|| sync_val["Profile"]["Organizations"].as_array()),
    ) {
        for org in orgs {
            let oid = org["id"].as_str().or_else(|| org["Id"].as_str()).unwrap_or("");
            let okey_cs = org["key"].as_str().or_else(|| org["Key"].as_str()).unwrap_or("");
            if !oid.is_empty() && !okey_cs.is_empty() {
                if let Ok(raw) = crypto::decrypt_rsa_cipher_string(der, okey_cs) {
                    if raw.len() == 64 {
                        let mut k = Zeroizing::new([0u8; 64]);
                        k.copy_from_slice(&raw);
                        org_keys.insert(oid.to_string(), k);
                    }
                }
            }
        }
    }

    let mut entries = Vec::new();
    let ciphers = sync_val["ciphers"].as_array().or_else(|| sync_val["Ciphers"].as_array());
    for c in ciphers.into_iter().flatten() {
        let typ = c["type"].as_u64().or_else(|| c["Type"].as_u64()).unwrap_or(0);
        if typ != 1 {
            continue;
        }
        // Skip deleted items in trash.
        let deleted = !c["deletedDate"].is_null() || !c["DeletedDate"].is_null();
        if deleted {
            continue;
        }
        let id = c["id"].as_str().or_else(|| c["Id"].as_str()).unwrap_or("").to_string();
        if id.is_empty() {
            continue;
        }
        let org_id = c["organizationId"]
            .as_str()
            .or_else(|| c["OrganizationId"].as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let own = c["key"].as_str().or_else(|| c["Key"].as_str());
        let Some(k) = key_for(sym_key, &org_keys, org_id.as_deref(), own) else { continue };
        let (c_enc, c_mac) = crypto::split_sym_key(&k);
        let name = decrypt_opt(&c_enc, &c_mac, if !c["name"].is_null() { &c["name"] } else { &c["Name"] });
        let notes = decrypt_opt(&c_enc, &c_mac, if !c["notes"].is_null() { &c["notes"] } else { &c["Notes"] });
        let favorite = c["favorite"].as_bool().or_else(|| c["Favorite"].as_bool()).unwrap_or(false);
        let login = if !c["login"].is_null() { &c["login"] } else { &c["Login"] };
        let user = decrypt_opt(&c_enc, &c_mac, if !login["username"].is_null() { &login["username"] } else { &login["Username"] });
        let pass = decrypt_opt(&c_enc, &c_mac, if !login["password"].is_null() { &login["password"] } else { &login["Password"] });
        let totp = decrypt_opt(&c_enc, &c_mac, if !login["totp"].is_null() { &login["totp"] } else { &login["Totp"] });
        let uris_val = login["uris"].as_array().or_else(|| login["Uris"].as_array());
        let uris: Vec<VaultUri> = uris_val
            .into_iter()
            .flatten()
            .filter_map(|u| {
                let raw_uri = decrypt_opt(&c_enc, &c_mac, if !u["uri"].is_null() { &u["uri"] } else { &u["Uri"] });
                if raw_uri.is_empty() {
                    return None;
                }
                let match_mode = u["match"].as_u64().or_else(|| u["Match"].as_u64()).unwrap_or(0) as u8;
                Some(VaultUri { uri: raw_uri, match_mode })
            })
            .collect();
        entries.push(VaultEntry {
            id,
            name,
            uris,
            user,
            pass,
            totp,
            notes,
            favorite,
            created: 0,
            updated: store::now(),
            source: "bitwarden".into(),
            org_id,
            passkeys: read_passkeys(&c_enc, &c_mac, login),
            reprompt: c["reprompt"].as_u64().or_else(|| c["Reprompt"].as_u64()).unwrap_or(0) != 0,
        });
    }
    (org_keys, entries)
}

/// Fetches the latest encrypted vault from Bitwarden/Vaultwarden, caches it on disk, and decrypts into memory.
pub fn sync() -> Result<usize, String> {
    let (meta, token) = ensure_token()?;
    let sym_key = {
        let st = state().lock().unwrap();
        st.sym_key.clone().ok_or("Bitwarden vault is locked")?
    };
    let (_, api) = endpoints(&meta.server)?;
    let agent = build_agent(&meta.ca_pem)?;
    let mut resp = agent
        .get(&format!("{api}/sync"))
        .header("Authorization", &format!("Bearer {}", token.as_str()))
        .header("User-Agent", crate::brand::AGENT)
        .header("Bitwarden-Client-Name", "desktop")
        .header("Bitwarden-Client-Version", "2026.1.0")
        .call()
        .map_err(|e| format!("sync failed: {e}"))?;
    let (status, sync_val) = read_json_body(&mut resp)?;
    if status >= 400 {
        return Err(server_error_msg(status, &sync_val));
    }
    // Cache raw server JSON (all secrets inside remain Bitwarden-encrypted!).
    if let Ok(bytes) = serde_json::to_vec(&sync_val) {
        let _ = store::save_private(BW_CACHE_FILE, &bytes);
    }
    let (org_keys, entries) = parse_sync_json(&sync_val, &sym_key);
    let count = entries.len();
    let mut updated = meta.clone();
    updated.last_sync = store::now();
    if let Some(uid) = sync_val["profile"]["id"].as_str().or_else(|| sync_val["Profile"]["Id"].as_str()) {
        updated.user_id = uid.to_string();
    }
    if let Some(pk) = sync_val["profile"]["key"].as_str().or_else(|| sync_val["Profile"]["Key"].as_str()) {
        updated.protected_key = pk.to_string();
    }
    if let Some(ppk) = sync_val["profile"]["privateKey"].as_str().or_else(|| sync_val["Profile"]["PrivateKey"].as_str()) {
        updated.protected_private_key = ppk.to_string();
    }
    let _ = save_meta(&updated);
    let mut st = state().lock().unwrap();
    st.meta = Some(updated);
    // Locked while this was on its way: it stays locked.
    if st.sym_key.is_none() {
        return Err("Bitwarden vault is locked".into());
    }
    st.org_keys = org_keys;
    st.entries = entries;
    // Lent for a passkey, it stays locked to the rest.
    st.unlocked = !st.lent;
    st.touch();
    Ok(count)
}

/// The key to the open vault, for the system's keyring or keystore to hold where passkeys are to work
/// without the master password.
pub fn vault_key() -> Option<Zeroizing<[u8; 64]>> {
    let st = state().lock().unwrap();
    st.sym_key.clone().filter(|_| st.unlocked)
}

/// Does `f` with the vault open. Locked, it is opened with `key` for this alone and shut after: passwords
/// stay locked throughout. A key that isn't this account's (any more) opens nothing.
pub(crate) fn lend<T>(key: Option<&[u8]>, f: impl FnOnce() -> T) -> T {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let locked = || {
        let mut st = state().lock().unwrap();
        st.sync_home();
        st.check_auto_lock(store::load_settings().vault_lock_minutes);
        !st.unlocked
    };
    if let Some(key) = key.and_then(|k| <&[u8; 64]>::try_from(k).ok()).filter(|_| locked()) {
        if let Some((meta, val)) = load_meta().zip(load_cache()) {
            if opens(&meta, key) {
                let (org_keys, entries) = parse_sync_json(&val, key);
                let mut st = state().lock().unwrap();
                if !st.unlocked {
                    st.meta = Some(meta);
                    st.sym_key = Some(Zeroizing::new(*key));
                    st.org_keys = org_keys;
                    st.entries = entries;
                    st.lent = true;
                }
            }
        }
    }
    let out = f();
    let mut st = state().lock().unwrap();
    if st.lent {
        st.lock();
    }
    out
}

/// Opens the vault at a start with the key the system's keyring kept, if it was open when the browser closed
/// (`vault_stay_open`). The master password wasn't given: what asks for it still does.
pub fn resume(key: &[u8]) -> bool {
    let s = store::load_settings();
    let Ok(key) = <&[u8; 64]>::try_from(key) else { return false };
    if !s.vault_stay_open || !store::left_open(OPEN, s.vault_lock_minutes) {
        return false;
    }
    let Some((meta, val)) = load_meta().zip(load_cache()).filter(|(m, _)| opens(m, key)) else { return false };
    let (org_keys, entries) = parse_sync_json(&val, key);
    let mut st = state().lock().unwrap();
    st.sync_home();
    if !st.unlocked {
        st.meta = Some(meta);
        st.sym_key = Some(Zeroizing::new(*key));
        st.org_keys = org_keys;
        st.entries = entries;
        st.unlocked = true;
        st.lent = false;
        st.touch();
    }
    true
}

/// Whether a kept key is still the account's: it opens the account's private key.
fn opens(meta: &BwMeta, key: &[u8; 64]) -> bool {
    let (enc, mac) = crypto::split_sym_key(key);
    crypto::decrypt_cipher_string(&enc, &mac, &meta.protected_private_key).is_ok()
}

fn load_cache() -> Option<Value> {
    serde_json::from_slice(&std::fs::read(store::home().join(BW_CACHE_FILE)).ok()?).ok()
}

/// Unlocks a previously signed-in Bitwarden/Vaultwarden vault from its encrypted local cache using the master password.
pub fn unlock_cached(master_password: &str) -> Result<usize, String> {
    if master_password.is_empty() {
        return Err("enter your master password".into());
    }
    let meta = load_meta().ok_or("not signed in to Bitwarden")?;
    let master_key = derive_master_key(master_password, &meta.email, meta.kdf, meta.kdf_iterations, meta.kdf_memory, meta.kdf_parallelism)?;
    // Its seal doesn't open with another key: that is all a wrong password looks like here.
    let sym_key = unwrap_sym_key(&master_key, &meta.protected_key).map_err(|_| "the master password is wrong")?;
    let (org_keys, entries) = if let Ok(bytes) = std::fs::read(store::home().join(BW_CACHE_FILE)) {
        let val: Value = serde_json::from_slice(&bytes).map_err(|e| format!("cache json: {e}"))?;
        parse_sync_json(&val, &sym_key)
    } else {
        (HashMap::new(), vec![])
    };
    let count = entries.len();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.meta = Some(meta);
    st.sym_key = Some(sym_key);
    st.org_keys = org_keys;
    st.entries = entries;
    st.unlocked = true;
    st.lent = false;
    st.verified = Some(Instant::now());
    st.touch();
    Ok(count)
}

pub fn lock() {
    let mut st = state().lock().unwrap();
    st.lock();
    store::unmark_open(OPEN);
}

pub fn logout() {
    let mut st = state().lock().unwrap();
    st.lock();
    st.meta = None;
    store::unmark_open(OPEN);
    let _ = std::fs::remove_file(store::home().join(BW_META_FILE));
    let _ = std::fs::remove_file(store::home().join(BW_CACHE_FILE));
}

pub fn status() -> BwStatus {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    let meta = st.meta.clone().or_else(load_meta);
    let connected = meta.is_some();
    let (server, email, last_sync) = match meta {
        Some(m) => (m.server, m.email, m.last_sync),
        None => (s.bitwarden_server, s.bitwarden_email, 0),
    };
    let health = if st.unlocked { crate::vault::compute_health(&st.entries) } else { HealthReport::default() };
    BwStatus {
        connected,
        unlocked: st.unlocked,
        server,
        email,
        last_sync,
        count: if st.unlocked { st.entries.len() } else { 0 },
        health,
    }
}

pub fn list_for_url(page_url: &str, require_https: bool) -> Result<Vec<VaultSummary>, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for e in &st.entries {
        if !e.pass.is_empty() {
            *counts.entry(e.pass.as_str()).or_insert(0) += 1;
        }
    }
    // A login with only a passkey has nothing to fill in.
    let fillable = st.entries.iter().filter(|e| !e.pass.is_empty() || e.passkeys.is_empty());
    Ok(crate::vault::for_page(fillable, page_url, require_https)
        .into_iter()
        .map(|(e, on)| VaultSummary {
            on,
            id: e.id.clone(),
            name: if e.name.is_empty() { e.host() } else { e.name.clone() },
            host: e.host(),
            url: e.uris.first().map(|u| u.uri.clone()).unwrap_or_default(),
            user: e.user.clone(),
            has_totp: !e.totp.trim().is_empty(),
            has_passkey: !e.passkeys.is_empty(),
            favorite: e.favorite,
            is_weak: !e.pass.is_empty() && e.pass.len() < 12,
            is_reused: !e.pass.is_empty() && counts.get(e.pass.as_str()).copied().unwrap_or(0) > 1,
            source: "bitwarden".into(),
        })
        .collect())
}

pub fn search(query: &str) -> Result<Vec<VaultSummary>, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for e in &st.entries {
        if !e.pass.is_empty() {
            *counts.entry(e.pass.as_str()).or_insert(0) += 1;
        }
    }
    let q = query.trim().to_ascii_lowercase();
    let mut out: Vec<VaultSummary> = st
        .entries
        .iter()
        .filter(|e| {
            if q.is_empty() {
                return true;
            }
            let hay = format!("{} {} {}", e.name, e.host(), e.user).to_ascii_lowercase();
            q.split_whitespace().all(|w| hay.contains(w))
        })
        .map(|e| VaultSummary {
            id: e.id.clone(),
            name: if e.name.is_empty() { e.host() } else { e.name.clone() },
            host: e.host(),
            url: e.uris.first().map(|u| u.uri.clone()).unwrap_or_default(),
            user: e.user.clone(),
            has_totp: !e.totp.trim().is_empty(),
            has_passkey: !e.passkeys.is_empty(),
            favorite: e.favorite,
            is_weak: !e.pass.is_empty() && e.pass.len() < 12,
            is_reused: !e.pass.is_empty() && counts.get(e.pass.as_str()).copied().unwrap_or(0) > 1,
            source: "bitwarden".into(),
            on: String::new(),
        })
        .collect();
    out.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.host.cmp(&b.host)).then_with(|| a.user.cmp(&b.user)));
    Ok(out)
}

/// The whole login, to fill a form with.
pub fn get_entry(id: &str) -> Result<VaultEntry, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    st.entries.iter().find(|e| e.id == id).cloned().ok_or_else(|| "entry not found".into())
}

pub fn get_secret(id: &str, verify_url: Option<&str>, require_https: bool) -> Result<VaultSecret, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    let e = st.entries.iter().find(|x| x.id == id).ok_or("entry not found")?;
    if let Some(url) = verify_url {
        if !e.uris.iter().any(|u| crypto::same_site(url, &u.uri, u.match_mode, require_https)) {
            return Err("entry does not match this site".into());
        }
    }
    let (totp_code, totp_ttl) = if !e.totp.trim().is_empty() {
        match crypto::totp_now(&e.totp, store::now()) {
            Ok((c, r)) => (Some(c), Some(r)),
            Err(_) => (None, None),
        }
    } else {
        (None, None)
    };
    Ok(VaultSecret {
        user: Zeroizing::new(e.user.clone()),
        pass: Zeroizing::new(e.pass.clone()),
        totp_code,
        totp_ttl,
    })
}

fn encrypt_opt(enc: &[u8; 32], mac: &[u8; 32], s: &str) -> Result<Value, String> {
    if s.is_empty() {
        Ok(Value::Null)
    } else {
        Ok(Value::String(crypto::encrypt_type2(enc, mac, s.as_bytes())?))
    }
}

/// Creates a Login cipher directly on Bitwarden/Vaultwarden, or gives one that is there a new user name
/// and password, leaving the rest of it as it is.
/// Returns `(cipher_id, previous_entry)` for full Undo support.
pub fn save_cipher(entry: VaultEntry) -> Result<(String, Option<VaultEntry>), String> {
    save_login(entry, None, false)
}

/// Saves what a form changed in the login it names: its name, site, two-factor secret and notes too.
pub fn edit_cipher(new: VaultEntry) -> Result<(String, Option<VaultEntry>), String> {
    let was = get_entry(&new.id)?;
    save_login(vault::edited(&was, new), None, true)
}

/// Puts a passkey in the login `entry` names, or in a new one made of `entry` if it names none.
pub(crate) fn save_passkey(entry: VaultEntry, p: &Passkey) -> Result<(), String> {
    save_login(entry, Some(p), false).map(|_| ())
}

fn save_login(entry: VaultEntry, passkey: Option<&Passkey>, edit: bool) -> Result<(String, Option<VaultEntry>), String> {
    let (meta, token) = ensure_token()?;
    let (sym_key, org_keys, existing) = {
        let mut st = state().lock().unwrap();
        st.sync_home();
        if !st.unlocked && !(st.lent && passkey.is_some()) {
            return Err("Bitwarden vault is locked".into());
        }
        st.touch();
        let prev = if !entry.id.is_empty() {
            st.entries.iter().find(|e| e.id == entry.id).cloned()
        } else if passkey.is_some() {
            None // a passkey with no login named gets one of its own
        } else {
            let h = entry.host();
            st.entries.iter().find(|e| !h.is_empty() && e.host() == h && e.user == entry.user).cloned()
        };
        (st.sym_key.clone().unwrap(), st.org_keys.clone(), prev)
    };
    let (_, api) = endpoints(&meta.server)?;
    let agent = build_agent(&meta.ca_pem)?;
    const NO_KEY: &str = "this login's key could not be opened, so it was left as it is";

    // The item as it is on the server now, not as it was at the last sync. One deleted since is saved anew.
    let mut on_server = None;
    if let Some(prev) = &existing {
        let mut resp = agent
            .get(&format!("{api}/ciphers/{}", prev.id))
            .header("Authorization", &format!("Bearer {}", token.as_str()))
            .header("User-Agent", crate::brand::AGENT)
            .call()
            .map_err(|e| format!("update failed: {e}"))?;
        let (status, body) = read_json_body(&mut resp)?;
        if status >= 400 && status != 404 {
            return Err(server_error_msg(status, &body));
        }
        on_server = Some(small_names(body)).filter(|b| status != 404 && b["deletedDate"].is_null());
    }
    if passkey.is_some() && existing.is_some() && on_server.is_none() {
        return Err("this login was deleted".into());
    }
    let existing = existing.filter(|_| on_server.is_some());

    let org_id = entry.org_id.as_deref().filter(|_| on_server.is_none());
    let k = key_for(&sym_key, &org_keys, org_id, None).ok_or(NO_KEY)?;
    let (enc, mac) = crypto::split_sym_key(&k);

    let name_str = if entry.name.trim().is_empty() { entry.host() } else { entry.name.clone() };
    let mut uris_json = Vec::new();
    for u in &entry.uris {
        if !u.uri.trim().is_empty() {
            uris_json.push(json!({
                "match": u.match_mode,
                "uri": crypto::encrypt_type2(&enc, &mac, u.uri.as_bytes())?,
            }));
        }
    }
    let mut payload = json!({
        "type": 1,
        "reprompt": 0,
        "folderId": Value::Null,
        "organizationId": org_id,
        "encryptedFor": meta.user_id,
        "name": crypto::encrypt_type2(&enc, &mac, name_str.as_bytes())?,
        "notes": encrypt_opt(&enc, &mac, &entry.notes)?,
        "favorite": entry.favorite,
        "login": {
            "username": encrypt_opt(&enc, &mac, &entry.user)?,
            "password": encrypt_opt(&enc, &mac, &entry.pass)?,
            "totp": encrypt_opt(&enc, &mac, &entry.totp)?,
            "uris": uris_json,
        }
    });
    if let Some(now) = &on_server {
        let k = key_for(&sym_key, &org_keys, now["organizationId"].as_str().filter(|s| !s.is_empty()), now["key"].as_str()).ok_or(NO_KEY)?;
        payload = match &existing {
            Some(was) if edit => with_details(now, was, &entry, &k, &iso(store::now()))?,
            _ => with_password(now, &entry, &k, &iso(store::now()))?,
        };
        payload["encryptedFor"] = json!(meta.user_id);
        if let Some(p) = passkey {
            let (enc, mac) = crypto::split_sym_key(&k);
            put_passkey(&mut payload["login"], p, &enc, &mac, &iso(store::now()))?;
        }
    } else if let Some(p) = passkey {
        put_passkey(&mut payload["login"], p, &enc, &mac, &iso(store::now()))?;
    }

    let mut resp = if let Some(prev) = &existing {
        agent
            .put(&format!("{api}/ciphers/{}", prev.id))
            .header("Authorization", &format!("Bearer {}", token.as_str()))
            .header("User-Agent", crate::brand::AGENT)
            .send_json(payload)
            .map_err(|e| format!("update failed: {e}"))?
    } else {
        agent
            .post(&format!("{api}/ciphers"))
            .header("Authorization", &format!("Bearer {}", token.as_str()))
            .header("User-Agent", crate::brand::AGENT)
            .send_json(payload)
            .map_err(|e| format!("create failed: {e}"))?
    };
    let (status, body) = read_json_body(&mut resp)?;
    if status >= 400 {
        return Err(server_error_msg(status, &body));
    }
    let saved_id = body["id"]
        .as_str()
        .or_else(|| body["Id"].as_str())
        .or_else(|| existing.as_ref().map(|p| p.id.as_str()))
        .ok_or("missing cipher id in response")?
        .to_string();
    let mut stored = match &existing {
        Some(_) if edit => entry,
        Some(prev) => VaultEntry {
            user: if entry.user.is_empty() { prev.user.clone() } else { entry.user },
            pass: if entry.pass.is_empty() { prev.pass.clone() } else { entry.pass },
            passkeys: match passkey {
                None => prev.passkeys.clone(),
                Some(p) => prev.passkeys.iter().filter(|x| x.id != p.id && !(x.rp == p.rp && x.handle == p.handle)).chain([p]).cloned().collect(),
            },
            ..prev.clone()
        },
        None => VaultEntry { name: name_str, passkeys: passkey.into_iter().cloned().collect(), ..entry },
    };
    stored.id = saved_id.clone();
    stored.source = "bitwarden".into();
    stored.updated = store::now();
    {
        let mut st = state().lock().unwrap();
        if let Some(pos) = st.entries.iter().position(|e| e.id == saved_id) {
            st.entries[pos] = stored;
        } else {
            st.entries.push(stored);
        }
    }
    let _ = sync();
    Ok((saved_id, existing))
}

/// Moves a cipher to the trash on Bitwarden/Vaultwarden, where it can be restored from
/// (used by Delete button and Undo of a new save).
pub fn delete_cipher(id: &str) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err("empty cipher id".into());
    }
    let (meta, token) = ensure_token()?;
    let (_, api) = endpoints(&meta.server)?;
    let agent = build_agent(&meta.ca_pem)?;
    let mut resp = agent
        .put(&format!("{api}/ciphers/{id}/delete"))
        .header("Authorization", &format!("Bearer {}", token.as_str()))
        .header("User-Agent", crate::brand::AGENT)
        .send_empty()
        .map_err(|e| format!("delete failed: {e}"))?;
    let (status, body) = read_json_body(&mut resp)?;
    if status >= 400 {
        return Err(server_error_msg(status, &body));
    }
    {
        let mut st = state().lock().unwrap();
        st.entries.retain(|e| e.id != id);
    }
    let _ = sync();   // so that the copy kept for offline loses it too
    Ok(())
}

/// Returns `(id, password)` pairs for unlocked entries (used by local HIBP k-anonymity audits).
pub fn password_pairs() -> Result<Vec<(String, String)>, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    Ok(st.entries.iter().map(|e| (e.id.clone(), e.pass.clone())).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoints_resolve_us_eu_and_self_hosted() {
        assert_eq!(
            endpoints("https://vault.bitwarden.com/").unwrap(),
            ("https://identity.bitwarden.com".into(), "https://api.bitwarden.com".into())
        );
        assert_eq!(
            endpoints("https://vault.bitwarden.eu").unwrap(),
            ("https://identity.bitwarden.eu".into(), "https://api.bitwarden.eu".into())
        );
        assert_eq!(
            endpoints("https://vw.example.org/").unwrap(),
            ("https://vw.example.org/identity".into(), "https://vw.example.org/api".into())
        );
        assert!(endpoints("http://vault.example.org").is_err());
        assert!(endpoints("http://127.0.0.1:8222").is_ok());
    }

    /// Without a certificate file of one's own, the usual certificates are trusted: no crash, on any platform.
    #[test]
    fn a_server_with_no_certificate_file_is_an_error_not_a_crash() {
        let door = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = door.local_addr().unwrap();
        std::thread::spawn(move || drop(door.accept()));
        assert!(build_agent("").unwrap().get(format!("https://{at}/")).call().is_err());
    }

    /// Left open and chosen to stay so, it opens with the kept key; the master password hasn't been given by that.
    #[test]
    fn a_vault_left_open_opens_again_and_still_asks() {
        let (_one, _home) = store::test_home();
        let key = crypto::random_sym_key();
        let (enc, mac) = crypto::split_sym_key(&key);
        let x = |t: &str| crypto::encrypt_type2(&enc, &mac, t.as_bytes()).unwrap();
        let ready = || {
            save_meta(&BwMeta { protected_private_key: x("private"), ..Default::default() }).unwrap();
            let one = json!({ "id": "1", "type": 1, "name": x("a"), "reprompt": 1, "login": { "username": x("al"), "password": x("p") } });
            store::save_private(BW_CACHE_FILE, json!({ "ciphers": [one] }).to_string().as_bytes()).unwrap();
            // As a start finds it: nothing in memory.
            state().lock().unwrap().lock();
        };
        let set = |stay: bool, minutes: u32| store::save_private("settings.json", serde_json::to_string(&store::Settings { vault_stay_open: stay, vault_lock_minutes: minutes, ..Default::default() }).unwrap().as_bytes());
        ready();
        set(true, 0).unwrap();
        assert!(!resume(&key[..]), "it was locked when the browser closed");
        store::mark_open(OPEN);
        set(false, 0).unwrap();
        assert!(!resume(&key[..]), "not chosen");
        set(true, 0).unwrap();
        assert!(!resume(&crypto::random_sym_key()[..]), "another key");
        assert!(resume(&key[..]), "0 minutes: it never locks by itself");
        assert_eq!(peek(|all, verified| (all.len(), all[0].reprompt, verified)).unwrap(), (1, true, false));
        // Longer ago than it stays open by itself.
        ready();
        store::mark_open(OPEN);
        let long_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options().write(true).open(store::home().join(OPEN)).unwrap().set_modified(long_ago).unwrap();
        set(true, 15).unwrap();
        assert!(!resume(&key[..]));
        set(true, 0).unwrap();
        assert!(resume(&key[..]));
        logout();
        assert!(!store::left_open(OPEN, 0) && !resume(&key[..]));
    }

    #[test]
    fn a_new_password_changes_nothing_else() {
        let key = crypto::random_sym_key();
        let (enc, mac) = crypto::split_sym_key(&key);
        let x = |t: &str| json!(crypto::encrypt_type2(&enc, &mac, t.as_bytes()).unwrap());
        // As an older server names them, to be read the same.
        let now = small_names(json!({
            "Id": "1", "Type": 1, "Name": x("My shop"), "Notes": x("codes"), "Favorite": true, "Reprompt": 1, "FolderId": "f", "OrganizationId": "o",
            "Key": x("k"), "Fields": [{ "Type": 0, "Name": x("PIN"), "Value": x("4321") }], "RevisionDate": "r",
            "Login": { "Username": x("alice"), "Password": x("Old#1"), "Totp": x("GEZD"), "Fido2Credentials": [{ "CredentialId": x("c") }],
                       "Uris": [{ "Uri": x("https://a.example/"), "Match": 3 }, { "Uri": x("https://b.example/"), "Match": null }] }
        }));
        let entry = VaultEntry { name: "a.example".into(), user: "alice".into(), pass: "New#2".into(), ..Default::default() };
        let sent = with_password(&now, &entry, &key, "w").unwrap();
        for k in ["name", "notes", "favorite", "reprompt", "folderId", "organizationId", "key", "fields"] {
            assert_eq!(sent[k], now[k], "{k} is kept");
        }
        for k in ["username", "totp", "uris", "fido2Credentials"] {
            assert_eq!(sent["login"][k], now["login"][k], "login.{k} is kept");
        }
        assert_eq!(decrypt_opt(&enc, &mac, &sent["login"]["password"]), "New#2");
        assert_eq!(sent["passwordHistory"], json!([{ "password": now["login"]["password"], "lastUsedDate": "w" }]));
        assert_eq!(sent["lastKnownRevisionDate"], "r");
        // Saved again with the password it has: nothing new, no history.
        let same = with_password(&now, &VaultEntry { pass: "Old#1".into(), ..entry }, &key, "w").unwrap();
        assert_eq!((&same["login"], &same["passwordHistory"]), (&now["login"], &json!([])));
        // A form: only what it changed, and one site among several.
        let site = |u: &str, m: u8| VaultUri { uri: u.into(), match_mode: m };
        let was = VaultEntry { name: "My shop".into(), user: "alice".into(), pass: "stale".into(), totp: "GEZD".into(), notes: "codes".into(), uris: vec![site("https://a.example/", 3), site("https://b.example/", 0)], ..Default::default() };
        let mut form = was.clone();
        form.notes = "new note".into();
        form.uris[0].uri = "https://c.example/".into();
        let sent = with_details(&now, &was, &form, &key, "w").unwrap();
        assert_eq!(sent["name"], now["name"]);
        assert_eq!(decrypt_opt(&enc, &mac, &sent["notes"]), "new note");
        for k in ["username", "password", "totp", "fido2Credentials"] {
            assert_eq!(sent["login"][k], now["login"][k], "login.{k} is kept by an edit");
        }
        let uris = &sent["login"]["uris"];
        assert_eq!((decrypt_opt(&enc, &mac, &uris[0]["uri"]).as_str(), &uris[0]["match"], &uris[1]), ("https://c.example/", &json!(3), &now["login"]["uris"][1]));
        assert_eq!(decrypt_opt(&enc, &mac, &uris[0]["uriChecksum"]).len(), 44);
        form.totp.clear();
        assert!(with_details(&now, &was, &form, &key, "w").unwrap()["login"]["totp"].is_null());
        assert_eq!(iso(1_797_876_309), "2026-12-21T18:05:09.000Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00.000Z");
    }

    #[test]
    fn a_passkey_is_kept_as_bitwarden_keeps_one() {
        let key = crypto::random_sym_key();
        let (enc, mac) = crypto::split_sym_key(&key);
        let one = |id: &str, handle: u8| Passkey {
            id: passkey::stored_bytes(id).unwrap(), stored_id: id.into(), rp: "a.example".into(), handle: vec![handle], user: "al".into(),
            key: Zeroizing::new(vec![9, 9]), discoverable: true, ..Default::default()
        };
        let (a, b) = (one("00000000-0000-4000-8000-000000000001", 1), one("00000000-0000-4000-8000-000000000002", 2));
        let mut login = json!({ "password": "kept" });
        put_passkey(&mut login, &a, &enc, &mac, "w").unwrap();
        put_passkey(&mut login, &b, &enc, &mac, "w").unwrap();
        assert_eq!(read_passkeys(&enc, &mac, &login), [b.clone(), a.clone()]);
        // Used once more: only the count changes.
        let was = login["fido2Credentials"].clone();
        put_passkey(&mut login, &Passkey { counter: 7, ..b.clone() }, &enc, &mac, "later").unwrap();
        assert_eq!(read_passkeys(&enc, &mac, &login)[0].counter, 7);
        assert_eq!((&login["fido2Credentials"][0]["keyValue"], &login["fido2Credentials"][0]["creationDate"], &login["fido2Credentials"][1], &login["password"]), (&was[0]["keyValue"], &json!("w"), &was[1], &json!("kept")));
        // Made again for the same account: the old one goes, another account's stays.
        let again = one("00000000-0000-4000-8000-000000000003", 1);
        put_passkey(&mut login, &again, &enc, &mac, "w").unwrap();
        assert_eq!(read_passkeys(&enc, &mac, &login).iter().map(|p| p.stored_id.clone()).collect::<Vec<_>>(), [again.stored_id, b.stored_id]);
    }

    #[test]
    fn a_login_with_its_own_key_is_read_and_one_whose_key_is_shut_is_left_out() {
        let (user, own) = (crypto::random_sym_key(), crypto::random_sym_key());
        let lock = |k: &[u8; 64], t: &[u8]| { let (e, m) = crypto::split_sym_key(k); json!(crypto::encrypt_type2(&e, &m, t).unwrap()) };
        let item = |id: &str, org: Value, by: &[u8; 64]| json!({ "id": id, "type": 1, "organizationId": org, "key": lock(by, &*own), "name": lock(&own, b"Keyed"),
            "login": { "username": lock(&own, b"bob"), "password": lock(&own, b"P#1"), "uris": [{ "uri": lock(&own, b"https://keyed.example/") }] } });
        let sync = json!({ "ciphers": [item("a", Value::Null, &user), item("b", Value::Null, &own), item("c", json!("unknown-org"), &user)] });
        let (_, entries) = parse_sync_json(&sync, &user);
        assert_eq!(entries.iter().map(|e| (e.id.as_str(), e.name.as_str(), e.pass.as_str(), e.host())).collect::<Vec<_>>(), [("a", "Keyed", "P#1", "keyed.example".to_string())]);
    }

    /// Live end-to-end test against a local Vaultwarden (`vw-test`) Docker container.
    /// Run with:
    ///   VW_TEST_URL=https://localhost:8222 VW_TEST_CA=/tmp/vw-test-cert.pem \
    ///   cargo test -p antarjala-core bitwarden::tests::live_vaultwarden_e2e -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_vaultwarden_e2e() {
        let server = std::env::var("VW_TEST_URL").unwrap_or_else(|_| "https://localhost:8222".into());
        let ca_pem = std::env::var("VW_TEST_CA").unwrap_or_default();
        let dir = std::env::temp_dir().join(format!("antarjala-vw-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        store::set_home(dir.clone());

        let email = format!("test-{}@example.local", store::now());
        let password = "MasterTestPassword!2026";

        // Register a fresh test user on the local Vaultwarden instance (Bitwarden 2024+ two-step flow).
        let mk = crypto::derive_master_key_pbkdf2(password, &email, 600_000);
        let mph = crypto::derive_master_password_hash(&mk, password);
        let (st_enc, st_mac) = crypto::stretch_master_key(&mk);
        let sym = crypto::random_sym_key();
        let protected_key = crypto::encrypt_type2(&st_enc, &st_mac, &*sym).unwrap();
        let (identity, _) = endpoints(&server).unwrap();
        let agent = build_agent(&ca_pem).unwrap();
        let mut ver_resp = agent
            .post(&format!("{identity}/accounts/register/send-verification-email"))
            .header("User-Agent", crate::brand::AGENT)
            .send_json(json!({ "email": email, "name": "Test User", "receiveMarketingEmails": false }))
            .unwrap();
        assert!(ver_resp.status().as_u16() < 300, "send-verification-email failed: {}", ver_resp.status());
        let ver_token = ver_resp.body_mut().read_to_string().unwrap().trim().trim_matches('"').to_string();
        // Generate minimal 2048-bit RSA keypair only for registration payload.
        let priv_key = <rsa::PrivateKey as rsa::Generate>::generate();   // 2048 bits
        let pub_der = rsa::pkcs8::EncodePublicKey::to_public_key_der(&rsa::PublicKey::from(&priv_key)).unwrap();
        let priv_der = rsa::pkcs8::EncodePrivateKey::to_pkcs8_der(&priv_key).unwrap();
        let (sym_enc, sym_mac) = crypto::split_sym_key(&sym);
        let enc_priv = crypto::encrypt_type2(&sym_enc, &sym_mac, priv_der.as_bytes()).unwrap();
        let pub_b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, pub_der.as_bytes());
        let mut reg = agent
            .post(&format!("{identity}/accounts/register/finish"))
            .header("User-Agent", crate::brand::AGENT)
            .send_json(json!({
                "email": email,
                "name": "Test User",
                "masterPasswordHash": mph.as_str(),
                "masterPasswordHint": "",
                "emailVerificationToken": ver_token,
                "userSymmetricKey": protected_key,
                "userAsymmetricKeys": { "publicKey": pub_b64, "encryptedPrivateKey": enc_priv },
                "kdf": 0,
                "kdfIterations": 600000
            }))
            .unwrap();
        let (reg_status, reg_body) = read_json_body(&mut reg).unwrap();
        assert!(reg_status < 300, "register/finish failed {reg_status}: {reg_body}");

        // Login directly with zero plugins.
        match login(&server, &email, password, None, &ca_pem).unwrap() {
            LoginOutcome::Ok { count } => assert_eq!(count, 0),
            LoginOutcome::TwoFactorRequired { .. } => panic!("unexpected 2FA"),
        }

        // Create cipher.
        let (cid, prev) = save_cipher(VaultEntry {
            name: "Example Login".into(),
            uris: vec![VaultUri { uri: "https://example.com/signin".into(), match_mode: 0 }],
            user: "alice@example.com".into(),
            pass: "Secret#12345".into(),
            totp: "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(prev.is_none());

        // Lock & wipe, then unlock from encrypted cache offline.
        lock();
        assert!(!status().unlocked);
        assert!(list_for_url("https://example.com/", true).is_err());
        let cached_count = unlock_cached(password).unwrap();
        assert_eq!(cached_count, 1);
        assert_eq!(list_for_url("https://login.example.com/", true).unwrap()[0].on, "example.com");
        let hits = list_for_url("https://example.com/", true).unwrap();
        assert_eq!(hits.len(), 1);
        let sec = get_secret(&cid, Some("https://example.com/"), true).unwrap();
        assert_eq!(sec.pass.as_str(), "Secret#12345");
        assert!(sec.totp_code.is_some());

        // Update cipher & verify Undo previous value.
        let (_, old) = save_cipher(VaultEntry {
            id: cid.clone(),
            name: "Example Login".into(),
            uris: vec![VaultUri { uri: "https://example.com/signin".into(), match_mode: 0 }],
            user: "alice@example.com".into(),
            pass: "Updated#67890".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(old.unwrap().pass, "Secret#12345");

        // Fresh sync & verify updated value decrypted.
        let n = sync().unwrap();
        assert_eq!(n, 1);
        assert_eq!(get_secret(&cid, None, true).unwrap().pass.as_str(), "Updated#67890");
        assert!(get_secret(&cid, None, true).unwrap().totp_code.is_some(), "a new password keeps the two-factor code");

        // Delete cipher & verify gone, and in the server's trash.
        delete_cipher(&cid).unwrap();
        let kept = std::fs::read_to_string(dir.join(BW_CACHE_FILE)).unwrap();
        assert!(kept.contains(&cid) && !kept.contains("\"deletedDate\":null"), "it is in the trash");
        assert_eq!(sync().unwrap(), 0);
        logout();
        assert!(!status().connected);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
