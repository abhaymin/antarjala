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
use antarjala_core::{bitwarden, crypto, vault as core_vault};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Account {
    pub host: String,
    pub user: String,
}

const KEYRING_SERVICE: &str = "Search (search-rs)";
const DEVICE_KEY_USER: &str = "__antarjala_vault_device_key__";

fn entry(host: &str, user: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, &format!("{user}@{host}")).ok()
}

fn load_or_create_device_key() -> Option<Vec<u8>> {
    let e = keyring::Entry::new(KEYRING_SERVICE, DEVICE_KEY_USER).ok()?;
    if let Ok(b64) = e.get_password() {
        if let Ok(bytes) = B64.decode(b64.trim()) {
            if bytes.len() == 64 {
                return Some(bytes);
            }
        }
    }
    let key = crypto::random_sym_key();
    let b64 = B64.encode(&*key);
    let _ = e.set_password(&b64);
    Some(key.to_vec())
}

/// Ensures the built-in self-vault is unlocked when no separate master password is set,
/// and migrates any legacy `passwords.json` keyring entries into `vault.enc` once.
pub fn ensure_self_vault_open() -> bool {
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
            if let Some(hit) = items.into_iter().find(|i| i.user == user) {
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
            for hit in items.into_iter().filter(|i| i.user == user) {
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

/// The adapters that come with the browser: name, what Settings calls it, the script.
pub const APPS: [(&str, &str, &str); 2] = [
    ("rbw", "Bitwarden", include_str!("../shared/keepers/rbw.sh")),
    ("pass", "pass", include_str!("../shared/keepers/pass.sh")),
];

pub fn app_name(s: &store::Settings) -> String {
    APPS.iter()
        .find(|a| a.0 == s.password_app)
        .map(|a| a.1.to_string())
        .unwrap_or_else(|| {
            std::path::Path::new(&s.password_app)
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
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    Locked,
    Missing,
    Broken(String),
}

fn adapter(s: &store::Settings) -> Option<std::path::PathBuf> {
    if let Some((name, _, src)) = APPS.iter().find(|a| a.0 == s.password_app) {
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

/// PSL-safe site check (blocks `a.github.io` matching `b.github.io`, `a.co.uk` matching `b.co.uk`).
pub fn same_site(host: &str, uri: &str) -> bool {
    let page_url = format!("https://{host}/");
    crypto::same_site(&page_url, uri, 0, false)
}

// ---- direct Bitwarden / Vaultwarden async actions ----

pub fn bw_sign_in(
    _b: &mut Browser,
    server: String,
    email: String,
    password: String,
    two_factor: Option<(u8, String)>,
    ca_pem: String,
    cx: &mut Context<Browser>,
) {
    let task = cx.background_executor().spawn(async move {
        let tf_ref = two_factor.as_ref().map(|(p, t)| (*p, t.as_str()));
        bitwarden::login(&server, &email, &password, tf_ref, &ca_pem)
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| match r {
            Ok(bitwarden::LoginOutcome::Ok { count }) => {
                b.bw_two_factor.clear();
                b.settings.bitwarden_server = bitwarden::status().server;
                b.settings.bitwarden_email = bitwarden::status().email;
                b.save_soon(cx);
                b.note(&fill("Signed in to Bitwarden ({n} logins)", &[("n", &count.to_string())]), cx);
                cx.notify();
            }
            Ok(bitwarden::LoginOutcome::TwoFactorRequired { providers }) => {
                b.bw_two_factor = providers;
                b.note("Enter your two-factor code to finish signing in", cx);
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

pub fn bw_unlock(_b: &mut Browser, password: String, cx: &mut Context<Browser>) {
    let task = cx.background_executor().spawn(async move { bitwarden::unlock_cached(&password) });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| match r {
            Ok(count) => {
                b.note(&fill("Unlocked Bitwarden ({n} logins)", &[("n", &count.to_string())]), cx);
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
    b.bw_two_factor.clear();
    b.note("Signed out of Bitwarden", cx);
    cx.notify();
}

pub fn self_vault_unlock(_b: &mut Browser, password: String, cx: &mut Context<Browser>) {
    let task = cx.background_executor().spawn(async move { core_vault::unlock_master(&password) });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| match r {
            Ok(()) => {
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
    let task = cx.background_executor().spawn(async move { core_vault::set_master_password(current.as_deref(), &next) });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| match r {
            Ok(sym) => {
                if let Ok(e) = keyring::Entry::new(KEYRING_SERVICE, DEVICE_KEY_USER) {
                    let _ = e.set_password(&B64.encode(&*sym));
                }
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
    let Some(cmd) = adapter(&b.settings) else { return then(b, Err(Fail::Missing), cx) };
    let (url, host) = (url.to_string(), address::host(url));
    let task = cx.background_executor().spawn(async move {
        let out = run(&cmd, &["list", &url], None, std::time::Duration::from_secs(20))?;
        let all: Vec<Item> = serde_json::from_str(&out).map_err(|e| Fail::Broken(format!("its list didn't read: {e}")))?;
        Ok(all.into_iter().filter(|i| i.uris.iter().any(|u| same_site(&host, u))).collect())
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| then(b, r, cx));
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
    let Some(cmd) = adapter(&b.settings) else { return then(b, Err(Fail::Missing), cx) };
    let task = cx.background_executor().spawn(async move {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        run(&cmd, &a, input.as_deref(), std::time::Duration::from_secs(wait))
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| then(b, r, cx));
    })
    .detach();
}

pub fn check(b: &mut Browser, cx: &mut Context<Browser>) {
    let name = app_name(&b.settings);
    app_do(b, vec!["list".into(), "https://example.com/".into()], None, 20, cx, move |b, r, cx| match r {
        Ok(_) => b.note(&fill("{name} is connected and unlocked", &[("name", &name)]), cx),
        Err(Fail::Locked) => {
            let unlock: Act = Rc::new(|b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                app_do(b, vec!["unlock".into()], None, 300, cx, |b, r, cx| match r {
                    Ok(_) => check(b, cx),
                    Err(f) => say_fail(b, f, cx),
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

fn show_accounts(b: &Browser, id: u64, users: &[String], locked: Option<&str>) {
    let js = format!(
        "window.__searchAccounts && window.__searchAccounts({}, {})",
        serde_json::to_string(users).unwrap(),
        serde_json::to_string(&locked).unwrap()
    );
    forms_js(b, id, &js);
}

fn forms_js(b: &Browser, id: u64, js: &str) {
    if crate::native::NATIVE_FORMS {
        crate::native::run_in_forms(b, id, js);
    } else {
        crate::web::run_js(b, id, js);
    }
}

fn type_in(b: &Browser, id: u64, user: &str, pass: &str) {
    let js = format!("window.__searchFill && window.__searchFill({}, {})", serde_json::to_string(user).unwrap(), serde_json::to_string(pass).unwrap());
    forms_js(b, id, &js);
}

/// What the page's sign-in script says.
pub fn message(b: &mut Browser, id: u64, text: &str, cx: &mut Context<Browser>) {
    let Ok(m) = serde_json::from_str::<serde_json::Value>(text) else { return };
    let get = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let Some((url, host, private)) = b.tab(id).map(|t| (t.url.clone(), address::host(&t.url), t.private)) else { return };
    if host.is_empty() || !(url.starts_with("https://") || url.starts_with("http://")) {
        return;
    }
    let require_https = b.settings.vault_require_https;
    let keeper = keeper(&b.settings);
    match (get("kind").as_str(), keeper) {
        (_, Keeper::Extension) => {}
        ("sent", _) if !private => b.vault_pending = Some((id, host, get("user"), get("pass"))),
        ("focus", Keeper::Browser) => {
            if !ensure_self_vault_open() {
                show_accounts(b, id, &[], Some("Vault"));
                return;
            }
            let users: Vec<String> = core_vault::list_for_url(&url, require_https)
                .unwrap_or_default()
                .into_iter()
                .map(|i| i.user)
                .collect();
            show_accounts(b, id, &users, None);
        }
        ("fill", Keeper::Browser) => {
            let user = get("user");
            if ensure_self_vault_open() {
                if let Ok(items) = core_vault::list_for_url(&url, require_https) {
                    if let Some(hit) = items.into_iter().find(|i| i.user == user) {
                        if let Ok(sec) = core_vault::get_secret(&hit.id, Some(&url), require_https) {
                            type_in(b, id, &user, &sec.pass);
                            return;
                        }
                    }
                }
            }
            if !require_https || url.starts_with("https://") || matches!(host.as_str(), "localhost" | "127.0.0.1" | "[::1]") {
                if let Some(pass) = lookup(&host, &user) {
                    type_in(b, id, &user, &pass);
                }
            }
        }
        ("focus", Keeper::Bitwarden) => match bitwarden::list_for_url(&url, require_https) {
            Ok(items) => {
                let users: Vec<String> = items.iter().map(|i| i.user.clone()).collect();
                show_accounts(b, id, &users, None);
            }
            Err(_) => show_accounts(b, id, &[], Some("Bitwarden")),
        },
        ("fill", Keeper::Bitwarden) => {
            let user = get("user");
            if let Ok(items) = bitwarden::list_for_url(&url, require_https) {
                if let Some(hit) = items.into_iter().find(|i| i.user == user) {
                    if let Ok(sec) = bitwarden::get_secret(&hit.id, Some(&url), require_https) {
                        let now = b.tab(id).map(|t| t.url.clone()).unwrap_or_default();
                        if address::host(&now) == host {
                            type_in(b, id, &user, &sec.pass);
                        }
                    }
                }
            }
        }
        ("unlock", Keeper::Bitwarden) | ("unlock", Keeper::Browser) => {
            b.settings_section = "passwords".into();
            b.note("Open Settings › Passwords to unlock your vault", cx);
            cx.notify();
        }
        ("focus", Keeper::App) => app_list(b, &url, cx, move |b, r, cx| match r {
            Ok(items) => {
                let users: Vec<String> = items.iter().map(|i| i.user.clone().unwrap_or_default()).collect();
                b.vault_items.insert(id, items);
                show_accounts(b, id, &users, None);
            }
            Err(Fail::Locked) => {
                let name = app_name(&b.settings);
                show_accounts(b, id, &[], Some(&name));
            }
            Err(f) => say_fail(b, f, cx),
        }),
        ("fill", Keeper::App) => {
            let user = get("user");
            let Some(item) = b.vault_items.get(&id).and_then(|l| l.iter().find(|i| i.user.as_deref().unwrap_or("") == user)).cloned() else { return };
            if !item.uris.iter().any(|u| same_site(&host, u)) {
                return;
            }
            app_do(b, vec!["get".into(), item.id], None, 20, cx, move |b, r, cx| match r {
                Ok(pass) => {
                    let now = b.tab(id).map(|t| address::host(&t.url)).unwrap_or_default();
                    if now == host {
                        type_in(b, id, &user, pass.trim_end_matches(['\n', '\r']));
                    }
                }
                Err(f) => say_fail(b, f, cx),
            });
        }
        ("unlock", Keeper::App) => app_do(b, vec!["unlock".into()], None, 300, cx, move |b, r, cx| match r {
            Ok(_) => message(b, id, r#"{"kind":"focus"}"#, cx),
            Err(f) => say_fail(b, f, cx),
        }),
        _ => {}
    }
}

/// The page moved on after a sign-in was sent: that is when it is offered or auto-saved with Undo.
pub fn moved_on(b: &mut Browser, id: u64, cx: &mut Context<Browser>) {
    let Some((tab, host, user, pass)) = b.vault_pending.clone() else { return };
    if tab != id {
        return;
    }
    b.vault_pending = None;
    let who = if user.is_empty() { tr("this sign-in").to_string() } else { user.clone() };
    let site = host.trim_start_matches("www.").to_string();
    match keeper(&b.settings) {
        Keeper::Extension => {}
        Keeper::Browser => {
            if lookup(&host, &user).as_deref() == Some(pass.as_str()) {
                return;
            }
            if b.settings.password_saving == "ask" {
                let save: Act = Rc::new(move |b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                    let ok = keep(&host, &user, &pass);
                    b.note(if ok { "Saved to your vault" } else { "The keyring didn't take it" }, cx);
                });
                b.offer(&fill("Save the password for {who} on {site}?", &[("who", &who), ("site", &site)]), Some(("Save", save)), cx);
                return;
            }
            let old = lookup(&host, &user);
            if !keep(&host, &user, &pass) {
                return b.note("The keyring didn't take it", cx);
            }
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
            });
            b.offer_for(&told, Some(("Undo", undo)), Some(8000), cx);
        }
        Keeper::Bitwarden => {
            if !bitwarden::status().unlocked {
                return;
            }
            let url = format!("https://{host}/");
            let existing = bitwarden::list_for_url(&url, false)
                .ok()
                .and_then(|l| l.into_iter().find(|i| i.user == user));
            if let Some(ex) = &existing {
                if bitwarden::get_secret(&ex.id, None, false).map(|s| s.pass.as_str() == pass.as_str()).unwrap_or(false) {
                    return;
                }
            }
            let entry = core_vault::VaultEntry {
                id: existing.as_ref().map(|e| e.id.clone()).unwrap_or_default(),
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
                            Ok(_) => b.note(&fill("Saved to {name}", &[("name", "Bitwarden")]), cx),
                            Err(err) => b.note(&format!("Bitwarden: {err}"), cx),
                        });
                    })
                    .detach();
                });
                b.offer(&text, Some((verb, save)), cx);
                return;
            }
            // Auto-save to Bitwarden with full Undo support via delete_cipher / save_cipher!
            let task = cx.background_executor().spawn(async move { bitwarden::save_cipher(entry) });
            cx.spawn(async move |this, cx| {
                let r = task.await;
                let _ = this.update(cx, |b, cx| match r {
                    Ok((saved_id, prev)) => {
                        let told = fill("Saved the password for {who} on {site}", &[("who", &who), ("site", &site)]);
                        let undo: Act = Rc::new(move |_b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                            let (sid, old) = (saved_id.clone(), prev.clone());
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
                                    Ok(true) => b.note(&fill("Put back the old password for {who} on {site}", &[("who", &who2), ("site", &site2)]), cx),
                                    Ok(false) => b.note(&fill("Removed the password for {who} on {site}", &[("who", &who2), ("site", &site2)]), cx),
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
            let url = format!("https://{host}/");
            app_list(b, &url.clone(), cx, move |b, r, cx| {
                let Ok(items) = r else { return };
                let same = items.into_iter().find(|i| i.user.as_deref().unwrap_or("") == user);
                let typed = pass.clone();
                let name = app_name(&b.settings);
                let ask = move |b: &mut Browser, id: Option<String>, cx: &mut Context<Browser>| {
                    let (verb, text) = if id.is_some() {
                        ("Update", fill("Update the password for {who} on {site} in {name}?", &[("who", &who), ("site", &site), ("name", &name)]))
                    } else {
                        ("Save", fill("Save the password for {who} on {site} to {name}?", &[("who", &who), ("site", &site), ("name", &name)]))
                    };
                    let save: Act = Rc::new(move |b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
                        let mut args = vec!["save".to_string(), url.clone(), user.clone()];
                        args.extend(id.clone());
                        let name = app_name(&b.settings);
                        app_do(b, args, Some(pass.clone()), 60, cx, move |b, r, cx| match r {
                            Ok(_) => b.note(&fill("Saved to {name}", &[("name", &name)]), cx),
                            Err(f) => say_fail(b, f, cx),
                        });
                    });
                    b.offer(&text, Some((verb, save)), cx);
                };
                match same {
                    Some(item) => {
                        let item_id = item.id.clone();
                        app_do(b, vec!["get".into(), item.id], None, 20, cx, move |b, r, cx| {
                            if let Ok(old) = r {
                                if old.trim_end_matches(['\n', '\r']) != typed {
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

/// Copies a secret string; clipboard clears it after `vault_clipboard_seconds`.
pub fn copy_secret(b: &mut Browser, secret: String, cx: &mut Context<Browser>) {
    let secs = b.settings.vault_clipboard_seconds.clamp(15, 60);
    cx.write_to_clipboard(ClipboardItem::new_string(secret.clone()));
    b.note(&fill("Copied. The clipboard forgets it in {n} seconds.", &[("n", &secs.to_string())]), cx);
    b.link.later(std::time::Duration::from_secs(secs as u64), move |_, _, cx| {
        if cx.read_from_clipboard().and_then(|c| c.text()).as_deref() == Some(secret.as_str()) {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    });
}

/// Copies a saved password by host + user; the clipboard forgets it after `vault_clipboard_seconds`.
pub fn copy(b: &mut Browser, host: &str, user: &str, cx: &mut Context<Browser>) {
    let Some(p) = lookup(host, user) else { return };
    copy_secret(b, p, cx);
}

#[cfg(test)]
mod tests {
    use super::{run, same_site, Fail};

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
