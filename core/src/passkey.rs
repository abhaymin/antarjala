// Passkeys kept in Bitwarden: what a site's navigator.credentials asks (shared/passkeys.js), checked,
// put to the person, and answered. Every rule and every key is here; a browser only draws the card.
//
// The page is not believed about who it is: `url` is the address the engine last committed for the tab,
// and the origin and the site id in what is signed come from it alone.

use crate::bitwarden;
use crate::crypto;
use crate::store;
use crate::vault::{self as self_vault, Passkey, VaultEntry, VaultUri};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine as _};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

/// Why a page is refused: the DOMException's name, and what it says.
type No = (&'static str, String);

fn no<T>(name: &'static str, why: &str) -> Result<T, No> {
    Err((name, why.into()))
}

fn unb64(v: &Value) -> Option<Vec<u8>> {
    B64.decode(v.as_str()?.trim_end_matches('=')).ok()
}

/// The page's origin and host, if passkeys may be used there: https, or this computer by name.
fn origin(url: &str) -> Result<(String, String), No> {
    let bad = || ("SecurityError", "Passkeys need a secure page.".to_string());
    let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
    let scheme = scheme.to_ascii_lowercase();
    let place = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let place = place.rsplit('@').next().unwrap_or("").to_ascii_lowercase();
    let host = place.split(':').next().unwrap_or("").to_string();
    let here = host == "localhost" || host.ends_with(".localhost");
    let ip = place.starts_with('[') || host.parse::<std::net::IpAddr>().is_ok();
    if host.is_empty() || ip || !(scheme == "https" || (scheme == "http" && here)) {
        return Err(bad());
    }
    Ok((format!("{scheme}://{place}"), host))
}

/// The origin of an address the engine gave, where passkeys may be used: an answer is for that page alone.
pub fn page_origin(url: &str) -> Option<String> {
    origin(url).ok().map(|o| o.0)
}

/// A code nobody can guess, for the page to say back.
pub fn code() -> String {
    bitwarden::new_uuid()
}

/// The site a passkey is for: the page's host, or a domain above it that is still the same site's own.
fn site(host: &str, asked: &Value) -> Result<String, No> {
    let rp = match asked.as_str() {
        None => return Ok(host.to_string()),
        Some(s) => s.to_ascii_lowercase(),
    };
    let own = crypto::registrable_domain(host);
    let above = host.ends_with(&format!(".{rp}")) && rp.contains('.') && (rp == own || rp.ends_with(&format!(".{own}")));
    if !rp.is_empty() && (rp == host || above) {
        return Ok(rp);
    }
    no("SecurityError", "The passkey's site is not this page's.")
}

/// A name a page gave, to be shown: one line, no hidden or turned-round characters, not too long.
fn shown(s: &str) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let s: String = s.chars().filter(|c| !hidden(*c)).collect();
    let s = s.trim();
    if s.chars().count() > 64 { s.chars().take(63).chain(['…']).collect() } else { s.to_string() }
}

struct Asked {
    create: bool,
    origin: String,
    rp: String,
    challenge: String,
    /// The passkeys it names: to sign in with one of, or not to make again.
    listed: Vec<Vec<u8>>,
    verify: bool,
    /// The person has said their yes is enough (see `Trust`).
    free: bool,
}

impl Asked {
    /// Whether the master password is still wanted. A login marked for it in Bitwarden always wants it.
    fn wants(&self, reprompt: bool, verified: bool) -> bool {
        (self.verify && !self.free || reprompt) && !verified
    }

    /// What the site is told: that it was checked to be the person.
    fn checked(&self, verified: bool) -> bool {
        verified || (self.verify && self.free)
    }
}

/// Settings › Passwords › "Ask for the master password for passkeys", off: the person's yes on the card
/// is enough, also for a site that wants to be sure, and `key` (the system's keyring held it) opens a
/// locked vault for the passkey alone.
#[derive(Default)]
pub struct Trust {
    pub free: bool,
    pub key: Option<Zeroizing<Vec<u8>>>,
}

fn asked(kind: &str, url: &str, o: &Value) -> Result<Asked, No> {
    let (origin, host) = origin(url)?;
    let create = match kind {
        "create" => true,
        "get" => false,
        _ => return no("NotSupportedError", "Unknown request."),
    };
    let rp = site(&host, if create { &o["rp"]["id"] } else { &o["rpId"] })?;
    let challenge = unb64(&o["challenge"]).filter(|c| !c.is_empty() && c.len() <= 4096);
    let Some(challenge) = challenge else { return no("TypeError", "No challenge.") };
    let list = &o[if create { "excludeCredentials" } else { "allowCredentials" }];
    let listed: Vec<Vec<u8>> = list.as_array().into_iter().flatten().filter_map(|c| unb64(&c["id"])).collect();
    // A list that couldn't be read must not turn into "any passkey".
    if !create && listed.is_empty() && list.as_array().is_some_and(|l| !l.is_empty()) {
        return no("NotAllowedError", "None of these passkeys can be used here.");
    }
    if create {
        if !unb64(&o["user"]["id"]).is_some_and(|h| (1..=64).contains(&h.len())) {
            return no("TypeError", "The account's id must be 1 to 64 bytes.");
        }
        let algs = o["pubKeyCredParams"].as_array().cloned().unwrap_or_default();
        if !algs.is_empty() && !algs.iter().any(|a| a["alg"] == -7) {
            return no("NotSupportedError", "The site doesn't take ES256 passkeys.");
        }
    }
    let how = if create { &o["authenticatorSelection"]["userVerification"] } else { &o["userVerification"] };
    Ok(Asked { create, origin, rp, challenge: B64.encode(challenge), listed, verify: how == "required", free: false })
}

/// The passkeys that answer a sign-in, each with whether its login asks for the master password again.
fn matching(a: &Asked, entries: &[VaultEntry]) -> Vec<(Passkey, String, bool)> {
    let mut out = vec![];
    for e in entries {
        for p in e.passkeys.iter().filter(|p| p.rp == a.rp) {
            if if a.listed.is_empty() { p.discoverable } else { a.listed.contains(&p.id) } {
                out.push((p.clone(), if p.user.is_empty() { e.user.clone() } else { p.user.clone() }, e.reprompt));
            }
        }
    }
    out
}

/// Where a new passkey goes: over the one it replaces (same site, same account), else into the login
/// for this account that has none yet, else a login of its own. Never into an organization's login.
fn target<'a>(a: &Asked, o: &Value, entries: &'a [VaultEntry]) -> Option<(&'a VaultEntry, bool)> {
    let handle = unb64(&o["user"]["id"]).unwrap_or_default();
    let user = o["user"]["name"].as_str().unwrap_or("").to_lowercase();
    let mine = || entries.iter().filter(|e| e.org_id.is_none());
    if let Some(e) = mine().find(|e| e.passkeys.iter().any(|p| p.rp == a.rp && p.handle == handle)) {
        return Some((e, true));
    }
    let page = format!("https://{}/", a.rp);
    mine()
        .find(|e| {
            e.passkeys.is_empty() && !user.is_empty() && e.user.to_lowercase() == user
                && e.uris.iter().any(|u| crypto::same_site(&page, &u.uri, u.match_mode, false))
        })
        .map(|e| (e, false))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Store {
    Bitwarden,
    SelfVault,
}

impl Store {
    fn current() -> Self {
        if store::load_settings().passwords == "bitwarden" {
            Store::Bitwarden
        } else {
            Store::SelfVault
        }
    }
}

/// What to put to the person: {text, with, password, choices: [{id, label}], fail}. With no choices there
/// is only Close, and the page hears `fail`. Or {error: {name, message}}, for the page at once.
pub fn ask(kind: &str, url: &str, o: &Value, t: &Trust) -> Value {
    ask_in(Store::current(), kind, url, o, t)
}

/// For the list under a sign-in field: whether the vault has a passkey this request takes. A locked one may.
pub fn listed(url: &str, o: &Value) -> bool {
    let Ok(a) = asked("get", url, o) else { return false };
    match Store::current() {
        Store::Bitwarden => bitwarden::status().connected && bitwarden::peek(|all, _| !matching(&a, all).is_empty()).unwrap_or(true),
        Store::SelfVault => self_vault::peek(|all, _| !matching(&a, all).is_empty()).unwrap_or_else(|_| self_vault::has_file()),
    }
}

fn ask_in(which: Store, kind: &str, url: &str, o: &Value, t: &Trust) -> Value {
    let a = asked(kind, url, o).map(|a| Asked { free: t.free, ..a });
    match (a, which) {
        (Err((name, why)), _) => json!({ "error": { "name": name, "message": why } }),
        (Ok(a), Store::Bitwarden) => bitwarden::lend(t.key.as_deref().map(|k| &k[..]), || card(which, &a, o))
            .unwrap_or_else(|(name, why)| json!({ "error": { "name": name, "message": why } })),
        (Ok(a), Store::SelfVault) => card(which, &a, o).unwrap_or_else(|(name, why)| json!({ "error": { "name": name, "message": why } })),
    }
}

/// `who` left out is the site, for an account without a name.
fn say(a: &Asked, text: &str, who: &str, password: bool, choices: Value, fail: &str) -> Value {
    let who = if who.is_empty() { &a.rp } else { who };
    json!({ "text": text, "with": { "site": a.rp, "who": who }, "password": password, "choices": choices, "fail": fail })
}

fn go(label: &str) -> Value {
    json!([{ "id": "", "label": label }])
}

fn card(which: Store, a: &Asked, o: &Value) -> Result<Value, No> {
    if which == Store::SelfVault {
        let seen = self_vault::peek(|all, verified| question_for(which, a, o, all, verified));
        // A vault that opens with the device's key alone has no master password to ask for.
        let master = self_vault::has_master();
        return Ok(match seen {
            Ok(q) if master || q["password"] != true => q,
            Ok(_) => say(a, "{site} wants to be sure it's you, and your vault has no master password. Change this in Settings › Passwords.", "", false, json!([]), "NotAllowedError"),
            Err(_) if master => say(a, "Vault is locked. Enter your master password to use a passkey on {site}.", "", true, go("Continue"), "NotAllowedError"),
            Err(_) => say(a, if self_vault::has_file() { self_vault::CLOSED } else { "The keyring didn't take it" }, "", false, json!([]), "NotAllowedError"),
        });
    }
    const LOCKED: &str = "Bitwarden is locked. Enter your master password to use a passkey on {site}.";
    if !bitwarden::status().connected {
        return Ok(say(a, "Sign in to Bitwarden in Settings › Passwords to use a passkey on {site}.", "", false, json!([]), "NotAllowedError"));
    }
    // One made on another device since the last sync, or one that counts its uses: as the server has it now.
    if !a.create {
        let stale = bitwarden::peek(|all, _| { let m = matching(a, all); m.is_empty() || m.iter().any(|x| x.0.counter > 0) });
        if stale == Ok(true) {
            let _ = bitwarden::sync();
        }
    }
    let seen = bitwarden::peek(|all, verified| question_for(which, a, o, all, verified));
    Ok(seen.unwrap_or_else(|_| say(a, LOCKED, "", true, go("Continue"), "NotAllowedError")))
}

/// With the vault open: what is asked of the person, given its logins and whether they just proved it is them.
#[cfg(test)]
fn question(a: &Asked, o: &Value, all: &[VaultEntry], verified: bool) -> Value {
    question_for(Store::Bitwarden, a, o, all, verified)
}

fn question_for(which: Store, a: &Asked, o: &Value, all: &[VaultEntry], verified: bool) -> Value {
    let needs = |reprompt: bool| a.wants(reprompt, verified);
    let check = || {
        let msg = if which == Store::Bitwarden {
            "{site} wants to be sure it's you. Enter your Bitwarden master password."
        } else {
            "{site} wants to be sure it's you. Enter your vault master password."
        };
        say(a, msg, "", true, go("Continue"), "NotAllowedError")
    };
    if !a.create {
        let found = matching(a, all);
        if found.is_empty() {
            let msg = if which == Store::Bitwarden {
                "There is no passkey for {site} in Bitwarden."
            } else {
                "There is no passkey for {site} in your vault."
            };
            return say(a, msg, "", false, json!([]), "NotAllowedError");
        }
        if needs(found.iter().any(|f| f.2)) {
            return check();
        }
        if let [(p, user, _)] = &found[..] {
            return say(a, "Sign in to {site} as {who} with your passkey?", &shown(user), false, json!([{ "id": B64.encode(&p.id), "label": "Sign in" }]), "NotAllowedError");
        }
        let choices: Vec<Value> = found.iter().map(|(p, user, _)| json!({ "id": B64.encode(&p.id), "label": if user.is_empty() { a.rp.clone() } else { shown(user) } })).collect();
        return say(a, "Choose a passkey for {site}", "", false, json!(choices), "NotAllowedError");
    }
    let name = |k: &str| shown(o["user"][k].as_str().unwrap_or(""));
    let who = if name("name").is_empty() { name("displayName") } else { name("name") };
    if all.iter().any(|e| e.passkeys.iter().any(|p| p.rp == a.rp && a.listed.contains(&p.id))) {
        let msg = if which == Store::Bitwarden {
            "Bitwarden already has a passkey for this account on {site}."
        } else {
            "Your vault already has a passkey for this account on {site}."
        };
        return say(a, msg, "", false, json!([]), "InvalidStateError");
    }
    let to = target(a, o, all);
    if needs(to.is_some_and(|t| t.0.reprompt)) {
        return check();
    }
    match (which, to) {
        (Store::Bitwarden, Some((_, true))) => say(a, "Replace the passkey for {who} on {site} in Bitwarden?", &who, false, go("Replace"), "NotAllowedError"),
        (Store::Bitwarden, _) => say(a, "Save a passkey for {who} on {site} to Bitwarden?", &who, false, go("Save"), "NotAllowedError"),
        (Store::SelfVault, Some((_, true))) => say(a, "Replace the passkey for {who} on {site} in your vault?", &who, false, go("Replace"), "NotAllowedError"),
        (Store::SelfVault, _) => say(a, "Save a passkey for {who} on {site} to your vault?", &who, false, go("Save"), "NotAllowedError"),
    }
}

/// The person said yes: makes and saves the passkey, or signs with the chosen one. Everything is checked
/// again. {ok: the credential, as its toJSON() writes it} or {error}.
pub fn answer(kind: &str, url: &str, o: &Value, choice: &str, t: &Trust) -> Value {
    answer_in(Store::current(), kind, url, o, choice, t)
}

fn answer_in(which: Store, kind: &str, url: &str, o: &Value, choice: &str, t: &Trust) -> Value {
    let a = asked(kind, url, o).map(|a| Asked { free: t.free, ..a });
    let said = match (a, which) {
        (Err(e), _) => Err(e),
        (Ok(a), Store::Bitwarden) => bitwarden::lend(t.key.as_deref().map(|k| &k[..]), || if a.create { create(which, &a, o) } else { get(which, &a, choice) }),
        (Ok(a), Store::SelfVault) => if a.create { create(which, &a, o) } else { get(which, &a, choice) },
    };
    said.map_or_else(|(name, why)| json!({ "error": { "name": name, "message": why } }), |c| json!({ "ok": c }))
}

fn failed(why: impl ToString) -> No {
    ("NotAllowedError", why.to_string())
}

fn client_data(a: &Asked) -> Vec<u8> {
    // In the order the standard writes them, which some sites compare as text.
    let q = |s: &str| Value::from(s).to_string();
    let kind = if a.create { "webauthn.create" } else { "webauthn.get" };
    format!(r#"{{"type":"{kind}","challenge":{},"origin":{},"crossOrigin":false}}"#, q(&a.challenge), q(&a.origin)).into_bytes()
}

/// Present, backed up (it lives in a synced vault), and checked if the master password was just given.
fn auth_data(rp: &str, verified: bool, counter: u32, made: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut d = Sha256::digest(rp.as_bytes()).to_vec();
    d.push(0x01 | 0x08 | 0x10 | if verified { 0x04 } else { 0 } | if made.is_some() { 0x40 } else { 0 });
    d.extend(counter.to_be_bytes());
    if let Some((id, point)) = made {
        d.extend([0u8; 16]); // Which make of authenticator: not said.
        d.extend((id.len() as u16).to_be_bytes());
        d.extend(id);
        // The key as COSE writes it: {1: 2, 3: -7, -1: 1, -2: x, -3: y}.
        d.extend([0xa5, 0x01, 0x02, 0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20]);
        d.extend(&point[1..33]);
        d.extend([0x22, 0x58, 0x20]);
        d.extend(&point[33..65]);
    }
    d
}

/// {fmt: "none", attStmt: {}, authData}, as CBOR.
fn attestation(auth: &[u8]) -> Vec<u8> {
    let mut o = vec![0xa3, 0x63];
    o.extend(b"fmt\x64none\x67attStmt\xa0\x68authData");
    if auth.len() < 256 {
        o.extend([0x58, auth.len() as u8]);
    } else {
        o.push(0x59);
        o.extend((auth.len() as u16).to_be_bytes());
    }
    o.extend(auth);
    o
}

fn create(which: Store, a: &Asked, o: &Value) -> Result<Value, No> {
    let rng = SystemRandom::new();
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).map_err(failed)?;
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, key.as_ref(), &rng).map_err(failed)?;
    let point = pair.public_key().as_ref().to_vec();
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let how = &o["authenticatorSelection"];
    let discoverable = match how["residentKey"].as_str() {
        Some(r) => r != "discouraged",
        None => how["requireResidentKey"] == true,
    };
    let stored_id = bitwarden::new_uuid();
    let p = Passkey {
        id: stored_bytes(&stored_id).ok_or_else(|| failed("no id"))?,
        stored_id,
        rp: a.rp.clone(),
        rp_name: text(&o["rp"]["name"]),
        handle: unb64(&o["user"]["id"]).unwrap_or_default(),
        user: text(&o["user"]["name"]),
        display: text(&o["user"]["displayName"]),
        key: Zeroizing::new(key.as_ref().to_vec()),
        counter: 0,
        discoverable,
    };
    let own = a.origin.rsplit("//").next().unwrap_or("").split(':').next() == Some(a.rp.as_str());
    let mut entry = VaultEntry {
        name: a.rp.clone(),
        uris: vec![VaultUri { uri: if own { format!("{}/", a.origin) } else { format!("https://{}/", a.rp) }, match_mode: 0 }],
        user: p.user.clone(),
        ..Default::default()
    };
    let check = |all: &[VaultEntry], verified: bool| -> Result<bool, No> {
        if all.iter().any(|e| e.passkeys.iter().any(|p| p.rp == a.rp && a.listed.contains(&p.id))) {
            return no("InvalidStateError", "There is a passkey for this account already.");
        }
        let to = target(a, o, all);
        if a.wants(to.is_some_and(|t| t.0.reprompt), verified) {
            return no("NotAllowedError", "The master password was not given.");
        }
        if let Some((e, _)) = to {
            entry.id = e.id.clone();
            if !e.user.is_empty() {
                entry.user.clear(); // the login keeps the name it has
            }
        }
        Ok(verified)
    };
    let verified = match which {
        Store::Bitwarden => bitwarden::peek(check).map_err(failed)??,
        Store::SelfVault => self_vault::peek(check).map_err(failed)??,
    };
    match which {
        Store::Bitwarden => bitwarden::save_passkey(entry, &p).map_err(failed)?,
        Store::SelfVault => {
            self_vault::save_passkey(entry, &p).map_err(failed)?;
        }
    };
    let auth = auth_data(&a.rp, a.checked(verified), 0, Some((&p.id, &point)));
    // The public key as SubjectPublicKeyInfo: a fixed start for P-256, then the point.
    let mut spki = vec![0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00];
    spki.extend(&point);
    let ext = if o["extensions"]["credProps"] == true { json!({ "credProps": { "rk": discoverable } }) } else { json!({}) };
    Ok(json!({
        "id": B64.encode(&p.id), "rawId": B64.encode(&p.id), "type": "public-key", "authenticatorAttachment": "platform",
        "clientExtensionResults": ext,
        "response": {
            "clientDataJSON": B64.encode(client_data(a)), "attestationObject": B64.encode(attestation(&auth)),
            "authenticatorData": B64.encode(&auth), "publicKey": B64.encode(&spki), "publicKeyAlgorithm": -7, "transports": ["internal"],
        },
    }))
}

/// The passkey chosen and its login, if it may be used now.
fn chosen(a: &Asked, choice: &str, all: &[VaultEntry], verified: bool) -> Result<(Passkey, VaultEntry), No> {
    let gone = || failed("That passkey is gone.");
    let (p, _, reprompt) = matching(a, all).into_iter().find(|m| B64.encode(&m.0.id) == choice).ok_or_else(gone)?;
    if a.wants(reprompt, verified) {
        return no("NotAllowedError", "The master password was not given.");
    }
    let item = all.iter().find(|e| e.passkeys.iter().any(|x| x.id == p.id)).cloned().ok_or_else(gone)?;
    Ok((p, item))
}

fn get(which: Store, a: &Asked, choice: &str) -> Result<Value, No> {
    let pick = |all: &[VaultEntry], verified: bool| chosen(a, choice, all, verified).map(|(p, e)| (p, e, verified));
    let (mut p, item, verified) = match which {
        Store::Bitwarden => bitwarden::peek(pick).map_err(failed)??,
        Store::SelfVault => self_vault::peek(pick).map_err(failed)??,
    };
    // One that counts its uses (made elsewhere) counts this one, on the server first. Ours don't count.
    if p.counter > 0 {
        p.counter = p.counter.checked_add(1).ok_or_else(|| failed("The passkey can't be used any more."))?;
        match which {
            Store::Bitwarden => bitwarden::save_passkey(VaultEntry { pass: String::new(), user: String::new(), ..item }, &p).map_err(failed)?,
            Store::SelfVault => {
                self_vault::save_passkey(VaultEntry { pass: String::new(), user: String::new(), ..item }, &p).map_err(failed)?;
            }
        };
    }
    let (auth, client) = (auth_data(&a.rp, a.checked(verified), p.counter, None), client_data(a));
    let signature = sign(&p.key, &[&auth[..], &Sha256::digest(&client)[..]].concat()).map_err(failed)?;
    Ok(json!({
        "id": B64.encode(&p.id), "rawId": B64.encode(&p.id), "type": "public-key", "authenticatorAttachment": "platform",
        "clientExtensionResults": {},
        "response": {
            "clientDataJSON": B64.encode(client), "authenticatorData": B64.encode(auth), "signature": B64.encode(signature),
            "userHandle": if p.handle.is_empty() { Value::Null } else { json!(B64.encode(&p.handle)) },
        },
    }))
}

fn sign(pkcs8: &[u8], what: &[u8]) -> Result<Vec<u8>, String> {
    let rng = SystemRandom::new();
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pkcs8, &rng).map_err(|e| format!("the passkey's key couldn't be read: {e}"))?;
    Ok(pair.sign(&rng, what).map_err(|_| "the passkey couldn't sign")?.as_ref().to_vec())
}

/// A passkey's id as Bitwarden keeps it, as bytes: a UUID's sixteen, or "b64." and the bytes.
pub fn stored_bytes(id: &str) -> Option<Vec<u8>> {
    if let Some(b) = id.strip_prefix("b64.") {
        return B64.decode(b.trim_end_matches('=')).ok();
    }
    let hex: String = id.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 || !hex.is_ascii() {
        return None;
    }
    (0..16).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_gets_only_its_own_passkeys() {
        let ok = |url: &str, rp: Value| origin(url).and_then(|(o, h)| site(&h, &rp).map(|r| (o, r))).map_err(|e| e.0);
        assert_eq!(ok("https://login.example.com:8443/a?b", json!("example.com")), Ok(("https://login.example.com:8443".into(), "example.com".into())));
        assert_eq!(ok("https://example.com/", Value::Null), Ok(("https://example.com".into(), "example.com".into())));
        assert_eq!(ok("http://localhost:8792/", Value::Null), Ok(("http://localhost:8792".into(), "localhost".into())));
        assert_eq!(ok("https://a@evil.com/", Value::Null).unwrap().0, "https://evil.com");
        for (url, rp) in [
            ("https://evil.com/", "bank.com"), ("https://evilbank.com/", "bank.com"), ("https://bank.com.evil.com/", "bank.com"),
            ("https://bank.com/", "login.bank.com"), ("https://a.github.io/", "github.io"), ("https://a.co.uk/", "co.uk"),
            ("https://bank.com/", "com"), ("https://bank.com/", ""), ("https://bank.com\\@evil.com/", "evil.com"),
            ("http://bank.com/", "bank.com"), ("https://127.0.0.1/", "127.0.0.1"), ("https://[::1]/", "::1"), ("about:blank", "bank.com"), ("file:///x", ""),
        ] {
            assert_eq!(ok(url, json!(rp)), Err("SecurityError"), "{url} {rp}");
        }
    }

    #[test]
    fn a_request_is_read_strictly() {
        let u = "https://example.com/";
        let why = |k: &str, o: Value| asked(k, u, &o).err().map(|e| e.0);
        let user = json!({ "id": "AQ", "name": "a" });
        assert_eq!(why("get", json!({ "challenge": "AQID" })), None);
        assert_eq!(why("get", json!({})), Some("TypeError"));
        // Names of passkeys that can't be read are not "any passkey".
        assert_eq!(why("get", json!({ "challenge": "AQID", "allowCredentials": [{ "id": "!" }] })), Some("NotAllowedError"));
        assert_eq!(why("create", json!({ "challenge": "AQID", "user": user, "pubKeyCredParams": [{ "alg": -257 }] })), Some("NotSupportedError"));
        assert_eq!(why("create", json!({ "challenge": "AQID", "user": { "id": "" } })), Some("TypeError"));
        assert_eq!(why("create", json!({ "challenge": "AQID", "user": user, "pubKeyCredParams": [{ "alg": -7 }] })), None);
        assert_eq!(shown("al\u{202e}ice\n"), "alice");
    }

    #[test]
    fn a_new_passkey_goes_to_its_own_login() {
        let key = |rp: &str, handle: &[u8]| Passkey { rp: rp.into(), handle: handle.to_vec(), discoverable: true, ..Default::default() };
        let item = |id: &str, user: &str, org: Option<&str>, keys: Vec<Passkey>| VaultEntry {
            id: id.into(), user: user.into(), org_id: org.map(str::to_string), passkeys: keys,
            uris: vec![VaultUri { uri: "https://example.com/".into(), match_mode: 0 }], ..Default::default()
        };
        let o = json!({ "challenge": "AQID", "user": { "id": "AQ", "name": "Al" } });
        let a = asked("create", "https://example.com/", &o).ok().unwrap();
        let to = |all: &[VaultEntry]| target(&a, &o, all).map(|t| (t.0.id.clone(), t.1));
        assert_eq!(to(&[item("org", "al", Some("o"), vec![]), item("other", "bo", None, vec![])]), None);
        // Another account's passkey is never written over.
        assert_eq!(to(&[item("taken", "al", None, vec![key("example.com", b"9")]), item("free", "al", None, vec![])]), Some(("free".into(), false)));
        assert_eq!(to(&[item("free", "al", None, vec![]), item("same", "x", None, vec![key("example.com", &[1])])]), Some(("same".into(), true)));
    }

    #[test]
    fn the_master_password_is_wanted_where_the_site_or_the_login_wants_it() {
        let login = |reprompt: bool| [VaultEntry { user: "al".into(), reprompt, passkeys: vec![Passkey { id: vec![1], rp: "example.com".into(), discoverable: true, ..Default::default() }], ..Default::default() }];
        for (uv, reprompt, wants) in [("required", false, true), ("preferred", true, true), ("preferred", false, false), ("discouraged", false, false)] {
            let o = json!({ "challenge": "AQID", "userVerification": uv });
            let a = asked("get", "https://example.com/", &o).ok().unwrap();
            for verified in [false, true] {
                assert_eq!(question(&a, &o, &login(reprompt), verified)["password"], wants && !verified, "{uv} {reprompt} {verified}");
                // And however the card was answered, nothing signs without it.
                assert_eq!(chosen(&a, "AQ", &login(reprompt), verified).is_err(), wants && !verified);
            }
            // "Without the master password" frees it for a site, never for a login marked in Bitwarden.
            let a = Asked { free: true, ..a };
            assert_eq!(question(&a, &o, &login(reprompt), false)["password"], reprompt);
            assert_eq!(chosen(&a, "AQ", &login(reprompt), false).is_err(), reprompt);
            assert_eq!(a.checked(false), uv == "required");
            assert!(chosen(&a, "Ag", &login(false), true).is_err());
        }
        assert_eq!(auth_data("example.com", false, 0, None)[32], 0x19);
        assert_eq!(auth_data("example.com", true, 7, None)[32..], [0x1d, 0, 0, 0, 7]);
    }

    /// Keys other programs wrote: OpenSSL's (Python's cryptography) and WebCrypto's, as Bitwarden keeps them.
    #[test]
    fn keys_made_elsewhere_sign() {
        for k in include_str!("passkey_keys.txt").lines().filter(|l| !l.starts_with('#')) {
            let (key, point) = k.split_once(' ').unwrap();
            let sig = sign(&B64.decode(key).unwrap(), b"hello").unwrap();
            ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_ASN1, B64.decode(point).unwrap()).verify(b"hello", &sig).unwrap();
        }
        assert_eq!(stored_bytes("00010203-0405-0607-0809-0a0b0c0d0e0f"), Some((0..16).collect()));
        assert_eq!(stored_bytes("b64.AQID"), Some(vec![1, 2, 3]));
        assert_eq!(stored_bytes("nope"), None);
    }

    #[test]
    fn self_vault_passkey_create_and_get_roundtrip() {
        let (_one, dir) = store::test_home();
        let key = crypto::random_sym_key();
        self_vault::unlock_device_key(&*key).unwrap();
        let create_opts = json!({
            "challenge": "AQIDBA",
            "rp": { "id": "example.com", "name": "Example" },
            "user": { "id": "AQ", "name": "alice@example.com", "displayName": "Alice" },
            "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }],
            "authenticatorSelection": { "residentKey": "required" }
        });
        let trust = Trust { free: true, key: None };
        let asked_card = ask_in(Store::SelfVault, "create", "https://example.com/", &create_opts, &trust);
        assert_eq!(asked_card["password"], false);
        assert_eq!(asked_card["text"], "Save a passkey for {who} on {site} to your vault?");
        let made = answer_in(Store::SelfVault, "create", "https://example.com/", &create_opts, "", &trust);
        let cred_id = made["ok"]["id"].as_str().expect("credential id").to_string();

        let get_opts = json!({ "challenge": "BQYHCA", "rpId": "example.com" });
        let signed = answer_in(Store::SelfVault, "get", "https://example.com/", &get_opts, &cred_id, &trust);
        assert!(signed["ok"]["response"]["signature"].as_str().is_some(), "unexpected sign response: {signed}");

        // A site that must be sure: a vault without a master password can't say so, and isn't asked for one.
        let strict = Trust { free: false, key: None };
        let sure = json!({ "challenge": "BQYHCA", "rpId": "example.com", "userVerification": "required" });
        let sign_in = |o: &Value| ask_in(Store::SelfVault, "get", "https://example.com/", o, &strict);
        assert!(sign_in(&sure)["password"] == false && sign_in(&sure)["choices"] == json!([]));
        assert!(answer_in(Store::SelfVault, "get", "https://example.com/", &sure, &cred_id, &strict)["error"].is_object());
        let flags = |o: &Value| {
            let said = answer_in(Store::SelfVault, "get", "https://example.com/", o, &cred_id, &strict);
            B64.decode(said["ok"]["response"]["authenticatorData"].as_str().unwrap()).unwrap()[32]
        };
        assert_eq!(flags(&get_opts) & 4, 0, "nobody was checked");

        // Having a master password is not having given it.
        self_vault::set_master_password(None, "correct horse", |_| true).unwrap();
        assert_eq!(flags(&get_opts) & 4, 0);
        assert_eq!(sign_in(&sure)["password"], true);
        self_vault::unlock_master("correct horse").unwrap();
        assert_eq!(flags(&sure) & 4, 4);
        self_vault::lock();
        assert_eq!(sign_in(&get_opts)["password"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
