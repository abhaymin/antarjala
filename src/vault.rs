// Passwords in the OS's own store (macOS Keychain, Windows Credential
// Manager, the Secret Service on Linux), as Search keeps them in the
// keychain. Only `passwords.json` (site and account name, never the
// password) is ours, so the lists can be drawn without unlocking anything.

use crate::lang::{fill, tr};
use crate::address;
use crate::browser::{Act, Browser};
use crate::store;
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::rc::Rc;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Account {
    pub host: String,
    pub user: String,
}

pub fn accounts() -> Vec<Account> {
    store::load("passwords.json")
}

/// One keyring item per site and account, in the OS's own store.
fn entry(host: &str, user: &str) -> Option<keyring::Entry> {
    keyring::Entry::new("Search (search-rs)", &format!("{user}@{host}")).ok()
}

pub fn keep(host: &str, user: &str, pass: &str) -> bool {
    let ok = entry(host, user).map_or(false, |e| e.set_password(pass).is_ok());
    if ok {
        let mut list = accounts();
        if !list.iter().any(|a| a.host == host && a.user == user) {
            list.push(Account { host: host.into(), user: user.into() });
            store::save("passwords.json", &list);
        }
    }
    ok
}

pub fn lookup(host: &str, user: &str) -> Option<String> {
    entry(host, user)?.get_password().ok()
}

pub fn forget(host: &str, user: &str) {
    if let Some(e) = entry(host, user) {
        let _ = e.delete_credential();
    }
    let mut list = accounts();
    list.retain(|a| !(a.host == host && a.user == user));
    store::save("passwords.json", &list);
}

// ---- who keeps them ----

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Keeper {
    /// The browser's own store.
    Browser,
    /// A password manager's app, through its adapter (SPEC.md, "Password managers").
    App,
    /// A password manager's extension: the browser offers nothing and fills nothing itself.
    Extension,
}

pub fn keeper(s: &store::Settings) -> Keeper {
    match s.passwords.as_str() {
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

/// What Settings and the offers call the chosen app.
pub fn app_name(s: &store::Settings) -> String {
    APPS.iter()
        .find(|a| a.0 == s.password_app)
        .map(|a| a.1.to_string())
        .unwrap_or_else(|| std::path::Path::new(&s.password_app).file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or("your password manager".into()))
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

/// The adapter to run: ours, written out where the browser keeps its files (and put back if
/// anything changed it), or the full path of your own.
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

/// Runs the adapter: arguments as they are (never through a shell), a secret only on stdin.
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

/// Whether a sign-in saved for `uri` belongs on a page at `host`: the same host, or one of them
/// under the other (a sign-in kept for example.com on login.example.com, and the other way).
// ponytail: no public-suffix list, so example.co.uk and other.co.uk never match but a sign-in kept
// for a whole shared host (github.io) would show on its sites; add the list if that bites.
pub fn same_site(host: &str, uri: &str) -> bool {
    let h = host.trim_start_matches("www.");
    let u = address::host(uri);
    let u = u.trim_start_matches("www.");
    if h.is_empty() || u.is_empty() {
        return false;
    }
    let under = |a: &str, b: &str| b.contains('.') && a.ends_with(&format!(".{b}"));
    h == u || under(h, u) || under(u, h)
}

/// An app's sign-ins for a page, read off the main thread; `then` gets them on it.
fn app_list(b: &mut Browser, url: &str, cx: &mut Context<Browser>, then: impl FnOnce(&mut Browser, Result<Vec<Item>, Fail>, &mut Context<Browser>) + 'static) {
    let Some(cmd) = adapter(&b.settings) else { return then(b, Err(Fail::Missing), cx) };
    let (url, host) = (url.to_string(), address::host(url));
    let task = cx.background_executor().spawn(async move {
        let out = run(&cmd, &["list", &url], None, std::time::Duration::from_secs(20))?;
        let all: Vec<Item> = serde_json::from_str(&out).map_err(|e| Fail::Broken(format!("its list didn't read: {e}")))?;
        // The adapter may list more than the site; only this site's are kept.
        Ok(all.into_iter().filter(|i| i.uris.iter().any(|u| same_site(&host, u))).collect())
    });
    cx.spawn(async move |this, cx| {
        let r = task.await;
        let _ = this.update(cx, |b, cx| then(b, r, cx));
    })
    .detach();
}

/// Runs one adapter verb off the main thread; `then` gets the answer on it.
fn app_do(b: &mut Browser, args: Vec<String>, input: Option<String>, wait: u64, cx: &mut Context<Browser>, then: impl FnOnce(&mut Browser, Result<String, Fail>, &mut Context<Browser>) + 'static) {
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

/// Settings › Passwords › Check: whether the app answers, and is unlocked.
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

/// The menu under a sign-in field: the accounts, or a way to unlock the app.
fn show_accounts(b: &Browser, id: u64, users: &[String], locked: Option<&str>) {
    let js = format!(
        "window.__searchAccounts && window.__searchAccounts({}, {})",
        serde_json::to_string(users).unwrap(),
        serde_json::to_string(&locked).unwrap()
    );
    forms_js(b, id, &js);
}

/// A script for the sign-in script's own world (Linux), or the page's where there are no worlds.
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
    let keeper = keeper(&b.settings);
    match (get("kind").as_str(), keeper) {
        (_, Keeper::Extension) => {}
        ("sent", _) if !private => b.vault_pending = Some((id, host, get("user"), get("pass"))),
        ("focus", Keeper::Browser) => {
            let users: Vec<String> = accounts().into_iter().filter(|a| a.host == host).map(|a| a.user).collect();
            show_accounts(b, id, &users, None);
        }
        ("fill", Keeper::Browser) => {
            let user = get("user");
            if let Some(pass) = lookup(&host, &user) {
                type_in(b, id, &user, &pass);
            }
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
            // The page may have moved on since the list: only fill where the sign-in belongs.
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
            // Unlocked in the app's own prompt: list again for the field still open.
            Ok(_) => message(b, id, r#"{"kind":"focus"}"#, cx),
            Err(f) => say_fail(b, f, cx),
        }),
        _ => {}
    }
}

/// The page moved on after a sign-in was sent: that is when it is offered.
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
                    b.note(if ok { "Saved to your keyring" } else { "The keyring didn't take it" }, cx);
                });
                b.offer(&fill("Save the password for {who} on {site}?", &[("who", &who), ("site", &site)]), Some(("Save", save)), cx);
                return;
            }
            // Held by default: saved now, and Undo puts back what was there before.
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
        Keeper::App => {
            let url = format!("https://{host}/");
            app_list(b, &url.clone(), cx, move |b, r, cx| {
                let Ok(items) = r else { return };
                let same = items.into_iter().find(|i| i.user.as_deref().unwrap_or("") == user);
                let typed = pass.clone();
                let name = app_name(&b.settings);
                let ask = move |b: &mut Browser, id: Option<String>, cx: &mut Context<Browser>| {
                    let (verb, text) = if id.is_some() { ("Update", fill("Update the password for {who} on {site} in {name}?", &[("who", &who), ("site", &site), ("name", &name)])) } else { ("Save", fill("Save the password for {who} on {site} to {name}?", &[("who", &who), ("site", &site), ("name", &name)])) };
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
                    // Already kept: offered only if the password changed.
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

/// Copies a saved password; the clipboard forgets it after 30 seconds.
pub fn copy(b: &mut Browser, host: &str, user: &str, cx: &mut Context<Browser>) {
    let Some(p) = lookup(host, user) else { return };
    cx.write_to_clipboard(ClipboardItem::new_string(p.clone()));
    b.note("Copied. The clipboard forgets it in 30 seconds.", cx);
    b.link.later(std::time::Duration::from_secs(30), move |_, _, cx| {
        if cx.read_from_clipboard().and_then(|c| c.text()).as_deref() == Some(p.as_str()) {
            cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
        }
    });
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
