// Built-in encrypted self-vault (`vault.enc`): Argon2id + CipherString Type 2 (AES-256-CBC + HMAC-SHA256).
// Zeroizes keys and decrypted entries immediately on lock or auto-lock timeout.

use crate::{address, crypto, store};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use zeroize::{Zeroize, Zeroizing};

pub const VAULT_FILE: &str = "vault.enc";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct VaultUri {
    pub uri: String,
    /// Bitwarden match mode: 0 = Domain, 1 = Host, 2 = StartsWith, 3 = Exact, 4 = Regex, 5 = Never.
    pub match_mode: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct VaultEntry {
    pub id: String,
    pub name: String,
    pub uris: Vec<VaultUri>,
    pub user: String,
    pub pass: String,
    pub totp: String,
    pub notes: String,
    pub favorite: bool,
    pub created: u64,
    pub updated: u64,
    /// "self" or "bitwarden"
    pub source: String,
    pub org_id: Option<String>,
    /// Passkeys stored inside either Bitwarden or our encrypted self-vault (`vault.enc`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passkeys: Vec<Passkey>,
    /// Its owner wants the master password again before it is used.
    #[serde(skip)]
    pub reprompt: bool,
}

mod b64_bytes {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine as _};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&B64.encode(v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        B64.decode(s.trim_end_matches('=')).map_err(serde::de::Error::custom)
    }
}

mod b64_zeroizing {
    use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine as _};
    use serde::{Deserialize, Deserializer, Serializer};
    use zeroize::Zeroizing;
    pub fn serialize<S: Serializer>(v: &Zeroizing<Vec<u8>>, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&B64.encode(&**v))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Zeroizing<Vec<u8>>, D::Error> {
        let s = String::deserialize(d)?;
        B64.decode(s.trim_end_matches('=')).map(Zeroizing::new).map_err(serde::de::Error::custom)
    }
}

/// A passkey, as Bitwarden and our encrypted self-vault keep one in a login.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq)]
#[serde(default)]
pub struct Passkey {
    #[serde(with = "b64_bytes")]
    pub id: Vec<u8>,
    /// The id as it is stored: a UUID, or "b64." and the bytes.
    pub stored_id: String,
    pub rp: String,
    pub rp_name: String,
    #[serde(with = "b64_bytes")]
    pub handle: Vec<u8>,
    pub user: String,
    pub display: String,
    /// PKCS#8, P-256.
    #[serde(with = "b64_zeroizing")]
    pub key: Zeroizing<Vec<u8>>,
    pub counter: u32,
    pub discoverable: bool,
}

impl std::fmt::Debug for Passkey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Passkey for {}", self.rp)
    }
}

impl VaultEntry {
    pub fn wipe(&mut self) {
        self.user.zeroize();
        self.pass.zeroize();
        self.totp.zeroize();
        self.notes.zeroize();
        for pk in &mut self.passkeys {
            pk.key.zeroize();
        }
    }

    pub fn host(&self) -> String {
        self.uris
            .first()
            .map(|u| {
                let raw = if u.uri.contains("://") { u.uri.clone() } else { format!("https://{}", u.uri) };
                address::host(&raw)
            })
            .unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
struct VaultFile {
    v: u32,
    has_master: bool,
    kdf: String,
    m: u32,
    t: u32,
    p: u32,
    salt: String,
    /// When `has_master` is true, CipherString Type 2 of the 64-byte sym key encrypted with Argon2id(master).
    wrapped_key: String,
    /// CipherString Type 2 of JSON `Vec<VaultEntry>` encrypted with the 64-byte sym key.
    data: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct HealthReport {
    pub total: usize,
    pub reused: usize,
    pub weak: usize,
}

#[derive(Clone, Debug)]
pub struct VaultSummary {
    pub id: String,
    pub name: String,
    pub host: String,
    pub url: String,
    pub user: String,
    pub has_totp: bool,
    pub has_passkey: bool,
    pub favorite: bool,
    pub is_weak: bool,
    pub is_reused: bool,
    pub source: String,
}

#[derive(Clone, Debug)]
pub struct VaultSecret {
    pub user: Zeroizing<String>,
    pub pass: Zeroizing<String>,
    pub totp_code: Option<String>,
    pub totp_ttl: Option<u64>,
}

struct VaultState {
    unlocked: bool,
    sym_key: Option<Zeroizing<[u8; 64]>>,
    entries: Vec<VaultEntry>,
    last_activity: Instant,
    has_master: bool,
    /// When the master password was last given.
    verified: Option<Instant>,
    home_dir: String,
}

impl Default for VaultState {
    fn default() -> Self {
        Self {
            unlocked: false,
            sym_key: None,
            entries: vec![],
            last_activity: Instant::now(),
            has_master: false,
            verified: None,
            home_dir: String::new(),
        }
    }
}

impl VaultState {
    fn sync_home(&mut self) {
        let now_home = store::home().to_string_lossy().to_string();
        if self.home_dir != now_home {
            self.lock();
            self.home_dir = now_home;
            self.has_master = read_vault_file().map_or(false, |f| f.has_master);
        }
    }

    fn lock(&mut self) {
        for e in &mut self.entries {
            e.wipe();
        }
        self.entries.clear();
        self.sym_key = None;
        self.verified = None;
        self.unlocked = false;
    }

    fn check_auto_lock(&mut self, lock_minutes: u32) {
        if self.unlocked && lock_minutes > 0 && self.last_activity.elapsed() > Duration::from_secs(lock_minutes as u64 * 60) {
            self.lock();
        }
    }

    fn touch(&mut self) {
        self.last_activity = Instant::now();
    }
}

fn state() -> &'static Mutex<VaultState> {
    static STATE: OnceLock<Mutex<VaultState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(VaultState::default()))
}

fn read_vault_file() -> Option<VaultFile> {
    let bytes = std::fs::read(store::home().join(VAULT_FILE)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn persist(st: &VaultState) -> Result<(), String> {
    let Some(sym) = st.sym_key.as_ref() else {
        return Err("vault is locked".into());
    };
    let (enc, mac) = crypto::split_sym_key(sym);
    let existing = read_vault_file();
    let json = Zeroizing::new(serde_json::to_vec(&st.entries).map_err(|e| e.to_string())?);
    let data = crypto::encrypt_type2(&enc, &mac, &json)?;
    let vf = VaultFile {
        v: 1,
        has_master: st.has_master,
        kdf: existing.as_ref().map_or("argon2id".into(), |f| f.kdf.clone()),
        m: existing.as_ref().map_or(65536, |f| f.m),
        t: existing.as_ref().map_or(3, |f| f.t),
        p: existing.as_ref().map_or(1, |f| f.p),
        salt: existing.as_ref().map_or_else(String::new, |f| f.salt.clone()),
        wrapped_key: existing.as_ref().map_or_else(String::new, |f| f.wrapped_key.clone()),
        data,
    };
    let bytes = serde_json::to_vec_pretty(&vf).map_err(|e| e.to_string())?;
    store::save_private(VAULT_FILE, &bytes)
}

fn new_id() -> String {
    let b = crypto::random_bytes(16);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Said where there are saved passwords that can't be opened: nothing may be written over them.
pub const CLOSED: &str = "Your saved passwords are here, but their key can't be read. Unlock your device's keyring, then try again.";

pub fn has_file() -> bool {
    store::home().join(VAULT_FILE).exists()
}

pub fn has_master() -> bool {
    read_vault_file().map_or(false, |f| f.has_master)
}

pub fn is_unlocked() -> bool {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    st.unlocked
}

pub fn lock() {
    let mut st = state().lock().unwrap();
    st.lock();
}

pub fn count() -> usize {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if st.unlocked { st.entries.len() } else { 0 }
}

/// Unlocks (or initializes) the self-vault with a 64-byte device key held in the OS keyring / Keystore / Keychain.
pub fn unlock_device_key(key_bytes: &[u8]) -> Result<(), String> {
    if key_bytes.len() != 64 {
        return Err("device key must be 64 bytes".into());
    }
    let mut arr = Zeroizing::new([0u8; 64]);
    arr.copy_from_slice(key_bytes);
    let mut st = state().lock().unwrap();
    st.sync_home();
    if let Some(vf) = read_vault_file() {
        let (enc, mac) = crypto::split_sym_key(&arr);
        let pt = crypto::decrypt_cipher_string(&enc, &mac, &vf.data)?;
        let entries: Vec<VaultEntry> = serde_json::from_slice(&pt).map_err(|e| format!("vault json: {e}"))?;
        st.entries = entries;
        st.has_master = vf.has_master;
        st.sym_key = Some(arr);
        st.unlocked = true;
        st.touch();
        return Ok(());
    }
    // A file that can't be read is still somebody's passwords, not an empty vault.
    if has_file() {
        return Err(CLOSED.into());
    }
    st.entries = vec![];
    st.has_master = false;
    st.sym_key = Some(arr);
    st.unlocked = true;
    st.touch();
    persist(&st)
}

/// Unlocks an existing master-password-protected vault.
pub fn unlock_master(password: &str) -> Result<(), String> {
    if password.is_empty() {
        return Err("enter your master password".into());
    }
    let vf = read_vault_file().ok_or("no vault exists yet")?;
    if !vf.has_master {
        return Err("this vault does not have a master password set".into());
    }
    let salt = B64.decode(&vf.salt).map_err(|e| format!("salt b64: {e}"))?;
    let (w_enc, w_mac) = crypto::derive_vault_key_argon2id(password, &salt, vf.m, vf.t, vf.p)?;
    let raw_sym = crypto::decrypt_cipher_string(&w_enc, &w_mac, &vf.wrapped_key)?;
    if raw_sym.len() != 64 {
        return Err("corrupted wrapped vault key".into());
    }
    let mut sym = Zeroizing::new([0u8; 64]);
    sym.copy_from_slice(&raw_sym);
    let (enc, mac) = crypto::split_sym_key(&sym);
    let pt = crypto::decrypt_cipher_string(&enc, &mac, &vf.data)?;
    let entries: Vec<VaultEntry> = serde_json::from_slice(&pt).map_err(|e| format!("vault json: {e}"))?;
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.entries = entries;
    st.has_master = true;
    st.verified = Some(Instant::now());
    st.sym_key = Some(sym);
    st.unlocked = true;
    st.touch();
    Ok(())
}

/// Sets or changes the self-vault's Argon2id master password.
/// `keep` puts the vault's key in the system's keyring. If `next` is empty the master password goes, and
/// that key alone opens the vault: so it is kept first, and where it can't be nothing changes.
pub fn set_master_password(current: Option<&str>, next: &str, keep: impl FnOnce(&[u8]) -> bool) -> Result<(), String> {
    let existing = read_vault_file();
    if let Some(vf) = &existing {
        if vf.has_master {
            let cur = current.ok_or("current master password is required")?;
            unlock_master(cur)?;
        }
    }
    let mut st = state().lock().unwrap();
    st.sync_home();
    // Only an open vault has its entries here: from a closed one, an empty list would be saved over them.
    if has_file() && !st.unlocked {
        return Err(CLOSED.into());
    }
    if !next.is_empty() && next.len() < 8 {
        return Err("master password must be at least 8 characters".into());
    }
    let sym = st.sym_key.clone().unwrap_or_else(crypto::random_sym_key);
    if !keep(&*sym) && next.is_empty() {
        return Err("The keyring didn't keep the key, so your master password stays".into());
    }
    let (enc, mac) = crypto::split_sym_key(&sym);
    let json = Zeroizing::new(serde_json::to_vec(&st.entries).map_err(|e| e.to_string())?);
    let data = crypto::encrypt_type2(&enc, &mac, &json)?;
    let vf = if next.is_empty() {
        st.has_master = false;
        st.verified = None;
        VaultFile {
            v: 1,
            has_master: false,
            kdf: "argon2id".into(),
            m: 65536,
            t: 3,
            p: 1,
            salt: String::new(),
            wrapped_key: String::new(),
            data,
        }
    } else {
        let salt = crypto::random_bytes(32);
        let (w_enc, w_mac) = crypto::derive_vault_key_argon2id(next, &salt, 65536, 3, 1)?;
        let wrapped_key = crypto::encrypt_type2(&w_enc, &w_mac, &*sym)?;
        st.has_master = true;
        VaultFile {
            v: 1,
            has_master: true,
            kdf: "argon2id".into(),
            m: 65536,
            t: 3,
            p: 1,
            salt: B64.encode(&salt),
            wrapped_key,
            data,
        }
    };
    let bytes = serde_json::to_vec_pretty(&vf).map_err(|e| e.to_string())?;
    store::save_private(VAULT_FILE, &bytes)?;
    st.sym_key = Some(sym);
    st.unlocked = true;
    st.touch();
    Ok(())
}

/// Returns the decrypted symmetric key bytes (if unlocked) so OS keyring/biometric unlock can wrap it.
pub fn current_sym_key() -> Option<Zeroizing<Vec<u8>>> {
    let st = state().lock().unwrap();
    if st.unlocked {
        st.sym_key.as_ref().map(|k| Zeroizing::new(k.to_vec()))
    } else {
        None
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
    Ok(st
        .entries
        .iter()
        .filter(|e| e.uris.iter().any(|u| crypto::same_site(page_url, &u.uri, u.match_mode, require_https)))
        .map(|e| summary(e, &counts))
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
        .map(|e| summary(e, &counts))
        .collect();
    out.sort_by(|a, b| b.favorite.cmp(&a.favorite).then_with(|| a.host.cmp(&b.host)).then_with(|| a.user.cmp(&b.user)));
    Ok(out)
}

fn summary(e: &VaultEntry, counts: &HashMap<&str, usize>) -> VaultSummary {
    let is_reused = !e.pass.is_empty() && counts.get(e.pass.as_str()).copied().unwrap_or(0) > 1;
    let is_weak = !e.pass.is_empty() && e.pass.len() < 12;
    VaultSummary {
        id: e.id.clone(),
        name: if e.name.is_empty() { e.host() } else { e.name.clone() },
        host: e.host(),
        url: e.uris.first().map(|u| u.uri.clone()).unwrap_or_default(),
        user: e.user.clone(),
        has_totp: !e.totp.trim().is_empty(),
        has_passkey: !e.passkeys.is_empty(),
        favorite: e.favorite,
        is_weak,
        is_reused,
        source: if e.source.is_empty() { "self".into() } else { e.source.clone() },
    }
}

/// Returns the full unlocked entry for editing in the full-page Password Manager UI.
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

/// Inserts or updates an entry. Returns `(saved_id, previous_entry)` for Undo support.
pub fn save_entry(mut entry: VaultEntry) -> Result<(String, Option<VaultEntry>), String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    let now = store::now();
    entry.source = "self".into();
    if entry.name.trim().is_empty() {
        entry.name = entry.host();
    }
    let previous = if !entry.id.is_empty() {
        if let Some(idx) = st.entries.iter().position(|e| e.id == entry.id) {
            entry.created = st.entries[idx].created;
            entry.updated = now;
            let old = std::mem::replace(&mut st.entries[idx], entry.clone());
            Some(old)
        } else {
            entry.created = now;
            entry.updated = now;
            st.entries.push(entry.clone());
            None
        }
    } else {
        // Match existing entry on same host + username if updating from autofill save.
        let h = entry.host();
        if let Some(idx) = st.entries.iter().position(|e| e.host() == h && e.user == entry.user && !h.is_empty()) {
            // Only the password is new: the name, the other sites and the mark its owner gave it stay.
            entry.id = st.entries[idx].id.clone();
            entry.name = st.entries[idx].name.clone();
            entry.uris = st.entries[idx].uris.clone();
            entry.favorite = st.entries[idx].favorite;
            entry.created = st.entries[idx].created;
            entry.updated = now;
            if entry.totp.is_empty() {
                entry.totp = st.entries[idx].totp.clone();
            }
            if entry.notes.is_empty() {
                entry.notes = st.entries[idx].notes.clone();
            }
            if entry.passkeys.is_empty() {
                entry.passkeys = st.entries[idx].passkeys.clone();
            }
            let old = std::mem::replace(&mut st.entries[idx], entry.clone());
            Some(old)
        } else {
            entry.id = new_id();
            entry.created = now;
            entry.updated = now;
            st.entries.push(entry.clone());
            None
        }
    };
    let saved_id = entry.id.clone();
    persist(&st)?;
    Ok((saved_id, previous))
}

/// `new` as a form gives it (one site, the names, the secrets), over the entry it was opened from: what the
/// form doesn't show stays, and so does a site that only lacked its `https://`.
pub(crate) fn edited(was: &VaultEntry, new: VaultEntry) -> VaultEntry {
    let mut uris = was.uris.clone();
    match (uris.first_mut(), new.uris.into_iter().next()) {
        (Some(old), Some(u)) if u.uri != old.uri && u.uri != format!("https://{}", old.uri) => old.uri = u.uri,
        (Some(_), None) => { uris.remove(0); }
        (None, Some(u)) => uris.push(u),
        _ => {}
    }
    VaultEntry { name: new.name, uris, user: new.user, pass: new.pass, totp: new.totp, notes: new.notes, ..was.clone() }
}

/// Saves what a form changed in the entry it names.
pub fn edit_entry(new: VaultEntry) -> Result<(String, Option<VaultEntry>), String> {
    let was = get_entry(&new.id)?;
    save_entry(edited(&was, new))
}

/// The unlocked logins, and whether the master password was given in the last five minutes.
pub fn peek<T>(f: impl FnOnce(&[VaultEntry], bool) -> T) -> Result<T, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    let verified = st.verified.is_some_and(|t| t.elapsed() < Duration::from_secs(300));
    Ok(f(&st.entries, verified))
}

/// Saves or replaces a passkey on an existing self-vault entry, or creates a new login entry for it.
pub fn save_passkey(mut entry: VaultEntry, pk: &Passkey) -> Result<String, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    let now = store::now();
    entry.source = "self".into();
    if let Some(idx) = st.entries.iter().position(|e| !entry.id.is_empty() && e.id == entry.id) {
        let target = &mut st.entries[idx];
        if let Some(pi) = target.passkeys.iter().position(|x| x.rp == pk.rp && x.handle == pk.handle) {
            target.passkeys[pi] = pk.clone();
        } else {
            target.passkeys.push(pk.clone());
        }
        target.updated = now;
        let saved_id = target.id.clone();
        persist(&st)?;
        return Ok(saved_id);
    }
    entry.id = new_id();
    entry.created = now;
    entry.updated = now;
    if entry.name.trim().is_empty() {
        entry.name = pk.rp.clone();
    }
    entry.passkeys = vec![pk.clone()];
    let saved_id = entry.id.clone();
    st.entries.push(entry);
    persist(&st)?;
    Ok(saved_id)
}

pub fn delete_entry(id: &str) -> Result<Option<VaultEntry>, String> {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return Err("locked".into());
    }
    st.touch();
    let removed = st.entries.iter().position(|e| e.id == id).map(|i| st.entries.remove(i));
    if removed.is_some() {
        persist(&st)?;
    }
    Ok(removed)
}

pub fn health_report() -> HealthReport {
    let s = store::load_settings();
    let mut st = state().lock().unwrap();
    st.sync_home();
    st.check_auto_lock(s.vault_lock_minutes);
    if !st.unlocked {
        return HealthReport::default();
    }
    compute_health(&st.entries)
}

pub fn compute_health(entries: &[VaultEntry]) -> HealthReport {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut weak = 0usize;
    for e in entries {
        if !e.pass.is_empty() {
            *counts.entry(e.pass.as_str()).or_insert(0) += 1;
            if e.pass.len() < 12 {
                weak += 1;
            }
        }
    }
    let reused: usize = counts.values().filter(|&&c| c > 1).copied().sum();
    HealthReport { total: entries.len(), reused, weak }
}

/// Exports the unlocked self-vault in Bitwarden-compatible unencrypted JSON format.
pub fn export_bitwarden_json() -> Result<String, String> {
    let st = state().lock().unwrap();
    if !st.unlocked {
        return Err("locked".into());
    }
    let items: Vec<serde_json::Value> = st
        .entries
        .iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id,
                "type": 1,
                "name": e.name,
                "favorite": e.favorite,
                "notes": if e.notes.is_empty() { serde_json::Value::Null } else { serde_json::json!(e.notes) },
                "login": {
                    "uris": e.uris.iter().map(|u| serde_json::json!({ "match": u.match_mode, "uri": u.uri })).collect::<Vec<_>>(),
                    "username": e.user,
                    "password": e.pass,
                    "totp": if e.totp.is_empty() { serde_json::Value::Null } else { serde_json::json!(e.totp) },
                }
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({ "encrypted": false, "folders": [], "items": items }))
        .map_err(|e| e.to_string())
}

/// Imports entries from either a Bitwarden JSON export or a standard CSV (`name,url,username,password`).
pub fn import_text(text: &str) -> Result<usize, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("empty import data".into());
    }
    let mut imported = 0usize;
    if trimmed.starts_with('{') {
        let v: serde_json::Value = serde_json::from_str(trimmed).map_err(|e| format!("invalid JSON: {e}"))?;
        if v["encrypted"].as_bool() == Some(true) {
            return Err("export an unencrypted JSON or connect Bitwarden directly".into());
        }
        let items = v["items"].as_array().ok_or("no items array in JSON")?;
        for it in items {
            if it["type"].as_u64() != Some(1) {
                continue;
            }
            let login = &it["login"];
            let uris: Vec<VaultUri> = login["uris"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|u| {
                            Some(VaultUri {
                                uri: u["uri"].as_str()?.to_string(),
                                match_mode: u["match"].as_u64().unwrap_or(0) as u8,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let entry = VaultEntry {
                id: String::new(),
                name: it["name"].as_str().unwrap_or("").into(),
                uris,
                user: login["username"].as_str().unwrap_or("").into(),
                pass: login["password"].as_str().unwrap_or("").into(),
                totp: login["totp"].as_str().unwrap_or("").into(),
                notes: it["notes"].as_str().unwrap_or("").into(),
                favorite: it["favorite"].as_bool().unwrap_or(false),
                ..Default::default()
            };
            if save_entry(entry).is_ok() {
                imported += 1;
            }
        }
        return Ok(imported);
    }
    // Simple CSV fallback (header line optional: name,url,username,password or login_uri,login_username,login_password).
    let mut lines = trimmed.lines();
    let first = lines.next().unwrap_or("");
    let header: Vec<String> = first.split(',').map(|c| c.trim().trim_matches('"').to_ascii_lowercase()).collect();
    let (idx_name, idx_url, idx_user, idx_pass, idx_totp, skip_first) = if header.iter().any(|h| h.contains("url") || h.contains("uri") || h.contains("password")) {
        (
            header.iter().position(|h| h == "name"),
            header.iter().position(|h| h.contains("url") || h.contains("uri")),
            header.iter().position(|h| h.contains("user")),
            header.iter().position(|h| h.contains("pass")),
            header.iter().position(|h| h.contains("totp")),
            true,
        )
    } else {
        (Some(0), Some(1), Some(2), Some(3), None, false)
    };
    let iter = if skip_first { None } else { Some(first) }.into_iter().chain(lines);
    for line in iter {
        let cols: Vec<String> = parse_csv_line(line);
        let get = |idx: Option<usize>| idx.and_then(|i| cols.get(i)).cloned().unwrap_or_default();
        let url = get(idx_url);
        let pass = get(idx_pass);
        if url.is_empty() && pass.is_empty() {
            continue;
        }
        let entry = VaultEntry {
            name: get(idx_name),
            uris: if url.is_empty() { vec![] } else { vec![VaultUri { uri: url, match_mode: 0 }] },
            user: get(idx_user),
            pass,
            totp: get(idx_totp),
            ..Default::default()
        };
        if save_entry(entry).is_ok() {
            imported += 1;
        }
    }
    Ok(imported)
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if in_quotes && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_vault_lifecycle_save_undo_lock_import_export() {
        let (_one, dir) = store::test_home();
        let key = crypto::random_sym_key();
        unlock_device_key(&*key).unwrap();
        assert!(is_unlocked());

        let (id, prev) = save_entry(VaultEntry {
            name: "Example".into(),
            uris: vec![VaultUri { uri: "https://example.com/login".into(), match_mode: 0 }],
            user: "alice@example.com".into(),
            pass: "Sup3r!LongPassword".into(),
            totp: "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ".into(),
            ..Default::default()
        })
        .unwrap();
        assert!(prev.is_none());

        // Another subdomain has its own sign-ins, and is neither offered this one nor given it by its id.
        assert!(list_for_url("https://login.example.com/", true).unwrap().is_empty());
        assert!(get_secret(&id, Some("https://login.example.com/"), true).is_err());
        let hits = list_for_url("https://www.example.com/", true).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].user, "alice@example.com");
        assert!(hits[0].has_totp);

        let rpc_search: serde_json::Value = serde_json::from_str(&crate::phone::call(r#"{"op":"vault_search","text":"example.com"}"#)).unwrap();
        let rpc_item = &rpc_search["items"][0];
        assert_eq!(rpc_item["url"], "https://example.com/login");
        assert_eq!(rpc_item["is_weak"], false);
        assert_eq!(rpc_item["is_reused"], false);
        let rpc_entry: serde_json::Value = serde_json::from_str(&crate::phone::call(&serde_json::json!({"op":"vault_entry","id":id}).to_string())).unwrap();
        assert_eq!(rpc_entry["user"], "alice@example.com");
        assert_eq!(rpc_entry["pass"], "Sup3r!LongPassword");
        assert_eq!(rpc_entry["url"], "https://example.com/login");

        // Wrong host blocked by get_secret verify_url.
        assert!(get_secret(&id, Some("https://evil.org/"), true).is_err());
        let sec = get_secret(&id, Some("https://example.com/"), true).unwrap();
        assert_eq!(sec.pass.as_str(), "Sup3r!LongPassword");
        assert!(sec.totp_code.is_some());

        // Update returns previous entry for Undo.
        let (_, prev2) = save_entry(VaultEntry {
            id: id.clone(),
            uris: vec![VaultUri { uri: "https://example.com/login".into(), match_mode: 0 }],
            user: "alice@example.com".into(),
            pass: "NewPass!123456".into(),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(prev2.unwrap().pass, "Sup3r!LongPassword");

        // Export + health report.
        let exp = export_bitwarden_json().unwrap();
        assert!(exp.contains("NewPass!123456"));
        let hr = health_report();
        assert_eq!(hr.total, 1);

        // A form changes what it shows and nothing else.
        let mut two = get_entry(&id).unwrap();
        two.favorite = true;
        two.uris = vec![VaultUri { uri: "example.com".into(), match_mode: 3 }, VaultUri { uri: "https://b.example".into(), match_mode: 0 }];
        save_entry(two.clone()).unwrap();
        let form = |uri: &str| VaultEntry { id: id.clone(), name: "Mine".into(), uris: vec![VaultUri { uri: uri.into(), match_mode: 0 }], user: "al".into(), pass: "NewPass!123456".into(), ..Default::default() };
        edit_entry(form("https://example.com")).unwrap();
        let now = get_entry(&id).unwrap();
        assert!(now.favorite && now.uris == two.uris && now.name == "Mine" && now.totp.is_empty());
        // Nor does a password a page sent, saved with no more than its site.
        save_entry(VaultEntry { name: "example.com".into(), uris: vec![VaultUri { uri: "https://example.com/".into(), match_mode: 0 }], user: "al".into(), pass: "Sent!1234567".into(), ..Default::default() }).unwrap();
        let now = get_entry(&id).unwrap();
        assert!(now.pass == "Sent!1234567" && now.favorite && now.uris == two.uris && now.name == "Mine");
        edit_entry(form("https://c.example")).unwrap();
        assert_eq!(get_entry(&id).unwrap().uris[0], VaultUri { uri: "https://c.example".into(), match_mode: 3 });

        // Lock wipes in-memory state.
        lock();
        assert!(!is_unlocked());
        assert!(list_for_url("https://example.com/", true).is_err());

        // Re-unlocking restores persisted encrypted vault.
        unlock_device_key(&*key).unwrap();
        assert_eq!(count(), 1);

        // Closed, a new master password is refused, and the file isn't touched.
        lock();
        let file = store::home().join(VAULT_FILE);
        let before = std::fs::read(&file).unwrap();
        assert_eq!(set_master_password(None, "a new password", |_| panic!("no key to keep")).unwrap_err(), CLOSED);
        assert_eq!(std::fs::read(&file).unwrap(), before);
        // So is a file that can't be read: it isn't taken for no vault at all.
        std::fs::write(&file, &before[..before.len() / 2]).unwrap();
        assert_eq!(unlock_device_key(&*key).unwrap_err(), CLOSED);
        assert_eq!(std::fs::read(&file).unwrap(), &before[..before.len() / 2]);
        std::fs::write(&file, &before).unwrap();
        // The master password only goes once the key is kept.
        unlock_device_key(&*key).unwrap();
        set_master_password(None, "a new password", |_| false).unwrap();
        lock();
        let with = std::fs::read(&file).unwrap();
        assert!(set_master_password(Some("a new password"), "", |_| false).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), with);
        assert!(has_master());
        let mut kept = vec![];
        set_master_password(Some("a new password"), "", |k| { kept = k.to_vec(); true }).unwrap();
        lock();
        unlock_device_key(&kept).unwrap();
        assert_eq!(count(), 1);
        // Self-vault passkey persistence roundtrip.
        let pk = Passkey {
            id: vec![1, 2, 3, 4],
            stored_id: "b64.AQIDBA".into(),
            rp: "example.com".into(),
            rp_name: "Example".into(),
            handle: vec![9, 8, 7],
            user: "al".into(),
            display: "Al".into(),
            key: Zeroizing::new(vec![42; 32]),
            counter: 0,
            discoverable: true,
        };
        save_passkey(get_entry(&id).unwrap(), &pk).unwrap();
        assert!(list_for_url("https://c.example/", true).unwrap()[0].has_passkey);
        lock();
        unlock_device_key(&kept).unwrap();
        assert_eq!(get_entry(&id).unwrap().passkeys.len(), 1);
        assert_eq!(&*get_entry(&id).unwrap().passkeys[0].key, &[42; 32]);

        delete_entry(&id).unwrap();
        assert_eq!(count(), 0);
        lock();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
