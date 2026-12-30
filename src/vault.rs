// Passwords on Desktop:
// - Keeper::Browser ("browser"): built-in encrypted self-vault (`vault.enc`, Argon2id + AES-256-CBC + HMAC-SHA256)
//   via `antarjala_core::vault`. Uses a device key wrapped in the OS keyring when no separate master password is set,
//   and transparently migrates any legacy `passwords.json` entries on first open.
// - Keeper::Bitwarden ("bitwarden"): direct zero-plugin Bitwarden / Vaultwarden client via `antarjala_core::bitwarden`.
// - Keeper::App ("app"): external password manager adapter script (`rbw`, `pass`, or custom path).
// - Keeper::Extension ("extension"): browser stays out of the way for a WebExtension password manager.

use crate::address;
use crate::browser::{Act, Browser};
use crate::lang::{fill, tr};
use crate::store;
use antarjala_core::{bitwarden, crypto, passkey, vault as core_vault};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Account {
    pub host: String,
    pub user: String,
}

const KEYRING_SERVICE: &str = antarjala_core::brand::PASSWORDS;
/// What KeePassXC knows this browser by.
#[cfg(target_os = "linux")]
const KEEPASSXC_USER: &str = "__keepassxc__";
const DEVICE_KEY_USER: &str = "__antarjala_vault_device_key__";

fn entry(host: &str, user: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, &format!("{user}@{host}")).ok()
}

/// The built-in vault's key, from the system's keyring. A new one is made only where the keyring says
/// there is none: one that is locked, or refuses, may still hold the key every saved password needs.
fn load_or_create_device_key() -> Option<Vec<u8>> {
    // The unit tests draw Settings, and mustn't reach the keyring of whoever runs them.
    if cfg!(test) {
        return Some(vec![7; 64]);
    }
    let e = keyring::Entry::new(KEYRING_SERVICE, DEVICE_KEY_USER).ok()?;
    device_key(e.get_password(), |b64| e.set_password(b64).is_ok())
}

fn device_key(kept: keyring::Result<String>, save: impl FnOnce(&str) -> bool) -> Option<Vec<u8>> {
    match kept {
        Ok(b64) => B64.decode(b64.trim()).ok().filter(|k| k.len() == 64),
        Err(keyring::Error::NoEntry) => {
            let key = crypto::random_sym_key();
            // A key that wasn't kept would lose what is saved with it.
            save(&B64.encode(&*key)).then(|| key.to_vec())
        }
        Err(_) => None,
    }
}

/// Ensures the built-in self-vault is unlocked when no separate master password is set,
/// and migrates any legacy `passwords.json` keyring entries into `vault.enc` once.
/// It may wait for the keyring, and for whoever it asks: not for drawing, which has `open_now`.
pub fn ensure_self_vault_open() -> bool {
    if core_vault::is_unlocked() {
        return true;
    }
    // One at a time: two that find no key would each make one.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    if core_vault::is_unlocked() {
        return true;
    }
    if core_vault::has_master() {
        return false;
    }
    let Some(dk) = load_or_create_device_key() else {
        return false;
    };
    if core_vault::unlock_device_key(&dk).is_err() {
        return false;
    }
    // One-time import of legacy `passwords.json` items if present.
    let legacy: Vec<Account> = store::load("passwords.json");
    if !legacy.is_empty() && core_vault::count() == 0 {
        for acc in legacy {
            if let Some(pass) = entry(&acc.host, &acc.user).and_then(|e| e.get_password().ok()) {
                let _ = core_vault::save_entry(core_vault::VaultEntry {
                    name: acc.host.clone(),
                    uris: vec![core_vault::VaultUri { uri: format!("https://{}", acc.host), match_mode: 0 }],
                    user: acc.user,
                    pass,
                    ..Default::default()
                });
            }
        }
    }
    true
}

/// How the last asking of the keyring for the built-in vault's key went.
static ASKED: AtomicU8 = AtomicU8::new(NOT_ASKED);
const NOT_ASKED: u8 = 0;
const ASKING: u8 = 1;
const REFUSED: u8 = 2;

/// Whether the built-in vault is open, without waiting. If it can be opened with the keyring's key, that is
/// asked for away from the window, once: `then` runs with the answer, and a refusal stands until `ask_again`.
pub fn open_now(cx: &mut Context<Browser>, then: impl FnOnce(&mut Browser, &mut Context<Browser>) + 'static) -> bool {
    if cfg!(test) {
        return ensure_self_vault_open();
    }
    if core_vault::is_unlocked() {
        ASKED.store(NOT_ASKED, SeqCst);
        return true;
    }
    if !core_vault::has_master() && ASKED.compare_exchange(NOT_ASKED, ASKING, SeqCst, SeqCst).is_ok() {
        let task = cx.background_executor().spawn(async { ensure_self_vault_open() });
        cx.spawn(async move |this, cx| {
            let open = task.await;
            ASKED.store(if open { NOT_ASKED } else { REFUSED }, SeqCst);
            let _ = this.update(cx, |b, cx| {
                then(b, cx);
                cx.notify();
            });
        })
        .detach();
    }
    false
}

/// Whether the keyring is being asked right now.
pub fn asking() -> bool {
    ASKED.load(SeqCst) == ASKING
}

pub fn refused() -> bool {
    ASKED.load(SeqCst) == REFUSED && !core_vault::has_master()
}

pub fn ask_again(cx: &mut Context<Browser>) {
    let _ = ASKED.compare_exchange(REFUSED, NOT_ASKED, SeqCst, SeqCst);
    cx.notify();
}

pub fn accounts() -> Vec<Account> {
    if ensure_self_vault_open() {
        if let Ok(list) = core_vault::search("") {
            return list.into_iter().map(|i| Account { host: i.host, user: i.user }).collect();
        }
    }
    store::load("passwords.json")
}

pub fn keep(host: &str, user: &str, pass: &str) -> bool {
    // Keep OS keyring entry synchronized for backward compatibility with legacy tools/tests.
    let keyring_ok = entry(host, user).map_or(false, |e| e.set_password(pass).is_ok());
    let mut vault_ok = false;
    if ensure_self_vault_open() {
        vault_ok = core_vault::save_entry(core_vault::VaultEntry {
            name: host.trim_start_matches("www.").to_string(),
            uris: vec![core_vault::VaultUri { uri: format!("https://{host}/"), match_mode: 0 }],
            user: user.into(),
            pass: pass.into(),
            ..Default::default()
        })
        .is_ok();
    }
    if keyring_ok || vault_ok {
        let mut list: Vec<Account> = store::load("passwords.json");
        if !list.iter().any(|a| a.host == host && a.user == user) {
            list.push(Account { host: host.into(), user: user.into() });
            store::save("passwords.json", &list);
        }
    }
    keyring_ok || vault_ok
}

pub fn lookup(host: &str, user: &str) -> Option<String> {
    if ensure_self_vault_open() {
        if let Ok(items) = core_vault::list_for_url(&format!("https://{host}/"), false) {
            if let Some(hit) = items.into_iter().find(|i| i.user == user && i.on.is_empty()) {
                if let Ok(sec) = core_vault::get_secret(&hit.id, None, false) {
                    return Some(sec.pass.to_string());
                }
            }
        }
    }
    entry(host, user)?.get_password().ok()
}

pub fn forget(host: &str, user: &str) {
    if ensure_self_vault_open() {
        if let Ok(items) = core_vault::list_for_url(&format!("https://{host}/"), false) {
            for hit in items.into_iter().filter(|i| i.user == user && i.on.is_empty()) {
                let _ = core_vault::delete_entry(&hit.id);
            }
        }
    }
    if let Some(e) = entry(host, user) {
        let _ = e.delete_credential();
    }
    let mut list: Vec<Account> = store::load("passwords.json");
    list.retain(|a| !(a.host == host && a.user == user));
    store::save("passwords.json", &list);
}

// ---- who keeps them ----

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Keeper {
    /// The browser's own encrypted self-vault (`vault.enc`).
    Browser,
    /// Direct native Bitwarden / Vaultwarden integration (zero plugins, zero external CLI).
    Bitwarden,
    /// A password manager's app, through its adapter (SPEC.md, "Password managers").
    App,
    /// A password manager's extension: the browser offers nothing and fills nothing itself.
    Extension,
}

pub fn keeper(s: &store::Settings) -> Keeper {
    match s.passwords.as_str() {
        "bitwarden" => Keeper::Bitwarden,
        "app" => Keeper::App,
        "extension" => Keeper::Extension,
        _ => Keeper::Browser,
    }
}

/// The password apps the browser knows: name, what Settings calls it, its adapter. KeePassXC's is in the core
/// (`keepassxc.rs`). 1Password's waits in shared/keepers until it has been run against the real program.
pub const APPS: &[(&str, &str, &str)] = &[
    #[cfg(target_os = "linux")]
    ("keepassxc", "KeePassXC", ""),
    ("rbw", "Bitwarden (rbw)", include_str!("../shared/keepers/rbw.sh")),
    ("pass", "pass", include_str!("../shared/keepers/pass.sh")),
];

/// One manager is in use; two more are looked in only when their row in the list is chosen: the second (setting
/// `password_second`), and always the browser's own vault. (`passwords`, `password_app`) of the one meant by "", "second" or "own".
fn meant(b: &Browser, by: &str) -> Option<(String, String)> {
    let used = b.vault_used.clone().unwrap_or((b.settings.passwords.clone(), b.settings.password_app.clone()));
    let second = b.settings.password_second.clone();
    match by {
        "second" if second == "bitwarden" => Some((second, used.1)),
        "second" if APPS.iter().any(|a| a.0 == second) => Some(("app".into(), second)),
        "second" => None,
        "own" => Some(("browser".into(), used.1)),
        _ => Some(used),
    }
}

/// Does something as if that manager were the one in use.
pub fn as_keeper<R>(b: &mut Browser, by: &str, f: impl FnOnce(&mut Browser) -> R) -> R {
    let by = if matches!(by, "second" | "own") { by } else { "" };
    let was = (b.vault_by.clone(), b.vault_used.clone(), b.settings.passwords.clone(), b.settings.password_app.clone());
    if let Some(to) = meant(b, by) {
        if b.vault_used.is_none() {
            b.vault_used = Some((was.2.clone(), was.3.clone()));
        }
        (b.settings.passwords, b.settings.password_app) = to.clone();
        b.vault_by = by.into();
        let r = f(b);
        // Unless it was changed meanwhile, by the person.
        if (&b.settings.passwords, &b.settings.password_app) == (&to.0, &to.1) {
            (b.settings.passwords, b.settings.password_app) = (was.2, was.3);
        }
        (b.vault_by, b.vault_used) = (was.0, was.1);
        return r;
    }
    f(b)
}

/// Bitwarden is the manager in use, or the second.
pub fn uses_bitwarden(s: &store::Settings) -> bool {
    keeper(s) == Keeper::Bitwarden || s.password_second == "bitwarden" && keeper(s) != Keeper::Extension
}

/// The others to look in from this list: which, and its name ("" for the browser's own).
fn others(b: &Browser) -> Vec<serde_json::Value> {
    let Some(used) = meant(b, "").filter(|u| u.0 != "extension") else { return vec![] };
    let same = |a: &(String, String), c: &(String, String)| a.0 == c.0 && (a.0 != "app" || a.1 == c.1);
    let mut out: Vec<(&str, (String, String))> = vec![("", used.clone())];
    for by in ["second", "own"] {
        if let Some(m) = meant(b, by).filter(|m| !same(m, &used)) {
            out.push((by, m));
        }
    }
    out.into_iter().filter(|(by, _)| *by != b.vault_by).map(|(by, m)| serde_json::json!({ "by": by, "name": said(&m.0, &m.1) })).collect()
}

fn said(passwords: &str, app: &str) -> String {
    match passwords {
        "bitwarden" => "Bitwarden".into(),
        "app" => app_said(app),
        _ => String::new(),
    }
}

pub fn app_name(s: &store::Settings) -> String {
    app_said(&s.password_app)
}

fn app_said(app: &str) -> String {
    APPS.iter()
        .find(|a| a.0 == app)
        .map(|a| a.1.to_string())
        .unwrap_or_else(|| {
            std::path::Path::new(app)
                .file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or("your password manager".into())
        })
}

/// One sign-in as an app lists it: never its password.
#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub user: Option<String>,
    pub uris: Vec<String>,
    /// The address it is saved for, where that is another of the site's than the page's own.
    #[serde(skip)]
    pub on: String,
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    Locked,
    Missing,
    Broken(String),
}

fn adapter(s: &store::Settings) -> Option<std::path::PathBuf> {
    if let Some((name, _, src)) = APPS.iter().find(|a| a.0 == s.password_app) {
        if src.is_empty() {
            return None;
        }
        let p = store::home().join("keepers").join(format!("{name}.sh"));
        if std::fs::read_to_string(&p).ok().as_deref() != Some(*src) {
            std::fs::create_dir_all(p.parent()?).ok()?;
            std::fs::write(&p, src).ok()?;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).ok()?;
        }
        return Some(p);
    }
    let own = std::path::PathBuf::from(&s.password_app);
    own.is_absolute().then_some(own)
}

pub fn run(cmd: &std::path::Path, args: &[&str], input: Option<&str>, wait: std::time::Duration) -> Result<String, Fail> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    let mut child = Command::new(cmd)
        .args(args)
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { Fail::Missing } else { Fail::Broken(e.to_string()) })?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(format!("{text}\n").as_bytes());
    }
    let mut out = child.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = out.read_to_string(&mut s);
        s
    });
    let end = std::time::Instant::now() + wait;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if std::time::Instant::now() < end => std::thread::sleep(std::time::Duration::from_millis(15)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Fail::Broken("it took too long to answer".into()));
            }
        }
    };
    let out = reader.join().unwrap_or_default();
    match status.code() {
        Some(0) => Ok(out),
        Some(3) => Err(Fail::Locked),
        Some(4) => Err(Fail::Missing),
        _ => {
            let mut err = String::new();
            let _ = child.stderr.take().map(|mut e| e.read_to_string(&mut err));
            Err(Fail::Broken(err.lines().last().unwrap_or("it failed").trim().to_string()))
        }
    }
}

/// Asks the app: KeePassXC over its socket, any other through its adapter.
fn ask_app(app: &str, cmd: Option<std::path::PathBuf>, args: &[&str], input: Option<&str>, wait: u64) -> Result<String, Fail> {
    #[cfg(target_os = "linux")]
    if app == "keepassxc" {
        use antarjala_core::keepassxc;
        let place = || keyring::Entry::new(KEYRING_SERVICE, KEEPASSXC_USER).ok();
        let kept = place().and_then(|e| e.get_password().ok()).map(crypto::Secret::new);
        let r = keepassxc::run(args, input.unwrap_or(""), kept.as_ref().map_or("", |k| k)).map_err(|f| match f {
            keepassxc::Fail::Locked => Fail::Locked,
            keepassxc::Fail::Missing => Fail::Missing,
            keepassxc::Fail::Broken(why) => Fail::Broken(why),
        })?;
        if args == ["connect"] {
            return match place().map(|e| e.set_password(&r)) {
                Some(Ok(())) => Ok(String::new()),
                _ => Err(Fail::Broken(tr("The keyring didn't take it").to_string())),
            };
        }
        return Ok(r);
    }
    let _ = app;
    run(&cmd.ok_or(Fail::Missing)?, args, input, std::time::Duration::from_secs(wait))
}

/// Settings › Passwords › KeePassXC, Connect: it asks there for a name for this browser, once.
pub fn connect(b: &mut Browser, cx: &mut Context<Browser>) {
    let name = app_name(&b.settings);
    b.note(&fill("Waiting for {name}. Accept this browser there", &[("name", &name)]), cx);
    app_do(b, vec!["connect".into()], None, 300, cx, move |b, r, cx| match r {
        Ok(_) => b.note(&fill("{name} is connected and unlocked", &[("name", &name)]), cx),
        Err(f) => say_fail(b, f, cx),
    });
}

/// The same site, as the core has it: a sign-in of `example.com` is one of `login.example.com` too.
pub fn same_site(host: &str, uri: &str) -> bool {
    let page_url = format!("https://{host}/");
    crypto::same_site(&page_url, uri, 0, false)
}

// ---- direct Bitwarden / Vaultwarden async actions ----

/// Forgets a sign-in half done.
pub fn bw_reset(b: &mut Browser) {
    b.bw_two_factor.clear();
    b.bw_held.clear();
    b.bw_say.clear();
}

/// Settings › Passwords › Bitwarden, Sign in or Unlock: with what its boxes say, emptied as they are read.
pub fn bw_submit(b: &mut Browser, w: &mut Window, cx: &mut Context<Browser>) {
    if b.bw_busy {
        return;
    }
    let read = |b: &Browser, key: &str, cx: &Context<Browser>| b.settings_inputs.iter().find(|(k, _)| k == key).map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
    let (typed, code) = (read(b, "bw_password", cx), read(b, "bw_2fa", cx).trim().to_string());
    b.sync_input("bw_password", "", w, cx);
    b.sync_input("bw_2fa", "", w, cx);
    if bitwarden::status().connected {
        b.bw_say = tr("Checking…").to_string();
        b.bw_busy = true;
        cx.notify();
        return bw_unlock(b, typed, cx);
    }
    let two_factor = if b.bw_two_factor.is_empty() {
        b.bw_held = typed;
        None
    } else if code.is_empty() {
        return;
    } else {
        // An authenticator app's code if the server takes one, else its first way.
        let way = b.bw_two_factor.iter().find(|p| p.id == 0).or(b.bw_two_factor.first()).map_or(0, |p| p.id);
        Some((way, code))
    };
    b.bw_say = tr("Signing in…").to_string();
    b.bw_busy = true;
    cx.notify();
    let s = &b.settings;
    bw_sign_in(s.bitwarden_server.clone(), s.bitwarden_email.clone(), b.bw_held.clone(), two_factor, s.bitwarden_ca_pem.clone(), cx);
}

fn bw_sign_in(server: String, email: String, password: String, two_factor: Option<(u8, String)>, ca_pem: String, cx: &mut Context<Browser>) {
    let task = cx.background_executor().spawn(async move {
        let tf_ref = two_factor.as_ref().map(|(p, t)| (*p, t.as_str()));
        bitwarden::login(&server, &email, &password, tf_ref, &ca_pem)
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| {
            b.bw_busy = false;
            match r {
                Ok(bitwarden::LoginOutcome::Ok { count }) => {
                    bw_reset(b);
                    b.settings.bitwarden_server = bitwarden::status().server;
                    b.settings.bitwarden_email = bitwarden::status().email;
                    if keeps_key(&b.settings) {
                        passkey_keep_key(b);
                    }
                    b.save_soon(cx);
                    b.note(&fill("Signed in to Bitwarden ({n} logins)", &[("n", &count.to_string())]), cx);
                }
                Ok(bitwarden::LoginOutcome::TwoFactorRequired { providers }) => {
                    b.bw_two_factor = providers;
                    b.bw_say = tr("Enter your two-factor code to finish signing in").to_string();
                }
                Err(e) => {
                    bw_reset(b);
                    b.bw_say = format!("Bitwarden: {e}");
                }
            }
            cx.notify();
        });
    })
    .detach();
}

fn bw_unlock(_b: &mut Browser, password: String, cx: &mut Context<Browser>) {
    let task = cx.background_executor().spawn(async move { bitwarden::unlock_cached(&password) });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| {
            b.bw_busy = false;
            match r {
                Ok(count) => {
                    b.bw_say.clear();
                    if keeps_key(&b.settings) {
                        passkey_keep_key(b);
                    }
                    b.note(&fill("Unlocked Bitwarden ({n} logins)", &[("n", &count.to_string())]), cx);
                }
                Err(e) => b.bw_say = format!("Bitwarden: {e}"),
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn bw_sync(_b: &mut Browser, cx: &mut Context<Browser>) {
    let task = cx.background_executor().spawn(async move { bitwarden::sync() });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| match r {
            Ok(count) => {
                b.note(&fill("Synced {n} logins from Bitwarden", &[("n", &count.to_string())]), cx);
                cx.notify();
            }
            Err(e) => {
                b.note(&format!("Bitwarden: {e}"), cx);
                cx.notify();
            }
        });
    })
    .detach();
}

pub fn bw_logout(b: &mut Browser, cx: &mut Context<Browser>) {
    bitwarden::logout();
    passkey_keep_key(b);
    bw_reset(b);
    b.note("Signed out of Bitwarden", cx);
    cx.notify();
}

pub fn self_vault_unlock(_b: &mut Browser, password: String, cx: &mut Context<Browser>) {
    let task = cx.background_executor().spawn(async move { core_vault::unlock_master(&password) });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| match r {
            Ok(()) => {
                if b.settings.vault_stay_open {
                    keep_device_key();
                }
                b.note("Vault unlocked", cx);
                cx.notify();
            }
            Err(e) => {
                b.note(&e, cx);
                cx.notify();
            }
        });
    })
    .detach();
}

pub fn self_vault_set_master(_b: &mut Browser, current: Option<String>, next: String, cx: &mut Context<Browser>) {
    let task = cx.background_executor().spawn(async move {
        core_vault::set_master_password(current.as_deref(), &next, |key| {
            keyring::Entry::new(KEYRING_SERVICE, DEVICE_KEY_USER).is_ok_and(|e| e.set_password(&B64.encode(key)).is_ok())
        })
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| match r {
            Ok(()) => {
                b.note("Master password updated", cx);
                cx.notify();
            }
            Err(e) => {
                b.note(&e, cx);
                cx.notify();
            }
        });
    })
    .detach();
}

pub fn lock_all(b: &mut Browser, cx: &mut Context<Browser>) {
    core_vault::lock();
    bitwarden::lock();
    b.vault_reveal.clear();
    b.vault_hibp_results.clear();
    b.vault_hibp_checked = false;
    b.vault_hibp_error.clear();
    b.note("Vault locked", cx);
    cx.notify();
}

// ---- external adapter helpers ----

fn app_list(
    b: &mut Browser,
    url: &str,
    cx: &mut Context<Browser>,
    then: impl FnOnce(&mut Browser, Result<Vec<Item>, Fail>, &mut Context<Browser>) + 'static,
) {
    let (app, cmd, by) = (b.settings.password_app.clone(), adapter(&b.settings), b.vault_by.clone());
    let (url, host) = (url.to_string(), address::host(url));
    let task = cx.background_executor().spawn(async move {
        let out = ask_app(&app, cmd, &["list", &url], None, 20)?;
        let all: Vec<Item> = serde_json::from_str(&out).map_err(|e| Fail::Broken(format!("its list didn't read: {e}")))?;
        let page = format!("https://{host}/");
        let mut fits: Vec<Item> = all.into_iter().filter(|i| i.uris.iter().any(|u| same_site(&host, u))).collect();
        for i in &mut fits {
            let on: Vec<String> = i.uris.iter().filter(|u| same_site(&host, u)).map(|u| crypto::other_host(&page, u)).collect();
            i.on = if on.iter().any(String::is_empty) { String::new() } else { on[0].clone() };
        }
        fits.sort_by_key(|i| !i.on.is_empty());
        Ok(fits)
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| as_keeper(b, &by, |b| then(b, r, cx)));
    })
    .detach();
}

fn app_do(
    b: &mut Browser,
    args: Vec<String>,
    input: Option<String>,
    wait: u64,
    cx: &mut Context<Browser>,
    then: impl FnOnce(&mut Browser, Result<String, Fail>, &mut Context<Browser>) + 'static,
) {
    let (app, cmd, by) = (b.settings.password_app.clone(), adapter(&b.settings), b.vault_by.clone());
    let task = cx.background_executor().spawn(async move {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        ask_app(&app, cmd, &a, input.as_deref(), wait)
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| as_keeper(b, &by, |b| then(b, r, cx)));
    })
    .detach();
}

pub fn check(b: &mut Browser, cx: &mut Context<Browser>) {
    let name = app_name(&b.settings);
    app_do(b, vec!["list".into(), "https://example.com/".into()], None, 20, cx, move |b, r, cx| match r {
        Ok(_) => b.note(&fill("{name} is connected and unlocked", &[("name", &name)]), cx),
        Err(Fail::Locked) => {
            let by = b.vault_by.clone();
            let unlock: Act = Rc::new(move |b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                as_keeper(b, &by, |b| {
                    app_do(b, vec!["unlock".into()], None, 300, cx, |b, r, cx| match r {
                        Ok(_) => check(b, cx),
                        Err(f) => say_fail(b, f, cx),
                    })
                })
            });
            b.offer(&fill("{name} is connected but locked", &[("name", &name)]), Some(("Unlock", unlock)), cx);
        }
        Err(f) => say_fail(b, f, cx),
    });
}

fn say_fail(b: &mut Browser, f: Fail, cx: &mut Context<Browser>) {
    let name = app_name(&b.settings);
    match f {
        Fail::Locked => b.note(&fill("{name} is locked", &[("name", &name)]), cx),
        Fail::Missing => b.note(&fill("{name} isn't set up on this computer (Settings › Passwords)", &[("name", &name)]), cx),
        Fail::Broken(why) => b.note(&format!("{name}: {why}"), cx),
    }
}

/// One row of the list under a sign-in field: who, which login, and the address it is saved for if not this one.
#[derive(serde::Serialize)]
struct Shown {
    user: String,
    id: String,
    host: String,
}

impl From<core_vault::VaultSummary> for Shown {
    fn from(i: core_vault::VaultSummary) -> Self {
        Shown { user: i.user, id: i.id, host: i.on }
    }
}

/// The login a row stands for; by its name where the row said no more.
fn picked(items: Vec<core_vault::VaultSummary>, id: &str, user: &str, totp: bool) -> Option<core_vault::VaultSummary> {
    items.into_iter().find(|i| if id.is_empty() { (!totp || i.has_totp) && (i.user == user || totp && user.is_empty()) } else { i.id == id })
}

fn show_accounts(b: &Browser, id: u64, url: &str, users: &[Shown], locked: Option<&str>, mode: &str, prefer: &str) {
    let js = format!(
        "window.__searchAccounts && window.__searchAccounts({}, {}, {}, {}, {}, {}, {}, {}, {})",
        serde_json::to_string(users).unwrap(),
        serde_json::to_string(&locked).unwrap(),
        serde_json::to_string(mode).unwrap(),
        serde_json::to_string(prefer).unwrap(),
        antarjala_core::lang::menu_words(),
        mode == "pass" && b.vault_by.is_empty() && b.passkey_waits.get(&id).is_some_and(|w| on_page(b, id, &w.1) && passkey::listed(&w.1, &w.2)),
        serde_json::to_string(&b.vault_by).unwrap(),
        serde_json::to_string(&if b.vault_by.is_empty() { String::new() } else { said(&b.settings.passwords, &b.settings.password_app) }).unwrap(),
        serde_json::to_string(&others(b)).unwrap(),
    );
    forms_js(b, id, &address::only_at(url, &js));
}

pub fn forms_js(b: &Browser, id: u64, js: &str) {
    if crate::native::NATIVE_FORMS {
        crate::native::run_in_forms(b, id, js);
    } else {
        crate::web::run_js(b, id, js);
    }
}

fn type_in(b: &mut Browser, id: u64, url: &str, user: &str, pass: &str) {
    lent(b, id, pass);
    let js = format!("window.__searchFill && window.__searchFill({}, {})", serde_json::to_string(user).unwrap(), serde_json::to_string(pass).unwrap());
    forms_js(b, id, &address::only_at(url, &js));
}

fn type_totp(b: &Browser, id: u64, url: &str, code: &str) {
    let js = format!("window.__searchFillTotp && window.__searchFillTotp({})", serde_json::to_string(code).unwrap());
    forms_js(b, id, &address::only_at(url, &js));
}

pub struct VirtualTypeSession {
    pub serial: u64,
    pub tab: u64,
    pub origin: String,
    pub token: String,
    pub ready: bool,
    pub clear_clipboard: bool,
    pub chars: Vec<char>,
    pub index: usize,
}

impl Drop for VirtualTypeSession {
    fn drop(&mut self) {
        for c in &mut self.chars {
            unsafe { std::ptr::write_volatile(c, '\0') };
        }
        self.chars.clear();
        for b in unsafe { self.token.as_bytes_mut() } {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
    }
}

fn next_vtype_serial() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    SEQ.fetch_add(1, Ordering::Relaxed)
}

fn vtype_token() -> String {
    let key = crypto::random_sym_key();
    key.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

pub fn virtual_type_cancel(b: &mut Browser, notify: bool, cx: &mut Context<Browser>) {
    let had = b.vtype.take().is_some();
    b.web.vtyping.set(false);
    if notify && had {
        b.note("Virtual typing cancelled", cx);
        cx.notify();
    }
}

pub fn virtual_type_start(
    b: &mut Browser,
    id: u64,
    url: &str,
    mut secret: String,
    user: &str,
    mode: &str,
    clear_clipboard: bool,
    cx: &mut Context<Browser>,
) {
    if mode == "pass" {
        lent(b, id, &secret);
    }
    let wipe = |s: &mut String| {
        for byte in unsafe { s.as_bytes_mut() } {
            unsafe { std::ptr::write_volatile(byte, 0) };
        }
        s.clear();
    };
    if b.tab(id).is_some_and(|t| t.agent_owned) {
        wipe(&mut secret);
        b.note("Virtual typing is disabled on agent-controlled tabs", cx);
        return;
    }
    if !crypto::virtual_type_url_allowed(url, b.settings.vault_require_https) {
        wipe(&mut secret);
        b.note("Virtual typing is blocked on insecure http pages", cx);
        return;
    }
    let chars = crypto::sanitize_virtual_type_input(&secret);
    wipe(&mut secret);
    if chars.is_empty() {
        if mode == "clipboard" {
            b.note("Clipboard is empty", cx);
        }
        return;
    }
    // Any page may be typed into that got past the check above: a passkey's own rule would refuse all of plain http.
    let origin = address::place(url).unwrap_or_default();
    if origin.is_empty() {
        return;
    }
    virtual_type_cancel(b, false, cx);
    let serial = next_vtype_serial();
    let token = vtype_token();
    b.vtype = Some(VirtualTypeSession {
        serial,
        tab: id,
        origin,
        token: token.clone(),
        ready: false,
        clear_clipboard,
        chars,
        index: 0,
    });
    b.web.vtyping.set(true);

    if keeper(&b.settings) != Keeper::Extension {
        let js = format!(
            "window.__searchPrepareVType && window.__searchPrepareVType({}, {}, {})",
            serde_json::to_string(&token).unwrap(),
            serde_json::to_string(user).unwrap(),
            serde_json::to_string(mode).unwrap(),
        );
        forms_js(b, id, &address::only_at(url, &js));
    } else {
        // Extension mode has no forms.js: perform a read-only activeElement check only (secret never touches JS).
        let link = b.link.clone();
        let check_js = "(function(){var el=document.activeElement;while(el&&el.shadowRoot&&el.shadowRoot.activeElement){el=el.shadowRoot.activeElement;}if(!el)return '0';if(el.tagName==='IFRAME'||el.isContentEditable||el.tagName==='TEXTAREA')return '1';if(el.tagName==='INPUT'&&!el.disabled&&!el.readOnly)return '1';return '0';})()";
        crate::web::eval_json(b, id, check_js, cx, move |res| {
            let ok = res.map(|s| s == "1").unwrap_or(false);
            link.send(move |b, _, cx| {
                if !b.vtype.as_ref().is_some_and(|v| v.serial == serial && v.token == token) {
                    return;
                }
                if !ok {
                    virtual_type_cancel(b, false, cx);
                    b.note("Click a password or text field first", cx);
                    return;
                }
                vtype_begin_ticking(b, serial, id, cx);
            });
        });
    }

    // Auto-cancel & wipe if the page never confirms focus within 3 seconds.
    b.link.later(std::time::Duration::from_secs(3), move |b, _, cx| {
        if b.vtype.as_ref().is_some_and(|v| v.serial == serial && !v.ready) {
            virtual_type_cancel(b, false, cx);
            b.note("Click a password or text field first", cx);
        }
    });
}

fn vtype_begin_ticking(b: &mut Browser, serial: u64, id: u64, cx: &mut Context<Browser>) {
    if let Some(v) = b.vtype.as_mut() {
        if v.serial != serial {
            return;
        }
        v.ready = true;
    } else {
        return;
    }
    crate::native::focus_page(b, id);
    b.note("Typing securely…", cx);
    b.link.later(std::time::Duration::from_millis(20), move |b, w, cx| vtype_step(b, serial, w, cx));
}

fn vtype_step(b: &mut Browser, serial: u64, window: &mut Window, cx: &mut Context<Browser>) {
    let Some((tab, origin, ch, done_after, clear_clip)) = b.vtype.as_mut().and_then(|v| {
        if v.serial != serial {
            return None;
        }
        if v.index >= v.chars.len() {
            return None;
        }
        let ch = v.chars[v.index];
        unsafe { std::ptr::write_volatile(&mut v.chars[v.index], '\0') };
        v.index += 1;
        Some((v.tab, v.origin.clone(), ch, v.index >= v.chars.len(), v.clear_clipboard))
    }) else {
        if b.vtype.as_ref().is_some_and(|v| v.serial == serial) {
            virtual_type_cancel(b, false, cx);
        }
        return;
    };

    let tab_ok = b.tab(tab).is_some_and(|t| !t.agent_owned && address::place(&t.loaded).as_deref() == Some(origin.as_str()));
    if !window.is_window_active() || b.active() != tab || b.web.overlay.get() || !tab_ok {
        virtual_type_cancel(b, true, cx);
        return;
    }

    if !crate::native::virtual_type_char(b, tab, ch) {
        if let Some(url) = b.tab(tab).map(|t| t.url.clone()) {
            let js = format!("window.__searchVTypeChar && window.__searchVTypeChar({})", serde_json::to_string(&ch.to_string()).unwrap());
            forms_js(b, tab, &address::only_at(&url, &js));
        }
    }

    if done_after {
        b.vtype = None;
        b.web.vtyping.set(false);
        if clear_clip {
            if let Some(copied) = b.clip_pass.take() {
                if cx.read_from_clipboard().and_then(|c| c.text()).as_deref() == Some(copied.as_str()) {
                    cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                }
            }
        }
        b.note("Typed securely", cx);
        cx.notify();
        return;
    }
    b.link.later(std::time::Duration::from_millis(14), move |b, w, cx| vtype_step(b, serial, w, cx));
}

pub fn virtual_type_clipboard(b: &mut Browser, id: u64, _window: &mut Window, cx: &mut Context<Browser>) {
    let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else {
        b.note("Clipboard is empty", cx);
        return;
    };
    if text.is_empty() {
        b.note("Clipboard is empty", cx);
        return;
    }
    let Some(url) = b.tab(id).map(|t| t.url.clone()) else { return };
    let clear_clip = b.clip_pass.as_deref() == Some(text.as_str());
    virtual_type_start(b, id, &url, text, "", "clipboard", clear_clip, cx);
}

/// Inline password-field keyboard icon handler:
/// prefers non-empty clipboard; if empty, types this address's sole/preferred saved login directly from memory.
/// One saved for another address of the site is shown in the list first, never typed unseen.
pub fn virtual_type_icon(b: &mut Browser, id: u64, url: &str, _window: &mut Window, cx: &mut Context<Browser>) {
    if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
        if !crypto::sanitize_virtual_type_input(&text).is_empty() {
            let clear_clip = b.clip_pass.as_deref() == Some(text.as_str());
            virtual_type_start(b, id, url, text, "", "pass", clear_clip, cx);
            return;
        }
    }
    let host = address::host(url);
    let require_https = b.settings.vault_require_https;
    let prefer = b
        .vault_last_user
        .get(&id)
        .filter(|(h, _)| same_site(&host, &format!("https://{h}/")))
        .map(|(_, u)| u.clone())
        .unwrap_or_default();
    match keeper(&b.settings) {
        Keeper::Browser => {
            if ensure_self_vault_open() {
                if let Ok(items) = core_vault::list_for_url(url, require_https) {
                    let chosen = if items.len() == 1 && items[0].on.is_empty() {
                        items.first()
                    } else if !prefer.is_empty() {
                        items.iter().find(|i| i.user == prefer && i.on.is_empty())
                    } else {
                        None
                    };
                    if let Some(hit) = chosen {
                        if let Ok(sec) = core_vault::get_secret(&hit.id, Some(url), require_https) {
                            virtual_type_start(b, id, url, sec.pass.to_string(), &hit.user, "pass", false, cx);
                            return;
                        }
                    } else if !items.is_empty() {
                        message(b, id, r#"{"kind":"focus","mode":"pass"}"#, cx);
                        return;
                    }
                }
            }
            if !prefer.is_empty() {
                if let Some(pass) = lookup(&host, &prefer) {
                    virtual_type_start(b, id, url, pass, &prefer, "pass", false, cx);
                    return;
                }
            }
            b.note("Clipboard is empty", cx);
        }
        Keeper::Bitwarden => match bitwarden::list_for_url(url, require_https) {
            Ok(items) => {
                let chosen = if items.len() == 1 && items[0].on.is_empty() {
                    items.first()
                } else if !prefer.is_empty() {
                    items.iter().find(|i| i.user == prefer && i.on.is_empty())
                } else {
                    None
                };
                if let Some(hit) = chosen {
                    if let Ok(sec) = bitwarden::get_secret(&hit.id, Some(url), require_https) {
                        virtual_type_start(b, id, url, sec.pass.to_string(), &hit.user, "pass", false, cx);
                        return;
                    }
                } else if !items.is_empty() {
                    message(b, id, r#"{"kind":"focus","mode":"pass"}"#, cx);
                    return;
                }
                b.note("Clipboard is empty", cx);
            }
            Err(_) => message(b, id, r#"{"kind":"focus","mode":"pass"}"#, cx),
        },
        Keeper::App => {
            let items = b.vault_items.get(&id).cloned().unwrap_or_default();
            let chosen = if items.len() == 1 && items[0].on.is_empty() {
                items.first().cloned()
            } else if !prefer.is_empty() {
                items.into_iter().find(|i| i.user.as_deref().unwrap_or("") == prefer && i.on.is_empty())
            } else {
                None
            };
            if let Some(item) = chosen {
                if item.uris.iter().any(|u| same_site(&host, u)) {
                    let u = item.user.clone().unwrap_or_default();
                    let url_c = url.to_string();
                    app_do(b, vec!["get".into(), item.id], None, 20, cx, move |b, r, cx| match r {
                        Ok(pass) => {
                            if on_page(b, id, &url_c) {
                                virtual_type_start(b, id, &url_c, pass.trim_end_matches(['\n', '\r']).to_string(), &u, "pass", false, cx);
                            }
                        }
                        Err(f) => say_fail(b, f, cx),
                    });
                    return;
                }
            }
            message(b, id, r#"{"kind":"focus","mode":"pass"}"#, cx);
        }
        Keeper::Extension => b.note("Clipboard is empty", cx),
    }
}

fn type_generated(b: &Browser, id: u64, url: &str, pass: &str) {
    let js = format!("window.__searchFillGenerated && window.__searchFillGenerated({})", serde_json::to_string(pass).unwrap());
    forms_js(b, id, &address::only_at(url, &js));
}

pub fn generated_for_settings(s: &store::Settings) -> String {
    if s.gen_mode == "passphrase" {
        crypto::generate_passphrase_opts(s.gen_words as usize, &s.gen_separator, s.gen_capitalize, s.gen_include_number)
    } else {
        crypto::generate_password_opts(s.gen_length as usize, s.gen_upper, s.gen_lower, s.gen_digits, s.gen_symbols, s.gen_avoid_ambiguous)
    }
}

/// Saves a pending password captured from a login/change-password screen.
pub fn commit_pending_save(b: &mut Browser, cx: &mut Context<Browser>) {
    let Some(ps) = b.vault_save.take() else { return };
    let again = ps.clone();   // still offered if it can't be saved
    match keeper(&b.settings) {
        Keeper::Browser => {
            let ok = keep(&ps.host, &ps.user, &ps.pass);
            if !ok {
                b.vault_save = Some(again);
            }
            b.note(if ok { "Saved to your vault" } else { "The keyring didn't take it" }, cx);
        }
        Keeper::Bitwarden => {
            let entry = core_vault::VaultEntry {
                id: ps.existing_id,
                name: ps.host.trim_start_matches("www.").to_string(),
                uris: vec![core_vault::VaultUri { uri: ps.url, match_mode: 0 }],
                user: ps.user,
                pass: ps.pass,
                ..Default::default()
            };
            let task = cx.background_executor().spawn(async move {
                bitwarden::save_cipher(entry)   // the password alone: `edit_cipher` would take the empty 2FA key and notes too
            });
            cx.spawn(async move |this, cx| {
                let r = task.await;
                let _ = this.update(cx, |b, cx| match r {
                    Ok(_) => b.note(&fill("Saved to {name}", &[("name", "Bitwarden")]), cx),
                    Err(err) => {
                        b.vault_save.get_or_insert(again);
                        b.note(&format!("Bitwarden: {err}"), cx)
                    }
                });
            })
            .detach();
        }
        Keeper::App => {
            let mut args = vec!["save".to_string(), ps.url, ps.user];
            if !ps.existing_id.is_empty() {
                args.push(ps.existing_id);
            }
            let name = app_name(&b.settings);
            app_do(b, args, Some(ps.pass), 60, cx, move |b, r, cx| match r {
                Ok(_) => b.note(&fill("Saved to {name}", &[("name", &name)]), cx),
                Err(f) => {
                    b.vault_save.get_or_insert(again);
                    say_fail(b, f, cx)
                }
            });
        }
        Keeper::Extension => {}
    }
    cx.notify();
}

/// Whether the page in a tab now is one of `url`'s site: while a page is on its way the tab has its
/// address already, and still the page before.
fn on_page(b: &Browser, id: u64, url: &str) -> bool {
    b.tab(id).is_some_and(|t| address::same_place(&t.loaded, url))
}

// ---- passkeys (shared/passkeys.js asks, antarjala_core::passkey decides) ----

/// A page waiting for a passkey, and what its card says. Nothing is drawn until there is something to say.
pub struct PasskeyAsk {
    pub tab: u64,
    /// The page's number for it.
    n: u64,
    kind: String,
    /// The address the engine loaded the page from: what the passkey is for.
    url: String,
    options: serde_json::Value,
    pub text: String,
    /// The master password is wanted, in `input`.
    pub password: bool,
    pub choices: Vec<(String, String)>,
    /// What the page hears if the answer is no.
    fail: String,
    pub busy: bool,
    pub say: String,
    pub input: Entity<gpui_kit::component::input::InputState>,
    _enter: Subscription,
    stamp: u64,
}

const PASSKEY_KEY_USER: &str = "__bitwarden_vault_key__";

/// Where passkeys work without the master password, or the vault stays open over a restart, the open vault's key goes to the system's keyring;
/// where they don't (or nobody is signed in), it is taken out of there.
fn keeps_key(s: &store::Settings) -> bool {
    !s.passkey_password || s.vault_stay_open
}

/// At a start: a vault that was open when the browser closed opens again, where that is chosen.
pub fn resume(b: &Browser, cx: &mut Context<Browser>) {
    if !b.settings.vault_stay_open || keeper(&b.settings) == Keeper::Extension || cfg!(test) {
        return;
    }
    let (bw, own) = (uses_bitwarden(&b.settings), core_vault::has_master());
    // The keyring may take its time.
    let task = cx.background_executor().spawn(async move {
        let key = |user: &str| {
            let kept = keyring::Entry::new(KEYRING_SERVICE, user).ok()?.get_password().ok().map(crypto::Secret::new)?;
            B64.decode(kept.as_bytes()).ok().map(crypto::Secret::new)
        };
        if let Some(k) = bw.then(|| key(PASSKEY_KEY_USER)).flatten() {
            let _ = bitwarden::resume(&k);
        }
        if let Some(k) = own.then(|| key(DEVICE_KEY_USER)).flatten() {
            let _ = core_vault::resume(&k);
        }
    });
    cx.spawn(async move |this, cx| {
        task.await;
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

/// The switch was turned: the keyring has the open vault's key if it needs it.
pub fn stay_open_changed(b: &Browser) {
    passkey_keep_key(b);
    if b.settings.vault_stay_open && keeper(&b.settings) != Keeper::Extension {
        keep_device_key();
    }
}

/// The built-in vault's key, for the next start. It is there already unless the vault came from another device.
fn keep_device_key() {
    if let Some(key) = core_vault::current_sym_key() {
        std::thread::spawn(move || keyring::Entry::new(KEYRING_SERVICE, DEVICE_KEY_USER).map(|e| e.set_password(&crypto::Secret::new(B64.encode(&*key)))));
    }
}

pub fn passkey_keep_key(b: &Browser) {
    let s = &b.settings;
    let wanted = s.vault_stay_open && uses_bitwarden(s) || !s.passkey_password && keeper(s) == Keeper::Bitwarden;
    let keep = wanted && bitwarden::status().connected;
    std::thread::spawn(move || {
        let Ok(e) = keyring::Entry::new(KEYRING_SERVICE, PASSKEY_KEY_USER) else { return };
        if !keep {
            let _ = e.delete_credential();
        } else if let Some(k) = bitwarden::vault_key() {
            let _ = e.set_password(&crypto::Secret::new(B64.encode(&*k)));
        }
    });
}

/// How far the person's yes goes, as they chose in Settings. Reads the keyring: not on the window's thread.
fn passkey_trust(free: bool) -> passkey::Trust {
    let kept = || keyring::Entry::new(KEYRING_SERVICE, PASSKEY_KEY_USER).ok()?.get_password().ok().map(crypto::Secret::new);
    passkey::Trust { free, key: free.then(kept).flatten().and_then(|k| B64.decode(k.as_bytes()).ok()).map(crypto::Secret::new) }
}

/// Answers the page, if it is still the page that asked.
fn passkey_reply(b: &mut Browser, a: &PasskeyAsk, said: &serde_json::Value) {
    if b.passkey_waits.get(&a.tab).is_some_and(|w| w.0 == a.n) {
        b.passkey_waits.remove(&a.tab);
    }
    if passkey::page_origin(&a.url).is_some() && on_page(b, a.tab, &a.url) {
        crate::web::run_js(b, a.tab, &address::only_at(&a.url, &format!("window.__searchPasskey && window.__searchPasskey({}, {said})", a.n)));
    }
}

fn refusal(name: &str) -> serde_json::Value {
    serde_json::json!({ "error": { "name": name, "message": if name == "InvalidStateError" { "There is a passkey for this account already." } else { "The request was not allowed." } } })
}

/// Not now, Close, Escape: the page is told no, unless it only waits for one picked under its field.
pub fn passkey_decline(b: &mut Browser, cx: &mut Context<Browser>) {
    if let Some(a) = b.passkey.take() {
        if b.passkey_waits.get(&a.tab).map(|w| w.0) != Some(a.n) {
            passkey_reply(b, &a, &refusal(&a.fail));
        }
        b.refocus = true;
        b.overlay();
        cx.notify();
    }
}

/// Hands the passkey request back to the browser/OS native authenticator.
pub fn passkey_fallback(b: &mut Browser, cx: &mut Context<Browser>) {
    if let Some(a) = b.passkey.take() {
        passkey_reply(b, &a, &serde_json::json!({ "fallback": true }));
        b.refocus = true;
        b.overlay();
        cx.notify();
    }
}

/// The page that asked is gone, and its question with it.
pub fn passkey_gone(b: &mut Browser, id: u64, cx: &mut Context<Browser>) {
    if b.passkey_code.0 == id {
        b.passkey_code.1.clear();
    }
    b.passkey_waits.remove(&id);
    if b.passkey.as_ref().is_some_and(|a| a.tab == id) {
        b.passkey = None;
        b.overlay();
        cx.notify();
    }
}

/// What a page's passkey script says. It is the page's own word, so only a question and never a fact.
pub fn passkey_message(b: &mut Browser, id: u64, text: &str, w: &mut Window, cx: &mut Context<Browser>) {
    let Ok(m) = serde_json::from_str::<serde_json::Value>(text) else { return };
    let (kind, n) = (m["kind"].as_str().unwrap_or("").to_string(), m["id"].as_u64().unwrap_or(0));
    // Which of the page's frames spoke isn't known, so the top one is asked: only it hears the code,
    // and only if it is where the engine says.
    if kind == "hello" {
        let Some(url) = b.tab(id).map(|t| t.loaded.clone()) else { return };
        let code = passkey::code();
        crate::web::run_js(b, id, &address::only_at(&url, &format!("window.__searchPasskey && window.__searchPasskey({n}, {{ send: '{code}' }})")));
        b.passkey_code = (id, code, url);
        return;
    }
    if kind == "cancel" {
        if b.passkey_waits.get(&id).is_some_and(|w| w.0 == n) {
            b.passkey_waits.remove(&id);
        }
        // Once it is being saved it is done; the page just hears no more of it.
        if b.passkey.as_ref().is_some_and(|a| a.tab == id && a.n == n) {
            b.passkey = None;
            b.overlay();
            cx.notify();
        }
        return;
    }
    if b.passkey_code.1.is_empty() || (id, m["code"].as_str().unwrap_or("")) != (b.passkey_code.0, b.passkey_code.1.as_str()) {
        return;
    }
    b.passkey_code.1.clear();
    let url = b.passkey_code.2.clone();
    if m["list"] == true && kind == "get" {
        b.passkey_waits.insert(id, (n, url, m["options"].clone()));
        return;
    }
    passkey_put(b, id, n, kind, url, m["options"].clone(), w, cx);
}

/// Puts a page's request to the person.
#[allow(clippy::too_many_arguments)]
fn passkey_put(b: &mut Browser, id: u64, n: u64, kind: String, url: String, options: serde_json::Value, w: &mut Window, cx: &mut Context<Browser>) {
    let input = cx.new(|cx| gpui_kit::component::input::InputState::new(w, cx).placeholder(tr("Master password").to_string()).masked(true));
    let enter = cx.subscribe_in(&input, w, |b, _, ev: &gpui_kit::component::input::InputEvent, w, cx| {
        if matches!(ev, gpui_kit::component::input::InputEvent::PressEnter { .. }) {
            passkey_yes(b, "", w, cx);
        }
    });
    b.stamp += 1;
    let ask = PasskeyAsk {
        tab: id, n, kind, url, options, text: String::new(), password: false, choices: vec![],
        fail: "NotAllowedError".into(), busy: true, say: String::new(), input, _enter: enter, stamp: b.stamp,
    };
    // Only a page in front asks, and not while another's is being answered.
    if !b.in_front(id) || keeper(&b.settings) == Keeper::Extension || b.passkey.as_ref().is_some_and(|a| a.busy) {
        return passkey_reply(b, &ask, &refusal("NotAllowedError"));
    }
    passkey_decline(b, cx);
    b.passkey = Some(ask);
    b.overlay();
    passkey_look(b, cx);
}

/// Does a core call for the question in front, off the window's thread; `then` only if it is still in front.
fn passkey_do(
    b: &mut Browser,
    cx: &mut Context<Browser>,
    work: impl FnOnce(&str, &str, &serde_json::Value) -> serde_json::Value + Send + 'static,
    then: impl FnOnce(&mut Browser, serde_json::Value, &mut Window, &mut Context<Browser>) + 'static,
) {
    let Some(a) = b.passkey.as_mut() else { return };
    a.busy = true;
    let (kind, url, options, stamp, link) = (a.kind.clone(), a.url.clone(), a.options.clone(), a.stamp, b.link.clone());
    let task = cx.background_executor().spawn(async move { work(&kind, &url, &options) });
    cx.spawn(async move |_, _| {
        let said = task.await;
        link.send(move |b, w, cx| {
            if let Some(a) = b.passkey.as_mut().filter(|a| a.stamp == stamp) {
                a.busy = false;
                then(b, said, w, cx);
                b.overlay();
                cx.notify();
            }
        });
    })
    .detach();
}

/// Finds out what to put to the person, and shows it.
fn passkey_look(b: &mut Browser, cx: &mut Context<Browser>) {
    let (free, own) = (!b.settings.passkey_password, keeper(&b.settings) != Keeper::Bitwarden);
    passkey_do(b, cx, move |kind, url, o| {
        if own {
            ensure_self_vault_open();
        }
        passkey::ask(kind, url, o, &passkey_trust(free))
    }, |b, said, w, cx| {
        let Some(a) = b.passkey.as_mut() else { return };
        if said["error"].is_object() {
            let a = b.passkey.take().unwrap();
            return passkey_reply(b, &a, &said);
        }
        let str = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
        let (site, who) = (str(&said["with"]["site"]), str(&said["with"]["who"]));
        a.text = fill(&str(&said["text"]), &[("site", &site), ("who", &who)]);
        a.password = said["password"] == true;
        a.fail = str(&said["fail"]);
        a.choices = said["choices"].as_array().into_iter().flatten().map(|c| (str(&c["id"]), str(&c["label"]))).collect();
        if a.password {
            let input = a.input.clone();
            input.update(cx, |s, cx| s.focus(w, cx));
        }
    });
}

/// The person's yes: the master password, or the passkey chosen.
pub fn passkey_yes(b: &mut Browser, choice: &str, w: &mut Window, cx: &mut Context<Browser>) {
    let Some(a) = b.passkey.as_mut().filter(|a| !a.busy) else { return };
    a.say.clear();
    if a.password {
        let typed = crypto::Secret::new(a.input.read(cx).value().to_string());
        let input = a.input.clone();
        input.update(cx, |s, cx| s.set_value("", w, cx));
        a.say = tr("Checking…").to_string();
        let is_bw = keeper(&b.settings) == Keeper::Bitwarden;
        return passkey_do(
            b,
            cx,
            move |_, _, _| {
                let res = if is_bw { bitwarden::unlock_cached(&typed).map(|_| ()) } else { core_vault::unlock_master(&typed) };
                res.map_or_else(|e| serde_json::json!({ "why": e }), |_| serde_json::Value::Null)
            },
            move |b, said, _, cx| match said["why"].as_str() {
                Some(why) => {
                    let who = if is_bw { "Bitwarden" } else { "Vault" };
                    b.passkey.as_mut().unwrap().say = format!("{who}: {why}");
                }
                None => {
                    b.passkey.as_mut().unwrap().say.clear();
                    if is_bw && keeps_key(&b.settings) {
                        passkey_keep_key(b);
                    }
                    passkey_look(b, cx)
                }
            },
        );
    }
    let choice = choice.to_string();
    let free = !b.settings.passkey_password;
    let who = if keeper(&b.settings) == Keeper::Bitwarden { "Bitwarden" } else { "Vault" };
    passkey_do(b, cx, move |kind, url, o| passkey::answer(kind, url, o, &choice, &passkey_trust(free)), move |b, said, _, cx| {
        let why = said["error"]["message"].as_str().unwrap_or("").to_string();
        // Locked meanwhile, or the master password is wanted after all: asked again.
        if why == "locked" {
            return passkey_look(b, cx);
        }
        let a = b.passkey.take().unwrap();
        b.refocus = true;
        if said["error"].is_object() {
            passkey_reply(b, &a, &refusal(said["error"]["name"].as_str().unwrap_or("NotAllowedError")));
            b.note(&format!("{who}: {why}"), cx);
        } else {
            passkey_reply(b, &a, &said);
            if a.kind == "create" {
                b.note(&fill("Saved to {name}", &[("name", who)]), cx);
            }
        }
    });
    cx.notify();
}

/// The unlocked store's logins of a page's site, for one name.
fn of_name(keeper: Keeper, url: &str, user: &str) -> Vec<core_vault::VaultSummary> {
    let all = match keeper {
        Keeper::Browser => core_vault::list_for_url(url, false),
        Keeper::Bitwarden => bitwarden::list_for_url(url, false),
        _ => return vec![],
    };
    all.unwrap_or_default().into_iter().filter(|i| i.user == user).collect()
}

/// The login a new password updates: only one saved for this very address. Another of the site's may be a
/// different account there, so it is never written over.
fn own_login(keeper: Keeper, url: &str, user: &str) -> Option<String> {
    of_name(keeper, url, user).into_iter().find(|i| i.on.is_empty()).map(|i| i.id)
}

/// Whether this name and password are kept already: in this address's own login, or with none, in one of the site's.
fn known(keeper: Keeper, url: &str, user: &str, pass: &str) -> bool {
    let all = of_name(keeper, url, user);
    let own = all.iter().any(|i| i.on.is_empty());
    all.iter().filter(|i| !own || i.on.is_empty()).any(|i| {
        let sec = if keeper == Keeper::Bitwarden { bitwarden::get_secret(&i.id, None, false) } else { core_vault::get_secret(&i.id, None, false) };
        sec.is_ok_and(|s| s.pass.as_str() == pass)
    })
}

/// Where a page is, less the page: an app is told the site as it is, http and port included, or it won't offer it there again.
fn site_of(url: &str) -> String {
    url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/") + "/"
}

/// Filled in from another than the one in use: signing in with it is no reason to save it there too.
fn lent(b: &mut Browser, id: u64, pass: &str) {
    if b.vault_by.is_empty() {
        b.vault_lent.remove(&id);
    } else {
        b.vault_lent.insert(id, crypto::Secret::new(pass.to_string()));
    }
}

/// What the page's sign-in script says.
pub fn message(b: &mut Browser, id: u64, text: &str, cx: &mut Context<Browser>) {
    let Ok(m) = serde_json::from_str::<serde_json::Value>(text) else { return };
    let by = m["by"].as_str().unwrap_or("").to_string();
    as_keeper(b, &by, |b| message_from(b, id, text, &m, cx));
}

fn message_from(b: &mut Browser, id: u64, text: &str, m: &serde_json::Value, cx: &mut Context<Browser>) {
    let get = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let Some((url, host, private)) = b.tab(id).map(|t| (t.url.clone(), address::host(&t.url), t.private)) else { return };
    if host.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) || !on_page(b, id, &url) {
        return;
    }
    let require_https = b.settings.vault_require_https;
    let keeper = keeper(&b.settings);
    let mode = match get("mode").as_str() {
        "totp" => "totp".to_string(),
        "new_pass" => "new_pass".to_string(),
        _ => "pass".to_string(),
    };
    let auto = m.get("auto").and_then(|v| v.as_bool()).unwrap_or(false);
    let prefer = b
        .vault_last_user
        .get(&id)
        .filter(|(h, _)| same_site(&host, &format!("https://{h}/")))
        .map(|(_, u)| u.clone())
        .unwrap_or_default();
    match (get("kind").as_str(), keeper) {
        (_, Keeper::Extension) => {}
        ("passkey", _) => {
            let Some((n, at, options)) = b.passkey_waits.get(&id).cloned() else { return };
            b.link.clone().send(move |b, w, cx| passkey_put(b, id, n, "get".into(), at, options, w, cx));
        }
        // The first step of a sign-in: who, with the password on the next page.
        ("named", _) => {
            b.vault_last_user.insert(id, (host.clone(), get("user")));
        }
        ("sent" | "typed", _) if !private => {
            let user = Some(get("user")).filter(|u| !u.is_empty()).unwrap_or(prefer);
            let pass = get("pass");
            if !user.is_empty() {
                b.vault_last_user.insert(id, (host.clone(), user.clone()));
            }
            if !pass.is_empty() && b.vault_lent.get(&id).is_some_and(|p| p.as_str() == pass) {
                return;
            }
            // Only one that was sent is saved when the page moves on.
            if get("kind") == "sent" {
                b.vault_pending = Some((id, host.clone(), user.clone(), pass.clone(), site_of(&url)));
            }
            // Keep a quiet pending indicator right away on password-change/signup so it survives navigation.
            if !pass.is_empty() {
                let existing = own_login(keeper, &url, &user);
                let same_pw = known(keeper, &url, &user, &pass);
                if !same_pw {
                    b.vault_save = Some(crate::browser::PendingSave {
                        tab: id,
                        host: host.clone(),
                        url: if keeper == Keeper::App { site_of(&url) } else { format!("https://{host}/") },
                        user,
                        pass,
                        is_update: existing.is_some(),
                        existing_id: existing.unwrap_or_default(),
                    });
                    cx.notify();
                }
            }
        }
        ("generate", _) => {
            let pw = generated_for_settings(&b.settings);
            type_generated(b, id, &url, &pw);
            copy_secret(b, pw.clone(), cx);
            let user = b
                .vault_last_user
                .get(&id)
                .filter(|(h, _)| same_site(&host, &format!("https://{h}/")))
                .map(|(_, u)| u.clone())
                .unwrap_or_default();
            if !private {
                b.vault_save = Some(crate::browser::PendingSave {
                    tab: id,
                    host: host.clone(),
                    url: if keeper == Keeper::App { site_of(&url) } else { format!("https://{host}/") },
                    user,
                    pass: pw,
                    is_update: false,
                    existing_id: String::new(),
                });
            }
            cx.notify();
        }
        ("focus", Keeper::Browser) => {
            // Asked again once the keyring has answered, if it is only waiting for that.
            let again = text.to_string();
            if !open_now(cx, move |b, cx| if core_vault::is_unlocked() { message(b, id, &again, cx) }) {
                if mode != "totp" || !auto || !prefer.is_empty() {
                    show_accounts(b, id, &url, &[], Some("Vault"), &mode, &prefer);
                }
                return;
            }
            let users: Vec<Shown> = core_vault::list_for_url(&url, require_https)
                .unwrap_or_default()
                .into_iter()
                .filter(|i| mode != "totp" || i.has_totp)
                .map(Shown::from)
                .collect();
            show_accounts(b, id, &url, &users, None, &mode, &prefer);
        }
        ("fill", Keeper::Browser) => {
            let user = get("user");
            if !user.is_empty() {
                b.vault_last_user.insert(id, (host.clone(), user.clone()));
            }
            if ensure_self_vault_open() {
                if let Ok(items) = core_vault::list_for_url(&url, require_https) {
                    if let Some(hit) = picked(items, &get("id"), &user, false) {
                        if let Ok(sec) = core_vault::get_secret(&hit.id, Some(&url), require_https) {
                            type_in(b, id, &url, &user, &sec.pass);
                            return;
                        }
                    }
                }
            }
            if !require_https || url.starts_with("https://") || matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
                if let Some(pass) = lookup(&host, &user) {
                    type_in(b, id, &url, &user, &pass);
                }
            }
        }
        ("fill_totp", Keeper::Browser) => {
            let user = get("user");
            if ensure_self_vault_open() {
                if let Ok(items) = core_vault::list_for_url(&url, require_https) {
                    if let Some(hit) = picked(items, &get("id"), &user, true) {
                        if let Ok(sec) = core_vault::get_secret(&hit.id, Some(&url), require_https) {
                            if let Some(code) = sec.totp_code {
                                if on_page(b, id, &url) {
                                    type_totp(b, id, &url, &code);
                                }
                            }
                        }
                    }
                }
            }
        }
        ("focus", Keeper::Bitwarden) => match bitwarden::list_for_url(&url, require_https) {
            Ok(items) => {
                let users: Vec<Shown> = items.into_iter().filter(|i| mode != "totp" || i.has_totp).map(Shown::from).collect();
                show_accounts(b, id, &url, &users, None, &mode, &prefer);
            }
            Err(_) => {
                if mode != "totp" || !auto || !prefer.is_empty() {
                    show_accounts(b, id, &url, &[], Some("Bitwarden"), &mode, &prefer);
                }
            }
        },
        ("fill", Keeper::Bitwarden) => {
            let user = get("user");
            if !user.is_empty() {
                b.vault_last_user.insert(id, (host.clone(), user.clone()));
            }
            if let Ok(items) = bitwarden::list_for_url(&url, require_https) {
                if let Some(hit) = picked(items, &get("id"), &user, false) {
                    if let Ok(sec) = bitwarden::get_secret(&hit.id, Some(&url), require_https) {
                        if on_page(b, id, &url) {
                            type_in(b, id, &url, &user, &sec.pass);
                        }
                    }
                }
            }
        }
        ("fill_totp", Keeper::Bitwarden) => {
            let user = get("user");
            if let Ok(items) = bitwarden::list_for_url(&url, require_https) {
                if let Some(hit) = picked(items, &get("id"), &user, true) {
                    if let Ok(sec) = bitwarden::get_secret(&hit.id, Some(&url), require_https) {
                        if let Some(code) = sec.totp_code {
                            if on_page(b, id, &url) {
                                type_totp(b, id, &url, &code);
                            }
                        }
                    }
                }
            }
        }
        ("unlock", Keeper::Bitwarden) | ("unlock", Keeper::Browser) => {
            b.settings_section = "passwords".into();
            b.link.clone().send(|b, w, cx| b.open_settings(w, cx));
        }
        ("focus", Keeper::App) => {
            // KeePassXC asks its owner each time: not for a field nobody has pressed.
            if auto && (mode == "totp" && prefer.is_empty() || b.settings.password_app == "keepassxc") {
                return;
            }
            app_list(b, &url.clone(), cx, move |b, r, cx| match r {
                Ok(items) => {
                    let users: Vec<Shown> = items.iter().map(|i| Shown { user: i.user.clone().unwrap_or_default(), id: i.id.clone(), host: i.on.clone() }).collect();
                    b.vault_items.insert(id, items);
                    show_accounts(b, id, &url, &users, None, &mode, &prefer);
                }
                Err(Fail::Locked) => {
                    let name = app_name(&b.settings);
                    show_accounts(b, id, &url, &[], Some(&name), &mode, &prefer);
                }
                Err(f) => say_fail(b, f, cx),
            });
        }
        ("fill", Keeper::App) => {
            let user = get("user");
            if !user.is_empty() {
                b.vault_last_user.insert(id, (host.clone(), user.clone()));
            }
            let Some(item) = b.vault_items.get(&id).and_then(|l| l.iter().find(|i| if get("id").is_empty() { i.user.as_deref().unwrap_or("") == user } else { i.id == get("id") })).cloned() else { return };
            if !item.uris.iter().any(|u| same_site(&host, u)) {
                return;
            }
            app_do(b, vec!["get".into(), item.id], None, 20, cx, move |b, r, cx| match r {
                Ok(pass) => {
                    if on_page(b, id, &url) {
                        type_in(b, id, &url, &user, pass.trim_end_matches(['\n', '\r']));
                    }
                }
                Err(f) => say_fail(b, f, cx),
            });
        }
        ("fill_totp", Keeper::App) => {
            let user = get("user");
            let Some(item) = b.vault_items.get(&id).and_then(|l| l.iter().find(|i| if get("id").is_empty() { i.user.as_deref().unwrap_or("") == user } else { i.id == get("id") })).cloned() else { return };
            if !item.uris.iter().any(|u| same_site(&host, u)) {
                return;
            }
            app_do(b, vec!["code".into(), item.id], None, 20, cx, move |b, r, cx| match r {
                Ok(code) => {
                    if on_page(b, id, &url) {
                        let clean = code.lines().next().unwrap_or("").trim();
                        if !clean.is_empty() {
                            type_totp(b, id, &url, clean);
                        }
                    }
                }
                Err(f) => say_fail(b, f, cx),
            });
        }
        ("vtype_clip", _) => {
            let link = b.link.clone();
            link.send(move |b, w, cx| virtual_type_clipboard(b, id, w, cx));
        }
        ("vtype_icon", _) => {
            let link = b.link.clone();
            let url_c = url.clone();
            link.send(move |b, w, cx| virtual_type_icon(b, id, &url_c, w, cx));
        }
        ("vtype_ready", _) => {
            let token = get("token");
            let ok = m.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            let serial = b.vtype.as_ref().and_then(|v| {
                if v.tab == id && v.token == token && address::place(&url).as_deref() == Some(v.origin.as_str()) {
                    Some(v.serial)
                } else {
                    None
                }
            });
            let Some(serial) = serial else { return };
            if !ok {
                virtual_type_cancel(b, false, cx);
                b.note("Click a password or text field first", cx);
                return;
            }
            vtype_begin_ticking(b, serial, id, cx);
        }
        ("vtype", Keeper::Browser) => {
            let user = get("user");
            if !user.is_empty() {
                b.vault_last_user.insert(id, (host.clone(), user.clone()));
            }
            if ensure_self_vault_open() {
                if let Ok(items) = core_vault::list_for_url(&url, require_https) {
                    if let Some(hit) = picked(items, &get("id"), &user, false) {
                        if let Ok(sec) = core_vault::get_secret(&hit.id, Some(&url), require_https) {
                            virtual_type_start(b, id, &url, sec.pass.to_string(), &user, "pass", false, cx);
                            return;
                        }
                    }
                }
            }
            if !require_https || url.starts_with("https://") || matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
                if let Some(pass) = lookup(&host, &user) {
                    virtual_type_start(b, id, &url, pass, &user, "pass", false, cx);
                }
            }
        }
        ("vtype_totp", Keeper::Browser) => {
            let user = get("user");
            if ensure_self_vault_open() {
                if let Ok(items) = core_vault::list_for_url(&url, require_https) {
                    if let Some(hit) = picked(items, &get("id"), &user, true) {
                        if let Ok(sec) = core_vault::get_secret(&hit.id, Some(&url), require_https) {
                            if let Some(code) = sec.totp_code {
                                virtual_type_start(b, id, &url, code, &user, "totp", false, cx);
                            }
                        }
                    }
                }
            }
        }
        ("vtype", Keeper::Bitwarden) => {
            let user = get("user");
            if !user.is_empty() {
                b.vault_last_user.insert(id, (host.clone(), user.clone()));
            }
            if let Ok(items) = bitwarden::list_for_url(&url, require_https) {
                if let Some(hit) = picked(items, &get("id"), &user, false) {
                    if let Ok(sec) = bitwarden::get_secret(&hit.id, Some(&url), require_https) {
                        virtual_type_start(b, id, &url, sec.pass.to_string(), &user, "pass", false, cx);
                    }
                }
            }
        }
        ("vtype_totp", Keeper::Bitwarden) => {
            let user = get("user");
            if let Ok(items) = bitwarden::list_for_url(&url, require_https) {
                if let Some(hit) = picked(items, &get("id"), &user, true) {
                    if let Ok(sec) = bitwarden::get_secret(&hit.id, Some(&url), require_https) {
                        if let Some(code) = sec.totp_code {
                            virtual_type_start(b, id, &url, code, &user, "totp", false, cx);
                        }
                    }
                }
            }
        }
        ("vtype", Keeper::App) => {
            let user = get("user");
            if !user.is_empty() {
                b.vault_last_user.insert(id, (host.clone(), user.clone()));
            }
            let Some(item) = b.vault_items.get(&id).and_then(|l| l.iter().find(|i| if get("id").is_empty() { i.user.as_deref().unwrap_or("") == user } else { i.id == get("id") })).cloned() else { return };
            if !item.uris.iter().any(|u| same_site(&host, u)) {
                return;
            }
            app_do(b, vec!["get".into(), item.id], None, 20, cx, move |b, r, cx| match r {
                Ok(pass) => {
                    if on_page(b, id, &url) {
                        virtual_type_start(b, id, &url, pass.trim_end_matches(['\n', '\r']).to_string(), &user, "pass", false, cx);
                    }
                }
                Err(f) => say_fail(b, f, cx),
            });
        }
        ("vtype_totp", Keeper::App) => {
            let user = get("user");
            let Some(item) = b.vault_items.get(&id).and_then(|l| l.iter().find(|i| if get("id").is_empty() { i.user.as_deref().unwrap_or("") == user } else { i.id == get("id") })).cloned() else { return };
            if !item.uris.iter().any(|u| same_site(&host, u)) {
                return;
            }
            app_do(b, vec!["code".into(), item.id], None, 20, cx, move |b, r, cx| match r {
                Ok(code) => {
                    if on_page(b, id, &url) {
                        let clean = code.lines().next().unwrap_or("").trim().to_string();
                        if !clean.is_empty() {
                            virtual_type_start(b, id, &url, clean, &user, "totp", false, cx);
                        }
                    }
                }
                Err(f) => say_fail(b, f, cx),
            });
        }
        ("unlock", Keeper::App) => app_do(b, vec!["unlock".into()], None, 300, cx, move |b, r, cx| match r {
            Ok(_) => message(b, id, &serde_json::json!({ "kind": "focus", "mode": mode, "by": b.vault_by }).to_string(), cx),
            Err(f) => say_fail(b, f, cx),
        }),
        _ => {}
    }
}

/// The page moved on after a sign-in was sent: that is when it is offered or auto-saved with Undo.
pub fn moved_on(b: &mut Browser, id: u64, cx: &mut Context<Browser>) {
    b.vault_lent.remove(&id);
    let Some((tab, host, user, pass, at)) = b.vault_pending.clone() else { return };
    if tab != id {
        return;
    }
    b.vault_pending = None;
    let who = if user.is_empty() { tr("this sign-in").to_string() } else { user.clone() };
    let site = host.trim_start_matches("www.").to_string();
    match keeper(&b.settings) {
        Keeper::Extension => {}
        Keeper::Browser => {
            if lookup(&host, &user).as_deref() == Some(pass.as_str()) || known(Keeper::Browser, &format!("https://{host}/"), &user, &pass) {
                if b.vault_save.as_ref().is_some_and(|p| p.tab == id && p.host == host && p.user == user) {
                    b.vault_save = None;
                }
                return;
            }
            let existing_id = own_login(Keeper::Browser, &format!("https://{host}/"), &user).unwrap_or_default();
            let pending_save = crate::browser::PendingSave {
                tab: id,
                host: host.clone(),
                url: format!("https://{host}/"),
                user: user.clone(),
                pass: pass.clone(),
                is_update: !existing_id.is_empty(),
                existing_id,
            };
            b.vault_save = Some(pending_save.clone());
            if b.settings.password_saving == "ask" {
                let verb = if pending_save.is_update { "Update" } else { "Save" };
                let save: Act = Rc::new(move |b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                    let ok = keep(&host, &user, &pass);
                    if ok {
                        b.vault_save = None;
                    }
                    b.note(if ok { "Saved to your vault" } else { "The keyring didn't take it" }, cx);
                });
                let prompt = if pending_save.is_update {
                    fill("Update the password for {who} on {site}?", &[("who", &who), ("site", &site)])
                } else {
                    fill("Save the password for {who} on {site}?", &[("who", &who), ("site", &site)])
                };
                // Non-intrusive: fades after 6 s while keeping the persistent badge on the Passwords icon.
                b.offer_for(&prompt, Some((verb, save)), Some(6000), cx);
                return;
            }
            let old = lookup(&host, &user);
            if !keep(&host, &user, &pass) {
                return b.note("The keyring didn't take it", cx);
            }
            b.vault_save = None;
            let told = fill("Saved the password for {who} on {site}", &[("who", &who), ("site", &site)]);
            let undo: Act = Rc::new(move |b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                let words = [("who", who.as_str()), ("site", site.as_str())];
                match &old {
                    Some(was) => {
                        keep(&host, &user, was);
                        b.note(&fill("Put back the old password for {who} on {site}", &words), cx);
                    }
                    None => {
                        forget(&host, &user);
                        b.note(&fill("Removed the password for {who} on {site}", &words), cx);
                    }
                }
                // Keep the pending indicator lit so undoing an accidental save still lets you save later.
                b.vault_save = Some(pending_save.clone());
                cx.notify();
            });
            b.offer_for(&told, Some(("Undo", undo)), Some(8000), cx);
        }
        Keeper::Bitwarden => {
            if !bitwarden::status().unlocked {
                return;
            }
            let url = format!("https://{host}/");
            if known(Keeper::Bitwarden, &url, &user, &pass) {
                if b.vault_save.as_ref().is_some_and(|p| p.tab == id && p.host == host && p.user == user) {
                    b.vault_save = None;
                }
                return;
            }
            let existing = own_login(Keeper::Bitwarden, &url, &user);
            let existing_id = existing.clone().unwrap_or_default();
            let pending_save = crate::browser::PendingSave {
                tab: id,
                host: host.clone(),
                url: url.clone(),
                user: user.clone(),
                pass: pass.clone(),
                is_update: existing.is_some(),
                existing_id: existing_id.clone(),
            };
            b.vault_save = Some(pending_save.clone());
            let entry = core_vault::VaultEntry {
                id: existing_id,
                name: site.clone(),
                uris: vec![core_vault::VaultUri { uri: url, match_mode: 0 }],
                user: user.clone(),
                pass: pass.clone(),
                ..Default::default()
            };
            if b.settings.password_saving == "ask" {
                let verb = if existing.is_some() { "Update" } else { "Save" };
                let text = if existing.is_some() {
                    fill("Update the password for {who} on {site} in {name}?", &[("who", &who), ("site", &site), ("name", "Bitwarden")])
                } else {
                    fill("Save the password for {who} on {site} to {name}?", &[("who", &who), ("site", &site), ("name", "Bitwarden")])
                };
                let save: Act = Rc::new(move |_b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                    let e = entry.clone();
                    let task = cx.background_executor().spawn(async move { bitwarden::save_cipher(e) });
                    cx.spawn(async move |this, cx| {
                        let r = task.await;
                        let _ = this.update(cx, |b, cx| match r {
                            Ok(_) => {
                                b.vault_save = None;
                                b.note(&fill("Saved to {name}", &[("name", "Bitwarden")]), cx);
                            }
                            Err(err) => b.note(&format!("Bitwarden: {err}"), cx),
                        });
                    })
                    .detach();
                });
                // Non-intrusive: fades after 6 s while keeping the persistent badge on the Passwords icon.
                b.offer_for(&text, Some((verb, save)), Some(6000), cx);
                return;
            }
            // Auto-save to Bitwarden with full Undo support via delete_cipher / save_cipher!
            let task = cx.background_executor().spawn(async move { bitwarden::save_cipher(entry) });
            cx.spawn(async move |this, cx| {
                let r = task.await;
                let _ = this.update(cx, |b, cx| match r {
                    Ok((saved_id, prev)) => {
                        b.vault_save = None;
                        let told = fill("Saved the password for {who} on {site}", &[("who", &who), ("site", &site)]);
                        let ps_undo = pending_save.clone();
                        let undo: Act = Rc::new(move |_b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                            let (sid, old) = (saved_id.clone(), prev.clone());
                            let ps_keep = ps_undo.clone();
                            let t = cx.background_executor().spawn(async move {
                                match old {
                                    Some(was) => bitwarden::save_cipher(was).map(|_| true),
                                    None => bitwarden::delete_cipher(&sid).map(|_| false),
                                }
                            });
                            let (who2, site2) = (who.clone(), site.clone());
                            cx.spawn(async move |this, cx| {
                                let res = t.await;
                                let _ = this.update(cx, |b, cx| match res {
                                    Ok(true) => {
                                        b.vault_save = Some(ps_keep);
                                        b.note(&fill("Put back the old password for {who} on {site}", &[("who", &who2), ("site", &site2)]), cx);
                                        cx.notify();
                                    }
                                    Ok(false) => {
                                        b.vault_save = Some(ps_keep);
                                        b.note(&fill("Removed the password for {who} on {site}", &[("who", &who2), ("site", &site2)]), cx);
                                        cx.notify();
                                    }
                                    Err(err) => b.note(&format!("Bitwarden: {err}"), cx),
                                });
                            })
                            .detach();
                        });
                        b.offer_for(&told, Some(("Undo", undo)), Some(8000), cx);
                    }
                    Err(err) => b.note(&format!("Bitwarden: {err}"), cx),
                });
            })
            .detach();
        }
        Keeper::App => {
            let url = at;
            app_list(b, &url.clone(), cx, move |b, r, cx| {
                let Ok(items) = r else { return };
                let same = items.into_iter().find(|i| i.user.as_deref().unwrap_or("") == user);
                let typed = pass.clone();
                let name = app_name(&b.settings);
                let host_c = host.clone();
                let user_c = user.clone();
                let ask = move |b: &mut Browser, existing_id: Option<String>, cx: &mut Context<Browser>| {
                    let is_update = existing_id.is_some();
                    b.vault_save = Some(crate::browser::PendingSave {
                        tab: id,
                        host: host_c.clone(),
                        url: url.clone(),
                        user: user_c.clone(),
                        pass: pass.clone(),
                        is_update,
                        existing_id: existing_id.clone().unwrap_or_default(),
                    });
                    let (verb, text) = if is_update {
                        ("Update", fill("Update the password for {who} on {site} in {name}?", &[("who", &who), ("site", &site), ("name", &name)]))
                    } else {
                        ("Save", fill("Save the password for {who} on {site} to {name}?", &[("who", &who), ("site", &site), ("name", &name)]))
                    };
                    let user_s = user_c.clone();
                    let save: Act = Rc::new(move |b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                        let mut args = vec!["save".to_string(), url.clone(), user_s.clone()];
                        args.extend(existing_id.clone());
                        let name = app_name(&b.settings);
                        app_do(b, args, Some(pass.clone()), 60, cx, move |b, r, cx| match r {
                            Ok(_) => {
                                b.vault_save = None;
                                b.note(&fill("Saved to {name}", &[("name", &name)]), cx);
                            }
                            Err(f) => say_fail(b, f, cx),
                        });
                    });
                    // Non-intrusive: fades after 6 s while keeping the persistent badge on the Passwords icon.
                    b.offer_for(&text, Some((verb, save)), Some(6000), cx);
                };
                match same {
                    Some(item) => {
                        let item_id = item.id.clone();
                        app_do(b, vec!["get".into(), item.id], None, 20, cx, move |b, r, cx| {
                            if let Ok(old) = r {
                                if old.trim_end_matches(['\n', '\r']) == typed {
                                    if b.vault_save.as_ref().is_some_and(|p| p.tab == id && p.host == host && p.user == user) {
                                        b.vault_save = None;
                                    }
                                } else {
                                    ask(b, Some(item_id), cx);
                                }
                            }
                        });
                    }
                    None => ask(b, None, cx),
                }
            });
        }
    }
}

/// Logins read from another manager's file: what adding them would do, and whether it is done.
pub struct Bring {
    path: std::path::PathBuf,
    logins: Vec<core_vault::VaultEntry>,
    pub left: usize,
    pub sorted: core_vault::Sorted,
    pub added: bool,
}

/// The system's own file window, then what is in the file.
pub fn bring_choose(b: &mut Browser, cx: &mut Context<Browser>) {
    let ask = cx.prompt_for_paths(gpui_kit::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
    let _ = b;
    cx.spawn(async move |this, cx| {
        let got = ask.await;
        let _ = this.update(cx, |b, cx| match got {
            Ok(Ok(Some(paths))) => paths.into_iter().next().map(|p| bring_read(b, p, cx)).unwrap_or(()),
            Ok(Err(e)) => b.note(&e.to_string(), cx),
            _ => {}
        });
    })
    .detach();
}

pub fn bring_read(b: &mut Browser, path: std::path::PathBuf, cx: &mut Context<Browser>) {
    b.bring = None;
    match antarjala_core::import::read_file(&path) {
        Ok(found) => match core_vault::add_new(found.logins.clone(), true) {
            Ok(sorted) => b.bring = Some(Bring { path, logins: found.logins, left: found.left, sorted, added: false }),
            Err(e) => b.note(if e == "locked" { "Unlock your vault first" } else { &e }, cx),
        },
        Err(e) => b.note(&e, cx),
    }
    cx.notify();
}

pub fn bring_add(b: &mut Browser, cx: &mut Context<Browser>) {
    let Some(got) = &mut b.bring else { return };
    let said = match core_vault::add_new(std::mem::take(&mut got.logins), false) {
        Ok(sorted) => {
            got.added = true;
            fill("Added {n} logins", &[("n", &sorted.new.to_string())])
        }
        Err(e) => {
            b.bring = None;
            if e == "locked" { tr("Unlock your vault first").into() } else { e }
        }
    };
    b.note(&said, cx);
    cx.notify();
}

pub fn bring_delete(b: &mut Browser, cx: &mut Context<Browser>) {
    let Some(got) = b.bring.take() else { return };
    let said = std::fs::remove_file(&got.path).map_or_else(|e| e.to_string(), |_| tr("Deleted the file").into());
    b.note(&said, cx);
    cx.notify();
}

/// Another browser's bookmarks, under its name; from one of ours, or a file, in the folders they have.
pub fn marks_add(b: &mut Browser, from: &str, marks: Vec<store::Bookmark>, cx: &mut Context<Browser>) {
    let ours = from.starts_with("Antarjāla") || from.starts_with("Jñānadvāra");
    let n = antarjala_core::marks::add(&mut b.bookmarks, if ours { "" } else { from }, marks);
    b.save_soon(cx);
    let n = n.to_string();
    let said = if from.is_empty() { fill("Brought in {n} bookmarks", &[("n", &n)]) } else { fill("Brought in {n} bookmarks from {name}", &[("n", &n), ("name", from)]) };
    b.note(&said, cx);
    cx.notify();
}

pub fn marks_read(b: &mut Browser, path: &std::path::Path, cx: &mut Context<Browser>) {
    match antarjala_core::marks::read_file(path) {
        Ok(marks) => marks_add(b, "", marks, cx),
        Err(e) => b.note(&e, cx),
    }
}

pub fn marks_choose(_: &mut Browser, cx: &mut Context<Browser>) {
    let ask = cx.prompt_for_paths(gpui_kit::PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
    cx.spawn(async move |this, cx| {
        let got = ask.await;
        let _ = this.update(cx, |b, cx| match got {
            Ok(Ok(Some(paths))) => paths.first().map(|p| marks_read(b, p, cx)).unwrap_or(()),
            Ok(Err(e)) => b.note(&e.to_string(), cx),
            _ => {}
        });
    })
    .detach();
}

/// Logins, or bookmarks, to a file other browsers bring in: the system's window asks where.
/// The folder downloads go to, from the desktop's own window.
pub fn choose_downloads(_: &mut Browser, cx: &mut Context<Browser>) {
    let ask = cx.prompt_for_paths(gpui_kit::PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
    cx.spawn(async move |this, cx| {
        let got = ask.await;
        let _ = this.update(cx, |b, cx| match got {
            Ok(Ok(Some(paths))) => {
                if let Some(p) = paths.first() {
                    downloads_in(b, p, cx);
                }
            }
            Ok(Err(e)) => b.note(&e.to_string(), cx),
            _ => {}
        });
    })
    .detach();
}

pub fn downloads_in(b: &mut Browser, folder: &std::path::Path, cx: &mut Context<Browser>) {
    // The usual folder, chosen, is no choice of its own: it follows the desktop's.
    b.settings.download_folder = if folder == crate::store::desktop_downloads() { String::new() } else { folder.to_string_lossy().to_string() };
    crate::store::downloads_to(&b.settings.download_folder);
    b.save_soon(cx);
    cx.notify();
}

pub fn take_out(b: &mut Browser, logins: bool, cx: &mut Context<Browser>) {
    // Said before the window opens, not after a place was chosen.
    if logins && !core_vault::is_unlocked() {
        return b.note("Unlock your vault first", cx);
    }
    let name = &format!("{} {}", antarjala_core::brand::DEVICE, if logins { "passwords.csv" } else { "bookmarks.html" });
    let ask = cx.prompt_for_new_path(&store::user_home(), Some(name));
    cx.spawn(async move |this, cx| {
        let got = ask.await;
        let _ = this.update(cx, |b, cx| match got {
            Ok(Ok(Some(path))) => write_out(b, logins, &path, cx),
            Ok(Err(e)) => b.note(&e.to_string(), cx),
            _ => {}
        });
    })
    .detach();
}

pub fn write_out(b: &mut Browser, logins: bool, path: &std::path::Path, cx: &mut Context<Browser>) {
    let done = if logins {
        core_vault::write_csv(path)
    } else if b.bookmarks.is_empty() {
        Err("No bookmarks yet".into())
    } else { store::write_private_at(path, &antarjala_core::marks::write(&b.bookmarks)).map(|_| b.bookmarks.len()) };
    let said = match done {
        Ok(n) => fill(if logins { "Saved {n} logins. Delete the file once it has been brought in" } else { "Saved {n} bookmarks" }, &[("n", &n.to_string())]),
        Err(e) if e == "locked" => tr("Unlock your vault first").into(),
        Err(e) => tr(&e).to_string(),
    };
    b.note(&said, cx);
}

/// Copies a secret string; clipboard clears it after `vault_clipboard_seconds`.
pub fn copy_secret(b: &mut Browser, secret: String, cx: &mut Context<Browser>) {
    let secs = b.settings.vault_clipboard_seconds.clamp(15, 60);
    b.clip_pass = Some(secret.clone());
    cx.write_to_clipboard(ClipboardItem::new_string(secret.clone()));
    b.note(&fill("Copied. The clipboard forgets it in {n} seconds.", &[("n", &secs.to_string())]), cx);
    b.link.later(std::time::Duration::from_secs(secs as u64), move |b, _, cx| {
        if b.clip_pass.as_deref() == Some(secret.as_str()) {
            b.clip_pass = None;
        }
        if cx.read_from_clipboard().and_then(|c| c.text()).as_deref() == Some(secret.as_str()) {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    });
}

/// Copies a two-factor code, and says how long it still works.
pub fn copy_code(b: &mut Browser, sec: core_vault::VaultSecret, cx: &mut Context<Browser>) {
    let Some((code, left)) = sec.totp_code.zip(sec.totp_ttl) else { return };
    copy_secret(b, code, cx);
    b.note(&fill("Copied. This code works for {n} more seconds.", &[("n", &left.to_string())]), cx);
}

/// Copies a saved password by host + user; the clipboard forgets it after `vault_clipboard_seconds`.
pub fn copy(b: &mut Browser, host: &str, user: &str, cx: &mut Context<Browser>) {
    let Some(p) = lookup(host, user) else { return };
    copy_secret(b, p, cx);
}

#[cfg(test)]
mod tests {
    use base64::Engine as _;
    use super::{run, same_site, Fail};

    #[test]
    fn a_vault_key_is_only_made_where_there_is_none() {
        let never = |_: &str| -> bool { panic!("the kept key was written over") };
        assert_eq!(super::device_key(Ok(super::B64.encode([5u8; 64])), never), Some(vec![5; 64]));
        assert_eq!(super::device_key(Ok("not a key".into()), never), None);
        assert_eq!(super::device_key(Err(keyring::Error::NoStorageAccess("locked".into())), never), None);
        assert_eq!(super::device_key(Err(keyring::Error::NoEntry), |_| true).map(|k| k.len()), Some(64));
        assert_eq!(super::device_key(Err(keyring::Error::NoEntry), |_| false), None);
    }

    #[test]
    fn sign_ins_show_only_on_their_own_site() {
        assert!(same_site("example.com", "https://example.com/login"));
        assert!(same_site("www.example.com", "https://example.com/"));
        assert!(same_site("login.example.com", "https://example.com/"));
        assert!(same_site("example.com", "https://login.example.com/"));
        assert!(same_site("127.0.0.1", "http://127.0.0.1:8765/"));
        assert!(!same_site("a.github.io", "https://b.github.io/"));
        assert!(!same_site("a.co.uk", "https://b.co.uk/"));
        assert!(!same_site("example.com.evil.net", "https://example.com/"));
        assert!(!same_site("evilexample.com", "https://example.com/"));
        assert!(!same_site("example.org", "https://example.com/"));
        assert!(!same_site("com", "https://example.com/"));
        assert!(!same_site("example.com", ""));
    }

    #[cfg(unix)]
    #[test]
    fn an_adapter_answers_through_its_exit_code_and_gets_secrets_on_stdin() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("antarjala-adapter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.sh");
        std::fs::write(&a, "#!/bin/sh\ncase $1 in ok) echo fine;; locked) exit 3;; missing) exit 4;; echo) read -r x; echo \"got $x\";; slow) sleep 5;; *) echo broke >&2; exit 1;; esac\n").unwrap();
        std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o700)).unwrap();
        let t = std::time::Duration::from_secs(2);
        assert_eq!(run(&a, &["ok"], None, t), Ok("fine\n".into()));
        assert_eq!(run(&a, &["locked"], None, t), Err(Fail::Locked));
        assert_eq!(run(&a, &["missing"], None, t), Err(Fail::Missing));
        assert_eq!(run(&a, &["echo"], Some("s3cret"), t), Ok("got s3cret\n".into()));
        assert_eq!(run(&a, &["x"], None, t), Err(Fail::Broken("broke".into())));
        assert!(matches!(run(&a, &["slow"], None, std::time::Duration::from_millis(300)), Err(Fail::Broken(_))));
        assert_eq!(run(&dir.join("none"), &[], None, t), Err(Fail::Missing));
        let _ = std::fs::remove_dir_all(dir);
    }
}
