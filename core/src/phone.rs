// The phones' one way in: a JSON request, a JSON answer. Kotlin and Swift draw the screens; what
// an address means, and every word on screen, is decided here as on the desktop.

use crate::{address, ai, bitwarden, crash, crypto, hibp, lang, passkey, store, sync, vault};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use serde_json::{json, Value};

/// Never panics: a phone's app would go down with it. (So phone builds must unwind, not abort.)
pub fn call(request: &str) -> String {
    let said = std::panic::catch_unwind(|| answer(request)).unwrap_or_else(|_| Err("the core failed".into()));
    said.unwrap_or_else(|why| json!({ "error": why })).to_string()
}

fn answer(request: &str) -> Result<Value, String> {
    let r: Value = serde_json::from_str(request).map_err(|e| e.to_string())?;
    let arg = |name: &str| r[name].as_str().ok_or_else(|| format!("no {name}"));
    // Where `passkey_password` is off: `free`, and the vault's key as "bw_key" gave it, if one is kept.
    let trust = || {
        let free = r["free"] == true;
        passkey::Trust { free, key: r["key"].as_str().filter(|_| free).and_then(|k| B64.decode(k).ok()).map(crypto::Secret::new) }
    };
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
            let mut obj = serde_json::to_value(&s).unwrap_or_else(|_| json!({}));
            if let Some(m) = obj.as_object_mut() {
                m.remove("password_app");
                m.insert("wall_strength".into(), json!((s.wall_strength as f64 * 100.).round() / 100.));
                m.insert("engines".into(), json!(engines));
                m.insert("keywords".into(), json!(keywords));
            }
            obj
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
                "tiles" => s.tiles = yes()?,
                "shows_reading" => s.shows_reading = yes()?,
                "side_compact" => s.side_compact = yes()?,
                "space_containers" => s.space_containers = yes()?,
                "show_address_bar" => s.show_address_bar = yes()?,
                "sync_mode" => s.sync_mode = one_of(&["off", "folder", "gdrive", "onedrive", "icloud", "dropbox", "webdav", "sftp", "ftp", "smb", "nfs"])?,
                "sync_interval_minutes" => {
                    let v = r["value"].as_u64().ok_or("not a number")? as u32;
                    if ![0, 5, 15, 30, 60].contains(&v) {
                        return Err(format!("sync_interval_minutes can't be {v}"));
                    }
                    s.sync_interval_minutes = v;
                }
                "sync_ftp_tls" => s.sync_ftp_tls = yes()?,
                "sync_folder" => s.sync_folder = arg("value")?.trim().to_string(),
                "sync_webdav_url" => {
                    let url = arg("value")?.trim().trim_end_matches('/').to_string();
                    if !url.is_empty() && !crypto::is_safe_server_url(&url) {
                        return Ok(json!({ "no": lang::tr("Server URL must start with https://") }));
                    }
                    s.sync_webdav_url = url;
                }
                "sync_webdav_user" => s.sync_webdav_user = arg("value")?.trim().to_string(),
                "sync_include_vault" => s.sync_include_vault = yes()?,
                "sync_device_name" => s.sync_device_name = arg("value")?.trim().to_string(),
                "mcp_enabled" => s.mcp_enabled = yes()?,
                "mcp_allow_interact" => s.mcp_allow_interact = yes()?,
                "ai_enabled" => s.ai_enabled = yes()?,
                "ai_provider" => {
                    let p = one_of(&["ollama", "gemini", "openai", "anthropic", "openrouter"])?;
                    s.ai_endpoint = ai::default_endpoint(&p).into();
                    s.ai_model = ai::default_model(&p).into();
                    s.ai_provider = p;
                }
                "ai_endpoint" => s.ai_endpoint = arg("value")?.trim().trim_end_matches('/').to_string(),
                "ai_model" => s.ai_model = arg("value")?.trim().to_string(),
                "passwords" => s.passwords = one_of(&["browser", "bitwarden", "system", "app", "extension"])?,
                "password_saving" => s.password_saving = one_of(&["save", "ask"])?,
                "vault_lock_minutes" => {
                    let v = r["value"].as_u64().ok_or("not a number")? as u32;
                    if ![0, 5, 15, 30, 60].contains(&v) {
                        return Err(format!("vault_lock_minutes can't be {v}"));
                    }
                    s.vault_lock_minutes = v;
                }
                "vault_biometric" => s.vault_biometric = yes()?,
                "vault_stay_open" => s.vault_stay_open = yes()?,
                "vault_clipboard_seconds" => {
                    let v = r["value"].as_u64().ok_or("not a number")? as u32;
                    if ![15, 30, 60].contains(&v) {
                        return Err(format!("vault_clipboard_seconds can't be {v}"));
                    }
                    s.vault_clipboard_seconds = v;
                }
                "passkey_password" => s.passkey_password = yes()?,
                "vault_require_https" => s.vault_require_https = yes()?,
                "bitwarden_server" => {
                    let url = arg("value")?.trim().trim_end_matches('/').to_string();
                    if !crypto::is_safe_server_url(&url) {
                        return Ok(json!({ "no": lang::tr("Server URL must start with https://") }));
                    }
                    s.bitwarden_server = url;
                }
                "bitwarden_email" => s.bitwarden_email = arg("value")?.trim().to_string(),
                "bitwarden_ca_pem" => s.bitwarden_ca_pem = arg("value")?.trim().to_string(),
                "bitwarden_sync_minutes" => {
                    let v = r["value"].as_u64().ok_or("not a number")? as u32;
                    if v > 1440 {
                        return Err("bitwarden_sync_minutes too large".into());
                    }
                    s.bitwarden_sync_minutes = v;
                }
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
        "palette" => {
            let q = r["query"].as_str().unwrap_or("");
            let cmds: Vec<Value> = address::palette_commands(q)
                .into_iter()
                .map(|c| json!({ "id": c.id, "title": lang::tr(c.title), "hint": c.hint }))
                .collect();
            json!({ "commands": cmds })
        }
        "sync_status" => serde_json::to_value(sync::status()).map_err(|e| e.to_string())?,
        "sync_configure" => {
            let cfg = sync::SyncConfig {
                place: r["place"].as_u64().unwrap_or(0) as usize,
                mode: r["mode"].as_str().unwrap_or("off").into(),
                passphrase: r["passphrase"].as_str().unwrap_or("").into(),
                folder: r["folder"].as_str().unwrap_or("").into(),
                webdav_url: r["webdav_url"].as_str().unwrap_or("").into(),
                webdav_user: r["webdav_user"].as_str().unwrap_or("").into(),
                webdav_pass: r["webdav_pass"].as_str().unwrap_or("").into(),
                oauth_client_id: r["oauth_client_id"].as_str().unwrap_or("").into(),
                oauth_client_secret: r["oauth_client_secret"].as_str().unwrap_or("").into(),
                oauth_token: r["oauth_token"].as_str().unwrap_or("").into(),
                nas_host: r["nas_host"].as_str().unwrap_or("").into(),
                nas_port: r["nas_port"].as_u64().unwrap_or(0) as u16,
                nas_user: r["nas_user"].as_str().unwrap_or("").into(),
                nas_pass: r["nas_pass"].as_str().unwrap_or("").into(),
                nas_share: r["nas_share"].as_str().unwrap_or("").into(),
                nas_path: r["nas_path"].as_str().unwrap_or("").into(),
                ssh_key: r["ssh_key"].as_str().unwrap_or("").into(),
                ftp_tls: r["ftp_tls"].as_bool().unwrap_or(true),
                device_name: r["device_name"].as_str().unwrap_or("").into(),
                include_vault: r["include_vault"].as_bool().unwrap_or(false),
            };
            serde_json::to_value(sync::configure_full(cfg)?).map_err(|e| e.to_string())?
        }
        "sync_oauth_start" => {
            let prov = arg("provider")?;
            let cid = r["client_id"].as_str().unwrap_or("");
            let csec = r["client_secret"].as_str().unwrap_or("");
            serde_json::to_value(sync::start_oauth_login(r["place"].as_u64().unwrap_or(0) as usize, prov, cid, csec)?).map_err(|e| e.to_string())?
        }
        "sync_oauth_poll" => serde_json::to_value(sync::oauth_poll()).map_err(|e| e.to_string())?,
        "sync_detect_icloud" => json!({ "path": sync::detect_icloud_dir() }),
        "sync_now" => {
            let tabs: Vec<sync::SyncTab> = r["tabs"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| {
                            Some(sync::SyncTab {
                                url: t["url"].as_str()?.to_string(),
                                title: t["title"].as_str().unwrap_or("").to_string(),
                                pinned: t["pinned"].as_bool().unwrap_or(false),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            serde_json::to_value(sync::sync_now(tabs)?).map_err(|e| e.to_string())?
        }
        // Taken away here, so not brought back from another device.
        "sync_gone" => {
            r["url"].as_str().map(sync::mark_bookmark_deleted);
            r["keyword"].as_str().map(sync::mark_keyword_deleted);
            json!({ "ok": true })
        }
        "sync_devices" => json!({ "devices": sync::other_devices() }),
        "sync_reset" => {
            match r["place"].as_u64() {
                Some(n) => sync::remove_place(n as usize)?,
                None => sync::reset()?,
            }
            json!({ "ok": true })
        }
        "ai_status" => serde_json::to_value(ai::status(&settings())).map_err(|e| e.to_string())?,
        "ai_set_key" => {
            let prov = arg("provider")?;
            let key = r["key"].as_str().unwrap_or("");
            ai::set_key(prov, key)?;
            json!({ "ok": true, "has_key": ai::has_key(prov) })
        }
        "ai_summarize" => {
            let page = ai::PageContext {
                title: r["title"].as_str().unwrap_or("").into(),
                url: r["url"].as_str().unwrap_or("").into(),
                text: r["text"].as_str().unwrap_or("").into(),
            };
            json!({ "answer": ai::summarize(&settings(), &page)? })
        }
        "ai_ask" => {
            let question = arg("question")?;
            let history: Vec<ai::ChatTurn> = r["history"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| {
                            Some(ai::ChatTurn {
                                role: t["role"].as_str()?.into(),
                                content: t["content"].as_str()?.into(),
                                site: t["site"].as_str().unwrap_or("").into(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let pages: Vec<ai::PageContext> = r["pages"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|p| ai::PageContext {
                            title: p["title"].as_str().unwrap_or("").into(),
                            url: p["url"].as_str().unwrap_or("").into(),
                            text: p["text"].as_str().unwrap_or("").into(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({ "answer": ai::ask_chat(&settings(), question, &history, &pages)? })
        }
        "ai_compare" => {
            let pages: Vec<ai::PageContext> = r["pages"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|p| ai::PageContext {
                            title: p["title"].as_str().unwrap_or("").into(),
                            url: p["url"].as_str().unwrap_or("").into(),
                            text: p["text"].as_str().unwrap_or("").into(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            json!({ "answer": ai::compare_tabs(&settings(), &pages)? })
        }
        "ai_tidy_tabs" => {
            let tabs: Vec<(u64, String, String)> = r["tabs"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|t| Some((t["id"].as_u64()?, t["title"].as_str().unwrap_or("").to_string(), t["url"].as_str().unwrap_or("").to_string())))
                        .collect()
                })
                .unwrap_or_default();
            json!({ "suggestions": ai::tidy_tabs(&settings(), &tabs)? })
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
            sync::mark_keyword_deleted(word);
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
        // What the menu under a sign-in field says: the last argument of its `__searchAccounts`.
        "menu_words" => lang::menu_words(),
        // What goes into every page: the bridge, the page's scripts, ease.js, forms.js, and the ad blocker's rules for WebKit.
        "page" => json!({
            "bridge": include_str!("../../shared/bridge.js"),
            "page": include_str!("../../shared/page.js"),
            "ease": include_str!("../../shared/ease.js"),
            "forms": include_str!("../../shared/forms.js"),
            // Top frame only, and only where Bitwarden keeps the passwords; it posts to "searchPasskey".
            "passkeys": include_str!("../../shared/passkeys.js"),
            "shield": shield(&settings()),
        }),
        // ---- Unified Self Password Manager & Direct Bitwarden / Vaultwarden RPCs ----
        "vault_status" => {
            let s = settings();
            let bw = bitwarden::status();
            let self_unlocked = vault::is_unlocked();
            let self_count = vault::count();
            let self_health = vault::health_report();
            let (unlocked, count, health) = if s.passwords == "bitwarden" {
                (bw.unlocked, bw.count, bw.health)
            } else {
                (self_unlocked, self_count, self_health)
            };
            json!({
                "keeper": s.passwords,
                "unlocked": unlocked,
                "has_master": vault::has_master(),
                "has_file": vault::has_file(),
                "count": count,
                "health": { "total": health.total, "reused": health.reused, "weak": health.weak },
                "bw_connected": bw.connected,
                "bw_unlocked": bw.unlocked,
                "bw_server": bw.server,
                "bw_email": bw.email,
                "bw_last_sync": bw.last_sync,
                "bw_count": bw.count,
            })
        }
        "vault_unlock" => {
            let s = settings();
            let keeper = r["keeper"].as_str().unwrap_or(s.passwords.as_str());
            if keeper == "bitwarden" {
                let pw = arg("password")?;
                match bitwarden::unlock_cached(pw) {
                    Ok(n) => json!({ "ok": true, "count": n }),
                    Err(e) => json!({ "error": e }),
                }
            } else if let Some(pw) = r["password"].as_str().filter(|p| !p.is_empty()) {
                match vault::unlock_master(pw) {
                    Ok(()) => json!({ "ok": true, "count": vault::count() }),
                    Err(e) => json!({ "error": e }),
                }
            } else if let Some(dk) = r["device_key"].as_str().filter(|k| !k.is_empty()) {
                let bytes = B64.decode(dk).map_err(|e| format!("device_key b64: {e}"))?;
                match vault::unlock_device_key(&bytes) {
                    Ok(()) => json!({ "ok": true, "count": vault::count() }),
                    Err(e) => json!({ "error": e }),
                }
            } else {
                json!({ "error": "password or device_key required" })
            }
        }
        "vault_lock" => {
            vault::lock();
            bitwarden::lock();
            json!({ "ok": true })
        }
        "vault_set_master" => {
            let current = r["current"].as_str().filter(|s| !s.is_empty());
            let next = r["next"].as_str().unwrap_or("");
            // The phone's own store is asked after: Android and iOS keep the key they are given here.
            let mut key = String::new();
            match vault::set_master_password(current, next, |k| { key = B64.encode(k); true }) {
                Ok(()) => json!({ "ok": true, "device_key": key, "has_master": !next.is_empty() }),
                Err(e) => json!({ "error": e }),
            }
        }
        "vault_device_key" => match vault::current_sym_key() {
            Some(k) => json!({ "device_key": B64.encode(&*k) }),
            None => json!({ "locked": true }),
        },
        // For what keeps its own list: whether a login saved for `saved` belongs on the page, and its address where
        // that is another of the site's.
        "same_site" => json!({
            "yes": crate::crypto::same_site(arg("url")?, arg("saved")?, 0, false),
            "on": crate::crypto::other_host(arg("url")?, arg("saved")?),
        }),
        "vault_list" => {
            let s = settings();
            let keeper = r["keeper"].as_str().unwrap_or(&s.passwords);
            let url = arg("url")?;
            let res = if keeper == "bitwarden" {
                bitwarden::list_for_url(url, s.vault_require_https)
            } else if keeper == "browser" {
                vault::list_for_url(url, s.vault_require_https)
            } else {
                Ok(vec![])
            };
            match res {
                Ok(items) => json!({
                    "locked": false,
                    "items": items.iter().map(|i| json!({
                        "id": i.id, "name": i.name, "host": i.host, "url": i.url, "user": i.user,
                        "has_totp": i.has_totp, "has_passkey": i.has_passkey, "favorite": i.favorite, "source": i.source,
                        "is_weak": i.is_weak, "is_reused": i.is_reused, "on": i.on
                    })).collect::<Vec<_>>()
                }),
                Err(e) if e == "locked" => json!({ "locked": true, "items": [] }),
                Err(e) => json!({ "error": e }),
            }
        }
        "vault_search" => {
            let s = settings();
            let q = r["text"].as_str().unwrap_or("");
            let res = if s.passwords == "bitwarden" {
                bitwarden::search(q)
            } else {
                vault::search(q)
            };
            match res {
                Ok(items) => json!({
                    "locked": false,
                    "items": items.iter().map(|i| json!({
                        "id": i.id, "name": i.name, "host": i.host, "url": i.url, "user": i.user,
                        "has_totp": i.has_totp, "has_passkey": i.has_passkey, "favorite": i.favorite, "source": i.source,
                        "is_weak": i.is_weak, "is_reused": i.is_reused
                    })).collect::<Vec<_>>()
                }),
                Err(e) if e == "locked" => json!({ "locked": true, "items": [] }),
                Err(e) => json!({ "error": e }),
            }
        }
        "vault_get" => {
            let s = settings();
            let id = arg("id")?;
            let verify_url = r["url"].as_str().filter(|u| !u.is_empty());
            let res = if r["keeper"].as_str().unwrap_or(&s.passwords) == "bitwarden" {
                bitwarden::get_secret(id, verify_url, s.vault_require_https)
            } else {
                vault::get_secret(id, verify_url, s.vault_require_https)
            };
            match res {
                Ok(sec) => json!({
                    "user": sec.user.as_str(),
                    "pass": sec.pass.as_str(),
                    "totp": sec.totp_code,
                    "totp_ttl": sec.totp_ttl,
                }),
                Err(e) if e == "locked" => json!({ "locked": true }),
                Err(e) => json!({ "error": e }),
            }
        }
        "vault_entry" => {
            let s = settings();
            let id = arg("id")?;
            let one = if s.passwords == "bitwarden" { bitwarden::get_entry(id) } else { vault::get_entry(id) };
            {
                match one {
                    Ok(e) => json!({
                        "id": e.id,
                        "name": e.name,
                        "url": e.uris.first().map(|u| u.uri.as_str()).unwrap_or(""),
                        "user": e.user,
                        "pass": e.pass,
                        "totp": e.totp,
                        "notes": e.notes,
                        "favorite": e.favorite,
                    }),
                    Err(e) if e == "locked" => json!({ "locked": true }),
                    Err(e) => json!({ "error": e }),
                }
            }
        }
        "vault_save" => {
            let s = settings();
            let bw = s.passwords == "bitwarden";
            let id = r["id"].as_str().unwrap_or("").to_string();
            // What isn't said about a login that is there stays as it is.
            let was = if id.is_empty() { None } else if bw { bitwarden::get_entry(&id).ok() } else { vault::get_entry(&id).ok() };
            let known = was.is_some();
            let was = was.unwrap_or_default();
            let said = |k: &str, was: &str| r[k].as_str().unwrap_or(was).to_string();
            let url = said("url", was.uris.first().map_or("", |u| &u.uri));
            let entry = vault::VaultEntry {
                name: said("name", &was.name),
                uris: if url.is_empty() {
                    vec![]
                } else {
                    vec![vault::VaultUri { uri: url, match_mode: r["match_mode"].as_u64().unwrap_or(0) as u8 }]
                },
                user: said("user", &was.user),
                pass: said("pass", &was.pass),
                totp: said("totp", &was.totp),
                notes: said("notes", &was.notes),
                favorite: r["favorite"].as_bool().unwrap_or(false),
                id,
                ..Default::default()
            };
            // "edit": a form that shows all of a login. Bitwarden's, without it, gets a new user name and password only.
            let res = match (bw, known) {
                (true, true) if r["edit"].as_bool() == Some(true) => bitwarden::edit_cipher(entry),
                (true, _) => bitwarden::save_cipher(entry),
                (false, true) => vault::edit_entry(entry),
                (false, false) => vault::save_entry(entry),
            };
            match res {
                Ok((id, prev)) => json!({
                    "ok": true,
                    "id": id,
                    "previous": prev.map(|p| json!({
                        "id": p.id, "name": p.name, "user": p.user, "pass": p.pass,
                        "url": p.uris.first().map(|u| u.uri.clone()).unwrap_or_default(),
                        "totp": p.totp, "notes": p.notes, "favorite": p.favorite
                    }))
                }),
                Err(e) => json!({ "error": e }),
            }
        }
        "vault_delete" => {
            let s = settings();
            let id = arg("id")?;
            let res = if s.passwords == "bitwarden" {
                bitwarden::delete_cipher(id).map(|_| ())
            } else {
                vault::delete_entry(id).map(|_| ())
            };
            match res {
                Ok(()) => json!({ "ok": true }),
                Err(e) => json!({ "error": e }),
            }
        }
        // A page's navigator.credentials: what to put to the person, then their yes. `url` is what the engine
        // says is loaded, never what the page says.
        // A script for the page at `url` and no other (what fills a password, what answers for a passkey).
        "only_at" => json!({ "text": address::only_at(arg("url")?, arg("js")?) }),
        "passkey_ask" => passkey::ask(arg("kind")?, arg("url")?, &r["options"], &trust()),
        "passkey_listed" => json!({ "yes": passkey::listed(arg("url")?, &r["options"]) }),
        "passkey_answer" => passkey::answer(arg("kind")?, arg("url")?, &r["options"], arg("choice")?, &trust()),
        // For the system's keyring or keystore, where `passkey_password` is off; handed back as `key`.
        // At a start, where `vault_stay_open` is on: the kept key opens the vault that was open.
        "vault_resume" => {
            let key = crypto::Secret::new(B64.decode(arg("key")?).map_err(|_| "no key")?);
            json!({ "yes": if r["keeper"] == "bitwarden" { bitwarden::resume(&key) } else { vault::resume(&key) } })
        }
        // A desktop keeps its own crash logs; the phones' stores have theirs.
        "crash_watch" => json!({ "news": crash::watch(arg("app")?, arg("engine")?) }),
        #[cfg(target_os = "linux")]
        "keepassxc" => crate::keepassxc::call(&r),
        "crash_logs" => json!({ "n": crash::logs().len(), "dir": crash::dir(), "latest": crash::latest() }),
        "bw_key" => json!({ "key": bitwarden::vault_key().map(|k| B64.encode(&*k)) }),
        "vault_generate" if r["mode"].as_str() == Some("passphrase") || (r["words"].is_u64() && r["mode"].as_str() != Some("password")) => {
            let words = r["words"].as_u64().unwrap_or(6) as usize;
            let sep = r["separator"].as_str().unwrap_or("-");
            let cap = r["capitalize"].as_bool().unwrap_or(false);
            let num = r["include_number"].as_bool().unwrap_or(false);
            let pw = crypto::generate_passphrase_opts(words, sep, cap, num);
            let bits = crypto::entropy_bits_passphrase(words, num);
            json!({ "password": pw, "bits": bits })
        }
        "vault_generate" => {
            let len = r["length"].as_u64().unwrap_or(20) as usize;
            let upper = r["upper"].as_bool().unwrap_or(true);
            let lower = r["lower"].as_bool().unwrap_or(true);
            let digits = r["digits"].as_bool().unwrap_or(true);
            let symbols = r["symbols"].as_bool().unwrap_or(true);
            let avoid = r["avoid_ambiguous"].as_bool().unwrap_or(true);
            let pw = crypto::generate_password_opts(len, upper, lower, digits, symbols, avoid);
            let bits = crypto::entropy_bits_password(len, upper, lower, digits, symbols, avoid);
            json!({ "password": pw, "bits": bits })
        }
        // The logins of another manager's file, for a browser that keeps its own: where, who, the password, and whether
        // there is a code or a note with it.
        "import_read" => match crate::import::read_file(std::path::Path::new(arg("path")?)) {
            Ok(f) => json!({ "left": f.left, "logins": f.logins.iter().map(|e| json!({ "hosts": e.uris.iter().map(|u| address::host(&u.uri)).collect::<Vec<_>>(), "user": e.user, "pass": e.pass, "more": !e.totp.is_empty() || !e.notes.is_empty() })).collect::<Vec<_>>() }),
            Err(e) => json!({ "error": e }),
        },
        // Bookmarks and logins, from and to other browsers (marks.rs), for a browser that keeps its own.
        "marks_nearby" => json!({ "found": crate::marks::nearby(std::path::Path::new(arg("me")?)).into_iter().map(|(name, marks)| json!({ "name": name, "marks": marks })).collect::<Vec<_>>() }),
        "marks_read" => match crate::marks::read_file(std::path::Path::new(arg("path")?)) {
            Ok(marks) => json!({ "marks": marks }),
            Err(e) => json!({ "error": e }),
        },
        "marks_write" => {
            let marks: Vec<store::Bookmark> = serde_json::from_value(r["marks"].clone()).map_err(|e| e.to_string())?;
            store::write_private_at(std::path::Path::new(arg("path")?), &crate::marks::write(&marks))?;
            json!({ "ok": true })
        }
        "logins_write" => {
            let s = |v: &Value| v.as_str().unwrap_or("").to_string();
            let logins: Vec<_> = r["logins"].as_array().into_iter().flatten().map(|l| vault::VaultEntry { name: s(&l["host"]), uris: vec![vault::VaultUri { uri: format!("https://{}/", s(&l["host"])), match_mode: 0 }], user: s(&l["user"]), pass: s(&l["pass"]), ..Default::default() }).collect();
            store::write_private_at(std::path::Path::new(arg("path")?), &crate::import::csv_of(&logins))?;
            json!({ "ok": true })
        }
        "vault_import" => match crate::import::read(arg("text")?.as_bytes()).and_then(|f| vault::add_new(f.logins, false)) {
            Ok(n) => json!({ "ok": true, "imported": n.new, "same": n.same, "other": n.other }),
            Err(e) => json!({ "error": e }),
        },
        "vault_export" => match vault::export_bitwarden_json() {
            Ok(data) => json!({ "ok": true, "data": data }),
            Err(e) => json!({ "error": e }),
        },
        "vault_hibp_check" => {
            if let Some(pw) = r["password"].as_str().filter(|p| !p.is_empty()) {
                match hibp::check_password(pw) {
                    Ok(count) => json!({ "count": count }),
                    Err(e) => json!({ "error": e }),
                }
            } else {
                let s = settings();
                let pairs = if s.passwords == "bitwarden" {
                    bitwarden::password_pairs()
                } else {
                    vault::password_pairs()
                };
                match pairs.and_then(|p| hibp::audit_entries(&p).map(|res| (p.len(), res))) {
                    Ok((checked, results)) => {
                        let breached = results.values().filter(|&&c| c > 0).count();
                        json!({ "checked": checked, "breached": breached, "results": results })
                    }
                    Err(e) => json!({ "error": e }),
                }
            }
        }
        "bw_login" => {
            let s = settings();
            let server = r["server"].as_str().unwrap_or(&s.bitwarden_server);
            let email = r["email"].as_str().unwrap_or(&s.bitwarden_email);
            let pw = arg("password")?;
            let ca = r["ca_pem"].as_str().unwrap_or(&s.bitwarden_ca_pem);
            let tf = match (r["two_factor_provider"].as_u64(), r["two_factor_token"].as_str()) {
                (Some(p), Some(tok)) if !tok.trim().is_empty() => Some((p as u8, tok)),
                _ => None,
            };
            match bitwarden::login(server, email, pw, tf, ca) {
                Ok(bitwarden::LoginOutcome::Ok { count }) => json!({ "ok": true, "count": count }),
                Ok(bitwarden::LoginOutcome::TwoFactorRequired { providers }) => json!({
                    "two_factor": providers.iter().map(|p| json!({ "id": p.id, "name": p.name })).collect::<Vec<_>>()
                }),
                Err(e) => json!({ "error": e }),
            }
        }
        "bw_sync" => match bitwarden::sync() {
            Ok(n) => json!({ "ok": true, "count": n }),
            Err(e) => json!({ "error": e }),
        },
        "bw_logout" => {
            bitwarden::logout();
            json!({ "ok": true })
        },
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
            if !r["on"].as_bool().ok_or("no on")? {
                sync::mark_bookmark_deleted(url);
            } else {
                marks.push(store::Bookmark { url: url.into(), title: arg("title")?.into(), folder: String::new() });
            }
            store::save(MARKS, &marks);
            json!({ "ok": true })
        }
        "downloads" => json!({ "files": &*phone_downloads() }),
        // One entry per file, newest first. Its path is the file's name in the phone's folder for them.
        // An entry there already keeps its place and when it began; without "done" it is taken away.
        "download" => {
            let path = arg("path")?;
            if !valid_download_name(path) {
                return Err("invalid download name".into());
            }
            let mut all = phone_downloads();
            let at = all.iter().position(|d| d.path == path);
            if let Some(done) = r["done"].as_bool() {
                let url = arg("url")?;
                let was = at.map(|i| &all[i]);
                // Both phone shells omit the source URL for private downloads.
                let private = url.is_empty() || was.is_some_and(|d| d.private) || r["private"] == true;
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                let one = store::Download {
                    private,
                    url: if private { String::new() } else { url.into() },
                    path: path.into(),
                    done,
                    size: r["size"].as_u64().unwrap_or(was.as_ref().map_or(0, |w| w.size)),
                    when: was.as_ref().map_or(now, |w| w.when),
                    paused: !done && r["paused"].as_bool().unwrap_or(false),
                };
                if let Some(i) = at { all[i] = one; } else { all.insert(0, one); }
            } else if let Some(i) = at {
                all.remove(i);
            }
            store::save(DOWNLOADS, &store::downloads_for_disk(&all, false));
            json!({ "ok": true })
        }
        // The finished ones off the list; their files stay.
        "downloads_tidy" => {
            let mut all = phone_downloads();
            store::clear_finished_downloads(&mut all);
            store::save(DOWNLOADS, &store::downloads_for_disk(&all, false));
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

fn valid_download_name(path: &str) -> bool {
    !matches!(path, "" | "." | "..") && !path.contains(['/', '\\', '\0'])
}

fn phone_downloads() -> std::sync::MutexGuard<'static, Vec<store::Download>> {
    use std::sync::{Mutex, OnceLock};
    static ROWS: OnceLock<Mutex<Vec<store::Download>>> = OnceLock::new();
    ROWS.get_or_init(|| {
        let mut rows: Vec<store::Download> = store::load(DOWNLOADS);
        rows.retain(|d| valid_download_name(&d.path));
        for d in &mut rows { d.private = d.url.is_empty(); }
        Mutex::new(rows)
    }).lock().unwrap_or_else(|e| e.into_inner())
}

fn settings() -> store::Settings {
    store::load_settings()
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
        let (_one, dir) = store::test_home();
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
        assert_eq!(ask(json!({"op":"settings"}))["wall_value"], crate::brand::WALL);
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

        assert!(call(r#"{"op":"download","path":"../escape","url":"","done":true}"#).contains("invalid download name"));
        ask(json!({"op":"download","path":"private.pdf","url":"","done":false}));
        ask(json!({"op":"download","path":"private.pdf","url":"https://example.org/hidden","done":true}));
        let rows = ask(json!({"op":"downloads"}));
        assert_eq!(rows["files"][0]["url"], "");
        assert_eq!(rows["files"][0]["done"], true);
        assert!(store::load::<Vec<store::Download>>(DOWNLOADS).is_empty());
        ask(json!({"op":"downloads_tidy"}));
        assert_eq!(ask(json!({"op":"downloads"}))["files"], json!([]));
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
        // A login's change says only what changed; the rest of it, shown by no phone, stays.
        assert!(ask(json!({"op":"set","name":"passwords","value":"app"}))["error"].is_null());
        vault::unlock_device_key(&*crate::crypto::random_sym_key()).unwrap();
        let uri = |u: &str, m| vault::VaultUri { uri: u.into(), match_mode: m };
        let (id, _) = vault::save_entry(vault::VaultEntry { name: "Mine".into(), uris: vec![uri("https://a.org/in", 3), uri("https://b.org", 1)], user: "al".into(), pass: "Old!1234".into(), totp: "JBSWY3DP".into(), notes: "n".into(), favorite: true, ..Default::default() }).unwrap();
        assert_eq!(ask(json!({"op":"vault_save","id":id,"user":"bo"}))["ok"], true);
        let now = vault::get_entry(&id).unwrap();
        assert_eq!((now.user.as_str(), now.pass.as_str(), now.name.as_str(), now.totp.as_str(), now.notes.as_str(), now.favorite), ("bo", "Old!1234", "Mine", "JBSWY3DP", "n", true));
        assert_eq!(now.uris, vec![uri("https://a.org/in", 3), uri("https://b.org", 1)]);
        assert_eq!(ask(json!({"op":"vault_save","id":id,"url":"https://c.org","edit":true}))["ok"], true);
        let now = vault::get_entry(&id).unwrap();
        assert_eq!((now.uris, now.user.as_str(), now.favorite), (vec![uri("https://c.org", 3), uri("https://b.org", 1)], "bo", true));
        vault::lock();
        for mode in ["gdrive", "sftp", "nfs", "smb", "ftp", "icloud", "onedrive", "dropbox", "webdav", "folder", "off"] {
            let r = ask(json!({"op":"set","name":"sync_mode","value":mode}));
            assert!(r["error"].is_null(), "sync_mode {mode} failed: {r}");
        }
        let r = ask(json!({"op":"set","name":"sync_interval_minutes","value":15}));
        assert!(r["error"].is_null(), "sync_interval_minutes failed: {r}");
        let r = ask(json!({"op":"set","name":"sync_ftp_tls","value":false}));
        assert!(r["error"].is_null(), "sync_ftp_tls failed: {r}");
        let bad = ask(json!({"op":"set","name":"sync_interval_minutes","value":7}));
        assert!(bad["error"].is_string());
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
