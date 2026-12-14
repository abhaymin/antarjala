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
        "word" => json!({ "text": lang::tr(arg("text")?) }),
        // What goes into every page: the bridge, the page's scripts, and the ad blocker's rules for WebKit.
        "page" => json!({
            "bridge": include_str!("../../shared/bridge.js"),
            "page": include_str!("../../shared/page.js"),
            "shield": include_str!("../../shared/shield.json"),
        }),
        op => return Err(format!("no such op: {op}")),
    })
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
