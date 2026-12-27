// What typing does: Search's Address.swift, Engine.swift and the field's
// suggestions. Pure functions; the same tables test search-v/address.v.

pub const ENGINES: [(&str, &str, &str); 8] = [
    ("google", "Google", "https://www.google.com/search?q=%s"),
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q=%s"),
    ("bing", "Bing", "https://www.bing.com/search?q=%s"),
    ("ecosia", "Ecosia", "https://www.ecosia.org/search?q=%s"),
    ("startpage", "Startpage", "https://www.startpage.com/sp/search?query=%s"),
    ("kagi", "Kagi", "https://kagi.com/search?q=%s"),
    ("brave", "Brave Search", "https://search.brave.com/search?q=%s"),
    ("qwant", "Qwant", "https://www.qwant.com/?q=%s"),
];
const OURS: [&str; 5] = ["http", "https", "file", "about", "data"];

/// The engine's template; a custom one is taken as people bring it ({searchTerms}, no https://).
pub fn template(engine: &str, custom: &str) -> String {
    if engine == "custom" {
        let mut t = custom.trim().replace("{searchTerms}", "%s");
        if !t.is_empty() && !t.contains("://") {
            t = format!("https://{t}");
        }
        if t.contains("%s") && (t.starts_with("https://") || t.starts_with("http://")) {
            return t;
        }
    }
    ENGINES.iter().find(|e| e.0 == engine).unwrap_or(&ENGINES[0]).2.to_string()
}

/// Two addresses with the same scheme, host and port: all that a page may change its own address within.
pub fn same_place(a: &str, b: &str) -> bool {
    place(a).is_some() && place(a) == place(b)
}

/// An address's scheme, host and port, as a page's own `location.origin` has them.
pub fn place(u: &str) -> Option<String> {
    let (scheme, rest) = u.split_once("://")?;
    let place = rest.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?;
    Some(format!("{scheme}://{place}").to_ascii_lowercase())
}

/// A script that does nothing unless the page is really at `url`: the engine can say the address of a page
/// that is still on its way, and what is said here is for that site alone. No page can change its `location`.
pub fn only_at(url: &str, js: &str) -> String {
    format!("if (location.origin === {}) {{ {js} }}", serde_json::json!(place(url).unwrap_or_default()))
}

pub fn engine_name(engine: &str, custom: &str) -> String {
    if engine == "custom" {
        let t = template(engine, custom);
        return host(&t).trim_start_matches("www.").to_string();
    }
    ENGINES.iter().find(|e| e.0 == engine).unwrap_or(&ENGINES[0]).1.to_string()
}

/// Browser.destination(for:): a site keyword first, then a file, else an address, else a search.
pub fn destination(typed: &str, template: &str, keywords: &[Keyword]) -> Option<String> {
    keyword(typed, keywords)
        .map(|(_, url)| url)
        .or_else(|| file(typed))
        .or_else(|| address(typed))
        .or_else(|| search(typed, template))
}

// ---- site keywords (Keyword.swift) ----

use crate::store::Keyword;

/// The first keyword `typed` starts with (any case), a space and words after: its address for them.
pub fn keyword<'a>(typed: &str, keywords: &'a [Keyword]) -> Option<(&'a Keyword, String)> {
    let (word, rest) = typed.split_once(' ')?;
    let rest = rest.trim();
    if rest.is_empty() {
        return None;
    }
    keywords
        .iter()
        .filter(|k| keyword_accepts(&k.template))
        .find(|k| !k.keyword.trim().is_empty() && k.keyword.trim().eq_ignore_ascii_case(word))
        .and_then(|k| Some((k, search(rest, k.template.trim())?)))
}

/// Where a keyword may send words: http or https, one %s, and it in the path, query or
/// fragment, never the host or before an @, where the words would choose the site.
pub fn keyword_accepts(template: &str) -> bool {
    let t = template.trim();
    // An address can't hold a space, and a backslash reads as a slash to some and not others.
    if t.contains(char::is_whitespace) || t.contains('\\') {
        return false;
    }
    let Some((scheme, rest)) = t.split_once("://") else { return false };
    if !matches!(scheme.to_lowercase().as_str(), "http" | "https") || t.matches("%s").count() != 1 {
        return false;
    }
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    !authority.contains("%s") && !host(t).is_empty()
}

/// A template typed without its scheme is taken as https.
pub fn keyword_address(typed: &str) -> String {
    let t = typed.trim();
    match t.chars().next() {
        Some(c) if !t.contains("://") && c.is_alphanumeric() => format!("https://{t}"),
        _ => t.to_string(),
    }
}

/// What a keyword's row calls it: the site's host without www.
pub fn keyword_name(template: &str) -> String {
    host(template).trim_start_matches("www.").to_string()
}

/// Why `word` and `template` can't be saved beside `keywords`, or None when they can.
pub fn keyword_problem(word: &str, template: &str, keywords: &[Keyword]) -> Option<String> {
    let word = word.trim();
    if word.is_empty() {
        return Some("A word to type first, like yt".into());
    }
    if word.contains(char::is_whitespace) {
        return Some("One word, with no spaces in it".into());
    }
    if let Some(taken) = keywords.iter().find(|k| k.keyword.trim().eq_ignore_ascii_case(word)) {
        return Some(crate::lang::fill("{word} already goes to {site}", &[("word", &taken.keyword), ("site", &keyword_name(&taken.template))]));
    }
    if !keyword_accepts(&keyword_address(template)) {
        return Some("An http or https address with %s once, where the words go".into());
    }
    None
}

/// Address.file(from:): an absolute or ~/ path to a regular file (links don't count).
/// On Windows a drive path (C:\…) is one too.
pub fn file(typed: &str) -> Option<String> {
    let text = typed.trim();
    let drive = text.len() > 2 && text.as_bytes()[1] == b':' && text.as_bytes()[0].is_ascii_alphabetic() && "\\/".contains(text.as_bytes()[2] as char);
    if !((text.starts_with('/') && !text.starts_with("//")) || text.starts_with("~/") || (cfg!(windows) && drive)) {
        return None;
    }
    let path = match text.strip_prefix("~/") {
        Some(rest) => format!("{}/{rest}", crate::store::user_home().to_string_lossy()),
        None => text.to_string(),
    };
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    let url = path.replace('\\', "/");
    Some(if url.starts_with('/') { format!("file://{url}") } else { format!("file:///{url}") })
}

/// Address.url(from:): what was typed, if it is a place.
pub fn address(typed: &str) -> Option<String> {
    let text = typed.trim();
    if text.is_empty() || text.contains(' ') {
        return None;
    }
    if let Some(i) = text.find("://") {
        return OURS.contains(&text[..i].to_lowercase().as_str()).then(|| text.to_string());
    }
    let lower = text.to_lowercase();
    if lower.starts_with("about:") || lower.starts_with("data:") {
        return Some(text.to_string());
    }
    let head = &text[..text.find(['/', '?', '#']).unwrap_or(text.len())];
    if head.contains('@') {
        return None;
    }
    if head.starts_with("[::1]") {
        return Some(format!("http://{text}"));
    }
    let host = head.split(':').find(|s| !s.is_empty()).unwrap_or(head).to_lowercase();
    if !looks_like_host(&host) {
        return None;
    }
    let local = host == "localhost"
        || host.ends_with(".localhost")
        || lan_name(&host)
        || host == "127.0.0.1"
        || host == "0.0.0.0"
        || private_range(&host);
    Some(format!("{}://{text}", if local { "http" } else { "https" }))
}

fn lan_name(host: &str) -> bool {
    ["local", "lan", "home", "home.arpa", "localdomain", "internal"]
        .iter()
        .any(|s| host == *s || host.ends_with(&format!(".{s}")))
}

fn private_range(host: &str) -> bool {
    let o: Vec<u8> = host.split('.').filter_map(|p| p.parse().ok()).collect();
    host.split('.').count() == 4
        && o.len() == 4
        && (o[0] == 10 || (o[0] == 192 && o[1] == 168) || (o[0] == 172 && (16..=31).contains(&o[1])))
}

fn looks_like_host(host: &str) -> bool {
    if host == "localhost" {
        return true;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() == 4 && labels.iter().all(|l| l.parse::<u8>().is_ok()) {
        return true;
    }
    let tld = labels[labels.len() - 1];
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
        && tld.chars().count() >= 2
        && tld.chars().all(char::is_alphabetic)
}

/// Engine.url(for:template:): the words, percent-encoded, where %s is.
pub fn search(text: &str, template: &str) -> Option<String> {
    let words = text.trim();
    if words.is_empty() {
        return None;
    }
    let mut q = String::new();
    for b in words.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            q.push(b as char);
        } else {
            q.push_str(&format!("%{b:02X}"));
        }
    }
    Some(template.replace("%s", &q))
}

/// The address without its scheme, a leading www. or a lone trailing slash.
pub fn bare(url: &str) -> String {
    let s = url.split_once("://").map_or(url, |(_, rest)| rest);
    let s = s.strip_prefix("www.").unwrap_or(s);
    s.strip_suffix('/').unwrap_or(s).to_string()
}

pub fn host(url: &str) -> String {
    let s = url.split_once("://").map_or(url, |(_, rest)| rest);
    let end = s.find(['/', '?', '#']).unwrap_or(s.len());
    let h = &s[..end];
    let h = h.rsplit_once('@').map_or(h, |(_, h)| h);
    // `[2001:db8::1]:443`: the port is after the bracket.
    let h = match h.find(']') {
        Some(i) if h.starts_with('[') => &h[..=i],
        _ => h.split(':').next().unwrap_or(""),
    };
    h.to_lowercase()
}

/// Address.editable: what the field shows for a page, the scheme left off when typing it back gives the same page.
pub fn editable(url: &str) -> String {
    let Some((_, rest)) = url.split_once("://") else { return url.to_string() };
    let short = rest.strip_suffix('/').filter(|r| !r.contains('/')).unwrap_or(rest);
    match address(short) {
        Some(back) if back == url || format!("{back}/") == url => short.to_string(),
        _ => url.to_string(),
    }
}

/// A tab's letter when it has no icon: its title's, else its host's.
pub fn letter(title: &str, url: &str) -> String {
    let h = host(url);
    let from = if !h.is_empty() { h.trim_start_matches("www.").to_string() } else { title.to_string() };
    from.chars().find(|c| c.is_alphanumeric()).map(|c| c.to_uppercase().to_string()).unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Tab(u64),
    Bookmark,
    History,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub kind: Kind,
    pub title: String,
    pub url: String,
}

/// A place the field can offer: an open tab, a bookmark or a page from history.
pub struct Known<'a> {
    pub kind: Kind,
    pub title: &'a str,
    pub url: &'a str,
    pub visits: u32,
    pub last: u64,
}

/// The field's suggestions: every word somewhere in the bare address or title.
/// Open tabs first, then addresses that start with what was typed, then
/// bookmarks, then the most visited, then the most recent. At most 8, one per address.
pub fn suggest(text: &str, known: &[Known]) -> Vec<Hit> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return vec![];
    }
    let first = &words[0];
    let mut found: Vec<(&Known, bool)> = known
        .iter()
        .filter(|k| !k.url.is_empty())
        .filter(|k| {
            let hay = format!("{} {}", bare(k.url), k.title).to_lowercase();
            words.iter().all(|w| hay.contains(w.as_str()))
        })
        .map(|k| (k, bare(k.url).to_lowercase().starts_with(first.as_str())))
        .collect();
    let rank = |k: &Known| match k.kind {
        Kind::Tab(_) => 0,
        Kind::Bookmark => 1,
        Kind::History => 2,
    };
    found.sort_by(|(a, ap), (b, bp)| {
        let a_tab = matches!(a.kind, Kind::Tab(_));
        let b_tab = matches!(b.kind, Kind::Tab(_));
        b_tab
            .cmp(&a_tab)
            .then(bp.cmp(ap))
            .then(rank(a).cmp(&rank(b)))
            .then(b.visits.cmp(&a.visits))
            .then(b.last.cmp(&a.last))
    });
    let mut hits: Vec<Hit> = vec![];
    for (k, _) in found {
        let key = bare(k.url);
        if hits.iter().any(|h| bare(&h.url) == key) {
            continue;
        }
        hits.push(Hit { kind: k.kind.clone(), title: k.title.to_string(), url: k.url.to_string() });
        if hits.len() == 8 {
            break;
        }
    }
    hits
}

/// The field finishing an address from history: the first hit whose bare
/// address starts with what was typed, up to the end of its host (or all of
/// it once a / has been typed).
pub fn complete(typed: &str, hits: &[Hit]) -> Option<String> {
    if typed.is_empty() || typed.contains(' ') {
        return None;
    }
    let low = typed.to_lowercase();
    hits.iter().find_map(|h| {
        let b = bare(&h.url);
        if !b.to_lowercase().starts_with(&low) {
            return None;
        }
        let end = if typed.contains('/') { b.len() } else { b.find(['/', '?', '#']).unwrap_or(b.len()) };
        let done = format!("{typed}{}", &b[typed.len()..end]);
        (done.len() > typed.len()).then_some(done)
    })
}

/// Built-in commands accessible from the address bar (`>cmd` or exact keyword match).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaletteCmd {
    pub id: &'static str,
    pub title: &'static str,
    pub hint: &'static str,
    pub keywords: &'static [&'static str],
}

pub const PALETTE_CMDS: [PaletteCmd; 13] = [
    PaletteCmd { id: "settings", title: "Open Settings", hint: "Ctrl+,", keywords: &["settings", "prefs", "preferences", "config"] },
    PaletteCmd { id: "passwords", title: "Open Passwords", hint: "Ctrl+Alt+L", keywords: &["passwords", "vault", "bitwarden", "logins"] },
    PaletteCmd { id: "downloads", title: "Open Downloads", hint: "Ctrl+Shift+J", keywords: &["downloads", "files"] },
    PaletteCmd { id: "history", title: "Open History", hint: "Ctrl+Y", keywords: &["history", "recent"] },
    PaletteCmd { id: "bookmarks", title: "Open Bookmarks", hint: "", keywords: &["bookmarks", "saved", "favorites"] },
    PaletteCmd { id: "extensions", title: "Open Extensions", hint: "", keywords: &["extensions", "addons", "store"] },
    PaletteCmd { id: "sync", title: "Sync Now", hint: "", keywords: &["sync", "backup"] },
    PaletteCmd { id: "ai", title: "AI Assistant", hint: "Ctrl+Shift+A", keywords: &["ai", "ask", "summarize", "assistant"] },
    PaletteCmd { id: "compact", title: "Toggle Compact Sidebar", hint: "Ctrl+Alt+S", keywords: &["compact", "icons", "rail", "sidebar"] },
    PaletteCmd { id: "fold", title: "Toggle Auto-Hide Sidebar", hint: "Ctrl+S", keywords: &["fold", "hide sidebar", "zen"] },
    PaletteCmd { id: "split", title: "Toggle Split View", hint: "Ctrl+Alt+N", keywords: &["split", "side by side"] },
    PaletteCmd { id: "dusk", title: "Toggle Dark Pages (Dusk)", hint: "Ctrl+Shift+D", keywords: &["dusk", "dark mode", "invert"] },
    PaletteCmd { id: "private", title: "New Private Tab", hint: "Ctrl+Shift+N", keywords: &["private", "incognito"] },
];

/// Returns matching built-in commands when typing `>...` or an exact command alias.
pub fn palette_commands(query: &str) -> Vec<PaletteCmd> {
    let q = query.trim();
    if let Some(rest) = q.strip_prefix('>') {
        let needle = rest.trim().to_lowercase();
        return PALETTE_CMDS
            .iter()
            .copied()
            .filter(|c| needle.is_empty() || c.title.to_lowercase().contains(&needle) || c.keywords.iter().any(|k| k.contains(&needle)))
            .collect();
    }
    let low = q.to_lowercase();
    if low.is_empty() || low.contains('.') || low.contains('/') {
        return vec![];
    }
    PALETTE_CMDS
        .iter()
        .copied()
        .filter(|c| c.keywords.iter().any(|k| *k == low))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // search-v/address_test.v checks the same keyword cases.
    #[test]
    fn site_keywords_go_where_they_say_and_nowhere_else() {
        let kw = |w: &str, t: &str| Keyword { keyword: w.into(), template: t.into() };
        let list = vec![kw("yt", "https://www.youtube.com/results?search_query=%s"), kw("w", "https://en.wikipedia.org/wiki/Special:Search?search=%s")];
        let t = template("google", "");
        assert_eq!(destination("yt cats", &t, &list).unwrap(), "https://www.youtube.com/results?search_query=cats");
        assert_eq!(destination("YT cute cats", &t, &list).unwrap(), "https://www.youtube.com/results?search_query=cute%20cats");
        assert_eq!(destination("w Ada Lovelace", &t, &list).unwrap(), "https://en.wikipedia.org/wiki/Special:Search?search=Ada%20Lovelace");
        // No words after it, or another word first: not the keyword.
        assert_eq!(destination("yt", &t, &list).unwrap(), "https://www.google.com/search?q=yt");
        assert_eq!(destination("yt ", &t, &list).unwrap(), "https://www.google.com/search?q=yt");
        assert_eq!(destination("ytb cats", &t, &list).unwrap(), "https://www.google.com/search?q=ytb%20cats");
        // Templates refused: the words would choose the site, or there is no single %s.
        for bad in [
            "https://%s.example.com/",
            "https://example.com/?q=%s&r=%s",
            "https://example.com/search",
            "javascript:alert(%s)",
            "ftp://example.com/%s",
            "https://%s@example.com/",
            "https://user%s@example.com/x",
            "https://user:%s@example.com/x",
            "https://example.com:%s/",
            "https://example.com\\@evil.com/?q=%s",
            "https://example.com/ ?q=%s",
        ] {
            assert!(!keyword_accepts(bad), "{bad}");
        }
        assert!(keyword_accepts("https://example.com/search#q=%s"));
        assert!(keyword_accepts("https://a.com/%s@b.com"), "an @ in the path is only path");
        assert!(keyword_accepts("http://localhost:8080/find?q=%s"));
        // A refused template is passed over, not followed.
        let sneaky = vec![kw("x", "https://%s.example.com/")];
        assert_eq!(destination("x evil", &t, &sneaky).unwrap(), "https://www.google.com/search?q=x%20evil");
        // Settings' refusals.
        assert_eq!(keyword_problem("", "x", &list).unwrap(), "A word to type first, like yt");
        assert_eq!(keyword_problem("y t", "x", &list).unwrap(), "One word, with no spaces in it");
        assert_eq!(keyword_problem("YT", "x", &list).unwrap(), "yt already goes to youtube.com");
        assert_eq!(keyword_problem("gh", "github.com/search?q=", &list).unwrap(), "An http or https address with %s once, where the words go");
        assert_eq!(keyword_problem("gh", "github.com/search?q=%s", &list), None);
        assert_eq!(keyword_address("github.com/search?q=%s"), "https://github.com/search?q=%s");
    }

    // Lifted from Tests/SearchTests/AddressTests.swift and HTTPSFirstLocalTests.swift.
    // search-v/address_test.v checks the same tables.
    #[test]
    fn typed_text_goes_where_search_sends_it() {
        let t = template("google", "");
        let g = "https://www.google.com/search?q=";
        let cases = [
            ("example.com", "https://example.com".to_string()),
            ("localhost:3000/test", "http://localhost:3000/test".into()),
            ("https://example.com/a?q=b#c", "https://example.com/a?q=b#c".into()),
            ("Example.COM/Status", "https://Example.COM/Status".into()),
            ("Printer.LOCAL:8080/Status", "http://Printer.LOCAL:8080/Status".into()),
            ("nas.home:5000", "http://nas.home:5000".into()),
            ("homework.com", "https://homework.com".into()),
            ("192.168.1.20", "http://192.168.1.20".into()),
            ("8.8.8.8", "https://8.8.8.8".into()),
            ("10.io", "https://10.io".into()),
            ("[::1]:3000", "http://[::1]:3000".into()),
            ("about:blank", "about:blank".into()),
            ("two words", format!("{g}two%20words")),
            ("what is rust?", format!("{g}what%20is%20rust%3F")),
            ("person@example.com", format!("{g}person%40example.com")),
            ("javascript:alert(1)", format!("{g}javascript%3Aalert%281%29")),
            ("vnc://192.168.1.20", format!("{g}vnc%3A%2F%2F192.168.1.20")),
            ("1.2", format!("{g}1.2")),
            ("todo", format!("{g}todo")),
            ("./report.pdf", format!("{g}.%2Freport.pdf")),
            ("café", format!("{g}caf%C3%A9")),
        ];
        for (typed, want) in cases {
            assert_eq!(destination(typed, &t, &[]).as_deref(), Some(want.as_str()), "{typed}");
        }
        assert_eq!(destination("   ", &t, &[]), None);
        #[cfg(unix)]
        assert_eq!(destination("/etc/hosts", &t, &[]), Some("file:///etc/hosts".into()));
        assert_eq!(template("custom", "kagi.com/search?q={searchTerms}"), "https://kagi.com/search?q=%s");
        assert_eq!(template("custom", "nonsense"), template("google", ""));
        assert_eq!(engine_name("custom", "https://www.ecosia.org/search?q=%s"), "ecosia.org");
    }

    #[test]
    fn addresses_read_back() {
        assert_eq!(editable("https://example.com/"), "example.com");
        assert_eq!(editable("https://example.com/article?q=one#part"), "example.com/article?q=one#part");
        assert_eq!(editable("http://example.com/"), "http://example.com/");
        assert_eq!(editable("http://localhost:3000/"), "localhost:3000");
        assert_eq!(bare("https://www.github.com/"), "github.com");
        assert_eq!(host("https://user@Docs.RS:443/x"), "docs.rs");
        // An IPv6 address keeps its colons: cut at the first, different machines would be one site.
        assert_eq!(host("http://[2001:DB8::1]:8080/x"), "[2001:db8::1]");
        assert_eq!(host("https://user@[::1]/"), "[::1]");
        assert_eq!(letter("", "https://www.arena.na/x"), "A");
        assert_eq!(letter("hello", ""), "H");
    }

    #[test]
    fn suggestions_rank_and_complete() {
        let known = [
            Known { kind: Kind::History, title: "GitHub", url: "https://github.com/", visits: 9, last: 5 },
            Known { kind: Kind::History, title: "Git docs", url: "https://git-scm.com/doc", visits: 20, last: 9 },
            Known { kind: Kind::Bookmark, title: "Gist", url: "https://gist.github.com/", visits: 0, last: 0 },
            Known { kind: Kind::Tab(7), title: "Digital garden", url: "https://example.org/git", visits: 0, last: 0 },
            Known { kind: Kind::History, title: "GitHub again", url: "https://www.github.com", visits: 1, last: 1 },
            Known { kind: Kind::History, title: "Weather", url: "https://weather.com/", visits: 50, last: 50 },
        ];
        let hits = suggest("git", &known);
        let urls: Vec<&str> = hits.iter().map(|h| h.url.as_str()).collect();
        assert_eq!(
            urls,
            ["https://example.org/git", "https://git-scm.com/doc", "https://github.com/", "https://gist.github.com/"]
        );
        assert_eq!(hits[0].kind, Kind::Tab(7));
        assert_eq!(suggest("github again", &known).len(), 1);
        assert!(suggest("  ", &known).is_empty());
        assert_eq!(complete("gis", &hits).as_deref(), Some("gist.github.com"));
        assert_eq!(complete("git-scm.com/", &hits).as_deref(), Some("git-scm.com/doc"));
        assert_eq!(complete("GIT", &hits).as_deref(), Some("GIT-scm.com"));
        assert_eq!(complete("github.com", &hits), None);
        assert_eq!(complete("two words", &hits), None);
    }

    #[test]
    fn command_palette_matches_prefix_and_aliases() {
        assert_eq!(palette_commands(">").len(), PALETTE_CMDS.len());
        assert_eq!(palette_commands(">sync").first().map(|c| c.id), Some("sync"));
        assert_eq!(palette_commands("compact").first().map(|c| c.id), Some("compact"));
        assert!(palette_commands("https://example.com").is_empty());
        assert!(palette_commands("random search").is_empty());
    }
}
