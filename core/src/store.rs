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
        let dir = data.join("antarjala");
        // Before the rename the folder was "search-rs": move it once, so nothing is left behind.
        let old = data.join("search-rs");
        if !dir.exists() && old.is_dir() {
            let _ = std::fs::rename(&old, &dir);
        }
        dir
    });
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Where downloads go: the desktop's Downloads folder (XDG's, on Linux).
pub fn downloads() -> PathBuf {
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
    Settings { tiles: true, wall: "gradient".into(), wall_value: "wheat".into(), dusk: true, ..Default::default() }
}

pub fn load<T: DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(home().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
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
    /// The browser's own words: a code from lang::LANGS, "en", or empty for the desktop's.
    pub language: String,
    pub side_position: String,
    pub side_hides: bool,
    pub hide_new_tab_row: bool,
    pub wall_behind: bool,
    pub wall_strength: f32,
    pub tiles: bool,
    /// The page as a card (Search 1.0.5's default) or reaching the window's edges.
    pub page_card: bool,
    /// The tab in front fills as you scroll down its page (Search's "Show how far you've read").
    pub shows_reading: bool,
    /// Who keeps passwords: "browser" (the built-in store), "app" (a password manager's app, through
    /// its adapter) or "extension" (a password manager's extension; the browser stays out of its way).
    pub passwords: String,
    /// The app, for "app": one of vault::APPS by name, or the full path of your own adapter.
    /// Set only from Settings: it is a command the browser runs.
    pub password_app: String,
    /// For "browser": a sign-in that was sent is "save"d on its own (with Undo), or "ask"ed about first.
    pub password_saving: String,
    /// On a phone: the bar at the "bottom" of the screen, or the "top".
    pub bar: String,
    /// A phone's private tabs: "dark", always, or "own", the look of the other tabs.
    pub private_look: String,
    /// A phone's text: "phone", as the phone has it, or "large", "larger", "largest", the app's words and the pages.
    pub text_size: String,
    /// Pages in a plain font, with room between letters, words and lines: easier to read with dyslexia.
    pub easy_read: bool,
    /// Pages that keep still and play nothing by themselves, and an app that does not move: fewer distractions.
    pub calm: bool,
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
            dusk: false,
            dusk_off: vec![],
            wall: "none".into(),
            wall_value: String::new(),
            sleep_minutes: 30,
            glass: true,
            glass_clear: 0.5,
            keywords: vec![],
            peek: true,
            translate_to: String::new(),
            language: String::new(),
            side_position: "left".into(),
            side_hides: false,
            hide_new_tab_row: false,
            wall_behind: false,
            wall_strength: 1.0,
            tiles: false,
            page_card: true,
            shows_reading: true,
            passwords: "browser".into(),
            password_app: "rbw".into(),
            password_saving: "save".into(),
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

/// Persist regular downloads only, including when saving while a private download runs.
pub fn downloads_for_disk(downloads: &[Download]) -> Vec<Download> {
    downloads.iter().filter(|d| !d.private).cloned().collect()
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

/// Where each Chrome-family browser keeps its bookmarks, on this OS.
fn chrome_places() -> Vec<(&'static str, PathBuf)> {
    let home = user_home();
    if cfg!(target_os = "macos") {
        let s = home.join("Library/Application Support");
        vec![
            ("Chrome", s.join("Google/Chrome/Default/Bookmarks")),
            ("Arc", s.join("Arc/User Data/Default/Bookmarks")),
            ("Brave", s.join("BraveSoftware/Brave-Browser/Default/Bookmarks")),
            ("Edge", s.join("Microsoft Edge/Default/Bookmarks")),
            ("Chromium", s.join("Chromium/Default/Bookmarks")),
            ("Vivaldi", s.join("Vivaldi/Default/Bookmarks")),
        ]
    } else if cfg!(windows) {
        let l = std::env::var("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|_| home.join("AppData/Local"));
        vec![
            ("Chrome", l.join("Google/Chrome/User Data/Default/Bookmarks")),
            ("Brave", l.join("BraveSoftware/Brave-Browser/User Data/Default/Bookmarks")),
            ("Edge", l.join("Microsoft/Edge/User Data/Default/Bookmarks")),
            ("Chromium", l.join("Chromium/User Data/Default/Bookmarks")),
            ("Vivaldi", l.join("Vivaldi/User Data/Default/Bookmarks")),
        ]
    } else {
        let c = home.join(".config");
        vec![
            ("Chrome", c.join("google-chrome/Default/Bookmarks")),
            ("Chromium", c.join("chromium/Default/Bookmarks")),
            ("Brave", c.join("BraveSoftware/Brave-Browser/Default/Bookmarks")),
            ("Edge", c.join("microsoft-edge/Default/Bookmarks")),
            ("Vivaldi", c.join("vivaldi/Default/Bookmarks")),
        ]
    }
}

/// Chrome-family bookmarks on this machine, by browser.
pub fn chrome_bookmarks() -> Vec<(String, Vec<Bookmark>)> {
    let mut found = vec![];
    for (name, path) in chrome_places() {
        let Ok(bytes) = std::fs::read(path) else { continue };
        let Ok(json) = serde_json::from_slice::<serde_json::Value>(&bytes) else { continue };
        let mut marks = vec![];
        if let Some(roots) = json.get("roots").and_then(|r| r.as_object()) {
            for root in roots.values() {
                walk(root, "", &mut marks);
            }
        }
        found.push((name.to_string(), marks));
    }
    found
}

fn walk(node: &serde_json::Value, folder: &str, out: &mut Vec<Bookmark>) {
    let name = node.get("name").and_then(|n| n.as_str()).unwrap_or("");
    match node.get("type").and_then(|t| t.as_str()) {
        Some("url") => out.push(Bookmark {
            url: node.get("url").and_then(|u| u.as_str()).unwrap_or("").into(),
            title: name.into(),
            folder: folder.into(),
        }),
        _ => {
            let inner = if folder.is_empty() { name.to_string() } else { format!("{folder}/{name}") };
            for child in node.get("children").and_then(|c| c.as_array()).into_iter().flatten() {
                walk(child, &inner, out);
            }
        }
    }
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
    fn private_downloads_are_not_persisted() {
        let normal = Download { url: "https://example.org/file".into(), path: "normal.bin".into(), ..Default::default() };
        let private = Download { url: String::new(), path: "private.bin".into(), private: true, ..Default::default() };
        let saved = downloads_for_disk(&[normal.clone(), private]);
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

        let chrome: serde_json::Value = serde_json::from_str(
            r#"{"roots":{"bookmark_bar":{"name":"Bar","type":"folder","children":[
            {"name":"Rust","type":"url","url":"https://rust-lang.org/"},
            {"name":"Docs","type":"folder","children":[{"name":"V","type":"url","url":"https://vlang.io/"}]}]}}}"#,
        )
        .unwrap();
        let mut out = vec![];
        walk(&chrome["roots"]["bookmark_bar"], "", &mut out);
        assert_eq!(out.len(), 2);
        assert_eq!((out[1].title.as_str(), out[1].folder.as_str()), ("V", "Bar/Docs"));
    }
}
