// The column, driven as a hand would: GPUI Kit's headless window, with the
// pointer pressed, moved and let go. No desktop input is faked.

use crate::browser::Browser;
use gpui_kit::test::{TestEventExt, TestWindowExt};
use gpui_kit::{point, px, size, AppContext, Bounds, Entity, Focusable, TestAppContext, WindowBounds, WindowOptions};

fn seeded_home() {
    let home = std::env::temp_dir().join(format!("search-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(home.join("settings.json"), r#"{"glass":false,"shield":false,"language":"en"}"#).unwrap();
    std::fs::write(
        home.join("session.json"),
        r#"{"space":0,"spaces":[{"name":"Home","active":4,"tabs":[
            {"url":"https://p.example/","title":"P","pinned":true},
            {"url":"https://a.example/","title":"A"},
            {"url":"https://b.example/","title":"B"},
            {"url":"https://c.example/","title":"C"},
            {"url":"","title":""}]}]}"#,
    )
    .unwrap();
    std::env::set_var("SEARCH_HOME", &home);
}

/// (title, pinned, in a group) in the column's order: pins, then rows.
fn column(b: &Entity<Browser>, cx: &mut TestAppContext) -> Vec<(String, bool, bool)> {
    b.read_with(cx, |b, _| {
        b.order().into_iter().filter_map(|id| b.tab(id)).map(|t| (t.title.clone(), t.pinned, t.group != 0)).collect()
    })
}

fn row(title: &str, pinned: bool, grouped: bool) -> (String, bool, bool) {
    (title.into(), pinned, grouped)
}

#[gpui_kit::test]
fn tabs_are_dragged_onto_rows_pins_and_group_headings(cx: &mut TestAppContext) {
    seeded_home();
    cx.update(gpui_kit::init);
    let (window, b) = cx.update(|cx| {
        let bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(1000.), px(700.)) };
        let options = WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() };
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| Browser::new(window, cx))).expect("window")
    });
    let window: gpui_kit::AnyWindowHandle = window.into();
    // The column: lights 52 tall, one row of 33 px pins with 10 below, then 28 px rows 2 apart.
    let (x, pin, first_row) = (px(120.), point(px(26.), px(68.)), 95.);
    let at = |i: f32| point(x, px(first_row + i * 30. + 14.));
    // A row's near edge, where a tab is let go to move there; on the middle the two are shown together.
    let edge = |i: f32| point(x, px(first_row + i * 30. + 4.));
    cx.update_window(window, |_, w, cx| w.render_frame(cx)).unwrap();
    assert_eq!(column(&b, cx), vec![row("P", true, false), row("A", false, false), row("B", false, false), row("C", false, false), row("", false, false)]);

    // C let go on A: before it.
    cx.update_window(window, |_, w, cx| w.drag(at(2.), edge(0.), cx)).unwrap();
    assert_eq!(column(&b, cx), vec![row("P", true, false), row("C", false, false), row("A", false, false), row("B", false, false), row("", false, false)]);

    // B let go on the pin: pinned, before it.
    cx.update_window(window, |_, w, cx| w.drag(at(2.), pin, cx)).unwrap();
    assert_eq!(column(&b, cx), vec![row("B", true, false), row("P", true, false), row("C", false, false), row("A", false, false), row("", false, false)]);

    // A in a group of its own; C let go on the group's heading joins it, at its end.
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            let a = b.cur().tabs.iter().find(|t| t.title == "A").unwrap().id;
            b.add_to_new_group(a, w, cx);
            b.finish_rename(cx);
        });
        w.render_frame(cx);
    })
    .unwrap();
    // Rows now: C, the heading (26 tall), A, the blank tab.
    let heading = point(x, px(first_row + 30. + 13.));
    cx.update_window(window, |_, w, cx| w.drag(at(0.), heading, cx)).unwrap();
    assert_eq!(column(&b, cx), vec![row("B", true, false), row("P", true, false), row("A", false, true), row("C", false, true), row("", false, false)]);

    // The group's tab back out onto the blank tab's row: before it, in no group.
    let c_row = point(x, px(first_row + 28. + 2. + 30. + 14.));
    let blank_row = point(x, px(first_row + 28. + 2. + 30. * 2. + 4.));
    cx.update_window(window, |_, w, cx| w.drag(c_row, blank_row, cx)).unwrap();
    assert_eq!(column(&b, cx), vec![row("B", true, false), row("P", true, false), row("A", false, true), row("C", false, false), row("", false, false)]);

    // The + tile on the blank tab takes the keys and keeps them (Home tiles on, the field
    // open as a new tab has it).
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            b.settings.tiles = true;
            b.open_field(crate::browser::Mode::Address, w, cx);
        });
        w.render_frame(cx);
        // The stage is a card now: 8 px in from the top and the right.
        let plus = point(px(612.), px(192.));
        w.pointer_move(plus, None, cx);
        w.pointer_down(plus, gpui_kit::MouseButton::Left, cx);
        w.pointer_up(plus, gpui_kit::MouseButton::Left, cx);
        w.render_frame(cx);
        w.render_frame(cx);
        let typing = b.read(cx).tile.read(cx).focus_handle(cx).is_focused(w);
        assert!(typing, "the + tile's entry has the keys");
    })
    .unwrap();
    assert!(b.read_with(cx, |b, _| b.adding_tile), "the + tile's entry stays open");

    // Hidden sidebar: the window's edge brings it back.
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, _| {
            b.adding_tile = false;
            b.settings.side_hides = true;
        });
        w.render_frame(cx);
        w.pointer_move(point(px(2.), px(300.)), None, cx);
        w.render_frame(cx);
    })
    .unwrap();
    assert!(b.read_with(cx, |b, _| b.side_shown), "the edge strip brings the column back");

    // Compact icons-only rail and Zen folded edge-hover reveal.
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            b.settings.side_hides = false;
            b.side_shown = false;
            b.toggle_compact_side(cx);
        });
        w.render_frame(cx);
        assert!(b.read(cx).settings.side_compact, "compact sidebar mode toggles on");
        b.update(cx, |b, cx| b.toggle_fold(cx));
        w.render_frame(cx);
        assert!(b.read(cx).settings.folded, "fold hides the sidebar");
        w.pointer_move(point(px(2.), px(300.)), None, cx);
        w.render_frame(cx);
        assert!(b.read(cx).side_shown, "hovering the edge reveals a folded sidebar");
        b.update(cx, |b, cx| b.toggle_sidebar_button(cx));
        w.render_frame(cx);
        let st = b.read(cx);
        assert!(!st.settings.folded && !st.settings.side_hides && !st.side_shown, "sidebar button pins it back open");
        b.update(cx, |b, cx| b.toggle_compact_side(cx));
        w.render_frame(cx);
        assert!(!b.read(cx).settings.side_compact, "compact toggles back to expanded");
    })
    .unwrap();

    // Settings is a tab only the app opens: no address, link or extension reaches it.
    use crate::browser::SETTINGS_URL;
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            b.settings.side_hides = false;
            b.open_settings(w, cx);
            let s = b.active();
            assert_eq!(b.tab(s).map(|t| t.url.as_str()), Some(SETTINGS_URL), "Settings opens as a tab");
            b.open_settings(w, cx);
            assert_eq!(b.cur().tabs.iter().filter(|t| t.url == SETTINGS_URL).count(), 1, "a second open selects the same tab");
            b.load(s, "https://example.com/", w, cx);
            assert_eq!(b.tab(s).map(|t| t.url.as_str()), Some(SETTINGS_URL), "nothing navigates Settings away");
            let other = b.new_tab(SETTINGS_URL, false, None);
            assert_eq!(b.tab(other).map(|t| t.url.as_str()), Some(""), "a new tab can't be made at Settings' address");
            b.load(other, SETTINGS_URL, w, cx);
            assert_eq!(b.tab(other).map(|t| t.url.as_str()), Some(""), "a tab can't be sent to Settings");
            assert_eq!(crate::address::destination(SETTINGS_URL, "https://duckduckgo.com/?q=%s", &[]).as_deref().map(|u| u.starts_with("search:")), Some(false), "typing it searches the words");
        });
        w.render_frame(cx);
    })
    .unwrap();
    // Downloads is a tab as well, one of them, that nothing else opens or leads away.
    use crate::browser::DOWNLOADS_URL;
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            b.open_panel("downloads", w, cx);
            let d = b.active();
            assert!(b.panel.is_none(), "Downloads doesn't float");
            assert_eq!(b.tab(d).map(|t| t.url.as_str()), Some(DOWNLOADS_URL), "Downloads opens as a tab");
            b.open_panel("downloads", w, cx);
            assert_eq!(b.cur().tabs.iter().filter(|t| t.url == DOWNLOADS_URL).count(), 1, "a second open selects the same tab");
            b.load(d, "https://example.com/", w, cx);
            assert_eq!(b.tab(d).map(|t| t.url.as_str()), Some(DOWNLOADS_URL), "nothing navigates Downloads away");
            let other = b.new_tab(DOWNLOADS_URL, false, None);
            assert_eq!(b.tab(other).map(|t| t.url.as_str()), Some(""), "a new tab can't be made at Downloads' address");
            b.close(d, w, cx);
            b.reopen(w, cx);
            assert_eq!(b.tab(b.active()).map(|t| t.url.as_str()), Some(DOWNLOADS_URL), "closed, it comes back");
        });
        w.render_frame(cx);
    })
    .unwrap();
    // A blank tab's field stays when something else is clicked; a page loaded in the tab puts it away.
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            b.new_tab_and_field(false, w, cx);
            assert!(b.field_open, "a new tab shows its field");
            b.close_field(cx);
            assert!(b.field_open, "a click elsewhere leaves a blank tab's field in place");
            let t = b.active();
            b.load(t, "https://example.com/", w, cx);
            assert!(!b.field_open, "loading a page puts the field away");
        });
    })
    .unwrap();
    cx.update(|cx| b.update(cx, |b, _| b.release_pages()));

    // C let go on the middle of A's row: A and C share the page, C in front and in A's group.
    cx.update_window(window, |_, w, cx| w.drag(c_row, point(x, px(first_row + 28. + 14.)), cx)).unwrap();
    assert_eq!(column(&b, cx)[..4], vec![row("B", true, false), row("P", true, false), row("A", false, true), row("C", false, true)][..]);
    let shown = |b: &Entity<Browser>, cx: &mut TestAppContext| b.read_with(cx, |b, _| b.shown().iter().map(|id| b.tab(*id).unwrap().title.clone()).collect::<Vec<_>>());
    assert_eq!(shown(&b, cx), ["A", "C"]);

    // Four at most; a pinned tab joining is a pin no longer; what is saved names the tabs by place.
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            let id = |b: &Browser, t: &str| b.cur().tabs.iter().find(|x| x.title == t).unwrap().id;
            let (a, p, pb, blank) = (id(b, "A"), id(b, "P"), id(b, "B"), id(b, ""));
            b.merge(p, a, w, cx);
            b.merge(pb, a, w, cx);
            b.merge(blank, a, w, cx);
            assert_eq!(b.shown().len(), 4);
            assert!(!b.tab(p).unwrap().pinned);
            let s = b.session();
            let kept: Vec<_> = s.spaces[0].splits[0].iter().map(|i| s.spaces[0].tabs[*i].title.clone()).collect();
            assert_eq!(kept, ["A", "C", "P", "B"]);
            // Another tab in front hides the split; back on one of its tabs, all four are there.
            b.select(blank, w, cx);
            assert_eq!(b.shown(), [blank]);
            b.select(a, w, cx);
            assert_eq!(b.shown().len(), 4);
            // Closing leaves the rest together; the last one alone is no split.
            b.close(p, w, cx);
            b.take_out(pb, cx);
            assert_eq!(b.shown().len(), 2);
            b.separate(cx);
            assert_eq!(b.shown(), [a]);
        });
    })
    .unwrap();

    // New tab URL loading dialog stays present in every split combination, panel toggle, and Esc.
    cx.update_window(window, |_, w, cx| {
        b.update(cx, |b, cx| {
            use crate::browser::Mode;
            use crate::keys::Cmd;
            // Clear any loaded tab active state: [New tab] | [New tab]
            let n1 = b.new_tab("", false, None);
            let n2 = b.new_tab("", false, None);
            b.merge(n2, n1, w, cx);
            assert_eq!(b.shown().len(), 2);
            assert!(b.blank_in_front(), "active blank tab in split is blank_in_front");
            assert!(b.field_open && b.mode == Mode::Address, "splitting two blank tabs opens URL dialog");
            b.close_field(cx);
            assert!(b.field_open, "close_field leaves blank split pane URL dialog open");
            b.split_focus(true, w, cx);
            assert_eq!(b.active(), n1);
            assert!(b.field_open && b.mode == Mode::Address, "switching to sibling blank tab keeps URL dialog open");

            // Escape from Mode::Tabs on a blank tab returns to Mode::Address.
            b.open_field(Mode::Tabs, w, cx);
            assert_eq!(b.mode, Mode::Tabs);
            b.run(Cmd::Escape, w, cx);
            assert!(b.field_open && b.mode == Mode::Address, "Escape from tab switcher restores URL dialog on blank tab");

            // Opening and closing a floating panel on a blank tab restores URL dialog.
            b.open_panel("bookmarks", w, cx);
            assert!(b.panel.is_some());
            b.run(Cmd::Escape, w, cx);
            assert!(b.panel.is_none());
            assert!(b.field_open && b.mode == Mode::Address, "closing floating panel restores URL dialog on blank tab");

            // Mixed split: [Loaded] | [New tab] | [New tab]
            let loaded = b.cur().tabs.iter().find(|t| t.title == "A").unwrap().id;
            b.merge(loaded, n1, w, cx);
            assert_eq!(b.shown().len(), 3);
            assert!(!b.field_open, "loaded tab in 3-pane split hides floating URL dialog");
            b.select(n2, w, cx);
            assert!(b.field_open && b.mode == Mode::Address, "selecting blank tab in 3-pane split opens URL dialog");
            b.close_field(cx);
            assert!(b.field_open, "close_field preserves URL dialog on blank tab in 3-pane split");
            b.separate(cx);
        });
        w.render_frame(cx);
    })
    .unwrap();
}
