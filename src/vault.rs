// Passwords in the OS's own store (macOS Keychain, Windows Credential
// Manager, the Secret Service on Linux), as Search keeps them in the
// keychain. Only `passwords.json` (site and account name, never the
// password) is ours, so the lists can be drawn without unlocking anything.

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

/// What the page's sign-in script says.
pub fn message(b: &mut Browser, id: u64, text: &str, _cx: &mut Context<Browser>) {
    let Ok(m) = serde_json::from_str::<serde_json::Value>(text) else { return };
    let get = |k: &str| m.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let Some((host, private)) = b.tab(id).map(|t| (address::host(&t.url), t.private)) else { return };
    if host.is_empty() {
        return;
    }
    match get("kind").as_str() {
        "sent" if !private => b.vault_pending = Some((id, host, get("user"), get("pass"))),
        "focus" => {
            let users: Vec<String> = accounts().into_iter().filter(|a| a.host == host).map(|a| a.user).collect();
            let js = format!("window.__searchAccounts && window.__searchAccounts({})", serde_json::to_string(&users).unwrap());
            crate::web::run_js(b, id, &js);
        }
        "fill" => {
            let user = get("user");
            if let Some(pass) = lookup(&host, &user) {
                let js = format!(
                    "window.__searchFill && window.__searchFill({}, {})",
                    serde_json::to_string(&user).unwrap(),
                    serde_json::to_string(&pass).unwrap()
                );
                crate::web::run_js(b, id, &js);
            }
        }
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
    if lookup(&host, &user).as_deref() == Some(pass.as_str()) {
        return;
    }
    let who = if user.is_empty() { "this sign-in".to_string() } else { user.clone() };
    let text = format!("Save the password for {who} on {}?", host.trim_start_matches("www."));
    let save: Act = Rc::new(move |b: &mut Browser, _: &mut Window, cx: &mut Context<Browser>| {
        let ok = keep(&host, &user, &pass);
        b.note(if ok { "Saved to your keyring" } else { "The keyring didn't take it" }, cx);
    });
    b.offer(&text, Some(("Save", save)), cx);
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
