//! Logins from the file another password manager exports: a CSV by the names of its columns, never by their places
//! (Chrome and Google, Apple, Firefox, 1Password, Bitwarden, Proton Pass, Dashlane, LastPass, NordPass, RoboForm, Zoho,
//! KeePassXC, KeePass), or Bitwarden's plain JSON. Reads only; `vault::add_new` keeps what is new.
use crate::vault::{VaultEntry, VaultUri};
use serde_json::Value;

/// What a file held.
#[derive(Default)]
pub struct Found {
    pub logins: Vec<VaultEntry>,
    /// Rows left out: notes, cards, logins with no password or no site, which nothing here could fill.
    pub left: usize,
}

// What is said when a file can't be read. In the language files too.
pub const LOCKED: &str = "That file is locked with a password. Export it again without one";
pub const ZIP: &str = "That is a ZIP file. Open it and choose the CSV with your logins";
pub const KDBX: &str = "That is a KeePass database. Export it as CSV, or connect to KeePassXC instead";
pub const UNKNOWN: &str = "No logins found. Choose a CSV exported by your password manager, or Bitwarden's JSON";
pub const BIG: &str = "That file is too big to be a list of logins";
const MOST: u64 = 32 * 1024 * 1024;

pub fn read_file(path: &std::path::Path) -> Result<Found, String> {
    use std::io::Read;
    let mut bytes = zeroize::Zeroizing::new(vec![]);
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    f.take(MOST + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MOST {
        return Err(BIG.into());
    }
    read(&bytes)
}

pub fn read(bytes: &[u8]) -> Result<Found, String> {
    if bytes.starts_with(b"PK\x03\x04") {
        return Err(ZIP.into());
    }
    if bytes.starts_with(&[0x03, 0xd9, 0xa2, 0x9a]) {
        return Err(KDBX.into());
    }
    let wide = |le: bool| {
        let units: Vec<u16> = bytes[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        String::from_utf16(&units).map_err(|_| UNKNOWN.to_string())
    };
    let text = zeroize::Zeroizing::new(match bytes {
        [0xff, 0xfe, ..] => wide(true)?,
        [0xfe, 0xff, ..] => wide(false)?,
        // A letter in the old Windows alphabet would be lost, and with it a password: refused, not guessed at.
        _ => std::str::from_utf8(bytes).map_err(|_| UNKNOWN.to_string())?.trim_start_matches('\u{feff}').to_string(),
    });
    let found = if text.trim_start().starts_with('{') { json(&text)? } else { csv(&text)? };
    if found.logins.is_empty() && found.left == 0 { Err(UNKNOWN.into()) } else { Ok(found) }
}

fn keep(out: &mut Found, mut e: VaultEntry) {
    e.uris.retain(|u| !u.uri.starts_with("android") && !u.uri.starts_with("chrome://") && u.uri != "http://sn" && !crate::address::host(&u.uri).is_empty());
    for u in &mut e.uris {
        if !u.uri.contains("://") {
            u.uri = format!("https://{}", u.uri);
        }
    }
    if e.uris.is_empty() || e.pass.is_empty() { out.left += 1 } else { out.logins.push(e) }
}

fn json(text: &str) -> Result<Found, String> {
    let v: Value = serde_json::from_str(text).map_err(|_| UNKNOWN.to_string())?;
    if v["encrypted"] == true {
        return Err(LOCKED.into());
    }
    let mut out = Found::default();
    for it in v["items"].as_array().ok_or(UNKNOWN)? {
        let (l, s) = (&it["login"], |v: &Value| v.as_str().unwrap_or("").to_string());
        let uris = l["uris"].as_array().into_iter().flatten().map(|u| VaultUri { uri: s(&u["uri"]), match_mode: u["match"].as_u64().unwrap_or(0) as u8 }).collect();
        // Not a login, or one in Bitwarden's bin.
        if it["type"].as_u64() != Some(1) || !it["deletedDate"].is_null() {
            out.left += 1;
            continue;
        }
        keep(&mut out, VaultEntry { name: s(&it["name"]), uris, user: s(&l["username"]), pass: s(&l["password"]), totp: s(&l["totp"]), notes: s(&it["notes"]), favorite: it["favorite"] == true, ..Default::default() });
    }
    Ok(out)
}

/// Rows of cells. A cell in quotes may hold the mark between cells, line ends and, doubled, a quote; `slashed` where `\"` is one.
fn cells(text: &str, between: char, slashed: bool) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted, mut any) = (vec![], vec![], String::new(), false, false);
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\\' if slashed && quoted && matches!(it.peek(), Some('"' | '\\')) => cell.push(it.next().unwrap()),
            '"' if quoted && it.peek() == Some(&'"') && !slashed => cell.push(it.next().unwrap()),
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => (quoted, any) = (true, true),
            c if c == between && !quoted => {
                row.push(std::mem::take(&mut cell));
                any = true;
            }
            '\r' if !quoted && it.peek() == Some(&'\n') => {}
            '\n' | '\r' if !quoted => {
                if any || !cell.is_empty() {
                    row.push(std::mem::take(&mut cell));
                    rows.push(std::mem::take(&mut row));
                }
                any = false;
            }
            c => cell.push(c),
        }
    }
    if any || !cell.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

fn csv(text: &str) -> Result<Found, String> {
    let first = text.lines().next().unwrap_or("");
    let between = [',', ';', '\t'].into_iter().max_by_key(|c| (first.matches(*c).count(), *c == ',')).unwrap();
    let mut rows = cells(text, between, first.to_lowercase().contains("login name")).into_iter();
    let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.trim().to_lowercase()).collect();
    let at = |names: &[&str]| -> Vec<usize> { names.iter().filter_map(|n| head.iter().position(|h| h == n)).collect() };
    let name = at(&["title", "name", "password name", "account"]);
    let user = at(&["username", "login_username", "login name", "login", "user name", "email", "username2", "username3"]);
    let pass = at(&["password", "login_password", "pwd"]);
    let site = at(&["url", "login_uri", "website", "web site", "password url", "hostname", "matchurl", "autofillurls", "additional_urls"]);
    let code = at(&["otpauth", "login_totp", "totp", "otpurl", "otpsecret"]);
    let note = at(&["notes", "note", "comments", "extra"]);
    let (kind, secret) = (at(&["type"]), at(&["secretdata"]));
    if site.is_empty() || pass.is_empty() && secret.is_empty() {
        return Err(UNKNOWN.into());
    }
    // RoboForm puts a mark before a value a spreadsheet would take for a formula.
    let marked = head.iter().any(|h| h == "matchurl");
    let mut out = Found::default();
    for r in rows {
        let get = |of: &[usize]| {
            let v = of.iter().filter_map(|i| r.get(*i)).find(|v| !v.is_empty()).cloned().unwrap_or_default();
            match v.strip_prefix('\'') {
                Some(rest) if marked && rest.starts_with(['@', '\'']) => rest.to_string(),
                _ => v,
            }
        };
        if !matches!(get(&kind).to_lowercase().as_str(), "" | "login" | "password") {
            out.left += 1;
            continue;
        }
        let mut uris: Vec<VaultUri> = vec![];
        for cell in site.iter().filter_map(|i| r.get(*i)) {
            // One, several with commas between, or a JSON list of them.
            let list: Vec<String> = match serde_json::from_str::<Value>(cell) {
                Ok(Value::Array(l)) => l.iter().filter_map(|u| u.as_str().or(u["url"].as_str()).map(str::to_string)).collect(),
                Ok(Value::Object(o)) => o.keys().cloned().collect(),
                _ => cell.split(',').fold(vec![], |mut l: Vec<String>, part| {
                    match l.last_mut() {
                        Some(was) if !part.contains("://") => *was += &format!(",{part}"),
                        _ => l.push(part.to_string()),
                    }
                    l
                }),
            };
            for u in list.iter().map(|u| u.trim()).filter(|u| !u.is_empty()) {
                if !uris.iter().any(|h| h.uri == u) {
                    uris.push(VaultUri { uri: u.to_string(), match_mode: 0 });
                }
            }
        }
        // Zoho: `User Name:ann` and `Password:…`, a line each, in one cell.
        let secret = get(&secret);
        let line = |k: &str| secret.lines().filter_map(|l| l.split_once(':')).find(|(h, _)| h.trim().eq_ignore_ascii_case(k)).map(|(_, v)| v.to_string()).unwrap_or_default();
        let or = |a: String, b: &str| if a.is_empty() { line(b) } else { a };
        keep(&mut out, VaultEntry { name: get(&name), uris, user: or(get(&user), "user name"), pass: or(get(&pass), "password"), totp: get(&code), notes: get(&note), ..Default::default() });
    }
    Ok(out)
}

/// The file Google, Apple, 1Password, Bitwarden, KeePassXC and the other of our browsers bring in: a line for each site.
pub fn csv_of(logins: &[VaultEntry]) -> String {
    let cell = |s: &str| if s.contains(['"', ',', '\n', '\r']) || s.trim() != s { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = String::from("Title,URL,Username,Password,Notes,OTPAuth\n");
    for e in logins {
        let code = match e.totp.trim() {
            "" => String::new(),
            t if t.contains("://") => t.into(),
            t => format!("otpauth://totp/{}?secret={}", urlencoding::encode(&e.name), t.replace(' ', "")),
        };
        for u in &e.uris {
            let line = [&e.name, &u.uri, &e.user, &e.pass, &e.notes, &code].map(|s| cell(s)).join(",");
            out += &line;
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_goes_out_comes_back() {
        let e = VaultEntry { name: "A, \"b\"".into(), uris: vec![VaultUri { uri: "https://a.example/".into(), match_mode: 0 }, VaultUri { uri: "https://b.example/".into(), match_mode: 0 }], user: "ann".into(), pass: " p,\"w\\\n=1 ".into(), totp: "GEZD GNBV".into(), notes: "x\ny".into(), ..Default::default() };
        let back = read(csv_of(&[e.clone()]).as_bytes()).unwrap().logins;
        assert_eq!(back.len(), 2);
        assert_eq!((&back[1].name, &back[1].user, &back[1].pass, &back[1].notes), (&e.name, &e.user, &e.pass, &e.notes));
        assert_eq!((back[0].uris[0].uri.as_str(), back[1].uris[0].uri.as_str()), ("https://a.example/", "https://b.example/"));
        assert!(back[0].totp.ends_with("?secret=GEZDGNBV"));
        assert!(crate::crypto::totp_now(&back[0].totp, 59).is_ok());
    }

    fn one(text: &str) -> (String, String, String, String, String) {
        let f = read(text.as_bytes()).unwrap_or_else(|e| panic!("{e}: {text}"));
        assert_eq!(f.logins.len(), 1, "{text}");
        let e = &f.logins[0];
        (e.uris.iter().map(|u| u.uri.as_str()).collect::<Vec<_>>().join(" "), e.user.clone(), e.pass.clone(), e.totp.clone(), e.notes.clone())
    }

    #[test]
    fn every_managers_columns_are_known() {
        let is = |t: &str, site: &str, code: &str, note: &str| assert_eq!(one(t), (site.into(), "ann".into(), "p,\"w ".into(), code.into(), note.into()), "{t}");
        let u = "https://a.example/";
        is("name,url,username,password,note\r\na.example,https://a.example/,ann,\"p,\"\"w \",\"two\nlines\"\r\n", u, "", "two\nlines"); // Google
        is("\u{feff}\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\"\n\"https://a.example/\",\"ann\",\"p,\"\"w \",\"\",\"\"", u, "", ""); // Firefox
        is("Title,URL,Username,Password,Notes,OTPAuth\nA,https://a.example/,ann,\"p,\"\"w \",n,otpauth://totp/x?secret=AB", u, "otpauth://totp/x?secret=AB", "n"); // Apple
        is("Title,Url,Username,Password,OTPAuth,Favorite,Archived,Tags,Notes\nA,https://a.example/,ann,\"p,\"\"w \",AB,false,false,,n", u, "AB", "n"); // 1Password
        is("folder,favorite,type,name,notes,fields,reprompt,archivedDate,login_uri,login_username,login_password,login_totp\n,,login,A,n,,0,,\"https://a.example/,https://b.example/x?q=1,2\",ann,\"p,\"\"w \",AB", "https://a.example/ https://b.example/x?q=1,2", "AB", "n"); // Bitwarden
        is("type,name,url,autofillUrls,email,username,password,note,totp,createTime,modifyTime,vault\nlogin,A,https://a.example/,,x@example,ann,\"p,\"\"w \",n,AB,1,1,Personal", u, "AB", "n"); // Proton
        is("username,username2,username3,title,password,note,url,category,otpUrl\nann,,,A,\"p,\"\"w \",n,https://a.example/,,AB", u, "AB", "n"); // Dashlane
        is("url,username,password,totp,extra,name,grouping,fav\nhttps://a.example/,ann,\"p,\"\"w \",AB,n,A,,0", u, "AB", "n"); // LastPass
        is("name,url,additional_urls,username,password,note,cardholdername,type\nA,https://a.example/,\"[\"\"https://b.example/\"\"]\",ann,\"p,\"\"w \",n,,password", "https://a.example/ https://b.example/", "", "n"); // NordPass
        is("Name,Url,MatchUrl,Login,Pwd,Note,Folder,RfFieldsV2\nA,https://a.example/,https://a.example/,ann,\"p,\"\"w \",n,/,", u, "", "n"); // RoboForm
        is("\"Password Name\",\"Description\",\"Password URL\",\"SecretData\",\"Notes\",\"TOTP\"\n\"A\",\"\",\"https://a.example/\",\"SecretType:Web Account\nUser Name:ann\nPassword:p,\"\"w \",\"n\",\"AB\"", u, "AB", "n"); // Zoho
        is("\"Group\",\"Title\",\"Username\",\"Password\",\"URL\",\"Notes\",\"TOTP\",\"Icon\"\n\"Root\",\"A\",\"ann\",\"p,\"\"w \",\"https://a.example/\",\"n\",\"AB\",\"0\"", u, "AB", "n"); // KeePassXC
        is("\"Account\",\"Login Name\",\"Password\",\"Web Site\",\"Comments\"\n\"A\",\"ann\",\"p,\\\"w \",\"https://a.example/\",\"n\"", u, "", "n"); // KeePass
        is("name;url;username;password\nA;a.example;ann;\"p,\"\"w \"", "https://a.example", "", ""); // saved again by a spreadsheet
        is(r#"{"encrypted":false,"items":[{"type":1,"name":"A","notes":"n","login":{"username":"ann","password":"p,\"w ","totp":"AB","uris":[{"match":null,"uri":"https://a.example/"}]}},{"type":2,"name":"note"}]}"#, u, "AB", "n");
        assert_eq!(one("Name,Url,MatchUrl,Login,Pwd,Note\nA,https://a.example/,,ann,'@x,").2, "@x");
        // A password that begins with that mark elsewhere is itself.
        assert_eq!(one("url,username,password\nhttps://a.example/,ann,'@x").2, "'@x");
    }

    #[test]
    fn what_is_no_login_is_counted_and_what_is_no_list_is_refused() {
        let f = read(b"url,username,password,extra\nhttp://sn,,,a note\nandroid://x@com.app/,ann,p,\nhttps://a.example/,ann,,\nhttps://a.example/,ann,p,\n").unwrap();
        assert_eq!((f.logins.len(), f.left), (1, 3));
        let no = |b: &[u8]| read(b).err().unwrap();
        assert_eq!(no(b"PK\x03\x04rest"), ZIP);
        assert_eq!(no(&[3, 0xd9, 0xa2, 0x9a, 0x67]), KDBX);
        assert_eq!(no(br#"{"encrypted":true,"data":"x"}"#), LOCKED);
        for b in [&b"hello"[..], b"", b"a,b\n1,2", b"https://a.example/,ann,p\n", b"{}", b"{\"a\":1}", b"url,password\nhttps://a.example/,p\xe9", b"\xff\xfe\x00"] {
            assert_eq!(no(b), UNKNOWN);
        }
        let wide: Vec<u8> = [0xff, 0xfe].into_iter().chain("url,username,password\nhttps://a.example/,ann,é".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert_eq!(read(&wide).unwrap().logins[0].pass, "é");
    }
}
