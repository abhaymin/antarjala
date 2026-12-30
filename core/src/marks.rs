//! Bookmarks to and from other browsers: the HTML file every browser exports and imports, Chrome's own file, the copy
//! Firefox keeps of its bookmarks, and the file of the other of our two browsers. Reads other browsers' files, never writes them.
use crate::store::{self, Bookmark};
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const UNKNOWN: &str = "No bookmarks found. Choose the HTML file your browser exported";
const MOST: u64 = 64 * 1024 * 1024;

fn bytes(path: &Path) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut out = vec![];
    std::fs::File::open(path).and_then(|f| f.take(MOST).read_to_end(&mut out)).map_err(|e| e.to_string())?;
    Ok(out)
}

/// A file of bookmarks, whichever of the kinds above it is.
pub fn read_file(path: &Path) -> Result<Vec<Bookmark>, String> {
    let marks = read(&bytes(path)?);
    if marks.is_empty() { Err(UNKNOWN.into()) } else { Ok(marks) }
}

pub fn read(b: &[u8]) -> Vec<Bookmark> {
    let unpacked = b.strip_prefix(b"mozLz40\0").map(|b| lz4(b).unwrap_or_default());
    let text = String::from_utf8_lossy(unpacked.as_deref().unwrap_or(b));
    let text = text.trim_start_matches('\u{feff}').trim_start();
    let mut out = vec![];
    if text.starts_with(['{', '[']) {
        let Ok(v) = serde_json::from_str::<Value>(text) else { return out };
        if let Some(list) = v.as_array() {
            out = list.iter().filter_map(|b| serde_json::from_value(b.clone()).ok()).collect(); // ours
        } else if let Some(roots) = v["roots"].as_object() {
            roots.values().for_each(|r| chrome(r, "", 0, &mut out));
        } else {
            v["children"].as_array().into_iter().flatten().filter(|r| r["root"] != "tagsFolder").for_each(|r| firefox(r, "", 0, &mut out));
        }
    } else {
        out = html(text);
    }
    // Only what a page can be opened from: no javascript:, no place: (Firefox's own searches).
    out.retain(|m: &Bookmark| ["http://", "https://", "file://", "ftp://"].iter().any(|s| m.url.get(..s.len()).is_some_and(|u| u.eq_ignore_ascii_case(s))));
    let mut seen = std::collections::HashSet::new();
    out.retain(|m| seen.insert(m.url.clone()));
    out
}

fn inside(folder: &str, name: &str) -> String {
    // A folder's own "/" would read as a folder in a folder.
    let name = name.trim().replace('/', "∕");
    if folder.is_empty() || name.is_empty() { format!("{folder}{name}") } else { format!("{folder}/{name}") }
}

const DEEP: usize = 64;

fn chrome(n: &Value, folder: &str, deep: usize, out: &mut Vec<Bookmark>) {
    let s = |k: &str| n[k].as_str().unwrap_or("").to_string();
    if n["type"] == "url" {
        out.push(Bookmark { url: s("url"), title: s("name"), folder: folder.into() });
    } else if deep < DEEP {
        let inner = inside(folder, &s("name"));
        n["children"].as_array().into_iter().flatten().for_each(|c| chrome(c, &inner, deep + 1, out));
    }
}

fn firefox(n: &Value, folder: &str, deep: usize, out: &mut Vec<Bookmark>) {
    let s = |k: &str| n[k].as_str().unwrap_or("").to_string();
    if n["uri"].is_string() {
        out.push(Bookmark { url: s("uri"), title: s("title"), folder: folder.into() });
    } else if deep < DEEP {
        let name = match n["root"].as_str() {
            Some("toolbarFolder") => "Bookmarks Toolbar".into(),
            Some("bookmarksMenuFolder") => "Bookmarks Menu".into(),
            Some("unfiledBookmarksFolder") => "Other Bookmarks".into(),
            Some("mobileFolder") => "Mobile Bookmarks".into(),
            _ => s("title"),
        };
        let inner = inside(folder, &name);
        n["children"].as_array().into_iter().flatten().for_each(|c| firefox(c, &inner, deep + 1, out));
    }
}

/// The block Firefox packs its copies in: four bytes of length, then runs of letters and of repeats.
fn lz4(b: &[u8]) -> Option<Vec<u8>> {
    let size = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
    if size as u64 > MOST {
        return None;
    }
    let (mut out, mut i) = (Vec::with_capacity(size), 4);
    let long = |mut n: usize, i: &mut usize| -> Option<usize> {
        if n == 15 {
            loop {
                let more = *b.get(*i)?;
                *i += 1;
                n += more as usize;
                if more != 255 { break }
            }
        }
        Some(n)
    };
    while i < b.len() {
        let token = b[i] as usize;
        i += 1;
        let letters = long(token >> 4, &mut i)?;
        out.extend_from_slice(b.get(i..i.checked_add(letters)?)?);
        i += letters;
        if i >= b.len() { break }
        let back = u16::from_le_bytes(b.get(i..i + 2)?.try_into().ok()?) as usize;
        i += 2;
        let repeat = long(token & 15, &mut i)? + 4;
        let from = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + repeat > size { return None }
        for k in 0..repeat { out.push(out[from + k]) }
    }
    (out.len() == size).then_some(out)
}

fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out += &rest[..at];
        rest = &rest[at..];
        let end = rest.char_indices().take(12).find(|(_, c)| *c == ';').map(|(i, _)| i);
        let said = end.and_then(|e| match &rest[1..e] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            n => n.strip_prefix('#').and_then(|n| match n.strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16).ok(), None => n.parse().ok() }).and_then(char::from_u32),
        });
        match (said, end) {
            (Some(c), Some(e)) => { out.push(c); rest = &rest[e + 1..] }
            _ => { out.push('&'); rest = &rest[1..] }
        }
    }
    out + rest
}

/// `<H3>` names the `<DL>` after it, which holds `<A HREF>`s and more of the same (Netscape's file, which all still write).
fn html(text: &str) -> Vec<Bookmark> {
    let tag = regex::Regex::new(r#"(?is)<(/?)(h3|dl|a)\b((?:[^>"']|"[^"]*"|'[^']*')*)>"#).unwrap();
    let href = regex::Regex::new(r#"(?is)\bhref\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))"#).unwrap();
    let strip = regex::Regex::new(r"(?s)<[^>]*>").unwrap();
    // What stands between an opening tag's end and the next tag "<": the name.
    let said = |from: usize, close: &str| {
        let rest = &text[from..];
        let low = rest.bytes().collect::<Vec<_>>();
        let end = low.windows(close.len()).position(|w| w.eq_ignore_ascii_case(close.as_bytes())).unwrap_or(rest.find('<').unwrap_or(rest.len()));
        plain(strip.replace_all(&rest[..end], "").trim())
    };
    let (mut out, mut folders, mut next) = (vec![], vec![String::new()], None::<String>);
    for c in tag.captures_iter(text) {
        let (shut, end) = (!c[1].is_empty(), c.get(0).unwrap().end());
        match (c[2].to_lowercase().as_str(), shut) {
            ("h3", false) => next = Some(said(end, "</h3>")),
            ("dl", false) => {
                let here = folders.last().cloned().unwrap_or_default();
                folders.push(next.take().map_or(here.clone(), |n| inside(&here, &n)));
            }
            ("dl", true) => { folders.pop(); }
            ("a", false) => {
                let Some(u) = href.captures(&c[3]) else { continue };
                let url = plain((1..4).find_map(|i| u.get(i)).map_or("", |m| m.as_str()).trim());
                out.push(Bookmark { url, title: said(end, "</a>"), folder: folders.last().cloned().unwrap_or_default() });
            }
            _ => {}
        }
    }
    out
}

/// The same file, for any browser to bring in.
pub fn write(marks: &[Bookmark]) -> String {
    let safe = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let mut out = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Bookmarks</TITLE>\n<H1>Bookmarks</H1>\n<DL><p>\n");
    // Each folder's own first, then the folders in it, so one that is met again isn't opened twice.
    fn put(out: &mut String, marks: &[(Vec<&str>, &Bookmark)], deep: usize, safe: &dyn Fn(&str) -> String) {
        for (_, m) in marks.iter().filter(|(f, _)| f.len() == deep) {
            *out += &format!("<DT><A HREF=\"{}\">{}</A>\n", safe(&m.url), safe(if m.title.is_empty() { &m.url } else { &m.title }));
        }
        let mut names: Vec<&str> = vec![];
        for (f, _) in marks.iter().filter(|(f, _)| f.len() > deep) {
            if !names.contains(&f[deep]) { names.push(f[deep]) }
        }
        for name in names {
            let of: Vec<_> = marks.iter().filter(|(f, _)| f.get(deep) == Some(&name)).cloned().collect();
            *out += &format!("<DT><H3>{}</H3>\n<DL><p>\n", safe(name));
            put(out, &of, deep + 1, safe);
            *out += "</DL><p>\n";
        }
    }
    let all: Vec<(Vec<&str>, &Bookmark)> = marks.iter().map(|m| (m.folder.split('/').filter(|f| !f.is_empty()).take(DEEP).collect(), m)).collect();
    put(&mut out, &all, 0, &safe);
    out + "</DL><p>\n"
}

/// Every other browser on this computer with bookmarks: all of Chrome's kind (each profile), Firefox's kind, and ours.
/// `me`: the folder this browser keeps its own in, which is left out.
pub fn nearby(me: &Path) -> Vec<(String, Vec<Bookmark>)> {
    nearby_in(me, places())
}

fn nearby_in(me: &Path, (chromes, foxes, ours): (At, At, At)) -> Vec<(String, Vec<Bookmark>)> {
    let mut found: Vec<(String, Vec<Bookmark>)> = vec![];
    let mut add = |name: &str, marks: Vec<Bookmark>| {
        if marks.is_empty() { return }
        // Two profiles of one browser: "Chrome", "Chrome 2".
        let n = found.iter().filter(|(f, _)| f == name || f.strip_prefix(name).is_some_and(|r| r.trim_start().parse::<u32>().is_ok())).count();
        found.push((if n == 0 { name.to_string() } else { format!("{name} {}", n + 1) }, marks));
    };
    let of = |p: &Path| bytes(p).map(|b| read(&b)).unwrap_or_default();
    for (name, dir) in ours {
        if dir != me && std::fs::canonicalize(&dir).ok() != std::fs::canonicalize(me).ok() {
            add(name, of(&dir.join("bookmarks.json")));
        }
    }
    for (name, dir) in chromes {
        let mut at: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n == "Default" || n.starts_with("Profile "))).collect();
        at.sort();
        at.iter().for_each(|p| add(name, of(&p.join("Bookmarks"))));
    }
    for (name, dir) in foxes {
        let mut at: Vec<PathBuf> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path().join("bookmarkbackups")).filter(|p| p.is_dir()).collect();
        at.sort();
        for p in at {
            // The names begin with the day: the last is the newest. Firefox makes one a day.
            let newest = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().contains(".json")).max();
            add(name, newest.map(|p| of(&p)).unwrap_or_default());
        }
    }
    found
}

type At = Vec<(&'static str, PathBuf)>;

fn places() -> (At, At, At) {
    let home = store::user_home();
    let under = |base: PathBuf, all: &[(&'static str, &str)]| -> At { all.iter().map(|(n, p)| (*n, base.join(p))).collect() };
    if cfg!(target_os = "macos") {
        let s = home.join("Library/Application Support");
        (
            under(s.clone(), &[("Chrome", "Google/Chrome"), ("Arc", "Arc/User Data"), ("Brave", "BraveSoftware/Brave-Browser"), ("Edge", "Microsoft Edge"), ("Chromium", "Chromium"), ("Vivaldi", "Vivaldi")]),
            under(s.clone(), &[("Firefox", "Firefox/Profiles"), ("LibreWolf", "librewolf/Profiles"), ("Zen", "zen/Profiles")]),
            under(s, &[("Antarjāla", "antarjala"), ("Jñānadvāra", "jnanadvara")]),
        )
    } else if cfg!(windows) {
        let env = |k: &str, or: &str| std::env::var(k).map(PathBuf::from).unwrap_or_else(|_| home.join(or));
        let r = env("APPDATA", "AppData/Roaming");
        (
            under(env("LOCALAPPDATA", "AppData/Local"), &[("Chrome", "Google/Chrome/User Data"), ("Brave", "BraveSoftware/Brave-Browser/User Data"), ("Edge", "Microsoft/Edge/User Data"), ("Chromium", "Chromium/User Data"), ("Vivaldi", "Vivaldi/User Data")]),
            under(r.clone(), &[("Firefox", "Mozilla/Firefox/Profiles"), ("LibreWolf", "librewolf/Profiles"), ("Zen", "zen/Profiles")]),
            under(r, &[("Antarjāla", "antarjala"), ("Jñānadvāra", "jnanadvara")]),
        )
    } else {
        let data = std::env::var("XDG_DATA_HOME").map(PathBuf::from).unwrap_or_else(|_| home.join(".local/share"));
        (
            // As installed by the system, then as a Flatpak or a Snap keeps them.
            under(home.clone(), &[
                ("Chrome", ".config/google-chrome"), ("Chromium", ".config/chromium"), ("Brave", ".config/BraveSoftware/Brave-Browser"), ("Edge", ".config/microsoft-edge"), ("Vivaldi", ".config/vivaldi"),
                ("Chrome", ".var/app/com.google.Chrome/config/google-chrome"), ("Chromium", ".var/app/org.chromium.Chromium/config/chromium"), ("Brave", ".var/app/com.brave.Browser/config/BraveSoftware/Brave-Browser"), ("Edge", ".var/app/com.microsoft.Edge/config/microsoft-edge"),
                ("Chromium", "snap/chromium/common/chromium"),
            ]),
            under(home.clone(), &[
                ("Firefox", ".mozilla/firefox"), ("Firefox", ".config/mozilla/firefox"), ("Firefox", ".var/app/org.mozilla.firefox/.mozilla/firefox"), ("Firefox", "snap/firefox/common/.mozilla/firefox"),
                ("LibreWolf", ".librewolf"), ("LibreWolf", ".var/app/io.gitlab.librewolf-community/.librewolf"), ("Zen", ".zen"), ("Zen", ".var/app/app.zen_browser.zen/.zen"),
            ]),
            under(data, &[("Antarjāla", "antarjala"), ("Jñānadvāra", "jnanadvara")]),
        )
    }
}

/// Adds what isn't here yet, under a folder named `from`; how many that was. One saved here stays as it is.
pub fn add(here: &mut Vec<Bookmark>, from: &str, marks: Vec<Bookmark>) -> usize {
    let had = here.len();
    let mut seen: std::collections::HashSet<String> = here.iter().map(|b| b.url.clone()).collect();
    for mut m in marks {
        if seen.insert(m.url.clone()) {
            // Home is where the tiles are: one of ours keeps its folder, others' stand under their browser's name.
            if !from.is_empty() { m.folder = if m.folder.is_empty() { from.into() } else { format!("{from}/{}", m.folder) } }
            here.push(m);
        }
    }
    here.len() - had
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(url: &str, title: &str, folder: &str) -> Bookmark { Bookmark { url: url.into(), title: title.into(), folder: folder.into() } }

    #[test]
    fn a_file_goes_out_and_comes_back_the_same() {
        let all = vec![m("https://a.example/?a=1&b=\"2\"", "A & <b> \"q\"", ""), m("https://b.example/", "हिन्दी", "Work/Rust"), m("https://c.example/", "C", "Work"), m("https://d.example/", "D", "Work/Rust")];
        let mut back = read(write(&all).as_bytes());
        assert_eq!(back.len(), 4);
        back.sort_by(|a, b| a.url.cmp(&b.url));
        assert_eq!(back, all);
        assert_eq!(write(&all).matches("<H3>Work</H3>").count(), 1);
        assert_eq!(write(&all).matches("<H3>Rust</H3>").count(), 1);
    }

    #[test]
    fn others_files_are_read() {
        // Safari: no names on the outer list; Firefox: ICON attributes with ">" in quotes, place: searches, HR.
        let t = "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<DL><p><DT><H3 FOLDED>Favourites</H3><DL><p>\n<DT><A HREF='https://x.example/' ICON=\"data:a>b\">X &#39;s &amp;c</A>\n<DT><a href=javascript:alert(1)>no</a><DT><A HREF=\"place:sort=8\">Recent</A></DL><p><HR><DT><A HREF=\"https://y.example/\">Y</A></DL><p>";
        assert_eq!(read(t.as_bytes()), vec![m("https://x.example/", "X 's &c", "Favourites"), m("https://y.example/", "Y", "")]);
        let c = r#"{"roots":{"bookmark_bar":{"name":"Bar","type":"folder","children":[{"name":"D/e","type":"folder","children":[{"name":"V","type":"url","url":"https://vlang.io/"}]}]},"sync_transaction_version":"1"}}"#;
        assert_eq!(read(c.as_bytes()), vec![m("https://vlang.io/", "V", "Bar/D∕e")]);
        assert!(read(b"hello").is_empty() && read(b"").is_empty() && read(b"{}").is_empty());
    }

    #[test]
    fn firefoxes_packed_copy_is_read() {
        let j = r#"{"root":"placesRoot","children":[{"root":"toolbarFolder","title":"toolbar","children":[{"uri":"https://f.example/","title":"F"}]},{"root":"tagsFolder","children":[{"uri":"https://t.example/"}]}]}"#;
        // One run of letters, no repeats, is a whole block.
        let mut b = b"mozLz40\0".to_vec();
        b.extend((j.len() as u32).to_le_bytes());
        b.push(0xf0);
        let mut left = j.len() - 15;
        while left >= 255 { b.push(255); left -= 255 }
        b.push(left as u8);
        b.extend(j.as_bytes());
        assert_eq!(read(&b), vec![m("https://f.example/", "F", "Bookmarks Toolbar")]);
        // "abcabcabcabc" as three letters and a repeat that runs into itself, then the last letters.
        assert_eq!(lz4(&[12, 0, 0, 0, 0x32, b'a', b'b', b'c', 3, 0, 0x30, b'a', b'b', b'c']).as_deref(), Some(&b"abcabcabcabc"[..]));
        for bad in [&b"\x05\0\0\0"[..], &[1, 0, 0, 0, 0xf0], &[9, 0, 0, 0, 0x10, b'a', 9, 0], &[0xff, 0xff, 0xff, 0xff, 1], &[4]] {
            assert!(lz4(bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn browsers_on_this_computer_are_found() {
        let home = std::env::temp_dir().join(format!("marks-near-{}", std::process::id()));
        let put = |p: &str, text: &str| {
            let p = home.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let chrome = |u: &str| format!(r#"{{"roots":{{"bookmark_bar":{{"type":"folder","name":"Bookmarks bar","children":[{{"type":"url","name":"T","url":"{u}"}}]}}}}}}"#);
        put("chrome/Default/Bookmarks", &chrome("https://one.example/"));
        put("chrome/Profile 1/Bookmarks", &chrome("https://two.example/"));
        put("chrome/Crashpad/Bookmarks", &chrome("https://no.example/"));
        let fox = |u: &str| format!(r#"{{"root":"placesRoot","children":[{{"root":"toolbarFolder","title":"toolbar","children":[{{"uri":"{u}","title":"F"}}]}}]}}"#);
        put("fox/x.default/bookmarkbackups/bookmarks-2026-01-01_1.json", &fox("https://old.example/"));
        put("fox/x.default/bookmarkbackups/bookmarks-2026-02-01_1.json", &fox("https://new.example/"));
        let own = r#"[{"url":"https://own.example/","title":"O","folder":"Home"}]"#;
        put("a/bookmarks.json", own);
        put("j/bookmarks.json", own);
        let found = nearby_in(&home.join("a"), (vec![("Chrome", home.join("chrome")), ("Edge", home.join("none"))], vec![("Firefox", home.join("fox"))], vec![("Antarjāla", home.join("a")), ("Jñānadvāra", home.join("j"))]));
        let _ = std::fs::remove_dir_all(&home);
        let said: Vec<_> = found.iter().map(|(n, m)| (n.as_str(), m.iter().map(|m| m.url.as_str()).collect::<Vec<_>>())).collect();
        assert_eq!(said, [("Jñānadvāra", vec!["https://own.example/"]), ("Chrome", vec!["https://one.example/"]), ("Chrome 2", vec!["https://two.example/"]), ("Firefox", vec!["https://new.example/"])]);
    }

    #[test]
    fn what_is_here_stays() {
        let mut here = vec![m("https://a.example/", "Mine", "Home")];
        assert_eq!(add(&mut here, "Firefox", vec![m("https://a.example/", "Theirs", ""), m("https://b.example/", "B", "Bar"), m("https://b.example/", "B", "")]), 1);
        assert_eq!(here, vec![m("https://a.example/", "Mine", "Home"), m("https://b.example/", "B", "Firefox/Bar")]);
    }
}
