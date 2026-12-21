// The phones' one way in: a JSON request, a JSON answer. Kotlin and Swift draw the screens; what
// an address means, and every word on screen, is decided here as on the desktop.

use crate::{address, lang, store};
use serde_json::{json, Value};

/// Never panics: a phone's app would go down with it. (So phone builds must unwind, not abort.)
pub fn call(request: &str) -> String {
    let said = std::panic::catch_unwind(|| answer(request)).unwrap_or_else(|_| Err("the core failed".into()));
    said.unwrap_or_else(|why| json!({ "error": why })).to_string()
}

fn answer(request: &str) -> Result<Value, String> {
    let r: Value = serde_json::from_str(request).map_err(|e| e.to_string())?;
    let arg = |name: &str| r[name].as_str().ok_or_else(|| format!("no {name}"));
    Ok(match arg("op")? {
        "open" => {
            store::set_home(arg("dir")?.into());
            lang::speak(arg("lang")?);
            if !store::home().join(SETTINGS).exists() {
                let _ = std::fs::create_dir_all(store::home());
                store::save(SETTINGS, &store::phone_settings());
            }
            json!({ "ok": true })
        }
        "languages" => json!({ "now": lang::now(), "languages": std::iter::once(("en", "English")).chain(lang::LANGS.iter().map(|l| (l.0, l.1))).map(|(code, name)| json!({ "code": code, "name": name })).collect::<Vec<_>>() }),
        // A sentence with {names} in it.
        "fill" => {
            let with: Vec<(&str, &str)> = r["with"].as_object().ok_or("no with")?.iter().filter_map(|(k, v)| Some((k.as_str(), v.as_str()?))).collect();
            json!({ "text": lang::fill(arg("text")?, &with) })
        }
        // What a phone's own Settings show, and what may be set from them.
        "settings" => {
            let s = settings();
            let engines: Vec<Value> = address::ENGINES.iter().map(|e| json!({ "id": e.0, "name": e.1 })).collect();
            let keywords: Vec<Value> = s.keywords.iter().map(|k| json!({ "keyword": k.keyword, "template": k.template, "site": address::keyword_name(&k.template) })).collect();
            json!({ "engine": s.engine, "custom_engine": s.custom_engine, "theme": s.theme, "dusk": s.dusk, "shield": s.shield, "shield_paused": s.shield_paused,
                "dusk_off": s.dusk_off, "wall": s.wall, "wall_value": s.wall_value,
                "wall_strength": (s.wall_strength as f64 * 100.).round() / 100., "page_card": s.page_card, "bar": s.bar,
                "wall_behind": s.wall_behind, "private_look": s.private_look,
                "text_size": s.text_size, "easy_read": s.easy_read, "calm": s.calm, "engines": engines, "keywords": keywords })
        }
        "set" => {
            let name = arg("name")?;
            let mut s = settings();
            let one_of = |all: &[&str]| arg("value").and_then(|v| all.contains(&v).then(|| v.to_string()).ok_or_else(|| format!("{name} can't be {v}")));
            let yes = || r["value"].as_bool().ok_or("not true or false");
            match name {
                "theme" => s.theme = one_of(&["system", "light", "dark"])?,
                "bar" => s.bar = one_of(&["bottom", "top"])?,
                "dusk" => s.dusk = yes()?,
                "shield" => s.shield = yes()?,
                "wall" => s.wall = one_of(&["none", "colour", "gradient", "picture"])?,
                // The desktop's three: 100, 70 and 40 percent.
                "wall_strength" => s.wall_strength = r["value"].as_f64().filter(|v| (0.0..=1.0).contains(v)).ok_or("not from 0 to 1")? as f32,
                "page_card" => s.page_card = yes()?,
                "wall_behind" => s.wall_behind = yes()?,
                "private_look" => s.private_look = one_of(&["dark", "own"])?,
                "text_size" => s.text_size = one_of(&["phone", "large", "larger", "largest"])?,
                "easy_read" => s.easy_read = yes()?,
                "calm" => s.calm = yes()?,
                "wall_value" => s.wall_value = arg("value")?.into(),
                "engine" => s.engine = one_of(&address::ENGINES.map(|e| e.0))?,
                // Taken only as the desktop would use it: an address with the words in it.
                "custom_engine" => {
                    let typed = address::keyword_address(&arg("value")?.replace("{searchTerms}", "%s"));
                    if !address::keyword_accepts(&typed) {
                        return Ok(json!({ "no": lang::tr("An http or https address with %s once, where the words go") }));
                    }
                    (s.engine, s.custom_engine) = ("custom".into(), typed);
                }
                _ => return Err(format!("no such setting: {name}")),
            }
            store::save(SETTINGS, &s);
            json!({ "ok": true })
        }
        "add keyword" => {
            let (word, template) = (arg("keyword")?, arg("template")?);
            let mut s = settings();
            if let Some(why) = address::keyword_problem(word, template, &s.keywords) {
                return Ok(json!({ "no": lang::tr(&why) }));
            }
            s.keywords.push(store::Keyword { keyword: word.trim().into(), template: address::keyword_address(template) });
            store::save(SETTINGS, &s);
            json!({ "ok": true })
        }
        "remove keyword" => {
            let word = arg("keyword")?;
            let mut s = settings();
            s.keywords.retain(|k| k.keyword != word);
            store::save(SETTINGS, &s);
            json!({ "ok": true })
        }
        // What the menu says of the page in front, and its two switches.
        "site" => {
            let (url, s) = (arg("url")?, settings());
            let host = address::host(url);
            let marked = store::load::<Vec<store::Bookmark>>(MARKS).iter().any(|b| b.url == url);
            json!({ "marked": marked, "shield": s.shield && !store::holds(&s.shield_paused, &host), "dusk": s.dusk && !store::holds(&s.dusk_off, &host) })
        }
        "set site" => {
            let host = address::host(arg("url")?);
            let on = r["on"].as_bool().ok_or("no on")?;
            let mut s = settings();
            let off = match arg("what")? {
                "shield" => &mut s.shield_paused,
                "dusk" => &mut s.dusk_off,
                what => return Err(format!("no such switch: {what}")),
            };
            // On again for a page is on again for the site it is under.
            off.retain(|h| !store::holds(std::slice::from_ref(h), &host));
            if !on && !host.is_empty() {
                off.push(host);
            }
            store::save(SETTINGS, &s);
            json!({ "ok": true })
        }
        "go" => {
            let s = settings();
            json!({ "url": address::destination(arg("text")?, &address::template(&s.engine, &s.custom_engine), &s.keywords) })
        }
        "editable" => json!({ "text": address::editable(arg("url")?) }),
        "host" => json!({ "text": address::host(arg("url")?).trim_start_matches("www.") }),
        // What stands for a site with no picture of its own.
        "letter" => json!({ "text": address::letter(arg("title")?, arg("url")?) }),
        "word" => json!({ "text": lang::tr(arg("text")?) }),
        // What goes into every page: the bridge, the page's scripts, and the ad blocker's rules for WebKit.
        "page" => json!({
            "bridge": include_str!("../../shared/bridge.js"),
            "page": include_str!("../../shared/page.js"),
            "shield": shield(&settings()),
        }),
        // While an address is typed: the tabs given, the bookmarks and the history, best first, and the rest of an address begun.
        "suggest" => {
            let text = arg("text")?;
            // Before a letter is typed: the pages last seen, but the one in front.
            if text.trim().is_empty() {
                let past: Vec<store::Visit> = store::load(HISTORY);
                let here = r["here"].as_str().unwrap_or("");
                let mut recent: Vec<&store::Visit> = past.iter().filter(|v| !v.url.is_empty() && v.url != here).collect();
                recent.sort_by(|a, b| b.last.cmp(&a.last));
                let rows: Vec<Value> = recent.iter().take(6).map(|v| json!({ "kind": "history", "tab": null, "title": v.title, "url": v.url, "bare": address::bare(&v.url) })).collect();
                return Ok(json!({ "hits": rows, "whole": null, "search": null }));
            }
            let tabs: Vec<(u64, &str, &str)> = r["tabs"].as_array().map(|t| t.iter().filter_map(|t| Some((t["id"].as_u64()?, t["url"].as_str()?, t["title"].as_str()?))).collect()).unwrap_or_default();
            let marks: Vec<store::Bookmark> = store::load(MARKS);
            let past: Vec<store::Visit> = store::load(HISTORY);
            let known: Vec<address::Known> = tabs
                .iter()
                .map(|t| address::Known { kind: address::Kind::Tab(t.0), url: t.1, title: t.2, visits: 0, last: 0 })
                .chain(marks.iter().map(|b| address::Known { kind: address::Kind::Bookmark, url: &b.url, title: &b.title, visits: 0, last: 0 }))
                .chain(past.iter().map(|v| address::Known { kind: address::Kind::History, url: &v.url, title: &v.title, visits: v.visits, last: v.last }))
                .collect();
            let hits = address::suggest(text, &known);
            let rows: Vec<Value> = hits
                .iter()
                .map(|h| {
                    let (kind, tab) = match h.kind {
                        address::Kind::Tab(id) => ("tab", Some(id)),
                        address::Kind::Bookmark => ("bookmark", None),
                        address::Kind::History => ("history", None),
                    };
                    json!({ "kind": kind, "tab": tab, "title": h.title, "url": h.url, "bare": address::bare(&h.url) })
                })
                .collect();
            // The words searched for: at a site whose keyword begins them, else with the engine.
            let s = settings();
            let (label, to) = match address::keyword(text, &s.keywords) {
                Some((k, url)) => {
                    let words = text.split_once(' ').map_or("", |w| w.1.trim());
                    (lang::fill("Search {site} for “{words}”", &[("site", &address::keyword_name(&k.template)), ("words", words)]), Some(url))
                }
                None => (lang::tr("Search").into(), address::search(text, &address::template(&s.engine, &s.custom_engine))),
            };
            json!({ "hits": rows, "whole": address::complete(text, &hits), "search": to.map(|url| json!({ "label": label, "url": url })) })
        }
        // A page seen. Private ones are not to be given.
        "visit" => {
            let mut past: Vec<store::Visit> = store::load(HISTORY);
            store::remember(&mut past, arg("url")?, arg("title")?, store::now());
            store::save(HISTORY, &past);
            json!({ "ok": true })
        }
        // Newest first, with what is looked for in the address or the title.
        "history" => {
            let has = finder(arg("text")?);
            let past: Vec<store::Visit> = store::load(HISTORY);
            json!({ "pages": past.iter().filter(|v| has(&v.url, &v.title)).map(|v| json!({ "url": v.url, "title": v.title, "bare": address::bare(&v.url), "last": v.last })).collect::<Vec<_>>() })
        }
        // One address, or the pages last seen from one moment to before another; with neither, nothing.
        "forget" => {
            let mut past: Vec<store::Visit> = store::load(HISTORY);
            match (r["url"].as_str(), r["from"].as_u64(), r["to"].as_u64()) {
                (Some(url), ..) => past.retain(|v| v.url != url),
                (None, Some(from), Some(to)) => past.retain(|v| v.last < from || v.last >= to),
                (None, Some(from), None) => past.retain(|v| v.last < from),
                _ => return Err("no url or from".into()),
            }
            store::save(HISTORY, &past);
            json!({ "ok": true })
        }
        "bookmarks" => {
            let has = finder(arg("text")?);
            let marks: Vec<store::Bookmark> = store::load(MARKS);
            json!({ "pages": marks.iter().filter(|b| has(&b.url, &b.title)).map(|b| json!({ "url": b.url, "title": b.title, "bare": address::bare(&b.url), "folder": b.folder })).collect::<Vec<_>>() })
        }
        "bookmark" => {
            let url = arg("url")?;
            let mut marks: Vec<store::Bookmark> = store::load(MARKS);
            marks.retain(|b| b.url != url);
            if r["on"].as_bool().ok_or("no on")? {
                marks.push(store::Bookmark { url: url.into(), title: arg("title")?.into(), folder: String::new() });
            }
            store::save(MARKS, &marks);
            json!({ "ok": true })
        }
        "downloads" => json!({ "files": store::load::<Vec<store::Download>>(DOWNLOADS) }),
        // One entry per file, newest first. Its path is the file's name in the phone's folder for them.
        // An entry there already keeps its place and when it began; without "done" it is taken away.
        "download" => {
            let mut all: Vec<store::Download> = store::load(DOWNLOADS);
            let path = arg("path")?;
            let at = all.iter().position(|d| d.path == path);
            let was = at.map(|i| all.remove(i));
            if let Some(done) = r["done"].as_bool() {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let one = store::Download {
                    private: false,
                    url: arg("url")?.into(),
                    path: path.into(),
                    done,
                    size: r["size"].as_u64().unwrap_or(was.as_ref().map_or(0, |w| w.size)),
                    when: was.as_ref().map_or(now, |w| w.when),
                    paused: !done && r["paused"].as_bool().unwrap_or(false),
                };
                all.insert(at.unwrap_or(0), one);
            }
            store::save(DOWNLOADS, &all);
            json!({ "ok": true })
        }
        // The finished ones off the list; their files stay.
        "downloads_tidy" => {
            let mut all: Vec<store::Download> = store::load(DOWNLOADS);
            all.retain(|d| !d.done);
            store::save(DOWNLOADS, &all);
            json!({ "ok": true })
        }
        "reader" => json!({ "text": include_str!("../../shared/reader.js").trim_end().trim_end_matches(';') }),
        // The tabs of the space in front, and which of them is. The phone has no other spaces, groups or
        // splits to show; those of a file from a desktop are left as they are, but for this space's splits.
        "tabs" => {
            let s: store::Session = store::load("session.json");
            let here = s.spaces.get(s.space).cloned().unwrap_or_default();
            json!({ "active": here.active, "tabs": here.tabs, "groups": here.groups })
        }
        // What to find again at the next start. Private tabs are not to be given; one that says it is, is dropped.
        "keep" => {
            let given = r["tabs"].as_array().ok_or("no tabs")?;
            let mut active = r["active"].as_u64().unwrap_or(0) as usize;
            let mut tabs: Vec<store::SavedTab> = vec![];
            for (i, t) in given.iter().enumerate() {
                if t["private"] == true {
                    active -= usize::from(i < active);
                    continue;
                }
                tabs.push(serde_json::from_value(t.clone()).map_err(|e| e.to_string())?);
            }
            active = active.min(tabs.len().saturating_sub(1));
            let mut s: store::Session = store::load("session.json");
            if s.spaces.is_empty() {
                s.spaces.push(Default::default());
            }
            s.space = s.space.min(s.spaces.len() - 1);
            let here = &mut s.spaces[s.space];
            if here.tabs.len() != tabs.len() || here.tabs.iter().zip(&tabs).any(|(a, b)| a.url != b.url) {
                here.splits.clear();
            }
            // The groups, when they are given: a private one never is kept, nor one no kept tab is in.
            if let Some(given) = r["groups"].as_array() {
                let mut groups: Vec<store::SavedGroup> = vec![];
                for g in given.iter().filter(|g| g["private"] != true) {
                    let g: store::SavedGroup = serde_json::from_value(g.clone()).map_err(|e| e.to_string())?;
                    if g.id != 0 && tabs.iter().any(|t| t.group == g.id) && !groups.iter().any(|h| h.id == g.id) {
                        groups.push(g);
                    }
                }
                for t in tabs.iter_mut().filter(|t| t.group != 0 && !groups.iter().any(|g| g.id == t.group)) {
                    t.group = 0;
                }
                here.groups = groups;
            }
            (here.tabs, here.active) = (tabs, active);
            store::save("session.json", &s);
            json!({ "ok": true })
        }
        // The new tab's sites: the bookmarks in the folder Home. The rules are the desktop's (src/browser.rs).
        "tiles" => {
            let marks: Vec<store::Bookmark> = store::load(MARKS);
            json!({ "tiles": marks.iter().filter(|b| is_tile(b)).take(TILES).map(|b| json!({ "url": b.url, "title": b.title })).collect::<Vec<_>>() })
        }
        "add tile" => {
            let mut marks: Vec<store::Bookmark> = store::load(MARKS);
            let tiles = marks.iter().filter(|b| is_tile(b));
            match address::address(arg("text")?).filter(|u| u.starts_with("http")) {
                None => json!({ "no": lang::tr("That isn't a website's address.") }),
                Some(url) if tiles.clone().any(|b| b.url == url) => json!({ "no": lang::tr("That site is a tile already.") }),
                Some(_) if tiles.count() >= TILES => json!({ "no": lang::fill("There's room for {n} tiles.", &[("n", &TILES.to_string())]) }),
                Some(url) => {
                    let title = r["title"].as_str().filter(|t| !t.is_empty()).map_or_else(|| address::bare(&url), str::to_string);
                    marks.push(store::Bookmark { url, title, folder: "Home".into() });
                    store::save(MARKS, &marks);
                    json!({ "ok": true })
                }
            }
        }
        "remove tile" => {
            let url = arg("url")?;
            let mut marks: Vec<store::Bookmark> = store::load(MARKS);
            marks.retain(|b| !(is_tile(b) && b.url == url));
            store::save(MARKS, &marks);
            json!({ "ok": true })
        }
        op => return Err(format!("no such op: {op}")),
    })
}

const TILES: usize = 12;
const SETTINGS: &str = "settings.json";
const MARKS: &str = "bookmarks.json";
const HISTORY: &str = "history.json";
const DOWNLOADS: &str = "downloads.json";

fn settings() -> store::Settings {
    store::load(SETTINGS)
}

/// The ad blocker's rules, as WebKit takes them, with the sites left alone; none when it is off. WebKit applies
/// "ignore-previous-rules" within one list only, so those sites are its last rule.
fn shield(s: &store::Settings) -> String {
    let rules = include_str!("../../shared/shield.json");
    if !s.shield {
        return String::new();
    }
    let alone: Vec<String> = s.shield_paused.iter().filter(|h| h.is_ascii() && !h.is_empty()).map(|h| format!("*{}", h.to_lowercase())).collect();
    if alone.is_empty() {
        return rules.into();
    }
    let mut all: Vec<Value> = serde_json::from_str(rules).unwrap_or_default();
    all.push(json!({ "trigger": { "url-filter": ".*", "if-domain": alone }, "action": { "type": "ignore-previous-rules" } }));
    json!(all).to_string()
}

/// Whether every word looked for is in an address or a title.
fn finder(text: &str) -> impl Fn(&str, &str) -> bool {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    move |url, title| {
        let hay = if words.is_empty() { String::new() } else { format!("{} {title}", address::bare(url)).to_lowercase() };
        words.iter().all(|w| hay.contains(w.as_str()))
    }
}

fn is_tile(b: &store::Bookmark) -> bool {
    b.folder.eq_ignore_ascii_case("home") && (b.url.starts_with("https://") || b.url.starts_with("http://"))
}

/// For Swift. The answer is given back to `antarjala_free`.
///
/// # Safety
/// `request` is a C string, or null.
#[no_mangle]
pub unsafe extern "C" fn antarjala_call(request: *const std::ffi::c_char) -> *mut std::ffi::c_char {
    let text = if request.is_null() { "".into() } else { std::ffi::CStr::from_ptr(request).to_string_lossy() };
    std::ffi::CString::new(call(&text)).unwrap_or_default().into_raw()
}

/// # Safety
/// `answer` came from `antarjala_call`, and is freed once.
#[no_mangle]
pub unsafe extern "C" fn antarjala_free(answer: *mut std::ffi::c_char) {
    if !answer.is_null() {
        drop(std::ffi::CString::from_raw(answer));
    }
}

/// For Kotlin. Bytes, not strings: Java's own UTF-8 writes emoji differently.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_antarjala_phone_Core_call<'a>(env: jni::JNIEnv<'a>, _: jni::objects::JClass<'a>, request: jni::objects::JByteArray<'a>) -> jni::objects::JByteArray<'a> {
    let bytes = env.convert_byte_array(&request).unwrap_or_default();
    env.byte_array_from_slice(call(&String::from_utf8_lossy(&bytes)).as_bytes()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(r: Value) -> Value {
        serde_json::from_str(&call(&r.to_string())).unwrap()
    }

    #[test]
    fn a_phone_asks_and_is_answered() {
        let dir = std::env::temp_dir().join(format!("antarjala-phone-{}", std::process::id()));
        assert_eq!(ask(json!({"op":"open","dir":dir,"lang":"hi"})), json!({"ok":true}));
        assert_eq!(store::home(), dir);
        assert_eq!(ask(json!({"op":"go","text":"example.com"}))["url"], "https://example.com");
        assert_eq!(ask(json!({"op":"editable","url":"https://example.com/"}))["text"], "example.com");
        assert_eq!(ask(json!({"op":"host","url":"https://www.example.com/a"}))["text"], "example.com");
        let typed = "தமிழ் 😀 \"x\"";
        assert_eq!(ask(json!({"op":"go","text":typed}))["url"], address::search(typed, &address::template("", "")).unwrap());
        assert_eq!(ask(json!({"op":"word","text":typed}))["text"], typed);
        assert!(call(r#"{"op":"word","text":"Settings"}"#) != r#"{"text":"Settings"}"#);
        lang::speak("en");

        // Tabs come back as they were; a private one never does, and the one in front stays in front.
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(ask(json!({"op":"tabs"})), json!({"active":0,"tabs":[],"groups":[]}));
        let tab = |url: &str| json!({"url":url,"title":"T","pinned":false,"group":0});
        let mut secret = tab("https://secret.example/");
        secret["private"] = json!(true);
        assert_eq!(ask(json!({"op":"keep","active":2,"tabs":[tab("https://a.org/"),secret,tab("https://b.org/")]})), json!({"ok":true}));
        assert_eq!(ask(json!({"op":"tabs"})), json!({"active":1,"tabs":[tab("https://a.org/"),tab("https://b.org/")],"groups":[]}));
        // A private tab in front: the next one is.
        ask(json!({"op":"keep","active":0,"tabs":[secret,tab("https://a.org/"),tab("https://b.org/")]}));
        assert_eq!(ask(json!({"op":"tabs"}))["active"], 0);
        // Groups are kept with their tabs; a private group, or one no kept tab is in, is not.
        let mut grouped = tab("https://g.org/");
        grouped["group"] = json!(5);
        let mut lost = tab("https://h.org/");
        lost["group"] = json!(9);
        let groups = json!([{"id":5,"name":"Trip","collapsed":false,"colour":2},{"id":7,"name":"Empty","collapsed":false,"colour":1},
                            {"id":9,"name":"Hidden","collapsed":false,"colour":3,"private":true}]);
        ask(json!({"op":"keep","active":0,"tabs":[grouped,lost,secret],"groups":groups}));
        let back = ask(json!({"op":"tabs"}));
        assert_eq!(back["groups"], json!([{"id":5,"name":"Trip","collapsed":false,"colour":2}]));
        assert_eq!((&back["tabs"][0]["group"], &back["tabs"][1]["group"]), (&json!(5), &json!(0)));
        assert!(!std::fs::read_to_string(dir.join("session.json")).unwrap().contains("Hidden"));
        // Without groups given, those there are left as they are.
        ask(json!({"op":"keep","active":0,"tabs":[back["tabs"][0].clone()]}));
        assert_eq!(ask(json!({"op":"tabs"}))["groups"][0]["name"], "Trip");
        ask(json!({"op":"keep","active":0,"tabs":[tab("https://a.org/"),tab("https://b.org/")],"groups":[]}));
        assert!(!std::fs::read_to_string(dir.join("session.json")).unwrap().contains("secret"));
        // A desktop's other space is not lost.
        let mut s: store::Session = store::load("session.json");
        s.spaces.push(store::SavedSpace { name: "Work".into(), tabs: vec![Default::default()], ..Default::default() });
        store::save("session.json", &s);
        ask(json!({"op":"keep","active":0,"tabs":[]}));
        assert_eq!(store::load::<store::Session>("session.json").spaces[1], s.spaces[1]);

        assert_eq!(ask(json!({"op":"tiles"})), json!({"tiles":[]}));
        assert_eq!(ask(json!({"op":"add tile","text":"example.com"})), json!({"ok":true}));
        assert_eq!(ask(json!({"op":"tiles"}))["tiles"][0]["title"], "example.com");
        for no in ["example.com", "two words"] {
            assert!(ask(json!({"op":"add tile","text":no}))["no"].is_string(), "{no}");
        }
        let url = ask(json!({"op":"tiles"}))["tiles"][0]["url"].clone();
        ask(json!({"op":"remove tile","url":url}));
        assert_eq!(ask(json!({"op":"tiles"})), json!({"tiles":[]}));

        // A phone starts with its own settings, and takes only what its Settings can show.
        assert_eq!(ask(json!({"op":"settings"}))["wall_value"], "wheat");
        assert_eq!(ask(json!({"op":"set","name":"theme","value":"dark"})), json!({"ok":true}));
        assert_eq!(ask(json!({"op":"settings"}))["theme"], "dark");
        for (name, value) in [("theme", json!("pink")), ("dusk", json!("yes")), ("password_app", json!("/bin/sh")), ("engine", json!("custom")), ("wall", json!("sky")), ("wall_strength", json!(1.5)), ("page_card", json!(1))] {
            assert!(ask(json!({"op":"set","name":name,"value":value}))["error"].is_string(), "{name}");
        }
        assert_eq!((&ask(json!({"op":"settings"}))["private_look"], &ask(json!({"op":"settings"}))["wall_behind"]), (&json!("dark"), &json!(false)));
        assert!(ask(json!({"op":"set","name":"private_look","value":"pink"}))["error"].is_string());
        // Easier reading: nothing changes until it is asked for.
        let now = ask(json!({"op":"settings"}));
        assert_eq!((&now["text_size"], &now["easy_read"], &now["calm"]), (&json!("phone"), &json!(false), &json!(false)));
        assert!(ask(json!({"op":"set","name":"text_size","value":"huge"}))["error"].is_string());
        assert!(ask(json!({"op":"set","name":"calm","value":"yes"}))["error"].is_string());
        for (name, value) in [("wall", json!("colour")), ("wall_value", json!("#FEF2DC")), ("wall_strength", json!(0.4)), ("page_card", json!(false)), ("wall_behind", json!(true)), ("private_look", json!("own")), ("text_size", json!("largest")), ("easy_read", json!(true)), ("calm", json!(true))] {
            assert_eq!(ask(json!({"op":"set","name":name,"value":value})), json!({"ok":true}), "{name}");
        }
        let now = ask(json!({"op":"settings"}));
        assert_eq!((&now["wall"], now["wall_strength"].as_f64(), &now["page_card"]), (&json!("colour"), Some(0.4), &json!(false)));
        assert!(ask(json!({"op":"set","name":"custom_engine","value":"https://%s.org/"}))["no"].is_string());
        ask(json!({"op":"set","name":"custom_engine","value":"find.example/?q={searchTerms}"}));
        assert_eq!(ask(json!({"op":"go","text":"two words"}))["url"], "https://find.example/?q=two%20words");
        ask(json!({"op":"set","name":"engine","value":"google"}));
        assert_eq!(ask(json!({"op":"add keyword","keyword":"w","template":"wiki.example/%s"})), json!({"ok":true}));
        assert!(ask(json!({"op":"add keyword","keyword":"W","template":"wiki.example/%s"}))["no"].is_string());
        assert_eq!(ask(json!({"op":"go","text":"w ada"}))["url"], "https://wiki.example/ada");
        ask(json!({"op":"remove keyword","keyword":"w"}));
        assert_eq!(ask(json!({"op":"settings"}))["keywords"], json!([]));
        assert_eq!(ask(json!({"op":"languages"}))["languages"].as_array().unwrap().len(), lang::LANGS.len() + 1);
        assert_eq!(ask(json!({"op":"fill","text":"Done: {name}","with":{"name":"a.pdf"}}))["text"], "Done: a.pdf");

        // The two switches of a site, and the rules WebKit is given for them.
        let page = "https://news.example.com/a";
        let rules = |()| serde_json::from_str::<Value>(ask(json!({"op":"page"}))["shield"].as_str().unwrap()).unwrap();
        let many = rules(()).as_array().unwrap().len();
        ask(json!({"op":"set site","url":"https://example.com/","what":"shield","on":false}));
        assert_eq!(ask(json!({"op":"site","url":page})), json!({"marked":false,"shield":false,"dusk":true}));
        assert_eq!(rules(())[many]["trigger"]["if-domain"], json!(["*example.com"]));
        ask(json!({"op":"set site","url":page,"what":"shield","on":true}));
        assert_eq!(ask(json!({"op":"site","url":page}))["shield"], true);
        assert_eq!(rules(()).as_array().unwrap().len(), many);
        ask(json!({"op":"set","name":"shield","value":false}));
        assert_eq!(ask(json!({"op":"page"}))["shield"], "");
        ask(json!({"op":"set","name":"shield","value":true}));

        // History and bookmarks: kept, found, offered while typing, and forgotten.
        for (url, title) in [("https://a.org/ada", "Ada Lovelace"), ("https://b.org/", "Babbage"), ("about:blank", "")] {
            ask(json!({"op":"visit","url":url,"title":title}));
        }
        let pages = |op: &str, text: &str| ask(json!({"op":op,"text":text}))["pages"].as_array().unwrap().iter().map(|p| p["bare"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(pages("history", ""), ["b.org", "a.org/ada"]);
        assert_eq!(pages("history", "LOVE a.org"), ["a.org/ada"]);
        ask(json!({"op":"bookmark","url":"https://b.org/","title":"Babbage","on":true}));
        assert_eq!(ask(json!({"op":"site","url":"https://b.org/"}))["marked"], true);
        assert_eq!(pages("bookmarks", "babb"), ["b.org"]);
        // Before a letter: the pages last seen, without the one in front, and nothing to search for.
        let said = ask(json!({"op":"suggest","text":" ","here":"https://b.org/"}));
        assert_eq!(said["hits"].as_array().unwrap().iter().map(|h| h["bare"].as_str().unwrap()).collect::<Vec<_>>(), ["a.org/ada"]);
        assert_eq!((&said["search"], &said["whole"]), (&Value::Null, &Value::Null));
        let said = ask(json!({"op":"suggest","text":"a","tabs":[{"id":7,"url":"https://c.org/ada","title":"C"}]}));
        assert_eq!(said["hits"].as_array().unwrap().iter().map(|h| h["kind"].as_str().unwrap()).collect::<Vec<_>>(), ["tab", "history", "bookmark"]);
        assert_eq!(said["search"], json!({"label":"Search","url":"https://www.google.com/search?q=a"}));
        assert_eq!((&said["hits"][0]["tab"], &said["whole"]), (&json!(7), &json!("a.org")));
        ask(json!({"op":"bookmark","url":"https://b.org/","on":false}));
        assert!(pages("bookmarks", "").is_empty());
        ask(json!({"op":"forget","url":"https://b.org/"}));
        assert_eq!(pages("history", ""), ["a.org/ada"]);
        ask(json!({"op":"forget","from":0,"to":5}));
        assert_eq!(pages("history", "").len(), 1);
        assert!(ask(json!({"op":"forget"}))["error"].is_string());
        ask(json!({"op":"forget","from":0}));
        assert!(pages("history", "").is_empty());

        ask(json!({"op":"download","path":"a.pdf","url":"https://a.org/a.pdf","done":false}));
        ask(json!({"op":"download","path":"a.pdf","url":"https://a.org/a.pdf","done":true}));
        let files = ask(json!({"op":"downloads"}))["files"].clone();
        assert_eq!((files.as_array().unwrap().len(), &files[0]["url"], &files[0]["path"], &files[0]["done"]), (1, &json!("https://a.org/a.pdf"), &json!("a.pdf"), &json!(true)));
        assert!(files[0]["when"].as_u64().unwrap() > 0);
        ask(json!({"op":"download","path":"a.pdf"}));
        assert_eq!(ask(json!({"op":"downloads"}))["files"], json!([]));
        // Paused keeps its place and its size; going on, and done, keep both; tidying keeps what is not done.
        ask(json!({"op":"download","path":"b.zip","url":"https://a.org/b.zip","done":false,"size":900}));
        ask(json!({"op":"download","path":"c.pdf","url":"https://a.org/c.pdf","done":true}));
        ask(json!({"op":"download","path":"b.zip","url":"https://a.org/b.zip","done":false,"paused":true}));
        let files = ask(json!({"op":"downloads"}))["files"].clone();
        assert_eq!((&files[0]["path"], &files[1]["path"], &files[1]["paused"], &files[1]["size"]), (&json!("c.pdf"), &json!("b.zip"), &json!(true), &json!(900)));
        assert!(files[1]["when"].as_u64().unwrap() > 0);
        ask(json!({"op":"download","path":"b.zip","url":"https://a.org/b.zip","done":true}));
        assert_eq!(ask(json!({"op":"downloads"}))["files"][1]["paused"], json!(null));
        ask(json!({"op":"download","path":"d.bin","url":"https://a.org/d.bin","done":false}));
        ask(json!({"op":"downloads_tidy"}));
        assert_eq!(ask(json!({"op":"downloads"}))["files"].as_array().unwrap().iter().map(|f| f["path"].clone()).collect::<Vec<_>>(), vec![json!("d.bin")]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn what_cannot_be_read_is_an_error_not_a_crash() {
        for r in ["{", "{}", r#"{"op":"nope"}"#, r#"{"op":"go"}"#, "\u{0}"] {
            assert!(call(r).contains("\"error\""), "{r}");
        }
        unsafe {
            let said = antarjala_call(std::ptr::null());
            assert!(std::ffi::CStr::from_ptr(said).to_string_lossy().contains("error"));
            antarjala_free(said);
        }
    }
}
