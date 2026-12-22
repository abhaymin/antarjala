// Have I Been Pwned (HIBP) k-anonymity password breach checker.
// Pure-Rust RFC 3174 SHA-1 (no extra crates). Only the first 5 uppercase hex chars
// of a password's SHA-1 hash ever leave this device, with `Add-Padding: true`.

use std::collections::HashMap;

pub const DEFAULT_BASE: &str = "https://api.pwnedpasswords.com";

#[inline]
fn rotl(x: u32, n: u32) -> u32 {
    (x << n) | (x >> (32 - n))
}

/// Pure-Rust RFC 3174 SHA-1 returning 40 uppercase hex characters.
pub fn sha1_hex_upper(input: &[u8]) -> String {
    let mut h0: u32 = 0x6745_2301;
    let mut h1: u32 = 0xEFCD_AB89;
    let mut h2: u32 = 0x98BA_DCFE;
    let mut h3: u32 = 0x1032_5476;
    let mut h4: u32 = 0xC3D2_E1F0;

    let bit_len = (input.len() as u64) * 8;
    let mut msg = Vec::with_capacity(input.len() + 72);
    msg.extend_from_slice(input);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            let j = i * 4;
            w[i] = u32::from_be_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        for i in 16..80 {
            w[i] = rotl(w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16], 1);
        }

        let (mut a, mut b, mut c, mut d, mut e) = (h0, h1, h2, h3, h4);
        for (i, &wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A82_7999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1u32),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDCu32),
                _ => (b ^ c ^ d, 0xCA62_C1D6u32),
            };
            let temp = rotl(a, 5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(wi);
            e = d;
            d = c;
            c = rotl(b, 30);
            b = a;
            a = temp;
        }

        h0 = h0.wrapping_add(a);
        h1 = h1.wrapping_add(b);
        h2 = h2.wrapping_add(c);
        h3 = h3.wrapping_add(d);
        h4 = h4.wrapping_add(e);
    }

    format!("{h0:08X}{h1:08X}{h2:08X}{h3:08X}{h4:08X}")
}

/// Parses an HIBP `/range/{prefix5}` body and returns the breach count for `suffix_upper` (0 if absent or padded).
pub fn parse_range_response(body: &str, suffix_upper: &str) -> u64 {
    let target = suffix_upper.trim().to_ascii_uppercase();
    for line in body.lines() {
        let Some((suf, cnt)) = line.trim().split_once(':') else { continue };
        if suf.trim().eq_ignore_ascii_case(&target) {
            return cnt.trim().parse::<u64>().unwrap_or(0);
        }
    }
    0
}

fn fetch_range(agent: &ureq::Agent, base_url: &str, prefix: &str) -> Result<String, String> {
    let base = base_url.trim_end_matches('/');
    let url = format!("{base}/range/{prefix}");
    let mut resp = agent
        .get(&url)
        .header("Add-Padding", "true")
        .header("User-Agent", "Antarjala-HIBP-Check")
        .call()
        .map_err(|e| format!("Could not reach Have I Been Pwned: {e}"))?;
    let status = resp.status().as_u16();
    if status != 200 {
        return Err(format!("Have I Been Pwned returned HTTP {status}"));
    }
    resp.body_mut().read_to_string().map_err(|e| format!("Failed reading breach response: {e}"))
}

/// Checks one password against a custom HIBP-compatible base URL using k-anonymity.
pub fn check_password_with_base(base_url: &str, password: &str) -> Result<u64, String> {
    if password.is_empty() {
        return Ok(0);
    }
    let hex = sha1_hex_upper(password.as_bytes());
    let (prefix, suffix) = hex.split_at(5);
    let agent = crate::bitwarden::build_agent("")?;
    let body = fetch_range(&agent, base_url, prefix)?;
    Ok(parse_range_response(&body, suffix))
}

/// Checks one password against Have I Been Pwned using k-anonymity.
pub fn check_password(password: &str) -> Result<u64, String> {
    check_password_with_base(DEFAULT_BASE, password)
}

/// Audits `(entry_id, password)` pairs against a base URL, caching 5-char prefixes across the batch.
pub fn audit_entries_with_base(base_url: &str, entries: &[(String, String)]) -> Result<HashMap<String, u64>, String> {
    let mut cache: HashMap<String, String> = HashMap::new();
    let mut out: HashMap<String, u64> = HashMap::with_capacity(entries.len());
    let agent = crate::bitwarden::build_agent("")?;
    for (id, pass) in entries {
        if pass.is_empty() {
            continue;
        }
        let hex = sha1_hex_upper(pass.as_bytes());
        let (prefix, suffix) = hex.split_at(5);
        let body = if let Some(cached) = cache.get(prefix) {
            cached
        } else {
            let fetched = fetch_range(&agent, base_url, prefix)?;
            cache.insert(prefix.to_string(), fetched);
            cache.get(prefix).unwrap()
        };
        out.insert(id.clone(), parse_range_response(body, suffix));
    }
    Ok(out)
}

/// Audits `(entry_id, password)` pairs against Have I Been Pwned using k-anonymity.
pub fn audit_entries(entries: &[(String, String)]) -> Result<HashMap<String, u64>, String> {
    audit_entries_with_base(DEFAULT_BASE, entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    #[test]
    fn sha1_matches_rfc3174_vectors() {
        assert_eq!(sha1_hex_upper(b""), "DA39A3EE5E6B4B0D3255BFEF95601890AFD80709");
        assert_eq!(sha1_hex_upper(b"abc"), "A9993E364706816ABA3E25717850C26C9CD0D89D");
        assert_eq!(sha1_hex_upper(b"password"), "5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8");
    }

    #[test]
    fn k_anonymity_range_lookup_against_local_mock() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(vec![]));
        let seen_bg = Arc::clone(&seen);

        let handle = std::thread::spawn(move || {
            for _ in 0..2 {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                seen_bg.lock().unwrap().push(req.clone());
                let body = if req.starts_with("GET /range/5BAA6 ") {
                    "00000000000000000000000000000000000:0\r\n1E4C9B93F3F0682250B6CF8331B7EE68FD8:987654\r\n"
                } else {
                    "00000000000000000000000000000000000:0\r\n"
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let base = format!("http://{addr}");
        let entries = vec![
            ("id1".to_string(), "password".to_string()),
            ("id2".to_string(), "password".to_string()), // same 5-char prefix -> must hit cache
            ("id3".to_string(), "a-unique-very-safe-passphrase-2026!".to_string()),
            ("id4".to_string(), String::new()), // empty skipped
        ];
        let res = audit_entries_with_base(&base, &entries).unwrap();
        let _ = handle.join();

        assert_eq!(res.get("id1"), Some(&987654));
        assert_eq!(res.get("id2"), Some(&987654));
        assert_eq!(res.get("id3"), Some(&0));
        assert!(!res.contains_key("id4"));

        let reqs = seen.lock().unwrap();
        assert_eq!(reqs.len(), 2, "prefix should be cached across duplicate passwords");
        assert!(reqs[0].starts_with("GET /range/5BAA6 "));
        assert!(reqs[0].to_ascii_lowercase().contains("add-padding: true"));
        assert!(!reqs[0].contains("1E4C9B93F3F0682250B6CF8331B7EE68FD8"));
        assert!(!reqs[0].contains("password"));
    }
}
