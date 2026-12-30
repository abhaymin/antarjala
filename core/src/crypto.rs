// Audited crypto primitives shared by the built-in encrypted self-vault and the direct
// Bitwarden / Vaultwarden client (CipherString Type 2 Encrypt-then-MAC, PBKDF2-SHA256,
// Argon2id, HKDF-Expand, RSA-OAEP org key unwrap, RFC 6238 TOTP, password generator,
// and PSL-safe URI matching).

use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use rand::{rngs::OsRng, Rng, RngCore};
use rsa::{pkcs8::DecodePrivateKey, Oaep, PrivateKey};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
pub use zeroize::Zeroizing as Secret;
use zeroize::Zeroizing;

type Aes256CbcEnc = cbc::Encryptor<aes::Aes256>;
type Aes256CbcDec = cbc::Decryptor<aes::Aes256>;
type HmacSha256 = Hmac<Sha256>;
type HmacSha1 = Hmac<Sha1>;
type HmacSha512 = Hmac<Sha512>;

/// Generates 64 cryptographically random bytes (32 enc + 32 mac).
pub fn random_sym_key() -> Zeroizing<[u8; 64]> {
    let mut k = Zeroizing::new([0u8; 64]);
    OsRng.fill_bytes(&mut *k);
    k
}

/// Generates `n` cryptographically random bytes.
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    OsRng.fill_bytes(&mut b);
    b
}

/// Splits a 64-byte symmetric key into `(enc_key, mac_key)`.
pub fn split_sym_key(key: &[u8; 64]) -> ([u8; 32], [u8; 32]) {
    let mut enc = [0u8; 32];
    let mut mac = [0u8; 32];
    enc.copy_from_slice(&key[..32]);
    mac.copy_from_slice(&key[32..]);
    (enc, mac)
}

/// Bitwarden KDF Type 0: PBKDF2-HMAC-SHA256(password, email.lower(), iterations, 32).
pub fn derive_master_key_pbkdf2(password: &str, email_lower: &str, iterations: u32) -> Zeroizing<[u8; 32]> {
    let mut key = Zeroizing::new([0u8; 32]);
    let iters = iterations.max(1);
    pbkdf2_hmac::<Sha256>(password.as_bytes(), email_lower.as_bytes(), iters, &mut *key);
    key
}

/// Bitwarden KDF Type 1: Argon2id(password, SHA256(email.lower()), memory_mib * 1024 KiB, iterations, parallelism, 32).
pub fn derive_master_key_argon2id(
    password: &str,
    email_lower: &str,
    memory_mib: u32,
    iterations: u32,
    parallelism: u32,
) -> Result<Zeroizing<[u8; 32]>, String> {
    let salt = Sha256::digest(email_lower.as_bytes());
    let m_kib = memory_mib.max(16).saturating_mul(1024);
    let t = iterations.max(1);
    let p = parallelism.max(1);
    let params = argon2::Params::new(m_kib, t, p, Some(32)).map_err(|e| format!("argon2 params: {e}"))?;
    let a2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut key = Zeroizing::new([0u8; 32]);
    a2.hash_password_into(password.as_bytes(), &salt, &mut *key)
        .map_err(|e| format!("argon2id derive: {e}"))?;
    Ok(key)
}

/// Self-vault Argon2id key derivation with an explicit random salt.
pub fn derive_vault_key_argon2id(
    password: &str,
    salt: &[u8],
    memory_kib: u32,
    iterations: u32,
    parallelism: u32,
) -> Result<(Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>), String> {
    let m_kib = memory_kib.max(16 * 1024);
    let t = iterations.max(1);
    let p = parallelism.max(1);
    let params = argon2::Params::new(m_kib, t, p, Some(32)).map_err(|e| format!("argon2 params: {e}"))?;
    let a2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut master = Zeroizing::new([0u8; 32]);
    a2.hash_password_into(password.as_bytes(), salt, &mut *master)
        .map_err(|e| format!("argon2id derive: {e}"))?;
    Ok(stretch_master_key(&master))
}

/// Bitwarden masterPasswordHash: Base64(PBKDF2-HMAC-SHA256(masterKey, password, 1, 32)).
pub fn derive_master_password_hash(master_key: &[u8; 32], password: &str) -> Zeroizing<String> {
    let mut hash = Zeroizing::new([0u8; 32]);
    pbkdf2_hmac::<Sha256>(master_key, password.as_bytes(), 1, &mut *hash);
    Zeroizing::new(B64.encode(*hash))
}

/// Bitwarden stretchKey: **HKDF-Expand ONLY** (NOT HKDF-Extract!) on `master_key`.
pub fn stretch_master_key(master_key: &[u8; 32]) -> (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>) {
    let hk = Hkdf::<Sha256>::from_prk(master_key).expect("32-byte PRK is valid for SHA-256");
    let mut enc = Zeroizing::new([0u8; 32]);
    let mut mac = Zeroizing::new([0u8; 32]);
    hk.expand(b"enc", &mut *enc).expect("32 bytes valid");
    hk.expand(b"mac", &mut *mac).expect("32 bytes valid");
    (enc, mac)
}

/// Encrypts `plaintext` as Bitwarden CipherString Type 2 (`2.<b64(iv)>|<b64(ct)>|<b64(mac)>`).
pub fn encrypt_type2(enc_key: &[u8; 32], mac_key: &[u8; 32], plaintext: &[u8]) -> Result<String, String> {
    let mut iv = [0u8; 16];
    OsRng.fill_bytes(&mut iv);
    let ct = Aes256CbcEnc::new(enc_key.into(), &iv.into()).encrypt_padded_vec_mut::<Pkcs7>(plaintext);
    let mut mac = HmacSha256::new_from_slice(mac_key).map_err(|e| e.to_string())?;
    mac.update(&iv);
    mac.update(&ct);
    let tag = mac.finalize().into_bytes();
    Ok(format!("2.{}|{}|{}", B64.encode(iv), B64.encode(&ct), B64.encode(tag)))
}

/// Decrypts a Bitwarden CipherString (Type 2 Encrypt-then-MAC, or legacy Type 0 read-only fallback).
/// Always verifies the HMAC in constant time BEFORE decrypting Type 2 payloads.
pub fn decrypt_cipher_string(enc_key: &[u8; 32], mac_key: &[u8; 32], cipher_str: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let (kind, rest) = cipher_str.split_once('.').ok_or("invalid cipher string")?;
    let parts: Vec<&str> = rest.split('|').collect();
    match kind {
        "2" => {
            if parts.len() != 3 {
                return Err("malformed type 2 cipher string".into());
            }
            let iv = B64.decode(parts[0]).map_err(|e| format!("iv b64: {e}"))?;
            let ct = B64.decode(parts[1]).map_err(|e| format!("ct b64: {e}"))?;
            let tag = B64.decode(parts[2]).map_err(|e| format!("mac b64: {e}"))?;
            if iv.len() != 16 {
                return Err("invalid iv length".into());
            }
            // Encrypt-then-MAC: verify HMAC in constant time BEFORE decrypting.
            let mut mac = HmacSha256::new_from_slice(mac_key).map_err(|e| e.to_string())?;
            mac.update(&iv);
            mac.update(&ct);
            mac.verify_slice(&tag).map_err(|_| "HMAC verification failed (wrong key or tampered data)".to_string())?;
            let iv_arr: [u8; 16] = iv.try_into().map_err(|_| "invalid iv")?;
            let pt = Aes256CbcDec::new(enc_key.into(), &iv_arr.into())
                .decrypt_padded_vec_mut::<Pkcs7>(&ct)
                .map_err(|_| "AES-CBC decrypt failed".to_string())?;
            Ok(Zeroizing::new(pt))
        }
        "0" => {
            // Legacy unauthenticated AES-256-CBC (read-only compatibility for old vaults).
            if parts.len() < 2 {
                return Err("malformed type 0 cipher string".into());
            }
            let iv = B64.decode(parts[0]).map_err(|e| format!("iv b64: {e}"))?;
            let ct = B64.decode(parts[1]).map_err(|e| format!("ct b64: {e}"))?;
            if iv.len() != 16 {
                return Err("invalid iv length".into());
            }
            let iv_arr: [u8; 16] = iv.try_into().map_err(|_| "invalid iv")?;
            let pt = Aes256CbcDec::new(enc_key.into(), &iv_arr.into())
                .decrypt_padded_vec_mut::<Pkcs7>(&ct)
                .map_err(|_| "AES-CBC decrypt failed".to_string())?;
            Ok(Zeroizing::new(pt))
        }
        other => Err(format!("unsupported cipher string type: {other}")),
    }
}

/// Convenience helper: decrypt a UTF-8 CipherString.
pub fn decrypt_string(enc_key: &[u8; 32], mac_key: &[u8; 32], cipher_str: &str) -> Result<Zeroizing<String>, String> {
    let bytes = decrypt_cipher_string(enc_key, mac_key, cipher_str)?;
    let s = String::from_utf8(bytes.to_vec()).map_err(|_| "decrypted text is not valid UTF-8".to_string())?;
    Ok(Zeroizing::new(s))
}

/// Decrypts an RSA-OAEP CipherString (Types 3, 4, 5, 6) used for Bitwarden organization keys.
pub fn decrypt_rsa_cipher_string(private_key_pkcs8_der: &[u8], cipher_str: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let (kind, rest) = cipher_str.split_once('.').ok_or("invalid RSA cipher string")?;
    let ct_b64 = rest.split('|').next().ok_or("missing RSA ciphertext")?;
    let ct = B64.decode(ct_b64).map_err(|e| format!("rsa ct b64: {e}"))?;
    let priv_key = PrivateKey::from_pkcs8_der(private_key_pkcs8_der).map_err(|e| format!("rsa private key: {e}"))?;
    let pt = match kind {
        "3" | "5" => priv_key.decrypt(Oaep::<rsa::sha2::Sha256>::new(), &ct),
        "4" | "6" => priv_key.decrypt(Oaep::<sha1_rsa::Sha1>::new(), &ct),
        other => return Err(format!("unsupported RSA cipher string type: {other}")),
    }
    .map_err(|e| format!("rsa decrypt: {e}"))?;
    Ok(Zeroizing::new(pt))
}

/// Base32 (RFC 4648) decoder for TOTP secrets, ignoring spaces/hyphens/padding.
fn decode_base32(input: &str) -> Result<Vec<u8>, String> {
    let mut bits = 0u64;
    let mut count = 0u32;
    let mut out = Vec::new();
    for ch in input.bytes() {
        let val = match ch {
            b'A'..=b'Z' => ch - b'A',
            b'a'..=b'z' => ch - b'a',
            b'2'..=b'7' => ch - b'2' + 26,
            b'=' | b' ' | b'-' | b'\t' | b'\n' | b'\r' => continue,
            _ => return Err("invalid base32 character".into()),
        };
        bits = (bits << 5) | (val as u64);
        count += 5;
        if count >= 8 {
            count -= 8;
            out.push(((bits >> count) & 0xff) as u8);
        }
    }
    if out.is_empty() {
        return Err("empty TOTP secret".into());
    }
    Ok(out)
}

/// Computes an RFC 6238 TOTP code from either a raw Base32 secret or an `otpauth://totp/...` URI.
/// Returns `(code, seconds_remaining)`.
pub fn totp_now(secret_or_otpauth: &str, unix_secs: u64) -> Result<(String, u64), String> {
    let raw = secret_or_otpauth.trim();
    if raw.is_empty() {
        return Err("no TOTP secret".into());
    }
    let mut secret_str = raw.to_string();
    let mut digits: u32 = 6;
    let mut period: u64 = 30;
    let mut algo = "SHA1".to_string();
    if raw.to_ascii_lowercase().starts_with("otpauth://") {
        let query = raw.split_once('?').map(|(_, q)| q).unwrap_or("");
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                let decoded = urlencoding::decode(v).map(|c| c.into_owned()).unwrap_or_else(|_| v.to_string());
                match k.to_ascii_lowercase().as_str() {
                    "secret" => secret_str = decoded,
                    "digits" => digits = decoded.parse::<u32>().unwrap_or(6).clamp(6, 8),
                    "period" => period = decoded.parse::<u64>().unwrap_or(30).clamp(10, 120),
                    "algorithm" => algo = decoded.to_ascii_uppercase(),
                    _ => {}
                }
            }
        }
    }
    let key = Zeroizing::new(decode_base32(&secret_str)?);
    let counter = (unix_secs / period).to_be_bytes();
    let digest: Vec<u8> = match algo.as_str() {
        "SHA256" => {
            let mut m = HmacSha256::new_from_slice(&key).map_err(|e| e.to_string())?;
            m.update(&counter);
            m.finalize().into_bytes().to_vec()
        }
        "SHA512" => {
            let mut m = HmacSha512::new_from_slice(&key).map_err(|e| e.to_string())?;
            m.update(&counter);
            m.finalize().into_bytes().to_vec()
        }
        _ => {
            let mut m = HmacSha1::new_from_slice(&key).map_err(|e| e.to_string())?;
            m.update(&counter);
            m.finalize().into_bytes().to_vec()
        }
    };
    let offset = (*digest.last().ok_or("empty hmac")? & 0x0f) as usize;
    let bin = ((digest[offset] as u32 & 0x7f) << 24)
        | ((digest[offset + 1] as u32) << 16)
        | ((digest[offset + 2] as u32) << 8)
        | (digest[offset + 3] as u32);
    let modulo = 10u32.pow(digits);
    let code = format!("{:0width$}", bin % modulo, width = digits as usize);
    let remaining = period - (unix_secs % period);
    Ok((code, remaining))
}

/// The EFF's long list of 7,776 words (CC BY 3.0 US), chosen to be easy to type and tell apart.
const WORDS: &str = include_str!("words.txt");

/// Generates a passphrase of random words, each worth 12.9 bits: six make 77.
pub fn generate_passphrase(words: usize) -> String {
    generate_passphrase_opts(words, "-", false, false)
}

/// Generates a configurable EFF Diceware passphrase with custom separator, capitalization, and optional digit.
pub fn generate_passphrase_opts(words: usize, separator: &str, capitalize: bool, include_number: bool) -> String {
    let all: Vec<&str> = WORDS.lines().collect();
    let count = words.clamp(4, 20);
    let sep = if separator.is_empty() { "-" } else { separator };
    let num_at = if include_number { Some(OsRng.gen_range(0..count)) } else { None };
    (0..count)
        .map(|i| {
            let mut w = all[OsRng.gen_range(0..all.len())].to_string();
            if capitalize {
                let mut ch = w.chars();
                if let Some(first) = ch.next() {
                    w = first.to_ascii_uppercase().to_string() + ch.as_str();
                }
            }
            if num_at == Some(i) {
                w.push_str(&OsRng.gen_range(0..10).to_string());
            }
            w
        })
        .collect::<Vec<_>>()
        .join(sep)
}

/// Estimated entropy bits for a Diceware passphrase.
pub fn entropy_bits_passphrase(words: usize, include_number: bool) -> u32 {
    let count = words.clamp(4, 20) as f64;
    let base = count * 7776f64.log2();
    let extra = if include_number { 10f64.log2() } else { 0.0 };
    (base + extra).round() as u32
}

/// Generates a strong random password with at least one character from each enabled class (ambiguous chars omitted).
pub fn generate_password(length: usize, upper: bool, lower: bool, digits: bool, symbols: bool) -> String {
    generate_password_opts(length, upper, lower, digits, symbols, true)
}

fn password_charsets(upper: bool, lower: bool, digits: bool, symbols: bool, avoid_ambiguous: bool) -> Vec<&'static [u8]> {
    const UPPER_CLEAR: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";
    const UPPER_ALL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const LOWER_CLEAR: &[u8] = b"abcdefghijkmnopqrstuvwxyz";
    const LOWER_ALL: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
    const DIGITS_CLEAR: &[u8] = b"23456789";
    const DIGITS_ALL: &[u8] = b"0123456789";
    const SYMBOLS: &[u8] = b"!@#$%^&*()-_=+[]{}";

    let mut sets: Vec<&'static [u8]> = vec![];
    if upper { sets.push(if avoid_ambiguous { UPPER_CLEAR } else { UPPER_ALL }); }
    if lower { sets.push(if avoid_ambiguous { LOWER_CLEAR } else { LOWER_ALL }); }
    if digits { sets.push(if avoid_ambiguous { DIGITS_CLEAR } else { DIGITS_ALL }); }
    if symbols { sets.push(SYMBOLS); }
    if sets.is_empty() {
        sets.push(if avoid_ambiguous { LOWER_CLEAR } else { LOWER_ALL });
        sets.push(if avoid_ambiguous { UPPER_CLEAR } else { UPPER_ALL });
        sets.push(if avoid_ambiguous { DIGITS_CLEAR } else { DIGITS_ALL });
    }
    sets
}

/// Generates a strong random password with configurable character classes and ambiguity avoidance.
pub fn generate_password_opts(length: usize, upper: bool, lower: bool, digits: bool, symbols: bool, avoid_ambiguous: bool) -> String {
    let sets = password_charsets(upper, lower, digits, symbols, avoid_ambiguous);
    let len = length.clamp(8, 128).max(sets.len());
    let mut pool: Vec<u8> = Vec::new();
    for s in &sets {
        pool.extend_from_slice(s);
    }
    let mut out: Vec<u8> = Vec::with_capacity(len);
    for s in &sets {
        let idx = (OsRng.next_u32() as usize) % s.len();
        out.push(s[idx]);
    }
    while out.len() < len {
        let idx = (OsRng.next_u32() as usize) % pool.len();
        out.push(pool[idx]);
    }
    // Fisher-Yates shuffle using OsRng.
    for i in (1..out.len()).rev() {
        let j = (OsRng.next_u32() as usize) % (i + 1);
        out.swap(i, j);
    }
    String::from_utf8(out).unwrap_or_default()
}

/// Estimated entropy bits for a random password generated with the given options.
pub fn entropy_bits_password(length: usize, upper: bool, lower: bool, digits: bool, symbols: bool, avoid_ambiguous: bool) -> u32 {
    let sets = password_charsets(upper, lower, digits, symbols, avoid_ambiguous);
    let pool_len: usize = sets.iter().map(|s| s.len()).sum();
    let len = length.clamp(8, 128).max(sets.len()) as f64;
    (len * (pool_len as f64).log2()).round() as u32
}

/// Multi-label public suffixes and shared hosting domains so e.g. `a.github.io` never matches `b.github.io`.
const MULTI_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "me.uk", "net.uk",
    "com.au", "net.au", "org.au", "edu.au", "gov.au",
    "co.in", "net.in", "org.in", "ac.in", "gov.in", "gen.in", "firm.in",
    "co.jp", "ne.jp", "or.jp", "ac.jp", "go.jp",
    "co.nz", "net.nz", "org.nz",
    "com.br", "net.br", "org.br",
    "com.cn", "net.cn", "org.cn",
    "com.mx", "com.sg", "co.kr", "co.za", "com.tw", "com.hk", "co.id", "com.tr",
    "github.io", "gitlab.io", "pages.dev", "netlify.app", "vercel.app",
    "herokuapp.com", "appspot.com", "blogspot.com", "wordpress.com",
    "firebaseapp.com", "web.app", "workers.dev", "s3.amazonaws.com",
    "azurewebsites.net", "cloudfront.net", "fly.dev", "onrender.com",
    "myshopify.com", "notion.site", "duckdns.org", "ngrok.io", "ngrok-free.app",
];

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}

fn is_ip_addr(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok() || (host.starts_with('[') && host.ends_with(']'))
}

/// Computes the registrable domain (eTLD+1) using our curated multi-label suffix list.
pub fn registrable_domain(host: &str) -> String {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if h.is_empty() || is_ip_addr(&h) || !h.contains('.') {
        return h;
    }
    for sfx in MULTI_SUFFIXES {
        if h == *sfx {
            return h;
        }
        if let Some(prefix) = h.strip_suffix(&format!(".{sfx}")) {
            if let Some(label) = prefix.rsplit('.').next() {
                if !label.is_empty() {
                    return format!("{label}.{sfx}");
                }
            }
        }
    }
    let parts: Vec<&str> = h.split('.').collect();
    if parts.len() >= 2 {
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        h
    }
}

/// Whether `server_url` is allowed for direct Bitwarden/Vaultwarden traffic.
/// HTTPS is required for all remote hosts; HTTP is permitted only on loopback for local testing.
pub fn is_safe_server_url(server_url: &str) -> bool {
    let s = server_url.trim().to_ascii_lowercase();
    if s.starts_with("https://") {
        return true;
    }
    if s.starts_with("http://") {
        let host = crate::address::host(&s);
        return is_loopback_host(&host);
    }
    false
}

/// A host without its leading `www.`: `www.example.com` and `example.com` are one site.
fn bare_host(host: &str) -> String {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    match h.strip_prefix("www.") {
        Some(rest) if rest.contains('.') => rest.to_string(),
        _ => h,
    }
}

/// The name a site is registered under: `example.co.uk` for `a.b.example.co.uk`. None for an IP address, a name of
/// one word, and a name others register under (`co.uk`, `github.io`): those are only themselves.
// ponytail: the list is the one built in; a new ending waits for the next version (until then its last word counts).
fn site_of(host: &str) -> Option<String> {
    static RULES: std::sync::OnceLock<std::collections::HashSet<&'static str>> = std::sync::OnceLock::new();
    let rules = RULES.get_or_init(|| include_str!("suffixes.txt").lines().filter(|l| !l.starts_with("//")).collect());
    let labels: Vec<&str> = host.split('.').collect();
    if host.contains(':') || labels.iter().any(|l| l.is_empty()) || labels.last()?.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // From the longest ending down: `ending` is where the part others register under begins.
    let ending = (0..labels.len())
        .find_map(|i| {
            let (all, rest) = (labels[i..].join("."), labels[i + 1..].join("."));
            if rules.contains(format!("!{all}").as_str()) {
                return Some(i + 1);
            }
            (rules.contains(all.as_str()) || !rest.is_empty() && rules.contains(format!("*.{rest}").as_str())).then_some(i)
        })
        .unwrap_or(labels.len() - 1);
    (ending > 0).then(|| labels[ending - 1..].join("."))
}

/// The host of a saved address, where it isn't the page's own (`www.` aside); else nothing.
pub fn other_host(page_url: &str, saved_uri: &str) -> String {
    let saved = bare_host(&crate::address::host(saved_uri.trim()));
    if saved == bare_host(&crate::address::host(page_url.trim())) { String::new() } else { saved }
}

/// Whether a saved sign-in belongs to a page, by Bitwarden's match modes. 0, the default, is Bitwarden's own: a
/// sign-in saved on `example.com` is offered on `login.example.com` too, and the list says where it is from.
/// 0 = The same site, 1 = Host exact, 2 = StartsWith, 3 = Exact, 4 = Regex, 5 = Never.
pub fn same_site(page_url: &str, saved_uri: &str, match_mode: u8, require_https: bool) -> bool {
    let page = page_url.trim();
    let saved = saved_uri.trim();
    if page.is_empty() || saved.is_empty() || match_mode == 5 {
        return false;
    }
    let page_lower = page.to_ascii_lowercase();
    let page_host = crate::address::host(&page_lower);
    if page_host.is_empty() {
        return false;
    }
    // Enforce HTTPS-only autofill (except loopback test servers).
    if require_https && page_lower.starts_with("http://") && !is_loopback_host(&page_host) {
        return false;
    }
    if !page_lower.starts_with("https://") && !page_lower.starts_with("http://") {
        return false;
    }
    let saved_host = if saved.contains("://") {
        crate::address::host(saved)
    } else {
        crate::address::host(&format!("https://{saved}"))
    };
    match match_mode {
        // The same host, `www.` aside, or another of the same site
        0 => {
            let (page, saved) = (bare_host(&page_host), bare_host(&saved_host));
            // An app's address (`androidapp://com.example.app`) is no website's.
            let web = !saved_uri.contains("://") || saved_uri.trim().to_ascii_lowercase().starts_with("http");
            !saved.is_empty() && (page == saved || web && site_of(&page).is_some_and(|s| site_of(&saved) == Some(s)))
        }
        // Host exact
        1 => !saved_host.is_empty() && page_host == saved_host,
        // StartsWith
        2 => page_lower.starts_with(&saved.to_ascii_lowercase()),
        // Exact
        3 => page_lower.trim_end_matches('/') == saved.to_ascii_lowercase().trim_end_matches('/'),
        // Regex (bounded size to prevent ReDoS)
        4 => regex::RegexBuilder::new(saved)
            .case_insensitive(true)
            .size_limit(64 * 1024)
            .build()
            .map_or(false, |re| re.is_match(page)),
        _ => false,
    }
}

pub const MAX_VTYPE_LEN: usize = 512;

/// Strips control characters (newlines, tabs, NUL, DEL) and caps length so
/// virtual typing can never auto-submit forms or Tab into visible inputs.
pub fn sanitize_virtual_type_input(raw: &str) -> Vec<char> {
    raw.chars().filter(|c| !c.is_control()).take(MAX_VTYPE_LEN).collect()
}

/// Virtual typing only runs on HTTPS or loopback HTTP when `require_https` is on;
/// non-web schemes (`file://`, `search://`, `data:`, `javascript:`, `about:`) are always refused.
pub fn virtual_type_url_allowed(url: &str, require_https: bool) -> bool {
    let u = url.trim().to_ascii_lowercase();
    if u.starts_with("https://") {
        return true;
    }
    if let Some(rest) = u.strip_prefix("http://") {
        if !require_https {
            return true;
        }
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        return host == "localhost"
            || host.starts_with("localhost:")
            || host == "127.0.0.1"
            || host.starts_with("127.0.0.1:")
            || host == "[::1]"
            || host.starts_with("[::1]:");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cipher_string_type2_roundtrip_and_tamper_rejected() {
        let key = random_sym_key();
        let (enc, mac) = split_sym_key(&key);
        let ct = encrypt_type2(&enc, &mac, b"hello vault").unwrap();
        assert!(ct.starts_with("2."));
        let pt = decrypt_string(&enc, &mac, &ct).unwrap();
        assert_eq!(pt.as_str(), "hello vault");

        // Flip a byte in the ciphertext: HMAC must fail BEFORE decrypting.
        let mut tampered = ct.clone();
        let idx = tampered.find('|').unwrap() + 1;
        let ch = if tampered.as_bytes()[idx] == b'A' { 'B' } else { 'A' };
        tampered.replace_range(idx..idx + 1, &ch.to_string());
        assert!(decrypt_string(&enc, &mac, &tampered).is_err());

        // Wrong key must fail.
        let other = random_sym_key();
        let (o_enc, o_mac) = split_sym_key(&other);
        assert!(decrypt_string(&o_enc, &o_mac, &ct).is_err());
    }

    #[test]
    fn bitwarden_kdf_and_hkdf_expand_only() {
        let mk = derive_master_key_pbkdf2("correct horse battery staple", "alice@example.com", 100);
        let hash = derive_master_password_hash(&mk, "correct horse battery staple");
        assert_eq!(B64.decode(hash.as_str()).unwrap().len(), 32);
        let (enc1, mac1) = stretch_master_key(&mk);
        let (enc2, mac2) = stretch_master_key(&mk);
        assert_eq!(*enc1, *enc2);
        assert_eq!(*mac1, *mac2);
        assert_ne!(*enc1, *mac1);

        // Verify HKDF-Expand-only matches direct Hkdf::from_prk.
        let mut direct_enc = [0u8; 32];
        Hkdf::<Sha256>::from_prk(&*mk).unwrap().expand(b"enc", &mut direct_enc).unwrap();
        assert_eq!(*enc1, direct_enc);

        // Argon2id derivation (lightweight params for fast unit test).
        let ak = derive_master_key_argon2id("secret", "bob@example.com", 16, 1, 1).unwrap();
        assert_eq!(ak.len(), 32);
        let ak2 = derive_master_key_argon2id("secret", "bob@example.com", 16, 1, 1).unwrap();
        assert_eq!(*ak, *ak2);
        let ak_diff = derive_master_key_argon2id("secret", "carol@example.com", 16, 1, 1).unwrap();
        assert_ne!(*ak, *ak_diff);
    }

    #[test]
    fn totp_rfc6238_vector() {
        // RFC 6238 Appendix B test secret "12345678901234567890" in Base32 = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"
        let secret = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        let (code, rem) = totp_now(secret, 59).unwrap();
        assert_eq!(code, "287082");
        assert_eq!(rem, 1);

        let uri = "otpauth://totp/Test:alice@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8&period=30&algorithm=SHA1";
        let (code8, _) = totp_now(uri, 59).unwrap();
        assert_eq!(code8, "94287082");
    }

    #[test]
    fn psl_safe_uri_matching_and_https_enforcement() {
        // Each subdomain has its own sign-ins; only `www.` is the site itself.
        assert!(same_site("https://two.example.com/", "https://one.example.com/", 0, true));
        assert!(same_site("https://login.example.com/auth", "https://example.com/", 0, true));
        assert!(same_site("https://example.com/", "one.example.com", 0, true));
        assert_eq!(other_host("https://accounts.google.com/x", "https://www.google.com/"), "google.com");
        assert_eq!(other_host("https://www.google.com/x", "google.com"), "");
        assert!(!same_site("https://example.app/", "androidapp://com.example.app", 0, true));
        // Never across a name others register under, nor between addresses that only look alike.
        for (a, b) in [("a.co.uk", "b.co.uk"), ("a.github.io", "github.io"), ("co.uk", "a.co.uk"), ("127.0.0.1", "10.0.0.1"), ("1.2.3.4", "9.2.3.4"), ("same.localhost", "wide.localhost"),
            ("localhost", "a.localhost"), ("a.foo.ck", "b.foo.ck.evil.net"), ("x.foo.ck", "x.bar.ck"), ("foo.ck", "a.foo.ck"), ("a.xn--55qx5d.cn", "b.xn--55qx5d.cn"), ("evilexample.com", "example.com"), ("a..com", "b..com")] {
            assert!(!same_site(&format!("https://{a}/"), &format!("https://{b}/"), 0, true), "{a} {b}");
            assert!(!same_site(&format!("https://{b}/"), &format!("https://{a}/"), 0, true), "{b} {a}");
        }
        for (a, b) in [("x.a.co.uk", "a.co.uk"), ("a.www.ck", "www.ck"), ("x.a.foo.ck", "y.a.foo.ck"), ("x.a.github.io", "a.github.io"), ("nas.home.arpa.test", "arpa.test")] {
            assert!(same_site(&format!("https://{a}/"), &format!("https://{b}/"), 0, true), "{a} {b}");
        }
        assert!(same_site("https://one.example.com/b", "https://ONE.example.com/a", 0, true));
        assert!(!same_site("https://www.com/", "https://com/", 0, true));
        assert!(same_site("https://example.com/", "https://www.example.com/login", 0, true));
        assert!(!same_site("https://a.github.io/", "https://b.github.io/", 0, true));
        for mode in [0, 1] {
            assert!(!same_site("https://[2001:db8::1]/", "https://[2001:db8::2]/", mode, true));
            assert!(same_site("https://[2001:db8::1]/a", "https://[2001:db8::1]:443/", mode, true));
        }
        assert!(same_site("https://a.github.io/sub", "https://a.github.io/", 0, true));
        assert!(!same_site("https://evil.co.uk/", "https://bank.co.uk/", 0, true));
        assert!(!same_site("https://example.com.evil.net/", "https://example.com/", 0, true));
        // HTTPS enforcement blocks plain http except loopback.
        assert!(!same_site("http://example.com/login", "https://example.com/", 0, true));
        assert!(same_site("http://example.com/login", "https://example.com/", 0, false));
        assert!(same_site("http://127.0.0.1:8766/login.html", "http://127.0.0.1:8766/", 0, true));
        // Host exact mode refuses subdomains.
        assert!(!same_site("https://sub.example.com/", "https://example.com/", 1, true));
        assert!(same_site("https://example.com/b", "https://example.com/a", 1, true));
        // Never mode.
        assert!(!same_site("https://example.com/", "https://example.com/", 5, true));
    }

    #[test]
    fn a_passphrase_is_words_from_the_whole_list() {
        let all: std::collections::HashSet<&str> = WORDS.lines().collect();
        assert_eq!(all.len(), 7776);
        // Four listed words hold a hyphen of their own, so count at least.
        assert!(generate_passphrase(6).split('-').count() >= 6);
        assert!(generate_passphrase(1).split('-').count() >= 4, "never fewer than four");
        assert_ne!(generate_passphrase(6), generate_passphrase(6));
    }

    #[test]
    fn password_generator_honors_classes() {
        let p = generate_password(20, true, true, true, true);
        assert_eq!(p.len(), 20);
        assert!(p.chars().any(|c| c.is_ascii_uppercase()));
        assert!(p.chars().any(|c| c.is_ascii_lowercase()));
        assert!(p.chars().any(|c| c.is_ascii_digit()));
        assert!(p.chars().any(|c| !c.is_ascii_alphanumeric()));
        assert!(!p.chars().any(|c| matches!(c, '0' | '1' | 'O' | 'I' | 'l')));

        let digits_only = generate_password_opts(16, false, false, true, false, false);
        assert_eq!(digits_only.len(), 16);
        assert!(digits_only.chars().all(|c| c.is_ascii_digit()));
        assert!(entropy_bits_password(20, true, true, true, true, true) > entropy_bits_password(16, false, false, true, false, false));

        let phrase = generate_passphrase_opts(5, "_", true, true);
        assert!(phrase.split('_').count() >= 5);
        assert!(phrase.chars().any(|c| c.is_ascii_uppercase()));
        assert!(phrase.chars().any(|c| c.is_ascii_digit()));
        assert!(entropy_bits_passphrase(6, true) > entropy_bits_passphrase(4, false));
    }

    #[test]
    fn virtual_type_sanitizer_strips_controls_and_caps_length() {
        let dirty = "ab\ncd\r\tef\x00gh\x7f!";
        let clean: String = sanitize_virtual_type_input(dirty).into_iter().collect();
        assert_eq!(clean, "abcdefgh!");
        let long = "a".repeat(MAX_VTYPE_LEN + 100);
        assert_eq!(sanitize_virtual_type_input(&long).len(), MAX_VTYPE_LEN);

        assert!(virtual_type_url_allowed("https://bank.example/login", true));
        assert!(virtual_type_url_allowed("http://localhost:8080/login", true));
        assert!(virtual_type_url_allowed("http://127.0.0.1:3000/", true));
        assert!(virtual_type_url_allowed("http://[::1]:5173/auth", true));
        assert!(!virtual_type_url_allowed("http://example.com/login", true));
        assert!(virtual_type_url_allowed("http://example.com/login", false));
        assert!(!virtual_type_url_allowed("file:///etc/passwd", false));
        assert!(!virtual_type_url_allowed("search://passwords", false));
        assert!(!virtual_type_url_allowed("data:text/html,hi", false));
        assert!(!virtual_type_url_allowed("javascript:alert(1)", false));
        assert!(!virtual_type_url_allowed("about:blank", false));
        assert!(!virtual_type_url_allowed("", false));
    }
}
