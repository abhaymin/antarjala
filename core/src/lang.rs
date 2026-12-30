//! The words on screen, in the reader's language. The English text is the key, so a word with no
//! translation is shown in English. `shared/lang/en.json` lists every key with a note for
//! translators; both browsers carry the same files.

use std::collections::HashMap;
use std::sync::RwLock;

macro_rules! langs {
    ($(($code:literal, $name:literal)),* $(,)?) => {
        /// Code, name in its own script, words.
        pub const LANGS: &[(&str, &str, &str)] = &[$(($code, $name, include_str!(concat!("../../shared/lang/", $code, ".json")))),*];
    };
}
langs![
    ("hi", "हिन्दी"),
    ("bn", "বাংলা"),
    ("mr", "मराठी"),
    ("te", "తెలుగు"),
    ("ta", "தமிழ்"),
    ("gu", "ગુજરાતી"),
    ("kn", "ಕನ್ನಡ"),
    ("ml", "മലയാളം"),
    ("pa", "ਪੰਜਾਬੀ"),
    ("or", "ଓଡ଼ିଆ"),
    ("as", "অসমীয়া"),
    ("ur", "اردو"),
    ("es", "Español"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("tr", "Türkçe"),
    ("ar", "العربية"),
    ("id", "Bahasa Indonesia"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("zh-CN", "简体中文"),
];

type Words = HashMap<String, String>;
static NOW: RwLock<Option<(&str, &Words)>> = RwLock::new(None);

/// The desktop's language, as "hi" or "zh-CN".
pub fn system() -> String {
    let l = sys_locale::get_locale().unwrap_or_default().replace('_', "-");
    match l.split(['.', '@']).next().unwrap_or("") {
        "" | "C" | "POSIX" => "en".into(),
        l if l.starts_with("zh") => l.into(),
        l => l.split('-').next().unwrap_or("en").into(),
    }
}

/// The catalogue for a code: its own, or its language's when only the region differs.
fn find(code: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    let base = |c: &str| c.split('-').next().unwrap_or("").to_lowercase();
    LANGS.iter().find(|l| l.0 == code).or_else(|| LANGS.iter().find(|l| base(l.0) == base(code)))
}

/// A language's own name for itself.
pub fn name(code: &str) -> &'static str {
    find(code).map_or("English", |l| l.1)
}

/// Speaks `setting`, or the desktop's language when it is empty. Whether that is a change.
pub fn speak(setting: &str) -> bool {
    let code = if setting.is_empty() { system() } else { setting.to_string() };
    let found = find(&code);
    if NOW.read().unwrap().map(|n| n.0) == found.map(|l| l.0) {
        return false;
    }
    // Leaked so that a word can be handed out as a plain &str: one small table per change of language.
    *NOW.write().unwrap() = found.map(|l| (l.0, &*Box::leak(Box::new(serde_json::from_str(l.2).unwrap_or_default()))));
    true
}

/// The code of the language in use.
pub fn now() -> &'static str {
    NOW.read().unwrap().map_or("en", |n| n.0)
}

/// A label in the language in use.
pub fn tr(en: &str) -> &str {
    NOW.read().unwrap().and_then(|n| n.1.get(en)).map_or(en, |s| s.as_str())
}

/// What the menu under a sign-in field on a page says (`shared/forms.js`), in the language chosen.
pub const MENU: [&str; 16] = [
    "Vault is locked",
    "Unlock vault",
    "{name} is locked",
    "Unlock {name}…",
    "Authenticator code",
    "Generate strong password…",
    "Type from clipboard…",
    "Type",
    "Type with the virtual keyboard",
    "(no name)",
    "No login saved for {name}",
    "Choose a passkey for {site}",
    "Look in {name}…",
    "Look in this browser…",
    "This browser",
    "No code saved for {name}",
];

/// Those words as the script takes them: the English, and what to show for it.
pub fn menu_words() -> serde_json::Value {
    MENU.iter().map(|en| (en.to_string(), serde_json::Value::from(tr(en)))).collect::<serde_json::Map<_, _>>().into()
}

/// A sentence with {names} in it. `{app}` is always the browser. One pass: a value is never itself filled.
pub fn fill(en: &str, with: &[(&str, &str)]) -> String {
    let (mut out, mut rest) = (String::new(), tr(en));
    while let Some(i) = rest.find('{') {
        out += &rest[..i];
        let tail = &rest[i + 1..];
        let value = |k: &str| if k == "app" { Some(crate::brand::NAME) } else { with.iter().find(|w| w.0 == k).map(|w| w.1) };
        match tail.find('}').and_then(|e| value(&tail[..e]).map(|v| (e, v))) {
            Some((e, v)) => {
                out += v;
                rest = &tail[e + 1..];
            }
            None => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slots(s: &str) -> Vec<String> {
        let mut v: Vec<String> = s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|x| x.0.into())).collect();
        v.extend(s.matches("%s").map(String::from));
        v.sort();
        v
    }

    #[test]
    fn every_language_has_every_word() {
        let en: Words = serde_json::from_str(include_str!("../../shared/lang/en.json")).unwrap();
        let mut bad = vec![];
        for (code, _, text) in LANGS {
            let words: Words = serde_json::from_str(text).unwrap_or_else(|e| panic!("{code}: {e}"));
            bad.extend(en.keys().filter(|k| words.get(*k).map_or(true, |w| w.trim().is_empty())).map(|k| format!("{code} lacks {k}")));
            bad.extend(words.keys().filter(|k| !en.contains_key(*k)).map(|k| format!("{code} has a key of its own: {k}")));
            bad.extend(words.iter().filter(|(k, w)| slots(k) != slots(w)).map(|(k, w)| format!("{code}: {k} / {w}")));
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// A language written in a script of its own has no letters of another Indian one: a phrase copied from the wrong file.
    #[test]
    fn every_language_keeps_to_its_script() {
        let blocks = [("hi mr", 0x900), ("bn as", 0x980), ("pa", 0xa00), ("gu", 0xa80), ("or", 0xb00), ("ta", 0xb80), ("te", 0xc00), ("kn", 0xc80), ("ml", 0xd00)];
        let mut bad = vec![];
        for (code, _, text) in LANGS {
            let words: Words = serde_json::from_str(text).unwrap();
            for (k, w) in &words {
                // । and ॥ are shared by most of them.
                let strays = |c: char| !matches!(c, '\u{964}' | '\u{965}') && blocks.iter().any(|(who, at)| (*at..at + 0x80).contains(&(c as u32)) && !who.split(' ').any(|x| x == *code));
                if w.chars().any(strays) {
                    bad.push(format!("{code}: {k} / {w}"));
                }
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// The page's menu asks for exactly the words it is given, and each has its translation.
    #[test]
    fn the_page_menu_says_what_it_is_given() {
        let en: Words = serde_json::from_str(include_str!("../../shared/lang/en.json")).unwrap();
        let script = include_str!("../../shared/forms.js");
        let asked: std::collections::BTreeSet<&str> = script.split("word('").skip(1).filter_map(|p| p.split('\'').next()).collect();
        assert_eq!(asked, MENU.into_iter().collect());
        assert!(MENU.iter().all(|w| en.contains_key(*w)));
    }

    /// Every word the source asks for by name is in the list translators work from.
    #[test]
    fn every_word_asked_for_is_listed() {
        let en: Words = serde_json::from_str(include_str!("../../shared/lang/en.json")).unwrap();
        let mut bad = vec![];
        for text in [include_str!("../../src/view.rs"), include_str!("../../src/browser.rs"), include_str!("../../src/web.rs"), include_str!("../../src/ext.rs"), include_str!("../../src/vault.rs"), include_str!("../../src/native.rs"), include_str!("../../src/fetch.rs"), include_str!("address.rs"), include_str!("phone.rs")] {
            for ask in ["tr(\"", "fill(\"", ".note(\"", "Err(\"", "ok_or(\"", "placeholder(\""] {
                for part in text.split(ask).skip(1) {
                    let Some(word) = part.split('"').next() else { continue };
                    if !en.contains_key(word) && word.starts_with(|c: char| c.is_uppercase() || c == '{') && !CHROME.iter().any(|c| word.contains(c)) {
                        bad.push(word.to_string());
                    }
                }
            }
        }
        assert!(bad.is_empty(), "not in en.json:\n{}", bad.join("\n"));
    }

    /// The same for the iPhone's screens, which ask with `Core.word("…")` and `Core.fill("…")`.
    #[test]
    fn every_word_the_iphone_asks_for_is_listed() {
        let en: Words = serde_json::from_str(include_str!("../../shared/lang/en.json")).unwrap();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ios");
        let mut bad = vec![];
        let mut asked = 0;
        for file in std::fs::read_dir(dir).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "swift")) {
            let text = std::fs::read_to_string(file.path()).unwrap();
            for ask in ["word(\"", "fill(\""] {
                for part in text.split(ask).skip(1) {
                    let Some(word) = part.split('"').next() else { continue };
                    asked += 1;
                    if !en.contains_key(word) {
                        bad.push(format!("{:?}: “{word}”", file.file_name()));
                    }
                }
            }
        }
        assert!(asked > 20 && bad.is_empty(), "not in en.json:\n{}", bad.join("\n"));
    }

    /// Said to extensions, which may compare them with Chrome's own words.
    const CHROME: [&str; 3] = ["native messaging", "storage area", "No tab"];

    #[test]
    fn sentences_fill_in_one_pass_and_regions_find_their_language() {
        assert_eq!(fill("Added {name} to {app}", &[("name", "{app}")]), format!("Added {{app}} to {}", crate::brand::NAME));
        assert_eq!(find("pt-BR").unwrap().0, "pt");
        assert_eq!(find("zh-TW").unwrap().0, "zh-CN");
        assert!(find("en").is_none() && find("xx").is_none());
    }
}
