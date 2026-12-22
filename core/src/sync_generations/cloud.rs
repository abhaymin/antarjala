//! Experimental, blocking native OAuth and encrypted cloud API operations.
//! Run on a worker, never the UI thread. No credential persistence or callback listener.
use super::{oauth::AuthorizationAttempt, sealed::{SealedBlob, MAX_BLOB}, Manifest, Provider, SyncError};
use ring::rand::{SecureRandom, SystemRandom};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{sync::Arc, time::{Duration, Instant}};
use ureq::{Agent, tls::{RootCerts, TlsConfig}};
use url::{Url, form_urlencoded};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloudError {
    Invalid, Expired, Denied, Authentication, Conflict, RateLimited, Remote, Network, Payload,
    Sync(SyncError),
}
impl From<SyncError> for CloudError {
    fn from(e: SyncError) -> Self { Self::Sync(e) }
}

fn endpoints(provider: Provider) -> Result<(&'static str, &'static str, &'static str), CloudError> {
    match provider {
        Provider::GoogleDrive => Ok(("https://accounts.google.com/o/oauth2/v2/auth",
            "https://oauth2.googleapis.com/token", "https://www.googleapis.com/auth/drive.appdata")),
        Provider::OneDrive => Ok(("https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize",
            "https://login.microsoftonline.com/consumers/oauth2/v2.0/token",
            "https://graph.microsoft.com/Files.ReadWrite.AppFolder offline_access")),
        Provider::Dropbox => Ok(("https://www.dropbox.com/oauth2/authorize",
            "https://api.dropboxapi.com/oauth2/token",
            "files.content.read files.content.write files.metadata.read")),
        _ => Err(CloudError::Invalid),
    }
}

fn agent() -> Agent {
    Agent::config_builder()
        .https_only(true)
        .allow_non_standard_methods(true)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .tls_config(TlsConfig::builder()
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build())
        .build().new_agent()
}

fn check_status(status: u16) -> Result<(), CloudError> {
    match status {
        200..=299 => Ok(()),
        401 | 403 => Err(CloudError::Authentication),
        409 | 412 => Err(CloudError::Conflict),
        429 => Err(CloudError::RateLimited),
        _ => Err(CloudError::Remote),
    }
}

fn bounded_text(s: &str, length: usize) -> bool {
    !s.is_empty() && s.len() <= length && !s.chars().any(char::is_control)
}
fn bearer_valid(s: &str) -> bool {
    bounded_text(s, 16384) && s.bytes().all(|b| b.is_ascii_graphic())
}

/// Desktop public-client registration. Only explicit loopback HTTP redirects are allowed.
/// Register this exact callback with the provider; the caller binds a loopback listener first.
pub struct NativeLogin {
    provider: Provider,
    client_id: String,
    redirect: Url,
    attempt: AuthorizationAttempt,
    started: Instant,
}

impl NativeLogin {
    pub fn new(provider: Provider, client_id: &str, redirect: &str) -> Result<Self, CloudError> {
        endpoints(provider)?;
        if !bounded_text(client_id, 512) || redirect.len() > 2048 {
            return Err(CloudError::Invalid);
        }
        let redirect = Url::parse(redirect).map_err(|_| CloudError::Invalid)?;
        if redirect.scheme() != "http" || !matches!(redirect.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
            || redirect.port().is_none() || !redirect.username().is_empty() || redirect.password().is_some()
            || redirect.query().is_some() || redirect.fragment().is_some() {
            return Err(CloudError::Invalid);
        }
        Ok(Self { provider, client_id: client_id.into(), redirect,
            attempt: AuthorizationAttempt::new(provider)?, started: Instant::now() })
    }

    pub fn authorization_url(&self) -> Result<Url, CloudError> {
        let (endpoint, _, scopes) = endpoints(self.provider)?;
        let mut url = Url::parse(endpoint).map_err(|_| CloudError::Invalid)?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("client_id", &self.client_id)
                .append_pair("redirect_uri", self.redirect.as_str())
                .append_pair("response_type", "code")
                .append_pair("scope", scopes)
                .append_pair("state", self.attempt.state())
                .append_pair("code_challenge", self.attempt.challenge())
                .append_pair("code_challenge_method", self.attempt.challenge_method());
            match self.provider {
                Provider::GoogleDrive => { q.append_pair("access_type", "offline"); }
                Provider::Dropbox => { q.append_pair("token_access_type", "offline"); }
                _ => {}
            }
        }
        Ok(url)
    }

    /// Validate the exact callback origin/path, singleton parameters and state.
    /// Consumes the attempt regardless of success. Does not accept arbitrary token endpoints.
    fn code_form(self, callback: &str, google_desktop_secret: Option<&str>)
        -> Result<(Provider, String, String), CloudError> {
        if self.started.elapsed() > Duration::from_secs(600) { return Err(CloudError::Expired); }
        if callback.len() > 16384 { return Err(CloudError::Invalid); }
        if google_desktop_secret.is_some_and(|s| self.provider != Provider::GoogleDrive || !bounded_text(s, 1024)) {
            return Err(CloudError::Invalid);
        }
        let mut callback = Url::parse(callback).map_err(|_| CloudError::Invalid)?;
        if callback.fragment().is_some() { return Err(CloudError::Invalid); }
        let mut code = None;
        let mut state = None;
        let mut denied = false;
        for (k, v) in callback.query_pairs() {
            match k.as_ref() {
                "code" if code.is_none() => code = Some(v.into_owned()),
                "state" if state.is_none() => state = Some(v.into_owned()),
                "code" | "state" => return Err(CloudError::Invalid),
                "error" => denied = true,
                _ => {}
            }
        }
        callback.set_query(None);
        if callback != self.redirect { return Err(CloudError::Invalid); }
        let verifier = self.attempt.complete(self.provider, state.as_deref().ok_or(CloudError::Invalid)?)?;
        if denied { return Err(CloudError::Denied); }
        let code = code.filter(|c| bounded_text(c, 8192)).ok_or(CloudError::Invalid)?;
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.append_pair("grant_type", "authorization_code").append_pair("code", &code)
            .append_pair("client_id", &self.client_id).append_pair("redirect_uri", self.redirect.as_str())
            .append_pair("code_verifier", &verifier);
        if let Some(secret) = google_desktop_secret { form.append_pair("client_secret", secret); }
        Ok((self.provider, self.client_id, form.finish()))
    }

    /// An installed Google desktop client may require its non-confidential registration value.
    /// Never put confidential web-app secrets in this code or provide them to this method.
    pub fn exchange(self, callback: &str, google_desktop_secret: Option<&str>) -> Result<TokenSet, CloudError> {
        let (provider, client_id, form) = self.code_form(callback, google_desktop_secret)?;
        exchange_form(provider, client_id, &form)
    }
}

/// In-memory tokens only. No Debug, Clone, Serialize or general bearer accessor.
pub struct TokenSet {
    provider: Provider,
    client_id: String,
    access: String,
    refresh: Option<String>,
    expiry: Instant,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: u64,
    refresh_token: Option<String>,
}

fn exchange_form(provider: Provider, client_id: String, form: &str) -> Result<TokenSet, CloudError> {
    let (_, endpoint, _) = endpoints(provider)?;
    let mut response = agent().post(endpoint)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .send(form.as_bytes()).map_err(|_| CloudError::Network)?;
    check_status(response.status().as_u16())?;
    let bytes = response.body_mut().with_config().limit(65536).read_to_vec().map_err(|_| CloudError::Payload)?;
    let token: TokenResponse = serde_json::from_slice(&bytes).map_err(|_| CloudError::Payload)?;
    if !token.token_type.eq_ignore_ascii_case("bearer") || !bearer_valid(&token.access_token)
        || token.expires_in == 0 || token.refresh_token.as_ref().is_some_and(|s| !bearer_valid(s)) {
        return Err(CloudError::Payload);
    }
    let expiry = Instant::now().checked_add(Duration::from_secs(token.expires_in)).ok_or(CloudError::Payload)?;
    Ok(TokenSet { provider, client_id, access: token.access_token, refresh: token.refresh_token, expiry })
}

impl TokenSet {
    pub fn refresh(&mut self, google_desktop_secret: Option<&str>) -> Result<(), CloudError> {
        if google_desktop_secret.is_some_and(|s| self.provider != Provider::GoogleDrive || !bounded_text(s, 1024)) {
            return Err(CloudError::Invalid);
        }
        let refresh = self.refresh.as_ref().ok_or(CloudError::Authentication)?;
        let mut form = form_urlencoded::Serializer::new(String::new());
        form.append_pair("grant_type", "refresh_token").append_pair("refresh_token", refresh)
            .append_pair("client_id", &self.client_id);
        if let Some(secret) = google_desktop_secret { form.append_pair("client_secret", secret); }
        let mut next = exchange_form(self.provider, self.client_id.clone(), &form.finish())?;
        if next.refresh.is_none() { next.refresh = self.refresh.take(); }
        *self = next;
        Ok(())
    }

    fn authorization(&self, provider: Provider) -> Result<String, CloudError> {
        if self.provider != provider { return Err(CloudError::Invalid); }
        if Instant::now() >= self.expiry { return Err(CloudError::Expired); }
        Ok(format!("Bearer {}", self.access))
    }
}

// Restrict remote writes to opaque immutable names and never accept arbitrary paths.
fn dropbox_path(id: &str) -> Result<String, CloudError> {
    if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err(CloudError::Invalid);
    }
    Ok(format!("/{id}.sync"))
}

/// Dropbox app-folder API (requires App Folder registration, not Full Dropbox).
/// Discovery is bounded and returns only opaque object IDs; reconciliation is separate.
pub struct Dropbox<'a> { tokens: &'a TokenSet }

impl<'a> Dropbox<'a> {
    pub fn new(tokens: &'a TokenSet) -> Result<Self, CloudError> {
        tokens.authorization(Provider::Dropbox)?;
        Ok(Self { tokens })
    }

    pub fn publish(&self, blob: &SealedBlob) -> Result<String, CloudError> {
        let mut random = [0u8; 32];
        SystemRandom::new().fill(&mut random).map_err(|_| CloudError::Sync(SyncError::Crypto))?;
        let id: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let args = json!({"path":dropbox_path(&id)?, "mode":"add", "autorename":false, "strict_conflict":true});
        let mut response = agent().post("https://content.dropboxapi.com/2/files/upload")
            .header("Authorization", self.tokens.authorization(Provider::Dropbox)?.as_str())
            .header("Dropbox-API-Arg", args.to_string().as_str())
            .header("Content-Type", "application/octet-stream")
            .send(blob.as_bytes()).map_err(|_| CloudError::Network)?;
        check_status(response.status().as_u16())?;
        let bytes = response.body_mut().with_config().limit(65536).read_to_vec().map_err(|_| CloudError::Payload)?;
        let metadata: Value = serde_json::from_slice(&bytes).map_err(|_| CloudError::Payload)?;
        if metadata["path_lower"].as_str() != Some(dropbox_path(&id)?.as_str())
            || metadata["size"].as_u64() != Some(blob.as_bytes().len() as u64) {
            return Err(CloudError::Payload);
        }
        Ok(id)
    }

    /// Read all pages without interpreting a missing object as a deletion.
    /// Fail rather than return a partial list when a limit or API error occurs.
    pub fn list(&self) -> Result<Vec<String>, CloudError> {
        let mut ids = std::collections::BTreeSet::new();
        let mut cursor: Option<String> = None;
        for _ in 0..64 {
            let (endpoint, request) = match &cursor {
                None => ("https://api.dropboxapi.com/2/files/list_folder",
                    json!({"path":"","recursive":false,"include_deleted":false,"limit":200})),
                Some(c) => ("https://api.dropboxapi.com/2/files/list_folder/continue", json!({"cursor":c})),
            };
            let mut response = agent().post(endpoint)
                .header("Authorization", self.tokens.authorization(Provider::Dropbox)?.as_str())
                .header("Content-Type", "application/json")
                .send(request.to_string().as_bytes()).map_err(|_| CloudError::Network)?;
            check_status(response.status().as_u16())?;
            let bytes = response.body_mut().with_config().limit(2 * 1024 * 1024)
                .read_to_vec().map_err(|_| CloudError::Payload)?;
            let page: Value = serde_json::from_slice(&bytes).map_err(|_| CloudError::Payload)?;
            for item in page["entries"].as_array().ok_or(CloudError::Payload)? {
                if item[".tag"].as_str() != Some("file") { continue; }
                if let Some(id) = item["name"].as_str().and_then(|n| n.strip_suffix(".sync")) {
                    if dropbox_path(id).is_ok() { ids.insert(id.to_owned()); }
                }
            }
            if ids.len() > 10_000 { return Err(CloudError::Payload); }
            match page["has_more"].as_bool() {
                Some(false) => return Ok(ids.into_iter().collect()),
                Some(true) => {
                    let next = page["cursor"].as_str().filter(|s| bounded_text(s, 16384))
                        .ok_or(CloudError::Payload)?;
                    if cursor.as_deref() == Some(next) { return Err(CloudError::Payload); }
                    cursor = Some(next.to_owned());
                }
                None => return Err(CloudError::Payload),
            }
        }
        Err(CloudError::Payload)
    }

    pub fn read(&self, id: &str, master: &[u8; 32]) -> Result<Manifest, CloudError> {
        let args = json!({"path":dropbox_path(id)?});
        let mut response = agent().post("https://content.dropboxapi.com/2/files/download")
            .header("Authorization", self.tokens.authorization(Provider::Dropbox)?.as_str())
            .header("Dropbox-API-Arg", args.to_string().as_str())
            .send(&[] as &[u8]).map_err(|_| CloudError::Network)?;
        check_status(response.status().as_u16())?;
        let bytes = response.body_mut().with_config().limit(MAX_BLOB as u64).read_to_vec().map_err(|_| CloudError::Payload)?;
        Ok(SealedBlob::open(&bytes, master)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scopes_and_callback_binding() {
        for provider in [Provider::GoogleDrive, Provider::OneDrive, Provider::Dropbox] {
            let login = NativeLogin::new(provider, "client&test", "http://127.0.0.1:8395/callback").unwrap();
            let url = login.authorization_url().unwrap();
            let q: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
            assert_eq!(q["client_id"], "client&test");
            assert_eq!(q["code_challenge_method"], "S256");
            assert_eq!(q["scope"], endpoints(provider).unwrap().2);
            let mut cb = login.redirect.clone();
            cb.query_pairs_mut().append_pair("code", "a&b").append_pair("state", &q["state"]);
            let (_, _, form) = login.code_form(cb.as_str(), None).unwrap();
            let fields: std::collections::HashMap<_, _> = form_urlencoded::parse(form.as_bytes()).into_owned().collect();
            assert_eq!(fields["code"], "a&b");
            assert_eq!(fields["code_verifier"].len(), 43);
        }
    }
    #[test]
    fn rejects_mismatched_and_duplicate_callback_and_remote_redirect() {
        assert!(NativeLogin::new(Provider::Dropbox, "id", "http://example.com:8395/callback").is_err());
        let login = NativeLogin::new(Provider::Dropbox, "id", "http://127.0.0.1:8395/callback").unwrap();
        let state = login.attempt.state().to_owned();
        assert!(login.code_form(&format!("http://127.0.0.1:8396/callback?code=a&state={state}"), None).is_err());
        let login = NativeLogin::new(Provider::Dropbox, "id", "http://127.0.0.1:8395/callback").unwrap();
        let state = login.attempt.state().to_owned();
        assert!(login.code_form(&format!("http://127.0.0.1:8395/callback?code=a&code=b&state={state}"), None).is_err());
        assert!(dropbox_path("../file").is_err());
        assert_eq!(check_status(302), Err(CloudError::Remote));
        assert_eq!(check_status(429), Err(CloudError::RateLimited));
    }
}

// Google Drive and OneDrive store provider-specific object identifiers separately
// from random encrypted-object names. No update/delete API is exposed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloudObject {
    pub id: String,
    pub name: String,
}

fn object_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 512 &&
        id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_!.".contains(&b))
        && id != "." && id != ".."
}

fn object_name(name: &str) -> bool {
    name.strip_suffix(".sync").is_some_and(|id| dropbox_path(id).is_ok())
}

fn random_name() -> Result<String, CloudError> {
    let mut random = [0u8; 32];
    SystemRandom::new().fill(&mut random).map_err(|_| SyncError::Crypto)?;
    let id: String = random.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("{id}.sync"))
}

fn file_metadata(v: &Value) -> Result<CloudObject, CloudError> {
    let id = v["id"].as_str().filter(|s| object_id(s)).ok_or(CloudError::Payload)?;
    let name = v["name"].as_str().filter(|s| object_name(s)).ok_or(CloudError::Payload)?;
    Ok(CloudObject { id: id.to_owned(), name: name.to_owned() })
}

fn response_json(mut response: ureq::http::Response<ureq::Body>) -> Result<Value, CloudError> {
    check_status(response.status().as_u16())?;
    let bytes = response.body_mut().with_config().limit(2 * 1024 * 1024)
        .read_to_vec().map_err(|_| CloudError::Payload)?;
    serde_json::from_slice(&bytes).map_err(|_| CloudError::Payload)
}

fn read_sealed(mut response: ureq::http::Response<ureq::Body>, master: &[u8; 32]) -> Result<Manifest, CloudError> {
    check_status(response.status().as_u16())?;
    let bytes = response.body_mut().with_config().limit(MAX_BLOB as u64)
        .read_to_vec().map_err(|_| CloudError::Payload)?;
    Ok(SealedBlob::open(&bytes, master)?)
}

fn checked_https(raw: &str) -> Result<Url, CloudError> {
    if raw.len() > 16384 { return Err(CloudError::Payload); }
    let url = Url::parse(raw).map_err(|_| CloudError::Payload)?;
    if url.scheme() != "https" || url.port_or_known_default() != Some(443)
        || !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err(CloudError::Payload);
    }
    Ok(url)
}

fn graph_page(raw: &str) -> Result<Url, CloudError> {
    let url = checked_https(raw)?;
    if url.host_str() != Some("graph.microsoft.com") || !url.path().starts_with("/v1.0/") {
        return Err(CloudError::Payload);
    }
    Ok(url)
}

fn one_drive_transfer(raw: &str, upload: bool) -> Result<Url, CloudError> {
    let url = checked_https(raw)?;
    let host = url.host_str().ok_or(CloudError::Payload)?;
    // Only the documented consumer transfer domains; unknown hosts fail closed.
    let suffix = if upload { ".up.1drv.com" } else { ".files.1drv.com" };
    if !host.ends_with(suffix) { return Err(CloudError::Payload); }
    Ok(url)
}

pub struct GoogleDrive<'a> { tokens: &'a TokenSet }

impl<'a> GoogleDrive<'a> {
    pub fn new(tokens: &'a TokenSet) -> Result<Self, CloudError> {
        tokens.authorization(Provider::GoogleDrive)?;
        Ok(Self { tokens })
    }
    fn auth(&self) -> Result<String, CloudError> { self.tokens.authorization(Provider::GoogleDrive) }

    pub fn list(&self) -> Result<Vec<CloudObject>, CloudError> {
        let mut objects = std::collections::BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut cursor: Option<String> = None;
        for _ in 0..64 {
            let mut url = Url::parse("https://www.googleapis.com/drive/v3/files").map_err(|_| CloudError::Invalid)?;
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("spaces", "appDataFolder").append_pair("pageSize", "200")
                    .append_pair("fields", "nextPageToken,files(id,name,size)")
                    .append_pair("q", "trashed = false");
                if let Some(c) = &cursor { q.append_pair("pageToken", c); }
            }
            let page = response_json(agent().get(url.as_str()).header("Authorization", self.auth()?.as_str())
                .call().map_err(|_| CloudError::Network)?)?;
            for item in page["files"].as_array().ok_or(CloudError::Payload)? {
                if !item["name"].as_str().is_some_and(object_name) { continue; }
                let object = file_metadata(item)?;
                if let Some(old) = objects.insert(object.id.clone(), object.clone()) {
                    if old != object { return Err(CloudError::Payload); }
                }
            }
            if objects.len() > 10_000 { return Err(CloudError::Payload); }
            match page.get("nextPageToken") {
                None => return Ok(objects.into_values().collect()),
                Some(v) => {
                    let next = v.as_str().filter(|s| bounded_text(s, 16384)).ok_or(CloudError::Payload)?;
                    if !seen.insert(next.to_owned()) { return Err(CloudError::Payload); }
                    cursor = Some(next.to_owned());
                }
            }
        }
        Err(CloudError::Payload)
    }

    pub fn publish(&self, blob: &SealedBlob) -> Result<CloudObject, CloudError> {
        let name = random_name()?;
        let metadata = json!({"name":name, "parents":["appDataFolder"],
            "mimeType":"application/octet-stream"});
        let response = agent().post("https://www.googleapis.com/upload/drive/v3/files?uploadType=resumable&fields=id,name,size")
            .header("Authorization", self.auth()?.as_str())
            .header("Content-Type", "application/json")
            .header("X-Upload-Content-Type", "application/octet-stream")
            .header("X-Upload-Content-Length", blob.as_bytes().len().to_string().as_str())
            .send(metadata.to_string().as_bytes()).map_err(|_| CloudError::Network)?;
        check_status(response.status().as_u16())?;
        let raw = response.headers().get("location").and_then(|v| v.to_str().ok()).ok_or(CloudError::Payload)?;
        let url = checked_https(raw)?;
        if url.host_str() != Some("www.googleapis.com") || url.path() != "/upload/drive/v3/files" {
            return Err(CloudError::Payload);
        }
        let len = blob.as_bytes().len();
        let response = agent().put(url.as_str())
            .header("Authorization", self.auth()?.as_str())
            .header("Content-Type", "application/octet-stream")
            .header("Content-Range", format!("bytes 0-{}/{len}", len - 1).as_str())
            .send(blob.as_bytes()).map_err(|_| CloudError::Network)?;
        if !matches!(response.status().as_u16(), 200 | 201) {
            check_status(response.status().as_u16())?;
            return Err(CloudError::Remote);
        }
        let metadata = response_json(response)?;
        let object = file_metadata(&metadata)?;
        if object.name != name || metadata["size"].as_str().and_then(|s| s.parse::<usize>().ok()) != Some(len) {
            return Err(CloudError::Payload);
        }
        Ok(object)
    }

    pub fn read(&self, id: &str, master: &[u8; 32]) -> Result<Manifest, CloudError> {
        if !object_id(id) { return Err(CloudError::Invalid); }
        let url = format!("https://www.googleapis.com/drive/v3/files/{id}?alt=media");
        let response = agent().get(url.as_str()).header("Authorization", self.auth()?.as_str())
            .call().map_err(|_| CloudError::Network)?;
        read_sealed(response, master)
    }
}

pub struct OneDrive<'a> { tokens: &'a TokenSet }

impl<'a> OneDrive<'a> {
    pub fn new(tokens: &'a TokenSet) -> Result<Self, CloudError> {
        tokens.authorization(Provider::OneDrive)?;
        Ok(Self { tokens })
    }
    fn auth(&self) -> Result<String, CloudError> { self.tokens.authorization(Provider::OneDrive) }
    fn root(&self) -> Result<String, CloudError> {
        let item = response_json(agent().get("https://graph.microsoft.com/v1.0/me/drive/special/approot")
            .header("Authorization", self.auth()?.as_str()).call().map_err(|_| CloudError::Network)?)?;
        let id = item["id"].as_str().filter(|s| object_id(s)).ok_or(CloudError::Payload)?;
        Ok(id.to_owned())
    }

    pub fn list(&self) -> Result<Vec<CloudObject>, CloudError> {
        let root = self.root()?;
        let mut url = graph_page(&format!("https://graph.microsoft.com/v1.0/me/drive/items/{root}/children?$select=id,name,file,size&$top=200"))?;
        let expected_path = url.path().to_owned();
        let mut objects = std::collections::BTreeMap::new();
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..64 {
            if !seen.insert(url.as_str().to_owned()) { return Err(CloudError::Payload); }
            let page = response_json(agent().get(url.as_str()).header("Authorization", self.auth()?.as_str())
                .call().map_err(|_| CloudError::Network)?)?;
            for item in page["value"].as_array().ok_or(CloudError::Payload)? {
                if !item["file"].is_object() || !item["name"].as_str().is_some_and(object_name) { continue; }
                let object = file_metadata(item)?;
                if let Some(old) = objects.insert(object.id.clone(), object.clone()) {
                    if old != object { return Err(CloudError::Payload); }
                }
            }
            if objects.len() > 10_000 { return Err(CloudError::Payload); }
            match page.get("@odata.nextLink") {
                None => return Ok(objects.into_values().collect()),
                Some(v) => {
                    url = graph_page(v.as_str().ok_or(CloudError::Payload)?)?;
                    if url.path() != expected_path { return Err(CloudError::Payload); }
                }
            }
        }
        Err(CloudError::Payload)
    }

    pub fn publish(&self, blob: &SealedBlob) -> Result<CloudObject, CloudError> {
        let name = random_name()?;
        let root = self.root()?;
        let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{root}:/{name}:/createUploadSession");
        let body = json!({"item":{"@microsoft.graph.conflictBehavior":"fail","name":name}});
        let session = response_json(agent().post(url.as_str()).header("Authorization", self.auth()?.as_str())
            .header("Content-Type", "application/json").send(body.to_string().as_bytes())
            .map_err(|_| CloudError::Network)?)?;
        let transfer = one_drive_transfer(session["uploadUrl"].as_str().ok_or(CloudError::Payload)?, true)?;
        let len = blob.as_bytes().len();
        // Single final range, bounded by the envelope size, with no bearer header.
        let response = agent().put(transfer.as_str())
            .header("Content-Type", "application/octet-stream")
            .header("Content-Range", format!("bytes 0-{}/{len}", len - 1).as_str())
            .send(blob.as_bytes()).map_err(|_| CloudError::Network)?;
        if !matches!(response.status().as_u16(), 200 | 201) {
            check_status(response.status().as_u16())?;
            return Err(CloudError::Remote);
        }
        let metadata = response_json(response)?;
        let object = file_metadata(&metadata)?;
        if object.name != name || metadata["size"].as_u64() != Some(len as u64) {
            return Err(CloudError::Payload);
        }
        Ok(object)
    }

    pub fn read(&self, id: &str, master: &[u8; 32]) -> Result<Manifest, CloudError> {
        if !object_id(id) { return Err(CloudError::Invalid); }
        let url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{id}/content");
        let response = agent().get(url.as_str()).header("Authorization", self.auth()?.as_str())
            .call().map_err(|_| CloudError::Network)?;
        if response.status().as_u16() != 302 { return read_sealed(response, master); }
        let location = response.headers().get("location").and_then(|v| v.to_str().ok()).ok_or(CloudError::Payload)?;
        let transfer = one_drive_transfer(location, false)?;
        // Never reuse the Graph bearer on a preauthenticated download URL.
        let data = agent().get(transfer.as_str()).call().map_err(|_| CloudError::Network)?;
        read_sealed(data, master)
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    #[test]
    fn rejects_unsafe_remote_ids_and_urls() {
        assert!(object_id("ABC!123_abc"));
        for id in ["", "..", "x/y", "x?y", "x%2f", "x\\y"] { assert!(!object_id(id)); }
        for url in ["http://a.files.1drv.com/x", "https://a.files.1drv.com.evil.test/x",
            "https://x@a.files.1drv.com/x", "https://a.files.1drv.com:8443/x",
            "https://127.0.0.1/x"] {
            assert!(one_drive_transfer(url, false).is_err());
        }
        assert!(one_drive_transfer("https://a.files.1drv.com/x", false).is_ok());
        assert!(one_drive_transfer("https://a.up.1drv.com/x", true).is_ok());
        assert!(graph_page("https://evil.test/v1.0/me").is_err());
    }
    #[test]
    fn metadata_requires_opaque_name() {
        let name = format!("{}.sync", "a".repeat(64));
        assert!(file_metadata(&json!({"id":"abc!1","name":name})).is_ok());
        assert!(file_metadata(&json!({"id":"abc!1","name":"unrelated.txt"})).is_err());
    }
}

/// HTTPS-only WebDAV adapter.
pub mod webdav;
