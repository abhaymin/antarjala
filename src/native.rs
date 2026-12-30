// What only one OS's web engine can do, behind the same few functions.
//
// - Linux, WebKitGTK: the block list compiled by WebKit, hidden things worn
//   before the first paint, WebKit's favicon store, its find with highlights,
//   keys taken back from the page, the video floated in a window of its own,
//   and KWin's blur behind the glass.
// - macOS, WKWebView: the same block list as a WKContentRuleList; the rest
//   through the page bridge (shared/bridge.js) and the OS's picture in picture.
// - Windows, WebView2: the block list read by `rules` on every request, its
//   hiding rules worn by the bridge, keys and find through the bridge too.
//
// Only the Linux half is built and run here; the others are written for
// their OS and need building there.

pub use imp::*;

#[cfg(target_os = "linux")]
mod imp {
    use crate::browser::Browser;
    use crate::keys;
    use crate::store;
    use crate::web;
    use glib::translate::ToGlibPtr;
    use gpui_kit::*;
    use gtk::{gdk, gio, glib, prelude::*};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;
    use webkit2gtk::{
        ffi, FaviconDatabaseExt, FindControllerExt, PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision,
        ResponsePolicyDecisionExt, SettingsExt, UserContentInjectedFrames, UserContentManager, UserContentManagerExt,
        UserScript, UserScriptInjectionTime, UserStyleLevel, UserStyleSheet, WebContextExt, WebViewExt,
    };
    use wry::WebViewExtUnix;

    pub const PAGE_KEYS: bool = false;
    pub const NATIVE_SHEETS: bool = true;
    pub const NATIVE_SHIELD_CSS: bool = true;
    pub const NATIVE_CONTENT_SCRIPTS: bool = true;
    pub const NATIVE_ICONS: bool = true;
    pub const FLOAT_IN_WINDOW: bool = true;

    #[derive(Default)]
    pub struct Shield {
        /// The compiled block list, as WebKit's pointer (0 until it is ready).
        filter: usize,
        icons: bool,
    }

    /// A video floated out of its tab: the window it sits in, and where it came from.
    pub struct Floating(pub u64, gtk::Window, gtk::Container);

    type Page = webkit2gtk::WebView;

    fn page(b: &Browser, id: u64) -> Option<Page> {
        b.tab(id).and_then(|t| t.handle.as_ref()).map(|h| h.raw().webview())
    }

    /// No Rust binding exists for WebKit's content filters, so they are called directly.
    pub fn compile_shield(b: &mut Browser) {
        let dir = std::ffi::CString::new(store::home().join("filters").to_string_lossy().as_bytes()).unwrap();
        let rules = glib::Bytes::from_static(web::SHIELD.as_bytes());
        unsafe {
            let store = ffi::webkit_user_content_filter_store_new(dir.as_ptr());
            let ptr: *mut glib::ffi::GBytes = rules.to_glib_none().0;
            let data = Box::into_raw(Box::new(b.link.clone())) as glib::ffi::gpointer;
            ffi::webkit_user_content_filter_store_save(store, c"search-shield".as_ptr(), ptr, std::ptr::null_mut(), Some(compiled), data);
        }
    }

    unsafe extern "C" fn compiled(source: *mut glib::gobject_ffi::GObject, res: *mut gio::ffi::GAsyncResult, data: glib::ffi::gpointer) {
        let link: Box<web::Link> = Box::from_raw(data as *mut web::Link);
        let mut err: *mut glib::ffi::GError = std::ptr::null_mut();
        let filter = ffi::webkit_user_content_filter_store_save_finish(source as *mut _, res, &mut err) as usize;
        let why = if err.is_null() { String::new() } else { std::ffi::CStr::from_ptr((*err).message).to_string_lossy().to_string() };
        glib::gobject_ffi::g_object_unref(source);
        link.send(move |b, _, cx| {
            if filter == 0 {
                b.note(&crate::lang::fill("The ad blocker couldn't start: {why}", &[("why", &why.to_string())]), cx);
            }
            b.web.shield.filter = filter;
            web::settle(b);
        });
    }

    /// The ad blocker on or off for this page's site.
    pub fn tune(b: &Browser, id: u64, host: &str) {
        let on = b.settings.shield && !web::paused(&b.settings.shield_paused, host);
        let Some(ucm) = page(b, id).and_then(|p| p.user_content_manager()) else { return };
        unsafe {
            let m: *mut ffi::WebKitUserContentManager = ucm.to_glib_none().0;
            ffi::webkit_user_content_manager_remove_all_filters(m);
            if on && b.web.shield.filter != 0 {
                ffi::webkit_user_content_manager_add_filter(m, b.web.shield.filter as *mut ffi::WebKitUserContentFilter);
            }
        }
    }

    /// Each site's hidden things, worn from before the first paint.
    fn sheets(b: &Browser, ucm: &UserContentManager) {
        ucm.remove_all_style_sheets();
        for (host, items) in &b.hidden {
            if items.is_empty() {
                continue;
            }
            let css = items.iter().map(|h| web::rule(&h.selector)).collect::<Vec<_>>().join("\n");
            let allow = [format!("*://{host}/*"), format!("*://*.{host}/*")];
            let allow: Vec<&str> = allow.iter().map(String::as_str).collect();
            ucm.add_style_sheet(&UserStyleSheet::new(&css, UserContentInjectedFrames::AllFrames, UserStyleLevel::User, &allow, &[]));
        }
    }

    pub fn sheets_all(b: &Browser) {
        for t in b.tabs_all() {
            if let Some(ucm) = page(b, t.id).and_then(|p| p.user_content_manager()) {
                sheets(b, &ucm);
            }
        }
    }

    /// The page's own icon as a picture for the column.
    fn image(surface: &gtk::cairo::Surface) -> Option<Arc<Image>> {
        let img = gtk::cairo::ImageSurface::try_from(surface.clone()).ok()?;
        let pb = gdk::pixbuf_get_from_surface(&img, 0, 0, img.width(), img.height())?;
        let bytes = pb.save_to_bufferv("png", &[]).ok()?;
        Some(Arc::new(Image::from_bytes(ImageFormat::Png, bytes)))
    }

    /// The script world extensions' content scripts run in, apart from the page's own, as
    /// Chrome's isolated worlds are: the page can't reach their chrome.*, and its CSP and
    /// Trusted Types don't stop them.
    const WORLD: &str = "search-extensions";

    /// Extensions' content scripts as WebKit's own user scripts in their world, each
    /// injected only where its patterns match; their messages come back from that world.
    pub fn content_scripts(b: &Browser, id: u64, wv: &wry::WebView, shim: &str, scripts: &[crate::ext::Injected]) {
        let Some(ucm) = wv.webview().user_content_manager() else { return };
        if shim.is_empty() {
            return;
        }
        ucm.register_script_message_handler_in_world("searchExt", WORLD);
        let link = b.link.clone();
        ucm.connect_script_message_received(Some("searchExt"), move |_, r| {
            use javascriptcore::ValueExt;
            let Some(m) = r.js_value().map(|v| v.to_str().to_string()) else { return };
            link.send(move |b, w, cx| crate::ext::message(b, crate::ext::Ctx::Tab(id), &m, w, cx));
        });
        let all = UserContentInjectedFrames::AllFrames;
        ucm.add_script(&UserScript::for_world(shim, all, UserScriptInjectionTime::Start, WORLD, &[], &[]));
        for s in scripts {
            let allow: Vec<&str> = s.allow.iter().map(String::as_str).collect();
            let block: Vec<&str> = s.block.iter().map(String::as_str).collect();
            let frames = if s.all_frames { all } else { UserContentInjectedFrames::TopFrame };
            let time = if s.start { UserScriptInjectionTime::Start } else { UserScriptInjectionTime::End };
            let script = if s.main {
                UserScript::new(&s.source, frames, time, &allow, &block)
            } else {
                UserScript::for_world(&s.source, frames, time, WORLD, &allow, &block)
            };
            ucm.add_script(&script);
        }
    }

    pub const NATIVE_FORMS: bool = true;
    /// The sign-in script's own world: the page can neither call its message handler nor
    /// reach the accounts it is given, and it runs only in the top frame, never in a site's frames.
    const FORMS_WORLD: &str = "search-forms";

    pub fn forms(b: &Browser, id: u64, wv: &wry::WebView, js: &str) {
        let Some(ucm) = wv.webview().user_content_manager() else { return };
        ucm.register_script_message_handler_in_world("searchForms", FORMS_WORLD);
        let link = b.link.clone();
        ucm.connect_script_message_received(Some("searchForms"), move |_, r| {
            use javascriptcore::ValueExt;
            let Some(m) = r.js_value().map(|v| v.to_str().to_string()) else { return };
            link.send(move |b, _, cx| crate::vault::message(b, id, &m, cx));
        });
        ucm.add_script(&UserScript::for_world(js, UserContentInjectedFrames::TopFrame, UserScriptInjectionTime::End, FORMS_WORLD, &[], &[]));
    }

    pub const NATIVE_PASSKEYS: bool = false;

    /// WebKitGTK has no passkeys: the page gets ours, before its own scripts.
    pub fn passkeys(wv: &wry::WebView, js: &str) {
        let Some(ucm) = wv.webview().user_content_manager() else { return };
        ucm.add_script(&UserScript::new(js, UserContentInjectedFrames::TopFrame, UserScriptInjectionTime::Start, &[], &[]));
    }

    pub fn run_in_forms(b: &Browser, id: u64, js: &str) {
        if let Some(p) = page(b, id) {
            p.evaluate_javascript(js, Some(FORMS_WORLD), None, None::<&gio::Cancellable>, |_| {});
        }
    }

    pub fn focus_page(b: &Browser, id: u64) {
        if let Some(p) = page(b, id) {
            p.grab_focus();
        }
    }

    /// The self-test's click in the page: a real button press at a point of it, to this view alone.
    pub fn press_page(b: &Browser, id: u64, x: f64, y: f64) -> bool {
        let Some(p) = page(b, id) else { return false };
        let Some(win) = p.window() else { return false };
        let Some(dev) = win.display().default_seat().and_then(|s| s.pointer()) else { return false };
        unsafe {
            let widget: *mut gtk::ffi::GtkWidget = p.upcast_ref::<gtk::Widget>().to_glib_none().0;
            let gdk_win: *mut gdk::ffi::GdkWindow = win.to_glib_none().0;
            for (kind, state) in [(gdk::ffi::GDK_BUTTON_PRESS, 0), (gdk::ffi::GDK_BUTTON_RELEASE, gdk::ffi::GDK_BUTTON1_MASK)] {
                let ev = gdk::ffi::gdk_event_new(kind);
                let e = &mut (*ev).button;
                e.window = glib::gobject_ffi::g_object_ref(gdk_win as *mut _) as *mut _;
                (e.x, e.y, e.button, e.state) = (x, y, 1, state);
                gdk::ffi::gdk_event_set_device(ev, dev.to_glib_none().0);
                gtk::ffi::gtk_widget_event(widget, ev);
                gdk::ffi::gdk_event_free(ev);
            }
        }
        true
    }

    /// Delivers one sanitized character directly to this tab's WebKitWebView widget
    /// as a GDK key press/release pair (no OS-global injection, zeroed before free).
    pub fn virtual_type_char(b: &Browser, id: u64, ch: char) -> bool {
        let code = ch as u32;
        if code < 0x20 || code == 0x7f {
            return false;
        }
        page_key(b, id, unsafe { gdk::ffi::gdk_unicode_to_keyval(code) }, Some(ch))
    }

    /// The self-test's key into the page by its name (`Down`, `Return`, `a`), as `press_page` is its click.
    pub fn press_page_key(b: &Browser, id: u64, name: &str) -> bool {
        let key = *gdk::keys::Key::from_name(name);
        key != gdk::ffi::GDK_KEY_VoidSymbol as u32 && page_key(b, id, key, name.chars().next().filter(|_| name.chars().count() == 1))
    }

    fn page_key(b: &Browser, id: u64, keyval: u32, ch: Option<char>) -> bool {
        let Some(p) = page(b, id) else { return false };
        if !p.is_realized() || !p.is_mapped() {
            return false;
        }
        let Some(win) = p.window() else { return false };
        let display = win.display();
        let Some(seat) = display.default_seat() else { return false };
        let Some(kbd) = seat.keyboard() else { return false };
        let keymap = gdk::Keymap::for_display(&display);

        let mut utf8 = [0u8; 8];
        let len = ch.map_or(0, |c| c.encode_utf8(&mut utf8).len());

        let ok = unsafe {
            let mut keys: *mut gdk::ffi::GdkKeymapKey = std::ptr::null_mut();
            let mut n_keys: std::ffi::c_int = 0;
            let found = gdk::ffi::gdk_keymap_get_entries_for_keyval(keymap.to_glib_none().0, keyval, &mut keys, &mut n_keys) != 0 && n_keys > 0;
            let mut hardware_keycode: u16 = 0;
            let mut group: u8 = 0;
            let mut state: gdk::ffi::GdkModifierType = 0;
            if found {
                let slice = std::slice::from_raw_parts(keys, n_keys as usize);
                let best = slice
                    .iter()
                    .min_by_key(|k| (if k.group == 0 { 0 } else { 1 }, k.level))
                    .unwrap_or(&slice[0]);
                hardware_keycode = best.keycode as u16;
                group = best.group as u8;
                if best.level == 1 {
                    state = gdk::ffi::GDK_SHIFT_MASK;
                }
            }
            if !keys.is_null() {
                glib::ffi::g_free(keys as glib::ffi::gpointer);
            }
            let widget: *mut gtk::ffi::GtkWidget = p.upcast_ref::<gtk::Widget>().to_glib_none().0;
            let gdk_win: *mut gdk::ffi::GdkWindow = win.to_glib_none().0;
            let dev: *mut gdk::ffi::GdkDevice = kbd.to_glib_none().0;
            for is_release in [false, true] {
                let ev = gdk::ffi::gdk_event_new(if is_release { gdk::ffi::GDK_KEY_RELEASE } else { gdk::ffi::GDK_KEY_PRESS });
                let ke = &mut (*ev).key;
                ke.window = glib::gobject_ffi::g_object_ref(gdk_win as *mut _) as *mut _;
                ke.send_event = 0;
                ke.time = 0; // GDK_CURRENT_TIME: works on X11 and Wayland
                ke.state = state;
                ke.keyval = keyval;
                ke.hardware_keycode = hardware_keycode;
                ke.group = group;
                ke.is_modifier = 0;
                ke.length = len as std::ffi::c_int;
                ke.string = glib::ffi::g_strndup(utf8.as_ptr() as *const _, len);
                gdk::ffi::gdk_event_set_device(ev, dev);
                gdk::ffi::gdk_event_set_source_device(ev, dev);
                let _ = gtk::ffi::gtk_widget_event(widget, ev);
                if !ke.string.is_null() {
                    for i in 0..len {
                        std::ptr::write_volatile(ke.string.add(i), 0);
                    }
                }
                gdk::ffi::gdk_event_free(ev);
            }
            true
        };
        for b in &mut utf8 {
            unsafe { std::ptr::write_volatile(b, 0) };
        }
        ok
    }

    /// An extension's own page as Chrome's: Chrome's user agent (extensions choose their code by it,
    /// and take WebKit's for Safari's), and no CORS for the hosts it was granted.
    pub fn ext_page(wv: &wry::WebView, allow: &[String]) {
        let p = wv.webview();
        if let Some(s) = WebViewExt::settings(&p) {
            s.set_user_agent(Some(&crate::ext::chrome_user_agent()));
        }
        let allow: Vec<&str> = allow.iter().map(String::as_str).collect();
        p.set_cors_allowlist(&allow);
    }

    /// SEARCH_CONSOLE: an extension page's console, written out, for whoever is working on Search.
    pub fn console(wv: &wry::WebView) {
        if let Some(s) = WebViewExt::settings(&wv.webview()) {
            s.set_enable_write_console_messages_to_stdout(std::env::var("SEARCH_CONSOLE").is_ok());
        }
    }

    /// A script for the extensions' world in a tab's page.
    pub fn run_in_world(b: &Browser, id: u64, js: &str) {
        if let Some(p) = page(b, id) {
            p.evaluate_javascript(js, Some(WORLD), None, None::<&gio::Cancellable>, |_| {});
        }
    }

    pub fn attach(b: &mut Browser, id: u64, wv: &wry::WebView) {
        let p = wv.webview();
        if !b.web.shield.icons {
            // WebKit keeps favicons only once it is told where.
            if let Some(c) = p.context() {
                c.set_favicon_database_directory(Some(store::home().join("icons").to_str().unwrap_or("")));
                // A page (or a content script, which fetches as the page) may fetch an extension's
                // web_accessible_resources, as Chrome allows; the handler refuses everything else.
                if let Some(sm) = c.security_manager() {
                    use webkit2gtk::SecurityManagerExt;
                    sm.register_uri_scheme_as_cors_enabled(crate::ext::SCHEME);
                    sm.register_uri_scheme_as_secure(crate::ext::SCHEME);
                }
            }
            b.web.shield.icons = true;
        }
        if let Some(s) = WebViewExt::settings(&p) {
            s.set_enable_write_console_messages_to_stdout(std::env::var("SEARCH_CONSOLE").is_ok());
            s.set_enable_developer_extras(true);
            s.set_enable_smooth_scrolling(true);
            s.set_javascript_can_open_windows_automatically(false);
        }
        // The inspector docks inside the page's own widget. GTK runs no layout pass for a window
        // wry made around a foreign one, so while it is docked the layout is run here (GTK returns
        // at once when nothing asked for one), and once more when it has gone.
        if let Some(i) = p.inspector() {
            use webkit2gtk::WebInspectorExt;
            let page = p.downgrade();
            i.connect_attach(move |i| {
                let (i, page) = (i.clone(), page.clone());
                gtk::glib::timeout_add_local(std::time::Duration::from_millis(33), move || {
                    let Some(top) = page.upgrade().and_then(|p| p.toplevel()) else { return gtk::glib::ControlFlow::Break };
                    let docked = i.is_attached();
                    top.size_allocate(&top.allocation());
                    if docked { gtk::glib::ControlFlow::Continue } else { gtk::glib::ControlFlow::Break }
                });
                false
            });
        }
        if let Some(ucm) = p.user_content_manager() {
            sheets(b, &ucm);
        }
        let link = b.link.clone();
        let l = link.clone();
        p.connect_favicon_notify(move |p| {
            let icon = p.favicon().and_then(|s| image(&s));
            l.send(move |b, _, cx| {
                if let Some(t) = b.tab_mut(id) {
                    if icon.is_some() {
                        t.icon = icon;
                    }
                }
                cx.notify();
            });
        });
        let l = link.clone();
        p.connect_close(move |_| l.send(move |b, w, cx| b.close(id, w, cx)));
        let l = link.clone();
        p.connect_web_process_terminated(move |_, _| l.send(move |b, _, cx| b.page_died(id, cx)));
        p.connect_decide_policy(|_, d, kind| {
            if kind == PolicyDecisionType::Response {
                if let Some(r) = d.downcast_ref::<ResponsePolicyDecision>() {
                    if !r.is_mime_type_supported() {
                        d.download();
                        return true;
                    }
                }
            }
            false
        });
        // Right-click menu: offer virtual-keyboard typing from clipboard on editable fields.
        let l = link.clone();
        p.connect_context_menu(move |_, menu, _, hit| {
            use webkit2gtk::{ContextMenuExt, ContextMenuItem, HitTestResultExt};
            if hit.context_is_editable() {
                let act = gio::SimpleAction::new("virtual-type", None);
                let l_act = l.clone();
                act.connect_activate(move |_, _| {
                    l_act.send(move |b, w, cx| crate::vault::virtual_type_clipboard(b, id, w, cx));
                });
                menu.append(&ContextMenuItem::new_separator());
                menu.append(&ContextMenuItem::from_gaction(&act, crate::lang::tr("Type from clipboard (virtual keyboard)"), None));
            }
            false
        });
        // While the page has the keyboard, the browser's keys still belong to the browser.
        let (l, overlay, vtyping) = (link.clone(), b.web.overlay.clone(), b.web.vtyping.clone());
        p.connect_key_press_event(move |_, ev| {
            let m = ev.state();
            let name = ev.keyval().name().map(|n| n.to_string()).unwrap_or_default();
            let key = keys::gtk_key(&name, ev.keyval().to_unicode());
            let ctrl = m.contains(gdk::ModifierType::CONTROL_MASK);
            let mods = keys::Mods {
                primary: ctrl,
                ctrl,
                shift: m.contains(gdk::ModifierType::SHIFT_MASK) || name == "ISO_Left_Tab",
                alt: m.contains(gdk::ModifierType::MOD1_MASK),
            };
            match keys::command(false, mods, &key) {
                Some(keys::Cmd::Escape) if !overlay.get() && !vtyping.get() => glib::Propagation::Proceed,
                Some(c) => {
                    l.send(move |b, w, cx| {
                        b.run(c, w, cx);
                    });
                    glib::Propagation::Stop
                }
                None => glib::Propagation::Proceed,
            }
        });
        if let Some(fc) = p.find_controller() {
            let l = link.clone();
            fc.connect_counted_matches(move |_, n| {
                l.send(move |b, _, cx| {
                    b.find_count = if n == 1 { "1 match".into() } else { format!("{n} matches") };
                    cx.notify();
                })
            });
            let l = link.clone();
            fc.connect_failed_to_find_text(move |_| {
                l.send(|b, _, cx| {
                    b.find_count = "Not found".into();
                    cx.notify();
                })
            });
        }
        // A video going full screen takes the whole window, not wry's own.
        let l = link.clone();
        p.connect_enter_fullscreen(move |_| {
            l.send(|b, w, cx| {
                b.full = true;
                if !w.is_fullscreen() {
                    w.toggle_fullscreen();
                }
                cx.notify();
            });
            true
        });
        let l = link;
        p.connect_leave_fullscreen(move |_| {
            l.send(|b, w, cx| {
                b.full = false;
                if w.is_fullscreen() {
                    w.toggle_fullscreen();
                }
                cx.notify();
            });
            true
        });
    }

    /// Restored tabs ask WebKit's icon store once, so they show their icon before they load.
    pub fn stored_icons(b: &mut Browser) {
        let Some(db) = b
            .spaces
            .iter()
            .flat_map(|s| s.tabs.iter())
            .find_map(|t| t.handle.as_ref())
            .and_then(|h| h.raw().webview().context())
            .and_then(|c| c.favicon_database())
        else {
            return;
        };
        let ask: Vec<(u64, String)> = b
            .spaces
            .iter()
            .flat_map(|s| s.tabs.iter())
            .filter(|t| t.icon.is_none() && !t.asked_icon && !t.url.is_empty())
            .map(|t| (t.id, t.url.clone()))
            .collect();
        for (id, url) in ask {
            if let Some(t) = b.tab_mut(id) {
                t.asked_icon = true;
            }
            let l = b.link.clone();
            db.favicon(&url, None::<&gio::Cancellable>, move |res| {
                if let Some(icon) = res.ok().and_then(|s| image(&s)) {
                    l.send(move |b, _, cx| {
                        if let Some(t) = b.tab_mut(id) {
                            t.icon = Some(icon);
                        }
                        cx.notify();
                    });
                }
            });
        }
    }

    pub fn playing(h: &gpui_webview::WebViewHandle) -> bool {
        h.raw().webview().is_playing_audio()
    }

    /// The self-test's: the page's process ended, as when the system takes it.
    pub fn end_page(b: &Browser, id: u64) {
        if let Some(p) = page(b, id) {
            p.terminate_web_process();
        }
    }

    /// Whether so little memory is left that a tab should give its page back.
    pub fn low_memory() -> bool {
        let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
        let (mut total, mut free) = {
            let m = read("/proc/meminfo");
            (field(&m, "MemTotal:") * 1024, field(&m, "MemAvailable:") * 1024)
        };
        // A limit set on this program (a container, a service) can be tighter than the machine's own.
        let own = read("/proc/self/cgroup");
        let mut dir = own.lines().find_map(|l| l.strip_prefix("0::")).unwrap_or("").to_string();
        if dir == "/" {
            dir.clear();
        }
        // Up to the top itself: inside a container that is where its limit is.
        loop {
            let at = format!("/sys/fs/cgroup{dir}");
            if let Ok(max) = read(&format!("{at}/memory.max")).trim().parse::<u64>() {
                let used: u64 = read(&format!("{at}/memory.current")).trim().parse().unwrap_or(0);
                let stat = read(&format!("{at}/memory.stat"));
                // Files kept in memory are given up when it is needed.
                let files = field(&stat, "inactive_file") + field(&stat, "active_file");
                total = total.min(max);
                free = free.min(max.saturating_sub(used.saturating_sub(files)));
            }
            let Some(up) = dir.rfind('/') else { break };
            dir.truncate(up);
        }
        too_little(total, free)
    }

    /// The number after `name` in the kernel's "name value" lines; 0 when it isn't there.
    fn field(text: &str, name: &str) -> u64 {
        text.lines().find_map(|l| l.strip_prefix(name)?.split_whitespace().next()?.parse().ok()).unwrap_or(0)
    }

    /// Under an eighth of the memory, but at least 256 MB and at most 1 GB. Nothing known is not low.
    fn too_little(total: u64, free: u64) -> bool {
        total > 0 && free < (total / 8).clamp(256 << 20, 1 << 30)
    }

    // By its whole name: gpui has a `test` of its own.
    #[cfg(test)]
    #[core::prelude::v1::test]
    fn memory_is_low_under_an_eighth() {
        let m = "MemTotal:        4000000 kB\nMemFree: 1 kB\nMemAvailable:     400000 kB\n";
        assert_eq!((field(m, "MemTotal:"), field(m, "MemAvailable:"), field(m, "Gone:")), (4_000_000, 400_000, 0));
        assert_eq!(field("inactive_file 7\nactive_file 5\n", "active_file"), 5);
        let gb = 1u64 << 30;
        assert!(too_little(4 * gb, gb / 2 - 1) && !too_little(4 * gb, gb / 2));
        assert!(too_little(2 * gb, gb / 4 - 1) && !too_little(2 * gb, gb / 4));
        assert!(!too_little(64 * gb, gb) && !too_little(0, 0));
    }

    /// A picture of what a tab's page shows, and of nothing else, drawn by the engine: (width, height, RGBA).
    pub fn picture(b: &Browser, id: u64, done: impl FnOnce(Result<(u32, u32, Vec<u8>), String>) + 'static) {
        use gtk::cairo::{Context, Format, ImageSurface};
        let Some(p) = page(b, id) else { return done(Err("no page is loaded in this tab".into())) };
        let none: Option<&gio::Cancellable> = None;
        p.snapshot(webkit2gtk::SnapshotRegion::Visible, webkit2gtk::SnapshotOptions::NONE, none, move |got| {
            let drawn = got.map_err(|e| e.to_string()).and_then(|from| {
                let from = ImageSurface::try_from(from).map_err(|_| "The page gave no picture.".to_string())?;
                let (w, h) = (from.width(), from.height());
                // Onto white: a page that sets no ground of its own is clear.
                let mut to = ImageSurface::create(Format::Rgb24, w, h).map_err(|e| e.to_string())?;
                (|| {
                    let c = Context::new(&to)?;
                    c.set_source_rgb(1., 1., 1.);
                    c.paint()?;
                    let (sx, sy) = from.device_scale();
                    c.scale(sx, sy);
                    c.set_source_surface(&from, 0., 0.)?;
                    c.paint()
                })()
                .map_err(|e: gtk::cairo::Error| e.to_string())?;
                let row = to.stride() as usize;
                let data = to.data().map_err(|e| e.to_string())?;
                let rgba = data.chunks(row).flat_map(|r| r[..w as usize * 4].chunks(4)).flat_map(|p| [p[2], p[1], p[0], 255]).collect();
                Ok((w as u32, h as u32, rgba))
            });
            done(drawn)
        });
    }

    pub fn reload_origin(b: &Browser, id: u64) -> bool {
        page(b, id).map(|p| p.reload_bypass_cache()).is_some()
    }

    pub fn find(b: &mut Browser, text: &str) -> bool {
        let Some(fc) = page(b, b.active()).and_then(|p| p.find_controller()) else { return true };
        if text.is_empty() {
            fc.search_finish();
            b.find_count.clear();
            return true;
        }
        let opts = webkit2gtk::FindOptions::CASE_INSENSITIVE | webkit2gtk::FindOptions::WRAP_AROUND;
        fc.count_matches(text, opts.bits(), 1000);
        fc.search(text, opts.bits(), 1000);
        true
    }

    pub fn find_step(b: &mut Browser, forward: bool) -> bool {
        if let Some(fc) = page(b, b.active()).and_then(|p| p.find_controller()) {
            if forward {
                fc.search_next()
            } else {
                fc.search_previous()
            }
        }
        true
    }

    /// The page's video is styled to fill its view; the view goes into a small window above the rest.
    pub fn floated(b: &mut Browser, id: u64, cx: &mut Context<Browser>) {
        let Some(p) = page(b, id) else { return };
        let Some(parent) = p.parent().and_then(|w| w.downcast::<gtk::Container>().ok()) else { return };
        let win = gtk::Window::new(gtk::WindowType::Toplevel);
        win.set_title(&format!("{} — video", antarjala_core::brand::NAME));
        win.set_default_size(480, 270);
        win.set_keep_above(true);
        parent.remove(&p);
        win.add(&p);
        win.show_all();
        let l = b.link.clone();
        win.connect_delete_event(move |_, _| {
            l.send(|b, _, cx| unfloat(b, cx));
            glib::Propagation::Stop
        });
        b.floating = Some(Floating(id, win, parent));
        b.sync_views(cx);
        cx.notify();
    }

    pub fn unfloat(b: &mut Browser, cx: &mut Context<Browser>) {
        let Some(Floating(id, win, parent)) = b.floating.take() else { return };
        if let Some(p) = page(b, id) {
            web::run_js(b, id, "window.__searchFloat && window.__searchFloat(false)");
            win.remove(&p);
            parent.add(&p);
            p.show();
        }
        unsafe { win.destroy() };
        b.sync_views(cx);
        cx.notify();
    }

    /// Glass: KWin blurs what is behind the window, inside `region` (x, y, width, height in
    /// device pixels: the window less its shadow margin), or nowhere.
    pub fn blur(window: &Window, region: Option<[i64; 4]>) {
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
        let xid = match handle.as_raw() {
            RawWindowHandle::Xcb(h) => h.window.get() as u64,
            RawWindowHandle::Xlib(h) => h.window as u64,
            _ => return,
        };
        unsafe {
            let d = x11::xlib::XOpenDisplay(std::ptr::null());
            if d.is_null() {
                return;
            }
            let atom = x11::xlib::XInternAtom(d, c"_KDE_NET_WM_BLUR_BEHIND_REGION".as_ptr(), 0);
            match region {
                Some(r) => {
                    // Xlib takes 32-bit properties as C longs.
                    let data: [std::os::raw::c_long; 4] = [r[0] as _, r[1] as _, r[2] as _, r[3] as _];
                    x11::xlib::XChangeProperty(d, xid, atom, x11::xlib::XA_CARDINAL, 32, x11::xlib::PropModeReplace, data.as_ptr() as *const u8, 4);
                }
                None => {
                    x11::xlib::XDeleteProperty(d, xid, atom);
                }
            }
            x11::xlib::XFlush(d);
            x11::xlib::XCloseDisplay(d);
        }
    }
    /// Cuts the page's window to rounded corners (`radius` in logical pixels). GPUI sets this window's shape whenever it or what lies over it moves, as
    /// the frame ends, so the corners are taken off again after that.
    pub fn round(h: &gpui_webview::WebViewHandle, window: &mut Window, at: Bounds<Pixels>, radius: f32) {
        use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
        use x11rb::protocol::xproto::{ClipOrdering, ConnectionExt as _, Rectangle};
        extern "C" {
            fn gdk_x11_window_get_xid(w: *mut gtk::gdk::ffi::GdkWindow) -> std::os::raw::c_ulong;
        }
        thread_local! {
            static X: Option<x11rb::rust_connection::RustConnection> = x11rb::connect(None).ok().map(|c| c.0);
            /// A page's GTK window, and the child of ours that holds it.
            static HOLDS: RefCell<HashMap<u32, u32>> = Default::default();
        }
        if radius == 0. && crate::view::FLOATS.with(|f| f.borrow().is_empty()) {
            return;
        }
        let main = match HasWindowHandle::window_handle(window).map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
            Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
            _ => return,
        };
        let Some(gdk) = h.raw().webview().toplevel().and_then(|t| t.window()) else { return };
        let page = unsafe { gdk_x11_window_get_xid(gdk.as_ptr()) } as u32;
        let s = window.scale_factor();
        // The pixels outside a box's round corners, row by row, as seen from the page's corner.
        let outside = |b: Bounds<Pixels>, radius: f32| {
            let edge = |v: Pixels| (f32::from(v) * s).round() as i32;
            let (left, top) = (edge(b.left()) - edge(at.left()), edge(b.top()) - edge(at.top()));
            let (right, low) = (edge(b.right()) - edge(at.left()), edge(b.bottom()) - edge(at.top()));
            let (w, t) = (edge(at.right()) - edge(at.left()), edge(at.bottom()) - edge(at.top()));
            let mut rows = vec![];
            let r = radius * s;
            for i in 0..4 {
                for y in 0..r.ceil() as i32 {
                    let dy = r - y as f32 - 0.5;
                    let off = (r - (r * r - dy * dy).max(0.).sqrt()).round() as i32;
                    let (x, y) = (if i == 0 || i == 3 { left } else { right - off }, if i < 2 { top + y } else { low - 1 - y });
                    // A card that hangs over the page's edge gives back only what is over the page.
                    let (from, to) = (x.max(0), (x + off).min(w));
                    if to > from && y >= 0 && y < t {
                        rows.push(Rectangle { x: from as i16, y: y as i16, width: (to - from) as u16, height: 1 });
                    }
                }
            }
            rows
        };
        let cut = outside(at, radius);
        let back: Vec<_> = crate::view::FLOATS.with(|f| f.borrow().iter().flat_map(|(b, r)| outside(*b, *r)).collect());
        window.on_next_frame(move |_, _| {
            X.with(|x| {
                let Some(x) = x else { return };
                let known = HOLDS.with(|m| m.borrow().get(&page).copied());
                let hold = known.or_else(|| {
                    let mut at = page;
                    loop {
                        let up = x.query_tree(at).ok()?.reply().ok()?.parent;
                        match up {
                            0 => return None,
                            up if up == main => break,
                            up => at = up,
                        }
                    }
                    HOLDS.with(|m| m.borrow_mut().insert(page, at));
                    Some(at)
                });
                if let Some(hold) = hold {
                    if !back.is_empty() {
                        let _ = x.shape_rectangles(SO::UNION, SK::BOUNDING, ClipOrdering::UNSORTED, hold, 0, 0, &back);
                    }
                    let _ = x.shape_rectangles(SO::SUBTRACT, SK::BOUNDING, ClipOrdering::UNSORTED, hold, 0, 0, &cut);
                    let _ = x11rb::connection::Connection::flush(x);
                }
            });
        });
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use crate::browser::Browser;
    use crate::web;
    use gpui_kit::*;
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::{
        WKContentRuleList, WKContentRuleListStore, WKContentWorld, WKScriptMessage, WKScriptMessageHandler, WKUserContentController, WKUserScript,
        WKUserScriptInjectionTime,
    };
    use std::cell::RefCell;
    use wry::WebViewExtMacOS;

    pub const PAGE_KEYS: bool = false;
    pub const NATIVE_SHEETS: bool = false;
    pub const NATIVE_SHIELD_CSS: bool = true;
    pub const NATIVE_ICONS: bool = false;
    pub const FLOAT_IN_WINDOW: bool = false;

    #[derive(Default)]
    pub struct Shield;

    pub struct Floating(pub u64);

    thread_local! {
        static LIST: RefCell<Option<Retained<WKContentRuleList>>> = const { RefCell::new(None) };
    }

    /// WebKit compiles the same rules Search's Shield.swift does, as a WKContentRuleList.
    pub fn compile_shield(b: &mut Browser) {
        let link = b.link.clone();
        unsafe {
            let Some(mtm) = objc2::MainThreadMarker::new() else { return };
            let Some(store) = WKContentRuleListStore::defaultStore(mtm) else { return };
            let done = block2::RcBlock::new(move |list: *mut WKContentRuleList, _err: *mut NSError| {
                if let Some(list) = Retained::retain(list) {
                    LIST.with(|l| *l.borrow_mut() = Some(list));
                }
                link.send(|b, _, _| web::settle(b));
            });
            store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
                Some(&NSString::from_str("search-shield")),
                Some(&NSString::from_str(web::SHIELD)),
                Some(&done),
            );
        }
    }

    pub fn tune(b: &Browser, id: u64, host: &str) {
        let on = b.settings.shield && !web::paused(&b.settings.shield_paused, host);
        let Some(h) = b.tab(id).and_then(|t| t.handle.as_ref()) else { return };
        let view = h.raw().webview();
        unsafe {
            let ucc = view.configuration().userContentController();
            ucc.removeAllContentRuleLists();
            if on {
                LIST.with(|l| {
                    if let Some(list) = l.borrow().as_ref() {
                        ucc.addContentRuleList(list);
                    }
                });
            }
        }
    }

    pub fn sheets_all(_: &Browser) {}
    pub fn attach(_: &mut Browser, _: u64, _: &wry::WebView) {}
    pub const NATIVE_CONTENT_SCRIPTS: bool = false;
    pub const NATIVE_FORMS: bool = true;

    /// The sign-in script's own world, as on Linux: the page can neither call its message handler nor reach what it
    /// is given, and it runs only in the top frame, never in a site's frames.
    fn forms_world(mtm: MainThreadMarker) -> Retained<WKContentWorld> {
        unsafe { WKContentWorld::worldWithName(&NSString::from_str("search-forms"), mtm) }
    }

    struct FormsIvars {
        link: web::Link,
        id: u64,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = FormsIvars]
        struct FormsHandler;

        unsafe impl NSObjectProtocol for FormsHandler {}

        unsafe impl WKScriptMessageHandler for FormsHandler {
            #[unsafe(method(userContentController:didReceiveScriptMessage:))]
            fn received(&self, _: &WKUserContentController, message: &WKScriptMessage) {
                let Ok(text) = unsafe { message.body() }.downcast::<NSString>() else { return };
                let (id, text) = (self.ivars().id, text.to_string());
                self.ivars().link.send(move |b, _, cx| crate::vault::message(b, id, &text, cx));
            }
        }
    );

    pub fn forms(b: &Browser, id: u64, wv: &wry::WebView, js: &str) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let world = forms_world(mtm);
        unsafe {
            let ucc = wv.webview().configuration().userContentController();
            let handler = FormsHandler::alloc(mtm).set_ivars(FormsIvars { link: b.link.clone(), id });
            let handler: Retained<FormsHandler> = msg_send![super(handler), init];
            ucc.addScriptMessageHandler_contentWorld_name(ProtocolObject::from_ref(&*handler), &world, &NSString::from_str("searchForms"));
            ucc.addUserScript(&WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(mtm),
                &NSString::from_str(js),
                WKUserScriptInjectionTime::AtDocumentEnd,
                true,
                &world,
            ));
        }
    }
    // The system's web view has passkeys of its own.
    pub const NATIVE_PASSKEYS: bool = true;
    pub fn passkeys(_: &wry::WebView, _: &str) {}
    pub fn ext_page(_: &wry::WebView, _: &[String]) {}
    pub fn run_in_forms(b: &Browser, id: u64, js: &str) {
        let (Some(h), Some(mtm)) = (b.tab(id).and_then(|t| t.handle.as_ref()), MainThreadMarker::new()) else { return };
        unsafe {
            h.raw().webview().evaluateJavaScript_inFrame_inContentWorld_completionHandler(&NSString::from_str(js), None, &forms_world(mtm), None);
        }
    }
    pub fn focus_page(_: &Browser, _: u64) {}
    pub fn virtual_type_char(_: &Browser, _: u64, _: char) -> bool {
        false
    }
    pub fn content_scripts(_: &Browser, _: u64, _: &wry::WebView, _: &str, _: &[crate::ext::Injected]) {}
    pub fn run_in_world(_: &Browser, _: u64, _: &str) {}
    pub fn console(_: &wry::WebView) {}
    pub fn stored_icons(_: &mut Browser) {}
    pub fn playing(_: &gpui_webview::WebViewHandle) -> bool {
        false
    }
    // ponytail: the 30-minute sleep only; ask this system what memory is left when its build is next worked on.
    pub fn low_memory() -> bool {
        false
    }
    pub fn picture(_: &Browser, _: u64, done: impl FnOnce(Result<(u32, u32, Vec<u8>), String>) + 'static) {
        done(Err("browser_screenshot works on Linux only, for now.".into()))
    }
    pub fn reload_origin(_: &Browser, _: u64) -> bool {
        false
    }
    pub fn find(_: &mut Browser, _: &str) -> bool {
        false
    }
    pub fn find_step(_: &mut Browser, _: bool) -> bool {
        false
    }
    pub fn floated(_: &mut Browser, _: u64, _: &mut Context<Browser>) {}
    pub fn unfloat(b: &mut Browser, _: &mut Context<Browser>) {
        b.floating = None;
    }
    /// The Mac blurs a see-through window itself (GPUI's Blurred background).
    pub fn blur(_: &Window, _: Option<[i64; 4]>) {}
    /// Cuts the page's view to rounded corners.
    pub fn round(h: &gpui_webview::WebViewHandle, _: &mut Window, _: Bounds<Pixels>, radius: f32) {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        let view = h.raw().webview();
        let r = radius as f64;
        unsafe {
            let _: () = msg_send![&*view, setWantsLayer: true];
            let layer: *mut AnyObject = msg_send![&*view, layer];
            if !layer.is_null() {
                let _: () = msg_send![layer, setCornerRadius: r];
                let _: () = msg_send![layer, setMasksToBounds: r > 0.];
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use crate::address;
    use crate::browser::Browser;
    use crate::rules::Rules;
    use crate::web;
    use gpui_kit::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::rc::Rc;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2WebResourceRequestedEventArgs, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
    };
    use webview2_com::WebResourceRequestedEventHandler;
    use windows::core::{HSTRING, PWSTR};
    use wry::WebViewExtWindows;

    pub const PAGE_KEYS: bool = true;
    pub const NATIVE_SHEETS: bool = false;
    pub const NATIVE_SHIELD_CSS: bool = false;
    pub const NATIVE_ICONS: bool = false;
    pub const FLOAT_IN_WINDOW: bool = false;

    /// The rules, read once, and whether each tab's site has them on.
    #[derive(Default)]
    pub struct Shield {
        rules: Option<Rc<Rules>>,
        on: RefCell<HashMap<u64, Rc<Cell<bool>>>>,
    }

    pub struct Floating(pub u64);

    pub fn compile_shield(b: &mut Browser) {
        b.web.shield.rules = Some(Rc::new(Rules::parse(web::SHIELD)));
        web::settle(b);
    }

    pub fn tune(b: &Browser, id: u64, host: &str) {
        let on = b.settings.shield && !web::paused(&b.settings.shield_paused, host);
        if let Some(flag) = b.web.shield.on.borrow().get(&id) {
            flag.set(on);
        }
    }

    /// Every request the page makes is checked against the rules as WebKit would.
    pub const NATIVE_CONTENT_SCRIPTS: bool = false;
    pub const NATIVE_FORMS: bool = false;
    pub fn forms(_: &Browser, _: u64, _: &wry::WebView, _: &str) {}
    // The system's web view has passkeys of its own.
    pub const NATIVE_PASSKEYS: bool = true;
    pub fn passkeys(_: &wry::WebView, _: &str) {}
    pub fn ext_page(_: &wry::WebView, _: &[String]) {}
    pub fn run_in_forms(_: &Browser, _: u64, _: &str) {}
    pub fn focus_page(_: &Browser, _: u64) {}
    pub fn virtual_type_char(_: &Browser, _: u64, _: char) -> bool {
        false
    }
    pub fn content_scripts(_: &Browser, _: u64, _: &wry::WebView, _: &str, _: &[crate::ext::Injected]) {}
    pub fn run_in_world(_: &Browser, _: u64, _: &str) {}
    pub fn console(_: &wry::WebView) {}

    pub fn attach(b: &mut Browser, id: u64, wv: &wry::WebView) {
        let Some(rules) = b.web.shield.rules.clone() else { return };
        let flag = Rc::new(Cell::new(b.settings.shield));
        b.web.shield.on.borrow_mut().insert(id, flag.clone());
        let core: ICoreWebView2 = wv.webview();
        let env = wv.environment();
        let handler = WebResourceRequestedEventHandler::create(Box::new(
            move |sender: Option<ICoreWebView2>, args: Option<ICoreWebView2WebResourceRequestedEventArgs>| {
                let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
                if !flag.get() {
                    return Ok(());
                }
                unsafe {
                    let mut uri = PWSTR::null();
                    args.Request()?.Uri(&mut uri)?;
                    let uri = webview2_com::take_pwstr(uri);
                    let mut src = PWSTR::null();
                    sender.Source(&mut src)?;
                    let src = webview2_com::take_pwstr(src);
                    if rules.blocks(&uri, &src) {
                        let resp = env.CreateWebResourceResponse(None, 403, &HSTRING::from("Blocked"), &HSTRING::new())?;
                        args.SetResponse(&resp)?;
                    }
                }
                Ok(())
            },
        ));
        let mut token = Default::default();
        unsafe {
            let _ = core.AddWebResourceRequestedFilter(&HSTRING::from("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
            let _ = core.add_WebResourceRequested(&handler, &mut token);
        }
        let _ = address::host;
    }

    pub fn sheets_all(_: &Browser) {}
    pub fn stored_icons(_: &mut Browser) {}
    pub fn playing(_: &gpui_webview::WebViewHandle) -> bool {
        false
    }
    // ponytail: the 30-minute sleep only; ask this system what memory is left when its build is next worked on.
    pub fn low_memory() -> bool {
        false
    }
    pub fn picture(_: &Browser, _: u64, done: impl FnOnce(Result<(u32, u32, Vec<u8>), String>) + 'static) {
        done(Err("browser_screenshot works on Linux only, for now.".into()))
    }
    pub fn reload_origin(_: &Browser, _: u64) -> bool {
        false
    }
    pub fn find(_: &mut Browser, _: &str) -> bool {
        false
    }
    pub fn find_step(_: &mut Browser, _: bool) -> bool {
        false
    }
    pub fn floated(_: &mut Browser, _: u64, _: &mut Context<Browser>) {}
    pub fn unfloat(b: &mut Browser, _: &mut Context<Browser>) {
        b.floating = None;
    }
    /// Windows blurs a see-through window itself (GPUI's Blurred background).
    pub fn blur(_: &Window, _: Option<[i64; 4]>) {}
    /// Cuts the page's window to rounded corners (`radius` in logical pixels).
    pub fn round(h: &gpui_webview::WebViewHandle, window: &mut Window, at: Bounds<Pixels>, radius: f32) {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
        thread_local! {
            static DONE: RefCell<HashMap<isize, (i32, i32, i32)>> = Default::default();
        }
        let s = window.scale_factor();
        let (w, t) = ((f32::from(at.size.width) * s).round() as i32, (f32::from(at.size.height) * s).round() as i32);
        let r = (radius * s).round() as i32;
        let mut hwnd = HWND::default();
        if unsafe { h.raw().controller().ParentWindow(&mut hwnd) }.is_err() {
            return;
        }
        let want = (w, t, r);
        if DONE.with(|d| d.borrow_mut().insert(hwnd.0 as isize, want)) == Some(want) {
            return;
        }
        unsafe {
            if r == 0 {
                SetWindowRgn(hwnd, None, true);
                return;
            }
            // The region's right and bottom edges are left out of it, hence the 1.
            let shape = CreateRoundRectRgn(0, 0, w + 1, t + 1, 2 * r, 2 * r);
            // Windows owns the region from here.
            SetWindowRgn(hwnd, Some(shape), true);
        }
    }
}
