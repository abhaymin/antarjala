// Downloads in the browser itself, as Search keeps them: a file asked for in several parts at once (each a
// Range of it), paused and gone on with from where each part stopped, certificates checked as the system
// checks them. No helper program and no service: threads of the app, which end with it.
//
// While a file is coming it is written to "<name>.part", and what is needed to go on with it, to
// "<name>.part.json" beside it (never for a private tab's). Finished, the first is renamed and the second
// removed. A link that has run out or is refused clears both, and says why.

use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const MB: u64 = 1 << 20;
/// At most this many parts at once; a part is never smaller than two megabytes.
pub const MOST_PARTS: u64 = 6;
const PART_AT_LEAST: u64 = 2 * MB;
/// Tries for a part whose connection went, before the file is paused for the reader to go on with.
const TRIES: u32 = 4;

#[derive(Clone, Debug, PartialEq)]
pub enum State {
    Going,
    Paused(Option<String>),
    Done,
    /// It cannot go on (a link run out, refused): cleared, with why.
    Failed(String),
}

/// One stretch of the file, `start..=end`, and how much of it is here.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub start: u64,
    pub end: u64,
    pub got: u64,
}

impl Part {
    fn whole(&self) -> u64 {
        self.end + 1 - self.start
    }
    fn left(&self) -> u64 {
        self.whole().saturating_sub(self.got)
    }
}

/// What is kept beside a file still coming, to go on with it after the app is closed.
#[derive(Serialize, Deserialize, Default)]
struct Kept {
    url: String,
    size: u64,
    ranges: bool,
    tag: String,
    parts: Vec<Part>,
}

/// How a download stands, for the screen.
#[derive(Clone, Debug)]
pub struct Seen {
    pub got: u64,
    pub size: u64,
    pub speed: f64,
    pub state: State,
    /// Each part's share of the file and how far it has come, 0 to 1.
    pub parts: Vec<(f32, f32)>,
}

pub struct Job {
    pub url: String,
    pub path: PathBuf,
    pub private: bool,
    cookie: String,
    stop: AtomicBool,
    got: AtomicU64,
    inner: Mutex<Inner>,
}

struct Inner {
    size: u64,
    ranges: bool,
    tag: String,
    parts: Vec<Part>,
    state: State,
    running: usize,
    /// Set by the first part told no: the server's own answer, or what went wrong.
    refused: Option<String>,
    trouble: Option<String>,
    speed: f64,
    then: (u64, Instant),
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
        let provider = antarjala_core::tls_provider();
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .root_certs(RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(provider))
            .build();
        ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_per_read(Some(Duration::from_secs(30)))
            .user_agent(format!("{}/{}", antarjala_core::brand::DEVICE, env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent()
    })
}

/// "<name>.part" and "<name>.part.json" beside where the file goes.
fn beside(path: &Path, end: &str) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(end);
    PathBuf::from(p)
}

pub fn part_file(path: &Path) -> PathBuf {
    beside(path, ".part")
}

fn kept_file(path: &Path) -> PathBuf {
    beside(path, ".part.json")
}

/// Whether a file that stopped part way can be gone on with: something of it is kept.
pub fn can_resume(path: &Path) -> bool {
    kept_file(path).exists() && part_file(path).exists()
}

/// The parts a file of this size is asked for in.
pub fn plan(size: u64) -> Vec<Part> {
    let n = (size / PART_AT_LEAST).clamp(1, MOST_PARTS);
    let each = size / n;
    (0..n)
        .map(|i| Part { start: i * each, end: if i == n - 1 { size - 1 } else { (i + 1) * each - 1 }, got: 0 })
        .collect()
}

/// Why a server's answer means the file can't be had: a link run out (most signed links do), refused, or gone.
fn refusal(status: u16) -> String {
    if matches!(status, 401 | 403 | 404 | 410 | 412 | 416) {
        crate::lang::tr("The link has expired or is no longer allowed").to_string()
    } else {
        format!("HTTP {status}")
    }
}

impl Job {
    /// A new download, or one that was going when the app closed, from what was kept beside it.
    pub fn new(url: &str, path: PathBuf, cookie: String, private: bool) -> Arc<Job> {
        let kept: Option<Kept> = std::fs::read(kept_file(&path)).ok().and_then(|d| serde_json::from_slice(&d).ok());
        let kept = kept.filter(|k| part_file(&path).exists() && (url.is_empty() || k.url == url));
        let url = kept.as_ref().map_or(url.to_string(), |k| k.url.clone());
        let got = kept.as_ref().map_or(0, |k| k.parts.iter().map(|p| p.got).sum());
        let k = kept.unwrap_or_default();
        Arc::new(Job {
            url,
            path,
            private,
            cookie,
            stop: AtomicBool::new(false),
            got: AtomicU64::new(got),
            inner: Mutex::new(Inner {
                size: k.size,
                ranges: k.ranges,
                tag: k.tag,
                parts: k.parts,
                state: State::Paused(None),
                running: 0,
                refused: None,
                trouble: None,
                speed: 0.,
                then: (got, Instant::now()),
            }),
        })
    }

    pub fn name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }

    /// Start, or go on from where each part stopped.
    pub fn go(self: &Arc<Self>) {
        {
            let mut i = self.inner.lock().unwrap();
            if i.running > 0 || matches!(i.state, State::Done | State::Failed(_)) {
                return;
            }
            self.stop.store(false, Ordering::SeqCst);
            i.state = State::Going;
            i.refused = None;
            i.trouble = None;
            i.then = (self.got.load(Ordering::SeqCst), Instant::now());
            // Without ranges a file can only start over.
            if !i.ranges && !i.parts.is_empty() {
                i.parts.clear();
                self.got.store(0, Ordering::SeqCst);
            }
            i.running = 1;
        }
        let job = self.clone();
        std::thread::Builder::new().name("download".into()).spawn(move || job.lead()).ok();
    }

    /// Stop for now: each part ends where it is, and is kept.
    pub fn pause(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let mut i = self.inner.lock().unwrap();
        if i.running == 0 && i.state == State::Going {
            i.state = State::Paused(None);
        }
    }

    pub fn seen(&self) -> Seen {
        let mut i = self.inner.lock().unwrap();
        let got = self.got.load(Ordering::SeqCst);
        let gap = i.then.1.elapsed().as_secs_f64();
        if gap >= 0.4 {
            let now = got.saturating_sub(i.then.0) as f64 / gap;
            i.speed = if i.speed == 0. { now } else { i.speed * 0.7 + now * 0.3 };
            i.then = (got, Instant::now());
        }
        if i.state != State::Going {
            i.speed = 0.;
        }
        let size = i.size.max(1) as f32;
        Seen {
            got,
            size: i.size,
            speed: i.speed,
            state: i.state.clone(),
            parts: i.parts.iter().map(|p| (p.whole() as f32 / size, if p.whole() == 0 { 1. } else { p.got as f32 / p.whole() as f32 })).collect(),
        }
    }

    fn ask(&self, range: Option<(u64, u64)>, tag: &str) -> Result<ureq::http::Response<ureq::Body>, String> {
        let mut req = agent().get(&self.url);
        if !self.cookie.is_empty() {
            req = req.header("Cookie", &self.cookie);
        }
        if let Some((from, to)) = range {
            // To the end, where no end is given: how the first answer tells whether ranges are kept.
            let to = if to == u64::MAX { String::new() } else { to.to_string() };
            req = req.header("Range", &format!("bytes={from}-{to}"));
            if !tag.is_empty() {
                req = req.header("If-Range", tag);
            }
        }
        req.call().map_err(|e| e.to_string())
    }

    /// The first part: asks for the whole file, learns its size and whether it comes in ranges, plans the
    /// parts, starts the others, and takes the first itself from the same answer.
    fn lead(self: Arc<Self>) {
        let planned = !self.inner.lock().unwrap().parts.is_empty();
        if planned {
            // Going on: a thread for each part with something left, this one included.
            let todo: Vec<usize> = {
                let i = self.inner.lock().unwrap();
                i.parts.iter().enumerate().filter(|(_, p)| p.left() > 0).map(|(n, _)| n).collect()
            };
            if todo.is_empty() {
                return self.ended(true);
            }
            self.inner.lock().unwrap().running = todo.len();
            for &n in &todo[1..] {
                let job = self.clone();
                std::thread::Builder::new().name("download part".into()).spawn(move || job.part(n, None)).ok();
            }
            return self.part(todo[0], None);
        }
        let answer = match self.ask(Some((0, u64::MAX)), "") {
            Ok(a) => a,
            Err(why) => {
                self.inner.lock().unwrap().trouble = Some(why);
                return self.ended(false);
            }
        };
        let status = answer.status().as_u16();
        if status >= 400 {
            self.inner.lock().unwrap().refused = Some(refusal(status));
            return self.ended(false);
        }
        let header = |k: &str| answer.headers().get(k).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
        let total = header("content-range").rsplit('/').next().and_then(|t| t.trim().parse::<u64>().ok());
        let length = header("content-length").parse::<u64>().ok();
        let tag = { let e = header("etag"); if e.starts_with("W/") || e.is_empty() { header("last-modified") } else { e } };
        let (ranges, size) = match (status, total) {
            (206, Some(t)) if t > 0 => (true, t),
            _ => (false, length.unwrap_or(0)),
        };
        let parts = if ranges { plan(size) } else { vec![Part { start: 0, end: if size > 0 { size - 1 } else { u64::MAX - 1 }, got: 0 }] };
        if let Ok(f) = OpenOptions::new().create(true).write(true).truncate(true).open(part_file(&self.path)) {
            if size > 0 {
                let _ = f.set_len(size);
            }
        }
        {
            let mut i = self.inner.lock().unwrap();
            i.size = size;
            i.ranges = ranges;
            i.tag = tag;
            i.parts = parts.clone();
            i.running = parts.len();
        }
        self.keep();
        for n in 1..parts.len() {
            let job = self.clone();
            std::thread::Builder::new().name("download part".into()).spawn(move || job.part(n, None)).ok();
        }
        self.part(0, Some(answer));
    }

    /// One part, from where it stopped to its end; again a few times if the connection goes.
    fn part(self: Arc<Self>, n: usize, first: Option<ureq::http::Response<ureq::Body>>) {
        let mut answer = first;
        let mut tries = 0;
        let ok = loop {
            if self.stop.load(Ordering::SeqCst) || self.inner.lock().unwrap().refused.is_some() {
                break false;
            }
            let (part, ranges, tag) = {
                let i = self.inner.lock().unwrap();
                (i.parts[n].clone(), i.ranges, i.tag.clone())
            };
            if part.left() == 0 {
                break true;
            }
            let mut a = match answer.take() {
                Some(a) => a,
                None => match self.ask(ranges.then_some((part.start + part.got, part.end)), &tag) {
                    Ok(a) => a,
                    Err(why) => {
                        tries += 1;
                        if tries >= TRIES {
                            self.inner.lock().unwrap().trouble = Some(why);
                            break false;
                        }
                        std::thread::sleep(Duration::from_secs(1 << tries.min(3)));
                        continue;
                    }
                },
            };
            let status = a.status().as_u16();
            // A refusal, or the whole file where a part was asked for (it changed, or ranges were dropped).
            if status >= 400 || (ranges && part.got + part.start > 0 && status != 206) {
                let mut i = self.inner.lock().unwrap();
                i.refused.get_or_insert(if status >= 400 { refusal(status) } else { crate::lang::tr("The link has expired or is no longer allowed").to_string() });
                break false;
            }
            match self.stream(n, &part, a.body_mut().as_reader()) {
                Ok(()) => continue,
                Err(why) => {
                    if self.stop.load(Ordering::SeqCst) {
                        break false;
                    }
                    tries += 1;
                    if tries >= TRIES || !ranges {
                        self.inner.lock().unwrap().trouble = Some(why);
                        break false;
                    }
                    std::thread::sleep(Duration::from_secs(1 << tries.min(3)));
                }
            }
        };
        self.ended(ok);
    }

    /// Writes what comes into the part's own stretch of the file, until it is whole, paused, or cut off.
    fn stream(&self, n: usize, part: &Part, mut from: impl Read) -> Result<(), String> {
        let mut file = OpenOptions::new().write(true).open(part_file(&self.path)).map_err(|e| e.to_string())?;
        file.seek(SeekFrom::Start(part.start + part.got)).map_err(|e| e.to_string())?;
        let mut buf = vec![0u8; 64 * 1024];
        let mut left = part.left();
        let mut since_kept = Instant::now();
        while left > 0 {
            if self.stop.load(Ordering::SeqCst) {
                return Err("paused".into());
            }
            let want = buf.len().min(left.min(usize::MAX as u64) as usize);
            let got = from.read(&mut buf[..want]).map_err(|e| e.to_string())?;
            if got == 0 {
                // The end of a file whose size wasn't said: it is whole.
                let mut i = self.inner.lock().unwrap();
                if i.size == 0 {
                    let end = i.parts[n].start + i.parts[n].got;
                    i.parts[n].end = end.saturating_sub(1);
                    i.size = end;
                    return Ok(());
                }
                return Err("the connection closed early".into());
            }
            file.write_all(&buf[..got]).map_err(|e| e.to_string())?;
            left -= got as u64;
            self.got.fetch_add(got as u64, Ordering::SeqCst);
            self.inner.lock().unwrap().parts[n].got += got as u64;
            if since_kept.elapsed() > Duration::from_secs(2) {
                self.keep();
                since_kept = Instant::now();
            }
        }
        Ok(())
    }

    /// What is needed to go on later, beside the file; never for a private tab's.
    fn keep(&self) {
        if self.private {
            return;
        }
        let i = self.inner.lock().unwrap();
        let kept = Kept { url: self.url.clone(), size: i.size, ranges: i.ranges, tag: i.tag.clone(), parts: i.parts.clone() };
        drop(i);
        if let Ok(data) = serde_json::to_vec(&kept) {
            let _ = std::fs::write(kept_file(&self.path), data);
        }
    }

    /// A part has ended. The last to end decides how the file stands.
    fn ended(&self, _ok: bool) {
        let mut i = self.inner.lock().unwrap();
        if i.running > 1 {
            i.running -= 1;
            return;
        }
        // Count the final worker until filesystem changes are visible. This keeps
        // pause/resume and observers from racing cleanup or the last checkpoint.
        let whole = !i.parts.is_empty() && i.parts.iter().all(|p| p.left() == 0);
        let refused = i.refused.clone();
        let trouble = i.trouble.clone();
        drop(i);
        let state = if let Some(why) = refused {
            let _ = std::fs::remove_file(part_file(&self.path));
            let _ = std::fs::remove_file(kept_file(&self.path));
            State::Failed(why)
        } else if whole {
            match std::fs::rename(part_file(&self.path), &self.path) {
                Ok(()) => {
                    let _ = std::fs::remove_file(kept_file(&self.path));
                    if let Ok(size) = std::fs::metadata(&self.path).map(|m| m.len()) {
                        self.got.store(size, Ordering::SeqCst);
                    }
                    State::Done
                }
                Err(error) => {
                    self.keep();
                    State::Paused(Some(error.to_string()))
                }
            }
        } else {
            self.keep();
            State::Paused(trouble)
        };
        let mut i = self.inner.lock().unwrap();
        i.running = 0;
        i.state = state;
    }

    /// Off the list for good: stopped, and what came of it deleted.
    pub fn forget(&self) {
        self.pause();
        let _ = std::fs::remove_file(part_file(&self.path));
        let _ = std::fs::remove_file(kept_file(&self.path));
    }
}

/// "3.1 MB", written as the chosen language writes sizes ("3,1 Mo" in French).
pub fn size(n: u64) -> String {
    size_in(n, &crate::lang::fill)
}

type Fill<'a> = &'a dyn Fn(&str, &[(&str, &str)]) -> String;

fn size_in(n: u64, fill: Fill) -> String {
    let n = n as f64;
    let (word, v, tenths) = match n {
        n if n >= 1e9 => ("{n} GB", n / 1e9, true),
        n if n >= 1e6 => ("{n} MB", n / 1e6, true),
        n if n >= 1e3 => ("{n} KB", n / 1e3, false),
        n => ("{n} B", n, false),
    };
    let num = if tenths {
        let t = (v * 10.).round() as u64;
        fill("{whole}.{part}", &[("whole", &(t / 10).to_string()), ("part", &(t % 10).to_string())])
    } else {
        format!("{v:.0}")
    };
    fill(word, &[("n", &num)])
}

/// "8 s", "3 min", "1 h 5 min", in the chosen language.
pub fn time(secs: f64) -> String {
    time_in(secs, &crate::lang::fill)
}

fn time_in(secs: f64, fill: Fill) -> String {
    let s = secs.ceil() as u64;
    match s {
        s if s < 60 => fill("{n} s", &[("n", &s.to_string())]),
        s if s < 3600 => fill("{n} min", &[("n", &((s + 59) / 60).to_string())]),
        s => fill("{h} h {m} min", &[("h", &(s / 3600).to_string()), ("m", &((s % 3600) / 60).to_string())]),
    }
}

// ---- in the browser: started from a page, shown in Downloads ----

use crate::browser::Browser;
use crate::lang::fill;
use crate::store;
use gpui_kit::Context;

/// A page's download, taken from the engine: its cookies come with it, so a signed-in file still comes.
/// The self-test's answer in place of the desktop's window: a full path, or "" for Cancel.
pub static ANSWER: Mutex<Option<String>> = Mutex::new(None);

/// Asks where `path` should go, in the desktop's own window. `then` gets the place, or nothing on Cancel.
pub fn ask_place(b: &mut Browser, path: PathBuf, cx: &mut Context<Browser>, then: impl FnOnce(&mut Browser, Option<PathBuf>, &mut Context<Browser>) + 'static) {
    if let Some(a) = ANSWER.lock().unwrap().clone() {
        return then(b, Some(a).filter(|a| !a.is_empty()).map(PathBuf::from), cx);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string());
    let ask = cx.prompt_for_new_path(path.parent().unwrap_or(Path::new("/")), name.as_deref());
    cx.spawn(async move |this, cx| {
        let got = ask.await;
        let _ = this.update(cx, |b, cx| {
            let to = match got {
                Ok(Ok(to)) => to,
                // No window could be shown: the file still comes, to the folder it would have.
                Ok(Err(e)) => {
                    b.note(&e.to_string(), cx);
                    Some(path)
                }
                Err(_) => None,
            };
            then(b, to, cx);
        });
    })
    .detach();
}

/// Moves a file, to another drive too. False, it is where it was.
pub fn move_file(from: &Path, to: &Path) -> bool {
    from == to || std::fs::rename(from, to).is_ok() || (std::fs::copy(from, to).is_ok() && std::fs::remove_file(from).is_ok())
}

pub fn start(b: &mut Browser, tab: u64, url: String, path: PathBuf, private: bool, cx: &mut Context<Browser>) {
    let cookie = b
        .view(tab)
        .and_then(|v| v.read(cx).raw().cookies_for_url(&url).ok())
        .map(|c| c.iter().map(|c| format!("{}={}", c.name(), c.value())).collect::<Vec<_>>().join("; "))
        .unwrap_or_default();
    // Chosen over a file that is still coming, it goes beside it; over a finished one, it takes its row too.
    let path = match (seen(b, &path.to_string_lossy()), path.parent(), path.file_name()) {
        (Some(_), Some(dir), Some(name)) => crate::web::unique(dir, &name.to_string_lossy()),
        _ => path,
    };
    b.downloads.retain(|d| Path::new(&d.path) != path);
    let job = Job::new(&url, path.clone(), cookie, private);
    let when = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // A private tab's file keeps no address it came from.
    b.downloads.push(store::Download { private, url: if private { String::new() } else { url }, path: path.to_string_lossy().to_string(), when, ..Default::default() });
    b.pill = Some(format!("↓ {}", job.name()));
    job.go();
    b.fetches.push(job);
    b.save_soon(cx);
    tick(b, cx);
}

fn job(b: &Browser, path: &str) -> Option<Arc<Job>> {
    b.fetches.iter().find(|j| j.path.to_string_lossy() == path).cloned()
}

pub fn seen(b: &Browser, path: &str) -> Option<Seen> {
    job(b, path).map(|j| j.seen())
}

pub fn pause(b: &mut Browser, path: &str, cx: &mut Context<Browser>) {
    if let Some(j) = job(b, path) {
        j.pause();
    }
    tick(b, cx);
}

/// Go on from where it stopped, or (with nothing kept) start it again from its link.
pub fn resume(b: &mut Browser, path: &str, cx: &mut Context<Browser>) {
    let j = match job(b, path) {
        Some(j) => j,
        None => {
            let url = b.downloads.iter().find(|d| d.path == path).map(|d| d.url.clone()).unwrap_or_default();
            if url.is_empty() && !can_resume(Path::new(path)) {
                return;
            }
            let j = Job::new(&url, PathBuf::from(path), String::new(), false);
            b.fetches.push(j.clone());
            j
        }
    };
    j.go();
    tick(b, cx);
}

/// Off the list; a file still coming is stopped and what came of it deleted. A finished file stays.
pub fn active_count(b: &Browser) -> usize {
    b.fetches.iter().filter(|j| j.seen().state == State::Going).count()
}

pub fn clear_completed(b: &mut Browser, cx: &mut Context<Browser>) {
    let before = b.downloads.len();
    store::clear_finished_downloads(&mut b.downloads);
    if b.downloads.len() != before {
        b.save_soon(cx);
        cx.notify();
    }
}

pub fn remove(b: &mut Browser, path: &str, cx: &mut Context<Browser>) {
    if let Some(j) = job(b, path) {
        j.forget();
    }
    b.fetches.retain(|j| j.path.to_string_lossy() != path);
    b.downloads.retain(|d| d.path != path);
    b.save_soon(cx);
    cx.notify();
}

/// Twice a second while anything is coming: the list follows each file, and says how each ended.
pub fn tick(b: &mut Browser, cx: &mut Context<Browser>) {
    let mut going = false;
    let mut over = vec![];
    for j in b.fetches.clone() {
        let s = j.seen();
        let path = j.path.to_string_lossy().to_string();
        let name = j.name();
        let was = b.downloads.iter().position(|d| d.path == path);
        match &s.state {
            State::Going => {
                going = true;
                if let Some(d) = was.map(|i| &mut b.downloads[i]) {
                    d.size = s.size;
                    d.paused = false;
                }
            }
            State::Paused(why) => {
                if let Some(d) = was.map(|i| &mut b.downloads[i]) {
                    if !d.paused {
                        d.paused = true;
                        d.size = s.size;
                        if let Some(why) = why {
                            b.note(&fill("Download paused: {why}", &[("why", why)]), cx);
                        }
                        b.save_soon(cx);
                    }
                }
            }
            State::Done => {
                if let Some(d) = was.map(|i| &mut b.downloads[i]) {
                    d.done = true;
                    d.paused = false;
                    d.size = s.got;
                }
                b.pill = Some(format!("✓ {name}"));
                b.link.later(Duration::from_secs(4), |b, _, cx| {
                    b.pill = None;
                    cx.notify();
                });
                b.save_soon(cx);
                over.push(path);
            }
            State::Failed(why) => {
                b.downloads.retain(|d| d.path != path);
                let said = fill("{name} couldn't finish: {why}. It was removed; download it again from its page.", &[("name", &name), ("why", why)]);
                b.told.insert(0, said.clone());
                b.told.truncate(5);
                b.pill = None;
                b.note(&said, cx);
                b.save_soon(cx);
                over.push(path);
            }
        }
    }
    b.fetches.retain(|j| !over.contains(&j.path.to_string_lossy().to_string()));
    cx.notify();
    if going && !std::mem::replace(&mut b.fetch_ticking, true) {
        b.link.later(Duration::from_millis(500), |b, _, cx| {
            b.fetch_ticking = false;
            tick(b, cx);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::sync::atomic::AtomicUsize;

    const SIZE: usize = 9 * 1024 * 1024 + 123;

    fn data() -> Vec<u8> {
        (0..SIZE).map(|i| (i % 251) as u8).collect()
    }

    /// A small server: /file in ranges, slowly; /plain never in ranges; /expiring refuses any range;
    /// /refused says 403. It counts the most connections it had at once.
    fn serve() -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let most = Arc::new(AtomicUsize::new(0));
        let now = Arc::new(AtomicUsize::new(0));
        let body = Arc::new(data());
        let m = most.clone();
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let (body, now, most) = (body.clone(), now.clone(), m.clone());
                std::thread::spawn(move || {
                    let n = now.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(n, Ordering::SeqCst);
                    let mut r = BufReader::new(s.try_clone().unwrap());
                    let mut line = String::new();
                    r.read_line(&mut line).unwrap();
                    let path = line.split(' ').nth(1).unwrap_or("/").to_string();
                    let mut range = None;
                    loop {
                        let mut h = String::new();
                        if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                            break;
                        }
                        if let Some(v) = h.to_ascii_lowercase().strip_prefix("range: bytes=") {
                            let (a, b) = v.trim().split_once('-').unwrap();
                            let a: usize = a.parse().unwrap();
                            let b: usize = b.parse::<u64>().map(|b| (b as usize).min(SIZE - 1)).unwrap_or(SIZE - 1);
                            range = Some((a, b));
                        }
                    }
                    let mut s = s;
                    let head = |s: &mut std::net::TcpStream, h: String| s.write_all(h.as_bytes());
                    if path == "/refused" || (path == "/expiring" && range.map_or(false, |r| r.0 > 0)) {
                        let code = if path == "/refused" { "403 Forbidden" } else { "410 Gone" };
                        let _ = head(&mut s, format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
                    } else {
                        let (a, b, partial) = match range {
                            Some((a, b)) if path != "/plain" => (a, b, true),
                            _ => (0, SIZE - 1, false),
                        };
                        let h = if partial {
                            format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {a}-{b}/{SIZE}\r\nContent-Length: {}\r\nETag: \"x\"\r\nConnection: close\r\n\r\n", b - a + 1)
                        } else {
                            format!("HTTP/1.1 200 OK\r\nContent-Length: {SIZE}\r\nConnection: close\r\n\r\n")
                        };
                        if head(&mut s, h).is_ok() {
                            for piece in body[a..=b].chunks(256 * 1024) {
                                if s.write_all(piece).is_err() {
                                    break;
                                }
                                std::thread::sleep(Duration::from_millis(15));
                            }
                        }
                    }
                    now.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        (at, most)
    }

    fn wait(job: &Job, until: impl Fn(&Seen) -> bool) -> Seen {
        let start = Instant::now();
        loop {
            let s = job.seen();
            if until(&s) || start.elapsed() > Duration::from_secs(30) {
                return s;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn place(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("antarjala-fetch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        for f in [p.clone(), part_file(&p), kept_file(&p)] {
            let _ = std::fs::remove_file(f);
        }
        p
    }

    #[test]
    fn plans_parts() {
        assert_eq!(plan(1000).len(), 1);
        let p = plan(13 * MB);
        assert_eq!(p.len(), 6);
        assert_eq!(p[0].start, 0);
        assert_eq!(p.last().unwrap().end, 13 * MB - 1);
        assert!(p.windows(2).all(|w| w[0].end + 1 == w[1].start));
    }

    /// Sizes and times as each language writes them, from its own word list (the language in use is
    /// left alone, as other tests run beside this one).
    #[test]
    fn sizes_and_times_in_the_language() {
        let words = |code: &str| -> std::collections::HashMap<String, String> {
            let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("shared/lang/{code}.json"));
            serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
        };
        let speak = |w: std::collections::HashMap<String, String>| {
            move |en: &str, with: &[(&str, &str)]| {
                let mut s = w.get(en).cloned().unwrap_or(en.to_string());
                for (k, v) in with {
                    s = s.replace(&format!("{{{k}}}"), v);
                }
                s
            }
        };
        let en = |en: &str, with: &[(&str, &str)]| {
            let mut s = en.to_string();
            for (k, v) in with {
                s = s.replace(&format!("{{{k}}}"), v);
            }
            s
        };
        assert_eq!(size_in(3_145_728, &en), "3.1 MB");
        assert_eq!(size_in(999, &en), "999 B");
        assert_eq!(size_in(2_000_000_000, &en), "2.0 GB");
        assert_eq!(time_in(8.2, &en), "9 s");
        assert_eq!(time_in(3725., &en), "1 h 2 min");
        let fr = speak(words("fr"));
        assert_eq!(size_in(3_145_728, &fr), "3,1 Mo");
        assert_eq!(time_in(150., &fr), "3 min");
        let de = speak(words("de"));
        assert_eq!(size_in(16_777_216, &de), "16,8 MB");
        assert_eq!(time_in(3725., &de), "1 Std. 2 Min.");
        let ru = speak(words("ru"));
        assert_eq!(size_in(12_000, &ru), "12 КБ");
        assert_eq!(time_in(5., &ru), "5 с");
        let ja = speak(words("ja"));
        assert_eq!(size_in(3_145_728, &ja), "3.1 MB");
        assert_eq!(time_in(5., &ja), "5 秒");
    }

    #[test]
    fn in_parts_at_once_paused_and_gone_on_with() {
        let (at, most) = serve();
        let path = place("file.bin");
        let job = Job::new(&format!("{at}/file"), path.clone(), String::new(), false);
        job.go();
        let s = wait(&job, |s| s.got > (SIZE / 4) as u64);
        assert_eq!(s.parts.len(), 4, "a 9 MB file in four parts");
        assert!(most.load(Ordering::SeqCst) >= 4, "the parts came at once");
        job.pause();
        let s = wait(&job, |s| s.state != State::Going);
        assert_eq!(s.state, State::Paused(None));
        assert!(can_resume(&path), "kept to go on with");
        // As after the app was closed: from what was kept beside it.
        let again = Job::new("", path.clone(), String::new(), false);
        assert_eq!(again.seen().got, s.got);
        again.go();
        let s = wait(&again, |s| s.state == State::Done);
        assert_eq!(s.state, State::Done);
        assert_eq!(std::fs::read(&path).unwrap(), data(), "whole and in order");
        assert!(!part_file(&path).exists() && !kept_file(&path).exists());
    }

    #[test]
    fn without_ranges_in_one_piece() {
        let (at, _) = serve();
        let path = place("plain.bin");
        let job = Job::new(&format!("{at}/plain"), path.clone(), String::new(), false);
        job.go();
        let s = wait(&job, |s| s.state == State::Done);
        assert_eq!(s.parts.len(), 1);
        assert_eq!(std::fs::read(&path).unwrap(), data());
    }

    #[test]
    fn a_link_that_runs_out_is_cleared() {
        let (at, _) = serve();
        let path = place("expiring.bin");
        let job = Job::new(&format!("{at}/expiring"), path.clone(), String::new(), false);
        job.go();
        let s = wait(&job, |s| matches!(s.state, State::Failed(_)));
        assert!(matches!(s.state, State::Failed(_)), "the other parts were refused: {:?}", s.state);
        assert!(!path.exists() && !part_file(&path).exists() && !kept_file(&path).exists());

        let path = place("refused.bin");
        let job = Job::new(&format!("{at}/refused"), path.clone(), String::new(), false);
        job.go();
        let s = wait(&job, |s| matches!(s.state, State::Failed(_)));
        assert!(matches!(s.state, State::Failed(_)));
        assert!(!part_file(&path).exists());
    }

    #[test]
    fn failed_rename_preserves_the_partial_download_for_retry() {
        let path = place("blocked-destination");
        std::fs::create_dir_all(&path).unwrap();
        let job = Job::new("https://example.org/file", path.clone(), String::new(), false);
        std::fs::write(part_file(&path), b"abc").unwrap();
        {
            let mut inner = job.inner.lock().unwrap();
            inner.parts = vec![Part { start: 0, end: 2, got: 3 }];
            inner.ranges = true;
            inner.running = 1;
            inner.size = 3;
            inner.state = State::Going;
        }
        job.ended(true);
        assert!(matches!(job.seen().state, State::Paused(Some(_))));
        assert!(can_resume(&path));
        std::fs::remove_dir(&path).unwrap();
        job.go();
        let finished = wait(&job, |s| s.state == State::Done);
        assert_eq!(finished.state, State::Done);
        assert_eq!(std::fs::read(&path).unwrap(), b"abc");
        assert!(!kept_file(&path).exists());
    }

    #[test]
    fn private_keeps_nothing_beside() {
        let (at, _) = serve();
        let path = place("private.bin");
        let job = Job::new(&format!("{at}/file"), path.clone(), String::new(), true);
        job.go();
        wait(&job, |s| s.got > 0);
        job.pause();
        wait(&job, |s| s.state != State::Going);
        assert!(!kept_file(&path).exists());
        job.forget();
    }
}
