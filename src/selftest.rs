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
//   section <id>               show a Settings section
//   find <words>               find on the page
//   store add                  press the store bar's Add to Antarjāla (on an extension's store page)
//   mark <name>                print MARK <name> and hold 3 s, for an outside screenshot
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
//   js <expression> => <text>  the page's answer to <expression> contains <text>
//   quit                       end (the report is written as steps run)

use crate::browser::{Browser, Mode, SETTINGS_URL};
use crate::keys::Cmd;
use gpui_kit::{Context, Window};
use std::io::Write;
use std::time::Duration;

pub struct SelfTest {
    steps: Vec<String>,
    next: usize,
    report: std::path::PathBuf,
    pub answer: Option<String>,
    passed: usize,
    failed: usize,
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
    b.selftest = Some(SelfTest { steps, next: 0, report, answer: None, passed: 0, failed: 0 });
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
        "Find" => Find,
        "Duplicate" => Duplicate,
        "History" => History,
        "Downloads" => Downloads,
        "Settings" => Settings,
        "Reload" => Reload,
        "ZoomIn" => ZoomIn,
        "ZoomOut" => ZoomOut,
        "ZoomReset" => ZoomReset,
        "Split" => Split,
        "Fold" => Fold,
        "Layout" => Layout,
        "Escape" => Escape,
        _ => return None,
    })
}

/// Runs the next step, then schedules the one after.
fn step(b: &mut Browser, w: &mut Window, cx: &mut Context<Browser>) {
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
            log(b, &format!("MARK {rest}"));
            // Long enough for an outside screenshot; Windows' screenshot task starts slowly.
            pause = if cfg!(windows) { 8000 } else { 3000 };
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
                "split" => (b.cur().split.is_some() == (want == "on"), if b.cur().split.is_some() { "on" } else { "off" }.into()),
                "ext" => {
                    let on = b.exts.list.iter().any(|e| e.info.id == want && e.info.enabled);
                    (on, b.exts.list.iter().map(|e| e.info.name.clone()).collect::<Vec<_>>().join(", "))
                }
                "read" => {
                    let r = tab.map_or(0., |t| t.read);
                    let want: f32 = want.parse().unwrap_or(-1.);
                    ((r - want).abs() <= 0.1, format!("{r:.2}"))
                }
                "storebar" => {
                    let shows = tab.map_or(false, |t| crate::ext::store_page(&t.url).is_some());
                    (shows == (want == "on"), if shows { "on" } else { "off" }.into())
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
