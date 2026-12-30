// The app testing itself: SEARCH_TEST=<script> plays a script of steps through the same
// functions the keys, the field and Settings call, checks what came of each, and writes
// PASS / FAIL lines to <SEARCH_HOME>/test-report.txt (and stdout). Nothing happens unless the
// variable is set. The same script runs on Linux, Windows and macOS, so one report per system.
//
// A step per line; `#` starts a comment.
//   go <typed>                 type into the address field and press Return
//   key <Cmd>                  a command, as its key does it (NewTab, Close, Back, Reload, Split…)
//   wait <ms>                  let pages load or settle
//   set <setting> <json>       change a setting as Settings does (then settings_changed)
//   settings                   open Settings as a tab
//   import <path>              choose that file under Bring in passwords
//   section <id>               show a Settings section
//   zoom                       the window maximised, or back, as its green light does
//   find <words>               find on the page
//   store add                  press the store bar's Add to Antarjāla (on an extension's store page)
//   mark <name>                print MARK <name> and hold 3 s, for an outside screenshot
//
// Real input: mouse and key events go into the window as the system would deliver them, through
// hit-testing, hover, drag and the keymap. <part> is any piece of the name a part was drawn under
// (view.rs `probe`): newtab, door, ext-door, field, store-add, find-setting, "row <address> <title>",
// "close <address> <title>", "pin …", "section <id>", "switch <id>", "choice <id> <label>",
// "picture <id> <label>". The last part drawn that matches wins.
//   click <part>               press and release the left button on its middle
//   dblclick <part> / rclick <part>
//   hover <part>               move the pointer there
//   drag <part> -> <part>      press on one, move in steps, release on the other
//   type <text>                type the text, a key at a time
//   press <keys>               one key combo: enter, escape, mod-t (⌘ on macOS, Ctrl elsewhere)…
//   expect part <part>         that part is drawn now
//   expect setting <key> <json> a setting has that value
//   expect order <a> <b>       a tab whose address contains <a> comes before one with <b>
//   expect url <text>          the tab in front's address contains <text>
//   expect title <text>        its title contains <text>
//   expect tabs <n>            this space has n tabs
//   expect field open|closed   the address field
//   expect active settings     Settings is the tab in front
//   expect split on|off        Split View
//   expect saved <text>        session.json, after saving, contains <text>
//   expect ext <id>            that extension is installed and on
//   expect read <0..1>         how far the tab in front is read, within 0.1
//   expect storebar on|off     the store bar shows for the page in front
//   expect glass whole|inset   what is blurred behind the window: all of it, or all but its shadow
//   js <expression> => <text>  the page's answer to <expression> contains <text>
//   pageclick <x> <y>          a real click at that point of the page (Linux)
//   endpage                    the page's process ends, as when the system takes it (Linux)
//   lowmemory                  as when memory runs low: the tab left longest ago sleeps
//   expect awake <n>           n tabs have their page
//   quit                       end (the report is written as steps run)

use crate::browser::{Browser, Mode, SETTINGS_URL};
use crate::keys::Cmd;
use gpui_kit::{Context, Window};
use gpui_kit::{point, px, Bounds, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, PlatformInput, Point};
use std::io::Write;
use std::time::Duration;

pub struct SelfTest {
    steps: Vec<String>,
    next: usize,
    report: std::path::PathBuf,
    pub answer: Option<String>,
    passed: usize,
    failed: usize,
    /// Half-seconds a "mark" has waited for its picture.
    held: u32,
    /// Keys and mouse events still to be given to the window, in this order.
    queue: std::collections::VecDeque<Given>,
    giving: bool,
}

enum Given {
    Event(PlatformInput),
    Key(Keystroke),
}

/// Starts the script named by SEARCH_TEST, if any, once the window is up.
pub fn start(b: &mut Browser, cx: &mut Context<Browser>) {
    let Ok(path) = std::env::var("SEARCH_TEST") else { return };
    let Ok(text) = std::fs::read_to_string(&path) else {
        eprintln!("SEARCH_TEST: can't read {path}");
        return;
    };
    let steps = text.lines().map(|l| l.split('#').next().unwrap_or("").trim().to_string()).filter(|l| !l.is_empty()).collect();
    let report = crate::store::home().join("test-report.txt");
    let _ = std::fs::write(&report, format!("Antarjāla self-test on {} ({})\n", std::env::consts::OS, std::env::consts::ARCH));
    b.selftest = Some(SelfTest { steps, next: 0, report, answer: None, passed: 0, failed: 0, held: 0, queue: Default::default(), giving: false });
    b.link.later(Duration::from_millis(1500), |b, w, cx| step(b, w, cx));
    cx.notify();
}

fn log(b: &mut Browser, line: &str) {
    println!("{line}");
    if let Some(t) = &b.selftest {
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&t.report) {
            let _ = writeln!(f, "{line}");
        }
    }
}

fn judge(b: &mut Browser, step: &str, ok: bool, detail: String) {
    if let Some(t) = b.selftest.as_mut() {
        if ok { t.passed += 1 } else { t.failed += 1 }
    }
    log(b, &format!("{} {step}{}", if ok { "PASS" } else { "FAIL" }, if ok || detail.is_empty() { String::new() } else { format!("  — {detail}") }));
}

fn cmd(name: &str) -> Option<Cmd> {
    use Cmd::*;
    Some(match name {
        "Address" => Address,
        "Switcher" => Switcher,
        "NewTab" => NewTab,
        "NewPrivate" => NewPrivate,
        "Close" => Close,
        "Reopen" => Reopen,
        "Back" => Back,
        "Forward" => Forward,
        "PrevTab" => PrevTab,
        "NextTab" => NextTab,
        "Bookmark" => Bookmark,
        "Read" => Read,
        "Inspect" => Inspect,
        "Find" => Find,
        "Duplicate" => Duplicate,
        "History" => History,
        "Bookmarks" => Bookmarks,
        "Downloads" => Downloads,
        "Settings" => Settings,
        "Ai" => Ai,
        "Reload" => Reload,
        "ZoomIn" => ZoomIn,
        "ZoomOut" => ZoomOut,
        "ZoomReset" => ZoomReset,
        "Split" => Split,
        "Fold" => Fold,
        "CompactSide" => CompactSide,
        "Layout" => Layout,
        "Escape" => Escape,
        _ => return None,
    })
}

/// Runs the next step, then schedules the one after.
fn step(b: &mut Browser, w: &mut Window, cx: &mut Context<Browser>) {
    // Not before the last step's keys and clicks have all been given.
    if b.selftest.as_ref().is_some_and(|t| t.giving) {
        return b.link.later(Duration::from_millis(100), |b, w, cx| step(b, w, cx));
    }
    let Some((line, i, total)) = b.selftest.as_ref().map(|t| (t.steps.get(t.next).cloned(), t.next, t.steps.len())) else { return };
    let Some(line) = line else { return finish(b, cx) };
    if let Some(t) = b.selftest.as_mut() {
        t.next += 1;
    }
    let (verb, rest) = line.split_once(' ').unwrap_or((line.as_str(), ""));
    let rest = rest.trim().to_string();
    let mut pause = 400u64;
    let id = b.active();
    // After a step that loads a page, wait for its load to finish (up to 15 s) before going on.
    let loads_before = b.tab(id).map_or(0, |t| t.loads);
    let mut settle = false;
    match verb {
        "go" => {
            b.open_field(Mode::Address, w, cx);
            b.field.update(cx, |s, cx| s.set_value(rest.clone(), w, cx));
            b.go(w, cx);
            settle = true;
        }
        "key" => match cmd(&rest) {
            Some(c) => {
                settle = matches!(c, Cmd::Back | Cmd::Forward | Cmd::Reload);
                b.run(c, w, cx);
            }
            None => judge(b, &line, false, "no such command".into()),
        },
        "wait" => pause = rest.parse().unwrap_or(1000),
        "set" => {
            let (key, value) = rest.split_once(' ').unwrap_or((rest.as_str(), "null"));
            let mut all = serde_json::to_value(&b.settings).unwrap_or_default();
            match serde_json::from_str::<serde_json::Value>(value) {
                Ok(v) if all.get(key).is_some() => {
                    all[key] = v;
                    match serde_json::from_value(all) {
                        Ok(s) => {
                            b.settings = s;
                            b.settings_changed(w, cx);
                        }
                        Err(e) => judge(b, &line, false, e.to_string()),
                    }
                }
                _ => judge(b, &line, false, "unknown setting or bad value".into()),
            }
        }
        "settings" => b.open_settings(w, cx),
        // The app fails, as a bug of its own or of the web engine's would have it.
        "crash" if rest == "native" => unsafe { std::ptr::null_mut::<u8>().write_volatile(1) },
        "crash" => panic!("asked to, at `https://secret.example/?token=1`"),
        "zoom" => w.zoom_window(),
        // What the sign-in script would say from its own world (a test can't make the real click it needs).
        "vault" => crate::vault::message(b, id, &rest, cx),
        // In the sign-in script's own world, which the page's scripts can't see: what it finds goes on the page to be read.
        "forms" => crate::vault::forms_js(b, id, &rest),
        // A file of another manager's logins, as its window would give it.
        "import" => crate::vault::bring_read(b, rest.clone().into(), cx),
        "resize" => {
            let (wide, high) = rest.split_once(' ').unwrap_or((&rest, "560"));
            w.resize(gpui_kit::size(px(wide.parse().unwrap_or(640.)), px(high.parse().unwrap_or(560.))));
        }
        "marksin" => crate::vault::marks_read(b, std::path::Path::new(&rest), cx),
        // savein <folder>: chosen in Settings, as its window would answer. saveas <path|cancel>: where the next ones go.
        "savein" => {
            let _ = std::fs::create_dir_all(&rest);
            crate::vault::downloads_in(b, std::path::Path::new(&rest), cx);
        }
        "saveas" => *crate::fetch::ANSWER.lock().unwrap() = Some(if rest == "cancel" { String::new() } else { rest.clone() }),
        "drop" => {
            let _ = std::fs::remove_dir(&rest);
            cx.notify();
        }
        "marksout" => crate::vault::write_out(b, false, std::path::Path::new(&rest), cx),
        "loginsout" => crate::vault::write_out(b, true, std::path::Path::new(&rest), cx),
        // Presses the offer's button (Save, Update, Unlock).
        "accept" => match b.offer.take().and_then(|o| o.yes) {
            Some((_, act)) => act(b, w, cx),
            None => judge(b, &line, false, "no offer to accept".into()),
        },
        "section" => {
            b.settings_section = rest.clone();
            cx.notify();
        }
        "find" => {
            b.open_find(w, cx);
            b.find.update(cx, |s, cx| s.set_value(rest.clone(), w, cx));
            pause = 1200;
        }
        "store" => match b.tab(id).and_then(|t| crate::ext::store_page(&t.url)) {
            Some(ext) => {
                crate::ext::add_from_store(b, &ext, cx);
                pause = 1000;
            }
            None => judge(b, &line, false, "not an extension's store page".into()),
        },
        "mark" => {
            // With SEARCH_MARKS set (the Mac, where the app can't be pictured from a script), the test holds
            // still until "<SEARCH_MARKS>/<name>" appears, up to two minutes, so a picture is taken in time.
            let held = b.selftest.as_ref().map_or(0, |t| t.held);
            if held == 0 {
                log(b, &format!("MARK {rest}"));
            }
            match std::env::var("SEARCH_MARKS").map(|d| std::path::Path::new(&d).join(&rest)) {
                Ok(flag) if !flag.exists() && held < 240 => {
                    if let Some(t) = b.selftest.as_mut() {
                        t.held += 1;
                        t.next -= 1;
                    }
                    pause = 500;
                }
                Ok(flag) => {
                    let _ = std::fs::remove_file(flag);
                    if let Some(t) = b.selftest.as_mut() {
                        t.held = 0;
                    }
                }
                // Long enough for an outside screenshot; Windows' screenshot task starts slowly.
                Err(_) => pause = if cfg!(windows) { 8000 } else { 3000 },
            }
        }
        "click" | "dblclick" | "rclick" | "hover" => match part(&rest) {
            Some(b2) => {
                let at = b2.center();
                let (button, count) = match verb { "rclick" => (MouseButton::Right, 1), "dblclick" => (MouseButton::Left, 2), _ => (MouseButton::Left, 1) };
                let mut evs = vec![mv(at, None)];
                if verb != "hover" {
                    for n in 1..=count {
                        evs.push(PlatformInput::MouseDown(MouseDownEvent { button, position: at, modifiers: Modifiers::default(), click_count: n, first_mouse: false }));
                        evs.push(PlatformInput::MouseUp(MouseUpEvent { button, position: at, modifiers: Modifiers::default(), click_count: n }));
                    }
                }
                send(b, evs);
                pause = 700;
            }
            None => judge(b, &line, false, format!("nothing drawn as {rest:?}; drawn: {}", crate::view::PROBES.with(|p| p.borrow().iter().map(|x| x.0.clone()).collect::<Vec<_>>().join(" | ")))),
        },
        // A drag lets go at the target's near edge, which moves a tab there; merge on its middle.
        "drag" | "merge" => {
            let (from, to) = rest.split_once("->").map_or((rest.clone(), String::new()), |(a, z)| (a.trim().to_string(), z.trim().to_string()));
            match (part(&from), part(&to)) {
                (Some(a), Some(_)) => {
                    // Press and move a little to start the drag, then aim at where the target is
                    // drawn once dragging has begun (the column makes room to pin), as a person would.
                    let a = a.center();
                    let mut evs = vec![mv(a, None), PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: a, modifiers: Modifiers::default(), click_count: 1, first_mouse: false })];
                    for i in 1..=3 {
                        evs.push(mv(point(a.x, a.y - px(4. * i as f32)), Some(MouseButton::Left)));
                    }
                    send(b, evs);
                    let line2 = line.clone();
                    let middle = verb == "merge";
                    b.link.later(Duration::from_millis(500), move |b, _, _| {
                        let Some(z) = part(&to) else { return judge(b, &line2, false, format!("{to:?} went away during the drag")) };
                        let z = if middle { z.center() } else { point(z.center().x, z.top() + px(4.)) };
                        let s0 = point(a.x, a.y - px(12.));
                        let mut evs: Vec<_> = (1..=8).map(|i| {
                            let f = i as f32 / 8.;
                            mv(point(s0.x + (z.x - s0.x) * f, s0.y + (z.y - s0.y) * f), Some(MouseButton::Left))
                        }).collect();
                        evs.push(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: z, modifiers: Modifiers::default(), click_count: 1 }));
                        send(b, evs);
                    });
                    pause = 1500;
                }
                _ => judge(b, &line, false, format!("nothing drawn as {from:?} or {to:?}")),
            }
        }
        "type" | "press" => {
            let keys: Vec<String> = if verb == "press" {
                let primary = if cfg!(target_os = "macos") { "cmd-" } else { "ctrl-" };
                vec![rest.replace("mod-", primary)]
            } else {
                rest.chars().map(|c| match c { ' ' => "space".to_string(), c if c.is_ascii_uppercase() => format!("shift-{}", c.to_ascii_lowercase()), c => c.to_string() }).collect()
            };
            let mut bad = None;
            let strokes: Vec<Keystroke> = keys.iter().filter_map(|k| Keystroke::parse(Box::leak(k.clone().into_boxed_str())).map_err(|_| bad = Some(k.clone())).ok()).collect();
            if let Some(k) = bad {
                judge(b, &line, false, format!("can't read the key {k:?}"));
            } else {
                give(b, strokes.into_iter().map(Given::Key));
                // Return in the field opens a page: wait for it as `go` does.
                settle = verb == "press" && rest == "enter";
            }
        }
        "expect" => {
            let (what, want) = rest.split_once(' ').unwrap_or((rest.as_str(), ""));
            let tab = b.tab(id);
            let (ok, got) = match what {
                "url" => tab.map_or((false, String::new()), |t| (t.url.contains(want), t.url.clone())),
                "title" => tab.map_or((false, String::new()), |t| (t.title.to_lowercase().contains(&want.to_lowercase()), t.title.clone())),
                "tabs" => {
                    let n = b.cur().tabs.len();
                    (n.to_string() == want, n.to_string())
                }
                "field" => (b.field_open == (want == "open"), if b.field_open { "open" } else { "closed" }.into()),
                "active" => tab.map_or((false, String::new()), |t| (t.url == SETTINGS_URL, t.url.clone())),
                "split" => {
                    let n = b.cur().split().map_or(0, |s| s.tabs.len());
                    (if want == "on" { n > 1 } else { n == want.parse().unwrap_or(0) }, n.to_string())
                }
                "menu" => (b.menu.is_some() == (want == "open"), if b.menu.is_some() { "open" } else { "closed" }.into()),
                "inspector" => {
                    #[cfg(any(debug_assertions, feature = "apple-private"))]
                    let on = tab.and_then(|t| t.handle.as_ref()).map_or(false, |h| h.raw().is_devtools_open());
                    #[cfg(not(any(debug_assertions, feature = "apple-private")))]
                    let on = false;
                    (on == (want == "open"), if on { "open" } else { "closed" }.into())
                }
                // Where a split's lines are, as parts of the whole.
                "lines" => {
                    let got = b.cur().split().map_or((0., 0.), |s| (s.x, s.y));
                    let (x, y) = want.split_once(' ').map_or((0., 0.), |(x, y)| (x.parse().unwrap_or(0.), y.parse().unwrap_or(0.)));
                    ((got.0 - x as f32).abs() < 0.02 && (got.1 - y as f32).abs() < 0.02, format!("{:.2} {:.2}", got.0, got.1))
                }
                "ext" => {
                    let on = b.exts.list.iter().any(|e| e.info.id == want && e.info.enabled);
                    (on, b.exts.list.iter().map(|e| e.info.name.clone()).collect::<Vec<_>>().join(", "))
                }
                "noext" => (b.exts.get(want).is_none(), want.into()),
                // Seconds since the tab was last used: a page being listened to keeps it near nought.
                "used" => {
                    let ago = tab.map_or(u64::MAX, |t| crate::store::now().saturating_sub(t.used));
                    (ago <= want.parse().unwrap_or(0), ago.to_string())
                }
                "read" => {
                    let r = tab.map_or(0., |t| t.read);
                    let want: f32 = want.parse().unwrap_or(-1.);
                    ((r - want).abs() <= 0.1, format!("{r:.2}"))
                }
                "glass" => {
                    let (s, size, at) = (w.scale_factor(), w.viewport_size(), b.glass_box.unwrap_or_default());
                    let whole = at == [0, 0, (f32::from(size.width) * s) as i64, (f32::from(size.height) * s) as i64];
                    (if want == "whole" { whole } else { at[0] > 0 && at[1] > 0 }, format!("{at:?} of {size:?}"))
                }
                "storebar" => {
                    let shows = tab.map_or(false, |t| crate::ext::store_page(&t.url).is_some());
                    (shows == (want == "on"), if shows { "on" } else { "off" }.into())
                }
                // How many tabs have their page.
                "awake" => {
                    let n = b.tabs_all().filter(|t| t.view.is_some()).count();
                    (n.to_string() == want, n.to_string())
                }
                "file" => (std::path::Path::new(want).is_file(), String::new()),
                "nofile" => (!std::path::Path::new(want).exists(), String::new()),
                "listed" => (b.downloads.len().to_string() == want, b.downloads.len().to_string()),
                "part" => (part(want).is_some(), String::new()),
                "nopart" => (part(want).is_none(), String::new()),
                "setting" => {
                    let (key, value) = want.split_once(' ').unwrap_or((want, "null"));
                    let now = serde_json::to_value(&b.settings).unwrap_or_default().get(key).cloned().unwrap_or_default();
                    (serde_json::from_str::<serde_json::Value>(value).map_or(false, |v| v == now), now.to_string())
                }
                "order" => {
                    let (x, y) = want.split_once(' ').unwrap_or((want, ""));
                    let at = |s: &str| b.cur().tabs.iter().position(|t| t.url.contains(s));
                    let (i, j) = (at(x), at(y));
                    (matches!((i, j), (Some(i), Some(j)) if i < j), format!("{i:?} {j:?}"))
                }
                // A download: "<name> going|paused|done|none", and for one coming, at least two parts at once.
                "download" => {
                    let (name, state) = want.rsplit_once(' ').unwrap_or((want, ""));
                    let path = crate::store::downloads().join(name).to_string_lossy().to_string();
                    let seen = crate::fetch::seen(b, &path);
                    let listed = b.downloads.iter().find(|d| d.path == path);
                    let now = match (&seen, listed) {
                        (Some(s), _) if s.state == crate::fetch::State::Going => format!("going {}", s.parts.len()),
                        (Some(_), _) => "paused".to_string(),
                        (None, Some(d)) if d.done => "done".into(),
                        (None, Some(_)) => "stopped".into(),
                        (None, None) => "none".into(),
                    };
                    (now.split(' ').next() == Some(state), now)
                }
                // The file's SHA-256, to know it came whole and in order.
                "sha" => {
                    use sha2::Digest;
                    let (name, hex) = want.rsplit_once(' ').unwrap_or((want, ""));
                    let got = std::fs::read(crate::store::downloads().join(name)).map(|d| sha2::Sha256::digest(&d).iter().map(|x| format!("{x:02x}")).collect::<String>()).unwrap_or("none".into());
                    (got == hex, got)
                }
                "told" => {
                    let t = b.told.first().cloned().unwrap_or_default();
                    (t.contains(want), t)
                }
                // What the passkey card says.
                "passkey" => {
                    let t = b.passkey.as_ref().map(|a| format!("{} {}", a.text, a.say)).unwrap_or_default();
                    (t.contains(want), t)
                }
                "nooffer" => (b.offer.is_none(), b.offer.as_ref().map(|o| o.text.clone()).unwrap_or_default()),
                "offer" => {
                    let t = b.offer.as_ref().map(|o| o.text.clone()).unwrap_or_default();
                    (t.contains(want), t)
                }
                "saved" => {
                    b.save_now();
                    let s = std::fs::read_to_string(crate::store::home().join("session.json")).unwrap_or_default();
                    (s.contains(want), format!("{} bytes", s.len()))
                }
                _ => (false, "unknown expectation".into()),
            };
            let ids: Vec<String> = b.cur().tabs.iter().map(|t| format!("{}{}:{}", if t.id == id { "*" } else { "" }, t.id, if t.url.is_empty() { "blank" } else { &t.url })).collect();
            judge(b, &line, ok, format!("got {got} (tabs {})", ids.join(" ")));
        }
        "js" => {
            let (expr, _) = rest.split_once("=>").unwrap_or((rest.as_str(), ""));
            if let Some(t) = b.selftest.as_mut() {
                t.answer = None;
            }
            crate::web::ask_test(b, id, expr.trim());
            // The answer arrives as a searchResult; it is judged after a short wait.
            let line2 = line.clone();
            b.link.later(Duration::from_millis(8000), move |b, w, cx| {
                let want = line2.split_once("=>").map_or("", |x| x.1).trim().to_string();
                let got = b.selftest.as_ref().and_then(|t| t.answer.clone());
                let ok = got.as_deref().map_or(false, |g| g.contains(&want));
                judge(b, &line2, ok, format!("got {}", got.unwrap_or_else(|| "no answer".into())));
                step(b, w, cx);
            });
            return;
        }
        "popup" => crate::ext::click(b, rest.trim(), w, cx),
        // `popjs expr => want`: like `js`, in the open extension popup.
        "popjs" => {
            let (expr, _) = rest.split_once("=>").unwrap_or((rest.as_str(), ""));
            let got = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
            if let Some(pp) = b.exts.popup.as_ref() {
                let js = format!("(function(){{try{{return String({})}}catch(e){{return 'error: '+e}}}})()", expr.trim());
                let g = got.clone();
                let _ = pp.view.read(cx).raw().evaluate_script_with_callback(&js, move |r| *g.lock().unwrap() = Some(r));
            }
            let line2 = line.clone();
            b.link.later(Duration::from_millis(3000), move |b, w, cx| {
                let want = line2.split_once("=>").map_or("", |x| x.1).trim().to_string();
                let got = got.lock().unwrap().clone();
                let ok = got.as_deref().map_or(false, |g| g.contains(&want));
                judge(b, &line2, ok, format!("got {}", got.unwrap_or_else(|| "no answer".into())));
                step(b, w, cx);
            });
            return;
        }
        // A download by its file's name: paused, gone on with.
        "dlpause" | "dlresume" => {
            let path = crate::store::downloads().join(&rest).to_string_lossy().to_string();
            if verb == "dlpause" { crate::fetch::pause(b, &path, cx) } else { crate::fetch::resume(b, &path, cx) }
            pause = 800;
        }
        // The page's process ended, as when the system takes it; and memory running low.
        #[cfg(target_os = "linux")]
        "endpage" => {
            crate::native::end_page(b, id);
            pause = 2500;
        }
        // pageclick <x> <y>: a real click at that point of the page in front, in its own pixels.
        #[cfg(target_os = "linux")]
        "pageclick" => {
            let at: Vec<f64> = rest.split_whitespace().filter_map(|n| n.parse().ok()).collect();
            let ok = at.len() == 2 && crate::native::press_page(b, id, at[0], at[1]);
            judge(b, &line, ok, "no page to click".into());
            pause = 1200;
        }
        // A key for the page itself: `pagekey Down`, `pagekey Return`.
        #[cfg(target_os = "linux")]
        "pagekey" => {
            let ok = crate::native::press_page_key(b, id, rest.trim());
            judge(b, &line, ok, "no such key, or no page".into());
        }
        "lowmemory" => b.sleep_oldest(0, cx),
        "quit" => return finish(b, cx),
        _ => judge(b, &line, false, "unknown step".into()),
    }
    let _ = (i, total);
    if settle {
        let tab = b.active();
        return wait_load(b, tab, loads_before, 60);
    }
    b.link.later(Duration::from_millis(pause), |b, w, cx| step(b, w, cx));
}

/// Where the last-drawn part whose name contains `name` is (case ignored).
fn part(name: &str) -> Option<Bounds<Pixels>> {
    let name = name.to_lowercase();
    // The whole name if there is one: "set-mcp" isn't "set-mcp-act".
    crate::view::PROBES.with(|p| {
        let p = p.borrow();
        p.iter().rev().find(|(n, _)| n.to_lowercase() == name).or_else(|| p.iter().rev().find(|(n, _)| n.to_lowercase().contains(&name))).map(|(_, b)| *b)
    })
}

fn mv(position: Point<Pixels>, pressed_button: Option<MouseButton>) -> PlatformInput {
    PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, modifiers: Modifiers::default() })
}

/// Mouse events for the window (see `give`).
fn send(b: &mut Browser, evs: Vec<PlatformInput>) {
    give(b, evs.into_iter().map(Given::Event));
}

/// Gives the window its keys and mouse events one per 40 ms, each outside the browser's own update, as the
/// system would, so a frame is drawn between them (hover, drag-over) and handlers that update the browser can.
/// Each waits for the one before: a timer apiece came out of order on a busy machine, and typed letters swapped.
fn give(b: &mut Browser, more: impl Iterator<Item = Given>) {
    let Some(t) = b.selftest.as_mut() else { return };
    t.queue.extend(more);
    if !std::mem::replace(&mut t.giving, true) {
        b.link.later(Duration::from_millis(20), |b, w, cx| give_next(b, w, cx));
    }
}

fn give_next(b: &mut Browser, w: &mut Window, cx: &mut Context<Browser>) {
    let Some(t) = b.selftest.as_mut() else { return };
    let Some(next) = t.queue.pop_front() else {
        t.giving = false;
        return;
    };
    w.defer(cx, move |w, cx| match next {
        Given::Event(ev) => {
            w.dispatch_event(ev, cx);
        }
        Given::Key(k) => {
            w.dispatch_keystroke(k.clone(), cx);
            // A button is worked as Enter or Space is let go.
            w.dispatch_event(PlatformInput::KeyUp(gpui_kit::KeyUpEvent { keystroke: k }), cx);
        }
    });
    b.link.later(Duration::from_millis(40), |b, w, cx| give_next(b, w, cx));
}

/// Polls every 250 ms until `tab` has finished one more load than `before`, or `tries` run out.
fn wait_load(b: &mut Browser, tab: u64, before: u32, tries: u32) {
    b.link.later(Duration::from_millis(250), move |b, w, cx| {
        let done = b.tab(tab).map_or(true, |t| t.loads > before);
        if done || tries == 0 {
            b.link.later(Duration::from_millis(300), |b, w, cx| step(b, w, cx));
        } else {
            wait_load(b, tab, before, tries - 1);
        }
        let _ = (w, cx);
    });
}

fn finish(b: &mut Browser, cx: &mut Context<Browser>) {
    let (p, f) = b.selftest.as_ref().map_or((0, 0), |t| (t.passed, t.failed));
    log(b, &format!("DONE {p} passed, {f} failed"));
    b.selftest = None;
    b.quit(cx);
}
