// What Search keeps between launches: small JSON files, the same ones search-v writes.

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The person's own folder, on every OS.
pub fn user_home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE")).unwrap_or_default())
}

static HOME: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// A phone's app is told its folder by the system. The first one given stays.
pub fn set_home(dir: PathBuf) {
    let _ = HOME.set(dir);
}

/// The tests' own folder, empty, for one test at a time: they share a process, and it has one folder.
#[cfg(test)]
pub fn test_home() -> (std::sync::MutexGuard<'static, ()>, PathBuf) {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("antarjala-core-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    set_home(dir.clone());
    (one, dir)
}

/// Where the files live: the folder given, else `$SEARCH_HOME`, else the OS's place for an app's data.
pub fn home() -> PathBuf {
    if let Some(dir) = HOME.get() {
        return dir.clone();
    }
    let dir = std::env::var("SEARCH_HOME").map(PathBuf::from).unwrap_or_else(|_| {
        let data = if cfg!(target_os = "macos") {
            user_home().join("Library/Application Support")
        } else if cfg!(windows) {
            std::env::var("APPDATA").map(PathBuf::from).unwrap_or_else(|_| user_home().join("AppData/Roaming"))
        } else {
            std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|_| user_home().join(".local/share"))
        };
        let dir = data.join(crate::brand::FOLDER);
        // Before the rename the folder was "search-rs": move it once, so nothing is left behind.
        let old = data.join("search-rs");
        if crate::brand::FOLDER == "antarjala" && !dir.exists() && old.is_dir() {
            let _ = std::fs::rename(&old, &dir);
        }
        dir
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Where the local socket `name` lives: with the other files, unless that path is too long for one.
pub fn socket(name: &str) -> PathBuf {
    fit_socket(home().join(name), &user_home())
}

/// macOS allows 103 bytes in a socket's path (Linux 107), and a sandboxed Mac app's data folder is longer.
/// Then a short name straight in the person's folder, one for each full path.
fn fit_socket(path: PathBuf, base: &std::path::Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    if path.as_os_str().len() <= 103 {
        return path;
    }
    let sum = Sha256::digest(path.to_string_lossy().as_bytes());
    base.join(format!(".anta-{:02x}{:02x}{:02x}{:02x}.sock", sum[0], sum[1], sum[2], sum[3]))
}

/// The folder chosen in Settings, "" for the desktop's own: said at a start and at each change.
static DOWNLOADS_TO: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());

pub fn downloads_to(folder: &str) {
    *DOWNLOADS_TO.write().unwrap() = folder.into();
}

/// Where downloads go: the folder chosen in Settings while it is there (a drive may be unplugged), else the desktop's.
pub fn downloads() -> PathBuf {
    let chosen = PathBuf::from(&*DOWNLOADS_TO.read().unwrap());
    if chosen.is_absolute() && chosen.is_dir() { chosen } else { desktop_downloads() }
}

/// The desktop's Downloads folder (XDG's, on Linux).
pub fn desktop_downloads() -> PathBuf {
    if cfg!(target_os = "linux") {
        let dirs = std::fs::read_to_string(user_home().join(".config/user-dirs.dirs")).unwrap_or_default();
        if let Some(line) = dirs.lines().find(|l| l.starts_with("XDG_DOWNLOAD_DIR=")) {
            let v = line["XDG_DOWNLOAD_DIR=".len()..].trim_matches('"').replace("$HOME", &user_home().to_string_lossy());
            return PathBuf::from(v);
        }
    }
    user_home().join("Downloads")
}

/// A phone's own first settings: site tiles, a background, and dark pages at night.
pub fn phone_settings() -> Settings {
    Settings { tiles: true, wall: "gradient".into(), wall_value: crate::brand::WALL.into(), dusk: true, ..Default::default() }
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(home().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Loads `settings.json` with every field normalized to safe, cross-platform bounds.
pub fn load_settings() -> Settings {
    let mut s: Settings = load("settings.json");
    s.normalize();
    s
}

/// Written whole and swapped in, so a crash mid-write never leaves half a file.
pub fn save<T: Serialize>(name: &str, value: &T) {
    let path = home().join(name);
    let tmp = path.with_extension("tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(value) {
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Writes a sensitive file atomically with owner-only permissions (`0o600`) on Unix.
pub fn save_private(name: &str, bytes: &[u8]) -> Result<(), String> {
    let dir = home();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(name);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// That a vault is open, and when it was last used: an empty file and its date. Locked, by the person or by
/// itself, it goes, so that a restart never opens what was locked.
pub fn mark_open(name: &str) {
    let _ = save_private(name, b"");
}

pub fn unmark_open(name: &str) {
    let _ = std::fs::remove_file(home().join(name));
}

/// Whether it was left open, and not for longer than it stays so by itself (`minutes`; 0: always).
pub fn left_open(name: &str, minutes: u32) -> bool {
    let used = std::fs::metadata(home().join(name)).and_then(|m| m.modified()).ok();
    // A clock put back says nothing of how long it was.
    used.is_some_and(|t| minutes == 0 || t.elapsed().is_ok_and(|d| d.as_secs() <= minutes as u64 * 60))
}

pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub engine: String,
    pub custom_engine: String,
    pub theme: String,
    pub layout: String,
    pub folded: bool,
    pub side_width: i32,
    pub shield: bool,
    pub shield_paused: Vec<String>,
    pub keep_awake: bool,
    pub awake_sites: Vec<String>,
    pub dusk: bool,
    pub dusk_off: Vec<String>,
    pub wall: String,
    pub wall_value: String,
    pub sleep_minutes: u32,
    pub glass: bool,
    pub glass_clear: f32,
    pub keywords: Vec<Keyword>,
    pub peek: bool,
    pub translate_to: String,
    /// Where downloads go: a folder's full path, or empty for the desktop's own. Set only from Settings.
    pub download_folder: String,
    /// Each download asks for its place and name first.
    pub download_ask: bool,
    /// The list of finished downloads goes when the browser closes; the files stay.
    pub download_forget: bool,
    /// The browser's own words: a code from lang::LANGS, "en", or empty for the desktop's.
    pub language: String,
    pub side_position: String,
    pub side_hides: bool,
    pub side_compact: bool,
    pub hide_new_tab_row: bool,
    pub wall_behind: bool,
    pub wall_strength: f32,
    pub tiles: bool,
    /// The page as a card (Search 1.0.5's default) or reaching the window's edges.
    pub page_card: bool,
    /// The tab in front fills as you scroll down its page (Search's "Show how far you've read").
    pub shows_reading: bool,
    /// Who keeps passwords: "browser" (the built-in encrypted self-vault), "bitwarden" (direct
    /// native Bitwarden/Vaultwarden integration, zero plugins), "app" (external desktop adapter),
    /// "extension" (desktop extension), or "system" (OS autofill service on mobile).
    pub passwords: String,
    /// The app, for "app": one of vault::APPS by name, or the full path of your own adapter.
    /// Set only from Settings: it is a command the browser runs.
    pub password_app: String,
    /// Where to look when the one above has nothing: "bitwarden", one of vault::APPS by name, or "". The browser's own
    /// vault always comes after it.
    pub password_second: String,
    /// For "browser" / "bitwarden": a sign-in that was sent is "save"d on its own (with Undo), or "ask"ed about first.
    pub password_saving: String,
    /// Minutes of inactivity before the vault auto-locks (0 = keep unlocked for session).
    pub vault_lock_minutes: u32,
    /// Allow OS keyring / Keystore / Keychain key wrapping for convenient unlock.
    pub vault_biometric: bool,
    /// A vault that was open when the browser closed opens again with it, with the key the system's keyring keeps.
    /// Off, every start asks for the master password.
    pub vault_stay_open: bool,
    /// Seconds before a copied password is cleared from the clipboard.
    pub vault_clipboard_seconds: u32,
    /// Refuse to autofill passwords on non-HTTPS pages (except localhost / 127.0.0.1 / [::1]).
    pub vault_require_https: bool,
    /// Bitwarden's passkeys ask for the master password: while it is locked, and where a site wants to be sure.
    pub passkey_password: bool,
    /// Password generator preferences shared across all platforms.
    pub gen_mode: String,
    pub gen_length: u32,
    pub gen_upper: bool,
    pub gen_lower: bool,
    pub gen_digits: bool,
    pub gen_symbols: bool,
    pub gen_avoid_ambiguous: bool,
    pub gen_words: u32,
    pub gen_separator: String,
    pub gen_capitalize: bool,
    pub gen_include_number: bool,
    /// Direct Bitwarden or self-hosted Vaultwarden server URL.
    pub bitwarden_server: String,
    /// Email address for direct Bitwarden / Vaultwarden sign-in.
    pub bitwarden_email: String,
    /// Optional path to a custom root CA PEM file for self-hosted Vaultwarden servers.
    pub bitwarden_ca_pem: String,
    /// Minutes between background Bitwarden/Vaultwarden syncs (0 = manual only).
    pub bitwarden_sync_minutes: u32,
    /// Isolate cookies and site storage per Space (Work vs Personal containers).
    pub space_containers: bool,
    /// Always show a compact URL/security bar at the top of the sidebar column.
    pub show_address_bar: bool,
    /// Zero-server encrypted sync backend: "off", "folder", "webdav", "gdrive", "onedrive", "dropbox", "icloud", "sftp", "ftp", "smb", or "nfs".
    pub sync_mode: String,
    /// Local folder path for folder / iCloud+ encrypted sync.
    pub sync_folder: String,
    /// WebDAV server URL for direct encrypted sync (NAS / Nextcloud).
    pub sync_webdav_url: String,
    /// WebDAV username (password lives only in private sync.key).
    pub sync_webdav_user: String,
    /// Optional OAuth 2.0 client ID for Google Drive / OneDrive / Dropbox sync.
    pub sync_oauth_client_id: String,
    /// Local NAS host or IP for SFTP, FTP/FTPS, SMB, or NFS sync.
    pub sync_nas_host: String,
    /// Local NAS port (0 = protocol default: 22 SFTP, 21 FTP/FTPS, 445 SMB, 2049 NFS).
    pub sync_nas_port: u16,
    /// Local NAS username (password lives only in private sync.key).
    pub sync_nas_user: String,
    /// SMB share name or NFS export path.
    pub sync_nas_share: String,
    /// Remote directory path (SFTP/FTP/SMB/NFS) or local mount override path.
    pub sync_nas_path: String,
    /// Optional SSH private key path for SFTP sync.
    pub sync_ssh_key: String,
    /// Require explicit FTPS (AUTH TLS / PROT P) for FTP sync.
    pub sync_ftp_tls: bool,
    /// Minutes between automatic background syncs (0 = manual only).
    /// The second and third places, each given the same encrypted copy as the one above (`sync.rs`).
    pub sync_more: Vec<SyncPlace>,
    pub sync_interval_minutes: u32,
    /// Include the encrypted self-vault (`vault.enc`) inside synced snapshots.
    pub sync_include_vault: bool,
    /// Human-readable device label shown in "Tabs from other devices".
    pub sync_device_name: String,
    /// Enable the built-in MCP server for AI coding agents (off by default).
    pub mcp_enabled: bool,
    /// Allow MCP agents to click/type on non-sensitive pages (off by default).
    pub mcp_allow_interact: bool,
    /// Enable the optional BYOK / local-first AI assistant (off by default).
    pub ai_enabled: bool,
    /// Show the AI assistant docked beside web pages so you can chat across sites.
    pub ai_docked: bool,
    /// AI provider: "ollama", "gemini", "openai", "anthropic", or "openrouter".
    pub ai_provider: String,
    /// Base URL for Ollama / OpenAI-compatible AI providers.
    pub ai_endpoint: String,
    /// Model identifier for the chosen AI provider.
    pub ai_model: String,
    /// On a phone: the bar at the "bottom" of the screen, or the "top".
    pub bar: String,
    /// A phone's private tabs: "dark", always, or "own", the look of the other tabs.
    pub private_look: String,
    /// Text size: "phone", as the system has it, or "large", "larger", "largest".
    pub text_size: String,
    /// Pages in a plain font, with room between letters, words and lines: easier to read with dyslexia.
    pub easy_read: bool,
    /// Pages that keep still and play nothing by themselves, and an app that does not move: fewer distractions.
    pub calm: bool,
}

/// How many places sync can go to at once.
pub const SYNC_PLACES: usize = 3;

/// One place sync goes to; what it needs that is secret is in sync.key.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SyncPlace {
    pub mode: String,
    pub folder: String,
    pub webdav_url: String,
    pub webdav_user: String,
    pub oauth_client_id: String,
    pub nas_host: String,
    pub nas_port: u16,
    pub nas_user: String,
    pub nas_share: String,
    pub nas_path: String,
    pub ssh_key: String,
    pub ftp_tls: bool,
}

impl Default for SyncPlace {
    fn default() -> Self {
        let e = String::new;
        SyncPlace { mode: "off".into(), folder: e(), webdav_url: e(), webdav_user: e(), oauth_client_id: e(), nas_host: e(), nas_port: 0, nas_user: e(), nas_share: e(), nas_path: e(), ssh_key: e(), ftp_tls: true }
    }
}

impl Settings {
    /// Where sync goes: 0 the first place, 1 and 2 the backups.
    pub fn sync_place(&self, n: usize) -> SyncPlace {
        if n > 0 {
            return self.sync_more.get(n - 1).cloned().unwrap_or_default();
        }
        SyncPlace {
            mode: self.sync_mode.clone(),
            folder: self.sync_folder.clone(),
            webdav_url: self.sync_webdav_url.clone(),
            webdav_user: self.sync_webdav_user.clone(),
            oauth_client_id: self.sync_oauth_client_id.clone(),
            nas_host: self.sync_nas_host.clone(),
            nas_port: self.sync_nas_port,
            nas_user: self.sync_nas_user.clone(),
            nas_share: self.sync_nas_share.clone(),
            nas_path: self.sync_nas_path.clone(),
            ssh_key: self.sync_ssh_key.clone(),
            ftp_tls: self.sync_ftp_tls,
        }
    }

    pub fn set_sync_place(&mut self, n: usize, p: SyncPlace) {
        if n >= SYNC_PLACES {
            return;
        }
        if n > 0 {
            if self.sync_more.len() < n {
                self.sync_more.resize(n, SyncPlace::default());
            }
            self.sync_more[n - 1] = p;
            return;
        }
        self.sync_mode = p.mode;
        self.sync_folder = p.folder;
        self.sync_webdav_url = p.webdav_url;
        self.sync_webdav_user = p.webdav_user;
        self.sync_oauth_client_id = p.oauth_client_id;
        self.sync_nas_host = p.nas_host;
        self.sync_nas_port = p.nas_port;
        self.sync_nas_user = p.nas_user;
        self.sync_nas_share = p.nas_share;
        self.sync_nas_path = p.nas_path;
        self.sync_ssh_key = p.ssh_key;
        self.sync_ftp_tls = p.ftp_tls;
    }

    /// Sync has at least one place to go.
    pub fn syncs(&self) -> bool {
        (0..SYNC_PLACES).any(|n| self.sync_place(n).mode != "off")
    }

    /// Clamps and validates every field so all platforms share identical config invariants.
    pub fn normalize(&mut self) {
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = "system".into();
        }
        if !matches!(self.layout.as_str(), "side" | "top") {
            self.layout = "side".into();
        }
        if !matches!(self.side_position.as_str(), "left" | "right") {
            self.side_position = "left".into();
        }
        if !matches!(self.wall.as_str(), "none" | "colour" | "gradient" | "picture") {
            self.wall = "none".into();
        }
        self.wall_strength = self.wall_strength.clamp(0.0, 1.0);
        self.glass_clear = self.glass_clear.clamp(0.0, 1.0);
        if !matches!(self.passwords.as_str(), "browser" | "bitwarden" | "app" | "extension" | "system") {
            self.passwords = "browser".into();
        }
        if !matches!(self.password_saving.as_str(), "save" | "ask") {
            self.password_saving = "save".into();
        }
        if !matches!(self.vault_lock_minutes, 0 | 5 | 15 | 30 | 60) {
            self.vault_lock_minutes = 15;
        }
        if !matches!(self.vault_clipboard_seconds, 15 | 30 | 60) {
            self.vault_clipboard_seconds = 30;
        }
        if !matches!(self.gen_mode.as_str(), "password" | "passphrase") {
            self.gen_mode = "password".into();
        }
        self.gen_length = self.gen_length.clamp(8, 128);
        self.gen_words = self.gen_words.clamp(4, 20);
        if !matches!(self.gen_separator.as_str(), "-" | "." | "_" | " ") {
            self.gen_separator = "-".into();
        }
        self.bitwarden_server = self.bitwarden_server.trim().trim_end_matches('/').to_string();
        if self.bitwarden_server.is_empty() {
            self.bitwarden_server = "https://vault.bitwarden.com".into();
        }
        self.bitwarden_email = self.bitwarden_email.trim().to_string();
        self.bitwarden_ca_pem = self.bitwarden_ca_pem.trim().to_string();
        self.sync_more.truncate(SYNC_PLACES - 1);
        for n in 0..=self.sync_more.len() {
            let mut p = self.sync_place(n);
            if !matches!(p.mode.as_str(), "off" | "folder" | "webdav" | "gdrive" | "onedrive" | "dropbox" | "icloud" | "sftp" | "ftp" | "smb" | "nfs") {
                p.mode = "off".into();
            }
            for v in [&mut p.folder, &mut p.webdav_url, &mut p.webdav_user, &mut p.oauth_client_id, &mut p.nas_host, &mut p.nas_user, &mut p.nas_share, &mut p.nas_path, &mut p.ssh_key] {
                *v = v.trim().to_string();
            }
            p.webdav_url = p.webdav_url.trim_end_matches('/').to_string();
            self.set_sync_place(n, p);
        }
        if !matches!(self.sync_interval_minutes, 0 | 5 | 15 | 30 | 60) {
            self.sync_interval_minutes = 15;
        }
        self.sync_device_name = self.sync_device_name.trim().to_string();
        if !matches!(self.ai_provider.as_str(), "ollama" | "gemini" | "openai" | "anthropic" | "openrouter") {
            self.ai_provider = "ollama".into();
        }
        self.ai_endpoint = self.ai_endpoint.trim().trim_end_matches('/').to_string();
        if self.ai_endpoint.is_empty() {
            self.ai_endpoint = "http://127.0.0.1:11434".into();
        }
        self.ai_model = self.ai_model.trim().to_string();
        if self.ai_model.is_empty() {
            self.ai_model = "llama3.2".into();
        }
        if !matches!(self.bar.as_str(), "bottom" | "top") {
            self.bar = "bottom".into();
        }
        if !matches!(self.private_look.as_str(), "dark" | "own") {
            self.private_look = "dark".into();
        }
        if !matches!(self.text_size.as_str(), "phone" | "large" | "larger" | "largest") {
            self.text_size = "phone".into();
        }
    }
}

/// "yt cats" goes to `template` with %s as the words (Keyword.swift).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Keyword {
    pub keyword: String,
    pub template: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            engine: "google".into(),
            custom_engine: String::new(),
            theme: "system".into(),
            layout: "side".into(),
            folded: false,
            side_width: 232,
            shield: true,
            shield_paused: vec![],
            keep_awake: false,
            awake_sites: vec![],
            download_folder: String::new(),
            download_ask: false,
            download_forget: false,
            dusk: false,
            dusk_off: vec![],
            wall: crate::brand::DESKTOP_WALL.0.into(),
            wall_value: crate::brand::DESKTOP_WALL.1.into(),
            sleep_minutes: 30,
            glass: true,
            glass_clear: 0.5,
            keywords: vec![],
            peek: true,
            translate_to: String::new(),
            language: String::new(),
            side_position: "left".into(),
            side_hides: false,
            side_compact: false,
            hide_new_tab_row: false,
            wall_behind: false,
            wall_strength: 1.0,
            tiles: false,
            page_card: true,
            shows_reading: true,
            passwords: "browser".into(),
            password_app: "rbw".into(),
            password_second: String::new(),
            password_saving: "save".into(),
            vault_lock_minutes: 15,
            vault_biometric: true,
            vault_stay_open: false,
            vault_clipboard_seconds: 30,
            vault_require_https: true,
            passkey_password: true,
            gen_mode: "password".into(),
            gen_length: 20,
            gen_upper: true,
            gen_lower: true,
            gen_digits: true,
            gen_symbols: true,
            gen_avoid_ambiguous: true,
            gen_words: 6,
            gen_separator: "-".into(),
            gen_capitalize: false,
            gen_include_number: false,
            bitwarden_server: "https://vault.bitwarden.com".into(),
            bitwarden_email: String::new(),
            bitwarden_ca_pem: String::new(),
            bitwarden_sync_minutes: 15,
            space_containers: false,
            show_address_bar: false,
            sync_mode: "off".into(),
            sync_folder: String::new(),
            sync_webdav_url: String::new(),
            sync_webdav_user: String::new(),
            sync_oauth_client_id: String::new(),
            sync_nas_host: String::new(),
            sync_nas_port: 0,
            sync_nas_user: String::new(),
            sync_nas_share: String::new(),
            sync_nas_path: String::new(),
            sync_ssh_key: String::new(),
            sync_ftp_tls: true,
            sync_more: vec![],
            sync_interval_minutes: 15,
            sync_include_vault: false,
            sync_device_name: String::new(),
            mcp_enabled: false,
            mcp_allow_interact: false,
            ai_enabled: false,
            ai_docked: true,
            ai_provider: "ollama".into(),
            ai_endpoint: "http://127.0.0.1:11434".into(),
            ai_model: "llama3.2".into(),
            bar: "bottom".into(),
            private_look: "dark".into(),
            text_size: "phone".into(),
            easy_read: false,
            calm: false,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
    pub pinned: bool,
    /// 0: in no group.
    pub group: u64,
}

// Recently closed tabs are stored oldest first, separately from the live session.
pub const CLOSED_TAB_LIMIT: usize = 100;

pub fn remember_closed(tabs: &mut Vec<SavedTab>, url: &str, title: &str, private: bool) {
    if private || url.is_empty() {
        return;
    }
    tabs.push(SavedTab { url: url.into(), title: title.into(), pinned: false, group: 0 });
    if tabs.len() > CLOSED_TAB_LIMIT {
        tabs.drain(..tabs.len() - CLOSED_TAB_LIMIT);
    }
}

/// Preserve ordinary web addresses only. Internal pages, local files and data URLs
/// can still be reopened during this run, but are never written to recovery storage.
pub fn closed_for_disk(tabs: &[SavedTab]) -> Vec<SavedTab> {
    let mut kept: Vec<_> = tabs.iter().filter(|t| t.url.starts_with("https://") || t.url.starts_with("http://")).cloned().collect();
    if kept.len() > CLOSED_TAB_LIMIT {
        kept.drain(..kept.len() - CLOSED_TAB_LIMIT);
    }
    kept
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SavedGroup {
    pub id: u64,
    pub name: String,
    pub collapsed: bool,
    pub colour: usize,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct SavedSpace {
    pub name: String,
    pub active: usize,
    pub groups: Vec<SavedGroup>,
    /// Tabs shown together, by their places in `tabs`.
    pub splits: Vec<Vec<usize>>,
    pub tabs: Vec<SavedTab>,
}

impl Default for SavedSpace {
    fn default() -> Self {
        SavedSpace { name: "Home".into(), active: 0, groups: vec![], splits: vec![], tabs: vec![] }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Session {
    pub space: usize,
    pub spaces: Vec<SavedSpace>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub visits: u32,
    pub last: u64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub folder: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Hidden {
    pub selector: String,
    pub label: String,
    pub date: u64,
}

pub type HiddenBySite = BTreeMap<String, Vec<Hidden>>;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Download {
    /// A desktop private download is shown during this run, never saved.
    #[serde(skip)]
    pub private: bool,
    pub url: String,
    pub path: String,
    pub done: bool,
    /// A phone's: the file's whole size in bytes, when it is known.
    #[serde(skip_serializing_if = "is_zero")]
    pub size: u64,
    /// A phone's: when it began, in seconds since 1970.
    #[serde(skip_serializing_if = "is_zero")]
    pub when: u64,
    /// A phone's: stopped by the reader, to go on from where it was.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
}

/// Only remove completed history entries. Leave files and unfinished jobs alone.
pub fn clear_finished_downloads(downloads: &mut Vec<Download>) {
    downloads.retain(|d| !d.done);
}

/// Persist regular downloads only, including when saving while a private download runs. With `forget`, only those
/// still to finish: they can be gone on with after a restart.
pub fn downloads_for_disk(downloads: &[Download], forget: bool) -> Vec<Download> {
    downloads.iter().filter(|d| !d.private && !(forget && d.done)).cloned().collect()
}

fn is_zero(n: &u64) -> bool { *n == 0 }

/// Whether a list of sites holds `host`, or the site it is under.
pub fn holds(sites: &[String], host: &str) -> bool {
    sites.iter().any(|s| host == s || (s.contains('.') && host.ends_with(&format!(".{s}"))))
}

/// A page seen: one entry per address, newest first, at most 5000.
pub fn remember(history: &mut Vec<Visit>, url: &str, title: &str, at: u64) {
    if url.is_empty() || url.starts_with("about:") || url.starts_with("data:") {
        return;
    }
    let visits = match history.iter().position(|v| v.url == url) {
        Some(i) => history.remove(i).visits + 1,
        None => 1,
    };
    history.insert(0, Visit { url: url.into(), title: title.into(), visits, last: at });
    history.truncate(5000);
}

/// Writes a file only its owner can read, whole or not at all, where the person chose.
pub fn write_private_at(path: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let mut name = path.file_name().ok_or("no name")?.to_os_string();
    name.push(format!(".{:08x}.part", rand::random::<u32>()));
    let tmp = path.with_file_name(name);
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let done = o.open(&tmp).and_then(|mut f| f.write_all(text.as_bytes()).and_then(|_| f.sync_all())).and_then(|_| std::fs::rename(&tmp, path));
    done.map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        e.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_tab_recovery_is_bounded_and_excludes_private_and_non_web_pages() {
        let mut tabs = Vec::new();
        remember_closed(&mut tabs, "https://private.example/", "Private", true);
        remember_closed(&mut tabs, "", "Blank", false);
        assert!(tabs.is_empty());
        for i in 0..105 {
            remember_closed(&mut tabs, &format!("https://example.org/{i}"), "Page", false);
        }
        assert_eq!(tabs.len(), CLOSED_TAB_LIMIT);
        assert_eq!(tabs[0].url, "https://example.org/5");
        remember_closed(&mut tabs, "file:///home/user/document", "Local", false);
        remember_closed(&mut tabs, "search://settings", "Settings", false);
        let saved = closed_for_disk(&tabs);
        assert_eq!(saved.len(), CLOSED_TAB_LIMIT - 2);
        assert_eq!(saved.last().unwrap().url, "https://example.org/104");
        let mut restored: Vec<SavedTab> = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(restored.pop().unwrap().url, "https://example.org/104");
        assert_eq!(closed_for_disk(&restored), restored);
    }

    #[test]
    fn clear_finished_preserves_unfinished_jobs_and_privacy() {
        let paused = Download { path: "paused".into(), paused: true, ..Default::default() };
        let active = Download { path: "active".into(), private: true, ..Default::default() };
        let mut rows = vec![
            Download { done: true, ..Default::default() }, paused.clone(), active.clone(),
            Download { private: true, done: true, ..Default::default() },
        ];
        clear_finished_downloads(&mut rows);
        assert_eq!(rows, vec![paused.clone(), active]);
        assert_eq!(downloads_for_disk(&rows, false), vec![paused]);
    }

    #[test]
    fn downloads_go_to_the_chosen_folder_while_it_is_there() {
        let dir = std::env::temp_dir().join(format!("anta-dl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        downloads_to(&dir.to_string_lossy());
        assert_eq!(downloads(), dir);
        std::fs::remove_dir(&dir).unwrap();
        assert_eq!(downloads(), desktop_downloads());
        downloads_to("not/a/full/path");
        assert_eq!(downloads(), desktop_downloads());
        downloads_to("");
    }

    #[test]
    fn private_downloads_are_not_persisted() {
        let normal = Download { url: "https://example.org/file".into(), path: "normal.bin".into(), ..Default::default() };
        let private = Download { url: String::new(), path: "private.bin".into(), private: true, ..Default::default() };
        let done = Download { done: true, ..normal.clone() };
        assert_eq!(downloads_for_disk(&[normal.clone(), done], true), vec![normal.clone()]);
        let saved = downloads_for_disk(&[normal.clone(), private], false);
        assert_eq!(saved, vec![normal]);
        assert!(!serde_json::to_string(&saved).unwrap().contains("private.bin"));
    }

    // search-v/store_test.v reads the same text and checks the same things.
    #[test]
    fn files_read_as_search_v_writes_them() {
        let text = r#"{"space":1,"spaces":[{"name":"Home","active":0,"tabs":[{"url":"https://a.org/","title":"A","pinned":true}]},
            {"name":"Work","active":1,"tabs":[{"url":"","title":"","pinned":false},{"url":"https://b.org/","title":"B"}]}]}"#;
        let s: Session = serde_json::from_str(text).unwrap();
        assert_eq!(s.space, 1);
        assert_eq!(s.spaces[1].tabs[1].url, "https://b.org/");
        assert!(!s.spaces[1].tabs[1].pinned);
        assert_eq!(serde_json::from_str::<Session>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
        let set: Settings = serde_json::from_str(r#"{"theme":"dark","shield_paused":["x.org"]}"#).unwrap();
        assert_eq!((set.theme.as_str(), set.engine.as_str(), set.side_width), ("dark", "google", 232));
        assert_eq!(set.shield_paused, ["x.org"]);

        let mut h = vec![];
        remember(&mut h, "https://a.org/", "A", 1);
        remember(&mut h, "https://b.org/", "B", 2);
        remember(&mut h, "https://a.org/", "A again", 3);
        remember(&mut h, "about:blank", "", 4);
        assert_eq!(h.len(), 2);
        assert_eq!((h[0].url.as_str(), h[0].visits, h[0].title.as_str()), ("https://a.org/", 2, "A again"));
    }
}

#[cfg(all(test, unix))]
mod socket_tests {
    use super::fit_socket;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_long_socket_path_becomes_a_short_one() {
        let plain = PathBuf::from("/home/someone/.local/share/antarjala/mcp.sock");
        assert_eq!(fit_socket(plain.clone(), Path::new("/home/someone")), plain);

        // The folder macOS gives the App Store build.
        let base = Path::new("/Users/someone/Library/Containers/com.abhaymenon.antarjala/Data");
        let data = base.join("Library/Application Support/antarjala");
        let mcp = fit_socket(data.join("mcp.sock"), base);
        let one = fit_socket(data.join("instance.sock"), base);
        assert!(mcp.starts_with(base) && mcp.as_os_str().len() <= 103 && one.as_os_str().len() <= 103);
        assert_ne!(mcp, one);
        assert_eq!(mcp, fit_socket(data.join("mcp.sock"), base));
    }

    #[test]
    fn a_socket_opens_where_the_usual_path_is_too_long() {
        let base = std::env::temp_dir().join(format!("anta-{}", std::process::id()));
        let deep = base.join("d".repeat(110));
        std::fs::create_dir_all(&deep).unwrap();
        assert!(std::os::unix::net::UnixListener::bind(deep.join("mcp.sock")).is_err());
        assert!(std::os::unix::net::UnixListener::bind(fit_socket(deep.join("mcp.sock"), &base)).is_ok());
        let _ = std::fs::remove_dir_all(&base);
    }
}
