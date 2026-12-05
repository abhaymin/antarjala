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

mod address;
mod browser;
mod ext;
mod selftest;
mod keys;
mod native;
#[cfg(any(windows, test))]
mod rules;
mod store;
mod vault;
mod view;
mod web;
#[cfg(test)]
mod ui_test;

use gpui_kit::*;

/// gpui-component's own theme follows Search's light or dark, and paints no ground of
/// its own under the browser: the column's glass and the page's ground are Search's.
pub fn component_theme(dark: bool, cx: &mut App) {
    use gpui_kit::component::{Theme, ThemeMode};
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    Theme::global_mut(cx).tokens.background = transparent_black().into();
}

/// Glass on or off: a see-through window (blurred by the OS) under the column.
pub fn glass(window: &mut Window, on: bool) {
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

/// The window less the shadow margin it draws around itself, in device pixels.
pub fn glass_region(window: &Window) -> [i64; 4] {
    let s = window.scale_factor();
    let inset = f32::from(window.client_inset().unwrap_or(px(0.))) * s;
    let size = window.viewport_size();
    let (w, h) = (f32::from(size.width) * s, f32::from(size.height) * s);
    [inset as i64, inset as i64, (w - 2. * inset).max(0.) as i64, (h - 2. * inset).max(0.) as i64]
}

fn main() {
    let given: Vec<String> = std::env::args().skip(1).collect();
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
                eprintln!("Antarjāla couldn't open its window: {e:#}");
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
                selftest::start(b, cx);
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
