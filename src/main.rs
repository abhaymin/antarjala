// No console window beside the browser on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

// Search, on Linux: a replica of driceroland/Search (Swift/AppKit/WebKit) in
// Rust. GPUI draws the browser; WebKitGTK draws the pages (through wry and
// gpui-webview, in an X11 child window, so GPUI runs on X11 or XWayland).
// ../SPEC.md is what this and ../search-v both build.
//
//   cargo run --release -- example.com      (needs libwebkit2gtk-4.1-dev, libsecret-1-dev, Vulkan)
//   cargo test
// With linuxbrew's pkg-config first on PATH, prefix both with PKG_CONFIG=/usr/bin/pkg-config.

mod browser;
mod ext;
mod fetch;
mod download_guard;
mod ipc;
mod mcp;
mod selftest;
mod keys;
mod native;
mod vault;
mod view;
mod web;
#[cfg(test)]
mod ui_test;

#[cfg(windows)]
use antarjala_core::rules;
use antarjala_core::{address, lang, store};
use gpui_kit::*;

/// gpui-component's own theme follows Search's light or dark, and paints no ground of
/// its own under the browser: the column's glass and the page's ground are Search's.
pub fn component_theme(dark: bool, cx: &mut App) {
    use gpui_kit::component::{Theme, ThemeMode};
    // As GTK has it: the caret stops blinking ten seconds after the last key. Each blink draws the
    // whole window again, which without a GPU is work for the processor on a tab nobody is using.
    let blink = gpui_kit::component::input::CursorBlink::blinking(std::time::Duration::from_millis(500));
    Theme::global_mut(cx).cursor_blink = blink.with_idle_timeout(std::time::Duration::from_secs(10));
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    let theme = Theme::global_mut(cx);
    theme.tokens.background = transparent_black().into();
    // Selected text in a box: lagoon, from the palette, as in Jñānadvāra.
    theme.selection = Hsla { a: if dark { 0.55 } else { 0.4 }, ..rgb(0x7799a5).into() };
    theme.tokens.selection = theme.selection.into();
}

/// Whether what is behind the window can show through it. GPUI gives an X11 window the system's
/// frame, not the one asked for, when nothing composites; there, clear pixels come out black.
pub fn see_through(window: &Window) -> bool {
    !cfg!(target_os = "linux") || !matches!(window.window_decorations(), Decorations::Server)
}

/// Glass on or off: a see-through window (blurred by the OS) under the column.
pub fn glass(window: &mut Window, on: bool) {
    let on = on && see_through(window);
    let look = if !on {
        WindowBackgroundAppearance::Opaque
    } else if cfg!(target_os = "linux") {
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Blurred
    };
    window.set_background_appearance(look);
    if !on {
        native::blur(window, None);
    }
}

/// The window less the shadow margin it draws around itself, in device pixels. An edge against
/// the screen's (a window maximised, or snapped to a side) has no margin.
pub fn glass_region(window: &Window) -> [i64; 4] {
    let s = window.scale_factor();
    let edge = gpui_kit::component::window_paddings(window);
    let size = window.viewport_size();
    let (left, top) = (f32::from(edge.left) * s, f32::from(edge.top) * s);
    let w = f32::from(size.width) * s - left - f32::from(edge.right) * s;
    let h = f32::from(size.height) * s - top - f32::from(edge.bottom) * s;
    [left as i64, top as i64, w.max(0.) as i64, h.max(0.) as i64]
}

/// The app, its version, and that it is a trial where it is one (build.rs).
pub fn about() -> String {
    format!("{} {}{}", antarjala_core::brand::NAME, env!("CARGO_PKG_VERSION"), env!("TRIAL"))
}

/// What draws the pages, for a crash log.
fn engine() -> String {
    #[cfg(target_os = "linux")]
    return unsafe {
        use webkit2gtk::ffi::{webkit_get_major_version, webkit_get_micro_version, webkit_get_minor_version};
        format!("WebKitGTK {}.{}.{}", webkit_get_major_version(), webkit_get_minor_version(), webkit_get_micro_version())
    };
    #[cfg(not(target_os = "linux"))]
    "The system's web engine".into()
}

fn main() {
    let _ = antarjala_core::tls_provider().install_default();
    let given: Vec<String> = std::env::args().skip(1).collect();
    if given.iter().any(|a| a == "--mcp") {
        mcp::run_stdio_bridge();
        return;
    }
    if std::env::var_os("SEARCH_TEST").is_none() && !given.iter().any(|a| a == "--new-window") {
        let urls: Vec<String> = given.iter().filter(|a| !a.starts_with('-')).cloned().collect();
        if ipc::try_handoff(&urls) {
            return;
        }
    }
    let crashed = antarjala_core::crash::watch(&about(), &engine());
    app().run(move |cx| {
        gpui_kit::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(820.)), cx))),
            // The Mac keeps its own lights in the column's corner; elsewhere the column draws them.
            titlebar: if keys::MAC {
                Some(TitlebarOptions { title: None, appears_transparent: true, traffic_light_position: Some(point(px(16.), px(16.))) })
            } else {
                None
            },
            window_decorations: Some(WindowDecorations::Client),
            window_min_size: Some(size(px(480.), px(320.))),
            app_id: Some("antarjala".into()),
            icon: Some(std::sync::Arc::new(window_icon())),
            ..Default::default()
        };
        let opened = gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| browser::Browser::new(window, cx)));
        let (handle, b) = match opened {
            Ok(x) => x,
            Err(e) => {
                eprintln!("{} couldn't open its window: {e:#}", antarjala_core::brand::NAME);
                cx.quit();
                return;
            }
        };
        // Show the tab in front, or what the command line asked for, once the window is up.
        let _ = handle.update(cx, |_, window, cx| {
            glass(window, b.read(cx).settings.glass);
            let dark = b.read(cx).dark();
            component_theme(dark, cx);
            b.update(cx, |b, cx| {
                let template = b.template();
                match address::destination(&given.join(" "), &template, &b.settings.keywords).filter(|_| !given.is_empty()) {
                    Some(url) => {
                        let here = b.active();
                        let blank = b.tab(here).map_or(false, |t| t.url.is_empty());
                        let id = if blank { here } else { b.new_tab("", false, None) };
                        b.load(id, &url, window, cx);
                    }
                    None => {
                        let here = b.active();
                        b.select(here, window, cx);
                        if b.tab(here).map_or(true, |t| t.url.is_empty()) {
                            b.open_field(browser::Mode::Address, window, cx);
                        }
                    }
                }
                ext::start(b, window, cx);
                ipc::start_server();
                if b.settings.mcp_enabled {
                    mcp::start_live_server();
                }
                selftest::start(b, cx);
                if crashed {
                    let report: browser::Act = std::rc::Rc::new(|b, w, cx| b.report_crash(w, cx));
                    b.offer("Something went wrong last time. A crash log is kept on this device", Some(("Report…", report)), cx);
                }
            });
        });
        cx.on_window_closed(|cx, _| cx.quit()).detach();
    });
}

/// The platform GPUI runs on. On Linux it is X11 (XWayland under Wayland): GTK,
/// and so WebKitGTK, can only be embedded in a window it can reach as X11.
#[cfg(target_os = "linux")]
fn app() -> Application {
    gpui_kit::platform::linux(WindowingModes::X11)
}

#[cfg(not(target_os = "linux"))]
fn app() -> Application {
    gpui_kit::application()
}

/// The app's own icon for the window (X11 shows it in the task bar; elsewhere the package's icon is used).
fn window_icon() -> image::RgbaImage {
    image::load_from_memory_with_format(include_bytes!("../icons/antarjala-64.png"), image::ImageFormat::Png)
        .map(|i| i.to_rgba8())
        .unwrap_or_default()
}
