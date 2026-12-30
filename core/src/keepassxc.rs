//! KeePassXC, over the socket its own browser extension uses (keepassxc-protocol.md in keepassxc-browser). It answers
//! what an adapter does (SPEC.md, "Password managers"): list, get, code, save, unlock; and `connect`, once.
//! KeePassXC asks its owner itself: to unlock, to accept this browser, and before it gives a login away.
use crate::crypto::random_bytes;
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use crypto_box::{aead::Aead, PublicKey, SalsaBox, SecretKey};
use serde_json::{json, Value};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

#[derive(Debug, PartialEq)]
pub enum Fail {
    Locked,
    /// Not running, its browser integration off, or this browser not accepted yet.
    Missing,
    Broken(String),
}

const NAME: &str = "org.keepassxc.KeePassXC.BrowserServer";

fn places() -> Vec<PathBuf> {
    let run = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_default();
    vec![run.join("app/org.keepassxc.KeePassXC").join(NAME), run.join(NAME)]
}

struct Line {
    s: UnixStream,
    mine: SecretKey,
    boxed: Option<SalsaBox>,
    client: String,
}

fn bytes<const N: usize>(v: &Value) -> Result<[u8; N], Fail> {
    v.as_str().and_then(|t| B64.decode(t).ok()).and_then(|b| b.try_into().ok()).ok_or(Fail::Broken("its answer didn't read".into()))
}

fn plus_one(mut n: [u8; 24]) -> [u8; 24] {
    for b in &mut n {
        *b = b.wrapping_add(1);
        if *b != 0 {
            break;
        }
    }
    n
}

impl Line {
    fn open(at: &[PathBuf]) -> Result<Line, Fail> {
        let s = at.iter().find_map(|p| UnixStream::connect(p).ok()).ok_or(Fail::Missing)?;
        let mine = SecretKey::from(<[u8; 32]>::try_from(random_bytes(32)).unwrap());
        let mut l = Line { s, mine, boxed: None, client: B64.encode(random_bytes(24)) };
        let nonce: [u8; 24] = random_bytes(24).try_into().unwrap();
        let hello = json!({ "action": "change-public-keys", "publicKey": B64.encode(l.mine.public_key().as_bytes()), "nonce": B64.encode(nonce), "clientID": l.client });
        l.send(&hello)?;
        let a = l.hear("change-public-keys", Duration::from_secs(5))?;
        l.boxed = Some(SalsaBox::new(&PublicKey::from(bytes::<32>(&a["publicKey"])?), &l.mine));
        Ok(l)
    }

    fn send(&mut self, v: &Value) -> Result<(), Fail> {
        self.s.write_all(v.to_string().as_bytes()).map_err(|_| Fail::Missing)
    }

    /// The answer to `action`. What it says unasked, that a database was locked or opened, is passed over.
    fn hear(&mut self, action: &str, wait: Duration) -> Result<Value, Fail> {
        let end = Instant::now() + wait;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(Fail::Broken("it took too long to answer".into()));
            }
            let _ = self.s.set_read_timeout(Some(left));
            // One after another with nothing between: each ends with its own bracket, and no more than it is read.
            let v = match serde_json::Deserializer::from_reader(&self.s).into_iter::<Value>().next() {
                Some(Ok(v)) => v,
                Some(Err(e)) if e.io_error_kind().is_some_and(|k| matches!(k, std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut)) => continue,
                _ => return Err(Fail::Missing),
            };
            if v["action"] == action {
                return Ok(v);
            }
        }
    }

    /// Asks one thing, sealed, and opens the answer.
    fn ask(&mut self, what: Value, unlock: bool, wait: u64) -> Result<Value, Fail> {
        let action = what["action"].as_str().unwrap_or("").to_string();
        let nonce: [u8; 24] = random_bytes(24).try_into().unwrap();
        let text = Zeroizing::new(what.to_string());
        let boxed = self.boxed.as_ref().ok_or(Fail::Missing)?;
        let sealed = boxed.encrypt(&nonce.into(), text.as_bytes()).map_err(|_| Fail::Broken("it couldn't be sealed".into()))?;
        let mut out = json!({ "action": action, "message": B64.encode(sealed), "nonce": B64.encode(nonce), "clientID": self.client });
        if unlock {
            out["triggerUnlock"] = json!("true");
        }
        self.send(&out)?;
        let a = self.hear(&action, Duration::from_secs(wait))?;
        // An error comes unsealed.
        let code = a["errorCode"].as_str().and_then(|c| c.parse().ok()).or(a["errorCode"].as_u64());
        if let Some(code) = code {
            return Err(match code {
                1 => Fail::Locked,
                8 | 10 => Fail::Missing,
                _ => Fail::Broken(a["error"].as_str().unwrap_or("it refused").to_string()),
            });
        }
        let back = bytes::<24>(&a["nonce"])?;
        let sealed = a["message"].as_str().and_then(|t| B64.decode(t).ok()).unwrap_or_default();
        let plain = self.boxed.as_ref().and_then(|b| b.decrypt(&back.into(), &sealed[..]).ok()).map(Zeroizing::new);
        match plain {
            Some(p) if back == plus_one(nonce) => serde_json::from_slice(&p).map_err(|_| Fail::Broken("its answer didn't read".into())),
            _ => Err(Fail::Broken("its answer wasn't for this question".into())),
        }
    }
}

/// What a list showed, so that choosing one doesn't ask KeePassXC's owner twice: for two minutes, in memory alone.
struct Seen {
    id: String,
    pass: Zeroizing<String>,
    at: Instant,
}
static SEEN: Mutex<Vec<Seen>> = Mutex::new(vec![]);
const KEEP: Duration = Duration::from_secs(120);

pub fn forget() {
    SEEN.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Runs one of an adapter's commands. `kept` is what `connect` gave, which the caller keeps in the system's keyring:
/// whoever has it can ask as this browser.
pub fn run(args: &[&str], input: &str, kept: &str) -> Result<String, Fail> {
    run_at(&places(), args, input, kept)
}

fn run_at(at: &[impl AsRef<Path>], args: &[&str], input: &str, kept: &str) -> Result<String, Fail> {
    let at: Vec<PathBuf> = at.iter().map(|p| p.as_ref().to_path_buf()).collect();
    let mut l = Line::open(&at)?;
    let what = args.first().copied().unwrap_or("");
    let arg = |i: usize| args.get(i).copied().unwrap_or("");
    let hash = json!({ "action": "get-databasehash" });
    if what == "unlock" || what == "connect" {
        // It says "locked" at once and opens its window; that it was opened comes later, unasked.
        match l.ask(hash, true, 10) {
            Err(Fail::Locked) => drop(l.hear("database-unlocked", Duration::from_secs(280))?),
            r => drop(r?),
        }
        if what == "unlock" {
            return Ok(String::new());
        }
        let key = B64.encode(SecretKey::from(<[u8; 32]>::try_from(random_bytes(32)).unwrap()).public_key().as_bytes());
        let a = l.ask(json!({ "action": "associate", "key": B64.encode(l.mine.public_key().as_bytes()), "idKey": key }), false, 280)?;
        let id = a["id"].as_str().filter(|i| !i.is_empty()).ok_or(Fail::Missing)?;
        return Ok(json!({ "id": id, "key": key }).to_string());
    }
    l.ask(hash, false, 10).inspect_err(|_| forget())?;
    let k: Value = serde_json::from_str(kept).map_err(|_| Fail::Missing)?;
    l.ask(json!({ "action": "test-associate", "id": k["id"], "key": k["key"] }), false, 10)?;
    match what {
        "list" => {
            let url = arg(1);
            let a = match l.ask(json!({ "action": "get-logins", "url": url, "keys": [k] }), false, 120) {
                Err(Fail::Broken(why)) if why.to_lowercase().contains("no logins") => json!({}),
                r => r?,
            };
            let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
            seen.retain(|s| s.at.elapsed() < KEEP);
            let mut out = vec![];
            for e in a["entries"].as_array().into_iter().flatten() {
                let id = e["uuid"].as_str().unwrap_or("").to_string();
                seen.retain(|s| s.id != id);
                seen.push(Seen { id: id.clone(), pass: Zeroizing::new(e["password"].as_str().unwrap_or("").into()), at: Instant::now() });
                // KeePassXC has matched the address: it doesn't say which one of the entry's it was.
                out.push(json!({ "id": id, "user": e["login"], "uris": [url], "has_totp": e.get("totp").is_some() }));
            }
            Ok(json!(out).to_string())
        }
        "get" => {
            let seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
            let one = seen.iter().find(|s| s.id == arg(1) && s.at.elapsed() < KEEP);
            one.map(|s| s.pass.to_string()).ok_or(Fail::Broken("the list is old: press the field again".into()))
        }
        "code" => l.ask(json!({ "action": "get-totp", "uuid": arg(1) }), false, 20)?["totp"].as_str().filter(|t| !t.is_empty()).map(str::to_string).ok_or(Fail::Broken("it has no code for this login".into())),
        "save" => {
            let mut m = json!({ "action": "set-login", "url": arg(1), "submitUrl": arg(1), "id": k["id"], "login": arg(2), "password": input.trim_end_matches('\n'), "group": "", "groupUuid": "" });
            if !arg(3).is_empty() {
                m["uuid"] = json!(arg(3));
            }
            forget();
            // It says it went well even where it didn't: only `error` tells.
            match l.ask(m, false, 120)?["error"].as_str() {
                Some("success") | Some("") | None => Ok(String::new()),
                // Its owner chose Cancel.
                Some("error") => Err(Fail::Broken("nothing was changed there".into())),
                Some(why) => Err(Fail::Broken(why.to_string())),
            }
        }
        _ => Err(Fail::Broken("unknown command".into())),
    }
}

/// For a browser in another language, over `phone::call`.
pub fn call(r: &Value) -> Value {
    let args: Vec<&str> = r["args"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    match run(&args, r["input"].as_str().unwrap_or(""), r["kept"].as_str().unwrap_or("")) {
        Ok(out) => json!({ "out": out }),
        Err(Fail::Locked) => json!({ "fail": "locked" }),
        Err(Fail::Missing) => json!({ "fail": "missing" }),
        Err(Fail::Broken(why)) => json!({ "fail": why }),
    }
}
