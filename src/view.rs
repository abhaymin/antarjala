// Search's look, drawn by GPUI: the column (lights, pins, rows, + New tab,
// the door), tabs across the top, the page, and the cards over it. The
// greys are Design.swift's light/dark pairs.

use crate::lang::{self, fill, tr};
use crate::address::{self, Kind};
use crate::browser::{Browser, Split, Dragged, Drop, Group, MenuFor, Mode, Tab, GROUP_COLOURS};
use std::rc::Rc;
use crate::keys;
use crate::store;
use crate::web;
use gpui_kit::component::{input::Input, tooltip::Tooltip};
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

thread_local! {
    /// Where named parts were last drawn, for the self-test's clicks (see `probe`).
    pub static PROBES: std::cell::RefCell<Vec<(String, Bounds<Pixels>)>> = Default::default();
}

/// An invisible layer over its parent that records where the parent was drawn, under `name`,
/// so the self-test can click, hover and drag it with real mouse events. The parent must be
/// `relative()`.
fn probe(name: impl Into<String>) -> impl IntoElement {
    let name = name.into();
    canvas(move |b, _, _| PROBES.with(|p| p.borrow_mut().push((name, b))), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

thread_local! {
    /// What floats over a page with round corners, and their radius: the page shows round them.
    pub static FLOATS: std::cell::RefCell<Vec<(Bounds<Pixels>, f32)>> = Default::default();
}

/// Put in a floating card with a one-pixel border, whose corners are then the page's to fill.
fn corners(radius: f32) -> impl IntoElement {
    canvas(move |b, _, _| FLOATS.with(|f| f.borrow_mut().push((b.dilate(px(1.)), radius))), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
}

#[derive(Clone, Copy)]
pub struct Pal {
    pub ground: Hsla,
    pub ink: Hsla,
    pub muted: Hsla,
    pub faint: Hsla,
    /// A switch that is off: told from the card it sits on at 3 to 1.
    pub off: Hsla,
    pub hairline: Hsla,
    pub wash: Hsla,
    pub hover: Hsla,
    /// A box of settings on the page's ground.
    pub card: Hsla,
    pub frame: Hsla,
    pub shadow: Hsla,
    /// Words that report a failure: light enough to read on the dark card, dark enough on the light one.
    pub danger: Hsla,
}

fn grey(v: f32) -> Hsla {
    hsla(0., 0., v, 1.)
}

pub fn pal(dark: bool) -> Pal {
    let pick = |light: f32, dark_v: f32| grey(if dark { dark_v } else { light });
    Pal {
        ground: pick(1.0, 0.11),
        ink: pick(0.09, 0.93),
        muted: pick(0.43, 0.58),
        faint: pick(0.83, 0.32),
        off: pick(0.55, 0.46),
        hairline: pick(0.91, 0.20),
        wash: pick(0.905, 0.175),
        hover: pick(0.933, 0.15),
        card: pick(0.965, 0.15),
        frame: pick(0.955, 0.075),
        shadow: hsla(0., 0., 0., if dark { 0.5 } else { 0.14 }),
        danger: if dark { rgb(0xf28b82).into() } else { rgb(0xc5221f).into() },
    }
}

/// The same greys over glass: washes laid on what shows through rather than painted.
fn on_glass(p: Pal, dark: bool) -> Pal {
    let ink = |a: f32| if dark { hsla(0., 0., 1., a) } else { hsla(0., 0., 0., a) };
    Pal { wash: ink(0.075), hover: ink(0.04), frame: ink(0.045), ..p }
}

/// Search's glass: the blur behind (the window's), its frosting, and the frame's
/// grey at 31% of what Transparency leaves (Glass.swift's mostTint).
fn glass_ground(p: &Pal, dark: bool, clear: f32) -> (Hsla, Hsla) {
    let frost = Hsla { a: if dark { 0.55 } else { 0.62 }, ..p.ground };
    let tint = Hsla { a: (1. - clear.clamp(0., 1.)) * 0.31, ..p.frame };
    (frost, tint)
}

const LIGHTS: [(u32, &str); 3] = [(0xff5f57, "close"), (0xfebc2e, "min"), (0x28c840, "max")];
const FONT: &str = if cfg!(target_os = "macos") { ".SystemUIFont" } else if cfg!(windows) { "Segoe UI" } else { "Noto Sans" };

/// A shortcut as this OS writes it.
pub fn shortcut(mac: &'static str, other: &'static str) -> &'static str {
    if keys::MAC {
        mac
    } else {
        other
    }
}

impl Render for Browser {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        PROBES.with(|p| p.borrow_mut().clear());
        FLOATS.with(|f| f.borrow_mut().clear());
        let p = pal(self.dark());
        let top = self.settings.layout == "top";
        let hides = (self.settings.side_hides || self.settings.folded) && !top && !self.full;
        // Where nothing can be drawn over a web page (Windows, macOS: the page is a window of its
        // own above the app's drawing), the column brought back by the edge pushes the page aside.
        let pushes = hides && self.side_shown && !OVER_PAGES;
        let side = !top && !self.full && (!hides || pushes);
        let right = self.settings.side_position == "right";
        let behind = self.wall_behind();
        let carded = self.carded();
        let edge_in_flow = hides && !self.side_shown && !OVER_PAGES && !carded;
        // Keys reach the browser along the focused path: with nothing focused, the browser is.
        if self.refocus || window.focused(cx).is_none() {
            self.refocus = false;
            window.focus(&self.focus, cx);
        }
        self.glassy = self.settings.glass && crate::see_through(window);
        if self.glassy {
            let region = crate::glass_region(window);
            if self.glass_box != Some(region) {
                crate::native::blur(window, Some(region));
                self.glass_box = Some(region);
            }
        }
        let gap = px(8.);
        // On glass the room around the page is frosted as the column is, or the desktop shows through it bare.
        let (frost, tint) = self.chrome_ground(&p, false);
        let main = div()
            .relative()
            .when(self.glassy, |d| d.bg(frost).when_some(tint, |d, tint| d.child(div().absolute().top_0().left_0().size_full().bg(tint))))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .when(top && !self.full, |d| d.child(self.strip(&p, cx)))
            // A card keeps 8 px from the window's edges; the column is its other neighbour.
            .when(carded, |d| d.pt(gap).pb(gap).when(!(side && !right), |d| d.pl(gap)).when(!(side && right), |d| d.pr(gap)))
            .children(self.agent_bar(&p, cx))
            .children(self.store_bar(&p, cx))
            .child(self.stage(&p, window, cx));
        div()
            .id("search")
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .font_family(FONT)
            .text_size(px(13.))
            .text_color(p.ink)
            .when(!self.glassy, |d| d.bg(if carded && !behind { p.frame } else { p.ground }))
            .capture_key_down(cx.listener(Self::key))
            // An edge being dragged follows the pointer over pages too, which keep their moves
            // from the elements under them: so these are heard from the window itself.
            .when(self.dragging.is_some(), |d| {
                let (moved, done) = (cx.listener(Self::drag_move), cx.listener(|b, _: &MouseUpEvent, _, cx| b.drag_end(cx)));
                d.child(canvas(|_, _, _| {}, move |_, _, window, _| {
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, w, cx| if phase == DispatchPhase::Capture { moved(ev, w, cx) });
                    window.on_mouse_event(move |ev: &MouseUpEvent, phase, w, cx| if phase == DispatchPhase::Capture { done(ev, w, cx) });
                }))
            })
            .when(behind, |d| d.child(div().absolute().top_0().left_0().size_full().child(self.wall(&p))))
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_row()
                    .when(edge_in_flow && !right, |d| d.child(self.edge_trigger(&p, right, true, cx)))
                    .when(side && !right, |d| d.child(self.side_in_flow(&p, pushes, cx)))
                    .child(main)
                    .when(side && right, |d| d.child(self.side_in_flow(&p, pushes, cx)))
                    .when(edge_in_flow && right, |d| d.child(self.edge_trigger(&p, right, true, cx)))
                    .when(self.ai_dock_open && !self.full, |d| d.child(self.ai_dock_pane(&p, cx))),
            )
            .when(hides && !self.side_shown && !edge_in_flow, |d| {
                // The window's edge brings the column back over the page.
                d.child(deferred(self.edge_trigger(&p, right, false, cx)).with_priority(1))
            })
            .when(hides && self.side_shown && OVER_PAGES, |d| {
                let col = div()
                    .id("side-over")
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .when(right, |d| d.right_0())
                    .when(!right, |d| d.left_0())
                    .on_hover(cx.listener(|b, on: &bool, _, cx| {
                        if !*on && !cx.has_active_drag() {
                            b.side_shown = false;
                            cx.notify();
                        }
                    }))
                    .child(self.column(&p, true, cx));
                d.child(deferred(col).with_priority(1))
            })
            .when(!window.is_maximized() && !self.full, |d| d.children(edges()))
    }
}

impl Browser {
    /// Visible banner while an MCP agent interacts with tabs, with a one-click Stop button.
    fn agent_bar(&self, p: &Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ag = self.agent_active.as_ref()?;
        Some(
            div()
                .flex_none()
                .h(px(42.))
                .mb(px(8.))
                // Beside a card the frame's own room is around it already.
                .when(!self.carded(), |d| d.mt(px(8.)).mx(px(8.)))
                .px(px(14.))
                .rounded(px(10.))
                .bg(p.ground)
                .border_1()
                .border_color(p.hairline)
                .flex()
                .items_center()
                .gap(px(10.))
                .text_color(p.ink)
                .child(div().flex_none().text_color(rgb(LAGOON)).child(icon("bot", 16.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_none().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(ag.client.clone()))
                        .when(!ag.session.is_empty(), |d| {
                            d.child(div().flex_none().px(px(6.)).py(px(1.)).rounded(px(6.)).bg(p.wash).text_size(px(11.)).text_color(p.ink).child(ag.session.clone()))
                        })
                        .child(div().flex_1().min_w_0().text_size(px(12.)).text_color(p.muted).truncate().child(ag.last_action.clone())),
                )
                .when(ag.bg_tabs > 0, |d| {
                    d.child(button("agent-inspect", "Show", p, cx, |b, w, cx| b.inspect_agent_tab(w, cx)))
                })
                .child(button("agent-stop", "Stop", p, cx, |b, _, cx| b.stop_agent(cx)).text_color(p.danger))
                .into_any_element(),
        )
    }

    /// Over an extension's Chrome Web Store page: what it is, and the browser's own Add button,
    /// in the window's flow above the page (it shows on every system, nothing sits over the page).
    fn store_bar(&self, p: &Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        let t = self.tab(self.active())?;
        let id = crate::ext::store_page(&t.url)?;
        // Until the store page names it, it is "this extension" (its title is still its address then).
        let name = t.title.trim_end_matches(" - Chrome Web Store").trim().to_string();
        let named = !name.is_empty() && !name.contains("chromewebstore.") && !name.starts_with("http");
        let installed = self.exts.list.iter().find(|e| e.info.id == id).map(|e| e.info.enabled);
        let busy = self.exts.busy.contains(&id);
        let (line, sub) = match installed {
            Some(true) => (if named { fill("{name} is in {app}", &[("name", &name)]) } else { fill("This extension is in {app}", &[]) }, "Find it under Extensions in Settings, or pinned beside the tabs"),
            Some(false) => (if named { fill("{name} is in {app}, turned off", &[("name", &name)]) } else { fill("This extension is in {app}, turned off", &[]) }, "Turn it on in Settings › Extensions"),
            None if busy => (if named { fill("Adding {name}…", &[("name", &name)]) } else { tr("Adding this extension…").into() }, "Downloading from the Chrome Web Store and checking its signature"),
            None => (if named { fill("Add {name} to {app}?", &[("name", &name)]) } else { fill("Add this extension to {app}?", &[]) }, "It can read and change the sites it asks for. Check its permissions on this page first"),
        };
        let action: AnyElement = match installed {
            None if !busy => {
                let id2 = id.clone();
                div()
                    .id("store-add")
                    .relative()
                    .child(probe("store-add"))
                    .flex_none()
                    .cursor_pointer()
                    .px(px(14.))
                    .h(px(30.))
                    .rounded(px(9.))
                    .bg(p.ink)
                    .text_color(p.ground)
                    .text_size(px(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .flex()
                    .items_center()
                    .hover(|st| st.opacity(0.9))
                    .child(fill("Add to {app}", &[]))
                    .on_click(cx.listener(move |b, _, _, cx| crate::ext::add_from_store(b, &id2, cx)))
                    .into_any_element()
            }
            None => div().into_any_element(),
            Some(_) => {
                let id2 = id.clone();
                button("store-settings", "Open Extensions", p, cx, move |b, w, cx| {
                    let _ = &id2;
                    b.settings_section = "extensions".into();
                    b.open_settings(w, cx);
                })
                .into_any_element()
            }
        };
        Some(
            div()
                .flex_none()
                .h(px(52.))
                .mb(px(8.))
                .when(!self.carded(), |d| d.mt(px(8.)).mx(px(8.)))
                .px(px(14.))
                .rounded(px(10.))
                .bg(p.ground)
                .border_1()
                .border_color(p.hairline)
                .flex()
                .items_center()
                .gap(px(12.))
                .text_color(p.ink)
                .child(div().flex_none().text_color(p.muted).child(icon("puzzle", 18.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).truncate().child(line))
                        .child(div().text_size(px(12.)).text_color(p.muted).truncate().child(tr(sub))),
                )
                .child(action)
                .into_any_element(),
        )
    }
}

/// Whether the app's drawing can sit over a web page. On Linux the page's surface is cut
/// around overlays; on Windows and macOS the page is a native window above everything drawn.
const OVER_PAGES: bool = cfg!(target_os = "linux");

impl Browser {
    /// The column in the window's flow; when it was only brought back by the edge, leaving it hides it again.
    fn side_in_flow(&self, p: &Pal, brought_back: bool, cx: &mut Context<Self>) -> AnyElement {
        let col = self.column(p, false, cx);
        if !brought_back {
            return col.into_any_element();
        }
        div()
            .id("side-back")
            .h_full()
            .on_hover(cx.listener(|b, on: &bool, _, cx| {
                if !*on && !cx.has_active_drag() {
                    b.side_shown = false;
                    cx.notify();
                }
            }))
            .child(col)
            .into_any_element()
    }
}

/// What a dragged tab looks like: below the pointer and to its right (`2`: where in the row it
/// was taken hold of), so the row it would join shows.
struct DragChip(SharedString, Pal, Point<Pixels>);

impl Render for DragChip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let p = self.1;
        div().pl(self.2.x + px(14.)).pt(self.2.y + px(14.)).child(div()
            .px(px(10.))
            .py(px(5.))
            .max_w(px(160.))
            .truncate()
            .rounded(px(9.))
            .bg(p.ground)
            .text_color(p.ink)
            .text_size(px(12.5))
            .font_family(FONT)
            .border_1()
            .border_color(p.hairline)
            .shadow(vec![BoxShadow { color: p.shadow, offset: point(px(0.), px(2.)), blur_radius: px(8.), spread_radius: px(0.), inset: false }])
            .child(self.0.clone()))
    }
}

/// A Home tile being dragged: its address.
#[derive(Clone)]
struct DraggedTile(String);

impl Browser {
    fn key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = k.modifiers;
        let mods = keys::Mods { primary: if keys::MAC { m.platform } else { m.control }, ctrl: m.control, shift: m.shift, alt: m.alt };
        if self.field_open && !mods.primary && !m.alt {
            match k.key.as_str() {
                "up" => {
                    self.move_hit(-1, cx);
                    cx.stop_propagation();
                    return;
                }
                "down" => {
                    self.move_hit(1, cx);
                    cx.stop_propagation();
                    return;
                }
                _ => {}
            }
        }
        if self.menu.is_some() && k.key == "escape" {
            self.menu = None;
            cx.notify();
            cx.stop_propagation();
            return;
        }
        if let Some(cmd) = keys::command(keys::MAC, mods, &k.key) {
            if self.run(cmd, window, cx) {
                cx.stop_propagation();
            }
        }
    }

    fn drag_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        match self.dragging {
            Some("side") => {
                let x = f32::from(ev.position.x);
                let x = if self.settings.side_position == "right" { f32::from(window.viewport_size().width) - x } else { x };
                self.settings.side_width = (x as i32).clamp(176, 440);
                cx.notify();
            }
            Some(line @ ("split-x" | "split-y")) => {
                let at = self.stage_at.get();
                let x = f32::from(ev.position.x - at.left()) / f32::from(at.size.width).max(1.);
                let y = f32::from(ev.position.y - at.top()) / f32::from(at.size.height).max(1.);
                let s = self.cur_mut();
                let front = s.active;
                if let Some(sp) = s.splits.iter_mut().find(|sp| sp.tabs.contains(&front)) {
                    if line == "split-x" { sp.x = x.clamp(0.15, 0.85) } else { sp.y = y.clamp(0.15, 0.85) }
                }
                cx.notify();
            }
            _ => {}
        }
    }

    fn drag_end(&mut self, cx: &mut Context<Self>) {
        if self.dragging.take().is_some() {
            self.save_soon(cx);
        }
    }

    // ---- the column ----

    /// Whether the background fills the whole window: asked for, a blank tab in front, no glass, no split.
    pub fn wall_behind(&self) -> bool {
        let s = &self.settings;
        s.wall_behind
            && !s.glass
            && s.wall != "none"
            && self.cur().split().is_none()
            && self.tab(self.cur().active).map_or(true, |t| t.url.is_empty())
    }

    /// The page as a card (Search's default with the tabs down the side): room around it and
    /// round corners. Folded away, or in full screen, it reaches the window's edges.
    pub fn carded(&self) -> bool {
        let s = &self.settings;
        s.page_card && s.layout != "top" && !self.full && !(s.folded && !s.side_hides)
    }

    /// The column's ground: glass, the ground over the background behind it, the frame's
    /// grey beside a card, or the ground.
    fn chrome_ground(&self, p: &Pal, over: bool) -> (Hsla, Option<Hsla>) {
        if over {
            (p.ground, None)
        } else if self.glassy {
            let (frost, tint) = glass_ground(p, self.dark(), self.settings.glass_clear);
            (frost, Some(tint))
        } else if self.wall_behind() {
            (Hsla { a: 0.6, ..p.ground }, None)
        } else if self.carded() {
            (p.frame, None)
        } else {
            (p.ground, None)
        }
    }

    /// The thin edge trigger that brings a collapsed or auto-hidden sidebar back.
    fn edge_trigger(&self, p: &Pal, right: bool, in_flow: bool, cx: &mut Context<Self>) -> AnyElement {
        let strip = div()
            .id("side-edge")
            .relative()
            .child(probe("side-edge"))
            .w(px(8.))
            .h_full()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(in_flow && !self.glassy, |d| d.bg(p.frame))
            .when(!in_flow, |d| d.absolute().top_0().bottom_0().when(right, |d| d.right_0()).when(!right, |d| d.left_0()))
            .hover(|st| st.bg(Hsla { a: 0.08, ..p.ink }))
            .child(div().w(px(3.)).h(px(36.)).rounded_full().bg(Hsla { a: 0.28, ..p.muted }))
            .on_hover(cx.listener(|b, on: &bool, _, cx| {
                if *on {
                    b.side_shown = true;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|b, _, _, cx| {
                b.side_shown = true;
                cx.notify();
            }));
        strip.into_any_element()
    }

    /// The column; `over` when it has come back over the page (Settings › Tabs › hide the sidebar).
    fn column(&self, p: &Pal, over: bool, cx: &mut Context<Self>) -> AnyElement {
        let s = self.cur();
        let shown = self.shown();
        let pins: Vec<&Tab> = s.tabs.iter().filter(|t| t.pinned).collect();
        let (ground, tint) = self.chrome_ground(p, over);
        let right = self.settings.side_position == "right";
        let p = &if self.glassy && !over { on_glass(*p, self.dark()) } else { *p };
        if self.settings.side_compact && !over {
            return self.compact_column(&pins, p, ground, tint, right, cx);
        }
        let dragging = cx.has_active_drag();
        let pal = *p;
        let mut rows: Vec<AnyElement> = vec![];
        let mut seen = vec![];
        for t in s.tabs.iter().filter(|t| !t.pinned) {
            let group = (t.group != 0).then(|| s.group(t.group)).flatten();
            if let Some(g) = group {
                if !seen.contains(&g.id) {
                    seen.push(g.id);
                    rows.push(self.heading(g, p, cx));
                }
                if g.collapsed && !shown.contains(&t.id) {
                    continue;
                }
            }
            rows.push(self.row(t, shown.contains(&t.id), group, p, cx));
        }
        div()
            .w(px(self.settings.side_width as f32))
            .flex_none()
            .h_full()
            .relative()
            .flex()
            .flex_col()
            .bg(ground)
            // Beside a card there is no line: the card's own edge is the boundary.
            .when(!right && (over || !self.carded()), |d| d.border_r_1())
            .when(right && (over || !self.carded()), |d| d.border_l_1())
            .border_color(p.hairline)
            .when(over, |d| d.shadow(vec![BoxShadow { color: p.shadow, offset: point(px(0.), px(0.)), blur_radius: px(32.), spread_radius: px(0.), inset: false }]))
            .when_some(tint, |d, tint| d.child(div().absolute().top_0().left_0().size_full().bg(tint)))
            .child(self.lights(px(52.), Some(p), cx))
            .when(self.settings.show_address_bar, |d| {
                let cur_url = self.tab(self.active()).map(|t| t.url.clone()).unwrap_or_default();
                let secure = cur_url.is_empty() || cur_url.starts_with("https://") || cur_url.starts_with("search://");
                let label = if cur_url.is_empty() {
                    tr("Search or enter address").to_string()
                } else if cur_url == crate::browser::SETTINGS_URL {
                    tr("Settings").to_string()
                } else if cur_url == crate::browser::DOWNLOADS_URL {
                    tr("Downloads").to_string()
                } else if cur_url == crate::browser::PASSWORDS_URL {
                    tr("Passwords").to_string()
                } else {
                    address::bare(&cur_url)
                };
                d.child(
                    div()
                        .id("side-addrbar")
                        .mx(px(10.))
                        .mb(px(8.))
                        .h(px(30.))
                        .px(px(9.))
                        .rounded(px(8.))
                        .bg(if self.carded() { p.ground } else { p.hover })
                        .border_1()
                        .border_color(p.hairline)
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.))
                        .cursor_pointer()
                        .text_size(px(12.))
                        .text_color(if cur_url.is_empty() { p.muted } else { p.ink })
                        .hover(|st| st.border_color(p.muted))
                        .child(div().flex_none().text_color(if secure { p.muted } else { rgb(0xd97706).into() }).child(icon(if secure { "lock" } else { "lock-open" }, 12.)))
                        .child(div().flex_1().min_w_0().truncate().child(label))
                        .on_click(cx.listener(|b, _, w, cx| b.open_field(Mode::Address, w, cx))),
                )
            })
            // With no pins yet, the place to make one takes the buttons' room while a tab is
            // carried: the rows stay where they are under the pointer.
            .when(pins.is_empty() && dragging, |d| {
                d.child(
                    div()
                        .id("pin-here")
                        .absolute()
                        .top(px(8.))
                        .left(px(10.))
                        .right(px(10.))
                        .h(px(36.))
                        .rounded(px(9.))
                        .border_1()
                        .border_dashed()
                        .border_color(p.muted)
                        .bg(pal.ground)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(probe("pin-here"))
                        .drag_over::<Dragged>(move |st, _, _, _| st.border_color(pal.ink).text_color(pal.ink))
                        .on_drop(cx.listener(|b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Pins, cx)))
                        .child(tr("Drop here to pin")),
                )
            })
            .child(
                div()
                    .id("pins")
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .px(px(10.))
                    .when(!pins.is_empty(), |d| d.pb(px(10.)))
                    .on_drop(cx.listener(|b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Pins, cx)))
                    .children(pins.iter().map(|t| {
                        let (id, live) = (t.id, shown.contains(&t.id));
                        let name: SharedString = t.name().into();
                        div()
                            .id(("pin", id))
                            .relative()
                            .child(probe(format!("pin {} {}", address::bare(&t.url), t.title)))
                            // Four to a row, as Search lays them: 34 px tiles on their own ground.
                            .w(px(50.))
                            .h(px(34.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if live { p.wash } else { p.hover })
                            .text_color(if live { p.ink } else { p.muted })
                            .font_weight(FontWeight::MEDIUM)
                            .hover(|st| st.bg(p.wash))
                            .child(mark(t.icon.clone(), &address::letter(&t.title, &t.url), 18., p, false))
                            .on_drag(Dragged(id), move |_, at, _, cx| cx.new(|_| DragChip(name.clone(), pal, at)))
                            .drag_over::<Dragged>(move |st, _, _, _| st.border_2().border_color(pal.muted))
                            .on_drop(cx.listener(move |b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Before(id), cx)))
                            .on_click(cx.listener(move |b, _, w, cx| b.select(id, w, cx)))
                            .on_mouse_down(MouseButton::Right, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                                b.menu = Some((MenuFor::Tab(id), ev.position));
                                cx.notify();
                            }))
                    })),
            )
            .child(
                div()
                    .id("rows")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .on_drop(cx.listener(|b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::End, cx)))
                    .children(rows)
                    .when(!self.settings.hide_new_tab_row, |d| {
                        d.child(
                            div()
                                .id("newtab")
                                .relative()
                                .child(probe("newtab"))
                                .h(px(28.))
                                .mx(px(10.))
                                .px(px(11.))
                                .rounded(px(9.))
                                .flex()
                                .flex_none()
                                .items_center()
                                // The plus in a mark's room, so the words line up with the titles.
                                .gap(px(8.))
                                .text_color(p.muted)
                                .hover(|st| st.bg(p.hover).text_color(p.ink))
                                .drag_over::<Dragged>(move |st, _, _, _| st.bg(pal.wash))
                                .child(div().size(px(16.)).flex().flex_none().items_center().justify_center().child(icon("plus", 12.)))
                                .child(tr("New tab"))
                                .on_click(cx.listener(|b, _, w, cx| b.new_tab_and_field(false, w, cx))),
                        )
                    })
                    .child(div().id("rows-rest").flex_1().min_h(px(24.)).on_click(cx.listener(|b, ev: &ClickEvent, w, cx| {
                        // A double-click below the tabs opens one, as in Search.
                        if ev.click_count() == 2 {
                            b.new_tab_and_field(false, w, cx)
                        }
                    }))),
            )
            .when_some(self.pill.clone(), |d, pill| {
                d.child(
                    div()
                        .id("pill")
                        .mx(px(10.))
                        .mb(px(6.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(px(9.))
                        .bg(p.frame)
                        .text_color(p.muted)
                        .text_size(px(12.))
                        .truncate()
                        .child(pill)
                        .on_click(cx.listener(|b, _, w, cx| b.open_panel("downloads", w, cx))),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(10.))
                    .pt(px(8.))
                    .pb(px(10.))
                    .child(
                        div()
                            .id("door")
                            .relative()
                            .child(probe("door"))
                            .size(px(26.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.muted)
                            .hover(|st| st.bg(p.hover))
                            .child(icon("settings", 15.))
                            .tooltip(named("Settings"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("settings", w, cx))),
                    )
                    .when(self.spaces.len() > 1, |d| {
                        d.child(div().ml(px(6.)).text_size(px(12.)).text_color(p.muted).child(s.name.clone()))
                    })
                    .child(div().flex_1())
                    .child(panel_door("bm-door", "bookmark", "Bookmarks", "bookmarks", 26., p, cx))
                    .child({
                        let dl_active = crate::fetch::active_count(self);
                        div()
                            .id("dl-door")
                            .relative()
                            .child(probe("dl-door"))
                            .size(px(26.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(if dl_active > 0 { rgb(LAGOON).into() } else { p.muted })
                            .hover(|st| st.bg(p.hover).text_color(p.ink))
                            .child(icon("download", 15.))
                            .when(dl_active > 0, |d| {
                                d.child(div().absolute().top(px(3.)).right(px(3.)).size(px(6.)).rounded_full().bg(rgb(LAGOON)))
                            })
                            .tooltip(named("Downloads"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("downloads", w, cx)))
                    })
                    .child({
                        let pw_pending = self.vault_save.is_some();
                        div()
                            .id("pw-door")
                            .relative()
                            .child(probe("pw-door"))
                            .size(px(26.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(if pw_pending { rgb(LAGOON).into() } else { p.muted })
                            .hover(|st| st.bg(p.hover).text_color(p.ink))
                            .child(icon("key", 15.))
                            .when(pw_pending, |d| {
                                d.child(div().absolute().top(px(3.)).right(px(3.)).size(px(6.)).rounded_full().bg(rgb(LAGOON)))
                            })
                            .tooltip(named("Passwords"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("passwords", w, cx)))
                    })
                    .when(self.settings.ai_enabled, |d| {
                        d.child(
                            div()
                                .id("ai-door")
                                .relative()
                                .child(probe("ai-door"))
                                .size(px(26.))
                                .rounded(px(7.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_color(if self.ai_dock_open { rgb(LAGOON).into() } else { p.muted })
                                .hover(|st| st.bg(p.hover).text_color(p.ink))
                                .child(icon("sparkles", 15.))
                                .tooltip(named("AI Assistant"))
                                .on_click(cx.listener(|b, _, w, cx| b.open_panel("ai", w, cx))),
                        )
                    })
                    .children(self.ext_buttons(p, cx))
                    .child(
                        div()
                            .id("ext-door")
                            .relative()
                            .child(probe("ext-door"))
                            .size(px(26.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.muted)
                            .hover(|st| st.bg(p.hover))
                            .child(icon("puzzle", 15.))
                            .tooltip(named("Extensions"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("extensions", w, cx))),
                    ),
            )
            .when(!over, |d| {
                d.child(
                    div()
                        .id("divider")
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .when(!right, |d| d.right(px(-3.)))
                        .when(right, |d| d.left(px(-3.)))
                        .w(px(6.))
                        .cursor_col_resize()
                        .on_mouse_down(MouseButton::Left, cx.listener(|b, _, _, cx| { b.dragging = Some("side"); cx.notify() })),
                )
            })
            .into_any_element()
    }

    /// The compact 56 px icons-only rail (Zen Browser-style collapsed sidebar).
    fn compact_column(&self, pins: &[&Tab], p: &Pal, ground: Hsla, tint: Option<Hsla>, right: bool, cx: &mut Context<Self>) -> AnyElement {
        let s = self.cur();
        let shown = self.shown();
        let pal = *p;
        let glyph = if right { "sidebar-right" } else { "sidebar" };
        let mut rows: Vec<AnyElement> = vec![];
        let mut seen = vec![];
        for t in s.tabs.iter().filter(|t| !t.pinned) {
            let group = (t.group != 0).then(|| s.group(t.group)).flatten();
            if let Some(g) = group {
                if !seen.contains(&g.id) {
                    seen.push(g.id);
                    let gid = g.id;
                    let gname = g.name.clone();
                    rows.push(
                        div()
                            .id(("cgroup", gid))
                            .w(px(36.))
                            .h(px(18.))
                            .rounded(px(6.))
                            .flex()
                            .flex_none()
                            .items_center()
                            .justify_center()
                            .hover(|st| st.bg(p.hover))
                            .tooltip(named_owned(gname))
                            .child(div().size(px(8.)).rounded_full().bg(rgb(GROUP_COLOURS[g.colour].0)))
                            .drag_over::<Dragged>(move |st, _, _, _| st.bg(pal.wash))
                            .on_drop(cx.listener(move |b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Heading(gid), cx)))
                            .on_click(cx.listener(move |b, _, _, cx| {
                                if b.renaming != Some(gid) {
                                    b.toggle_group(gid, cx)
                                }
                            }))
                            .on_mouse_down(MouseButton::Right, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                                b.menu = Some((MenuFor::Group(gid), ev.position));
                                cx.notify();
                            }))
                            .into_any_element(),
                    );
                }
                if g.collapsed && !shown.contains(&t.id) {
                    continue;
                }
            }
            let id = t.id;
            let live = shown.contains(&id);
            let name_s = t.name();
            let name: SharedString = name_s.clone().into();
            let bar = group.filter(|g| g.colour != 0).map(|g| rgb(GROUP_COLOURS[g.colour].0));
            rows.push(
                div()
                    .id(("ctab", id))
                    .relative()
                    .child(probe(format!("row {} {}", address::bare(&t.url), t.title)))
                    .w(px(36.))
                    .h(px(34.))
                    .rounded(px(9.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .when(live, |d| d.bg(if id == self.active() { p.wash } else { p.hover }).overflow_hidden())
                    .when(!live, |d| d.hover(|st| st.bg(p.hover)))
                    .when_some(bar, |d, c| d.child(div().absolute().left(px(3.)).top(px(8.)).bottom(px(8.)).w(px(3.)).rounded_full().bg(c)))
                    .child(if crate::browser::own_page(&t.url) {
                        let ic = if t.url == crate::browser::SETTINGS_URL { "settings" } else if t.url == crate::browser::PASSWORDS_URL { "key" } else { "download" };
                        div().size(px(16.)).flex().items_center().justify_center().text_color(p.muted).child(icon(ic, 15.)).into_any_element()
                    } else {
                        mark(t.icon.clone(), &address::letter(&t.title, &t.url), 16., p, live)
                    })
                    .tooltip(named_owned(name_s))
                    .on_drag(Dragged(id), move |_, at, _, cx| cx.new(|_| DragChip(name.clone(), pal, at)))
                    .when(cx.has_active_drag(), |d| d.children(self.drop_zones(id, false, p, cx)))
                    .on_click(cx.listener(move |b, _, w, cx| b.tab_clicked(id, w, cx)))
                    .on_mouse_down(MouseButton::Middle, cx.listener(move |b, _, w, cx| b.close(id, w, cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                        b.menu = Some((MenuFor::Tab(id), ev.position));
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        div()
            .w(px(56.))
            .flex_none()
            .h_full()
            .relative()
            .flex()
            .flex_col()
            .items_center()
            .bg(ground)
            .when(!right && !self.carded(), |d| d.border_r_1())
            .when(right && !self.carded(), |d| d.border_l_1())
            .border_color(p.hairline)
            .when_some(tint, |d, tint| d.child(div().absolute().top_0().left_0().size_full().bg(tint)))
            .child(
                div()
                    .id("lights")
                    .w_full()
                    .h(px(if keys::MAC { 40. } else { 30. }))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(5.))
                    .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, _| {
                        if ev.click_count == 2 {
                            window.zoom_window()
                        } else {
                            window.start_window_move()
                        }
                    })
                    .children(LIGHTS.iter().filter(|_| !keys::MAC).map(|(colour, what)| {
                        let what = *what;
                        div()
                            .id(what)
                            .size(px(10.))
                            .rounded_full()
                            .bg(rgb(*colour))
                            .hover(|st| st.opacity(0.8))
                            .tooltip(named(match what { "close" => "Close", "min" => "Minimize", _ => "Zoom" }))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |b, _, window, cx| {
                                cx.stop_propagation();
                                match what {
                                    "close" => b.quit(cx),
                                    "min" => window.minimize_window(),
                                    _ => window.zoom_window(),
                                }
                            }))
                    })),
            )
            .child(
                div()
                    .id("side-toggle")
                    .relative()
                    .child(probe("side-toggle"))
                    .mb(px(8.))
                    .w(px(36.))
                    .h(px(28.))
                    .flex_none()
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(p.muted)
                    .hover(|st| st.bg(p.hover).text_color(p.ink))
                    .child(icon(glyph, 15.))
                    .tooltip(named("Expand sidebar"))
                    .on_click(cx.listener(|b, _, _, cx| b.toggle_sidebar_button(cx))),
            )
            .child(
                div()
                    .id("pins")
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .when(!pins.is_empty(), |d| d.pb(px(6.)))
                    .on_drop(cx.listener(|b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Pins, cx)))
                    .children(pins.iter().map(|t| {
                        let (id, live) = (t.id, shown.contains(&t.id));
                        let name_s = t.name();
                        let name: SharedString = name_s.clone().into();
                        div()
                            .id(("pin", id))
                            .relative()
                            .child(probe(format!("pin {} {}", address::bare(&t.url), t.title)))
                            .w(px(36.))
                            .h(px(34.))
                            .rounded(px(9.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if live { p.wash } else { p.hover })
                            .text_color(if live { p.ink } else { p.muted })
                            .font_weight(FontWeight::MEDIUM)
                            .hover(|st| st.bg(p.wash))
                            .tooltip(named_owned(name_s))
                            .child(mark(t.icon.clone(), &address::letter(&t.title, &t.url), 18., p, false))
                            .on_drag(Dragged(id), move |_, at, _, cx| cx.new(|_| DragChip(name.clone(), pal, at)))
                            .drag_over::<Dragged>(move |st, _, _, _| st.border_2().border_color(pal.muted))
                            .on_drop(cx.listener(move |b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Before(id), cx)))
                            .on_click(cx.listener(move |b, _, w, cx| b.select(id, w, cx)))
                            .on_mouse_down(MouseButton::Right, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                                b.menu = Some((MenuFor::Tab(id), ev.position));
                                cx.notify();
                            }))
                    })),
            )
            .child(
                div()
                    .id("rows")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(3.))
                    .on_drop(cx.listener(|b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::End, cx)))
                    .children(rows)
                    .when(!self.settings.hide_new_tab_row, |d| {
                        d.child(
                            div()
                                .id("newtab")
                                .relative()
                                .child(probe("newtab"))
                                .w(px(36.))
                                .h(px(30.))
                                .rounded(px(9.))
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_color(p.muted)
                                .hover(|st| st.bg(p.hover).text_color(p.ink))
                                .drag_over::<Dragged>(move |st, _, _, _| st.bg(pal.wash))
                                .tooltip(named("New tab"))
                                .child(icon("plus", 14.))
                                .on_click(cx.listener(|b, _, w, cx| b.new_tab_and_field(false, w, cx))),
                        )
                    })
                    .child(div().id("rows-rest").flex_1().w_full().min_h(px(24.)).on_click(cx.listener(|b, ev: &ClickEvent, w, cx| {
                        if ev.click_count() == 2 {
                            b.new_tab_and_field(false, w, cx)
                        }
                    }))),
            )
            .when_some(self.pill.clone(), |d, pill| {
                d.child(
                    div()
                        .id("pill")
                        .mb(px(6.))
                        .w(px(36.))
                        .h(px(28.))
                        .rounded(px(8.))
                        .bg(p.frame)
                        .text_color(p.muted)
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .tooltip(named_owned(pill))
                        .child(icon("download", 14.))
                        .on_click(cx.listener(|b, _, w, cx| b.open_panel("downloads", w, cx))),
                )
            })
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .py(px(8.))
                    .child(
                        div()
                            .id("door")
                            .relative()
                            .child(probe("door"))
                            .size(px(28.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(p.muted)
                            .hover(|st| st.bg(p.hover))
                            .child(icon("settings", 15.))
                            .tooltip(named("Settings"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("settings", w, cx))),
                    )
                    .child(panel_door("bm-door", "bookmark", "Bookmarks", "bookmarks", 28., p, cx))
                    .child({
                        let dl_active = crate::fetch::active_count(self);
                        div()
                            .id("dl-door")
                            .relative()
                            .child(probe("dl-door"))
                            .size(px(28.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(if dl_active > 0 { rgb(LAGOON).into() } else { p.muted })
                            .hover(|st| st.bg(p.hover).text_color(p.ink))
                            .child(icon("download", 15.))
                            .when(dl_active > 0, |d| {
                                d.child(div().absolute().top(px(3.)).right(px(3.)).size(px(6.)).rounded_full().bg(rgb(LAGOON)))
                            })
                            .tooltip(named("Downloads"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("downloads", w, cx)))
                    })
                    .child({
                        let pw_pending = self.vault_save.is_some();
                        div()
                            .id("pw-door")
                            .relative()
                            .child(probe("pw-door"))
                            .size(px(28.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(if pw_pending { rgb(LAGOON).into() } else { p.muted })
                            .hover(|st| st.bg(p.hover).text_color(p.ink))
                            .child(icon("key", 15.))
                            .when(pw_pending, |d| {
                                d.child(div().absolute().top(px(3.)).right(px(3.)).size(px(6.)).rounded_full().bg(rgb(LAGOON)))
                            })
                            .tooltip(named("Passwords"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("passwords", w, cx)))
                    })
                    .when(self.settings.ai_enabled, |d| {
                        d.child(
                            div()
                                .id("ai-door")
                                .relative()
                                .child(probe("ai-door"))
                                .size(px(28.))
                                .rounded(px(7.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .text_color(if self.ai_dock_open { rgb(LAGOON).into() } else { p.muted })
                                .hover(|st| st.bg(p.hover).text_color(p.ink))
                                .child(icon("sparkles", 15.))
                                .tooltip(named("AI Assistant"))
                                .on_click(cx.listener(|b, _, w, cx| b.open_panel("ai", w, cx))),
                        )
                    })
                    .children(self.ext_buttons(p, cx))
                    .child(
                        div()
                            .id("ext-door")
                            .relative()
                            .child(probe("ext-door"))
                            .size(px(28.))
                            .rounded(px(7.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(p.muted)
                            .hover(|st| st.bg(p.hover))
                            .child(icon("puzzle", 15.))
                            .tooltip(named("Extensions"))
                            .on_click(cx.listener(|b, _, w, cx| b.open_panel("extensions", w, cx))),
                    ),
            )
            .into_any_element()
    }

    /// The address of the tab in front, typed over in the tab itself.
    fn address_editor(&self, p: &Pal) -> AnyElement {
        div()
            .flex_1()
            .min_w_0()
            .relative()
            .child(probe("tab-address"))
            // A box under the text says it can be typed in; the text stays where the title was.
            .ml(px(-5.))
            .px(px(5.))
            .rounded(px(5.))
            .bg(p.ground)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(Input::new(&self.edit).appearance(false).small().px_0().text_size(px(13.)))
            .into_any_element()
    }

    /// One tab's row: its mark, its title, and × on hover; dragged to move it.
    fn row(&self, t: &Tab, live: bool, group: Option<&Group>, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        let id = t.id;
        // The buttons are drawn only where they show, so that a title has the whole row until then.
        let over = self.row_over == Some(id);
        let name: SharedString = t.name().into();
        let pal = *p;
        let bar = group.filter(|g| g.colour != 0).map(|g| rgb(GROUP_COLOURS[g.colour].0));
        div()
            .id(("tab", id))
            .on_hover(cx.listener(move |b, on: &bool, _, cx| {
                if *on || b.row_over == Some(id) {
                    b.row_over = on.then_some(id);
                    cx.notify();
                }
            }))
            .relative()
            .child(probe(format!("row {} {}", address::bare(&t.url), t.title)))
            .h(px(28.))
            .mx(px(10.))
            .pl(px(if group.is_some() { 19. } else { 11. }))
            .pr(px(7.))
            .rounded(px(9.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            // Of a split's tabs, all on screen, the one in use is the darker.
            .when(live, |d| d.bg(if id == self.active() { p.wash } else { p.hover }).overflow_hidden())
            .when(!live, |d| d.hover(|st| st.bg(p.hover)))
            // How far down its page you are: a faint fill of ink from the left, under the row's text.
            .when(live && self.settings.shows_reading && t.read > 0., |d| {
                d.child(div().absolute().top_0().bottom_0().left_0().w(relative(t.read.min(1.))).bg(Hsla { a: 0.055, ..p.ink }))
            })
            .when_some(bar, |d, c| d.child(div().absolute().left(px(6.)).top(px(7.)).bottom(px(7.)).w(px(3.)).rounded_full().bg(c)))
            .child(if crate::browser::own_page(&t.url) {
                let ic = if t.url == crate::browser::SETTINGS_URL { "settings" } else if t.url == crate::browser::PASSWORDS_URL { "key" } else { "download" };
                div().size(px(16.)).flex().items_center().justify_center().text_color(p.muted).child(icon(ic, 15.)).into_any_element()
            } else {
                mark(t.icon.clone(), &address::letter(&t.title, &t.url), 16., p, live)
            })
            .child(if self.editing == Some(id) {
                self.address_editor(p)
            } else {
                div().flex_1().min_w_0().truncate().when(t.private, |d| d.italic()).child(t.name()).into_any_element()
            })
            .when(self.cur().split_of(id).is_some(), |d| d.child(div().flex_none().text_color(p.muted).child(icon("split", 12.))))
            // What a right-click does, in sight: beside the page in front, and the menu. Shown on hover; the menu also on the open tab.
            .when(over && !live && !t.pinned && t.url != crate::browser::SETTINGS_URL && self.cur().split_of(id).is_none(), |d| {
                d.child(
                    div()
                        .id(("beside", id))
                        .child(probe(format!("beside {} {}", address::bare(&t.url), t.title)))
                        .size(px(18.))
                        .rounded(px(5.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(p.muted)
                        .hover(|st| st.bg(p.faint))
                        .tooltip(named("Show Beside This Page"))
                        .child(icon("split", 12.))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |b, _, w, cx| {
                            let front = b.active();
                            b.merge(id, front, w, cx)
                        })),
                )
            })
            .when(over || live, |d| d.child(
                div()
                    .id(("more", id))
                    .child(probe(format!("more {} {}", address::bare(&t.url), t.title)))
                    .size(px(18.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.muted)
                    .hover(|st| st.bg(p.faint))
                    .tooltip(named("More options"))
                    .child(icon("more", 12.))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        b.menu = Some((MenuFor::Tab(id), ev.position));
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id(("x", id))
                    .relative()
                    .child(probe(format!("close {} {}", address::bare(&t.url), t.title)))
                    .size(px(18.))
                    .rounded(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.muted)
                    .hover(|st| st.bg(p.faint))
                    .child(icon("close", 9.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |b, _, w, cx| b.close(id, w, cx))),
            ))
            .on_drag(Dragged(id), move |_, at, _, cx| cx.new(|_| DragChip(name.clone(), pal, at)))
            .when(cx.has_active_drag(), |d| d.children(self.drop_zones(id, false, p, cx)))
            .on_click(cx.listener(move |b, _, w, cx| b.tab_clicked(id, w, cx)))
            .on_mouse_down(MouseButton::Middle, cx.listener(move |b, _, w, cx| b.close(id, w, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                b.menu = Some((MenuFor::Tab(id), ev.position));
                cx.notify();
            }))
            .into_any_element()
    }

    /// A group's heading: its chevron, colour and name; a click folds it, a tab let go here joins it.
    fn heading(&self, g: &Group, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        let gid = g.id;
        let pal = *p;
        let renaming = self.renaming == Some(gid);
        div()
            .id(("group", gid))
            .h(px(26.))
            .mx(px(10.))
            .px(px(8.))
            .rounded(px(9.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(7.))
            .text_size(px(12.))
            .text_color(p.muted)
            .font_weight(FontWeight::MEDIUM)
            .hover(|st| st.bg(p.hover))
            .child(icon(if g.collapsed { "right" } else { "down" }, 10.))
            .child(div().size(px(8.)).rounded_full().bg(rgb(GROUP_COLOURS[g.colour].0)))
            .when(renaming, |d| {
                d.child(div().flex_1().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).child(Input::new(&self.rename).appearance(false).small()))
            })
            .when(!renaming, |d| d.child(div().flex_1().min_w_0().truncate().child(g.name.clone())))
            .drag_over::<Dragged>(move |st, _, _, _| st.bg(pal.wash))
            .on_drop(cx.listener(move |b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Heading(gid), cx)))
            .on_click(cx.listener(move |b, _, _, cx| {
                if b.renaming != Some(gid) {
                    b.toggle_group(gid, cx)
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                b.menu = Some((MenuFor::Group(gid), ev.position));
                cx.notify();
            }))
            .into_any_element()
    }

    /// Back, forward and reload: three doors beside the lights (Search's helm).
    fn helm(&self, p: &Pal, small: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let side_sz = if small { 24. } else { 26. };
        [("back", "Back", keys::Cmd::Back), ("forward", "Forward", keys::Cmd::Forward), ("reload", "Reload", keys::Cmd::Reload)]
            .into_iter()
            .map(|(name, says, cmd)| {
                div()
                    .id(name)
                    .size(px(side_sz))
                    .flex_none()
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.muted)
                    .hover(|st| st.bg(p.hover).text_color(p.ink))
                    .child(icon(name, if small { 15. } else { 16. }))
                    .tooltip(named(says))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |b, _, w, cx| {
                        b.run(cmd, w, cx);
                    }))
                    .into_any_element()
            })
            .collect()
    }

    /// The window's three lights, in a band that moves the window; `helm` adds back,
    /// forward, reload and the sidebar toggle after them, as the column has them.
    fn lights(&self, height: Pixels, helm: Option<&Pal>, cx: &mut Context<Self>) -> impl IntoElement {
        let has_helm = helm.is_some();
        let doors = helm
            .map(|p| {
                let mut d = self.helm(p, true, cx);
                let floating = self.settings.folded || self.settings.side_hides;
                let right = self.settings.side_position == "right";
                let tip = if floating { "Keep sidebar open" } else { "Collapse sidebar" };
                d.push(
                    div()
                        .id("side-toggle")
                        .relative()
                        .child(probe("side-toggle"))
                        .size(px(24.))
                        .flex_none()
                        .rounded(px(7.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(floating, |st| st.bg(p.wash).text_color(p.ink))
                        .when(!floating, |st| st.text_color(p.muted))
                        .hover(|st| st.bg(p.hover).text_color(p.ink))
                        .child(icon(if right { "sidebar-right" } else { "sidebar" }, 15.))
                        .tooltip(named(tip))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|b, _, _, cx| b.toggle_sidebar_button(cx)))
                        .into_any_element(),
                );
                d
            })
            .unwrap_or_default();
        div()
            .id("lights")
            .h(height)
            .flex_none()
            .flex()
            .items_center()
            .px(px(if has_helm { 10. } else { 16. }))
            .gap(px(if has_helm { 6. } else { 8. }))
            .on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, _| {
                if ev.click_count == 2 {
                    window.zoom_window()
                } else {
                    window.start_window_move()
                }
            })
            .children(LIGHTS.iter().filter(|_| !keys::MAC).map(|(colour, what)| {
                let what = *what;
                div()
                    .id(what)
                    .size(px(12.))
                    .rounded_full()
                    .bg(rgb(*colour))
                    .hover(|st| st.opacity(0.8))
                    .tooltip(named(match what { "close" => "Close", "min" => "Minimize", _ => "Zoom" }))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |b, _, window, cx| {
                        cx.stop_propagation();
                        match what {
                            "close" => b.quit(cx),
                            "min" => window.minimize_window(),
                            _ => window.zoom_window(),
                        }
                    }))
            }))
            .when(!doors.is_empty(), |d| {
                // The Mac draws its own lights here; the doors keep clear of them either way.
                d.child(div().flex().items_center().gap(px(2.)).ml(px(if keys::MAC { 64. } else { 6. })).children(doors))
            })
    }

    // ---- tabs across the top ----

    fn strip(&self, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown();
        let glass = self.glassy;
        let ground = if self.wall_behind() { self.chrome_ground(p, false).0 } else { p.frame };
        let p = &if glass { on_glass(*p, self.dark()) } else { *p };
        let pal = *p;
        let tabs: Vec<_> = self.order().into_iter().filter_map(|id| self.tab(id)).collect();
        div()
            .id("strip")
            .h(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .pr(px(8.))
            .gap(px(2.))
            .relative()
            .when(!glass, |d| d.bg(ground))
            .border_b_1()
            .border_color(p.hairline)
            .on_drop(cx.listener(|b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::End, cx)))
            .child(self.lights(px(40.), None, cx))
            .children(tabs.iter().map(|t| {
                let (id, live, pinned) = (t.id, shown.contains(&t.id), t.pinned);
                let name: SharedString = t.name().into();
                let bar = self.cur().group(t.group).filter(|g| g.colour != 0).map(|g| rgb(GROUP_COLOURS[g.colour].0));
                div()
                    .id(("chip", id))
                    .h(px(28.))
                    .when(!t.pinned, |d| d.w(px(186.)))
                    .when_some(bar, |d, c| d.border_b_2().border_color(c))
                    .on_drag(Dragged(id), move |_, at, _, cx| cx.new(|_| DragChip(name.clone(), pal, at)))
                    .relative()
                    .when(pinned, |d| {
                        d.drag_over::<Dragged>(move |st, _, _, _| st.border_l_2().border_color(pal.muted))
                            .on_drop(cx.listener(move |b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Before(id), cx)))
                    })
                    .when(!pinned && cx.has_active_drag(), |d| d.children(self.drop_zones(id, true, p, cx)))
                    .px(px(10.))
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .when(live, |d| d.bg(p.ground).relative().overflow_hidden())
                    .when(!live, |d| d.hover(|st| st.bg(p.hover)))
                    .when(live && self.settings.shows_reading && t.read > 0., |d| {
                        d.child(div().absolute().top_0().bottom_0().left_0().w(relative(t.read.min(1.))).bg(Hsla { a: 0.055, ..p.ink }))
                    })
                    .child(mark(t.icon.clone(), &address::letter(&t.title, &t.url), 16., p, live))
                    .when(!t.pinned, |d| d.child(if self.editing == Some(id) { self.address_editor(p) } else { div().flex_1().min_w_0().truncate().child(t.name()).into_any_element() }))
                    .on_click(cx.listener(move |b, _, w, cx| if pinned { b.select(id, w, cx) } else { b.tab_clicked(id, w, cx) }))
                    .on_mouse_down(MouseButton::Middle, cx.listener(move |b, _, w, cx| b.close(id, w, cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |b, ev: &MouseDownEvent, _, cx| {
                        b.menu = Some((MenuFor::Tab(id), ev.position));
                        cx.notify();
                    }))
            }))
            .children(self.ext_buttons(p, cx))
            .child(
                div()
                    .id("plus")
                    .size(px(28.))
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(p.muted)
                    .hover(|st| st.bg(p.hover))
                    .child(icon("plus", 13.))
                    .tooltip(named("New tab"))
                    .on_click(cx.listener(|b, _, w, cx| b.new_tab_and_field(false, w, cx))),
            )
            .child(div().id("strip-rest").flex_1().h_full().on_mouse_down(MouseButton::Left, |ev: &MouseDownEvent, window, _| {
                if ev.click_count == 2 {
                    window.zoom_window()
                } else {
                    window.start_window_move()
                }
            }))
            .children(self.helm(p, false, cx))
            // With the tabs across the top there is no column, and these are in its foot.
            .children([("bookmark", "Bookmarks", "bookmarks", "top-bookmarks"), ("download", "Downloads", "downloads", "top-downloads"), ("key", "Passwords", "passwords", "top-passwords"), ("puzzle", "Extensions", "extensions", "top-extensions"), ("settings", "Settings", "settings", "top-settings")].map(|(g, label, panel, id)| panel_door(id, g, label, panel, 26., p, cx)))
    }

    // ---- the page and what lies over it ----

    fn stage(&self, p: &Pal, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.cur();
        let split = s.split();
        let gap = if split.is_none() { 0. } else if self.carded() { 8. } else { 5. };
        let panes: Vec<AnyElement> = self.shown().into_iter().enumerate().map(|(i, id)| self.pane(id, i, split, gap, p, cx)).collect();
        let lines: Vec<AnyElement> = split.map_or(vec![], |sp| self.split_lines(sp, gap, p, cx));
        // What floats over a page stands over the one in use.
        let here = split.map_or((0., 0., 1., 1.), |sp| sp.place(sp.tabs.iter().position(|t| *t == s.active).unwrap_or(0)));
        let over = |at: (f32, f32, f32, f32)| div().absolute().left(relative(at.0)).top(relative(at.1)).w(relative(at.2)).h(relative(at.3));
        let stage_at = self.stage_at.clone();
        let peek = self.peek.as_ref().and_then(|pk| pk.tab.view.clone());
        div()
            .id("stage")
            .flex_1()
            .min_h_0()
            .w_full()
            .relative()
            .child(canvas(move |b, _, _| stage_at.set(b), |_, _, _, _| {}).absolute().top_0().left_0().size_full())
            .children(panes)
            .children(lines)
            // The peek's page lies over this one's (a native page over a native page);
            // its bar is an overlay, drawn above both.
            .when_some(peek, |d, v| {
                d.child(div().absolute().top(px(52.)).left(px(28.)).right(px(28.)).bottom(px(28.)).child(v))
                    .child(deferred(self.peek_bar(p, cx)).with_priority(1))
            })
            .when_some(self.exts.popup.as_ref().map(|pp| (pp.view.clone(), pp.size, pp.ext.clone())), |d, (v, (w, h), id)| {
                // An extension's popup, as Chrome draws one: the page alone, beside the button
                // that opened it, on a hairline and a soft shadow. Esc, the button again or a
                // press anywhere else puts it away.
                let right = self.settings.layout == "top" || self.settings.side_position == "right";
                let top = self.settings.layout == "top";
                let place = |d: Div| {
                    let d = if right { d.right(px(10.)) } else { d.left(px(10.)) };
                    if top { d.top(px(10.)) } else { d.bottom(px(10.)) }
                };
                let _ = id;
                let frame = place(div().absolute().w(px(w + 2.)).h(px(h + 2.)))
                    .p(px(1.))
                    .rounded(px(8.))
                    .bg(p.hairline)
                    .shadow(vec![BoxShadow {
                        color: hsla(0., 0., 0., 0.22),
                        offset: point(px(0.), px(8.)),
                        blur_radius: px(28.),
                        spread_radius: px(0.),
                        inset: false,
                    }])
                    .child(v);
                d.child(frame)
            })
            .when(self.field_open, |d| d.child(deferred(over(here).child(self.field_card(p, cx))).with_priority(1)))
            .when(self.panel.is_some(), |d| d.child(deferred(self.panel_card(p, window, cx)).with_priority(1)))
            .when(self.find_open, |d| d.child(deferred(over(here).child(self.find_bar(p, cx))).with_priority(1)))
            .when(self.offer.is_some(), |d| d.child(deferred(self.offer_bar(p, cx)).with_priority(2)))
            .when_some(self.passkey_card(p, cx), |d, c| d.child(deferred(c).with_priority(2)))
            .when(self.menu.is_some(), |d| d.child(deferred(self.menu_card(p, cx)).with_priority(3)))
    }

    /// One page of the stage, a card of its own when pages are cards: its edge and its shadow.
    /// In a split the one in use has a lagoon edge.
    fn pane(&self, id: u64, i: usize, split: Option<&Split>, gap: f32, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        let (x, y, w, h) = split.map_or((0., 0., 1., 1.), |s| s.place(i));
        let (carded, dark) = (self.carded(), self.dark());
        let ink = |a| if dark { hsla(0., 0., 1., a) } else { hsla(0., 0., 0., a) };
        // Lagoon for the one in use: grey would be lost on a light page in dark mode.
        let edge = if split.is_some() && id == self.active() { rgb(LAGOON).into() } else { ink(0.14) };
        // Behind a page, its own ground, so nothing else flashes before it draws.
        let own = self.tab(id).filter(|t| t.view.is_some()).and_then(|t| t.bg).map_or(p.ground, Hsla::from);
        let half = px(gap / 2.);
        div()
            .absolute()
            .left(relative(x))
            .top(relative(y))
            .w(relative(w))
            .h(relative(h))
            .when(x > 0., |d| d.pl(half))
            .when(x + w < 0.999, |d| d.pr(half))
            .when(y > 0., |d| d.pt(half))
            .when(y + h < 0.999, |d| d.pb(half))
            .child(
                div()
                    .id(("pane", id))
                    .relative()
                    .child(probe(format!("pane {}", i + 1)))
                    .size_full()
                    .when(!self.wall_behind(), |d| d.bg(own))
                    .when(carded || split.is_some(), |d| d.border_1().border_color(edge))
                    .when(carded, |d| {
                        d.rounded(px(10.)).shadow(vec![BoxShadow {
                            color: hsla(0., 0., 0., if dark { 0.35 } else { 0.07 }),
                            offset: point(px(0.), px(1.)),
                            blur_radius: px(6.),
                            spread_radius: px(0.),
                            inset: false,
                        }])
                    })
                    .when(split.is_some(), |d| {
                        d.on_mouse_down(MouseButton::Left, cx.listener(move |b, _, w, cx| {
                            if b.active() != id {
                                b.select(id, w, cx);
                            } else if b.blank_in_front() && !b.field_open {
                                b.open_field(Mode::Address, w, cx);
                            }
                        }))
                    })
                    .child(self.half(id, p, cx)),
            )
            .into_any_element()
    }

    /// Between the pages of a split: room to take hold of, with a grip, to share the space out anew.
    fn split_lines(&self, s: &Split, gap: f32, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // The grip is in the middle of the line, or of its first part when the other line crosses it.
        let four = s.tabs.len() == 4;
        let line = |name: &'static str, across: bool| {
            let grip = div().rounded_full().bg(p.faint).group_hover(name, |st| st.bg(p.muted));
            div()
                .id(name)
                .group(name)
                .absolute()
                .child(probe(name))
                .map(|d| if across { d.h(px(gap)).cursor_row_resize() } else { d.w(px(gap)).cursor_col_resize() })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .map(|d| if across { d.h_full().w(relative(if four { s.x } else { 1. })) } else { d.w_full().h(relative(if four { s.y } else { 1. })) })
                        .child(if across { grip.w(px(28.)).h(px(3.)) } else { grip.w(px(3.)).h(px(28.)) }),
                )
        };
        let half = px(-gap / 2.);
        let mut out = vec![line("split-x", false)
            .left(relative(s.x))
            .ml(half)
            .top_0()
            .h_full()
            .on_mouse_down(MouseButton::Left, cx.listener(|b, _, _, cx| { b.dragging = Some("split-x"); cx.notify() }))
            .into_any_element()];
        if s.tabs.len() > 2 {
            let from = if s.tabs.len() == 3 { s.x } else { 0. };
            out.push(
                line("split-y", true)
                    .top(relative(s.y))
                    .mt(half)
                    .left(relative(from))
                    .w(relative(1. - from))
                    .on_mouse_down(MouseButton::Left, cx.listener(|b, _, _, cx| { b.dragging = Some("split-y"); cx.notify() }))
                    .into_any_element(),
            );
        }
        out
    }

    /// While a tab is carried, where it can be let go on another: near an edge it moves there,
    /// on the middle the two are shown together.
    fn drop_zones(&self, id: u64, across: bool, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let pal = *p;
        let name = SharedString::from(format!("merge{id}"));
        let (edge, out) = if across { (px(44.), px(-44.)) } else { (px(8.), px(-8.)) };
        let side = |far: bool| {
            let d = div().id((if far { "after" } else { "before" }, id)).absolute();
            let d = if across { d.top_0().bottom_0().w(edge) } else { d.left_0().right_0().h(edge) };
            match (across, far) {
                (true, false) => d.left_0().drag_over::<Dragged>(move |st, _, _, _| st.border_l_2().border_color(pal.muted)),
                (true, true) => d.right_0().drag_over::<Dragged>(move |st, _, _, _| st.border_r_2().border_color(pal.muted)),
                (false, false) => d.top_0().drag_over::<Dragged>(move |st, _, _, _| st.border_t_2().border_color(pal.muted)),
                (false, true) => d.bottom_0().drag_over::<Dragged>(move |st, _, _, _| st.border_b_2().border_color(pal.muted)),
            }
        };
        let middle = div().id(("merge", id)).group(name.clone()).absolute();
        let middle = if across { middle.top_0().bottom_0().left(edge).right(edge) } else { middle.left_0().right_0().top(edge).bottom(edge) };
        // `group`: GPUI styles a drag over an element only if it has a hitbox, and a group gives it one.
        let mark = div().absolute().rounded(px(9.)).group("mark");
        let mark = if across { mark.top_0().bottom_0().left(out).right(out) } else { mark.left_0().right_0().top(out).bottom(out) };
        vec![
            middle
                .child(mark.group_drag_over::<Dragged>(name, move |st| st.bg(pal.wash).border_2().border_color(pal.muted)))
                .on_drop(cx.listener(move |b, d: &Dragged, w, cx| b.merge(d.0, id, w, cx)))
                .into_any_element(),
            side(false).on_drop(cx.listener(move |b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::Before(id), cx))).into_any_element(),
            side(true).on_drop(cx.listener(move |b, d: &Dragged, _, cx| b.drop_tab(d.0, Drop::After(id), cx))).into_any_element(),
        ]
    }

    /// One tab's half of the stage: its page, or the background (and the Home tiles) when it has none.
    fn half(&self, id: u64, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        if self.tab(id).map_or(false, |t| t.url == crate::browser::SETTINGS_URL) {
            return self.settings_page(p, cx);
        }
        if self.tab(id).map_or(false, |t| t.url == crate::browser::DOWNLOADS_URL) {
            return self.downloads_page(p, cx);
        }
        if self.tab(id).map_or(false, |t| t.url == crate::browser::PASSWORDS_URL) {
            return self.passwords_page(p, cx);
        }
        let floating = self.floating.as_ref().map(|f| f.0) == Some(id);
        match self.view(id) {
            Some(v) if !floating => {
                // The page's own window is cut to the card's inside corners, so the card's edge
                // and what is behind it show round them, on glass too.
                let r = if self.carded() { 9. } else { 0. };
                let handle = self.tab(id).and_then(|t| t.handle.clone());
                div()
                    .relative()
                    .size_full()
                    .child(v)
                    .when_some(handle, |d, h| {
                        d.child(canvas(|_, _, _| {}, move |b, _, w, _| crate::native::round(&h, w, b, r)).absolute().top_0().left_0().size_full())
                    })
                    .into_any_element()
            }
            _ => {
                let blank = self.tab(id).map_or(true, |t| t.url.is_empty());
                let show_prompt = blank && !(self.field_open && id == self.active());
                let ground = if self.wall_behind() { div().size_full() } else { self.wall(p) };
                ground
                    .relative()
                    .when(show_prompt, |d| d.child(self.blank_field_prompt(id, p, cx)))
                    .when(blank && self.settings.tiles, |d| d.child(self.tiles_row(p, cx)))
                    .into_any_element()
            }
        }
    }

    /// The background behind a blank tab: nothing, a colour, a gradient or a picture, at its strength.
    fn wall(&self, p: &Pal) -> Div {
        let v = self.settings.wall_value.trim();
        // On the card it keeps to the card's inside corners; behind the whole window it has none.
        let r = px(if self.carded() && !self.wall_behind() { 9. } else { 0. });
        let base = div().size_full().relative().rounded(r).bg(p.ground);
        let painted = match self.settings.wall.as_str() {
            "colour" => base.bg(colour(v).unwrap_or(p.ground)),
            "gradient" => {
                let (a, b) = gradient(v);
                base.bg(linear_gradient(160., linear_color_stop(rgb(a), 0.), linear_color_stop(rgb(b), 1.)))
            }
            "picture" if !v.is_empty() => {
                base.child(img(std::path::PathBuf::from(v)).absolute().top_0().left_0().size_full().rounded(r).object_fit(ObjectFit::Cover))
            }
            _ => return base,
        };
        let fade = 1. - self.settings.wall_strength.clamp(0., 1.);
        painted.when(fade > 0.01, |d| d.child(div().absolute().top_0().left_0().size_full().rounded(r).bg(Hsla { a: fade, ..p.ground })))
    }

    /// The Home tiles under where the field sits: open, × to hide, drag onto another to move, + to add.
    fn tiles_row(&self, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = *p;
        let chip = |id: ElementId| {
            div()
                .id(id)
                .h(px(28.))
                .px(px(10.))
                .rounded_full()
                .flex()
                .items_center()
                .gap(px(6.))
                .bg(pal.ground)
                .border_1()
                .border_color(pal.hairline)
                .text_size(px(12.))
                .text_color(pal.muted)
        };
        let tiles: Vec<AnyElement> = self
            .tiles()
            .into_iter()
            .enumerate()
            .map(|(i, b)| {
                let (url, gone, here) = (b.url.clone(), b.url.clone(), b.url.clone());
                let name = if b.title.trim().is_empty() { address::bare(&b.url) } else { b.title.trim().to_string() };
                let favicon = self.tabs_all().find(|t| address::host(&t.url) == address::host(&b.url)).and_then(|t| t.icon.clone());
                let hover = SharedString::from(format!("tile{i}"));
                let label: SharedString = name.clone().into();
                chip(("tile", i).into())
                    .group(hover.clone())
                    .hover(|st| st.text_color(pal.ink))
                    .child(mark(favicon, &address::letter(&name, &b.url), 14., p, false))
                    .child(div().max_w(px(140.)).truncate().child(name))
                    .child(
                        div()
                            .id(("tile-x", i))
                            .text_color(transparent_black())
                            .group_hover(hover, |st| st.text_color(pal.muted))
                            .hover(|st| st.text_color(pal.ink))
                            .child(icon("close", 8.))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |b, _, _, cx| b.remove_tile(&gone, cx))),
                    )
                    .on_drag(DraggedTile(url.clone()), move |_, at, _, cx| cx.new(|_| DragChip(label.clone(), pal, at)))
                    .drag_over::<DraggedTile>(move |st, _, _, _| st.border_color(pal.muted))
                    .on_drop(cx.listener(move |b, d: &DraggedTile, _, cx| b.move_tile(&d.0, &here, cx)))
                    .on_click(cx.listener(move |b, _, w, cx| {
                        let id = b.active();
                        b.close_field(cx);
                        b.load(id, &url, w, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        let plus = if self.adding_tile {
            chip("tile-add".into()).w(px(220.)).child(Input::new(&self.tile).appearance(false).small()).into_any_element()
        } else {
            chip("tile-plus".into())
                .hover(|st| st.text_color(pal.ink))
                .child(icon("plus", 11.))
                .tooltip(named("Add a site"))
                .on_click(cx.listener(|b, _, w, cx| {
                    b.close_field(cx);
                    b.adding_tile = true;
                    b.tile.update(cx, |s, cx| s.focus(w, cx));
                    // The entry keeps the keys: the browser doesn't take them back next frame.
                    b.refocus = false;
                    cx.notify();
                }))
                .into_any_element()
        };
        div().absolute().top(px(170.)).left_0().right_0().px(px(16.)).flex().justify_center().child(
            div().w(px(560.)).max_w_full().flex().flex_wrap().justify_center().gap(px(6.)).children(tiles).child(plus),
        )
    }

    /// The bar over a peek: the page's host, Open as Tab, and ×.
    fn peek_bar(&self, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let host = self.peek.as_ref().map(|pk| address::host(&pk.tab.url)).unwrap_or_default();
        div()
            .absolute()
            .top(px(12.))
            .left(px(28.))
            .right(px(28.))
            .h(px(40.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(6.))
            .bg(p.ground)
            .border_1()
            .border_color(p.hairline)
            .rounded_t(px(12.))
            .child(div().flex_1().truncate().text_color(p.muted).child(host.trim_start_matches("www.").to_string()))
            .child(button("peek-keep", "Open as Tab", p, cx, |b, w, cx| b.keep_peek(w, cx)))
            .child(glyph("peek-x", "close", p, cx, |b, _, cx| b.close_peek(cx)))
    }

    fn card(&self, p: &Pal) -> Div {
        div()
            .bg(p.ground)
            .text_color(p.ink)
            .border_1()
            .border_color(p.hairline)
            .rounded(px(12.))
            .child(corners(12.))
            .p(px(8.))
            .shadow(vec![BoxShadow {
                color: p.shadow,
                offset: point(px(0.), px(6.)),
                blur_radius: px(20.),
                spread_radius: px(0.),
                inset: false,
            }])
    }

    fn blank_field_prompt(&self, id: u64, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .top(px(96.))
            .flex()
            .justify_center()
            .px(px(16.))
            .left_0()
            .right_0()
            .child(
                self.card(p)
                    .id(("blank-field", id))
                    .w(px(560.))
                    .max_w_full()
                    .cursor_text()
                    .hover(|st| st.border_color(p.muted))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |b, _, w, cx| {
                        cx.stop_propagation();
                        b.select(id, w, cx);
                        if !b.field_open {
                            b.open_field(Mode::Address, w, cx);
                        }
                    }))
                    .child(
                        div()
                            .h(px(40.))
                            .px(px(12.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.))
                            .text_size(px(17.))
                            .text_color(p.muted)
                            .child(div().flex_1().min_w_0().truncate().child(tr("Search or enter address").to_string()))
                            .child(div().flex_none().child(icon("search", 15.))),
                    ),
            )
    }

    fn field_card(&self, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let url = self.tab(self.active()).map(|t| t.url.clone()).unwrap_or_default();
        let on_page = self.mode == Mode::Address && !url.is_empty() && self.typed == address::editable(&url);
        let engine = address::engine_name(&self.settings.engine, &self.settings.custom_engine);
        let words = self.typed.trim().to_string();
        div()
            .absolute()
            .top(px(96.))
            .flex()
            .justify_center()
            .px(px(16.))
            .left_0()
            .right_0()
            .child(
            self.card(p)
                .id("field")
                .relative()
                .child(probe("field"))
                .w(px(560.))
                .max_w_full()
                .flex()
                .flex_col()
                .gap(px(2.))
                .on_mouse_down_out(cx.listener(|b, _, _, cx| b.close_field(cx)))
                .child(div().h(px(40.)).px(px(4.)).flex().items_center().text_size(px(17.)).child(Input::new(&self.field).appearance(false)))
                .when(on_page, |d| d.child(self.site(p, &url, cx)))
                .children(self.hits.iter().enumerate().map(|(i, h)| {
                    let sub = match h.kind {
                        Kind::Tab(_) => fill("Open tab · {site}", &[("site", &address::bare(&h.url))]),
                        Kind::Bookmark => fill("Bookmark · {site}", &[("site", &address::bare(&h.url))]),
                        Kind::History => address::bare(&h.url),
                    };
                    let title = if h.title.is_empty() { sub.clone() } else { h.title.clone() };
                    hit_row(i, &title, &sub, self.hit == Some(i), p, cx)
                }))
                .when(self.mode == Mode::Address && !words.is_empty() && !on_page, |d| {
                    let i = self.hits.len();
                    let row = match address::keyword(&self.typed, &self.settings.keywords) {
                        Some((k, _)) => fill("Search {site} for “{words}”", &[("site", &address::keyword_name(&k.template)), ("words", self.typed.split_once(' ').map_or("", |x| x.1).trim())]),
                        None => fill("Search {site} for “{words}”", &[("site", &engine), ("words", &words)]),
                    };
                    d.child(hit_row(i, &row, "", self.hit == Some(i), p, cx))
                }),
        )
    }

    /// The site's switches, under its address.
    fn site(&self, p: &Pal, url: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let host = address::host(url);
        let s = &self.settings;
        let private = self.tab(self.active()).map_or(false, |t| t.private);
        let hidden = self.hidden.get(&host).map_or(0, |h| h.len());
        let marked = self.bookmarks.iter().any(|b| b.url == url);
        let h = host.clone();
        let shield = switch_row("shield", "Block ads and trackers", s.shield && !web::paused(&s.shield_paused, &host), p, cx, move |b, _, cx| {
            let off = !web::paused(&b.settings.shield_paused, &h);
            web::set_site(&mut b.settings.shield_paused, &h, off);
            web::tune_all(b);
            if let Some(h) = b.tab(b.active()).and_then(|t| t.handle.clone()) {
                let _ = h.raw().reload();
            }
            b.save_soon(cx);
        });
        let h = host.clone();
        let dusk = switch_row("dusk", "Darken this site", !web::paused(&s.dusk_off, &host), p, cx, move |b, _, cx| {
            let off = !web::paused(&b.settings.dusk_off, &h);
            web::set_site(&mut b.settings.dusk_off, &h, off);
            web::dusk_all(b);
            b.save_soon(cx);
        });
        let h = host.clone();
        let awake = switch_row("awake", "Keep this site awake", web::paused(&s.awake_sites, &host), p, cx, move |b, _, cx| {
            let on = !web::paused(&b.settings.awake_sites, &h);
            web::set_site(&mut b.settings.awake_sites, &h, on);
            b.save_soon(cx);
        });
        div()
            .px(px(13.)) // under the first letter of the address
            .pb(px(6.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child(format!("{}{}", host.trim_start_matches("www."), if private { format!(" · {}", tr("private tab")) } else { String::new() })),
            )
            .child(shield)
            .when(s.dusk, |d| d.child(dusk))
            .when(s.keep_awake, |d| d.child(awake))
            .child(
                div()
                    .flex()
                    .gap(px(6.))
                    .pt(px(4.))
                    .child(button("mark", if marked { "Bookmarked" } else { "Bookmark" }, p, cx, |b, _, cx| {
                        b.toggle_bookmark(b.active(), cx)
                    }))
                    .child(button("reader", "Reading mode", p, cx, |b, _, cx| {
                        b.close_field(cx);
                        web::read(b, cx);
                    }))
                    .child(button(
                        "hide",
                        &if hidden > 0 { fill("Hidden here: {n}", &[("n", &hidden.to_string())]) } else { "Hide something".into() },
                        p,
                        cx,
                        move |b, w, cx| {
                            b.close_field(cx);
                            if hidden > 0 {
                                b.open_panel("hidden", w, cx)
                            } else {
                                web::pick(b, cx)
                            }
                        },
                    )),
            )
    }

    fn find_bar(&self, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .top(px(10.))
            .right(px(10.))
            .flex()
            .items_center()
            .gap(px(4.))
            .bg(p.ground)
            .border_1()
            .border_color(p.hairline)
            .rounded(px(10.))
            .child(corners(10.))
            .child(probe("find-bar"))
            .px(px(6.))
            .py(px(4.))
            .child(div().w(px(220.)).child(Input::new(&self.find).appearance(false)))
            .child(div().text_size(px(12.)).text_color(p.muted).mx(px(6.)).child(self.find_count.clone()))
            .child(glyph("find-prev", "up", p, cx, |b, _, cx| web::find_step(b, false, cx)))
            .child(glyph("find-next", "down", p, cx, |b, _, cx| web::find_step(b, true, cx)))
            .child(glyph("find-done", "close", p, cx, |b, _, cx| b.close_find(cx)))
    }

    /// A page asks for a passkey: the browser's own card, over the page and out of its reach.
    fn passkey_card(&self, p: &Pal, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let a = self.passkey.as_ref().filter(|_| self.passkey_card_open())?;
        let mut row = div().id("passkey-choices").flex().flex_wrap().justify_end().gap(px(6.)).max_h(px(180.)).overflow_y_scroll();
        for (i, (id, label)) in a.choices.iter().enumerate() {
            let id = id.clone();
            row = row.child(button(("passkey-yes", i), label, p, cx, move |b, w, cx| crate::vault::passkey_yes(b, &id, w, cx)).when(a.busy, |d| d.opacity(0.5)));
        }
        let no = if a.choices.is_empty() { "Close" } else { "Not now" };
        // The system's own passkeys, where the engine has any: WebKitGTK has none.
        if !cfg!(target_os = "linux") {
            row = row.child(button("passkey-ext", "Use external", p, cx, |b, _, cx| crate::vault::passkey_fallback(b, cx)));
        }
        row = row.child(button("passkey-no", no, p, cx, |b, _, cx| crate::vault::passkey_decline(b, cx)));
        Some(
            div().absolute().bottom(px(if self.offer.is_some() { 64. } else { 12. })).left_0().right_0().flex().justify_center().child(
                div()
                    .relative()
                    .child(probe("passkey"))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .w(px(400.))
                    .max_w(relative(0.94))
                    .bg(p.ground)
                    .border_1()
                    .border_color(p.hairline)
                    .rounded(px(10.))
                    .child(corners(10.))
                    .px(px(14.))
                    .py(px(12.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().flex().gap(px(8.)).child(div().flex_none().pt(px(2.)).text_color(p.muted).child(icon("key", 16.))).child(div().flex_1().min_w_0().child(a.text.clone())))
                    .when(a.password, |d| d.child(
                        div().relative().h(px(32.)).px(px(8.)).rounded(px(8.)).border_1().border_color(p.faint).flex().items_center().child(probe("passkey-password")).child(Input::new(&a.input).appearance(false).small()),
                    ))
                    .when(!a.say.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(p.muted).child(a.say.clone())))
                    .child(row),
            ),
        )
    }

    fn offer_bar(&self, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        let offer = self.offer.as_ref().unwrap();
        let yes = offer.yes.clone();
        div().absolute().bottom(px(12.)).left_0().right_0().flex().justify_center().child(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .bg(p.ground)
                .border_1()
                .border_color(p.hairline)
                .rounded(px(10.))
                .child(corners(10.))
                .px(px(12.))
                .py(px(8.))
                .child(offer.text.clone())
                .when_some(yes, |d, (label, act)| {
                    // Undo is for something already done, which goes by itself: no "Not now" beside it.
                    let undo = label == "Undo";
                    d.child(button("offer-yes", &label, p, cx, move |b, w, cx| {
                        b.offer = None;
                        act(b, w, cx);
                        cx.notify();
                    }))
                    .when(!undo, |d| {
                        d.child(button("offer-no", "Not now", p, cx, |b, _, cx| {
                            b.offer = None;
                            cx.notify();
                        }))
                    })
                }),
        )
    }

    fn menu_card(&self, p: &Pal, cx: &mut Context<Self>) -> impl IntoElement {
        type Act = Rc<dyn Fn(&mut Browser, &mut Window, &mut Context<Browser>)>;
        let (what, at) = self.menu.unwrap();
        let act = |f: Act| f;
        let mut items: Vec<(String, Act)> = vec![];
        let mut colours: Option<(u64, usize)> = None;
        match what {
            MenuFor::Tab(id) => {
                let Some(t) = self.tab(id) else { return div().into_any_element() };
                let (pinned, grouped, private, web) = (t.pinned, t.group != 0, t.private, t.url.starts_with("http"));
                let translated = t.original.is_some();
                let url = t.url.clone();
                let title = t.title.clone();
                let settings = url == crate::browser::SETTINGS_URL;
                items.push((if pinned { "Unpin" } else { "Pin" }.into(), act(Rc::new(move |b, _, cx| b.toggle_pin(id, cx)))));
                if grouped {
                    items.push(("Remove from Group".into(), act(Rc::new(move |b, _, cx| b.remove_from_group(id, cx)))));
                } else if !pinned && !private {
                    items.push(("Add to New Group".into(), act(Rc::new(move |b, w, cx| b.add_to_new_group(id, w, cx)))));
                }
                if translated {
                    items.push(("Show Original".into(), act(Rc::new(move |b, w, cx| b.translate(id, w, cx)))));
                } else if web {
                    items.push(("Translate Page (Google)".into(), act(Rc::new(move |b, w, cx| b.translate(id, w, cx)))));
                }
                if web && !private && !self.tiles().iter().any(|b| b.url == url) {
                    items.push(("Add to Home Tiles".into(), act(Rc::new(move |b, _, cx| b.add_tile(&url, &title, cx)))));
                }
                // The mouse isn't the only way into a split and out of it.
                let front = self.active();
                if self.cur().split_of(id).is_some() {
                    items.push(("Take Out of Split".into(), act(Rc::new(move |b, _, cx| b.take_out(id, cx)))));
                } else if id != front && !pinned && !settings {
                    items.push(("Show Beside This Page".into(), act(Rc::new(move |b, w, cx| b.merge(id, front, w, cx)))));
                }
                items.push(("Duplicate".into(), act(Rc::new(move |b, w, cx| b.duplicate(id, w, cx)))));
                items.push(("Copy Address".into(), act(Rc::new(move |b, _, cx| b.copy_address(id, cx)))));
                items.push(("Bookmark".into(), act(Rc::new(move |b, _, cx| b.toggle_bookmark(id, cx)))));
                if web && crate::web::INSPECTOR {
                    items.push(("Inspect Page".into(), act(Rc::new(move |b, _, _| crate::web::inspect(b, id)))));
                }
                items.push(("Close Other Tabs".into(), act(Rc::new(move |b, w, cx| b.close_others(id, w, cx)))));
                items.push(("Close".into(), act(Rc::new(move |b, w, cx| b.close(id, w, cx)))));
            }
            MenuFor::Group(g) => {
                let Some(group) = self.spaces.iter().find_map(|s| s.group(g)) else { return div().into_any_element() };
                colours = Some((g, group.colour));
                items.push(("New Tab in Group".into(), act(Rc::new(move |b, w, cx| b.new_tab_in_group(g, w, cx)))));
                items.push(("Rename Group".into(), act(Rc::new(move |b, w, cx| b.start_rename(g, w, cx)))));
                let fold = if group.collapsed { "Expand Group" } else { "Collapse Group" };
                items.push((fold.into(), act(Rc::new(move |b, _, cx| b.toggle_group(g, cx)))));
                items.push(("Ungroup Tabs".into(), act(Rc::new(move |b, _, cx| b.ungroup(g, cx)))));
                items.push(("Close Group".into(), act(Rc::new(move |b, w, cx| b.close_group(g, w, cx)))));
            }
        }
        anchored()
            .position(at)
            .snap_to_window()
            .child(
                self.card(p)
                    .id("menu")
                    .w(px(210.))
                    .p(px(4.))
                    .on_mouse_down_out(cx.listener(|b, _, _, cx| {
                        b.menu = None;
                        cx.notify();
                    }))
                    .when_some(colours, |d, (g, now)| {
                        // Colour…: Search's six, the first being none.
                        d.child(div().flex().gap(px(6.)).px(px(10.)).py(px(6.)).children(GROUP_COLOURS.iter().enumerate().map(|(i, (c, name))| {
                            div()
                                .size(px(16.))
                                .rounded_full()
                                .bg(rgb(*c))
                                .when(i == now, |d| d.border_2().border_color(p.ink))
                                .hover(|st| st.opacity(0.8))
                                .id(SharedString::from(*name))
                                .on_click(cx.listener(move |b, _, _, cx| {
                                    b.menu = None;
                                    b.colour_group(g, i, cx);
                                }))
                        })))
                    })
                    .children(items.into_iter().enumerate().map(|(i, (label, act))| {
                        div()
                            .id(("menu-item", i))
                            .px(px(10.))
                            .py(px(5.))
                            .rounded(px(7.))
                            .hover(|st| st.bg(p.wash))
                            .child(tr(&label).to_string())
                            .on_click(cx.listener(move |b, _, w, cx| {
                                b.menu = None;
                                act(b, w, cx);
                                cx.notify();
                            }))
                    })),
            )
            .into_any_element()
    }

    // ---- the panels ----

    fn panel_card(&self, p: &Pal, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let which = self.panel.clone().unwrap_or_default();
        let q = self.query.read(cx).value().to_string();
        let host = self.tab(self.active()).map(|t| address::host(&t.url)).unwrap_or_default();
        let title = match which.as_str() {
            "history" => "History".to_string(),
            "bookmarks" => "Bookmarks".into(),
            "passwords" => "Passwords".into(),
            "ai" => "AI Assistant".into(),
            "hidden" => fill("Hidden on {site}", &[("site", host.trim_start_matches("www."))]),
            "extensions" => "Extensions".into(),
            _ => "Settings".into(),
        };
        let body: Vec<AnyElement> = match which.as_str() {
            "history" => self.history_rows(&q, p, cx),
            "bookmarks" => self.bookmark_rows(&q, p, cx),
            "passwords" => self.password_rows(&q, p, cx),
            "ai" => self.ai_panel_rows(p, cx),
            "hidden" => self.hidden_rows(&q, &host, p, cx),
            "extensions" => self.extension_rows(p, cx),
            _ => vec![],
        };
        let searchable = which != "settings" && which != "extensions" && which != "ai";
        // In a small window the card gives way, so its foot stays on the page.
        div().absolute().top(px(64.)).left_0().right_0().bottom(px(16.)).px(px(16.)).flex().justify_center().items_start().child(
            self.card(p)
                .id("panel")
                .w(px(620.))
                .min_w_0()
                .h(px(520.))
                .max_h_full()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .px(px(10.))
                        .py(px(4.))
                        .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(tr(&title).to_string()))
                        .when(which == "ai", |d| {
                            d.child(
                                div()
                                    .id("ai-dock-btn")
                                    .size(px(24.))
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_color(p.muted)
                                    .hover(|st| st.bg(p.hover).text_color(p.ink))
                                    .tooltip(named("Dock to side"))
                                    .child(icon("sidebar-right", 14.))
                                    .on_click(cx.listener(|b, _, w, cx| b.toggle_ai_dock_mode(w, cx))),
                            )
                        })
                        .child(glyph("panel-x", "close", p, cx, |b, w, cx| {
                            b.close_panel(cx);
                            if b.blank_in_front() {
                                b.open_field(Mode::Address, w, cx);
                            }
                        })),
                )
                .when(searchable, |d| {
                    d.child(div().px(px(4.)).h(px(34.)).flex().items_center().child(Input::new(&self.query).appearance(false)))
                })
                .child(div().id("panel-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().children(body))
                .children(self.panel_foot(&which, &host, p, cx)),
        )
    }

    fn panel_foot(&self, which: &str, host: &str, p: &Pal, cx: &mut Context<Self>) -> Option<AnyElement> {
        match which {
            "history" => Some(
                div()
                    .flex()
                    .p(px(6.))
                    .child(button("clear-history", "Clear History", p, cx, |b, _, cx| {
                        b.history.clear();
                        b.closed.clear();
                        b.save_now();
                        b.close_panel(cx);
                        b.note("History cleared", cx);
                    }))
                    .into_any_element(),
            ),
            "bookmarks" => Some(
                div()
                    .flex()
                    .gap(px(6.))
                    .p(px(6.))
                    .flex_wrap()
                    .children(self.marks_buttons(p, cx))
                    .into_any_element(),
            ),
            "hidden" => {
                let h = host.to_string();
                Some(
                    div()
                        .flex()
                        .p(px(6.))
                        .child(button("show-all", "Show Everything Here", p, cx, move |b, _, cx| {
                            web::show_hidden(b, &h, None, cx);
                            b.close_panel(cx);
                        }))
                        .into_any_element(),
                )
            }
            "extensions" => {
                let input = |key: &str| self.inputs.iter().find(|(k, _)| k == key).map(|(_, i)| i.clone());
                let (Some(store), Some(folder)) = (input("ext_store"), input("ext_folder")) else { return None };
                let busy = !self.exts.busy.is_empty();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .p(px(6.))
                        .child(
                            div()
                                .flex()
                                .gap(px(6.))
                                .items_center()
                                .child(div().flex_1().child(Input::new(&store)))
                                .child(button("ext-add", if busy { "Adding…" } else { "Add" }, p, cx, |b, _, cx| {
                                    let typed = b.inputs.iter().find(|(k, _)| k == "ext_store").map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                                    crate::ext::add_from_store(b, &typed, cx);
                                })),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.))
                                .items_center()
                                .child(div().flex_1().child(Input::new(&folder)))
                                .child(button("ext-load", "Load", p, cx, |b, w, cx| {
                                    let typed = b.inputs.iter().find(|(k, _)| k == "ext_folder").map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                                    crate::ext::add_folder(b, &typed, w, cx);
                                })),
                        )
                        .into_any_element(),
                )
            }
            "passwords" => {
                let is_bw = crate::vault::keeper(&self.settings) == crate::vault::Keeper::Bitwarden;
                let bw = antarjala_core::bitwarden::status();
                let unlocked = if is_bw { bw.unlocked } else { crate::vault::open_now(cx, |_, _| {}) };
                let health = if is_bw { bw.health } else { antarjala_core::vault::health_report() };
                let breached = self.vault_hibp_results.values().filter(|&&c| c > 0).count();
                let mut bar = div().flex().flex_wrap().items_center().gap(px(6.)).mb(px(4.));
                bar = bar.child(icon_button("pw-gen", "key", "Generate", p, cx, |b, _, cx| {
                    let pw = antarjala_core::crypto::generate_password(20, true, true, true, true);
                    crate::vault::copy_secret(b, pw, cx);
                }));
                bar = bar.child(icon_button("pw-gen-words", "key", "Passphrase", p, cx, |b, _, cx| crate::vault::copy_secret(b, antarjala_core::crypto::generate_passphrase(6), cx)));
                if unlocked {
                    let label = if self.vault_hibp_busy { "Checking…" } else { "Check breaches (HIBP)" };
                    bar = bar.child(icon_button("pw-hibp", "shield-alert", label, p, cx, |b, _, cx| b.check_vault_breaches(cx)));
                }
                if is_bw && bw.connected {
                    bar = bar.child(icon_button("pw-sync", "reload", "Sync", p, cx, |b, _, cx| crate::vault::bw_sync(b, cx)));
                }
                bar = bar.child(icon_button("pw-lock", "lock", "Lock", p, cx, |b, _, cx| crate::vault::lock_all(b, cx)));
                let desc = if is_bw {
                    if bw.unlocked {
                        fill("Bitwarden: {email} ({n} logins)", &[("email", &bw.email), ("n", &bw.count.to_string())])
                    } else if bw.connected {
                        fill("Signed in as {email} (locked)", &[("email", &bw.email)])
                    } else {
                        tr("Sign in to Bitwarden or Vaultwarden in Settings › Passwords").to_string()
                    }
                } else if self.settings.password_saving == "ask" {
                    fill("Saved on this device. {app} offers to save a sign-in once the page moves on.", &[])
                } else {
                    fill("Saved on this device. {app} saves a sign-in once the page moves on, with Undo.", &[])
                };
                let mut box_col = div().p(px(8.)).border_t_1().border_color(p.hairline).flex().flex_col().gap(px(5.)).child(bar);
                if unlocked {
                    let mut hrow = div().flex().flex_wrap().items_center().gap(px(8.)).text_size(px(12.)).text_color(p.muted);
                    hrow = hrow
                        .child(fill("{n} logins", &[("n", &health.total.to_string())]))
                        .child(fill("{n} weak", &[("n", &health.weak.to_string())]))
                        .child(fill("{n} reused", &[("n", &health.reused.to_string())]));
                    if self.vault_hibp_checked {
                        if breached > 0 {
                            hrow = hrow.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_color(p.danger)
                                    .child(icon("shield-alert", 13.))
                                    .child(fill("{n} breached", &[("n", &breached.to_string())])),
                            );
                        } else {
                            hrow = hrow.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_color(rgb(LAGOON))
                                    .child(icon("shield-check", 13.))
                                    .child(tr("No breaches found")),
                            );
                        }
                    }
                    box_col = box_col.child(hrow);
                }
                if !self.vault_hibp_error.is_empty() {
                    box_col = box_col.child(div().text_size(px(12.)).text_color(p.danger).child(self.vault_hibp_error.clone()));
                }
                box_col = box_col.child(div().text_size(px(11.5)).text_color(p.muted).child(if unlocked {
                    format!("{desc}  {}", tr("Have I Been Pwned checks only the first 5 characters of a SHA-1 hash."))
                } else {
                    desc
                }));
                Some(box_col.into_any_element())
            }
            _ => None,
        }
    }

    fn ai_panel_rows(&self, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = vec![];
        if !self.settings.ai_enabled {
            rows.push(
                div()
                    .px(px(14.))
                    .py(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(p.muted)
                            .child(tr("Enable AI assistant in Settings › AI & Agent to summarize pages or ask questions.")),
                    )
                    .child(
                        div().flex().child(button("ai-open-settings", "Open AI settings", p, cx, |b, w, cx| {
                            b.settings_section = "ai".into();
                            b.open_panel("settings", w, cx);
                        })),
                    )
                    .into_any_element(),
            );
            return rows;
        }
        let has_output = !self.ai_history.is_empty() || !self.ai_answer.is_empty();
        rows.push(
            div()
                .px(px(10.))
                .py(px(6.))
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .when(self.ai_busy, |d| d.opacity(0.55))
                .child(icon_button("ai-sum", "sparkles", "Summarize page", p, cx, |b, _, cx| b.ai_summarize(cx)))
                .child(icon_button("ai-cmp", "compare", "Compare tabs", p, cx, |b, _, cx| b.ai_compare_tabs(cx)))
                .child(icon_button("ai-tidy", "tidy", "Tidy tabs", p, cx, |b, _, cx| b.ai_tidy_tabs(cx)))
                .when(has_output, |d| {
                    d.child(icon_button("ai-clear", "trash", "Clear chat", p, cx, |b, _, cx| b.ai_clear_chat(cx)))
                })
                .into_any_element(),
        );
        let scope_label = if self.ai_all_tabs { "All open tabs" } else { "This tab" };
        let scope_chip = keyed(div().id("ai-scope"), p)
            .flex_none()
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(9.))
            .py(px(3.))
            .rounded(px(8.))
            .cursor_pointer()
            .border_1()
            .border_color(if self.ai_all_tabs { rgb(LAGOON).into() } else { p.faint })
            .bg(p.wash)
            .text_size(px(12.))
            .text_color(if self.ai_all_tabs { rgb(LAGOON).into() } else { p.muted })
            .hover(|st| st.bg(p.faint))
            .relative()
            .child(probe(format!("button {scope_label}")))
            .child(div().flex_none().child(icon("globe", 13.)))
            .child(tr(scope_label).to_string())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|b, _, _, cx| {
                b.ai_all_tabs = !b.ai_all_tabs;
                cx.notify();
            }));
        rows.push(
            div()
                .px(px(10.))
                .pb(px(8.))
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h(px(34.))
                        .px(px(10.))
                        .rounded(px(8.))
                        .bg(p.hover)
                        .border_1()
                        .border_color(p.faint)
                        .flex()
                        .items_center()
                        .child(Input::new(&self.ai_input).appearance(false).small()),
                )
                .child(scope_chip)
                .child(button("ai-ask", "Ask", p, cx, |b, _, cx| b.ai_ask(cx)))
                .into_any_element(),
        );
        if self.ai_busy {
            rows.push(div().px(px(12.)).py(px(10.)).text_color(p.muted).child(tr("Thinking…")).into_any_element());
        } else if !self.ai_error.is_empty() {
            rows.push(
                div()
                    .px(px(12.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(p.hairline)
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(13.)).text_color(p.danger).child(self.ai_error.clone()))
                    .child(
                        div().flex().child(button("ai-err-settings", "Open AI settings", p, cx, |b, w, cx| {
                            b.settings_section = "ai".into();
                            b.open_panel("settings", w, cx);
                        })),
                    )
                    .into_any_element(),
            );
        } else if !self.ai_history.is_empty() {
            let last_assistant = self.ai_history.iter().rev().find(|t| t.role != "user").map(|t| t.content.clone());
            for turn in &self.ai_history {
                let is_user = turn.role == "user";
                rows.push(
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .border_t_1()
                        .border_color(p.hairline)
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .when(is_user, |d| {
                            d.child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(turn.content.clone()))
                        })
                        .when(!is_user, |d| {
                            d.child(div().text_size(px(13.)).text_color(p.ink).child(turn.content.clone()))
                        })
                        .into_any_element(),
                );
            }
            if let Some(copy_text) = last_assistant {
                rows.push(
                    div()
                        .px(px(12.))
                        .pb(px(10.))
                        .flex()
                        .justify_end()
                        .child(icon_button("ai-copy", "copy", "Copy", p, cx, move |b, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                            b.note("Copied", cx);
                        }))
                        .into_any_element(),
                );
            }
        } else if !self.ai_answer.is_empty() {
            let answer_copy = self.ai_answer.clone();
            rows.push(
                // On the card itself, under a hairline: a box inside the card would be a card in a card.
                div()
                    .px(px(12.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(p.hairline)
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(13.)).text_color(p.ink).child(self.ai_answer.clone()))
                    .child(
                        div().flex().justify_end().child(icon_button("ai-copy", "copy", "Copy", p, cx, move |b, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(answer_copy.clone()));
                            b.note("Copied", cx);
                        })),
                    )
                    .into_any_element(),
            );
        } else {
            rows.push(
                div()
                    .px(px(12.))
                    .py(px(10.))
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child(fill("Provider: {p} ({m})", &[("p", antarjala_core::ai::display_name(&self.settings.ai_provider)), ("m", &self.settings.ai_model)]))
                    .into_any_element(),
            );
        }
        rows
    }

    fn history_rows(&self, q: &str, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.history
            .iter()
            .filter(|v| matches(q, &format!("{} {}", v.title, v.url)))
            .take(300)
            .enumerate()
            .map(|(i, v)| {
                let url = v.url.clone();
                list_row(("h", i), if v.title.is_empty() { &v.url } else { &v.title }, &format!("{} · {}", address::bare(&v.url), ago(v.last)), vec![], p, cx, move |b, w, cx| go_to(b, &url, w, cx))
            })
            .collect()
    }

    fn bookmark_rows(&self, q: &str, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.bookmarks
            .iter()
            .filter(|b| matches(q, &format!("{} {} {}", b.title, b.url, b.folder)))
            .enumerate()
            .map(|(i, bm)| {
                let (url, gone) = (bm.url.clone(), bm.url.clone());
                let sub = if bm.folder.is_empty() { address::bare(&bm.url) } else { format!("{} · {}", bm.folder, address::bare(&bm.url)) };
                let del = button(("del-b", i), "Delete", p, cx, move |b, _, cx| {
                    b.bookmarks.retain(|m| m.url != gone);
                    antarjala_core::sync::mark_bookmark_deleted(&gone);
                    b.save_soon(cx);
                    cx.notify();
                });
                list_row(("b", i), if bm.title.is_empty() { &bm.url } else { &bm.title }, &sub, vec![del.into_any_element()], p, cx, move |b, w, cx| go_to(b, &url, w, cx))
            })
            .collect()
    }

    /// Persistent right-side AI chat panel that stays open while you browse and switch sites.
    fn ai_dock_pane(&self, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        let active_tab = self.tab(self.active());
        let active_host = active_tab
            .map(|t| address::host(&t.url).trim_start_matches("www.").to_string())
            .filter(|h| !h.is_empty())
            .unwrap_or_else(|| tr("New tab").to_string());
        let context_label = if self.ai_all_tabs { tr("All open tabs").to_string() } else { active_host };
        let has_output = !self.ai_history.is_empty() || !self.ai_answer.is_empty();
        let scope_label = if self.ai_all_tabs { "All open tabs" } else { "This tab" };
        let scope_chip = keyed(div().id("ai-dock-scope"), p)
            .flex_none()
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(8.))
            .py(px(3.))
            .rounded(px(8.))
            .cursor_pointer()
            .border_1()
            .border_color(if self.ai_all_tabs { rgb(LAGOON).into() } else { p.faint })
            .bg(p.wash)
            .text_size(px(11.5))
            .text_color(if self.ai_all_tabs { rgb(LAGOON).into() } else { p.muted })
            .hover(|st| st.bg(p.faint))
            .child(div().flex_none().child(icon("globe", 12.)))
            .child(tr(scope_label).to_string())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|b, _, _, cx| {
                b.ai_all_tabs = !b.ai_all_tabs;
                cx.notify();
            }));

        let mut thread: Vec<AnyElement> = vec![];
        if !self.settings.ai_enabled {
            thread.push(
                div()
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().text_size(px(13.)).text_color(p.muted).child(tr("Enable AI assistant in Settings › AI & Agent to summarize pages or ask questions.")))
                    .child(div().flex().child(button("ai-dock-open-set", "Open AI settings", p, cx, |b, w, cx| {
                        b.settings_section = "ai".into();
                        b.open_settings(w, cx);
                    })))
                    .into_any_element(),
            );
        } else if !self.ai_history.is_empty() {
            let last_assistant = self.ai_history.iter().rev().find(|t| t.role != "user").map(|t| t.content.clone());
            for turn in &self.ai_history {
                let is_user = turn.role == "user";
                thread.push(
                    div()
                        .px(px(12.))
                        .py(px(9.))
                        .border_b_1()
                        .border_color(p.hairline)
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .when(is_user && !turn.site.is_empty(), |d| {
                            d.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .text_size(px(11.))
                                    .text_color(p.muted)
                                    .child(icon("globe", 11.))
                                    .child(turn.site.clone()),
                            )
                        })
                        .child(
                            div()
                                .text_size(px(if is_user { 12.5 } else { 13. }))
                                .when(is_user, |d| d.font_weight(FontWeight::SEMIBOLD).text_color(p.muted))
                                .when(!is_user, |d| d.text_color(p.ink))
                                .child(turn.content.clone()),
                        )
                        .into_any_element(),
                );
            }
            if let Some(copy_text) = last_assistant {
                thread.push(
                    div()
                        .px(px(12.))
                        .py(px(8.))
                        .flex()
                        .justify_end()
                        .child(icon_button("ai-dock-copy", "copy", "Copy", p, cx, move |b, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                            b.note("Copied", cx);
                        }))
                        .into_any_element(),
                );
            }
        } else if !self.ai_answer.is_empty() {
            let answer_copy = self.ai_answer.clone();
            thread.push(
                div()
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(13.)).text_color(p.ink).child(self.ai_answer.clone()))
                    .child(div().flex().justify_end().child(icon_button("ai-dock-copy", "copy", "Copy", p, cx, move |b, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(answer_copy.clone()));
                        b.note("Copied", cx);
                    })))
                    .into_any_element(),
            );
        } else {
            thread.push(
                div()
                    .p(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().text_size(px(13.)).text_color(p.muted).child(tr("Browse any site and ask questions here. This panel stays open as you switch tabs.")))
                    .child(div().text_size(px(12.)).text_color(p.muted).child(fill("Provider: {p} ({m})", &[("p", antarjala_core::ai::display_name(&self.settings.ai_provider)), ("m", &self.settings.ai_model)])))
                    .into_any_element(),
            );
        }
        if self.ai_busy {
            thread.push(div().px(px(12.)).py(px(8.)).text_size(px(12.5)).text_color(p.muted).child(tr("Thinking…")).into_any_element());
        }
        if !self.ai_error.is_empty() {
            thread.push(
                div()
                    .px(px(12.))
                    .py(px(10.))
                    .border_t_1()
                    .border_color(p.hairline)
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().text_size(px(12.5)).text_color(p.danger).child(self.ai_error.clone()))
                    .child(div().flex().child(button("ai-dock-err-set", "Open AI settings", p, cx, |b, w, cx| {
                        b.settings_section = "ai".into();
                        b.open_settings(w, cx);
                    })))
                    .into_any_element(),
            );
        }

        div()
            .id("ai-dock")
            .w(px(360.))
            .flex_none()
            .h_full()
            .bg(p.ground)
            .border_l_1()
            .border_color(p.hairline)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px(px(12.))
                    .py(px(9.))
                    .border_b_1()
                    .border_color(p.hairline)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().flex_none().text_color(rgb(LAGOON)).child(icon("sparkles", 15.)))
                    .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(tr("AI Assistant")))
                    .child(
                        div()
                            .id("ai-undock")
                            .size(px(24.))
                            .rounded(px(6.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(p.muted)
                            .hover(|st| st.bg(p.hover).text_color(p.ink))
                            .tooltip(named("Float panel"))
                            .child(icon("panel-right-close", 14.))
                            .on_click(cx.listener(|b, _, w, cx| b.toggle_ai_dock_mode(w, cx))),
                    )
                    .child(glyph("ai-dock-x", "close", p, cx, |b, w, cx| {
                        b.ai_dock_open = false;
                        if b.blank_in_front() {
                            b.open_field(Mode::Address, w, cx);
                        }
                        cx.notify();
                    })),
            )
            .when(self.settings.ai_enabled, |d| {
                d.child(
                    div()
                        .flex_none()
                        .px(px(12.))
                        .py(px(6.))
                        .border_b_1()
                        .border_color(p.hairline)
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .text_size(px(12.))
                        .text_color(p.muted)
                        .child(div().flex_none().child(icon("globe", 12.)))
                        .child(div().flex_1().min_w_0().truncate().child(context_label)),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(10.))
                        .py(px(6.))
                        .border_b_1()
                        .border_color(p.hairline)
                        .flex()
                        .flex_wrap()
                        .gap(px(5.))
                        .when(self.ai_busy, |d| d.opacity(0.55))
                        .child(icon_button("ai-dock-sum", "sparkles", "Summarize page", p, cx, |b, _, cx| b.ai_summarize(cx)))
                        .child(icon_button("ai-dock-cmp", "compare", "Compare tabs", p, cx, |b, _, cx| b.ai_compare_tabs(cx)))
                        .child(icon_button("ai-dock-tidy", "tidy", "Tidy tabs", p, cx, |b, _, cx| b.ai_tidy_tabs(cx)))
                        .when(has_output, |d| {
                            d.child(icon_button("ai-dock-clear", "trash", "Clear chat", p, cx, |b, _, cx| b.ai_clear_chat(cx)))
                        }),
                )
            })
            .child(div().id("ai-dock-thread").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().children(thread))
            .when(self.settings.ai_enabled, |d| {
                d.child(
                    div()
                        .flex_none()
                        .p(px(10.))
                        .border_t_1()
                        .border_color(p.hairline)
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(div().flex().items_center().justify_between().child(scope_chip))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .h(px(34.))
                                        .px(px(10.))
                                        .rounded(px(8.))
                                        .bg(p.hover)
                                        .border_1()
                                        .border_color(p.faint)
                                        .flex()
                                        .items_center()
                                        .child(Input::new(&self.ai_input).appearance(false).small()),
                                )
                                .child(button("ai-dock-ask", "Ask", p, cx, |b, _, cx| b.ai_ask(cx))),
                        ),
                )
            })
            .into_any_element()
    }

    /// Full-page Password Manager (`search://passwords`): category/health rail, HIBP breach audit, and inline login editor.
    fn passwords_page(&self, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        let is_bw = crate::vault::keeper(&self.settings) == crate::vault::Keeper::Bitwarden;
        let bw = antarjala_core::bitwarden::status();
        let unlocked = if is_bw { bw.unlocked } else { crate::vault::open_now(cx, |_, _| {}) };
        let q = self.passwords_find.read(cx).value().to_string();
        let all_items = if !unlocked {
            vec![]
        } else if is_bw {
            antarjala_core::bitwarden::search(&q).unwrap_or_default()
        } else {
            antarjala_core::vault::search(&q).unwrap_or_default()
        };
        let health = if !unlocked {
            antarjala_core::vault::HealthReport::default()
        } else if is_bw {
            bw.health.clone()
        } else {
            antarjala_core::vault::health_report()
        };
        let breached_n = self.vault_hibp_results.values().filter(|&&c| c > 0).count();
        let fav_n = all_items.iter().filter(|i| i.favorite).count();
        let totp_n = all_items.iter().filter(|i| i.has_totp).count();
        let passkey_n = all_items.iter().filter(|i| i.has_passkey).count();
        let weak_n = all_items.iter().filter(|i| i.is_weak).count();
        let reused_n = all_items.iter().filter(|i| i.is_reused).count();
        let flt = self.passwords_filter.as_str();
        let filtered: Vec<_> = all_items
            .iter()
            .filter(|item| match flt {
                "favorites" => item.favorite,
                "totp" => item.has_totp,
                "passkey" => item.has_passkey,
                "weak" => item.is_weak,
                "reused" => item.is_reused,
                "breached" => self.vault_hibp_results.get(&item.id).copied().unwrap_or(0) > 0,
                _ => true,
            })
            .collect();

        let nav_items = [
            ("all", "All logins", "key", all_items.len()),
            ("favorites", "Favorites", "bookmark", fav_n),
            ("totp", "With 2FA", "shield", totp_n),
            ("passkey", "With a passkey", "passkey", passkey_n),
            ("weak", "Weak", "alert", weak_n),
            ("reused", "Reused", "copy", reused_n),
            ("breached", "Breached", "shield-alert", breached_n),
        ];
        let active_title = nav_items.iter().find(|(id, _, _, _)| *id == flt).map(|(_, l, _, _)| *l).unwrap_or("All logins");

        let rail = div()
            .w(px(220.))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(p.hairline)
            .px(px(12.))
            .py(px(18.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().px(px(6.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(tr("Passwords")))
            .child(
                div()
                    .h(px(32.))
                    .px(px(8.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.faint)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_color(p.muted)
                    .child(icon("search", 13.))
                    .child(div().flex_1().text_color(p.ink).child(Input::new(&self.passwords_find).appearance(false).small())),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(nav_items.into_iter().map(|(id, label, ic, count)| {
                        let on = flt == id;
                        let fid = id.to_string();
                        let danger_dot = id == "breached" && count > 0;
                        div()
                            .id(SharedString::from(format!("pw-nav-{id}")))
                            .px(px(9.))
                            .py(px(6.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .bg(if on { p.wash } else { transparent_black() })
                            .text_color(if danger_dot { p.danger } else if on { p.ink } else { p.muted })
                            .hover(|st| st.bg(p.hover).text_color(p.ink))
                            .child(icon(ic, 14.))
                            .child(div().flex_1().text_size(px(13.)).font_weight(if on { FontWeight::MEDIUM } else { FontWeight::NORMAL }).child(tr(label)))
                            .when(unlocked, |d| {
                                d.child(div().text_size(px(11.5)).text_color(if danger_dot { p.danger } else { p.muted }).child(count.to_string()))
                            })
                            .on_click(cx.listener(move |b, _, _, cx| {
                                b.passwords_filter = fid.clone();
                                cx.notify();
                            }))
                    })),
            )
            .child(
                div()
                    .pt(px(8.))
                    .border_t_1()
                    .border_color(p.hairline)
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().px(px(6.)).text_size(px(11.5)).text_color(p.muted).child(if is_bw {
                        if bw.connected { bw.email.clone() } else { "Bitwarden / Vaultwarden".to_string() }
                    } else {
                        tr("This browser").to_string()
                    }))
                    .child(icon_button("pw-page-set", "settings", "Vault settings", p, cx, |b, w, cx| {
                        b.settings_section = "passwords".into();
                        b.open_settings(w, cx);
                    })),
            );

        // The name stays over the box: once it is filled, nothing else says what it is.
        let field_box = |name: &str, inp: &Entity<gpui_kit::component::input::InputState>| {
            let field = div()
                .h(px(34.))
                .px(px(10.))
                .rounded(px(8.))
                .bg(p.hover)
                .border_1()
                .border_color(p.faint)
                .flex()
                .items_center()
                .child(Input::new(inp).appearance(false).small());
            div().flex_1().min_w(px(0.)).flex().flex_col().gap(px(4.)).child(div().text_size(px(12.)).text_color(p.muted).child(tr(name).to_string())).child(field)
        };

        let mut content = div()
            .w_full()
            .max_w(px(860.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child(tr(active_title)))
                    .when(unlocked, |d| {
                        d.child(div().px(px(7.)).py(px(2.)).rounded(px(6.)).bg(p.wash).text_size(px(11.5)).text_color(p.muted).child(filtered.len().to_string()))
                    })
                    .child(div().flex_1())
                    .when(unlocked, |d| {
                        d.child(icon_button("pw-add", "plus", "Add login", p, cx, |b, w, cx| b.pw_start_add(w, cx)))
                            .child(icon_button("pw-gen", "key", "Generate", p, cx, |b, _, cx| {
                                b.pw_gen_open = !b.pw_gen_open;
                                if b.pw_gen_open && b.pw_gen_preview.is_empty() {
                                    b.pw_gen_refresh();
                                }
                                cx.notify();
                            }))
                            .child(icon_button(
                                "pw-hibp",
                                "shield-alert",
                                if self.vault_hibp_busy { "Checking…" } else { "Check breaches (HIBP)" },
                                p,
                                cx,
                                |b, _, cx| b.check_vault_breaches(cx),
                            ))
                            .when(is_bw && bw.connected, |d| {
                                d.child(icon_button("pw-sync", "reload", "Sync", p, cx, |b, _, cx| crate::vault::bw_sync(b, cx)))
                            })
                            .child(icon_button("pw-lock", "lock", "Lock", p, cx, |b, _, cx| crate::vault::lock_all(b, cx)))
                    }),
            );

        let refused = !is_bw && crate::vault::refused();
        if !is_bw && crate::vault::asking() {
            content = content.child(div().py(px(56.)).text_center().text_size(px(13.)).text_color(p.muted).child(tr("Checking…")));
        } else if !unlocked {
            content = content.child(
                div()
                    .py(px(56.))
                    .px(px(20.))
                    .border_1()
                    .border_color(p.hairline)
                    .rounded(px(12.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.))
                    .text_center()
                    .child(div().text_color(p.muted).child(icon("lock", 28.)))
                    .child(div().text_size(px(15.)).font_weight(FontWeight::MEDIUM).child(tr("Vault is locked")))
                    .child(div().text_size(px(13.)).text_color(p.muted).child(tr(if refused { antarjala_core::vault::CLOSED } else { "Unlock your vault to view, add, or audit saved logins." })))
                    .when(refused, |d| d.child(icon_button("pw-page-again", "reload", "Try again", p, cx, |_, _, cx| crate::vault::ask_again(cx))))
                    .child(icon_button("pw-unlock-set", "settings", "Open password settings", p, cx, |b, w, cx| {
                        b.settings_section = "passwords".into();
                        b.open_settings(w, cx);
                    })),
            );
        } else {
            let mut hstrip = div()
                .px(px(14.))
                .py(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(p.hairline)
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(14.))
                .text_size(px(12.5))
                .text_color(p.muted)
                .child(fill("{n} logins", &[("n", &health.total.to_string())]))
                .child(fill("{n} weak", &[("n", &health.weak.to_string())]))
                .child(fill("{n} reused", &[("n", &health.reused.to_string())]));
            if self.vault_hibp_checked {
                if breached_n > 0 {
                    hstrip = hstrip.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(p.danger)
                            .child(icon("shield-alert", 13.))
                            .child(fill("{n} breached", &[("n", &breached_n.to_string())])),
                    );
                } else {
                    hstrip = hstrip.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(rgb(LAGOON))
                            .child(icon("shield-check", 13.))
                            .child(tr("No breaches found")),
                    );
                }
            }
            hstrip = hstrip.child(div().flex_1()).child(
                div()
                    .text_size(px(11.5))
                    .text_color(p.muted)
                    .child(tr("Have I Been Pwned checks only the first 5 characters of a SHA-1 hash.")),
            );
            content = content.child(hstrip);

            if !self.vault_hibp_error.is_empty() {
                content = content.child(div().text_size(px(12.5)).text_color(p.danger).child(self.vault_hibp_error.clone()));
            }

            if let Some(ps) = self.vault_save.clone() {
                let title_key = if ps.is_update { "Update" } else { "Save" };
                let who = if ps.user.is_empty() { tr("this sign-in").to_string() } else { ps.user.clone() };
                let ps_edit = ps.clone();
                content = content.child(
                    div()
                        .p(px(12.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(rgb(LAGOON))
                        .bg(p.hover)
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(10.))
                        .child(div().text_color(rgb(LAGOON)).child(icon("key", 16.)))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(160.))
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(format!("{} · {}", ps.host.trim_start_matches("www."), who)))
                                .child(div().text_size(px(11.5)).text_color(p.muted).child(tr("Pending password"))),
                        )
                        .child(button("pw-pending-edit", "Edit", p, cx, move |b, w, cx| {
                            // An existing login is opened whole, or saving it would empty what isn't shown here.
                            if !ps_edit.existing_id.is_empty() {
                                b.pw_start_edit(&ps_edit.existing_id, w, cx);
                                if b.pw_edit_id == ps_edit.existing_id {
                                    b.pw_pass.update(cx, |s, cx| s.set_value(ps_edit.pass.clone(), w, cx));
                                }
                                return;
                            }
                            b.pw_edit_id.clear();
                            b.pw_name.update(cx, |s, cx| s.set_value(ps_edit.host.trim_start_matches("www.").to_string(), w, cx));
                            b.pw_url.update(cx, |s, cx| s.set_value(ps_edit.url.clone(), w, cx));
                            b.pw_user.update(cx, |s, cx| s.set_value(ps_edit.user.clone(), w, cx));
                            b.pw_pass.update(cx, |s, cx| s.set_value(ps_edit.pass.clone(), w, cx));
                            b.pw_totp.update(cx, |s, cx| s.set_value("", w, cx));
                            b.pw_notes.update(cx, |s, cx| s.set_value("", w, cx));
                            b.pw_form_open = true;
                            cx.notify();
                        }))
                        .child(button("pw-pending-dismiss", "Close", p, cx, |b, _, cx| {
                            b.vault_save = None;
                            cx.notify();
                        }))
                        .child(icon_button("pw-pending-save", "check", title_key, p, cx, |b, _, cx| {
                            crate::vault::commit_pending_save(b, cx);
                        })),
                );
            }

            if self.pw_gen_open {
                let s = self.settings.clone();
                let is_phrase = s.gen_mode == "passphrase";
                let mut gen_card = div()
                    .p(px(14.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.hairline)
                    .bg(p.hover)
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(tr("Generate")))
                            .child(choices("gen-mode", &[("password".into(), "Password".into()), ("passphrase".into(), "Passphrase".into())], &s.gen_mode, p, cx, |b, v| {
                                b.settings.gen_mode = v;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                            }))
                            .child(div().flex_1())
                            .child(div().text_size(px(11.5)).text_color(p.muted).child(format!("{} bits", self.pw_gen_bits)))
                            .child(icon_button("gen-close", "close", "Close", p, cx, |b, _, cx| {
                                b.pw_gen_open = false;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(p.faint)
                            .bg(p.ground)
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(div().flex_1().min_w_0().text_size(px(13.)).child(self.pw_gen_preview.clone()))
                            .child(icon_button("gen-regen", "reload", "Regenerate", p, cx, |b, _, cx| {
                                b.pw_gen_refresh();
                                cx.notify();
                            }))
                            .child(icon_button("gen-copy", "copy", "Copy", p, cx, |b, _, cx| {
                                let v = b.pw_gen_preview.clone();
                                if !v.is_empty() {
                                    crate::vault::copy_secret(b, v, cx);
                                }
                            }))
                            .child(icon_button("gen-use", "check", "Use", p, cx, |b, w, cx| {
                                let v = b.pw_gen_preview.clone();
                                if !v.is_empty() {
                                    b.pw_pass.update(cx, |st, cx| st.set_value(v, w, cx));
                                    if !b.pw_form_open {
                                        b.pw_form_open = true;
                                    }
                                    cx.notify();
                                }
                            })),
                    );
                if is_phrase {
                    let word_opts = [("4".into(), "4".into()), ("5".into(), "5".into()), ("6".into(), "6".into()), ("8".into(), "8".into())];
                    let sep_opts = [("-".into(), "-".into()), (".".into(), ".".into()), ("_".into(), "_".into()), (" ".into(), "Space".into())];
                    gen_card = gen_card
                        .child(div().flex().flex_wrap().items_center().gap(px(12.))
                            .child(choices("gen-words", &word_opts, &s.gen_words.to_string(), p, cx, |b, v| {
                                b.settings.gen_words = v.parse().unwrap_or(6);
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                            }))
                            .child(choices("gen-sep", &sep_opts, &s.gen_separator, p, cx, |b, v| {
                                b.settings.gen_separator = v;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                            }))
                            .child(button("gen-cap", if s.gen_capitalize { "A–z ✓" } else { "A–z" }, p, cx, |b, _, cx| {
                                b.settings.gen_capitalize = !b.settings.gen_capitalize;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                                cx.notify();
                            }))
                            .child(button("gen-num", if s.gen_include_number { "0–9 ✓" } else { "0–9" }, p, cx, |b, _, cx| {
                                b.settings.gen_include_number = !b.settings.gen_include_number;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                                cx.notify();
                            })));
                } else {
                    let len_opts = [("12".into(), "12".into()), ("16".into(), "16".into()), ("20".into(), "20".into()), ("24".into(), "24".into()), ("32".into(), "32".into())];
                    gen_card = gen_card
                        .child(div().flex().flex_wrap().items_center().gap(px(8.))
                            .child(choices("gen-len", &len_opts, &s.gen_length.to_string(), p, cx, |b, v| {
                                b.settings.gen_length = v.parse().unwrap_or(20);
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                            }))
                            .child(button("gen-upper", if s.gen_upper { "A–Z ✓" } else { "A–Z" }, p, cx, |b, _, cx| {
                                b.settings.gen_upper = !b.settings.gen_upper;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                                cx.notify();
                            }))
                            .child(button("gen-lower", if s.gen_lower { "a–z ✓" } else { "a–z" }, p, cx, |b, _, cx| {
                                b.settings.gen_lower = !b.settings.gen_lower;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                                cx.notify();
                            }))
                            .child(button("gen-digits", if s.gen_digits { "0–9 ✓" } else { "0–9" }, p, cx, |b, _, cx| {
                                b.settings.gen_digits = !b.settings.gen_digits;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                                cx.notify();
                            }))
                            .child(button("gen-sym", if s.gen_symbols { "!@# ✓" } else { "!@#" }, p, cx, |b, _, cx| {
                                b.settings.gen_symbols = !b.settings.gen_symbols;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                                cx.notify();
                            }))
                            .child(button("gen-amb", if s.gen_avoid_ambiguous { "Clear ✓" } else { "Clear" }, p, cx, |b, _, cx| {
                                b.settings.gen_avoid_ambiguous = !b.settings.gen_avoid_ambiguous;
                                b.pw_gen_refresh();
                                crate::store::save("settings.json", &b.settings);
                                cx.notify();
                            })));
                }
                content = content.child(gen_card);
            }

            if self.pw_form_open {
                let form_title = if self.pw_edit_id.is_empty() { "Add login" } else { "Edit login" };
                content = content.child(
                    div()
                        .p(px(14.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(p.hairline)
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(tr(form_title)))
                        .child(div().flex().gap(px(8.)).child(field_box("Name", &self.pw_name)).child(field_box("Site", &self.pw_url)))
                        .child(
                            div()
                                .flex()
                                .items_end()
                                .gap(px(8.))
                                .child(field_box("Username", &self.pw_user))
                                .child(field_box("Password", &self.pw_pass))
                                .child(icon_button("pw-form-gen", "key", "Generate", p, cx, |b, w, cx| {
                                    b.pw_gen_refresh();
                                    let pw = b.pw_gen_preview.clone();
                                    b.pw_pass.update(cx, |s, cx| s.set_value(pw, w, cx));
                                    b.pw_gen_open = true;
                                    cx.notify();
                                })),
                        )
                        .child(div().flex().gap(px(8.)).child(field_box("2FA secret (optional)", &self.pw_totp)).child(field_box("Notes", &self.pw_notes)))
                        .child(
                            div()
                                .flex()
                                .gap(px(8.))
                                .justify_end()
                                .child(button("pw-form-cancel", "Cancel", p, cx, |b, _, cx| {
                                    b.pw_form_open = false;
                                    b.pw_edit_id.clear();
                                    cx.notify();
                                }))
                                .child(icon_button("pw-form-save", "check", "Save", p, cx, |b, w, cx| b.pw_save_form(w, cx))),
                        ),
                );
            }

            if filtered.is_empty() {
                content = content.child(
                    div()
                        .py(px(48.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(10.))
                        .text_center()
                        .child(div().text_color(p.muted).child(icon("key", 28.)))
                        .child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(if all_items.is_empty() {
                            tr("No saved logins yet")
                        } else {
                            tr("No logins match this filter.")
                        }))
                        .when(all_items.is_empty(), |d| {
                            d.child(div().text_size(px(12.5)).text_color(p.muted).child(tr("Save logins as you sign in, import in Settings, or add one here.")))
                                .child(icon_button("pw-empty-add", "plus", "Add login", p, cx, |b, w, cx| b.pw_start_add(w, cx)))
                        }),
                );
            } else {
                let mut list = div().flex().flex_col().border_t_1().border_color(p.hairline);
                for (i, item) in filtered.into_iter().enumerate() {
                    let id_totp = item.id.clone();
                    let id_eye = item.id.clone();
                    let id_copy = item.id.clone();
                    let id_edit = item.id.clone();
                    let id_del = item.id.clone();
                    let h_del = item.host.clone();
                    let u_del = item.user.clone();
                    let user_copy = item.user.clone();
                    let revealed = self.vault_reveal.contains(&item.id);
                    let breach_cnt = self.vault_hibp_results.get(&item.id).copied();
                    let secret = if revealed {
                        if is_bw {
                            antarjala_core::bitwarden::get_secret(&item.id, None, false).ok()
                        } else {
                            antarjala_core::vault::get_secret(&item.id, None, false).ok()
                        }
                    } else {
                        None
                    };
                    let title = if !item.name.is_empty() { item.name.clone() } else { item.host.clone() };
                    let sub = [item.host.trim_start_matches("www.").to_string(), item.user.clone()]
                        .into_iter()
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ");

                    let mut badges = div().flex().flex_wrap().items_center().gap(px(5.));
                    if item.has_totp {
                        badges = badges.child(div().px(px(6.)).py(px(1.)).rounded(px(5.)).bg(p.wash).text_size(px(10.5)).text_color(p.muted).child("2FA"));
                    }
                    if item.has_passkey {
                        badges = badges.child(
                            div().relative().child(probe("pw-passkey")).flex().items_center().gap(px(3.)).px(px(6.)).py(px(1.)).rounded(px(5.)).bg(p.wash).text_size(px(10.5)).text_color(p.muted).child(icon("passkey", 11.)).child(tr("Passkey")),
                        );
                    }
                    if item.is_weak {
                        badges = badges.child(div().px(px(6.)).py(px(1.)).rounded(px(5.)).bg(p.wash).text_size(px(10.5)).text_color(rgb(0x9a5b00)).child(tr("Weak")));
                    }
                    if item.is_reused {
                        badges = badges.child(div().px(px(6.)).py(px(1.)).rounded(px(5.)).bg(p.wash).text_size(px(10.5)).text_color(rgb(0x9a5b00)).child(tr("Reused")));
                    }
                    if let Some(cnt) = breach_cnt {
                        if cnt > 0 {
                            badges = badges.child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.))
                                    .px(px(6.))
                                    .py(px(1.))
                                    .rounded(px(5.))
                                    .bg(p.wash)
                                    .text_size(px(10.5))
                                    .text_color(p.danger)
                                    .child(icon("shield-alert", 11.))
                                    .child(fill("Breached ({n})", &[("n", &cnt.to_string())])),
                            );
                        } else if self.vault_hibp_checked {
                            badges = badges.child(div().text_color(rgb(LAGOON)).child(icon("shield-check", 13.)));
                        }
                    }

                    let mut row_btns = div().flex().flex_wrap().items_center().gap(px(5.));
                    if item.has_totp {
                        row_btns = row_btns.child(icon_button(("pw-totp", i), "shield", "Copy TOTP", p, cx, move |b, _, cx| {
                            let sec = if is_bw {
                                antarjala_core::bitwarden::get_secret(&id_totp, None, false)
                            } else {
                                antarjala_core::vault::get_secret(&id_totp, None, false)
                            };
                            if let Ok(sec) = sec {
                                crate::vault::copy_code(b, sec, cx);
                            }
                        }));
                    }
                    row_btns = row_btns.child(icon_button(("pw-eye", i), if revealed { "eye-off" } else { "eye" }, if revealed { "Hide" } else { "Reveal" }, p, cx, move |b, _, cx| {
                        b.reveal(&id_eye, cx);
                    }));
                    if !user_copy.is_empty() {
                        row_btns = row_btns.child(icon_button(("pw-user", i), "copy", "Copy username", p, cx, move |b, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_string(user_copy.clone()));
                            b.note("Copied", cx);
                        }));
                    }
                    row_btns = row_btns.child(icon_button(("pw-pass", i), "key", "Copy Password", p, cx, move |b, _, cx| {
                        let sec = if is_bw {
                            antarjala_core::bitwarden::get_secret(&id_copy, None, false)
                        } else {
                            antarjala_core::vault::get_secret(&id_copy, None, false)
                        };
                        if let Ok(sec) = sec {
                            crate::vault::copy_secret(b, sec.pass.to_string(), cx);
                        }
                    }));
                    row_btns = row_btns.child(icon_button(("pw-edit", i), "pen", "Edit", p, cx, move |b, w, cx| {
                        b.pw_start_edit(&id_edit, w, cx);
                    }));
                    row_btns = row_btns.child(icon_button(("pw-del", i), "trash", "Delete", p, cx, move |_b, _, cx| {
                        if is_bw {
                            let del_id = id_del.clone();
                            let task = cx.background_executor().spawn(async move { antarjala_core::bitwarden::delete_cipher(&del_id) });
                            cx.spawn(async move |this, cx| {
                                let res = task.await;
                                let _ = this.update(cx, |b, cx| match res {
                                    Ok(()) => {
                                        b.note("Deleted from Bitwarden", cx);
                                        cx.notify();
                                    }
                                    Err(err) => b.note(&format!("Bitwarden: {err}"), cx),
                                });
                            })
                            .detach();
                        } else {
                            let _ = antarjala_core::vault::delete_entry(&id_del);
                            crate::vault::forget(&h_del, &u_del);
                            cx.notify();
                        }
                    }));

                    list = list.child(
                        div()
                            .px(px(8.))
                            .py(px(11.))
                            .border_b_1()
                            .border_color(p.hairline)
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(div().flex_none().text_color(p.muted).child(icon("key", 15.)))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(180.))
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .child(div().flex().flex_wrap().items_center().gap(px(8.)).child(div().text_size(px(13.5)).font_weight(FontWeight::MEDIUM).child(title)).child(badges))
                                            .when(!sub.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(p.muted).truncate().child(sub))),
                                    )
                                    .child(row_btns),
                            )
                            .when_some(secret, |d, sec| {
                                d.child(
                                    div()
                                        .pl(px(25.))
                                        .flex()
                                        .flex_wrap()
                                        .gap(px(16.))
                                        .text_size(px(12.5))
                                        .text_color(p.ink)
                                        .child(format!("{}: {}", tr("Password"), sec.pass.as_str()))
                                        .when_some(sec.totp_code.zip(sec.totp_ttl), |d, (code, left)| d.child(code_left(&code, left, p)))
                                        .when(!item.url.is_empty(), |d| d.child(div().text_color(p.muted).child(item.url.clone()))),
                                )
                            }),
                    );
                }
                content = content.child(list);
            }
        }

        div()
            .id("passwords-page")
            .size_full()
            .bg(p.ground)
            .when(self.carded(), |d| d.rounded(px(9.)))
            .text_color(p.ink)
            .flex()
            .flex_row()
            .child(rail)
            .child(
                div()
                    .id("passwords-body")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .px(px(36.))
                    .py(px(26.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(content),
            )
            .into_any_element()
    }

    /// Downloads, as a tab: what is coming and what came, newest first, with search, filters, and folder actions.
    fn downloads_page(&self, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        let q = self.downloads_find.read(cx).value().to_string();
        let active_n = crate::fetch::active_count(self);
        let has_done = self.downloads.iter().any(|d| d.done);
        let rows = self.download_rows(&q, p, cx);
        let dl_dir = store::downloads();
        let status_label = if active_n > 0 {
            fill("{n} active", &[("n", &active_n.to_string())])
        } else {
            fill("{n} files", &[("n", &self.downloads.len().to_string())])
        };
        let filters = [("all", "All"), ("active", "Active"), ("paused", "Paused"), ("done", "Completed")];
        let chips = div().flex().flex_wrap().gap(px(6.)).children(filters.into_iter().map(|(id, label)| {
            let on = self.downloads_filter == id;
            let fid = id.to_string();
            keyed(div().id(SharedString::from(format!("dl-flt-{id}"))), p)
                .px(px(10.))
                .py(px(3.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(12.))
                .bg(if on { p.ink } else { p.wash })
                .text_color(if on { p.ground } else { p.ink })
                .hover(|st| if on { st } else { st.bg(p.faint) })
                .child(tr(label).to_string())
                .on_click(cx.listener(move |b, _, _, cx| {
                    b.downloads_filter = fid.clone();
                    cx.notify();
                }))
        }));
        let empty = if !rows.is_empty() {
            None
        } else if self.downloads.is_empty() {
            let dir_open = dl_dir.clone();
            Some(
                div()
                    .py(px(48.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.))
                    .text_center()
                    .child(div().text_color(p.muted).child(icon("download", 28.)))
                    .child(div().text_size(px(14.)).font_weight(FontWeight::MEDIUM).text_color(p.ink).child(tr("No downloads yet")))
                    .child(div().text_size(px(12.5)).text_color(p.muted).child(tr("Files you download appear here with pause, resume, and folder controls.")))
                    .child(icon_button("dl-empty-dir", "folder", "Open folder", p, cx, move |_, _, cx| {
                        cx.open_url(&format!("file://{}", dir_open.display()));
                    }))
                    .into_any_element(),
            )
        } else {
            let msg = if q.trim().is_empty() {
                tr("No downloads match this filter.").to_string()
            } else {
                fill("Nothing matches “{words}”", &[("words", q.trim())])
            };
            Some(div().py(px(40.)).text_center().text_size(px(13.)).text_color(p.muted).child(msg).into_any_element())
        };
        div()
            .id("downloads-page")
            .size_full()
            .bg(p.ground)
            .when(self.carded(), |d| d.rounded(px(9.)))
            .text_color(p.ink)
            .overflow_y_scroll()
            .px(px(40.))
            .py(px(26.))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .relative()
                    .child(probe("downloads-page"))
                    .w_full()
                    .max_w(px(760.))
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .child(div().text_color(p.muted).child(icon("download", 18.)))
                            .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(tr("Downloads")))
                            .child(div().px(px(7.)).py(px(2.)).rounded(px(6.)).bg(p.wash).text_size(px(11.5)).text_color(p.muted).child(status_label))
                            .child(div().flex_1())
                            .child(icon_button("dl-open-dir", "folder", "Open folder", p, cx, move |_, _, cx| {
                                cx.open_url(&format!("file://{}", dl_dir.display()));
                            }))
                            .child(icon_button("dl-settings", "settings", "Settings", p, cx, |b, w, cx| {
                                b.settings_section = "downloads".into();
                                b.settings_find.update(cx, |s, cx| s.set_value("", w, cx));
                                b.open_settings(w, cx);
                            }))
                            .when(has_done, |d| {
                                d.child(icon_button("dl-clear-done", "trash", "Clear completed", p, cx, |b, _, cx| {
                                    crate::fetch::clear_completed(b, cx);
                                }))
                            }),
                    )
                    .child(
                        div()
                            .h(px(32.))
                            .px(px(8.))
                            .rounded(px(8.))
                            .border_1()
                            .border_color(p.faint)
                            .flex()
                            .items_center()
                            .gap(px(4.))
                            .text_color(p.muted)
                            .child(icon("search", 13.))
                            .child(div().flex_1().text_color(p.ink).child(Input::new(&self.downloads_find).appearance(false).small())),
                    )
                    .child(chips)
                    .children(empty)
                    .child(div().flex().flex_col().gap(px(4.)).children(rows)),
            )
            .into_any_element()
    }

    fn download_rows(&self, q: &str, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        use crate::fetch::{self, State};
        use crate::download_guard as guard;
        // What could not be finished, and why, until closed.
        let mut rows: Vec<AnyElement> = self
            .told
            .iter()
            .enumerate()
            .map(|(i, said)| {
                let shut = icon_button(("told-x", i), "close", "Close", p, cx, move |b, _, cx| {
                    if i < b.told.len() {
                        b.told.remove(i);
                    }
                    cx.notify();
                });
                div()
                    .px(px(10.))
                    .py(px(6.))
                    .rounded(px(8.))
                    .bg(p.wash)
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().flex_none().text_color(rgb(0x9a5b00)).child(icon("alert", 14.)))
                    .child(div().flex_1().min_w_0().text_size(px(12.)).child(said.clone()))
                    .child(shut)
                    .into_any_element()
            })
            .collect();
        let flt = self.downloads_filter.as_str();
        rows.extend(self.downloads.iter().rev().filter(|d| {
            if !matches(q, &d.path) {
                return false;
            }
            let seen = fetch::seen(self, &d.path);
            let is_going = seen.as_ref().map_or(false, |s| s.state == State::Going);
            let is_paused = seen.as_ref().map_or(false, |s| s.state != State::Going) || (!d.done && fetch::can_resume(std::path::Path::new(&d.path)));
            match flt {
                "active" => is_going,
                "paused" => is_paused,
                "done" => d.done,
                _ => true,
            }
        }).enumerate().map(|(i, d)| {
            let mut name = std::path::Path::new(&d.path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            if name.trim().is_empty() {
                let url_tail = d.url.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").trim();
                name = if !url_tail.is_empty() {
                    url_tail.to_string()
                } else {
                    let h = address::host(&d.url);
                    if !h.is_empty() { h } else { tr("Download").to_string() }
                };
            }
            let (file, dir) = (d.path.clone(), std::path::Path::new(&d.path).parent().map(|x| x.to_string_lossy().to_string()).unwrap_or_default());
            let seen = fetch::seen(self, &d.path);
            let path = d.path.clone();
            let mut buttons: Vec<AnyElement> = vec![];
            let host = address::host(&d.url);
            let of = |got: u64, all: u64| if all > 0 { fill("{got} of {all}", &[("got", &fetch::size(got)), ("all", &fetch::size(all))]) } else { fetch::size(got) };
            let mut lead = "alert";
            let sub = match &seen {
                Some(s) if s.state == State::Going => {
                    lead = "download";
                    let mut said = vec![of(s.got, s.size)];
                    if s.speed > 1. {
                        said.push(fill("{speed}/s", &[("speed", &fetch::size(s.speed as u64))]));
                        if s.size > s.got {
                            said.push(fill("{time} left", &[("time", &fetch::time((s.size - s.got) as f64 / s.speed))]));
                        }
                    }
                    if s.parts.len() > 1 {
                        said.push(fill("{n} parts", &[("n", &s.parts.len().to_string())]));
                    }
                    // A bar for each part, as wide as its share of the file, filled as far as it has come.
                    let bar = div().w(px(140.)).h(px(6.)).flex().gap(px(2.)).children(s.parts.iter().map(|&(share, done)| {
                        div().h_full().flex_basis(px(0.)).flex_grow(share.max(0.01)).rounded(px(2.)).bg(p.faint).child(div().h_full().w(relative(done.clamp(0., 1.))).rounded(px(2.)).bg(p.ink))
                    }));
                    buttons.push(bar.into_any_element());
                    buttons.push(icon_button(("pause-d", i), "pause", "Pause", p, cx, move |b, _, cx| fetch::pause(b, &path, cx)).into_any_element());
                    said.join(" · ")
                }
                Some(s) => {
                    lead = "pause";
                    buttons.push(icon_button(("resume-d", i), "play", "Resume", p, cx, move |b, _, cx| fetch::resume(b, &path, cx)).into_any_element());
                    format!("{} · {}", tr("Paused"), of(s.got, s.size))
                }
                None if d.done => {
                    lead = "check";
                    if guard::direct(&file) {
                        let open_file = file.clone();
                        buttons.push(icon_button(("open-d", i), "external-link", "Open", p, cx, move |b, _, cx| guard::open(b, &open_file, cx)).into_any_element());
                    }
                    if guard::eligible(self, &file) {
                        let lookup = file.clone();
                        buttons.push(icon_button(("vt-d", i), "shield", "Send SHA-256 to VirusTotal", p, cx, move |b, _, cx| guard::check(b, lookup.clone(), false, cx)).into_any_element());
                    }
                    #[cfg(target_os = "linux")]
                    if std::path::Path::new("/usr/bin/clamscan").is_file() {
                        let scan = file.clone();
                        buttons.push(icon_button(("scan-d", i), "shield", "Scan locally", p, cx, move |b, _, cx| guard::check(b, scan.clone(), true, cx)).into_any_element());
                    }
                    buttons.push(icon_button(("show-d", i), "folder", "Show in Folder", p, cx, move |_, _, cx| cx.open_url(&format!("file://{dir}"))).into_any_element());
                    [self.download_checks.get(&file).map(|s| s.label().to_string()).unwrap_or_else(|| if guard::direct(&file) { tr("Done").to_string() } else { "Review in folder".into() }), if d.size > 0 { fetch::size(d.size) } else { String::new() }, host].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
                }
                None if fetch::can_resume(std::path::Path::new(&d.path)) => {
                    lead = "pause";
                    buttons.push(icon_button(("resume-d", i), "play", "Resume", p, cx, move |b, _, cx| fetch::resume(b, &path, cx)).into_any_element());
                    [tr("Paused").to_string(), host].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
                }
                None => {
                    if !d.url.is_empty() {
                        buttons.push(icon_button(("again-d", i), "reload", "Try again", p, cx, move |b, _, cx| fetch::resume(b, &path, cx)).into_any_element());
                    }
                    [tr("Stopped").to_string(), host].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
                }
            };
            if !d.url.is_empty() {
                let link = d.url.clone();
                buttons.push(icon_button(("copy-d", i), "copy", "Copy link", p, cx, move |b, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
                    b.note("Copied", cx);
                }).into_any_element());
            }
            if seen.as_ref().map_or(true, |s| s.state != State::Going) {
                let gone = d.path.clone();
                buttons.push(icon_button(("remove-d", i), "trash", "Remove from list", p, cx, move |b, _, cx| fetch::remove(b, &gone, cx)).into_any_element());
            }
            let done = d.done;
            icon_list_row(("d", i), lead, &name, &sub, buttons, p, cx, move |b, _, cx| {
                if done {
                    guard::open(b, &file, cx)
                }
            })
        }));
        rows
    }

    fn password_rows(&self, q: &str, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let is_bw = crate::vault::keeper(&self.settings) == crate::vault::Keeper::Bitwarden;
        if is_bw {
            let items = match antarjala_core::bitwarden::search(q) {
                Ok(list) => list,
                Err(_) => {
                    return vec![div()
                        .p(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .text_size(px(13.))
                        .text_color(p.muted)
                        .child(icon("lock", 14.))
                        .child(div().flex_1().child(tr("Vault is locked")))
                        .child(icon_button("pw-open-set", "settings", "Settings", p, cx, |b, w, cx| {
                            b.settings_section = "passwords".into();
                            b.open_settings(w, cx);
                        }))
                        .into_any_element()];
                }
            };
            return items
                .into_iter()
                .enumerate()
                .map(|(i, item)| {
                    let (id1, id2, id3, id4) = (item.id.clone(), item.id.clone(), item.id.clone(), item.id.clone());
                    let revealed = self.vault_reveal.contains(&item.id);
                    let mut btns: Vec<AnyElement> = vec![];
                    if let Some(&cnt) = self.vault_hibp_results.get(&item.id) {
                        if cnt > 0 {
                            btns.push(
                                div()
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .px(px(7.))
                                    .py(px(2.))
                                    .rounded(px(6.))
                                    .bg(p.wash)
                                    .text_size(px(11.))
                                    .text_color(p.danger)
                                    .child(icon("shield-alert", 12.))
                                    .child(fill("Breached ({n})", &[("n", &cnt.to_string())]))
                                    .into_any_element(),
                            );
                        } else if self.vault_hibp_checked {
                            btns.push(div().flex_none().text_color(rgb(LAGOON)).child(icon("shield-check", 14.)).into_any_element());
                        }
                    }
                    if item.has_totp {
                        btns.push(
                            icon_button(("totp-p", i), "shield", "Copy TOTP", p, cx, move |b, _, cx| {
                                if let Ok(sec) = antarjala_core::bitwarden::get_secret(&id4, None, false) {
                                    crate::vault::copy_code(b, sec, cx);
                                }
                            })
                            .into_any_element(),
                        );
                    }
                    btns.push(
                        icon_button(("eye-p", i), if revealed { "eye-off" } else { "eye" }, if revealed { "Hide" } else { "Reveal" }, p, cx, move |b, _, cx| {
                            b.reveal(&id3, cx);
                        })
                        .into_any_element(),
                    );
                    btns.push(
                        icon_button(("copy-p", i), "copy", "Copy Password", p, cx, move |b, _, cx| {
                            if let Ok(sec) = antarjala_core::bitwarden::get_secret(&id1, None, false) {
                                crate::vault::copy_secret(b, sec.pass.to_string(), cx);
                            }
                        })
                        .into_any_element(),
                    );
                    btns.push(
                        icon_button(("del-p", i), "trash", "Delete", p, cx, move |_b, _, cx| {
                            let del_id = id2.clone();
                            let task = cx.background_executor().spawn(async move { antarjala_core::bitwarden::delete_cipher(&del_id) });
                            cx.spawn(async move |this, cx| {
                                let res = task.await;
                                let _ = this.update(cx, |b, cx| match res {
                                    Ok(()) => {
                                        b.note("Deleted from Bitwarden", cx);
                                        cx.notify();
                                    }
                                    Err(err) => b.note(&format!("Bitwarden: {err}"), cx),
                                });
                            })
                            .detach();
                        })
                        .into_any_element(),
                    );
                    let sub = if revealed {
                        antarjala_core::bitwarden::get_secret(&item.id, None, false)
                            .map(|s| match s.totp_code.as_ref().zip(s.totp_ttl) {
                                Some((code, left)) => format!("{} · 2FA: {} · {}", s.pass.as_str(), spaced(code), fill("{n} s", &[("n", &left.to_string())])),
                                None => s.pass.to_string(),
                            })
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let title = if item.user.is_empty() { item.host.clone() } else { format!("{} · {}", item.host.trim_start_matches("www."), item.user) };
                    icon_list_row(("p", i), "key", &title, &sub, btns, p, cx, |_, _, _| {})
                })
                .collect();
        }
        if !crate::vault::open_now(cx, |_, _| {}) {
            return vec![div()
                .p(px(12.))
                .flex()
                .items_center()
                .gap(px(8.))
                .text_size(px(13.))
                .text_color(p.muted)
                .child(icon("lock", 14.))
                .child(div().flex_1().child(tr("Vault is locked")))
                .child(icon_button("pw-open-set", "settings", "Settings", p, cx, |b, w, cx| {
                    b.settings_section = "passwords".into();
                    b.open_settings(w, cx);
                }))
                .into_any_element()];
        }
        if let Ok(items) = antarjala_core::vault::search(q) {
            return items
                .into_iter()
                .enumerate()
                .map(|(i, item)| {
                    let (id1, id2, id3, id4) = (item.id.clone(), item.id.clone(), item.id.clone(), item.id.clone());
                    let (h2, u2) = (item.host.clone(), item.user.clone());
                    let revealed = self.vault_reveal.contains(&item.id);
                    let mut btns: Vec<AnyElement> = vec![];
                    if let Some(&cnt) = self.vault_hibp_results.get(&item.id) {
                        if cnt > 0 {
                            btns.push(
                                div()
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .px(px(7.))
                                    .py(px(2.))
                                    .rounded(px(6.))
                                    .bg(p.wash)
                                    .text_size(px(11.))
                                    .text_color(p.danger)
                                    .child(icon("shield-alert", 12.))
                                    .child(fill("Breached ({n})", &[("n", &cnt.to_string())]))
                                    .into_any_element(),
                            );
                        } else if self.vault_hibp_checked {
                            btns.push(div().flex_none().text_color(rgb(LAGOON)).child(icon("shield-check", 14.)).into_any_element());
                        }
                    }
                    if item.has_totp {
                        btns.push(
                            icon_button(("totp-p", i), "shield", "Copy TOTP", p, cx, move |b, _, cx| {
                                if let Ok(sec) = antarjala_core::vault::get_secret(&id4, None, false) {
                                    crate::vault::copy_code(b, sec, cx);
                                }
                            })
                            .into_any_element(),
                        );
                    }
                    btns.push(
                        icon_button(("eye-p", i), if revealed { "eye-off" } else { "eye" }, if revealed { "Hide" } else { "Reveal" }, p, cx, move |b, _, cx| {
                            b.reveal(&id3, cx);
                        })
                        .into_any_element(),
                    );
                    btns.push(
                        icon_button(("copy-p", i), "copy", "Copy Password", p, cx, move |b, _, cx| {
                            if let Ok(sec) = antarjala_core::vault::get_secret(&id1, None, false) {
                                crate::vault::copy_secret(b, sec.pass.to_string(), cx);
                            }
                        })
                        .into_any_element(),
                    );
                    btns.push(
                        icon_button(("del-p", i), "trash", "Delete", p, cx, move |_, _, cx| {
                            let _ = antarjala_core::vault::delete_entry(&id2);
                            crate::vault::forget(&h2, &u2);
                            cx.notify();
                        })
                        .into_any_element(),
                    );
                    let sub = if revealed {
                        antarjala_core::vault::get_secret(&item.id, None, false)
                            .map(|s| match s.totp_code.as_ref().zip(s.totp_ttl) {
                                Some((code, left)) => format!("{} · 2FA: {} · {}", s.pass.as_str(), spaced(code), fill("{n} s", &[("n", &left.to_string())])),
                                None => s.pass.to_string(),
                            })
                            .unwrap_or_default()
                    } else {
                        String::new()
                    };
                    let title = if item.user.is_empty() { item.host.clone() } else { format!("{} · {}", item.host.trim_start_matches("www."), item.user) };
                    icon_list_row(("p", i), "key", &title, &sub, btns, p, cx, |_, _, _| {})
                })
                .collect();
        }
        crate::vault::accounts()
            .into_iter()
            .filter(|a| matches(q, &format!("{} {}", a.host, a.user)))
            .enumerate()
            .map(|(i, a)| {
                let (h1, u1, h2, u2) = (a.host.clone(), a.user.clone(), a.host.clone(), a.user.clone());
                let copy = icon_button(("copy-p", i), "copy", "Copy Password", p, cx, move |b, _, cx| crate::vault::copy(b, &h1, &u1, cx));
                let del = icon_button(("del-p", i), "trash", "Delete", p, cx, move |_, _, cx| {
                    crate::vault::forget(&h2, &u2);
                    cx.notify();
                });
                icon_list_row(("p", i), "key", &format!("{} · {}", a.host.trim_start_matches("www."), a.user), "", vec![copy.into_any_element(), del.into_any_element()], p, cx, |_, _, _| {})
            })
            .collect()
    }

    /// Pinned extensions' buttons: their icon (or letter) and badge; a click opens the popup.
    fn ext_buttons(&self, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.exts
            .list
            .iter()
            .filter(|e| e.info.enabled && e.info.pinned)
            .enumerate()
            .map(|(i, e)| {
                let id = e.info.id.clone();
                let open = self.exts.popup.as_ref().map_or(false, |pp| pp.ext == id);
                div()
                    .id(("ext", i))
                    .relative()
                    .size(px(26.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(open, |d| d.bg(p.wash))
                    .hover(|st| st.bg(p.hover))
                    .child(mark(e.icon.clone(), &address::letter(&e.info.name, ""), 16., p, false))
                    .when(!e.badge.is_empty(), |d| {
                        d.child(
                            div()
                                .absolute()
                                .bottom(px(-2.))
                                .right(px(-3.))
                                .px(px(3.))
                                .rounded(px(4.))
                                .bg(rgb(0xd93025))
                                .text_color(white())
                                .text_size(px(8.5))
                                .font_weight(FontWeight::BOLD)
                                .child(e.badge.chars().take(4).collect::<String>()),
                        )
                    })
                    .on_click(cx.listener(move |b, _, w, cx| crate::ext::click(b, &id, w, cx)))
                    .into_any_element()
            })
            .collect()
    }

    fn extension_rows(&self, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = self
            .exts
            .list
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let (id1, id2, id3, id4, id5) = (e.info.id.clone(), e.info.id.clone(), e.info.id.clone(), e.info.id.clone(), e.info.id.clone());
                let on = e.info.enabled;
                let options = e.manifest["options_ui"]["page"].is_string() || e.manifest["options_page"].is_string();
                let from = tr(if e.info.from_store { "the Chrome Web Store" } else { "a folder" });
                let mut buttons = vec![
                    button(("ext-on", i), if on { "Turn Off" } else { "Turn On" }, p, cx, move |b, w, cx| crate::ext::set_enabled(b, &id1, !on, w, cx)).into_any_element(),
                    button(("ext-pin", i), if e.info.pinned { "Unpin" } else { "Pin" }, p, cx, move |b, _, cx| crate::ext::set_pinned(b, &id2, cx)).into_any_element(),
                ];
                if on && !e.popup.is_empty() {
                    buttons.insert(0, button(("ext-open", i), "Open", p, cx, move |b, w, cx| {
                        b.close_panel(cx);
                        crate::ext::click(b, &id3, w, cx)
                    }).into_any_element());
                }
                if on && options {
                    buttons.push(button(("ext-options", i), "Options", p, cx, move |b, w, cx| {
                        b.close_panel(cx);
                        let packet = format!(r#"{{"token":"{}","ext":"{}","op":"runtime.options","n":0}}"#, b.exts.token, id4);
                        crate::ext::message(b, crate::ext::Ctx::Popup(id4.clone()), &packet, w, cx);
                    }).into_any_element());
                }
                buttons.push(button(("ext-remove", i), "Remove", p, cx, move |b, _, cx| ask_remove(b, &id5, cx)).into_any_element());
                let title = format!("{}  {}", e.info.name, e.info.version);
                let sub = fill(if on { "From {place}" } else { "From {place} · off" }, &[("place", from)]);
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(10.))
                    .child(mark(e.icon.clone(), &address::letter(&e.info.name, ""), 16., p, false))
                    .child(div().flex_1().min_w_0().child(list_row(("ext-row", i), &title, &sub, buttons, p, cx, |_, _, _| {})))
                    .into_any_element()
            })
            .collect();
        if rows.is_empty() {
            rows.push(div().px(px(10.)).py(px(8.)).text_color(p.muted).child(tr("No extensions yet. Paste a Chrome Web Store link below, or load an unpacked extension's folder.")).into_any_element());
        }
        rows.push(
            div()
                .px(px(10.))
                .pt(px(10.))
                .text_size(px(12.))
                .text_color(p.muted)
                .child(fill("{app} runs Chrome extensions' content scripts, popups, background pages and their storage, messages and tabs. Some of Chrome's APIs aren't carried (see SPEC.md); an extension that needs them may not work.", &[]))
                .into_any_element(),
        );
        rows
    }

    fn hidden_rows(&self, q: &str, host: &str, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        self.hidden
            .get(host)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|i| matches(q, &format!("{} {}", i.label, i.selector)))
            .enumerate()
            .map(|(i, item)| {
                let (h, sel) = (host.to_string(), item.selector.clone());
                let show = button(("show-h", i), "Show", p, cx, move |b, _, cx| web::show_hidden(b, &h, Some(&sel), cx));
                list_row(("hd", i), &item.label, &item.selector, vec![show.into_any_element()], p, cx, |_, _, _| {})
            })
            .collect()
    }

    /// Settings, as a tab: sections down the left, "Find a setting", and the chosen section's
    /// settings in boxes, each with a line saying what it does (Search's Settings window).
    fn settings_page(&self, p: &Pal, cx: &mut Context<Self>) -> AnyElement {
        let find = self.settings_find.read(cx).value().trim().to_lowercase();
        let entries = self.settings_entries(p, cx);
        let section = self.settings_section.clone();
        let (title, shown): (String, Vec<SettingEntry>) = if find.is_empty() {
            let name = SECTIONS.iter().find(|s| s.0 == section).map_or("General", |s| s.1);
            (tr(name).to_string(), entries.into_iter().filter(|e| e.section == section).collect())
        } else {
            let hits: Vec<SettingEntry> =
                entries.into_iter().filter(|e| e.title.to_lowercase().contains(&find) || e.desc.to_lowercase().contains(&find) || e.words.to_lowercase().contains(&find)).collect();
            (if hits.is_empty() { fill("Nothing matches “{words}”", &[("words", &find)]) } else { fill("Settings matching “{words}”", &[("words", &find)]) }, hits)
        };
        let empty = shown.is_empty();
        // Consecutive entries of one group share a box; a search shows the section as the group.
        let mut boxes: Vec<(String, Vec<AnyElement>)> = vec![];
        for e in shown {
            let group = if find.is_empty() { e.group.to_string() } else { SECTIONS.iter().find(|s| s.0 == e.section).map_or("", |s| s.1).to_string() };
            if boxes.last().map_or(true, |b| b.0 != group) {
                boxes.push((group, vec![]));
            }
            boxes.last_mut().unwrap().1.push(e.make(p));
        }
        let nav = div()
            .w(px(216.))
            .flex_none()
            .h_full()
            .bg(p.frame)
            .when(self.carded(), |d| d.rounded_l(px(9.)))
            .border_r_1()
            .border_color(p.hairline)
            .px(px(10.))
            .py(px(18.))
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().px(px(8.)).pb(px(10.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(tr("Settings")))
            .child(
                div()
                    .h(px(30.))
                    .mb(px(10.))
                    .px(px(6.))
                    .rounded(px(8.))
                    .border_1()
                    .border_color(p.faint)
                    .bg(p.ground)
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(12.5))
                    .text_color(p.muted)
                    .child(icon("search", 13.))
                    .child(div().flex_1().relative().text_color(p.ink).child(Input::new(&self.settings_find).appearance(false).small()).child(probe("find-setting"))),
            )
            .children(SECTIONS.iter().map(|&(id, name, glyph, gap)| {
                let on = find.is_empty() && id == section;
                keyed(div().id(SharedString::from(format!("section-{id}"))), p)
                    .relative()
                    .child(probe(format!("section {id}")))
                    .when(gap, |d| d.mt(px(8.)))
                    .h(px(28.))
                    .px(px(9.))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .text_size(px(13.))
                    .text_color(if on { p.ink } else { p.muted })
                    .cursor_pointer()
                    .when(on, |d| d.bg(p.hairline).font_weight(FontWeight::MEDIUM))
                    // On both: an item with no hover style never learns that the pointer left it.
                    .hover(|st| st.bg(if on { p.hairline } else { p.wash }).text_color(p.ink))
                    .child(icon(glyph, 15.))
                    .child(tr(name))
                    .on_click(cx.listener(move |b, _, w, cx| {
                        b.settings_section = id.to_string();
                        b.settings_find.update(cx, |s, cx| s.set_value("", w, cx));
                        cx.notify();
                    }))
            }));
        let body = div()
            .id("settings-body")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .px(px(40.))
            .py(px(26.))
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(560.))
                    .flex()
                    .flex_col()
                    .gap(px(22.))
                    .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(title))
                    .when(empty, |d| d.child(div().text_size(px(13.)).text_color(p.muted).child(tr("Try another word, like “glass”, “keywords” or “sleep”."))))
                    .children(boxes.into_iter().map(|(group, rows)| {
                        let n = rows.len();
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .when(!group.is_empty(), |d| {
                                d.child(div().px(px(2.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(p.muted).child(tr(&group).to_string()))
                            })
                            .child(
                                div()
                                    .rounded(px(12.))
                                    .border_1()
                                    .border_color(p.hairline)
                                    .bg(p.card)
                                    .flex()
                                    .flex_col()
                                    .children(rows.into_iter().enumerate().map(move |(i, r)| {
                                        div().when(i + 1 < n, |d| d.border_b_1().border_color(p.hairline)).child(r)
                                    })),
                            )
                    })),
            );
        div().size_full().bg(p.ground).when(self.carded(), |d| d.rounded(px(9.))).flex().text_color(p.ink).child(nav).child(body).into_any_element()
    }

    /// Every setting: its section, its group, its words for "Find a setting", and how to draw it.
    fn settings_entries(&self, p: &Pal, cx: &mut Context<Self>) -> Vec<SettingEntry> {
        let s = self.settings.clone();
        let input = |key: &str| self.settings_inputs.iter().find(|(k, _)| k == key).map(|(_, i)| i.clone());
        let box_row = |i: Entity<gpui_kit::component::input::InputState>| div().mt(px(8.)).h(px(32.)).px(px(8.)).rounded(px(8.)).bg(p.ground).border_1().border_color(p.faint).flex().items_center().child(Input::new(&i).appearance(false).small()).into_any_element();
        let mut out: Vec<SettingEntry> = vec![];
        // The program as this build calls it.
        let program = &format!("{} --mcp", antarjala_core::brand::ID);
        let mut add = |section, group, title: &str, desc: &str, below: bool, control: AnyElement| {
            out.push(SettingEntry { section, group, title: tr(title).into(), desc: fill(desc, &[]).replace("antarjala --mcp", program), words: format!("{title} {desc} {group} {}", tr(group)), below, control: Some(control), lead: None });
        };

        // General
        let engines: Vec<(String, String)> =
            address::ENGINES.iter().map(|e| (e.0.to_string(), e.1.to_string())).chain([("custom".into(), "Custom".into())]).collect();
        let mut engine = vec![choices("engine", &engines, &s.engine, p, cx, |b, v| b.settings.engine = v)];
        if s.engine == "custom" {
            engine.extend(input("custom_engine").map(box_row));
        }
        add("general", "Search", "Search engine", "Where words typed in the field are searched", true, div().children(engine).into_any_element());
        let mut kws: Vec<AnyElement> = vec![];
        for (i, k) in s.keywords.iter().enumerate() {
            let word = k.keyword.clone();
            let del = button(("del-kw", i), "Delete", p, cx, move |b, _, cx| {
                b.settings.keywords.retain(|x| x.keyword != word);
                antarjala_core::sync::mark_keyword_deleted(&word);
                b.save_soon(cx);
            });
            kws.push(div().h(px(28.)).flex().items_center().gap(px(10.)).text_size(px(13.)).child(div().w(px(60.)).font_weight(FontWeight::MEDIUM).child(k.keyword.clone())).child(div().flex_1().text_color(p.muted).truncate().child(address::keyword_name(&k.template))).child(del).into_any_element());
        }
        if let (Some(w), Some(t)) = (input("kw_word"), input("kw_template")) {
            let field = |i: Entity<gpui_kit::component::input::InputState>| div().h(px(30.)).px(px(8.)).rounded(px(8.)).bg(p.ground).border_1().border_color(p.faint).flex().items_center().child(Input::new(&i).appearance(false).small());
            kws.push(div().mt(px(6.)).flex().items_center().gap(px(6.)).child(field(w).w(px(80.))).child(field(t).flex_1()).child(button("add-kw", "Add", p, cx, |b, w, cx| b.add_keyword(w, cx))).into_any_element());
        }
        add("general", "Search", "Site keywords", "Type a keyword and words, like “yt cats”, to search that site directly", true, div().flex().flex_col().children(kws).into_any_element());
        let mine = fill("This desktop's ({name})", &[("name", lang::name(&lang::system()))]);
        let mut langs: Vec<(String, String)> = vec![("".into(), mine), ("en".into(), "English".into())];
        langs.extend(lang::LANGS.iter().map(|l| (l.0.to_string(), l.1.to_string())));
        add("general", "Language", "Language", "The language of menus, buttons and messages", true, choices("language", &langs, &s.language, p, cx, |b, v| b.settings.language = v));
        add("general", "Language", "Translate pages to", "Translate Page sends the page's address to Google", true, choices("translate", &langs, &s.translate_to, p, cx, |b, v| b.settings.translate_to = v));
        add("general", "Other browsers", "Bring in bookmarks", "From another browser on this computer, or from the HTML file any browser can export. Ones you already have stay as they are", true, div().mt(px(8.)).flex().flex_wrap().gap(px(6.)).children(self.marks_buttons(p, cx)).into_any_element());
        add("general", "Other browsers", "Save bookmarks to a file", "An HTML file that any browser can bring in", false, icon_button("marks-save", "download", "Choose where…", p, cx, |b, _, cx| crate::vault::take_out(b, false, cx)).into_any_element());
        add("general", "Links", "Peek at links", "Shift-click a link to see it in a card over the page", false, toggle("set-peek", s.peek, p, cx, |b, _, _| b.settings.peek = !b.settings.peek));

        // Appearance
        let themes = [("system", "System"), ("light", "Light"), ("dark", "Dark")].map(|(a, b)| (a.to_string(), b.to_string()));
        add("appearance", "Window", "Light or dark", "System follows your desktop", false, choices("theme", &themes, &s.theme, p, cx, |b, v| b.settings.theme = v));
        add("appearance", "Window", "Glass", "What is behind the window shows through the column and the frame, blurred", false, toggle("set-glass", s.glass, p, cx, |b, _, _| b.settings.glass = !b.settings.glass));
        if s.glass {
            let clears = [("0", "Tinted"), ("0.5", "Half"), ("1", "Clear")].map(|(a, b)| (a.to_string(), b.to_string()));
            let clear_now = if s.glass_clear <= 0.25 { "0" } else if s.glass_clear >= 0.75 { "1" } else { "0.5" };
            add("appearance", "Window", "Transparency", "How much of the desktop shows through", false, choices("clear", &clears, clear_now, p, cx, |b, v| b.settings.glass_clear = v.parse().unwrap_or(0.5)));
        }
        add("appearance", "Pages", "Darken pages that stay light", "In dark mode, pages with no dark look of their own are darkened", false, toggle("set-dusk", s.dusk, p, cx, |b, _, _| b.settings.dusk = !b.settings.dusk));
        let sizes = [("phone", "Default"), ("large", "Large"), ("larger", "Larger"), ("largest", "Largest")].map(|(a, b)| (a.to_string(), b.to_string()));
        add("appearance", "Reading", "Text size", "The app's words and the pages, larger for easier reading", true, choices("text-size", &sizes, &s.text_size, p, cx, |b, v| b.settings.text_size = v));
        add("appearance", "Reading", "Easier to read pages", "A plain font, with more room between letters, words and lines. It can help with dyslexia", false, toggle("set-easy-read", s.easy_read, p, cx, |b, _, _| b.settings.easy_read = !b.settings.easy_read));
        add("appearance", "Reading", "Fewer distractions", "Nothing on a page moves or plays until you tap it, and the app keeps still", false, toggle("set-calm", s.calm, p, cx, |b, _, _| b.settings.calm = !b.settings.calm));
        let walls = [("none", "Off"), ("colour", "A colour"), ("gradient", "A gradient"), ("picture", "A picture")].map(|(a, b)| (a.to_string(), b.to_string()));
        let mut wall = vec![choices("wall", &walls, &s.wall, p, cx, |b, v| b.settings.wall = v)];
        match s.wall.as_str() {
            "gradient" => wall.push(swatch_row("grad", GRADIENTS.iter().map(|g| (g.0.to_string(), g.1, rgb(g.2).into(), Some(rgb(g.3).into()))).collect(), gradient_name(&s.wall_value), p, cx)),
            "colour" => wall.push(swatch_row("swatch", SWATCHES.iter().map(|c| (c.0.to_string(), c.1, colour(c.0).unwrap(), None)).collect(), &s.wall_value.trim().to_uppercase(), p, cx)),
            _ => {}
        }
        if s.wall == "colour" || s.wall == "picture" {
            wall.extend(input("wall_value").map(box_row));
        }
        add("appearance", "Background", "Behind a blank tab", "Pastel, noir, or a picture of your own", true, div().flex().flex_col().gap(px(4.)).children(wall).into_any_element());
        if s.wall != "none" {
            let strengths = [("1", "100%"), ("0.7", "70%"), ("0.4", "40%")].map(|(a, b)| (a.to_string(), b.to_string()));
            let strength_now = if s.wall_strength >= 0.85 { "1" } else if s.wall_strength >= 0.55 { "0.7" } else { "0.4" };
            add("appearance", "Background", "Strength", "How strongly the background shows", false, choices("strength", &strengths, strength_now, p, cx, |b, v| b.settings.wall_strength = v.parse().unwrap_or(1.)));
            add("appearance", "Background", "Behind the column too", "On a blank tab, with Glass off", false, toggle("set-behind", s.wall_behind, p, cx, |b, _, _| b.settings.wall_behind = !b.settings.wall_behind));
        }

        // Tabs
        let where_now = if s.layout == "top" { "top" } else { s.side_position.as_str() };
        add("tabs", "Window", "Tabs", "Across the top, or down a side as a column", true, pictures("layout", &[("top", "Top"), ("left", "Left"), ("right", "Right")], where_now, p, cx, |b, v| {
            if v == "top" {
                b.settings.layout = "top".into();
            } else {
                b.settings.layout = "side".into();
                b.settings.side_position = v;
            }
        }));
        add("tabs", "Window", "The page", "As a card leaves a little room around the page, with rounded corners", true, pictures("page", &[("card", "As a card"), ("edge", "Edge to edge")], if s.page_card { "card" } else { "edge" }, p, cx, |b, v| b.settings.page_card = v == "card"));
        let side_modes = [("expanded", "Expanded"), ("compact", "Icons only")].map(|(a, b)| (a.to_string(), b.to_string()));
        add("tabs", "Window", "Sidebar", "Full column with titles, or a slim icon rail", false, choices("sidebar", &side_modes, if s.side_compact { "compact" } else { "expanded" }, p, cx, |b, v| {
            b.settings.side_compact = v == "compact";
        }));
        add("tabs", "Window", "Hide the column until the pointer reaches the edge", "The page takes the whole window", false, toggle("set-hides", s.side_hides, p, cx, |b, _, _| {
            b.settings.side_hides = !b.settings.side_hides;
            b.side_shown = false;
        }));
        add("tabs", "Window", "Always show the address bar", "Shows a compact address and security bar at the top of the sidebar", false, toggle("set-addrbar", s.show_address_bar, p, cx, |b, _, _| b.settings.show_address_bar = !b.settings.show_address_bar));
        add("tabs", "Window", "Show how far you've read", "The tab in front fills as you scroll down its page", false, toggle("set-reading", s.shows_reading, p, cx, |b, _, _| b.settings.shows_reading = !b.settings.shows_reading));
        add("tabs", "New tab", "Hide the New tab row", "Open a new tab with the keyboard or the plus instead", false, toggle("set-newtab", s.hide_new_tab_row, p, cx, |b, _, _| b.settings.hide_new_tab_row = !b.settings.hide_new_tab_row));
        add("tabs", "New tab", "Site tiles on a new tab", "The sites in the Home folder of your bookmarks", false, toggle("set-tiles", s.tiles, p, cx, |b, _, _| b.settings.tiles = !b.settings.tiles));

        // Browsing
        let sleeps = [("15", "{n} min"), ("30", "{n} min"), ("60", "An hour"), ("0", "Never")].map(|(a, b)| (a.to_string(), fill(b, &[("n", a)])));
        add("browsing", "Memory", "Put tabs to sleep after", "A sleeping tab frees its memory and wakes when you open it", false, choices("sleep", &sleeps, &s.sleep_minutes.to_string(), p, cx, |b, v| b.settings.sleep_minutes = v.parse().unwrap_or(30)));
        add("browsing", "Memory", "Keep selected sites awake", "Sites you mark under their address never sleep", false, toggle("set-awake", s.keep_awake, p, cx, |b, _, _| b.settings.keep_awake = !b.settings.keep_awake));
        if let Some(i) = input("space") {
            let names = self.spaces.iter().map(|s| s.name.clone()).collect::<Vec<_>>().join(", ");
            add("browsing", "Spaces", "This space's name", &fill("Spaces: {names}. Switch with {keys}", &[("names", &names), ("keys", shortcut("⌃1–9", "Alt+1–9"))]), true, box_row(i));
        }
        add("browsing", "Spaces", "Separate cookies per space", "Keep Work and Personal sign-ins isolated in each space", false, toggle("set-containers", s.space_containers, p, cx, |b, _, _| b.settings.space_containers = !b.settings.space_containers));

        // Downloads
        let folder = store::downloads();
        let goes = if s.download_folder.is_empty() || folder == std::path::Path::new(&s.download_folder) {
            fill("Files you download go to {folder}", &[("folder", &folder.to_string_lossy())])
        } else {
            fill("{folder} isn't there now, so files go to {other}", &[("folder", &s.download_folder), ("other", &folder.to_string_lossy())])
        };
        let places = div()
            .mt(px(8.))
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .child(icon_button("dl-choose", "folder", "Choose folder…", p, cx, |b, _, cx| crate::vault::choose_downloads(b, cx)))
            .when(!s.download_folder.is_empty(), |d| {
                d.child(icon_button("dl-usual", "reload", "Use the usual folder", p, cx, |b, w, cx| {
                    b.settings.download_folder.clear();
                    b.settings_changed(w, cx);
                }))
            });
        add("downloads", "Downloads", "Save files to", &goes, true, places.into_any_element());
        add("downloads", "Downloads", "Ask where to save each file", "You pick the place and name for every download. Files an agent downloads go to the folder above", false, toggle("set-dl-ask", s.download_ask, p, cx, |b, _, _| b.settings.download_ask = !b.settings.download_ask));
        let lists = [("keep", "Until I clear it"), ("quit", "Until I close the browser")].map(|(a, b)| (a.to_string(), b.to_string()));
        add("downloads", "Downloads", "Keep the list of downloads", "Only the list is cleared. The files stay where they are", true, choices("dl-list", &lists, if s.download_forget { "quit" } else { "keep" }, p, cx, |b, v| b.settings.download_forget = v == "quit"));

        // Privacy
        let paused = if s.shield_paused.is_empty() { tr("none").into() } else { s.shield_paused.join(", ") };
        add("privacy", "Blocking", "Block ads and trackers", &fill("Paused on: {sites}. Pause it for a site under its address ({keys})", &[("sites", &paused), ("keys", shortcut("⌘L", "Ctrl+L"))]), false, toggle("set-shield", s.shield, p, cx, |b, _, _| b.settings.shield = !b.settings.shield));
        add("privacy", "Data", "Cookies and site data", "Clearing signs you out of sites", false, button("clear-data", "Clear data", p, cx, |b, _, cx| {
            if let Some(v) = b.spaces.iter().flat_map(|s| s.tabs.iter()).find_map(|t| t.view.clone()) {
                let _ = v.read(cx).raw().clear_all_browsing_data();
            }
            b.note("Cookies and site data cleared", cx);
        }).into_any_element());

        // Passwords, Extensions
        let keepers = [
            ("browser", "This browser"),
            ("bitwarden", "Bitwarden / Vaultwarden"),
            ("app", "A password manager app"),
            ("extension", "A password manager extension"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()));
        add("passwords", "", "Who keeps your passwords", "Choose a password manager to have it save and fill sign-ins instead", true, choices("keeper", &keepers, &s.passwords, p, cx, |b, v| b.settings.passwords = v));
        let keeper_kind = crate::vault::keeper(&s);
        let shown = keeper_kind != crate::vault::Keeper::Extension;
        if keeper_kind == crate::vault::Keeper::App {
                let own = if crate::vault::APPS.iter().any(|a| a.0 == s.password_app) { s.password_app.clone() } else { "own".into() };
                let mut apps: Vec<(String, String)> = crate::vault::APPS.iter().map(|a| (a.0.to_string(), a.1.to_string())).collect();
                apps.push(("own".into(), "Your own adapter".into()));
                let what = match own.as_str() {
                    "keepassxc" => "KeePassXC on this computer, with no extension",
                    "rbw" => "Through rbw, with any Bitwarden server, Vaultwarden included. It unlocks in its own window",
                    "pass" => "The standard Unix password manager, in browserpass's layout: site/user",
                    _ => "A program that answers list, get, save and unlock, as SPEC.md's Password managers describes",
                };
                add("passwords", "", "Which app", what, true, choices("keeper-app", &apps, &own, p, cx, |b, v| b.settings.password_app = if v == "own" { String::new() } else { v }));
                if own == "own" {
                    if let Some(i) = input("password_app_path") {
                        add("passwords", "", "Your adapter", "Its full path. Only this box can set it", true, div().flex().items_center().gap(px(6.)).child(div().flex_1().child(box_row(i))).child(button("pw-use", "Use", p, cx, |b, w, cx| {
                            let typed = b.settings_inputs.iter().find(|(k, _)| k == "password_app_path").map(|(_, i)| i.read(cx).value().trim().to_string()).unwrap_or_default();
                            if std::path::Path::new(&typed).is_absolute() && std::path::Path::new(&typed).is_file() {
                                b.settings.password_app = typed;
                                b.settings_changed(w, cx);
                                b.note("Your adapter is set", cx);
                            } else {
                                b.note("That isn't the full path of a file", cx);
                            }
                        })).into_any_element());
                    }
                }
                if own == "keepassxc" {
                    add("passwords", "", "Connect", KEEPASSXC_HOW, false, icon_button("pw-connect", "key", "Connect", p, cx, |b, _, cx| crate::vault::connect(b, cx)).into_any_element());
                }
                add("passwords", "", "Check the connection", "Asks the app whether it is set up and unlocked", false, icon_button("pw-check", "check", "Check", p, cx, |b, _, cx| crate::vault::check(b, cx)).into_any_element());
        }
        let seconds: Vec<(String, String)> = [("", "None"), ("bitwarden", "Bitwarden / Vaultwarden")]
            .into_iter()
            .chain(crate::vault::APPS.iter().map(|a| (a.0, a.1)))
            .filter(|a| a.0.is_empty() || a.0 != s.passwords && (s.passwords != "app" || a.0 != s.password_app))
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        let second = seconds.iter().find(|a| a.0 == s.password_second).map(|a| a.0.clone()).unwrap_or_default();
        if shown {
            let what = if keeper_kind == crate::vault::Keeper::Browser {
                "One more place to look. It's asked only when you choose it under a sign-in field"
            } else {
                "One more place to look, before this browser's own vault. Each is asked only when you choose it under a sign-in field"
            };
            add("passwords", "", "Look here second", what, true, choices("keeper-second", &seconds, &second, p, cx, |b, v| {
                b.settings.password_second = v;
                crate::vault::passkey_keep_key(b);
            }));
            if let Some(app) = crate::vault::APPS.iter().find(|a| a.0 == second) {
                if app.0 == "keepassxc" {
                    add("passwords", "", "Connect", KEEPASSXC_HOW, false, icon_button("pw-connect-2", "key", "Connect", p, cx, |b, _, cx| crate::vault::as_keeper(b, "second", |b| crate::vault::connect(b, cx))).into_any_element());
                }
                add("passwords", "", "Check the connection", "Asks the app whether it is set up and unlocked", false, icon_button("pw-check-2", "check", "Check", p, cx, |b, _, cx| crate::vault::as_keeper(b, "second", |b| crate::vault::check(b, cx))).into_any_element());
            }
        }
        if matches!(keeper_kind, crate::vault::Keeper::Browser | crate::vault::Keeper::Bitwarden) {
            let saving = [("save", "Save on its own"), ("ask", "Ask each time")].map(|(a, b)| (a.to_string(), b.to_string()));
            add("passwords", "", "When you sign in", "Save new and changed passwords on their own, with Undo, or ask each time", true, choices("saving", &saving, &s.password_saving, p, cx, |b, v| b.settings.password_saving = v));
        }
        if shown {
            let locks = [("5", "5 min"), ("15", "15 min"), ("30", "30 min"), ("60", "An hour"), ("0", "Never")].map(|(a, b)| (a.to_string(), b.to_string()));
            add("passwords", "Security", "Auto-lock vault", "Locks your passwords automatically after you step away", true, choices("vault-lock", &locks, &s.vault_lock_minutes.to_string(), p, cx, |b, v| b.settings.vault_lock_minutes = v.parse().unwrap_or(15)));
            if crate::vault::uses_bitwarden(&s) || antarjala_core::vault::has_master() {
                add("passwords", "Security", "Stay unlocked after a restart", "If your vault was open when the browser closed, it opens again at the next start. Its key is kept in this device's keyring. Off, every start asks for the master password", false, toggle("set-stay-open", s.vault_stay_open, p, cx, |b, _, _| {
                    b.settings.vault_stay_open = !b.settings.vault_stay_open;
                    crate::vault::stay_open_changed(b);
                }));
            }
            let clips = [("15", "15 s"), ("30", "30 s"), ("60", "60 s")].map(|(a, b)| (a.to_string(), b.to_string()));
            add("passwords", "Security", "Clipboard auto-clear", "Clears a copied password from the clipboard after a short time", false, choices("vault-clip", &clips, &s.vault_clipboard_seconds.to_string(), p, cx, |b, v| b.settings.vault_clipboard_seconds = v.parse().unwrap_or(30)));
            if keeper_kind == crate::vault::Keeper::Browser && !crate::native::NATIVE_PASSKEYS {
                add("passwords", "Security", "Ask for the master password for passkeys", "Off, your yes on the card is enough", false, toggle("set-passkey-password", s.passkey_password, p, cx, |b, _, _| b.settings.passkey_password = !b.settings.passkey_password));
            }
            add("passwords", "Security", "HTTPS only", "Fill passwords on secure https sites only", false, toggle("set-https-only", s.vault_require_https, p, cx, |b, _, _| b.settings.vault_require_https = !b.settings.vault_require_https));
        }
        // The one in use, the second, and the browser's own, which is always there.
        let mut kinds = vec![keeper_kind];
        if shown {
            if second == "bitwarden" {
                kinds.push(crate::vault::Keeper::Bitwarden);
            }
            if keeper_kind != crate::vault::Keeper::Browser {
                kinds.push(crate::vault::Keeper::Browser);
            }
        }
        for kind in kinds {
        match kind {
            crate::vault::Keeper::Browser => {
                let unlocked = crate::vault::open_now(cx, |_, _| {});
                let has_master = antarjala_core::vault::has_master();
                let hr = antarjala_core::vault::health_report();
                let status_line = if unlocked {
                    if hr.weak > 0 || hr.reused > 0 {
                        fill("{n} saved logins. {w} short, {r} reused.", &[("n", &hr.total.to_string()), ("w", &hr.weak.to_string()), ("r", &hr.reused.to_string())])
                    } else {
                        fill("{n} saved logins, encrypted on this device", &[("n", &hr.total.to_string())])
                    }
                } else if has_master {
                    tr("Locked. Enter your master password to unlock").to_string()
                } else if crate::vault::asking() {
                    tr("Checking…").to_string()
                } else {
                    tr(antarjala_core::vault::CLOSED).to_string()
                };
                let mut acts = div().flex().items_center().gap(px(6.));
                if crate::vault::refused() {
                    acts = acts.child(icon_button("pw-again", "reload", "Try again", p, cx, |_, _, cx| crate::vault::ask_again(cx)));
                }
                if unlocked {
                    acts = acts
                        .children((kind == keeper_kind).then(|| icon_button("show-pw", "key", "Show", p, cx, |b, w, cx| b.open_panel("passwords", w, cx))))
                        .child(icon_button("gen-pw", "plus", "Generate", p, cx, |b, _, cx| {
                            let pw = antarjala_core::crypto::generate_password(20, true, true, true, true);
                            crate::vault::copy_secret(b, pw, cx);
                        }))
                        .child(icon_button("gen-words", "plus", "Passphrase", p, cx, |b, _, cx| crate::vault::copy_secret(b, antarjala_core::crypto::generate_passphrase(6), cx)))
                        .child(icon_button("lock-pw", "lock", "Lock", p, cx, |b, _, cx| crate::vault::lock_all(b, cx)));
                }
                add("passwords", "Local vault", "Saved passwords", &status_line, false, acts.into_any_element());
                if unlocked {
                    let (say, row) = self.bring_row(p, cx);
                    add("passwords", "Local vault", "Bring in passwords", &say, false, row);
                    add("passwords", "Local vault", "Save passwords to a file", "For another browser or password manager. The file isn't locked: anyone who opens it can read your passwords. Passkeys stay here", false, icon_button("logins-save", "download", "Choose where…", p, cx, |b, _, cx| crate::vault::take_out(b, true, cx)).into_any_element());
                }
                if !unlocked && has_master {
                    if let Some(i) = input("vault_master") {
                        add("passwords", "Local vault", "Unlock vault", "Enter your master password", true, div().flex().items_center().gap(px(6.)).child(div().flex_1().child(box_row(i))).child(icon_button("unlock-pw", "key", "Unlock", p, cx, |b, w, cx| {
                            let pw = b.settings_inputs.iter().find(|(k, _)| k == "vault_master").map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                            b.sync_input("vault_master", "", w, cx);
                            crate::vault::self_vault_unlock(b, pw, cx);
                        })).into_any_element());
                    }
                } else if let Some(i_new) = input("vault_master_new").filter(|_| unlocked) {
                    let cur_opt = if has_master { input("vault_master") } else { None };
                    let mut col = div().flex().flex_col().gap(px(6.));
                    if let Some(ic) = cur_opt {
                        col = col.child(box_row(ic));
                    }
                    col = col.child(div().flex().items_center().gap(px(6.)).child(div().flex_1().child(box_row(i_new))).child(icon_button("set-master-pw", "lock", "Set", p, cx, |b, w, cx| {
                        let cur = b.settings_inputs.iter().find(|(k, _)| k == "vault_master").map(|(_, i)| i.read(cx).value().to_string()).filter(|s| !s.is_empty());
                        let next = b.settings_inputs.iter().find(|(k, _)| k == "vault_master_new").map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                        b.sync_input("vault_master", "", w, cx);
                        b.sync_input("vault_master_new", "", w, cx);
                        crate::vault::self_vault_set_master(b, cur, next, cx);
                    })));
                    add("passwords", "Local vault", "Master password", "Lock your saved passwords with a master password", true, col.into_any_element());
                }
            }
            crate::vault::Keeper::Bitwarden => {
                let bw = antarjala_core::bitwarden::status();
                let presets = [
                    ("https://vault.bitwarden.com", "Bitwarden US"),
                    ("https://vault.bitwarden.eu", "Bitwarden EU"),
                    // Any other address: your own server.
                    ("", "Custom"),
                ];
                let own = !presets.iter().any(|(url, _)| *url == s.bitwarden_server);
                let say = (!self.bw_say.is_empty()).then(|| div().child(probe("bw-say")).relative().text_size(px(12.)).text_color(p.ink).child(self.bw_say.clone()));
                let preset_row = div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.))
                    .children(presets.iter().enumerate().map(|(i, &(url, label))| {
                        let on = if url.is_empty() { own } else { s.bitwarden_server == url };
                        let url = url.to_string();
                        keyed(div().id(("bw-preset", i)), p)
                            .relative()
                            .child(probe(format!("choice bw-preset {label}")))
                            .px(px(10.))
                            .py(px(4.))
                            .rounded(px(8.))
                            .text_size(px(12.))
                            .cursor_pointer()
                            .bg(if on { p.ink } else { p.wash })
                            .text_color(if on { p.ground } else { p.ink })
                            .when(!on, |d| d.hover(|st| st.bg(p.hairline)))
                            .child(tr(label).to_string())
                            .on_click(cx.listener(move |b, _, w, cx| {
                                b.settings.bitwarden_server = url.clone();
                                crate::vault::bw_reset(b);
                                b.sync_input("bw_server", &url, w, cx);
                                b.settings_changed(w, cx);
                            }))
                    }));
                let mut srv = div().flex().flex_col().gap(px(6.)).child(preset_row);
                if let Some(i) = input("bw_server") {
                    srv = srv.child(div().relative().child(probe("bw-server")).child(box_row(i)));
                }
                if let Some(i) = input("bw_ca_pem") {
                    srv = srv.child(box_row(i));
                }
                add("passwords", "Bitwarden", "Server URL", "Sign in directly to Bitwarden or your own Vaultwarden server, with no extension", true, srv.into_any_element());
                if !crate::native::NATIVE_PASSKEYS {
                    add("passwords", "Bitwarden", "Ask for the master password for passkeys", "Off, your yes is enough, even while Bitwarden is locked: its key is then kept in this device's keyring", false, toggle("set-passkey-password", s.passkey_password, p, cx, |b, _, _| {
                        b.settings.passkey_password = !b.settings.passkey_password;
                        crate::vault::passkey_keep_key(b);
                    }));
                }
                if bw.connected {
                    let line = if bw.unlocked {
                        fill("Signed in as {email} ({n} logins)", &[("email", &bw.email), ("n", &bw.count.to_string())])
                    } else {
                        fill("Signed in as {email} (locked)", &[("email", &bw.email)])
                    };
                    let mut acts = div().flex().items_center().gap(px(6.));
                    if bw.unlocked {
                        acts = acts
                            .children((kind == keeper_kind).then(|| icon_button("show-pw", "key", "Show", p, cx, |b, w, cx| b.open_panel("passwords", w, cx))))
                            .child(icon_button("bw-sync", "reload", "Sync", p, cx, |b, _, cx| crate::vault::bw_sync(b, cx)))
                            .child(icon_button("bw-lock", "lock", "Lock", p, cx, |b, _, cx| crate::vault::lock_all(b, cx)));
                    }
                    acts = acts.child(icon_button("bw-out", "trash", "Sign out", p, cx, |b, _, cx| crate::vault::bw_logout(b, cx)));
                    add("passwords", "Bitwarden", "Account", &line, false, acts.into_any_element());
                    if !bw.unlocked {
                        if let Some(i) = input("bw_password") {
                            let line = div().flex().items_center().gap(px(6.)).child(div().flex_1().relative().child(probe("bw-password")).child(box_row(i))).child(icon_button("bw-unlock", "key", "Unlock", p, cx, crate::vault::bw_submit));
                            add("passwords", "Bitwarden", "Unlock Bitwarden", "Enter your master password to unlock saved logins offline", true, div().flex().flex_col().gap(px(6.)).child(line).children(say).into_any_element());
                        }
                    }
                } else {
                    let mut form = div().flex().flex_col().gap(px(6.));
                    if let Some(i) = input("bw_email") {
                        form = form.child(div().relative().child(probe("bw-email")).child(box_row(i)));
                    }
                    // Once the server asks for a code, that is all that is left to type.
                    let (key, name) = if self.bw_two_factor.is_empty() { ("bw_password", "bw-password") } else { ("bw_2fa", "bw-code") };
                    if let Some(i) = input(key) {
                        form = form.child(div().relative().child(probe(name)).child(box_row(i)));
                    }
                    form = form.children(say).child(icon_button("bw-login", "check", "Sign in", p, cx, crate::vault::bw_submit).self_start().when(self.bw_busy, |d| d.opacity(0.5)));
                    add("passwords", "Bitwarden", "Sign in", "Your master password stays on this device. Only a proof of it is sent to sign in.", true, form.into_any_element());
                }
            }
            crate::vault::Keeper::Extension => add("passwords", "", "Add your manager's extension", "Bitwarden, 1Password, Proton Pass or KeePassXC-Browser, from the Chrome Web Store. {app} won't offer to save or fill on its own. Pages already open pick this up when reloaded", false, button("pw-store", "Open the store", p, cx, |b, w, cx| {
                let t = b.new_tab("https://chromewebstore.google.com/search/password%20manager", false, Some(b.active()));
                b.select(t, w, cx);
            }).into_any_element()),
            crate::vault::Keeper::App => {}
        }
        }
        // Sync (zero-server E2E encrypted: Cloud, iCloud+, Folder, WebDAV, and local NAS)
        let sync_st = antarjala_core::sync::status();
        let sync_modes = [
            ("off", "Off"),
            ("folder", "Folder"),
            ("gdrive", "Google Drive"),
            ("onedrive", "OneDrive"),
            ("icloud", "iCloud+"),
            ("dropbox", "Dropbox"),
            ("webdav", "WebDAV"),
            ("sftp", "SSH / SFTP"),
            ("ftp", "FTP / FTPS"),
            ("smb", "SMB"),
            ("nfs", "NFS"),
        ]
        .map(|(a, b)| (a.to_string(), b.to_string()));
        let (at, place) = (self.sync_at, self.sync_place());
        let kept = self.settings.sync_place(at);
        if sync_st.configured {
            let named = |n: usize| sync_modes.iter().find(|m| m.0 == s.sync_place(n).mode).map(|m| tr(&m.1).to_string()).unwrap_or_default();
            let mut spots: Vec<(String, String)> = (0..=s.sync_more.len()).map(|n| (n.to_string(), format!("{}. {}", n + 1, named(n)))).collect();
            if spots.len() < store::SYNC_PLACES {
                spots.push((spots.len().to_string(), "Add a backup".into()));
            }
            let ink = p.ink;
            let away = sync_st.places.iter().enumerate().filter(|(_, p)| p.mode != "off" && !p.error.is_empty());
            let away: Vec<_> = away.map(|(n, p)| div().text_size(px(12.)).text_color(ink).child(fill("Sync place {n} couldn't be reached: {why}", &[("n", &(n + 1).to_string()), ("why", tr(&p.error))]))).collect();
            let row = div().flex().flex_col().gap(px(6.)).child(choices("sync-place", &spots, &at.to_string(), p, cx, |b, v| b.sync_show(v.parse().unwrap_or(0)))).children(away);
            add("sync", "Encrypted sync", "Sync places", "Up to three, each with a full encrypted copy, in case one is lost or away", true, row.into_any_element());
        }
        add(
            "sync",
            "Encrypted sync",
            "Sync method",
            "Encrypts bookmarks, keywords, hidden items and open tabs on this device before syncing",
            true,
            choices("sync-mode", &sync_modes, &place.mode, p, cx, |b, v| {
                // Off lets a place go once there are others; the only one keeps what was typed for it.
                if v == "off" && b.settings.sync_more.is_empty() && b.sync_at == 0 {
                    b.settings.sync_mode = v;
                    b.sync_show(0);
                } else if v == "off" {
                    b.sync_let_go();
                } else {
                    b.sync_status_msg.clear();
                    b.sync_change(|p| p.mode = v);
                }
            }),
        );
        if place.mode != "off" {
            let mut form = div().flex().flex_col().gap(px(6.));
            let boxes: &[&str] = match place.mode.as_str() {
                "folder" | "icloud" => &["sync_folder"],
                "gdrive" | "onedrive" | "dropbox" => &["sync_oauth_client_id", "sync_oauth_client_secret", "sync_oauth_token"],
                "webdav" => &["sync_webdav_url", "sync_webdav_user", "sync_webdav_pass"],
                "sftp" => &["sync_nas_host", "sync_nas_port", "sync_nas_user", "sync_nas_pass", "sync_ssh_key", "sync_nas_path"],
                "ftp" => &["sync_nas_host", "sync_nas_port", "sync_nas_user", "sync_nas_pass", "sync_nas_path"],
                "smb" => &["sync_nas_host", "sync_nas_share", "sync_nas_user", "sync_nas_pass", "sync_nas_path"],
                _ => &["sync_nas_host", "sync_nas_share", "sync_nas_path"],
            };
            // This device's name and the passphrase are the same for every place, so they are asked with the first.
            let ends: &[&str] = if at == 0 { &["sync_passphrase"] } else { &[] };
            let starts: &[&str] = if at == 0 { &["sync_device_name"] } else { &[] };
            for key in starts.iter().chain(boxes).chain(ends) {
                if let Some(i) = input(key) {
                    form = form.child(div().relative().child(probe(*key)).child(box_row(i)));
                }
            }
            let is_oauth = matches!(place.mode.as_str(), "gdrive" | "onedrive" | "dropbox");
            let acts = div()
                .flex()
                .flex_wrap()
                .gap(px(6.))
                .when(is_oauth, |d| {
                    d.child(icon_button("sync-oauth", "globe", "Connect account", p, cx, |b, w, cx| {
                        b.start_sync_oauth(w, cx);
                    }))
                })
                .child(icon_button("sync-save", "check", "Save & sync", p, cx, |b, w, cx| {
                    let get = |k: &str| b.settings_inputs.iter().find(|(key, _)| key == k).map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                    let cfg = antarjala_core::sync::SyncConfig {
                        place: b.sync_at,
                        mode: b.sync_place().mode,
                        passphrase: get("sync_passphrase"),
                        folder: get("sync_folder"),
                        webdav_url: get("sync_webdav_url"),
                        webdav_user: get("sync_webdav_user"),
                        webdav_pass: get("sync_webdav_pass"),
                        oauth_client_id: get("sync_oauth_client_id"),
                        oauth_client_secret: get("sync_oauth_client_secret"),
                        oauth_token: get("sync_oauth_token"),
                        nas_host: get("sync_nas_host"),
                        nas_port: get("sync_nas_port").trim().parse().unwrap_or(0),
                        nas_user: get("sync_nas_user"),
                        nas_pass: get("sync_nas_pass"),
                        nas_share: get("sync_nas_share"),
                        nas_path: get("sync_nas_path"),
                        ssh_key: get("sync_ssh_key"),
                        ftp_tls: b.sync_place().ftp_tls,
                        device_name: get("sync_device_name"),
                        include_vault: b.settings.sync_include_vault,
                    };
                    for secret_k in ["sync_webdav_pass", "sync_oauth_client_secret", "sync_oauth_token", "sync_nas_pass", "sync_passphrase"] {
                        b.sync_input(secret_k, "", w, cx);
                    }
                    match antarjala_core::sync::configure_full(cfg) {
                        Ok(_) => {
                            b.sync_take();
                            b.sync_show(b.sync_at);
                            b.settings_changed(w, cx);
                            b.sync_now(cx);
                        }
                        Err(e) => {
                            b.sync_status_msg = e.clone();
                            b.note(&e, cx);
                        }
                    }
                    cx.notify();
                }))
                .when(sync_st.configured, |d| d.child(icon_button("sync-now", "reload", "Sync now", p, cx, |b, _, cx| b.sync_now(cx))))
                .when(at == 0 && s.sync_more.is_empty() || at <= s.sync_more.len() && sync_st.configured, |d| {
                    let label = if s.sync_more.is_empty() { "Reset" } else { "Remove" };
                    d.child(icon_button("sync-reset", "trash", label, p, cx, |b, w, cx| {
                        b.sync_remove(cx);
                        b.settings_changed(w, cx);
                    }))
                });
            form = form.child(acts);
            let sync_desc = if !self.sync_status_msg.is_empty() {
                self.sync_status_msg.clone()
            } else if let Some(when) = sync_st.places.get(at).map(|p| p.last_sync).filter(|t| *t > 0 && kept == place) {
                fill("Last copied here {when}", &[("when", &ago(when))])
            } else {
                match place.mode.as_str() {
                    "gdrive" | "onedrive" | "dropbox" => tr("Sign in with OAuth PKCE or paste an access token. Only encrypted snapshots are uploaded.").to_string(),
                    "icloud" => tr("Uses your local iCloud+ Drive folder (leave path blank to auto-detect on Mac/Windows).").to_string(),
                    "sftp" => tr("Syncs over SSH/SFTP using your SSH key or password. Credentials stay private on this device.").to_string(),
                    "ftp" => tr("Connects directly over explicit FTPS (TLS) or FTP on trusted LANs.").to_string(),
                    "smb" => tr("Auto-detects mounted SMB shares or connects with smbclient / Windows UNC.").to_string(),
                    "nfs" => tr("Auto-detects mounted NFS exports or uses the local mount path you enter.").to_string(),
                    _ => tr("Use any synced folder (Syncthing, Nextcloud, Drive) or a self-hosted WebDAV server.").to_string(),
                }
            };
            add("sync", "Encrypted sync", "Setup", &sync_desc, true, form.into_any_element());
            if place.mode == "ftp" {
                add("sync", "Encrypted sync", "Require FTPS (TLS)", "Encrypt FTP control and data connections with TLS", false, toggle("set-sync-ftps", place.ftp_tls, p, cx, |b, _, _| b.sync_change(|p| p.ftp_tls = !p.ftp_tls)));
            }
            let sync_ints = [("0", "Manual"), ("5", "5 min"), ("15", "15 min"), ("30", "30 min"), ("60", "60 min")].map(|(a, b)| (a.to_string(), b.to_string()));
            add(
                "sync",
                "Encrypted sync",
                "Auto-sync interval",
                "Automatically sync encrypted snapshots in the background",
                false,
                choices("sync-interval", &sync_ints, &s.sync_interval_minutes.to_string(), p, cx, |b, v| {
                    b.settings.sync_interval_minutes = v.parse().unwrap_or(15);
                }),
            );
            add("sync", "Encrypted sync", "Include encrypted vault", "Sync vault.enc alongside bookmarks. It stays encrypted with your master password", false, toggle("set-sync-vault", s.sync_include_vault, p, cx, |b, _, _| b.settings.sync_include_vault = !b.settings.sync_include_vault));
            if !self.other_devices.is_empty() {
                let mut dev_box = div().flex().flex_col().gap(px(6.));
                for (di, dev) in self.other_devices.iter().enumerate() {
                    let mut list = div().flex().flex_col().gap(px(2.));
                    list = list.child(div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).child(dev.device_name.clone()));
                    for (ti, tab) in dev.tabs.iter().take(6).enumerate() {
                        let url = tab.url.clone();
                        list = list.child(
                            div()
                                .id(("sync-tab", di * 100 + ti))
                                .px(px(8.))
                                .py(px(4.))
                                .rounded(px(6.))
                                .cursor_pointer()
                                .hover(|st| st.bg(p.wash))
                                .text_size(px(12.))
                                .text_color(p.ink)
                                .truncate()
                                .child(if tab.title.is_empty() { tab.url.clone() } else { tab.title.clone() })
                                .on_click(cx.listener(move |b, _, w, cx| {
                                    let id = b.new_tab("", false, None);
                                    b.load(id, &url, w, cx);
                                })),
                        );
                    }
                    dev_box = dev_box.child(list);
                }
                add("sync", "Devices", "Tabs from other devices", "Open any tab from your other synced devices", true, dev_box.into_any_element());
            }
        }

        // AI & Agent (BYOK / Local AI + built-in MCP server)
        add("ai", "AI Assistant", "Enable AI assistant", "Summarize pages, ask questions, or tidy tabs. Off until switched on", false, toggle("set-ai", s.ai_enabled, p, cx, |b, _, _| b.settings.ai_enabled = !b.settings.ai_enabled));
        if s.ai_enabled {
            let provs = [("ollama", "Ollama (Local)"), ("gemini", "Gemini"), ("openai", "OpenAI"), ("anthropic", "Anthropic"), ("openrouter", "OpenRouter")].map(|(a, b)| (a.to_string(), b.to_string()));
            add("ai", "AI Assistant", "Provider", "Run locally with Ollama or bring your own API key", true, choices("ai-provider", &provs, &s.ai_provider, p, cx, |b, v| {
                b.settings.ai_endpoint = antarjala_core::ai::default_endpoint(&v).into();
                b.settings.ai_model = antarjala_core::ai::default_model(&v).into();
                b.settings.ai_provider = v;
            }));
            let mut ai_form = div().flex().flex_col().gap(px(6.));
            if let Some(i) = input("ai_endpoint") {
                ai_form = ai_form.child(box_row(i));
            }
            if let Some(i) = input("ai_model") {
                ai_form = ai_form.child(box_row(i));
            }
            if let Some(i) = input("ai_api_key") {
                ai_form = ai_form.child(box_row(i));
            }
            let has_ai_key = antarjala_core::ai::has_key(&s.ai_provider);
            let ai_acts = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(6.))
                .child(icon_button("ai-save-key", "key", "Save key", p, cx, |b, w, cx| {
                    let key = b.settings_inputs.iter().find(|(k, _)| k == "ai_api_key").map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                    let prov = b.settings.ai_provider.clone();
                    b.sync_input("ai_api_key", "", w, cx);
                    match antarjala_core::ai::set_key(&prov, &key) {
                        Ok(()) => {
                            if key.trim().is_empty() {
                                b.note("API key cleared", cx);
                            } else {
                                b.note("API key saved privately", cx);
                            }
                        }
                        Err(e) => b.note(&e, cx),
                    }
                }))
                .when(has_ai_key, |d| {
                    d.child(div().px(px(7.)).py(px(2.)).rounded(px(6.)).bg(p.wash).text_size(px(11.5)).text_color(rgb(LAGOON)).child(tr("Key saved")))
                })
                .child(icon_button("ai-open", "sparkles", "Open AI Assistant", p, cx, |b, w, cx| b.open_panel("ai", w, cx)));
            ai_form = ai_form.child(ai_acts);
            add("ai", "AI Assistant", "Connection", "Your API key is kept on this device where only you can read it. It's never synced.", true, ai_form.into_any_element());
        }
        add("ai", "Agent / MCP", "Enable MCP server", "Lets Claude Code, Cursor, or Antigravity work in background tabs via antarjala --mcp", false, toggle("set-mcp", s.mcp_enabled, p, cx, |b, _, _| {
            b.settings.mcp_enabled = !b.settings.mcp_enabled;
            if b.settings.mcp_enabled {
                crate::mcp::start_live_server();
            } else {
                b.agent_active = None;
            }
        }));
        add("ai", "Agent / MCP", "Allow page clicks and typing", "Password fields, private tabs, and Settings are always blocked", false, toggle("set-mcp-act", s.mcp_allow_interact, p, cx, |b, _, _| b.settings.mcp_allow_interact = !b.settings.mcp_allow_interact));
        // Its description is the address itself, there to be read and copied.
        if let Some(at) = crate::mcp::http_address().filter(|_| s.mcp_enabled) {
            let copied = at.clone();
            let acts = div()
                .flex()
                .gap(px(6.))
                .child(icon_button("mcp-addr", "copy", "Copy address", p, cx, move |b, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                    b.note("Address copied", cx);
                }))
                .child(icon_button("mcp-addr-config", "key", "Copy config with key", p, cx, |b, _, cx| {
                    if let Some(c) = crate::mcp::http_config() {
                        crate::vault::copy_secret(b, c, cx);
                    }
                }));
            add("ai", "Agent / MCP", "Server address", &at, false, acts.into_any_element());
        }
        add(
            "ai",
            "Agent / MCP",
            "Client config",
            "Paste into Claude Code, Cursor, or Antigravity to connect via antarjala --mcp",
            false,
            icon_button("mcp-copy", "copy", "Copy MCP config", p, cx, |b, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(Browser::mcp_config_snippet()));
                b.note("MCP config copied", cx);
            })
            .into_any_element(),
        );

        // Extensions
        add("extensions", "Get extensions", "Chrome Web Store", "Choose an extension there, then Add to {app} at the top of its page", false, button("open-store", "Open the store", p, cx, |b, w, cx| {
            let t = b.new_tab("https://chromewebstore.google.com/", false, Some(b.active()));
            b.select(t, w, cx);
        }).into_any_element());
        let field = |i: Entity<gpui_kit::component::input::InputState>| div().flex_1().h(px(30.)).px(px(8.)).rounded(px(8.)).bg(p.ground).border_1().border_color(p.faint).flex().items_center().child(Input::new(&i).appearance(false).small());
        if let Some(i) = input("ext_store") {
            add("extensions", "Get extensions", "Add by link", "Paste an extension's store link or its 32-letter id", true, div().flex().items_center().gap(px(6.)).child(field(i)).child(button("ext-add", "Add", p, cx, |b, _, cx| {
                let typed = b.settings_inputs.iter().find(|(k, _)| k == "ext_store").map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                crate::ext::add_from_store(b, &typed, cx);
            })).into_any_element());
        }
        if let Some(i) = input("ext_folder") {
            add("extensions", "Get extensions", "Load from a folder", "An unpacked extension you are making or were given", true, div().flex().items_center().gap(px(6.)).child(field(i)).child(button("ext-load", "Load", p, cx, |b, w, cx| {
                let typed = b.settings_inputs.iter().find(|(k, _)| k == "ext_folder").map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default();
                crate::ext::add_folder(b, &typed, w, cx);
            })).into_any_element());
        }
        let mut inst: Vec<SettingEntry> = vec![];
        for (i, e) in self.exts.list.iter().enumerate() {
            let on = e.info.enabled;
            let (id1, id2, id3, id4, id5) = (e.info.id.clone(), e.info.id.clone(), e.info.id.clone(), e.info.id.clone(), e.info.id.clone());
            let options = e.manifest["options_ui"]["page"].is_string() || e.manifest["options_page"].is_string();
            let mut controls: Vec<AnyElement> = vec![];
            if on && !e.popup.is_empty() {
                controls.push(button(("ext-open", i), "Open", p, cx, move |b, w, cx| crate::ext::click(b, &id3, w, cx)).into_any_element());
            }
            if on && options {
                controls.push(button(("ext-options", i), "Options", p, cx, move |b, w, cx| {
                    let packet = format!(r#"{{"token":"{}","ext":"{}","op":"runtime.options","n":0}}"#, b.exts.token, id4);
                    crate::ext::message(b, crate::ext::Ctx::Popup(id4.clone()), &packet, w, cx);
                }).into_any_element());
            }
            controls.push(button(("ext-pin", i), if e.info.pinned { "Unpin" } else { "Pin" }, p, cx, move |b, _, cx| crate::ext::set_pinned(b, &id2, cx)).into_any_element());
            controls.push(button(("ext-remove", i), "Remove", p, cx, move |b, _, cx| ask_remove(b, &id5, cx)).into_any_element());
            let sw = keyed(div().id(("ext-on", i)), p)
                .w(px(34.))
                .h(px(20.))
                .p(px(2.))
                .rounded_full()
                .cursor_pointer()
                .bg(if on { p.ink } else { p.off })
                .hover(|st| st.opacity(0.85))
                .flex()
                .when(on, |d| d.justify_end())
                .child(div().size(px(16.)).rounded_full().bg(p.ground))
                .on_click(cx.listener(move |b, _, w, cx| crate::ext::set_enabled(b, &id1, !on, w, cx)));
            controls.push(sw.into_any_element());
            let what = match (e.info.from_store, on) {
                (true, true) => "Version {v}, from the Chrome Web Store",
                (true, false) => "Version {v}, from the Chrome Web Store. Turned off",
                (false, true) => "Version {v}, loaded from a folder",
                (false, false) => "Version {v}, loaded from a folder. Turned off",
            };
            let desc = fill(what, &[("v", &e.info.version)]);
            inst.push(SettingEntry {
                section: "extensions",
                group: "Installed",
                title: e.info.name.clone(),
                words: format!("{} {desc}", e.info.name),
                desc,
                below: false,
                control: Some(div().flex().items_center().gap(px(6.)).children(controls).into_any_element()),
                lead: Some(div().size(px(24.)).flex().items_center().justify_center().child(mark(e.icon.clone(), &address::letter(&e.info.name, ""), 16., p, false)).into_any_element()),
            });
        }
        if self.exts.list.is_empty() {
            inst.push(SettingEntry { section: "extensions", group: "Installed", title: tr("No extensions yet").into(), desc: fill("Open the store, choose one, then Add to {app} at the top of its page", &[]), words: String::new(), below: false, control: None, lead: None });
        }
        add("extensions", "Good to know", "What runs", "Content scripts, popups, background pages, storage, messages and tabs. A few of Chrome's APIs aren't here yet, so an extension that needs them may not work", false, div().into_any_element());

        // About
        for (t, d) in [
            (&*crate::about(), antarjala_core::brand::about()),
            ("The idea", fill("{app} began from Search, the Mac browser by Office Commun (driceroland/Search), and takes it further: other systems, Chrome extensions, agents, sync.", &[])),
            ("Your files", store::home().display().to_string()),
            ("Credits", tr("Reader script and ad-block rules come from Search by Office Commun, MIT licence.").to_string()),
        ] {
            out.push(SettingEntry { section: "about", group: "", title: tr(t).into(), desc: d, words: t.into(), below: false, control: None, lead: None });
        }
        let n = antarjala_core::crash::logs().len();
        let desc = if n == 0 {
            tr("None. If something goes wrong, a log is kept on this device and sent nowhere").to_string()
        } else {
            fill("{n} kept on this device, sent nowhere by themselves. They hold no addresses, pages or passwords", &[("n", &n.to_string())])
        };
        let acts = (n > 0).then(|| {
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(icon_button("crash-copy", "copy", "Copy", p, cx, |b, _, cx| b.copy_crash(cx)))
                .child(icon_button("crash-report", "external-link", "Report…", p, cx, |b, w, cx| b.report_crash(w, cx)))
                .into_any_element()
        });
        out.push(SettingEntry { section: "about", group: "", title: tr("Crash logs").into(), desc, words: "Crash logs report".into(), below: false, control: acts, lead: None });
        // Installed extensions after the ways to get them, before the note (sections keep their own order).
        let note = out.iter().position(|e| e.section == "extensions" && e.group == "Good to know").unwrap_or(out.len());
        out.splice(note..note, inst);
        out
    }
}

// ---- small pieces ----

/// A tab's mark: its icon, or its letter in a small square.
fn mark(picture: Option<std::sync::Arc<Image>>, letter: &str, size: f32, p: &Pal, live: bool) -> AnyElement {
    match picture {
        Some(i) => img(i).size(px(size)).flex_none().into_any_element(),
        None if size > 16. => div().child(letter.to_string()).into_any_element(),
        None => div()
            .size(px(16.))
            .flex_none()
            .rounded(px(4.))
            .bg(if live { p.ground } else { p.wash })
            .text_color(p.muted)
            .text_size(px(9.))
            .font_weight(FontWeight::SEMIBOLD)
            .flex()
            .items_center()
            .justify_center()
            // A blank tab has no site to stand for.
            .child(if letter.is_empty() { icon("search", 11.).into_any_element() } else { letter.to_string().into_any_element() })
            .into_any_element(),
    }
}

fn hit_row(i: usize, title: &str, sub: &str, on: bool, p: &Pal, cx: &mut Context<Browser>) -> impl IntoElement {
    div()
        .id(("hit", i))
        .px(px(10.))
        .py(px(4.))
        .rounded(px(8.))
        .when(on, |d| d.bg(p.wash))
        .hover(|st| st.bg(p.wash))
        .child(div().truncate().child(title.to_string()))
        .when(!sub.is_empty() && sub != title, |d| d.child(div().text_size(px(12.)).text_color(p.muted).truncate().child(sub.to_string())))
        .on_click(cx.listener(move |b, _, w, cx| {
            b.hit = Some(i);
            b.go(w, cx);
        }))
}

fn icon_list_row(
    id: impl Into<ElementId>,
    lead: &str,
    title: &str,
    sub: &str,
    buttons: Vec<AnyElement>,
    p: &Pal,
    cx: &mut Context<Browser>,
    act: impl Fn(&mut Browser, &mut Window, &mut Context<Browser>) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(10.))
        .py(px(5.))
        .rounded(px(8.))
        .hover(|st| st.bg(p.wash))
        .child(div().flex_none().size(px(16.)).flex().items_center().justify_center().text_color(p.muted).child(icon(lead, 14.)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title.to_string()))
                .when(!sub.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(p.muted).truncate().child(sub.to_string()))),
        )
        .children(buttons)
        .on_click(cx.listener(move |b, _, w, cx| act(b, w, cx)))
        .into_any_element()
}

fn list_row(
    id: impl Into<ElementId>,
    title: &str,
    sub: &str,
    buttons: Vec<AnyElement>,
    p: &Pal,
    cx: &mut Context<Browser>,
    act: impl Fn(&mut Browser, &mut Window, &mut Context<Browser>) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(10.))
        .py(px(4.))
        .rounded(px(8.))
        .hover(|st| st.bg(p.wash))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(title.to_string()))
                .when(!sub.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(p.muted).truncate().child(sub.to_string()))),
        )
        .children(buttons)
        .on_click(cx.listener(move |b, _, w, cx| act(b, w, cx)))
        .into_any_element()
}

/// What a button with only a picture does, said when the pointer rests on it.
fn named(name: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |w, cx| Tooltip::new(tr(name).to_string()).text_size(px(12.)).build(w, cx)
}

fn named_owned(name: String) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |w, cx| Tooltip::new(name.clone()).text_size(px(12.)).build(w, cx)
}

/// Reached with Tab, worked with Enter or Space, and ringed only while the keyboard is in use.
fn keyed(d: Stateful<Div>, p: &Pal) -> Stateful<Div> {
    let (ink, gap) = (p.ink, p.ground);
    let ring = |color, spread| BoxShadow { color, offset: point(px(0.), px(0.)), blur_radius: px(0.), spread_radius: px(spread), inset: false };
    d.tab_index(0).focus_visible(move |st| st.shadow(vec![ring(ink, 4.), ring(gap, 2.)]))
}

/// Removing an extension takes what it stored with it, so it is asked first.
fn ask_remove(b: &mut Browser, id: &str, cx: &mut Context<Browser>) {
    let Some(name) = b.exts.get(id).map(|e| e.info.name.clone()) else { return };
    let id = id.to_string();
    b.offer(&fill("Remove {name} and everything it has stored?", &[("name", &name)]), Some(("Remove", Rc::new(move |b, _, cx| crate::ext::remove(b, &id, true, cx)))), cx);
}

fn icon_button(
    id: impl Into<ElementId>,
    glyph_name: &str,
    label: &str,
    p: &Pal,
    cx: &mut Context<Browser>,
    act: impl Fn(&mut Browser, &mut Window, &mut Context<Browser>) + 'static,
) -> Stateful<Div> {
    keyed(div().id(id), p)
        .flex_none()
        .flex()
        .items_center()
        .gap(px(5.))
        .px(px(9.))
        .py(px(3.))
        .rounded(px(8.))
        .cursor_pointer()
        .bg(p.wash)
        .text_size(px(12.))
        .hover(|st| st.bg(p.faint))
        .relative()
        .child(probe(format!("button {label}")))
        .child(div().flex_none().text_color(p.muted).child(icon(glyph_name, 13.)))
        .child(tr(label).to_string())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |b, _, w, cx| {
            act(b, w, cx);
            cx.notify();
        }))
}

fn button(
    id: impl Into<ElementId>,
    label: &str,
    p: &Pal,
    cx: &mut Context<Browser>,
    act: impl Fn(&mut Browser, &mut Window, &mut Context<Browser>) + 'static,
) -> Stateful<Div> {
    keyed(div().id(id), p)
        .flex_none()
        .px(px(10.))
        .py(px(3.))
        .rounded(px(8.))
        .cursor_pointer()
        .bg(p.wash)
        .text_size(px(12.))
        .hover(|st| st.bg(p.faint))
        .relative()
        .child(probe(format!("button {label}")))
        .child(tr(label).to_string())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |b, _, w, cx| {
            act(b, w, cx);
            cx.notify();
        }))
}

/// A button that opens one of the app's own lists or pages.
fn panel_door(id: &'static str, g: &str, label: &'static str, panel: &'static str, size: f32, p: &Pal, cx: &mut Context<Browser>) -> impl IntoElement {
    div()
        .id(id)
        .relative()
        .child(probe(id))
        .size(px(size))
        .rounded(px(7.))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(p.muted)
        .hover(|st| st.bg(p.hover).text_color(p.ink))
        .child(icon(g, 15.))
        .tooltip(named(label))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |b, _, w, cx| b.open_panel(panel, w, cx)))
}

fn glyph(
    id: &'static str,
    g: &str,
    p: &Pal,
    cx: &mut Context<Browser>,
    act: impl Fn(&mut Browser, &mut Window, &mut Context<Browser>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .size(px(24.))
        .rounded(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(p.muted)
        .hover(|st| st.bg(p.hover))
        .child(icon(g, 14.))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |b, _, w, cx| act(b, w, cx)))
}

/// The drawn icon set: a 16 px grid, 1.5 px strokes, round caps and joins. Each takes the
/// colour of the text around it. One mark per door, row and sign, in place of text glyphs.
/// The palette's one accent: what is selected, and the page in use in a split.
pub const LAGOON: u32 = 0x7799a5;

pub fn icon(name: &str, size: f32) -> Icon {
    let body = match name {
        "back" => r#"<path d="M10.04 12.08L5.96 8L10.04 3.92"/>"#,
        "forward" => r#"<path d="M5.96 12.08L10.04 8L5.96 3.92"/>"#,
        "reload" => r#"<path d="M13.4 8A5.4 5.4 0 1 1 8 2.6C9.512 2.6 10.958 3.2 12.044 4.244L13.4 5.6M13.4 2.6L13.4 5.6L10.4 5.6"/>"#,
        "split" => r#"<path d="M3.8 2.6L12.2 2.6A1.2 1.2 0 0 1 13.4 3.8L13.4 12.2A1.2 1.2 0 0 1 12.2 13.4L3.8 13.4A1.2 1.2 0 0 1 2.6 12.2L2.6 3.8A1.2 1.2 0 0 1 3.8 2.6ZM8 2.6L8 13.4"/>"#,
        "sparkles" => r#"<path d="M7.41 2.488A0.6 0.6 0 0 1 8.59 2.488L9.22 5.823A1.2 1.2 0 0 0 10.177 6.78L13.512 7.41A0.6 0.6 0 0 1 13.512 8.59L10.177 9.22A1.2 1.2 0 0 0 9.22 10.177L8.59 13.512A0.6 0.6 0 0 1 7.41 13.512L6.78 10.177A1.2 1.2 0 0 0 5.823 9.22L2.488 8.59A0.6 0.6 0 0 1 2.488 7.41L5.823 6.78A1.2 1.2 0 0 0 6.78 5.823ZM12.8 2L12.8 4.4M14 3.2L11.6 3.2M4.4 12.8A1.2 1.2 0 1 1 2 12.8A1.2 1.2 0 1 1 4.4 12.8Z"/>"#,
        "bot" => r#"<path d="M8 5.6L8 3.2L5.6 3.2M4.4 5.6L11.6 5.6A1.2 1.2 0 0 1 12.8 6.8L12.8 11.6A1.2 1.2 0 0 1 11.6 12.8L4.4 12.8A1.2 1.2 0 0 1 3.2 11.6L3.2 6.8A1.2 1.2 0 0 1 4.4 5.6ZM2 9.2L3.2 9.2M12.8 9.2L14 9.2M9.8 8.6L9.8 9.8M6.2 8.6L6.2 9.8"/>"#,
        "cloud" => r#"<path d="M11.3 12.2L6.2 12.2A4.2 4.2 0 1 1 10.226 6.8L11.3 6.8A2.7 2.7 0 1 1 11.3 12.2Z"/>"#,
        "compare" => r#"<path d="M5.6 4.4A1.8 1.8 0 1 1 2 4.4A1.8 1.8 0 1 1 5.6 4.4ZM8 4.4L11 4.4A1.2 1.2 0 0 1 12.2 5.6L12.2 9.8M9.8 6.2L8 4.4L9.8 2.6M14 11.6A1.8 1.8 0 1 1 10.4 11.6A1.8 1.8 0 1 1 14 11.6ZM8 11.6L5 11.6A1.2 1.2 0 0 1 3.8 10.4L3.8 6.2M6.2 9.8L8 11.6L6.2 13.4"/>"#,
        "tidy" => r#"<path d="M3.2 2.6L6.2 2.6A0.6 0.6 0 0 1 6.8 3.2L6.8 6.2A0.6 0.6 0 0 1 6.2 6.8L3.2 6.8A0.6 0.6 0 0 1 2.6 6.2L2.6 3.2A0.6 0.6 0 0 1 3.2 2.6ZM9.8 2.6L12.8 2.6A0.6 0.6 0 0 1 13.4 3.2L13.4 6.2A0.6 0.6 0 0 1 12.8 6.8L9.8 6.8A0.6 0.6 0 0 1 9.2 6.2L9.2 3.2A0.6 0.6 0 0 1 9.8 2.6ZM9.8 9.2L12.8 9.2A0.6 0.6 0 0 1 13.4 9.8L13.4 12.8A0.6 0.6 0 0 1 12.8 13.4L9.8 13.4A0.6 0.6 0 0 1 9.2 12.8L9.2 9.8A0.6 0.6 0 0 1 9.8 9.2ZM3.2 9.2L6.2 9.2A0.6 0.6 0 0 1 6.8 9.8L6.8 12.8A0.6 0.6 0 0 1 6.2 13.4L3.2 13.4A0.6 0.6 0 0 1 2.6 12.8L2.6 9.8A0.6 0.6 0 0 1 3.2 9.2Z"/>"#,
        "sidebar" => r#"<path d="M3.8 2.6L12.2 2.6A1.2 1.2 0 0 1 13.4 3.8L13.4 12.2A1.2 1.2 0 0 1 12.2 13.4L3.8 13.4A1.2 1.2 0 0 1 2.6 12.2L2.6 3.8A1.2 1.2 0 0 1 3.8 2.6ZM6.2 2.6L6.2 13.4"/>"#,
        "sidebar-right" => r#"<path d="M3.8 2.6L12.2 2.6A1.2 1.2 0 0 1 13.4 3.8L13.4 12.2A1.2 1.2 0 0 1 12.2 13.4L3.8 13.4A1.2 1.2 0 0 1 2.6 12.2L2.6 3.8A1.2 1.2 0 0 1 3.8 2.6ZM9.8 2.6L9.8 13.4"/>"#,
        "panel-right-close" => r#"<path d="M3.8 2.6L12.2 2.6A1.2 1.2 0 0 1 13.4 3.8L13.4 12.2A1.2 1.2 0 0 1 12.2 13.4L3.8 13.4A1.2 1.2 0 0 1 2.6 12.2L2.6 3.8A1.2 1.2 0 0 1 3.8 2.6ZM9.8 2.6L9.8 13.4M5.6 6.2L7.4 8L5.6 9.8"/>"#,
        "shield-alert" => r#"<path d="M12.8 8.6C12.8 11.6 10.7 13.1 8.204 13.97A0.6 0.6 0 0 1 7.802 13.964C5.3 13.1 3.2 11.6 3.2 8.6L3.2 4.4A0.6 0.6 0 0 1 3.8 3.8C5 3.8 6.5 3.08 7.544 2.168A0.702 0.702 0 0 1 8.456 2.168C9.506 3.086 11 3.8 12.2 3.8A0.6 0.6 0 0 1 12.8 4.4ZM8 5.6L8 8M8 10.4L8.006 10.4"/>"#,
        "shield-check" => r#"<path d="M12.8 8.6C12.8 11.6 10.7 13.1 8.204 13.97A0.6 0.6 0 0 1 7.802 13.964C5.3 13.1 3.2 11.6 3.2 8.6L3.2 4.4A0.6 0.6 0 0 1 3.8 3.8C5 3.8 6.5 3.08 7.544 2.168A0.702 0.702 0 0 1 8.456 2.168C9.506 3.086 11 3.8 12.2 3.8A0.6 0.6 0 0 1 12.8 4.4ZM6.2 8L7.4 9.2L9.8 6.8"/>"#,
        "external-link" => r#"<path d="M9.8 2.6L13.4 2.6L13.4 6.2M6.8 9.2L13.4 2.6M11.6 8.6L11.6 12.2A1.2 1.2 0 0 1 10.4 13.4L3.8 13.4A1.2 1.2 0 0 1 2.6 12.2L2.6 5.6A1.2 1.2 0 0 1 3.8 4.4L7.4 4.4"/>"#,
        "plus" => r#"<path d="M3.24 8L12.76 8M8 3.24L8 12.76"/>"#,
        "more" => r#"<path d="M3.2 8h.01M8 8h.01M12.8 8h.01" stroke-width="2.4"/>"#,
        "close" => r#"<path d="M11.96 4.04L4.04 11.96M4.04 4.04L11.96 11.96"/>"#,
        "home" => r#"<path d="M9.8 13.4L9.8 8.6A0.6 0.6 0 0 0 9.2 8L6.8 8A0.6 0.6 0 0 0 6.2 8.6L6.2 13.4M2.6 6.8A1.2 1.2 0 0 1 3.025 5.883L7.225 2.283A1.2 1.2 0 0 1 8.775 2.283L12.975 5.883A1.2 1.2 0 0 1 13.4 6.8L13.4 12.2A1.2 1.2 0 0 1 12.2 13.4L3.8 13.4A1.2 1.2 0 0 1 2.6 12.2Z"/>"#,
        "bookmark" => r#"<path d="M11 2.6A1.2 1.2 0 0 1 12.2 3.8L12.2 12.8A0.6 0.6 0 0 1 11.302 13.321L8.595 11.774A1.2 1.2 0 0 0 7.405 11.774L4.698 13.321A0.6 0.6 0 0 1 3.8 12.8L3.8 3.8A1.2 1.2 0 0 1 5 2.6Z"/>"#,
        "download" => r#"<path d="M8 9.8L8 2.6M13.4 9.8L13.4 12.2A1.2 1.2 0 0 1 12.2 13.4L3.8 13.4A1.2 1.2 0 0 1 2.6 12.2L2.6 9.8M5 6.8L8 9.8L11 6.8"/>"#,
        "puzzle" => r#"<path d="M10 3.51A0.59 0.59 0 0 0 10.991 3.23A1.475 1.475 0 1 1 12.77 5.009A0.59 0.59 0 0 0 12.49 6L13.483 6.993A1.424 1.424 0 0 1 13.483 9.007L12.49 10A0.59 0.59 0 0 1 11.499 9.72A1.475 1.475 0 1 0 9.72 11.499A0.59 0.59 0 0 1 10 12.49L9.007 13.483A1.424 1.424 0 0 1 6.993 13.483L6 12.49A0.59 0.59 0 0 0 5.009 12.77A1.475 1.475 0 1 1 3.23 10.991A0.59 0.59 0 0 0 3.51 10L2.517 9.007A1.424 1.424 0 0 1 2.517 6.993L3.51 6A0.59 0.59 0 0 1 4.501 6.28A1.475 1.475 0 1 0 6.28 4.501A0.59 0.59 0 0 1 6 3.51L6.993 2.517A1.424 1.424 0 0 1 9.007 2.517Z"/>"#,
        "settings" => r#"<path d="M6.579 3.203A1.427 1.427 0 0 1 9.421 3.203A1.427 1.427 0 0 0 11.446 4.371A1.427 1.427 0 0 1 12.867 6.831A1.427 1.427 0 0 0 12.867 9.168A1.427 1.427 0 0 1 11.446 11.628A1.427 1.427 0 0 0 9.421 12.796A1.427 1.427 0 0 1 6.579 12.796A1.427 1.427 0 0 0 4.554 11.628A1.427 1.427 0 0 1 3.133 9.168A1.427 1.427 0 0 0 3.133 6.831A1.427 1.427 0 0 1 4.553 4.371A1.427 1.427 0 0 0 6.578 3.203ZM9.83 8A1.83 1.83 0 1 1 6.17 8A1.83 1.83 0 1 1 9.83 8Z"/>"#,
        "search" => r#"<path d="M13.4 13.4L10.796 10.796M12.2 7.4A4.8 4.8 0 1 1 2.6 7.4A4.8 4.8 0 1 1 12.2 7.4Z"/>"#,
        "lock-open" => r#"<path d="M3.8 7.4L12.2 7.4A1.2 1.2 0 0 1 13.4 8.6L13.4 12.8A1.2 1.2 0 0 1 12.2 14L3.8 14A1.2 1.2 0 0 1 2.6 12.8L2.6 8.6A1.2 1.2 0 0 1 3.8 7.4ZM5 7.4L5 5A3 3 0 0 1 10.94 4.4"/>"#,
        "down" => r#"<path d="M3.92 5.96L8 10.04L12.08 5.96"/>"#,
        "up" => r#"<path d="M12.08 10.04L8 5.96L3.92 10.04"/>"#,
        "right" => r#"<path d="M5.96 12.08L10.04 8L5.96 3.92"/>"#,
        "pen" => r#"<path d="M13.413 4.939A0.59 0.59 0 0 0 11.061 2.587L3.187 10.463A1.18 1.18 0 0 0 2.892 10.952L2.112 13.52A0.295 0.295 0 0 0 2.48 13.887L5.048 13.108A1.18 1.18 0 0 0 5.538 12.815ZM9.77 3.87L12.13 6.23"/>"#,
        "tabs" => r#"<path d="M6.82 5.64L12.72 5.64A1.18 1.18 0 0 1 13.9 6.82L13.9 12.72A1.18 1.18 0 0 1 12.72 13.9L6.82 13.9A1.18 1.18 0 0 1 5.64 12.72L5.64 6.82A1.18 1.18 0 0 1 6.82 5.64ZM3.28 10.36C2.631 10.36 2.1 9.829 2.1 9.18L2.1 3.28C2.1 2.631 2.631 2.1 3.28 2.1L9.18 2.1C9.829 2.1 10.36 2.631 10.36 3.28"/>"#,
        "globe" => r#"<path d="M13.8 8A5.8 5.8 0 1 1 2.2 8A5.8 5.8 0 1 1 13.8 8ZM8 2.2A8.41 8.41 0 0 0 8 13.8A8.41 8.41 0 0 0 8 2.2M2.2 8L13.8 8"/>"#,
        "key" => r#"<path d="M2.446 11.194A1.18 1.18 0 0 0 2.1 12.029L2.1 13.31A0.59 0.59 0 0 0 2.69 13.9L4.46 13.9A0.59 0.59 0 0 0 5.05 13.31L5.05 12.72A0.59 0.59 0 0 1 5.64 12.13L6.23 12.13A0.59 0.59 0 0 0 6.82 11.54L6.82 10.95A0.59 0.59 0 0 1 7.41 10.36L7.511 10.36A1.18 1.18 0 0 0 8.346 10.014L8.826 9.534A3.835 3.835 0 1 0 6.466 7.174ZM10.655 5.345L10.667 5.345"/>"#,
        "shield" => r#"<path d="M12.8 8.6C12.8 11.6 10.7 13.1 8.204 13.97A0.6 0.6 0 0 1 7.802 13.964C5.3 13.1 3.2 11.6 3.2 8.6L3.2 4.4A0.6 0.6 0 0 1 3.8 3.8C5 3.8 6.5 3.08 7.544 2.168A0.702 0.702 0 0 1 8.456 2.168C9.506 3.086 11 3.8 12.2 3.8A0.6 0.6 0 0 1 12.8 4.4Z"/>"#,
        "info" => r#"<path d="M13.8 8A5.8 5.8 0 1 1 2.2 8A5.8 5.8 0 1 1 13.8 8ZM8 10.32L8 8M8 5.68L8.006 5.68"/>"#,
        "pause" => r#"<path d="M9.86 2.42L11.72 2.42A0.62 0.62 0 0 1 12.34 3.04L12.34 12.96A0.62 0.62 0 0 1 11.72 13.58L9.86 13.58A0.62 0.62 0 0 1 9.24 12.96L9.24 3.04A0.62 0.62 0 0 1 9.86 2.42ZM4.28 2.42L6.14 2.42A0.62 0.62 0 0 1 6.76 3.04L6.76 12.96A0.62 0.62 0 0 1 6.14 13.58L4.28 13.58A0.62 0.62 0 0 1 3.66 12.96L3.66 3.04A0.62 0.62 0 0 1 4.28 2.42Z"/>"#,
        "play" => r#"<path d="M3.66 3.66A1.24 1.24 0 0 1 5.525 2.589L12.963 6.927A1.24 1.24 0 0 1 12.965 9.071L5.525 13.411A1.24 1.24 0 0 1 3.66 12.34Z"/>"#,
        "folder" => r#"<path d="M4.52 9.16L5.39 7.478A1.16 1.16 0 0 1 6.399 6.84L12.64 6.84A1.16 1.16 0 0 1 13.765 8.29L12.872 11.77A1.16 1.16 0 0 1 11.741 12.64L3.36 12.64A1.16 1.16 0 0 1 2.2 11.48L2.2 3.94A1.16 1.16 0 0 1 3.36 2.78L5.622 2.78A1.16 1.16 0 0 1 6.602 3.302L7.072 3.998A1.16 1.16 0 0 0 8.041 4.52L11.48 4.52A1.16 1.16 0 0 1 12.64 5.68L12.64 6.84"/>"#,
        "trash" => r#"<path d="M6.82 7.41L6.82 10.95M9.18 7.41L9.18 10.95M12.13 4.46L12.13 12.72A1.18 1.18 0 0 1 10.95 13.9L5.05 13.9A1.18 1.18 0 0 1 3.87 12.72L3.87 4.46M2.69 4.46L13.31 4.46M5.64 4.46L5.64 3.28A1.18 1.18 0 0 1 6.82 2.1L9.18 2.1A1.18 1.18 0 0 1 10.36 3.28L10.36 4.46"/>"#,
        "copy" => r#"<path d="M6.82 5.64L12.72 5.64A1.18 1.18 0 0 1 13.9 6.82L13.9 12.72A1.18 1.18 0 0 1 12.72 13.9L6.82 13.9A1.18 1.18 0 0 1 5.64 12.72L5.64 6.82A1.18 1.18 0 0 1 6.82 5.64ZM3.28 10.36C2.631 10.36 2.1 9.829 2.1 9.18L2.1 3.28C2.1 2.631 2.631 2.1 3.28 2.1L9.18 2.1C9.829 2.1 10.36 2.631 10.36 3.28"/>"#,
        "lock" => r#"<path d="M3.8 7.4L12.2 7.4A1.2 1.2 0 0 1 13.4 8.6L13.4 12.8A1.2 1.2 0 0 1 12.2 14L3.8 14A1.2 1.2 0 0 1 2.6 12.8L2.6 8.6A1.2 1.2 0 0 1 3.8 7.4ZM5 7.4L5 5A3 3 0 0 1 11 5L11 7.4"/>"#,
        "eye" => r#"<path d="M2.236 8.202A0.58 0.58 0 0 1 2.236 7.798A6.235 6.235 0 0 1 13.764 7.798A0.58 0.58 0 0 1 13.764 8.202A6.235 6.235 0 0 1 2.236 8.202ZM9.74 8A1.74 1.74 0 1 1 6.26 8A1.74 1.74 0 1 1 9.74 8Z"/>"#,
        "passkey" => r#"<path d="M8.4 5A2.4 2.4 0 1 1 3.6 5A2.4 2.4 0 1 1 8.4 5ZM2 13.4A4.1 4.1 0 0 1 8.2 10M13.6 8.6A1.8 1.8 0 1 1 10 8.6A1.8 1.8 0 1 1 13.6 8.6ZM11.8 10.4L11.8 13.8M11.8 12.4L13.2 12.4"/>"#,
        "eye-off" => r#"<path d="M7.265 3.984A6.232 6.232 0 0 1 13.764 7.798A0.58 0.58 0 0 1 13.764 8.201A6.264 6.264 0 0 1 12.927 9.645M9.209 9.252A1.74 1.74 0 0 1 6.748 6.791M11.178 11.189A6.235 6.235 0 0 1 2.236 8.202A0.58 0.58 0 0 1 2.236 7.798A6.235 6.235 0 0 1 4.815 4.815M2.2 2.2L13.8 13.8"/>"#,
        "check" => r#"<path d="M13.12 4.16L6.08 11.2L2.88 8"/>"#,
        "alert" => r#"<path d="M13.643 11.48L9.003 3.36A1.16 1.16 0 0 0 6.985 3.36L2.345 11.48A1.16 1.16 0 0 0 3.36 13.22L12.64 13.22A1.16 1.16 0 0 0 13.643 11.48ZM8 6.26L8 8.58M8 10.9L8.006 10.9"/>"#,
        _ => r#"<circle cx="8" cy="8" r="5.5"/>"#,
    };
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="black" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
    );
    Icon::default().data(svg.as_bytes()).size(px(size)).flex_none()
}

fn switch_row(
    id: impl Into<ElementId>,
    text: &str,
    on: bool,
    p: &Pal,
    cx: &mut Context<Browser>,
    act: impl Fn(&mut Browser, &mut Window, &mut Context<Browser>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .py(px(4.))
        .child(div().flex_1().child(tr(text).to_string()))
        .child(
            div()
                .w(px(30.))
                .h(px(18.))
                .p(px(2.))
                .rounded_full()
                .bg(if on { p.ink } else { p.off })
                .flex()
                .when(on, |d| d.justify_end())
                .child(div().size(px(14.)).rounded_full().bg(p.ground)),
        )
        .on_click(cx.listener(move |b, _, w, cx| {
            act(b, w, cx);
            b.settings_changed(w, cx);
        }))
}

/// An on/off switch on its own (Settings puts it beside its title).
fn toggle(
    id: &'static str,
    on: bool,
    p: &Pal,
    cx: &mut Context<Browser>,
    act: impl Fn(&mut Browser, &mut Window, &mut Context<Browser>) + 'static,
) -> AnyElement {
    keyed(div().id(id), p)
        .relative()
        .child(probe(format!("switch {id}")))
        .w(px(34.))
        .h(px(20.))
        .p(px(2.))
        .rounded_full()
        .cursor_pointer()
        .bg(if on { p.ink } else { p.off })
        .hover(|st| st.opacity(0.85))
        .flex()
        .when(on, |d| d.justify_end())
        .child(div().size(px(16.)).rounded_full().bg(p.ground))
        .on_click(cx.listener(move |b, _, w, cx| {
            act(b, w, cx);
            b.settings_changed(w, cx);
        }))
        .into_any_element()
}

/// One choice of a few, as chips in a row.
const KEEPASSXC_HOW: &str = "In KeePassXC, turn on Settings › Browser Integration. Then connect here and give this browser a name there, once";

fn choices(id: &'static str, options: &[(String, String)], now: &str, p: &Pal, cx: &mut Context<Browser>, set: fn(&mut Browser, String)) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap(px(4.))
        .children(options.iter().enumerate().map(|(i, (value, label))| {
            let on = value == now;
            let value = value.clone();
            keyed(div().id((id, i)), p)
                .relative()
                .child(probe(format!("choice {id} {label}")))
                .px(px(10.))
                .py(px(4.))
                .rounded(px(8.))
                .text_size(px(12.))
                .cursor_pointer()
                .bg(if on { p.ink } else { p.wash })
                .text_color(if on { p.ground } else { p.ink })
                .when(!on, |d| d.hover(|st| st.bg(p.hairline)))
                .child(tr(label).to_string())
                .on_click(cx.listener(move |b, _, w, cx| {
                    set(b, value.clone());
                    b.settings_changed(w, cx);
                }))
        }))
        .into_any_element()
}

impl Browser {
    /// A button for each other browser found on this computer, and one for a file.
    fn marks_buttons(&self, p: &Pal, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut all: Vec<AnyElement> = vec![];
        for (name, marks) in &self.near {
            let (label, from) = (fill("Bring in from {name} ({n})", &[("name", name), ("n", &marks.len().to_string())]), name.clone());
            all.push(
                icon_button(SharedString::from(format!("marks-{name}")), "bookmark", &label, p, cx, move |b, _, cx| {
                    let marks = b.near.iter().find(|(n, _)| *n == from).map(|(_, m)| m.clone()).unwrap_or_default();
                    b.close_panel(cx);
                    crate::vault::marks_add(b, &from, marks, cx);
                })
                .into_any_element(),
            );
        }
        all.push(icon_button("marks-file", "folder", "Choose a file…", p, cx, |b, _, cx| crate::vault::marks_choose(b, cx)).into_any_element());
        all
    }

    /// Settings › Passwords › Bring in passwords: choose the file, see what is in it, add; then the file can go.
    fn bring_row(&self, p: &Pal, cx: &mut Context<Self>) -> (String, AnyElement) {
        let row = div().flex().flex_none().items_center().gap(px(6.));
        let Some(got) = &self.bring else {
            return (
                tr("From a file exported by Google, Apple, 1Password, Dashlane, KeePass, Bitwarden and others. It is read on this device only, and this browser keeps what you add").into(),
                row.child(icon_button("bring", "download", "Choose a file…", p, cx, |b, _, cx| crate::vault::bring_choose(b, cx))).into_any_element(),
            );
        };
        if got.added {
            return (
                tr("That file isn't locked: anyone who opens it can read your passwords").into(),
                row.child(icon_button("bring-delete", "trash", "Delete the file", p, cx, |b, _, cx| crate::vault::bring_delete(b, cx)))
                    .child(icon_button("bring-keep", "check", "Keep it", p, cx, |b, _, cx| {
                        b.bring = None;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let n = |n: usize| n.to_string();
        let mut say = fill("{n} new, {same} already here", &[("n", &n(got.sorted.new)), ("same", &n(got.sorted.same))]);
        if got.sorted.other > 0 {
            say += &format!(". {}", fill("With another password here, which stays: {n}", &[("n", &n(got.sorted.other))]));
        }
        if got.left > 0 {
            say += &format!(". {}", fill("Left out, with no site or no password: {n}", &[("n", &n(got.left))]));
        }
        (
            say,
            // With nothing new, the file is still one anyone can read.
            row.when(got.sorted.new > 0, |d| d.child(icon_button("bring-add", "plus", "Add", p, cx, |b, _, cx| crate::vault::bring_add(b, cx))))
                .when(got.sorted.new == 0, |d| d.child(icon_button("bring-delete", "trash", "Delete the file", p, cx, |b, _, cx| crate::vault::bring_delete(b, cx))))
                .child(icon_button("bring-cancel", "close", "Cancel", p, cx, |b, _, cx| {
                    b.bring = None;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }
}

/// One choice of a few, each a small picture of the window it gives.
fn pictures(id: &'static str, options: &[(&'static str, &'static str)], now: &str, p: &Pal, cx: &mut Context<Browser>, set: fn(&mut Browser, String)) -> AnyElement {
    let (bar, page) = (p.faint, p.ground);
    div()
        .flex()
        .flex_wrap()
        .gap(px(10.))
        .children(options.iter().enumerate().map(|(i, &(value, label))| {
            let on = value == now;
            let inner = div().size_full().flex().gap(px(4.)).p(px(5.));
            let inner = match value {
                "top" => inner.flex_col().child(div().h(px(5.)).rounded(px(2.)).bg(bar)).child(div().flex_1().rounded(px(3.)).bg(page)),
                "left" | "card" => inner.child(div().w(px(16.)).rounded(px(2.)).bg(bar)).child(div().flex_1().rounded(px(if value == "card" { 5. } else { 3. })).bg(page)),
                "right" => inner.child(div().flex_1().rounded(px(3.)).bg(page)).child(div().w(px(16.)).rounded(px(2.)).bg(bar)),
                _ => div().size_full().flex().child(div().w(px(22.)).bg(bar)).child(div().flex_1().bg(page)),
            };
            div()
                .id((id, i))
                .relative()
                .child(probe(format!("picture {id} {label}")))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(5.))
                .cursor_pointer()
                .child(
                    div()
                        .w(px(80.))
                        .h(px(50.))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(p.wash)
                        .border_2()
                        .border_color(if on { p.ink } else { p.hairline })
                        .when(!on, |d| d.hover(|st| st.border_color(p.muted)))
                        .child(inner),
                )
                .child(div().text_size(px(12.)).text_color(if on { p.ink } else { p.muted }).when(on, |d| d.font_weight(FontWeight::SEMIBOLD)).child(tr(label)))
                .on_click(cx.listener(move |b, _, w, cx| {
                    set(b, value.to_string());
                    b.settings_changed(w, cx);
                }))
        }))
        .into_any_element()
}

/// A row of colour samples: click one to make it the background's value. A gradient shows both stops.
fn swatch_row(id: &'static str, items: Vec<(String, &'static str, Hsla, Option<Hsla>)>, now: &str, p: &Pal, cx: &mut Context<Browser>) -> AnyElement {
    div()
        .px(px(10.))
        .py(px(4.))
        .flex()
        .flex_wrap()
        .gap(px(6.))
        .children(items.into_iter().enumerate().map(|(i, (value, name, a, b))| {
            let on = value.eq_ignore_ascii_case(now);
            let fill = match b {
                Some(b) => div().size_full().rounded(px(6.)).bg(linear_gradient(160., linear_color_stop(a, 0.), linear_color_stop(b, 1.))),
                None => div().size_full().rounded(px(6.)).bg(a),
            };
            div()
                .id((id, i))
                .cursor_pointer()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(3.))
                .child(
                    div()
                        .size(px(30.))
                        .p(px(2.))
                        .rounded(px(8.))
                        .border_2()
                        .border_color(if on { p.ink } else { p.hairline })
                        .child(fill),
                )
                .child(div().text_size(px(11.)).text_color(if on { p.ink } else { p.muted }).child(tr(name)))
                .on_click(cx.listener(move |b, _, w, cx| {
                    b.settings.wall_value = value.clone();
                    b.sync_input("wall_value", &value, w, cx);
                    b.settings_changed(w, cx);
                }))
        }))
        .into_any_element()
}

/// The window's edges, for resizing a window that draws its own frame.
fn edges() -> Vec<AnyElement> {
    let e = px(5.);
    let spots: [(ResizeEdge, CursorStyle); 8] = [
        (ResizeEdge::Top, CursorStyle::ResizeUpDown),
        (ResizeEdge::Bottom, CursorStyle::ResizeUpDown),
        (ResizeEdge::Left, CursorStyle::ResizeLeftRight),
        (ResizeEdge::Right, CursorStyle::ResizeLeftRight),
        (ResizeEdge::TopLeft, CursorStyle::ResizeUpLeftDownRight),
        (ResizeEdge::BottomRight, CursorStyle::ResizeUpLeftDownRight),
        (ResizeEdge::TopRight, CursorStyle::ResizeUpRightDownLeft),
        (ResizeEdge::BottomLeft, CursorStyle::ResizeUpRightDownLeft),
    ];
    spots
        .into_iter()
        .map(|(edge, cursor)| {
            let d = div().absolute().cursor(cursor);
            let d = match edge {
                ResizeEdge::Top => d.top_0().left(e).right(e).h(e),
                ResizeEdge::Bottom => d.bottom_0().left(e).right(e).h(e),
                ResizeEdge::Left => d.left_0().top(e).bottom(e).w(e),
                ResizeEdge::Right => d.right_0().top(e).bottom(e).w(e),
                ResizeEdge::TopLeft => d.top_0().left_0().size(e),
                ResizeEdge::TopRight => d.top_0().right_0().size(e),
                ResizeEdge::BottomLeft => d.bottom_0().left_0().size(e),
                ResizeEdge::BottomRight => d.bottom_0().right_0().size(e),
            };
            d.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge)
            })
            .into_any_element()
        })
        .collect()
}

fn matches(words: &str, hay: &str) -> bool {
    let hay = hay.to_lowercase();
    words.split_whitespace().all(|w| hay.contains(&w.to_lowercase()))
}

fn go_to(b: &mut Browser, url: &str, w: &mut Window, cx: &mut Context<Browser>) {
    b.close_panel(cx);
    let here = b.active();
    let blank = b.tab(here).map_or(true, |t| t.url.is_empty());
    let id = if blank { here } else { b.new_tab("", false, None) };
    b.load(id, url, w, cx);
}

fn ago(at: u64) -> String {
    let s = store::now().saturating_sub(at);
    match s {
        0..=59 => tr("just now").into(),
        60..=3599 => fill("{n} min ago", &[("n", &(s / 60).to_string())]),
        3600..=86399 => fill("{n} h ago", &[("n", &(s / 3600).to_string())]),
        _ => fill("{n} days ago", &[("n", &(s / 86400).to_string())]),
    }
}

fn colour(hex: &str) -> Option<Hsla> {
    let h = hex.trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(|v| rgb(v).into())
}

/// The gradients the blank tab can wear, pastel or noir (two stops each). The first is the default.
pub const GRADIENTS: [(&str, &str, u32, u32); 6] = [
    ("wheat", "Wheat", 0xfff8ee, 0xfedab8),
    ("melon", "Melon", 0xfef2dc, 0xffc98f),
    ("lagoon", "Lagoon", 0xd5e3e3, 0x7799a5),
    ("tide", "Tide", 0x82c0cc, 0x16697a),
    ("seaweed", "Seaweed", 0x254a50, 0x0e1f22),
    ("noir", "Noir", 0x1e1e1e, 0x0b0b0b),
];

/// One-click colours for "A colour", from the same palette.
pub const SWATCHES: [(&str, &str); 9] = [
    ("#D5E3E3", "Silver lake"),
    ("#7799A5", "Lagoon"),
    ("#254A50", "Seaweed"),
    ("#FEF2DC", "Wheat"),
    ("#FEDAB8", "Melon"),
    ("#FFF8EE", "Cream"),
    ("#EDE7E3", "Stone"),
    ("#FFA62B", "Amber"),
    ("#131313", "Noir"),
];

/// A gradient's own name, old names (before the palette changed) mapped to their nearest.
pub fn gradient_name(name: &str) -> &'static str {
    match name.trim().to_lowercase().as_str() {
        "sea" => "lagoon",
        "moss" => "tide",
        "dusk" => "seaweed",
        n => GRADIENTS.iter().find(|g| g.0 == n).map_or(GRADIENTS[0].0, |g| g.0),
    }
}

fn gradient(name: &str) -> (u32, u32) {
    let n = gradient_name(name);
    GRADIENTS.iter().find(|g| g.0 == n).map(|g| (g.2, g.3)).unwrap()
}

#[cfg(test)]
mod palette_tests {
    use super::{gradient, gradient_name, GRADIENTS, SWATCHES};

    #[test]
    fn backgrounds_are_pastel_or_noir_and_old_names_still_open() {
        assert_eq!(gradient_name(""), "wheat");
        assert_eq!(gradient_name("dawn"), "wheat");
        assert_eq!(gradient_name("Sea"), "lagoon");
        assert_eq!(gradient_name("moss"), "tide");
        assert_eq!(gradient_name("dusk"), "seaweed");
        assert_eq!(gradient("noir"), (0x1e1e1e, 0x0b0b0b));
        // No purple: in every stop and swatch, blue never leads both red and green by much.
        let purple = |c: u32| {
            let (r, g, b) = ((c >> 16) as i32 & 255, (c >> 8) as i32 & 255, c as i32 & 255);
            b > g + 24 && r > g + 8
        };
        for g in GRADIENTS {
            assert!(!purple(g.2) && !purple(g.3), "{} is purple", g.0);
        }
        for s in SWATCHES {
            assert!(!purple(u32::from_str_radix(&s.0[1..], 16).unwrap()), "{} is purple", s.1);
        }
        assert!(purple(0x4e4376), "the check must catch the old dusk");
    }
}

/// Settings' sections: id, name, icon, and whether a little space comes before it.
const SECTIONS: [(&str, &str, &str, bool); 11] = [
    ("general", "General", "settings", false),
    ("appearance", "Appearance", "pen", false),
    ("tabs", "Tabs", "tabs", false),
    ("browsing", "Browsing", "globe", false),
    ("downloads", "Downloads", "download", false),
    ("privacy", "Privacy", "shield", true),
    ("passwords", "Passwords", "key", false),
    ("sync", "Sync", "cloud", false),
    ("ai", "AI & Agent", "sparkles", false),
    ("extensions", "Extensions", "puzzle", false),
    ("about", "About", "info", true),
];

/// One setting as Settings draws it: its title and a line of what it does, with its control
/// at the right, or under it when the control is wide.
struct SettingEntry {
    section: &'static str,
    group: &'static str,
    title: String,
    desc: String,
    words: String,
    below: bool,
    control: Option<AnyElement>,
    lead: Option<AnyElement>,
}

impl SettingEntry {
    fn make(self, p: &Pal) -> AnyElement {
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(self.title))
            .when(!self.desc.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(p.muted).child(self.desc)));
        let control = self.control;
        let text = match self.lead {
            Some(l) => div().flex_1().min_w_0().flex().items_center().gap(px(12.)).child(div().flex_none().child(l)).child(text),
            None => text,
        };
        let row = div().px(px(14.)).py(px(12.)).flex();
        match control {
            Some(c) if self.below => row.flex_col().gap(px(10.)).child(text).child(c).into_any_element(),
            Some(c) => row.items_center().gap(px(12.)).child(text).child(div().flex_none().child(c)).into_any_element(),
            None => row.child(text).into_any_element(),
        }
    }
}

/// A two-factor code as it is read out: in two halves.
fn spaced(code: &str) -> String {
    let (a, b) = code.split_at(code.len() / 2);
    format!("{a} {b}")
}

/// A two-factor code and the time it has left: the seconds, and a line that runs out. Red for the last five.
/// ponytail: the line takes 30 seconds for a full one; a rarer 60-second code starts to shrink halfway.
fn code_left(code: &str, left: u64, p: &Pal) -> impl IntoElement {
    let ink = if left <= 5 { p.danger } else { p.muted };
    div()
        .relative()
        .child(probe("pw-code"))
        .flex()
        .items_center()
        .gap(px(8.))
        .child(format!("2FA: {}", spaced(code)))
        .child(div().w(px(48.)).h(px(3.)).rounded(px(2.)).bg(p.hairline).child(div().h_full().rounded(px(2.)).bg(ink).w(relative(left.min(30) as f32 / 30.))))
        .child(div().min_w(px(28.)).text_color(ink).child(fill("{n} s", &[("n", &left.to_string())])))
}
