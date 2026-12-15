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
            json!({ "ok": true })
        }
        "go" => {
            let s: store::Settings = store::load("settings.json");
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
            "shield": include_str!("../../shared/shield.json"),
        }),
        // The tabs of the space in front, and which of them is. The phone has no other spaces, groups or
        // splits to show; those of a file from a desktop are left as they are, but for this space's splits.
        "tabs" => {
            let s: store::Session = store::load("session.json");
            let here = s.spaces.get(s.space).cloned().unwrap_or_default();
            json!({ "active": here.active, "tabs": here.tabs })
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
            (here.tabs, here.active) = (tabs, active);
            store::save("session.json", &s);
            json!({ "ok": true })
        }
        // The new tab's sites: the bookmarks in the folder Home. The rules are the desktop's (src/browser.rs).
        "tiles" => {
            let marks: Vec<store::Bookmark> = store::load("bookmarks.json");
            json!({ "tiles": marks.iter().filter(|b| is_tile(b)).take(TILES).map(|b| json!({ "url": b.url, "title": b.title })).collect::<Vec<_>>() })
        }
        "add tile" => {
            let mut marks: Vec<store::Bookmark> = store::load("bookmarks.json");
            let tiles = marks.iter().filter(|b| is_tile(b));
            match address::address(arg("text")?).filter(|u| u.starts_with("http")) {
                None => json!({ "no": lang::tr("That isn't a website's address.") }),
                Some(url) if tiles.clone().any(|b| b.url == url) => json!({ "no": lang::tr("That site is a tile already.") }),
                Some(_) if tiles.count() >= TILES => json!({ "no": lang::fill("There's room for {n} tiles.", &[("n", "12")]) }),
                Some(url) => {
                    let title = address::bare(&url);
                    marks.push(store::Bookmark { url, title, folder: "Home".into() });
                    store::save("bookmarks.json", &marks);
                    json!({ "ok": true })
                }
            }
        }
        "remove tile" => {
            let url = arg("url")?;
            let mut marks: Vec<store::Bookmark> = store::load("bookmarks.json");
            marks.retain(|b| !(is_tile(b) && b.url == url));
            store::save("bookmarks.json", &marks);
            json!({ "ok": true })
        }
        op => return Err(format!("no such op: {op}")),
    })
}

const TILES: usize = 12;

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
        assert_eq!(ask(json!({"op":"tabs"})), json!({"active":0,"tabs":[]}));
        let tab = |url: &str| json!({"url":url,"title":"T","pinned":false,"group":0});
        let mut secret = tab("https://secret.example/");
        secret["private"] = json!(true);
        assert_eq!(ask(json!({"op":"keep","active":2,"tabs":[tab("https://a.org/"),secret,tab("https://b.org/")]})), json!({"ok":true}));
        assert_eq!(ask(json!({"op":"tabs"})), json!({"active":1,"tabs":[tab("https://a.org/"),tab("https://b.org/")]}));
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
