//! What is kept when the browser fails, on this device alone: `crashes/` in its folder. Nothing here is sent
//! anywhere. A log says the version, the system, what failed and where in the program; never an address, a
//! page's words, or anything typed.
use crate::store;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::OnceLock;

struct Watch {
    /// This run's log, made only if something fails.
    file: PathBuf,
    #[cfg(unix)]
    c_file: std::ffi::CString,
    #[cfg(unix)]
    c_dir: std::ffi::CString,
    head: String,
}

static WATCH: OnceLock<Watch> = OnceLock::new();
/// How many failures this run has written down.
static SAID: AtomicU32 = AtomicU32::new(0);
const KEEP: usize = 10;

pub fn dir() -> PathBuf {
    store::home().join("crashes")
}

/// Starts keeping logs for this run, once. `app` is its name and version, `engine` what draws the pages.
/// True where the last run left one that hasn't been told of.
pub fn watch(app: &str, engine: &str) -> bool {
    let dir = dir();
    let news = collect(&dir);
    if WATCH.get().is_some() {
        return news;
    }
    let os = std::fs::read_to_string("/etc/os-release").ok().and_then(|t| Some(t.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="))?.trim_matches('"').to_string()));
    let file = dir.join(format!("crash-{}-{}.new", store::now(), std::process::id()));
    let watch = Watch {
        #[cfg(unix)]
        c_file: std::ffi::CString::new(file.to_string_lossy().as_bytes()).unwrap_or_default(),
        #[cfg(unix)]
        c_dir: std::ffi::CString::new(dir.to_string_lossy().as_bytes()).unwrap_or_default(),
        file,
        head: format!("{app}\n{}, {}\n{engine}\n", os.as_deref().unwrap_or(std::env::consts::OS), std::env::consts::ARCH),
    };
    if WATCH.set(watch).is_err() {
        return news;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        let at = p.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        let what = p.payload().downcast_ref::<String>().map(|s| s.as_str()).or(p.payload().downcast_ref::<&str>().copied()).unwrap_or("");
        note(&format!("Failed at {at}\n{}", clean(what)));
        before(p);
    }));
    #[cfg(all(unix, any(target_env = "gnu", target_os = "macos")))]
    native::watch();
    news
}

/// Adds to this run's log. Takes no lock of the browser's: whoever holds one may be what failed.
fn note(text: &str) {
    let Some(w) = WATCH.get() else { return };
    // One that fails over and over doesn't fill the disk.
    if SAID.fetch_add(1, SeqCst) >= 20 {
        return;
    }
    let _ = std::fs::create_dir_all(w.file.parent().unwrap_or(Path::new(".")));
    let fresh = !w.file.exists();
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    if let Ok(mut f) = o.open(&w.file) {
        let _ = write!(f, "{}\n{text}\n", if fresh { &w.head } else { "" });
        #[cfg(all(unix, any(target_env = "gnu", target_os = "macos")))]
        native::trace(std::os::fd::AsRawFd::as_raw_fd(&f));
    }
}

/// A failure's own words may quote what it was working on, an address or a password: what is quoted goes.
fn clean(what: &str) -> String {
    let mut t = what.to_string();
    for known in ["`Option::unwrap()`", "`Result::unwrap()`", "`None`", "`Err`", "`Ok`", "`Some`"] {
        t = t.replace(known, known.trim_matches('`'));
    }
    let quote = |c: char| matches!(c, '`' | '"' | '\'');
    if let Some((a, b)) = t.find(quote).zip(t.rfind(quote)) {
        t = format!("{}[left out]{}", &t[..a], if a == b { "" } else { &t[b + 1..] });
    }
    let t: Vec<&str> = t.split_whitespace().map(|w| if w.contains("://") || w.contains('@') { "[left out]" } else { w }).collect();
    t.join(" ").chars().take(500).collect()
}

/// The logs, newest first.
pub fn logs() -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = std::fs::read_dir(dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "txt")).collect();
    all.sort();
    all.reverse();
    all
}

pub fn latest() -> Option<String> {
    std::fs::read_to_string(logs().first()?).ok()
}

/// Turns what earlier runs left into logs to read, with the person's folder named `~`, and keeps the last few.
fn collect(dir: &Path) -> bool {
    let me = store::user_home().to_string_lossy().to_string();
    let mut news = false;
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "new")) {
        // This run's own, and that of another window still open, are left alone.
        let pid = p.file_stem().and_then(|s| s.to_string_lossy().rsplit('-').next()?.parse::<u32>().ok()).unwrap_or(0);
        if pid == std::process::id() || cfg!(target_os = "linux") && Path::new(&format!("/proc/{pid}")).exists() {
            continue;
        }
        let when = std::fs::metadata(&p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let Ok(bytes) = std::fs::read(&p) else { continue };
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if me.len() > 1 {
            text = text.replace(&me, "~");
        }
        // A place is told by its file's name: the folders it lies in may be anybody's.
        let bare = |l: &str| l.split(' ').map(|w| if w.starts_with(['/', '~']) { w.rsplit('/').next().unwrap_or("") } else { w }).collect::<Vec<_>>().join(" ");
        text = text.lines().map(bare).collect::<Vec<_>>().join("\n");
        let text = format!("{}\n{text}", crate::bitwarden::iso(when));
        let to = p.file_stem().map(|s| format!("crashes/{}.txt", s.to_string_lossy())).unwrap_or_default();
        if store::save_private(&to, text.as_bytes()).is_ok() {
            let _ = std::fs::remove_file(&p);
            news = true;
        }
    }
    for old in logs().into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old);
    }
    news
}

/// Failures outside Rust: the web engine's, the toolkit's, Jñānadvāra's own.
#[cfg(all(unix, any(target_env = "gnu", target_os = "macos")))]
mod native {
    use super::*;
    use std::ffi::{c_int, c_void};

    extern "C" {
        fn backtrace(at: *mut *mut c_void, most: c_int) -> c_int;
        fn backtrace_symbols_fd(at: *const *mut c_void, n: c_int, fd: c_int);
        #[cfg(target_os = "linux")]
        fn on_exit(f: extern "C" fn(c_int, *mut c_void), arg: *mut c_void) -> c_int;
    }

    /// The calls that led here, as places in the program and its libraries.
    pub fn trace(fd: c_int) {
        let mut at = [std::ptr::null_mut(); 64];
        unsafe {
            let n = backtrace(at.as_mut_ptr(), 64);
            backtrace_symbols_fd(at.as_ptr(), n, fd);
        }
    }

    pub fn watch() {
        // The first call loads a library, which can't be done from a signal.
        let mut at = [std::ptr::null_mut(); 1];
        unsafe {
            backtrace(at.as_mut_ptr(), 1);
            for s in [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT, libc::SIGTRAP] {
                let mut a: libc::sigaction = std::mem::zeroed();
                a.sa_sigaction = on_signal as extern "C" fn(c_int) as usize;
                // ponytail: not on the thread's spare stack, which is too small to walk the calls from; so one that
                // ran out of stack leaves no log. Give each thread a bigger one if that ever matters.
                a.sa_flags = 0;
                libc::sigemptyset(&mut a.sa_mask);
                libc::sigaction(s, &a, std::ptr::null_mut());
            }
            #[cfg(target_os = "linux")]
            on_exit(on_code, std::ptr::null_mut());
        }
    }

    /// Only what a signal may do: no memory is asked for, no lock taken.
    fn say(what: &[u8], n: c_int) {
        let Some(w) = WATCH.get() else { return };
        let mut digits = [b'0'; 3];
        let mut left = n.unsigned_abs();
        let mut first = digits.len();
        while left > 0 && first > 0 {
            first -= 1;
            digits[first] = b'0' + (left % 10) as u8;
            left /= 10;
        }
        let write = |fd, b: &[u8]| unsafe { libc::write(fd, b.as_ptr().cast(), b.len()) };
        unsafe {
            libc::mkdir(w.c_dir.as_ptr(), 0o700);
            let fd = libc::open(w.c_file.as_ptr(), libc::O_CREAT | libc::O_WRONLY | libc::O_APPEND | libc::O_CLOEXEC, 0o600 as libc::c_uint);
            if fd < 0 {
                return;
            }
            if libc::lseek(fd, 0, libc::SEEK_END) == 0 {
                write(fd, w.head.as_bytes());
            }
            write(fd, b"\n");
            write(fd, what);
            write(fd, &digits[first..]);
            write(fd, b"\n");
            trace(fd);
            libc::close(fd);
        }
    }

    /// Writes it down, then lets the system end the program as it would have.
    extern "C" fn on_signal(s: c_int) {
        static ONCE: AtomicU32 = AtomicU32::new(0);
        if ONCE.fetch_add(1, SeqCst) == 0 {
            say(b"Closed by signal ", s);
        }
        unsafe {
            libc::signal(s, libc::SIG_DFL);
            libc::raise(s);
        }
    }

    /// Jñānadvāra's language ends a failed program with a code; whoever called is still on the stack.
    #[cfg(target_os = "linux")]
    extern "C" fn on_code(code: c_int, _: *mut c_void) {
        if code != 0 {
            say(b"Ended with code ", code);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_quotes_nothing_and_is_told_of_once() {
        assert_eq!(clean("byte index 5 is not a char boundary; it is inside 'é' (bytes 4..6) of `https://a.example/é?token=1`"), "byte index 5 is not a char boundary; it is inside [left out]");
        assert_eq!(clean("called `Result::unwrap()` on an `Err` value: Os { code: 2, message: \"No such file\" }"), "called Result::unwrap() on an Err value: Os { code: 2, message: [left out] }");
        assert_eq!(clean("no reply from https://a.example/x for me@a.example now"), "no reply from [left out] for [left out] now");
        assert_eq!(clean("it's odd"), "it[left out]");

        let (_one, home) = store::test_home();
        let d = home.join("crashes");
        std::fs::create_dir_all(&d).unwrap();
        let me = store::user_home();
        for n in 0..12 {
            // No process has these numbers.
            std::fs::write(d.join(format!("crash-{}-99999999.new", 100 + n)), format!("Test 1\n{}/a/x(+0x1) [0x2]\nFailed at /home/al/b/y.rs:3", me.display())).unwrap();
        }
        assert!(collect(&d) && !collect(&d));
        assert_eq!(logs().len(), KEEP);
        assert!(logs()[0].ends_with("crash-111-99999999.txt"));
        assert!(latest().unwrap().ends_with("Test 1\nx(+0x1) [0x2]\nFailed at y.rs:3"));
        // This run's own isn't news to itself.
        std::fs::write(d.join(format!("crash-200-{}.new", std::process::id())), "x").unwrap();
        assert!(!collect(&d));
    }
}
