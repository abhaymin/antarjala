// Cloud storage backends for zero-server E2E encrypted sync:
// - Google Drive (`appDataFolder` via OAuth 2.0 PKCE + Drive REST v3)
// - OneDrive (`approot` via OAuth 2.0 PKCE + Microsoft Graph v1.0)
// - Dropbox (App Folder via OAuth 2.0 PKCE + Dropbox HTTP API v2)
// - iCloud+ Drive (native Ubiquity/Drive folder on macOS, iOS, and Windows iCloud)
//
// Only locally encrypted `<device_id>.enc` blobs ever leave the device. OAuth tokens and
// optional client secrets are stored exclusively inside private `sync.key` (`0o600`).

use crate::{bitwarden, crypto, store};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct OAuthStart {
    pub provider: String,
    pub auth_url: String,
    pub redirect_uri: String,
    pub state: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct OAuthProgress {
    /// "idle", "pending", "ok", or "error"
    pub status: String,
    pub provider: String,
    pub message: String,
}

#[derive(Clone, Debug, Default)]
pub struct OAuthTokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
}

static OAUTH_PROGRESS: OnceLock<Mutex<OAuthProgress>> = OnceLock::new();

fn progress_cell() -> &'static Mutex<OAuthProgress> {
    OAUTH_PROGRESS.get_or_init(|| {
        Mutex::new(OAuthProgress {
            status: "idle".into(),
            provider: String::new(),
            message: String::new(),
        })
    })
}

fn set_progress(status: &str, provider: &str, message: &str) {
    if let Ok(mut g) = progress_cell().lock() {
        g.status = status.into();
        g.provider = provider.into();
        g.message = message.into();
    }
}

pub fn oauth_poll() -> OAuthProgress {
    progress_cell()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

pub fn default_client_id(provider: &str) -> Option<&'static str> {
    match provider {
        "gdrive" => option_env!("ANTARJALA_GDRIVE_CLIENT_ID").filter(|s| !s.is_empty()),
        "onedrive" => option_env!("ANTARJALA_ONEDRIVE_CLIENT_ID").filter(|s| !s.is_empty()),
        "dropbox" => option_env!("ANTARJALA_DROPBOX_CLIENT_ID").filter(|s| !s.is_empty()),
        _ => None,
    }
}

pub fn provider_display_name(provider: &str) -> &'static str {
    match provider {
        "gdrive" => "Google Drive",
        "onedrive" => "OneDrive",
        "dropbox" => "Dropbox",
        "icloud" => "iCloud+",
        _ => "Cloud",
    }
}

pub fn is_oauth_provider(mode: &str) -> bool {
    matches!(mode, "gdrive" | "onedrive" | "dropbox")
}

/// Generates an RFC 7636 PKCE `(verifier, challenge_s256, state)` tuple.
pub fn generate_pkce() -> (String, String, String) {
    let verifier = URL_SAFE_NO_PAD.encode(crypto::random_bytes(32));
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    let state = URL_SAFE_NO_PAD.encode(crypto::random_bytes(16));
    (verifier, challenge, state)
}

fn auth_endpoint(provider: &str) -> Result<(&'static str, &'static str, &'static str), String> {
    match provider {
        "gdrive" => Ok((
            "https://accounts.google.com/o/oauth2/v2/auth",
            "https://oauth2.googleapis.com/token",
            "https://www.googleapis.com/auth/drive.appdata",
        )),
        "onedrive" => Ok((
            "https://login.microsoftonline.com/common/oauth2/v2.0/authorize",
            "https://login.microsoftonline.com/common/oauth2/v2.0/token",
            "Files.ReadWrite.AppFolder offline_access",
        )),
        "dropbox" => Ok((
            "https://www.dropbox.com/oauth2/authorize",
            "https://api.dropboxapi.com/oauth2/token",
            "",
        )),
        other => Err(format!("Unsupported OAuth provider: {other}")),
    }
}

fn build_auth_url(
    provider: &str,
    client_id: &str,
    redirect_uri: &str,
    challenge: &str,
    state: &str,
) -> Result<String, String> {
    let (base, _, scope) = auth_endpoint(provider)?;
    let cid = urlencoding::encode(client_id);
    let redir = urlencoding::encode(redirect_uri);
    let ch = urlencoding::encode(challenge);
    let st = urlencoding::encode(state);
    let mut url = format!(
        "{base}?response_type=code&client_id={cid}&redirect_uri={redir}&code_challenge={ch}&code_challenge_method=S256&state={st}"
    );
    if !scope.is_empty() {
        url.push_str("&scope=");
        url.push_str(&urlencoding::encode(scope));
    }
    match provider {
        "gdrive" => url.push_str("&access_type=offline&prompt=consent"),
        "dropbox" => url.push_str("&token_access_type=offline"),
        _ => {}
    }
    Ok(url)
}

fn parse_oauth_callback(request_line: &str, expected_state: &str) -> Result<String, String> {
    let target = request_line.split_whitespace().nth(1).ok_or("Malformed HTTP request")?;
    let query = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let mut code = String::new();
    let mut state = String::new();
    let mut err = String::new();
    for pair in query.split('&') {
        let Some((k, v)) = pair.split_once('=') else { continue };
        let val = urlencoding::decode(v).map(|s| s.into_owned()).unwrap_or_else(|_| v.to_string());
        match k {
            "code" => code = val,
            "state" => state = val,
            "error" | "error_description" => {
                if err.is_empty() {
                    err = val;
                }
            }
            _ => {}
        }
    }
    if !err.is_empty() {
        return Err(format!("Authorization failed: {err}"));
    }
    if state.is_empty() || state != expected_state {
        return Err("OAuth state mismatch (CSRF protection)".into());
    }
    if code.is_empty() {
        return Err("Missing authorization code".into());
    }
    Ok(code)
}

fn write_callback_html(stream: &mut TcpStream, ok: bool, title: &str, body: &str) {
    let color = if ok { "#16a34a" } else { "#dc2626" };
    let html = format!(
        "<!doctype html><html><head><meta charset='utf-8'><title>{title}</title></head>\
         <body style='font-family:system-ui,sans-serif;max-width:460px;margin:18vh auto;padding:24px;text-align:center;color:#111'>\
         <h2 style='color:{color};margin-bottom:8px'>{title}</h2>\
         <p style='color:#555;line-height:1.5'>{body}</p>\
         <p style='color:#888;font-size:13px'>You can close this tab and return to {}.</p></body></html>",
        crate::brand::NAME
    );
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
        html.len()
    );
    let _ = stream.write_all(resp.as_bytes());
    let _ = stream.flush();
}

fn parse_token_response(v: &Value, prev_refresh: &str) -> Result<OAuthTokens, String> {
    if let Some(err) = v["error"].as_str() {
        let desc = v["error_description"].as_str().unwrap_or(err);
        return Err(format!("Token error: {desc}"));
    }
    let access = v["access_token"].as_str().unwrap_or("").to_string();
    if access.is_empty() {
        return Err("OAuth server returned no access_token".into());
    }
    let refresh = v["refresh_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| prev_refresh.to_string());
    let expires_in = v["expires_in"].as_u64().unwrap_or(3600);
    Ok(OAuthTokens {
        access_token: access,
        refresh_token: refresh,
        expires_at: store::now().saturating_add(expires_in),
    })
}

fn post_token_form(token_url: &str, params: &[(&str, &str)], ca_pem: &str) -> Result<Value, String> {
    let agent = bitwarden::build_agent(ca_pem)?;
    let form = params
        .iter()
        .map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(v)))
        .collect::<Vec<_>>()
        .join("&");
    let mut resp = agent
        .post(token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(form.as_bytes())
        .map_err(|e| format!("Token request failed: {e}"))?;
    let status = resp.status().as_u16();
    let text = resp.body_mut().read_to_string().map_err(|e| format!("Read token response: {e}"))?;
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "error": format!("HTTP {status}") }));
    if !(200..=299).contains(&status) && v["error"].is_null() {
        return Err(format!("Token endpoint returned HTTP {status}"));
    }
    Ok(v)
}

fn exchange_auth_code(
    provider: &str,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
    verifier: &str,
    ca_pem: &str,
) -> Result<OAuthTokens, String> {
    let (_, token_url, _) = auth_endpoint(provider)?;
    let mut params = vec![
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("code_verifier", verifier),
    ];
    if !client_secret.trim().is_empty() {
        params.push(("client_secret", client_secret.trim()));
    }
    let v = post_token_form(token_url, &params, ca_pem)?;
    parse_token_response(&v, "")
}

pub fn refresh_access_token(
    provider: &str,
    client_id: &str,
    client_secret: &str,
    refresh_token: &str,
    ca_pem: &str,
) -> Result<OAuthTokens, String> {
    if refresh_token.is_empty() {
        return Err(format!("{} session expired. Reconnect in Settings › Sync.", provider_display_name(provider)));
    }
    let cid = if !client_id.trim().is_empty() {
        client_id.trim()
    } else {
        default_client_id(provider).unwrap_or("")
    };
    if cid.is_empty() {
        return Err("Enter your OAuth Client ID in Settings › Sync first.".into());
    }
    let (_, token_url, _) = auth_endpoint(provider)?;
    let mut params = vec![
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", cid),
    ];
    if !client_secret.trim().is_empty() {
        params.push(("client_secret", client_secret.trim()));
    }
    let v = post_token_form(token_url, &params, ca_pem)?;
    parse_token_response(&v, refresh_token)
}

/// Ensures a valid access token; returns `Ok(Some(tokens))` if refreshed.
pub fn ensure_access_token(
    provider: &str,
    client_id: &str,
    client_secret: &str,
    access_token: &str,
    refresh_token: &str,
    expires_at: u64,
    ca_pem: &str,
) -> Result<(String, Option<OAuthTokens>), String> {
    let now = store::now();
    if !access_token.is_empty() && (expires_at == 0 || now + 60 < expires_at) {
        return Ok((access_token.to_string(), None));
    }
    if refresh_token.is_empty() {
        if !access_token.is_empty() {
            return Ok((access_token.to_string(), None));
        }
        return Err(format!(
            "Not connected to {}. Click Connect account in Settings › Sync.",
            provider_display_name(provider)
        ));
    }
    let refreshed = refresh_access_token(provider, client_id, client_secret, refresh_token, ca_pem)?;
    Ok((refreshed.access_token.clone(), Some(refreshed)))
}

/// Starts an RFC 8252 loopback OAuth 2.0 PKCE login and calls `on_tokens` once complete.
pub fn start_oauth_login<F>(
    provider: &str,
    client_id: &str,
    client_secret: &str,
    ca_pem: &str,
    on_tokens: F,
) -> Result<OAuthStart, String>
where
    F: FnOnce(String, OAuthTokens, String) -> Result<(), String> + Send + 'static,
{
    if !is_oauth_provider(provider) {
        return Err(format!("Unsupported OAuth provider: {provider}"));
    }
    let cid = if !client_id.trim().is_empty() {
        client_id.trim().to_string()
    } else if let Some(def) = default_client_id(provider) {
        def.to_string()
    } else {
        return Err(format!(
            "Enter an OAuth Client ID for {} in Settings › Sync (or paste an access token).",
            provider_display_name(provider)
        ));
    };

    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("Cannot start local OAuth callback listener: {e}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("Cannot configure OAuth callback listener: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("Cannot read callback port: {e}"))?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let (verifier, challenge, state) = generate_pkce();
    let auth_url = build_auth_url(provider, &cid, &redirect_uri, &challenge, &state)?;

    set_progress("pending", provider, "Waiting for browser authorization…");

    let prov = provider.to_string();
    let csec = client_secret.trim().to_string();
    let ca = ca_pem.to_string();
    let redir_bg = redirect_uri.clone();
    let state_bg = state.clone();

    std::thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(180);
        let mut accepted = None;
        while Instant::now() < deadline {
            match listener.accept() {
                Ok((stream, _)) => {
                    accepted = Some(stream);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => {
                    set_progress("error", &prov, &format!("OAuth listener error: {e}"));
                    return;
                }
            }
        }
        let Some(mut stream) = accepted else {
            set_progress("error", &prov, "Authorization timed out after 3 minutes.");
            return;
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buf = [0u8; 4096];
        let n = stream.read(&mut buf).unwrap_or(0);
        let req = String::from_utf8_lossy(&buf[..n]);
        let req_line = req.lines().next().unwrap_or("");
        let code = match parse_oauth_callback(req_line, &state_bg) {
            Ok(c) => c,
            Err(e) => {
                write_callback_html(&mut stream, false, "Connection failed", &e);
                set_progress("error", &prov, &e);
                return;
            }
        };
        match exchange_auth_code(&prov, &cid, &csec, &code, &redir_bg, &verifier, &ca) {
            Ok(tokens) => match on_tokens(prov.clone(), tokens, csec) {
                Ok(()) => {
                    let msg = format!("Connected to {}", provider_display_name(&prov));
                    write_callback_html(&mut stream, true, &msg, "Encrypted sync is ready.");
                    set_progress("ok", &prov, &msg);
                }
                Err(e) => {
                    write_callback_html(&mut stream, false, "Could not save tokens", &e);
                    set_progress("error", &prov, &e);
                }
            },
            Err(e) => {
                write_callback_html(&mut stream, false, "Token exchange failed", &e);
                set_progress("error", &prov, &e);
            }
        }
    });

    Ok(OAuthStart {
        provider: provider.to_string(),
        auth_url,
        redirect_uri,
        state,
    })
}

fn is_safe_enc_name(name: &str) -> bool {
    name.ends_with(".enc")
        && name.len() > 4
        && !name.contains("..")
        && !name.contains('/')
        && !name.contains('\\')
        && name[..name.len() - 4]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

// ---------------------------------------------------------------------------
// Google Drive (`appDataFolder`, Drive REST API v3)
// ---------------------------------------------------------------------------

pub fn sync_gdrive(
    access_token: &str,
    device_id: &str,
    payload: &[u8],
    ca_pem: &str,
) -> Result<Vec<Vec<u8>>, String> {
    sync_gdrive_with_base("https://www.googleapis.com", access_token, device_id, payload, ca_pem)
}

fn sync_gdrive_with_base(
    base: &str,
    access_token: &str,
    device_id: &str,
    payload: &[u8],
    ca_pem: &str,
) -> Result<Vec<Vec<u8>>, String> {
    let agent = bitwarden::build_agent(ca_pem)?;
    let auth = format!("Bearer {access_token}");
    let my_name = format!("{device_id}.enc");
    if !is_safe_enc_name(&my_name) {
        return Err("Invalid device ID for sync".into());
    }

    let list_url = format!(
        "{base}/drive/v3/files?spaces=appDataFolder&fields=files(id,name)&q=trashed%3Dfalse"
    );
    let mut lresp = agent
        .get(&list_url)
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format!("Google Drive list failed: {e}"))?;
    let lcode = lresp.status().as_u16();
    let ltext = lresp.body_mut().read_to_string().map_err(|e| format!("Google Drive read list: {e}"))?;
    if !(200..=299).contains(&lcode) {
        return Err(format!("Google Drive list returned HTTP {lcode}"));
    }
    let ljson: Value = serde_json::from_str(&ltext).map_err(|e| format!("Google Drive JSON: {e}"))?;
    let files = ljson["files"].as_array().cloned().unwrap_or_default();

    let mut existing_id: Option<String> = None;
    let mut peer_ids: Vec<String> = Vec::new();
    for f in files {
        let id = f["id"].as_str().unwrap_or("");
        let name = f["name"].as_str().unwrap_or("");
        if id.is_empty() || !is_safe_enc_name(name) {
            continue;
        }
        if name == my_name {
            existing_id = Some(id.to_string());
        } else {
            peer_ids.push(id.to_string());
        }
    }

    if let Some(fid) = existing_id {
        let up_url = format!("{base}/upload/drive/v3/files/{}?uploadType=media", urlencoding::encode(&fid));
        let uresp = agent
            .patch(&up_url)
            .header("Authorization", &auth)
            .header("Content-Type", "application/json")
            .send(payload)
            .map_err(|e| format!("Google Drive update failed: {e}"))?;
        let ucode = uresp.status().as_u16();
        if !(200..=299).contains(&ucode) {
            return Err(format!("Google Drive update returned HTTP {ucode}"));
        }
    } else {
        let boundary = format!("antarjala_{}", URL_SAFE_NO_PAD.encode(crypto::random_bytes(8)));
        let meta = json!({ "name": my_name, "parents": ["appDataFolder"] }).to_string();
        let mut body = Vec::with_capacity(meta.len() + payload.len() + 256);
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{meta}\r\n--{boundary}\r\nContent-Type: application/json\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(payload);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
        let up_url = format!("{base}/upload/drive/v3/files?uploadType=multipart");
        let uresp = agent
            .post(&up_url)
            .header("Authorization", &auth)
            .header("Content-Type", &format!("multipart/related; boundary={boundary}"))
            .send(&body[..])
            .map_err(|e| format!("Google Drive upload failed: {e}"))?;
        let ucode = uresp.status().as_u16();
        if !(200..=299).contains(&ucode) {
            return Err(format!("Google Drive upload returned HTTP {ucode}"));
        }
    }

    let mut peers = Vec::new();
    for fid in peer_ids {
        let get_url = format!("{base}/drive/v3/files/{}?alt=media", urlencoding::encode(&fid));
        if let Ok(mut gresp) = agent.get(&get_url).header("Authorization", &auth).call() {
            if gresp.status().as_u16() == 200 {
                if let Ok(bytes) = gresp.body_mut().read_to_vec() {
                    peers.push(bytes);
                }
            }
        }
    }
    Ok(peers)
}

// ---------------------------------------------------------------------------
// OneDrive (`approot` via Microsoft Graph API v1.0)
// ---------------------------------------------------------------------------

pub fn sync_onedrive(
    access_token: &str,
    device_id: &str,
    payload: &[u8],
    ca_pem: &str,
) -> Result<Vec<Vec<u8>>, String> {
    sync_onedrive_with_base("https://graph.microsoft.com", access_token, device_id, payload, ca_pem)
}

fn sync_onedrive_with_base(
    base: &str,
    access_token: &str,
    device_id: &str,
    payload: &[u8],
    ca_pem: &str,
) -> Result<Vec<Vec<u8>>, String> {
    let agent = bitwarden::build_agent(ca_pem)?;
    let auth = format!("Bearer {access_token}");
    let my_name = format!("{device_id}.enc");
    if !is_safe_enc_name(&my_name) {
        return Err("Invalid device ID for sync".into());
    }

    let put_url = format!("{base}/v1.0/me/drive/special/approot:/antarjala-sync/devices/{my_name}:/content");
    let uresp = agent
        .put(&put_url)
        .header("Authorization", &auth)
        .header("Content-Type", "application/octet-stream")
        .send(payload)
        .map_err(|e| format!("OneDrive upload failed: {e}"))?;
    let ucode = uresp.status().as_u16();
    if !(200..=299).contains(&ucode) {
        return Err(format!("OneDrive upload returned HTTP {ucode}"));
    }

    let list_url = format!("{base}/v1.0/me/drive/special/approot:/antarjala-sync/devices:/children");
    let mut lresp = agent
        .get(&list_url)
        .header("Authorization", &auth)
        .call()
        .map_err(|e| format!("OneDrive list failed: {e}"))?;
    let lcode = lresp.status().as_u16();
    if lcode == 404 {
        return Ok(vec![]);
    }
    let ltext = lresp.body_mut().read_to_string().map_err(|e| format!("OneDrive read list: {e}"))?;
    if !(200..=299).contains(&lcode) {
        return Err(format!("OneDrive list returned HTTP {lcode}"));
    }
    let ljson: Value = serde_json::from_str(&ltext).map_err(|e| format!("OneDrive JSON: {e}"))?;
    let items = ljson["value"].as_array().cloned().unwrap_or_default();

    let mut peers = Vec::new();
    for item in items {
        let name = item["name"].as_str().unwrap_or("");
        if name == my_name || !is_safe_enc_name(name) {
            continue;
        }
        let dl_url = item["@microsoft.graph.downloadUrl"]
            .as_str()
            .filter(|u| u.starts_with("https://") || u.starts_with(base))
            .map(str::to_string);
        let req = if let Some(u) = dl_url {
            agent.get(&u).call()
        } else if let Some(id) = item["id"].as_str().filter(|s| !s.is_empty()) {
            let fallback = format!("{base}/v1.0/me/drive/items/{}/content", urlencoding::encode(id));
            agent.get(&fallback).header("Authorization", &auth).call()
        } else {
            continue;
        };
        if let Ok(mut gresp) = req {
            if gresp.status().as_u16() == 200 {
                if let Ok(bytes) = gresp.body_mut().read_to_vec() {
                    peers.push(bytes);
                }
            }
        }
    }
    Ok(peers)
}

// ---------------------------------------------------------------------------
// Dropbox (HTTP API v2, App Folder)
// ---------------------------------------------------------------------------

pub fn sync_dropbox(
    access_token: &str,
    device_id: &str,
    payload: &[u8],
    ca_pem: &str,
) -> Result<Vec<Vec<u8>>, String> {
    sync_dropbox_with_base(
        "https://content.dropboxapi.com",
        "https://api.dropboxapi.com",
        access_token,
        device_id,
        payload,
        ca_pem,
    )
}

fn sync_dropbox_with_base(
    content_base: &str,
    api_base: &str,
    access_token: &str,
    device_id: &str,
    payload: &[u8],
    ca_pem: &str,
) -> Result<Vec<Vec<u8>>, String> {
    let agent = bitwarden::build_agent(ca_pem)?;
    let auth = format!("Bearer {access_token}");
    let my_name = format!("{device_id}.enc");
    if !is_safe_enc_name(&my_name) {
        return Err("Invalid device ID for sync".into());
    }

    let up_arg = json!({
        "path": format!("/antarjala-sync/devices/{my_name}"),
        "mode": "overwrite",
        "autorename": false,
        "mute": true
    })
    .to_string();
    let up_url = format!("{content_base}/2/files/upload");
    let uresp = agent
        .post(&up_url)
        .header("Authorization", &auth)
        .header("Content-Type", "application/octet-stream")
        .header("Dropbox-API-Arg", &up_arg)
        .send(payload)
        .map_err(|e| format!("Dropbox upload failed: {e}"))?;
    let ucode = uresp.status().as_u16();
    if !(200..=299).contains(&ucode) {
        return Err(format!("Dropbox upload returned HTTP {ucode}"));
    }

    let list_url = format!("{api_base}/2/files/list_folder");
    let mut lresp = agent
        .post(&list_url)
        .header("Authorization", &auth)
        .header("Content-Type", "application/json")
        .send(json!({ "path": "/antarjala-sync/devices" }).to_string().as_bytes())
        .map_err(|e| format!("Dropbox list failed: {e}"))?;
    let lcode = lresp.status().as_u16();
    let ltext = lresp.body_mut().read_to_string().map_err(|e| format!("Dropbox read list: {e}"))?;
    if lcode == 409 && ltext.contains("not_found") {
        return Ok(vec![]);
    }
    if !(200..=299).contains(&lcode) {
        return Err(format!("Dropbox list returned HTTP {lcode}"));
    }
    let ljson: Value = serde_json::from_str(&ltext).map_err(|e| format!("Dropbox JSON: {e}"))?;
    let entries = ljson["entries"].as_array().cloned().unwrap_or_default();

    let dl_url = format!("{content_base}/2/files/download");
    let mut peers = Vec::new();
    for ent in entries {
        if ent[".tag"].as_str() == Some("folder") {
            continue;
        }
        let name = ent["name"].as_str().unwrap_or("");
        if name == my_name || !is_safe_enc_name(name) {
            continue;
        }
        let arg = json!({ "path": format!("/antarjala-sync/devices/{name}") }).to_string();
        if let Ok(mut gresp) = agent
            .post(&dl_url)
            .header("Authorization", &auth)
            .header("Dropbox-API-Arg", &arg)
            .send(&[][..])
        {
            if gresp.status().as_u16() == 200 {
                if let Ok(bytes) = gresp.body_mut().read_to_vec() {
                    peers.push(bytes);
                }
            }
        }
    }
    Ok(peers)
}

// ---------------------------------------------------------------------------
// iCloud+ Drive
// ---------------------------------------------------------------------------

pub fn default_icloud_dir() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        let base = PathBuf::from(home)
            .join("Library")
            .join("Mobile Documents")
            .join("com~apple~CloudDocs");
        if base.is_dir() {
            return Some(base.join("AntarjalaSync"));
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let home = std::env::var_os("USERPROFILE")?;
        let base = PathBuf::from(home).join("iCloudDrive");
        if base.is_dir() {
            return Some(base.join("AntarjalaSync"));
        }
        None
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        None
    }
}

pub fn resolve_icloud_dir(custom: &str) -> Result<PathBuf, String> {
    let trimmed = custom.trim();
    if !trimmed.is_empty() {
        return Ok(Path::new(trimmed).to_path_buf());
    }
    default_icloud_dir().ok_or_else(|| {
        if cfg!(any(target_os = "linux", target_os = "android")) {
            "iCloud+ Drive is native on macOS, iOS, and Windows. On Linux/Android, enter a mounted iCloud Drive folder path or use Google Drive, OneDrive, Dropbox, or WebDAV.".into()
        } else {
            "iCloud+ Drive folder was not found. Sign in to iCloud Drive in system settings or specify a folder path.".into()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};

    fn spawn_mock_http<F>(handler: F) -> (String, std::thread::JoinHandle<()>)
    where
        F: Fn(&str, &str, &str, &[u8]) -> (u16, &'static str, Vec<u8>) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let url = format!("http://{addr}");
        let handle = std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let Ok(mut s) = stream else { break };
                let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
                let mut reader = BufReader::new(s.try_clone().unwrap());
                let mut req_line = String::new();
                if reader.read_line(&mut req_line).unwrap_or(0) == 0 {
                    continue;
                }
                let parts: Vec<&str> = req_line.trim().split_whitespace().collect();
                let method = parts.first().copied().unwrap_or("");
                let path = parts.get(1).copied().unwrap_or("");
                let mut content_len = 0usize;
                let mut header_all = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" || line == "\n" {
                        break;
                    }
                    let low = line.to_ascii_lowercase();
                    if let Some(rest) = low.strip_prefix("content-length:") {
                        content_len = rest.trim().parse().unwrap_or(0);
                    }
                    header_all.push_str(&line);
                }
                let mut body = vec![0u8; content_len];
                if content_len > 0 {
                    let _ = reader.read_exact(&mut body);
                }
                let (code, ctype, out) = handler(method, path, &header_all, &body);
                let resp = format!(
                    "HTTP/1.1 {code} OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    out.len()
                );
                let _ = s.write_all(resp.as_bytes());
                let _ = s.write_all(&out);
                let _ = s.flush();
            }
        });
        (url, handle)
    }

    #[test]
    fn pkce_and_callback_validation() {
        let (v, ch, st) = generate_pkce();
        assert!(v.len() >= 40);
        assert!(ch.len() >= 40);
        assert!(st.len() >= 16);
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(v.as_bytes()));
        assert_eq!(ch, expected);

        let ok = parse_oauth_callback(&format!("GET /callback?code=abc123&state={st} HTTP/1.1"), &st);
        assert_eq!(ok.unwrap(), "abc123");
        assert!(parse_oauth_callback("GET /callback?code=abc123&state=wrong HTTP/1.1", &st).is_err());
        assert!(parse_oauth_callback(&format!("GET /callback?error=access_denied&state={st} HTTP/1.1"), &st).is_err());
    }

    #[test]
    fn gdrive_mock_roundtrip() {
        let (base, h) = spawn_mock_http(|method, path, _, body| {
            if method == "GET" && path.starts_with("/drive/v3/files?spaces=appDataFolder") {
                (200, "application/json", br#"{"files":[{"id":"id_peer","name":"peer1.enc"}]}"#.to_vec())
            } else if method == "POST" && path.starts_with("/upload/drive/v3/files?uploadType=multipart") {
                assert!(String::from_utf8_lossy(body).contains("dev_a.enc"));
                (200, "application/json", br#"{"id":"id_a","name":"dev_a.enc"}"#.to_vec())
            } else if method == "GET" && path.contains("/drive/v3/files/id_peer?alt=media") {
                (200, "application/json", b"ENCRYPTED_PEER_GD".to_vec())
            } else {
                (404, "text/plain", b"not found".to_vec())
            }
        });
        let peers = sync_gdrive_with_base(&base, "tok", "dev_a", b"MY_ENC", "").unwrap();
        assert_eq!(peers, vec![b"ENCRYPTED_PEER_GD".to_vec()]);
        let _ = h.join();
    }

    #[test]
    fn onedrive_mock_roundtrip() {
        let (base, h) = spawn_mock_http(|method, path, _, _| {
            if method == "PUT" && path.contains("dev_a.enc") {
                (201, "application/json", br#"{"id":"od_a"}"#.to_vec())
            } else if method == "GET" && path.ends_with(":/children") {
                (200, "application/json", br#"{"value":[{"id":"od_a","name":"dev_a.enc"},{"id":"od_p","name":"peer2.enc"}]}"#.to_vec())
            } else if method == "GET" && path.contains("/items/od_p/content") {
                (200, "application/octet-stream", b"ENCRYPTED_PEER_OD".to_vec())
            } else {
                (404, "text/plain", b"not found".to_vec())
            }
        });
        let peers = sync_onedrive_with_base(&base, "tok", "dev_a", b"MY_ENC", "").unwrap();
        assert_eq!(peers, vec![b"ENCRYPTED_PEER_OD".to_vec()]);
        let _ = h.join();
    }

    #[test]
    fn dropbox_mock_roundtrip() {
        let (base, h) = spawn_mock_http(|method, path, headers, _| {
            if method == "POST" && path == "/2/files/upload" {
                assert!(headers.to_ascii_lowercase().contains("dropbox-api-arg:"));
                (200, "application/json", br#"{"name":"dev_a.enc"}"#.to_vec())
            } else if method == "POST" && path == "/2/files/list_folder" {
                (200, "application/json", br#"{"entries":[{"name":"dev_a.enc",".tag":"file"},{"name":"peer3.enc",".tag":"file"}]}"#.to_vec())
            } else if method == "POST" && path == "/2/files/download" {
                (200, "application/octet-stream", b"ENCRYPTED_PEER_DB".to_vec())
            } else {
                (404, "text/plain", b"not found".to_vec())
            }
        });
        let peers = sync_dropbox_with_base(&base, &base, "tok", "dev_a", b"MY_ENC", "").unwrap();
        assert_eq!(peers, vec![b"ENCRYPTED_PEER_DB".to_vec()]);
        let _ = h.join();
    }

    #[test]
    fn icloud_dir_safe_behavior() {
        let custom = resolve_icloud_dir("/tmp/custom-icloud").unwrap();
        assert_eq!(custom, PathBuf::from("/tmp/custom-icloud"));
        // default_icloud_dir() never panics on any OS.
        let _ = default_icloud_dir();
    }
}
