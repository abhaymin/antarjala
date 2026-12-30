// The browser: Search's Browser/Tab, as one GPUI entity. Tabs are records;
// a tab's page (a WebKit view) is made only when it is first shown.

use crate::lang::{fill, tr};
use crate::address::{self, Hit, Kind, Known};
use crate::keys::Cmd;
use crate::store::{self, Bookmark, Download, HiddenBySite, SavedGroup, SavedSpace, SavedTab, Session, Settings, Visit};
use crate::native;
use crate::web::{self, Link, Web};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use gpui_webview::{WebView, WebViewHandle};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

pub struct Tab {
    pub id: u64,
    pub url: String,
    pub title: String,
    pub pinned: bool,
    pub private: bool,
    pub view: Option<Entity<WebView>>,
    pub handle: Option<WebViewHandle>,
    pub icon: Option<Arc<Image>>,
    pub asked_icon: bool,
    pub used: u64,
    /// The group it is in; 0 for none.
    pub group: u64,
    /// Before Translate Page: the address Show Original goes back to.
    pub original: Option<String>,
    /// The address its page was loaded from, as the engine said when it did. `url` may be ahead of it (a
    /// page still on its way) and follows what the page says of itself; whose page it is, is told by this.
    pub loaded: String,
    /// The page's own ground, as it reported it: what shows at the card's corners.
    pub bg: Option<Rgba>,
    /// How far down its page you are, nought to one (the live row fills with it).
    pub read: f32,
    /// Page loads finished in this tab (the self-test and MCP settle wait on it).
    pub loads: u32,
    /// Tab created/claimed by an MCP agent (runs in background without stealing focus).
    pub agent_owned: bool,
    /// Set to true if the user selects an agent-owned tab directly.
    pub human_took_over: bool,
    /// How many frames of its page still hold something typed: it isn't put to sleep under them.
    pub typed: u32,
    /// Its page's process went (the system took it, or it crashed); the page opens again when next shown.
    pub died: bool,
    /// Times in a row that has happened, and when it last did.
    pub deaths: u32,
    pub fell: u64,
}

impl Tab {
    pub fn new(id: u64, url: &str, title: &str, pinned: bool, private: bool) -> Tab {
        Tab {
            id,
            url: url.into(),
            title: title.into(),
            pinned,
            private,
            view: None,
            handle: None,
            icon: None,
            asked_icon: false,
            used: store::now(),
            group: 0,
            original: None,
            loaded: String::new(),
            bg: None,
            read: 0.,
            loads: 0,
            agent_owned: false,
            human_took_over: false,
            typed: 0,
            died: false,
            deaths: 0,
            fell: 0,
        }
    }

    pub fn name(&self) -> String {
        if self.url == SETTINGS_URL {
            tr("Settings").into()
        } else if self.url == DOWNLOADS_URL {
            tr("Downloads").into()
        } else if self.url == PASSWORDS_URL {
            tr("Passwords").into()
        } else if !self.title.is_empty() {
            self.title.clone()
        } else if !self.url.is_empty() {
            address::bare(&self.url)
        } else {
            tr("New tab").into()
        }
    }
}

/// A named run of ordinary tabs in a space (TabGroup.swift).
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: u64,
    pub name: String,
    pub collapsed: bool,
    pub colour: usize,
}

/// Search's group colours (Spaces.colours); the first is none.
pub const GROUP_COLOURS: [(u32, &str); 6] =
    [(0x737885, "None"), (0x4285f5, "Blue"), (0x33a873, "Green"), (0xf59e33, "Orange"), (0xe65466, "Red"), (0x9e66e6, "Violet")];

/// Settings is a tab of its own, drawn by the app. Only the app opens this address:
/// typed text, links, redirects and extensions never reach it (see `new_tab` and `load`).
pub const SETTINGS_URL: &str = "search://settings";
/// Downloads too.
pub const DOWNLOADS_URL: &str = "search://downloads";
/// Passwords too.
pub const PASSWORDS_URL: &str = "search://passwords";

/// One of the app's own pages, which has no web view.
pub fn own_page(url: &str) -> bool {
    url == SETTINGS_URL || url == DOWNLOADS_URL || url == PASSWORDS_URL
}

pub struct Space {
    pub name: String,
    /// In the column's order; pins are drawn first, in their order here.
    pub tabs: Vec<Tab>,
    pub groups: Vec<Group>,
    pub active: u64,
    /// Tabs shown together whenever one of them is in front.
    pub splits: Vec<Split>,
}

/// Two to four tabs on screen at once, clockwise from the top left (two side by side; of three
/// the first has the left to itself), and where the lines between them are.
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub tabs: Vec<u64>,
    pub x: f32,
    pub y: f32,
}

impl Split {
    /// Where page `i` is, as parts of the whole: left, top, width, height.
    pub fn place(&self, i: usize) -> (f32, f32, f32, f32) {
        let (x, y) = (self.x, self.y);
        match (self.tabs.len(), i) {
            (2 | 3, 0) => (0., 0., x, 1.),
            (2, _) => (x, 0., 1. - x, 1.),
            (_, 0) => (0., 0., x, y),
            (_, 1) => (x, 0., 1. - x, y),
            (_, 2) => (x, y, 1. - x, 1. - y),
            _ => (0., y, x, 1. - y),
        }
    }
}

impl Space {
    pub fn new(name: &str, tabs: Vec<Tab>, active: u64) -> Space {
        Space { name: name.into(), tabs, groups: vec![], active, splits: vec![] }
    }

    /// The split in front, if the tab in front is in one.
    pub fn split(&self) -> Option<&Split> {
        self.split_of(self.active)
    }

    pub fn split_of(&self, id: u64) -> Option<&Split> {
        self.splits.iter().find(|s| s.tabs.contains(&id))
    }

    pub fn shown(&self) -> Vec<u64> {
        self.split().map_or(vec![self.active], |s| s.tabs.clone())
    }

    /// The one order every step along the row uses: pins, then rows.
    pub fn order(&self) -> Vec<u64> {
        self.tabs.iter().filter(|t| t.pinned).chain(self.tabs.iter().filter(|t| !t.pinned)).map(|t| t.id).collect()
    }

    pub fn group(&self, id: u64) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// Search's rules, after any change: no pin or private tab in a group, a group's
    /// tabs together at its first tab's place, and no group left empty.
    pub fn tidy(&mut self) {
        for t in self.tabs.iter_mut().filter(|t| t.pinned || t.private) {
            t.group = 0;
        }
        let mut rest: Vec<Option<Tab>> = std::mem::take(&mut self.tabs).into_iter().map(Some).collect();
        let mut out = Vec::with_capacity(rest.len());
        for i in 0..rest.len() {
            let Some(t) = rest[i].take() else { continue };
            let g = t.group;
            out.push(t);
            if g != 0 {
                for later in rest[i + 1..].iter_mut() {
                    if later.as_ref().map_or(false, |x| x.group == g && !x.pinned) {
                        out.push(later.take().unwrap());
                    }
                }
            }
        }
        self.tabs = out;
        let tabs = &self.tabs;
        self.groups.retain(|g| tabs.iter().any(|t| t.group == g.id));
        // A tab closed or pinned leaves its split; one page alone is no split.
        for s in self.splits.iter_mut() {
            s.tabs.retain(|id| tabs.iter().any(|t| t.id == *id && !t.pinned));
        }
        self.splits.retain(|s| s.tabs.len() > 1);
    }

    /// A tab let go somewhere: before `before` (or at the end), pinned or not, in `group` (0: none).
    pub fn place(&mut self, id: u64, before: Option<u64>, pinned: bool, group: u64) {
        if before == Some(id) {
            if let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) {
                t.pinned = pinned && !t.private;
                t.group = if t.pinned { 0 } else { group };
            }
            self.tidy();
            return;
        }
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let mut tab = self.tabs.remove(i);
        tab.pinned = pinned && !tab.private;
        tab.group = if tab.pinned { 0 } else { group };
        match before.and_then(|b| self.tabs.iter().position(|t| t.id == b)) {
            Some(at) => self.tabs.insert(at, tab),
            None => self.tabs.push(tab),
        }
        self.tidy();
    }

    /// The tab right after group `g`'s last one, where a tab dropped on its heading goes before.
    pub fn after_group(&self, g: u64) -> Option<u64> {
        let last = self.tabs.iter().rposition(|t| t.group == g)?;
        self.tabs[last + 1..].iter().find(|t| !t.pinned).map(|t| t.id)
    }

    /// Tab menu › Add to New Group: `Group N`, holding the tab where it is.
    pub fn new_group(&mut self, tab: u64, gid: u64) -> Option<u64> {
        let t = self.tabs.iter_mut().find(|t| t.id == tab)?;
        if t.pinned || t.private {
            return None;
        }
        t.group = gid;
        let name = fill("Group {n}", &[("n", &(self.groups.len() + 1).to_string())]);
        self.groups.push(Group { id: gid, name, collapsed: false, colour: 0 });
        self.tidy();
        Some(gid)
    }

    /// Ungroup Tabs: the group goes, its tabs stay where they are.
    pub fn ungroup(&mut self, g: u64) {
        for t in self.tabs.iter_mut().filter(|t| t.group == g) {
            t.group = 0;
        }
        self.tidy();
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Address,
    Tabs,
}

/// Where a crash may be told of, by hand.
pub const REPORT_URL: &str = "https://github.com/abhaymin/antarjala/issues/new?title=Crash+report";

pub type Act = Rc<dyn Fn(&mut Browser, &mut Window, &mut Context<Browser>)>;

/// What a right-click opened a menu on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MenuFor {
    Tab(u64),
    Group(u64),
}

/// Where a dragged tab was let go (PinDrop.swift's targets).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drop {
    /// On a row or a chip: before it, in its group, pinned as it is.
    Before(u64),
    /// On its far edge: after it, in its group.
    After(u64),
    /// On a group's heading: at the group's end.
    Heading(u64),
    /// On the pins' area: pinned, at the end.
    Pins,
    /// On + New tab: at the end, in no group.
    End,
}

/// A tab being dragged, as GPUI carries it.
#[derive(Clone, Copy)]
pub struct Dragged(pub u64);

/// A link's page in a panel over this one (Peek.swift): a tab held outside the row.
pub struct Peek {
    pub tab: Tab,
    pub from: u64,
}

#[derive(Clone, Debug, Default)]
pub struct PendingSave {
    pub tab: u64,
    pub host: String,
    pub url: String,
    pub user: String,
    pub pass: String,
    pub is_update: bool,
    pub existing_id: String,
}

pub struct Offer {
    pub text: String,
    pub yes: Option<(String, Act)>,
    pub stamp: u64,
}

fn is_tile(b: &Bookmark) -> bool {
    b.folder.eq_ignore_ascii_case("home") && (b.url.starts_with("https://") || b.url.starts_with("http://"))
}

/// The language pages are translated into: the setting, else the desktop's (`$LANG`), else English.
pub fn language(setting: &str) -> String {
    if setting.trim().is_empty() { crate::lang::system() } else { setting.trim().to_string() }
}

/// Google's website translator, for one address.
pub fn translate_url(url: &str, lang: &str) -> String {
    let u = address::search(url, "%s").unwrap_or_default();
    format!("https://translate.google.com/translate?sl=auto&tl={lang}&u={u}")
}

pub struct Browser {
    pub spaces: Vec<Space>,
    pub space: usize,
    pub next: u64,
    pub closed: Vec<SavedTab>,
    pub settings: Settings,
    pub history: Vec<Visit>,
    pub bookmarks: Vec<Bookmark>,
    pub hidden: HiddenBySite,
    pub downloads: Vec<Download>,
    pub download_checks: std::collections::HashMap<String, crate::download_guard::ResultKind>,
    /// Downloads coming now, in the app's own threads.
    pub fetches: Vec<std::sync::Arc<crate::fetch::Job>>,
    pub fetch_ticking: bool,
    /// What could not be finished, and why, kept at the top of Downloads until closed.
    pub told: Vec<String>,
    pub pill: Option<String>,
    pub system_dark: bool,
    pub saving: bool,

    pub field: Entity<InputState>,
    pub field_open: bool,
    pub mode: Mode,
    pub hits: Vec<Hit>,
    pub hit: Option<usize>,
    pub typed: String,
    pub quiet: bool,

    pub panel: Option<String>,
    pub query: Entity<InputState>,
    pub inputs: Vec<(String, Entity<InputState>)>,
    /// Settings' own boxes (engine, background, space name, keywords), kept while its tab is open.
    pub settings_inputs: Vec<(String, Entity<InputState>)>,
    /// Settings: the section shown, and "Find a setting".
    pub settings_section: String,
    pub settings_find: Entity<InputState>,
    pub downloads_find: Entity<InputState>,
    pub passwords_find: Entity<InputState>,
    pub passwords_filter: String,
    pub pw_form_open: bool,
    pub pw_gen_open: bool,
    pub pw_gen_preview: String,
    pub pw_gen_bits: u32,
    pub pw_edit_id: String,
    pub pw_name: Entity<InputState>,
    pub pw_url: Entity<InputState>,
    pub pw_user: Entity<InputState>,
    pub pw_pass: Entity<InputState>,
    pub pw_totp: Entity<InputState>,
    pub pw_notes: Entity<InputState>,
    /// SEARCH_TEST's script while it runs (selftest.rs).
    pub selftest: Option<crate::selftest::SelfTest>,
    pub find: Entity<InputState>,
    pub find_open: bool,
    pub find_count: String,
    pub offer: Option<Offer>,
    /// Who kept passwords when the offer was made; a switch drops it, so Save never goes to the old one.
    pub offer_keeper: (String, String),
    /// A page waiting for a passkey, and the card that asks about it.
    pub passkey: Option<crate::vault::PasskeyAsk>,
    /// The tab whose page may ask next, and the code only its top frame was told.
    pub passkey_code: (u64, String, String),
    /// By tab: a page's request that waits for a passkey to be picked under its field (its number, address, options).
    pub passkey_waits: std::collections::HashMap<u64, (u64, String, serde_json::Value)>,
    pub stamp: u64,

    pub web: Web,
    pub exts: crate::ext::Exts,
    pub link: Link,
    pub reading: Vec<u64>,
    pub dusk_paused: bool,
    pub floating: Option<native::Floating>,
    pub vault_pending: Option<(u64, String, String, String, String)>,
    /// Persistent non-intrusive pending save/update indicator that stays even after navigating away.
    pub vault_save: Option<PendingSave>,
    /// Active in-memory virtual keyboard typing session (zeroed on drop).
    pub vtype: Option<crate::vault::VirtualTypeSession>,
    /// Last secret copied by `vault::copy_secret`, so virtual typing clears it after typing.
    pub clip_pass: Option<String>,
    /// What a password manager's app listed for each tab's site, so a pick fills by its id.
    pub vault_items: std::collections::HashMap<u64, Vec<crate::vault::Item>>,
    /// Last (host, user) sent or filled in each tab, so a second-screen TOTP step prioritizes it.
    pub vault_last_user: std::collections::HashMap<u64, (String, String)>,
    /// Whose list is being answered: "" the manager in use, "second" or "own" (vault::as_keeper), and the one in use meanwhile.
    pub vault_by: String,
    pub vault_used: Option<(String, String)>,
    /// A password filled in from one of the other two, by tab.
    pub vault_lent: std::collections::HashMap<u64, antarjala_core::crypto::Secret<String>>,
    /// Bitwarden 2FA providers requested during direct sign-in.
    pub bw_two_factor: Vec<antarjala_core::bitwarden::TwoFactorProvider>,
    /// The master password while the server waits for a two-factor code; forgotten once signed in or refused.
    pub bw_held: String,
    pub bw_busy: bool,
    /// How signing in or unlocking stands, said under its boxes.
    pub bw_say: String,
    /// IDs of vault entries whose passwords are temporarily revealed in the Passwords panel.
    pub vault_reveal: std::collections::HashSet<String>,
    /// Have I Been Pwned (k-anonymity) vault breach audit state.
    pub vault_hibp_busy: bool,
    pub vault_hibp_checked: bool,
    pub vault_hibp_results: std::collections::HashMap<String, u64>,
    pub vault_hibp_error: String,
    /// Download Manager active filter chip: "all", "active", "paused", or "done".
    pub downloads_filter: String,
    /// Live MCP agent banner shown when an agent controls tabs.
    pub agent_active: Option<crate::mcp::AgentBanner>,
    /// AI Assistant panel state.
    pub ai_dock_open: bool,
    pub ai_busy: bool,
    pub ai_all_tabs: bool,
    pub ai_answer: String,
    pub ai_error: String,
    pub ai_history: Vec<antarjala_core::ai::ChatTurn>,
    pub ai_input: Entity<InputState>,
    /// Sync UI status line & cached peer devices.
    pub sync_status_msg: String,
    /// The place Settings shows (0 the first), what is typed for it and not saved yet, and whether its boxes are to be filled again.
    pub sync_at: usize,
    pub sync_draft: Option<store::SyncPlace>,
    pub sync_fill: bool,
    /// Logins read from another manager's file, until they are added or not.
    pub bring: Option<crate::vault::Bring>,
    /// Other browsers' bookmarks on this computer, looked for when Settings or the bookmarks open.
    pub near: Vec<(String, Vec<store::Bookmark>)>,
    pub last_auto_sync: u64,
    pub other_devices: Vec<antarjala_core::sync::OtherDevice>,
    pub dragging: Option<&'static str>,
    /// Where the pages are, as last drawn: a split's lines are dragged against it.
    pub stage_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    pub full: bool,
    pub menu: Option<(MenuFor, Point<Pixels>)>,
    /// The tab row the pointer is over, which shows its buttons.
    pub row_over: Option<u64>,
    /// The group whose name is being typed, in `rename`.
    pub renaming: Option<u64>,
    pub rename: Entity<InputState>,
    /// The tab whose address is being edited in its own row, in `edit`.
    pub editing: Option<u64>,
    pub edit: Entity<InputState>,
    pub peek: Option<Peek>,
    /// The + tile's address, while it is being typed.
    pub tile: Entity<InputState>,
    pub adding_tile: bool,
    /// The column brought back over the page by the pointer at the window's edge.
    pub side_shown: bool,
    /// The region KWin was last told to blur, so it is set again only when the window changes.
    pub glass_box: Option<[i64; 4]>,
    /// Glass is on, and something composites the window to show it.
    pub glassy: bool,
    /// A card closed or the tab changed: the browser takes GPUI's focus back at the next frame.
    pub refocus: bool,
    pub focus: FocusHandle,
    _subs: Vec<Subscription>,
}

impl Browser {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // WebKitGTK's context is made here, before any page: GTK has to be up, on X11 as
        // gpui-webview starts it (it then drives GTK's loop once the first page exists).
        #[cfg(target_os = "linux")]
        if !gtk::is_initialized_main_thread() {
            gtk::gdk::set_allowed_backends("x11");
            gtk::init().expect("GTK could not start");
        }
        let kept = store::load::<Settings>("settings.json");
        crate::lang::speak(&kept.language);
        store::downloads_to(&kept.download_folder);
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search or enter address")));
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search")));
        let find = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find on page")));
        let rename = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Group name")));
        let edit = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search or enter address")));
        let tile = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Site address")));
        let settings_find = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Find a setting")));
        let downloads_find = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search downloads")));
        let passwords_find = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Search passwords")));
        let pw_name = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Site or name")));
        let pw_url = cx.new(|cx| InputState::new(window, cx).placeholder("https://example.com"));
        let pw_user = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Username or email")));
        let pw_pass = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Password")).masked(true));
        let pw_totp = cx.new(|cx| InputState::new(window, cx).placeholder(tr("2FA secret (optional)")));
        let pw_notes = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Notes (optional)")));
        let ai_input = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Ask about this page…")));
        let mut subs = vec![
            cx.subscribe_in(&passwords_find, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&ai_input, window, |b, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    b.ai_ask(cx);
                }
            }),
            cx.subscribe_in(&settings_find, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&downloads_find, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&field, window, |b, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => b.typed_changed(window, cx),
                InputEvent::PressEnter { .. } => b.go(window, cx),
                _ => {}
            }),
            cx.subscribe_in(&query, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify()
                }
            }),
            cx.subscribe_in(&rename, window, |b, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    b.finish_rename(cx);
                }
            }),
            cx.subscribe_in(&edit, window, |b, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => b.go_edited(window, cx),
                // Not when it is the window that lost the keyboard: an address is often fetched from another.
                InputEvent::Blur if window.is_window_active() => b.stop_editing(cx),
                _ => {}
            }),
            cx.subscribe_in(&tile, window, |b, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => b.add_typed_tile(window, cx),
                InputEvent::Blur => {
                    b.adding_tile = false;
                    cx.notify();
                }
                _ => {}
            }),
            cx.subscribe_in(&find, window, |b, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => {
                    let text = b.find.read(cx).value().to_string();
                    web::find(b, &text, cx);
                }
                InputEvent::PressEnter { shift, .. } => web::find_step(b, !shift, cx),
                _ => {}
            }),
        ];
        // However it quits, it saves, and every page goes before the window does.
        subs.push(cx.on_app_quit(|b, _| {
            b.save_now();
            b.release_pages();
            async {}
        }));
        let link = Link::new(cx.weak_entity(), window.to_async(cx));
        let system_dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let mut b = Browser {
            spaces: vec![],
            space: 0,
            next: 1,
            closed: store::closed_for_disk(&store::load::<Vec<SavedTab>>("closed-tabs.json")),
            settings: store::load("settings.json"),
            history: store::load("history.json"),
            bookmarks: store::load("bookmarks.json"),
            hidden: store::load("hidden.json"),
            downloads: store::load("downloads.json"),
            download_checks: Default::default(),
            fetches: vec![],
            fetch_ticking: false,
            told: vec![],
            pill: None,
            system_dark,
            saving: false,
            field,
            field_open: false,
            mode: Mode::Address,
            hits: vec![],
            hit: None,
            typed: String::new(),
            quiet: false,
            panel: None,
            query,
            inputs: vec![],
            settings_inputs: vec![],
            // SEARCH_POSE=settings:<section> opens Settings at that section (for screenshots; inert unset).
            settings_section: std::env::var("SEARCH_POSE").ok().and_then(|p| p.strip_prefix("settings:").map(str::to_string)).unwrap_or_else(|| "general".into()),
            settings_find: settings_find.clone(),
            downloads_find: downloads_find.clone(),
            passwords_find: passwords_find.clone(),
            passwords_filter: "all".into(),
            pw_form_open: false,
            pw_gen_open: false,
            pw_gen_preview: String::new(),
            pw_gen_bits: 0,
            pw_edit_id: String::new(),
            pw_name,
            pw_url,
            pw_user,
            pw_pass,
            pw_totp,
            pw_notes,
            selftest: None,
            find,
            find_open: false,
            find_count: String::new(),
            offer: None,
            passkey: None,
            row_over: None,
            passkey_code: Default::default(),
            passkey_waits: Default::default(),
            offer_keeper: Default::default(),
            stamp: 0,
            web: Web::new(),
            exts: crate::ext::Exts::new(),
            link,
            reading: vec![],
            dusk_paused: false,
            floating: None,
            vault_pending: None,
            vault_save: None,
            vtype: None,
            clip_pass: None,
            vault_items: Default::default(),
            vault_last_user: Default::default(),
            vault_by: String::new(),
            vault_used: None,
            vault_lent: Default::default(),
            bw_two_factor: vec![],
            bw_held: String::new(),
            bw_busy: false,
            bw_say: String::new(),
            vault_reveal: Default::default(),
            vault_hibp_busy: false,
            vault_hibp_checked: false,
            vault_hibp_results: Default::default(),
            vault_hibp_error: String::new(),
            downloads_filter: "all".into(),
            agent_active: None,
            ai_dock_open: false,
            ai_busy: false,
            ai_all_tabs: false,
            ai_answer: String::new(),
            ai_error: String::new(),
            ai_history: vec![],
            ai_input,
            sync_status_msg: String::new(),
            sync_at: 0,
            sync_draft: None,
            sync_fill: false,
            bring: None,
            near: vec![],
            last_auto_sync: store::now(),
            other_devices: antarjala_core::sync::other_devices(),
            dragging: None,
            stage_at: Default::default(),
            full: false,
            menu: None,
            renaming: None,
            rename,
            editing: None,
            edit,
            peek: None,
            tile,
            adding_tile: false,
            side_shown: false,
            glass_box: None,
            glassy: false,
            refocus: false,
            focus: cx.focus_handle(),
            _subs: subs,
        };
        b.offer_keeper = (b.settings.passwords.clone(), b.settings.password_app.clone());
        b.restore();
        crate::vault::resume(&b, cx);
        web::prepare(&mut b);
        // Drain IPC / MCP UI requests every 60 ms.
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(60)).await;
            if this.update_in(cx, |b, w, cx| crate::ipc::drain_ui(b, w, cx)).is_err() {
                break;
            }
        })
        .detach();
        // While memory runs low, one tab at a time gives its page back.
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(5)).await;
            if native::low_memory() && this.update(cx, |b, cx| b.sleep_oldest(0, cx)).is_err() {
                break;
            }
        })
        .detach();
        // Tabs not looked at for a while give their page back; also auto-sync & clean idle agent tabs.
        cx.spawn_in(window, async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_secs(60)).await;
            if this.update_in(cx, |b, w, cx| {
                b.sleep_idle(cx);
                b.maybe_auto_sync(cx);
                b.cleanup_idle_agent_tabs(w, cx);
            }).is_err() {
                break;
            }
        })
        .detach();
        b
    }

    /// What came back from last time; no page is made until a tab is shown.
    fn restore(&mut self) {
        let session: Session = store::load("session.json");
        let mut next = 1;
        for s in &session.spaces {
            // The file's group ids, as this launch numbers them.
            let mut ids = std::collections::HashMap::new();
            let groups: Vec<Group> = s
                .groups
                .iter()
                .filter(|g| g.id != 0)
                .map(|g| {
                    ids.insert(g.id, next);
                    next += 1;
                    Group { id: next - 1, name: g.name.clone(), collapsed: g.collapsed, colour: g.colour.min(GROUP_COLOURS.len() - 1) }
                })
                .collect();
            let tabs: Vec<Tab> = s
                .tabs
                .iter()
                .map(|t| {
                    next += 1;
                    let mut tab = Tab::new(next - 1, &t.url, &t.title, t.pinned, false);
                    tab.group = ids.get(&t.group).copied().unwrap_or(0);
                    tab
                })
                .collect();
            let active = tabs.get(s.active.min(tabs.len().saturating_sub(1))).map_or(0, |t| t.id);
            let mut space = Space::new(&s.name, tabs, active);
            space.groups = groups;
            space.splits = s
                .splits
                .iter()
                .map(|at| Split { tabs: at.iter().take(4).filter_map(|i| space.tabs.get(*i)).map(|t| t.id).collect(), x: 0.5, y: 0.5 })
                .collect();
            space.tidy();
            self.spaces.push(space);
        }
        if self.spaces.is_empty() {
            self.spaces.push(Space::new(tr("Home"), vec![], 0));
        }
        for s in self.spaces.iter_mut() {
            if s.tabs.is_empty() {
                s.tabs.push(Tab::new(next, "", "", false, false));
                s.active = next;
                next += 1;
            }
        }
        self.next = next;
        self.space = session.space.min(self.spaces.len() - 1);
    }

    pub fn session(&self) -> Session {
        Session {
            space: self.space,
            spaces: self
                .spaces
                .iter()
                .map(|s| {
                    let kept: Vec<&Tab> = s.tabs.iter().filter(|t| !t.private).collect();
                    SavedSpace {
                        name: s.name.clone(),
                        active: kept.iter().position(|t| t.id == s.active).unwrap_or(0),
                        groups: s
                            .groups
                            .iter()
                            .map(|g| SavedGroup { id: g.id, name: g.name.clone(), collapsed: g.collapsed, colour: g.colour })
                            .collect(),
                        // ponytail: where the lines stood isn't kept; a split comes back in equal parts.
                        splits: s
                            .splits
                            .iter()
                            .map(|sp| sp.tabs.iter().filter_map(|id| kept.iter().position(|t| t.id == *id)).collect())
                            .collect(),
                        tabs: kept
                            .iter()
                            .map(|t| SavedTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned, group: t.group })
                            .collect(),
                    }
                })
                .collect(),
        }
    }

    pub fn save_soon(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.saving, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(500)).await;
            let _ = this.update(cx, |b, _| b.save_now());
        })
        .detach();
    }

    /// Lets every page go (gpui-webview needs them gone before their window is).
    pub fn release_pages(&mut self) {
        crate::ext::release(self);
        self.web.held.clear();
        self.floating = None;
        for t in self.tabs_all_mut() {
            t.view = None;
            t.handle = None;
        }
    }

    /// Saves, lets every page go while the window is still there, then quits a moment
    /// later: a page let go in the same breath as the window leaves X requests behind
    /// for windows that are already gone.
    pub fn quit(&mut self, cx: &mut Context<Self>) {
        self.save_now();
        self.release_pages();
        cx.notify();
        self.link.later(Duration::from_millis(250), |_, _, cx| cx.quit());
    }

    pub fn save_now(&mut self) {
        self.saving = false;
        store::save("session.json", &self.session());
        store::save("settings.json", &self.settings);
        store::save("history.json", &self.history);
        store::save("closed-tabs.json", &store::closed_for_disk(&self.closed));
        store::save("bookmarks.json", &self.bookmarks);
        store::save("hidden.json", &self.hidden);
        store::save("downloads.json", &store::downloads_for_disk(&self.downloads, self.settings.download_forget));
    }

    // ---- tabs ----

    pub fn cur(&self) -> &Space {
        &self.spaces[self.space]
    }

    pub fn cur_mut(&mut self) -> &mut Space {
        let i = self.space;
        &mut self.spaces[i]
    }

    /// Every tab, the peek's included: what the page passes (theme, tuning, darkening) go over.
    pub fn tabs_all(&self) -> impl Iterator<Item = &Tab> {
        self.spaces.iter().flat_map(|s| s.tabs.iter()).chain(self.peek.as_ref().map(|p| &p.tab))
    }

    pub fn tabs_all_mut(&mut self) -> impl Iterator<Item = &mut Tab> {
        self.spaces.iter_mut().flat_map(|s| s.tabs.iter_mut()).chain(self.peek.as_mut().map(|p| &mut p.tab))
    }

    pub fn tab(&self, id: u64) -> Option<&Tab> {
        self.tabs_all().find(|t| t.id == id)
    }

    pub fn tab_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs_all_mut().find(|t| t.id == id)
    }

    pub fn template(&self) -> String {
        address::template(&self.settings.engine, &self.settings.custom_engine)
    }

    pub fn dark(&self) -> bool {
        match self.settings.theme.as_str() {
            "dark" => true,
            "light" => false,
            _ => self.system_dark,
        }
    }

    /// Pins first, then the rest, as the column shows them.
    pub fn order(&self) -> Vec<u64> {
        self.cur().order()
    }

    /// The tab with the keyboard: in a split, the page in use.
    pub fn active(&self) -> u64 {
        self.cur().active
    }

    /// The tabs on screen now.
    pub fn shown(&self) -> Vec<u64> {
        self.cur().shown()
    }

    /// A tab opened next to another joins its group, as a link opened from a grouped tab does.
    pub fn new_tab(&mut self, url: &str, private: bool, after: Option<u64>) -> u64 {
        let id = self.next;
        self.next += 1;
        let url = if own_page(url) { "" } else { url };
        let s = self.cur_mut();
        let mut tab = Tab::new(id, url, "", false, private);
        match after.and_then(|a| s.tabs.iter().position(|t| t.id == a)) {
            Some(i) => {
                tab.group = s.tabs[i].group;
                s.tabs.insert(i + 1, tab)
            }
            None => s.tabs.push(tab),
        }
        s.tidy();
        id
    }

    /// A click on a tab: brings it to the front. On the one already there, its title gives way
    /// to its address, selected and ready to change.
    pub fn tab_clicked(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.tab(id).map(|t| t.url.clone()).unwrap_or_default();
        if id != self.active() || url.is_empty() || own_page(&url) {
            return self.select(id, window, cx);
        }
        if self.editing == Some(id) {
            return;
        }
        self.close_field(cx);
        self.editing = Some(id);
        self.refocus = false;
        self.edit.update(cx, |s, cx| {
            s.set_value(address::editable(&url), window, cx);
            s.select_all(window, cx);
            s.focus(window, cx);
        });
        self.overlay();
        cx.notify();
    }

    /// The title again, the address as it was.
    pub fn stop_editing(&mut self, cx: &mut Context<Self>) {
        if self.editing.take().is_some() {
            self.refocus = true;
            self.overlay();
            cx.notify();
        }
    }

    fn go_edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing else { return };
        let text = self.edit.read(cx).value().to_string();
        self.stop_editing(cx);
        self.focus_page(cx);
        if let Some(u) = address::destination(&text, &self.template(), &self.settings.keywords) {
            self.load(id, &u, window, cx);
        }
    }

    pub fn select(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_editing(cx);
        let Some(space) = self.spaces.iter().position(|s| s.tabs.iter().any(|t| t.id == id)) else { return };
        let prev = self.active();
        let was_blank = self.tab(prev).map_or(false, |t| t.url.is_empty());
        let changed = prev != id;
        // What was looked for is on the page left behind.
        if changed {
            self.close_find(cx);
        }
        if changed && self.vtype.is_some() {
            crate::vault::virtual_type_cancel(self, true, cx);
        }
        if self.peek.as_ref().map_or(false, |p| p.from != id) {
            self.close_peek(cx);
        }
        if self.floating.as_ref().map_or(false, |f| f.0 == id) {
            native::unfloat(self, cx);
        }
        // A tab is last used when it is left, not when it was opened (a second less, so the one now in front is first).
        if changed {
            if let Some(t) = self.tab_mut(prev) {
                t.used = t.used.max(store::now() - 1);
            }
        }
        self.space = space;
        let s = self.cur_mut();
        s.active = id;
        if let Some(t) = self.tab_mut(id) {
            t.used = store::now();
            if t.agent_owned {
                t.human_took_over = true;
            }
        }
        if self.tab(id).map_or(false, |t| t.url == SETTINGS_URL) {
            self.ensure_settings_inputs(window, cx);
        }
        for shown in self.shown() {
            if self.tab(shown).map_or(false, |t| !t.url.is_empty()) {
                self.ensure_view(shown, window, cx);
            }
        }
        self.sync_views(cx);
        self.refocus = true;
        if !self.field_open {
            self.focus_page(cx);
        }
        if self.blank_in_front() && (!self.field_open || changed || self.mode != Mode::Address) {
            self.open_field(Mode::Address, window, cx);
        } else if !self.blank_in_front() && self.field_open && self.mode == Mode::Address && (self.typed.is_empty() || was_blank) {
            // The field a blank tab was showing doesn't follow to a tab with a page.
            self.field_open = false;
            self.overlay();
        }
        let name = self.tab(id).map(|t| t.name()).unwrap_or_default();
        window.set_window_title(&format!("{name} — {}", antarjala_core::brand::NAME));
        crate::ext::broadcast(self, "tabs.onActivated", serde_json::json!([{ "tabId": id, "windowId": 1 }]));
        self.save_soon(cx);
        cx.notify();
    }

    /// Only the pages on screen are shown; the rest are kept hidden.
    pub fn sync_views(&mut self, cx: &mut Context<Self>) {
        let shown = self.shown();
        let floating = self.floating.as_ref().map(|f| f.0);
        let peek = self.peek.as_ref().map(|p| p.tab.id);
        let views: Vec<(u64, Entity<WebView>)> = self.tabs_all().filter_map(|t| t.view.clone().map(|v| (t.id, v))).collect();
        for (id, v) in views {
            let on = (shown.contains(&id) || Some(id) == peek) && Some(id) != floating;
            v.update(cx, |w, _| if on { w.show() } else { w.hide() });
        }
    }

    pub fn focus_page(&mut self, cx: &mut Context<Self>) {
        if let Some(v) = self.view(self.active()) {
            let _ = v.read(cx).focus();
        }
    }

    pub fn view(&self, id: u64) -> Option<Entity<WebView>> {
        self.tab(id).and_then(|t| t.view.clone())
    }

    /// The tab's page, made now if it has none (a restored or sleeping tab).
    pub fn ensure_view(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<WebView>> {
        if let Some(v) = self.view(id) {
            if self.tab(id).is_some_and(|t| t.died) {
                self.revive(id);
            }
            return Some(v);
        }
        let (url, private) = self.tab(id).map(|t| (t.url.clone(), t.private))?;
        if own_page(&url) {
            return None;
        }
        if native::low_memory() {
            self.sleep_oldest(id, cx);
        }
        let v = web::make(self, id, private, window, cx)?;
        let handle = v.read(cx).handle();
        if let Some(t) = self.tab_mut(id) {
            t.view = Some(v.clone());
            t.handle = Some(handle.clone());
        }
        native::stored_icons(self);
        if !url.is_empty() {
            web::open(self, &handle, &url);
        }
        Some(v)
    }

    pub fn load(&mut self, id: u64, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Nothing navigates to Settings or Downloads or away from them: they are opened and closed as tabs.
        if own_page(url) || self.tab(id).map_or(false, |t| own_page(&t.url)) {
            return;
        }
        if let Some(t) = self.tab_mut(id) {
            t.url = url.to_string();
        }
        if id == self.active() {
            self.close_field(cx);
        }
        match self.tab(id).and_then(|t| t.handle.clone()) {
            Some(h) => web::open(self, &h, url),
            None => {
                self.ensure_view(id, window, cx);
            }
        }
        self.select(id, window, cx);
    }

    /// Loads `url` in `id` without changing the active foreground tab or stealing focus.
    /// Used by MCP agents so the user keeps browsing uninterrupted while agents work.
    pub fn load_background(&mut self, id: u64, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        if own_page(url) || self.tab(id).map_or(false, |t| own_page(&t.url)) {
            return;
        }
        if let Some(t) = self.tab_mut(id) {
            t.url = url.to_string();
        }
        match self.tab(id).and_then(|t| t.handle.clone()) {
            Some(h) => web::open(self, &h, url),
            None => {
                if let Some(v) = self.ensure_view(id, window, cx) {
                    let is_active = id == self.active();
                    if !is_active {
                        let bounds = wry::Rect {
                            position: wry::dpi::LogicalPosition::new(0.0_f64, 0.0_f64).into(),
                            size: wry::dpi::LogicalSize::new(1280.0_f64, 800.0_f64).into(),
                        };
                        v.update(cx, |w, _| {
                            let _ = w.set_bounds(bounds);
                            w.hide();
                        });
                    }
                }
            }
        }
        self.sync_views(cx);
        cx.notify();
    }

    pub fn inspect_agent_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pick = self
            .tabs_all()
            .filter(|t| t.agent_owned && !t.private)
            .max_by_key(|t| (t.used, t.id))
            .map(|t| t.id);
        if let Some(id) = pick {
            self.select(id, window, cx);
        }
    }

    pub fn mcp_config_snippet() -> String {
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| antarjala_core::brand::ID.into());
        serde_json::to_string_pretty(&serde_json::json!({
            "mcpServers": {
                antarjala_core::brand::ID: {
                    "command": exe,
                    "args": ["--mcp"]
                }
            }
        }))
        .unwrap_or_default()
    }

    pub fn new_tab_and_field(&mut self, private: bool, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.new_tab("", private, None);
        self.select(id, window, cx);
        self.open_field(Mode::Address, window, cx);
    }

    pub fn close(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(si) = self.spaces.iter().position(|s| s.tabs.iter().any(|t| t.id == id)) else { return };
        if self.vtype.as_ref().is_some_and(|v| v.tab == id) {
            crate::vault::virtual_type_cancel(self, false, cx);
        }
        if self.floating.as_ref().map_or(false, |f| f.0 == id) {
            native::unfloat(self, cx);
        }
        let order = self.spaces[si].order();
        let at = order.iter().position(|x| *x == id).unwrap_or(0);
        let s = &mut self.spaces[si];
        // Closing one page of a split leaves the others in front.
        let beside = s.split_of(id).and_then(|sp| sp.tabs.iter().rev().find(|t| **t != id)).copied();
        let i = s.tabs.iter().position(|t| t.id == id).unwrap();
        let tab = s.tabs.remove(i);
        s.tidy();
        let next = if s.active == id {
            beside.or_else(|| order.get(at + 1).or(at.checked_sub(1).and_then(|p| order.get(p))).copied())
        } else {
            Some(s.active)
        };
        store::remember_closed(&mut self.closed, &tab.url, &tab.title, tab.private);
        drop(tab);
        self.reading.retain(|r| *r != id);
        crate::ext::broadcast(self, "tabs.onRemoved", serde_json::json!([id, { "windowId": 1, "isWindowClosing": false }]));
        match next {
            Some(n) => self.select(n, window, cx),
            None => self.new_tab_and_field(false, window, cx),
        }
    }

    pub fn close_others(&mut self, keep: u64, window: &mut Window, cx: &mut Context<Self>) {
        let others: Vec<u64> = self.cur().tabs.iter().filter(|t| t.id != keep && !t.pinned).map(|t| t.id).collect();
        for id in others {
            self.close(id, window, cx);
        }
        self.select(keep, window, cx);
    }

    pub fn reopen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(t) = self.closed.pop() {
            // Settings closed comes back as Settings (the app opens it; nothing else may).
            if t.url == SETTINGS_URL {
                return self.open_settings(window, cx);
            }
            if t.url == DOWNLOADS_URL {
                return self.open_own(DOWNLOADS_URL, "Downloads", window, cx);
            }
            if t.url == PASSWORDS_URL {
                return self.open_own(PASSWORDS_URL, "Passwords", window, cx);
            }
            let id = self.new_tab(&t.url, false, None);
            if let Some(tab) = self.tab_mut(id) {
                tab.title = t.title;
            }
            self.select(id, window, cx);
        }
    }

    pub fn duplicate(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some((url, private)) = self.tab(id).map(|t| (t.url.clone(), t.private)) else { return };
        let n = self.new_tab(&url, private, Some(id));
        self.select(n, window, cx);
    }

    pub fn toggle_pin(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(t) = self.tab_mut(id) {
            if !t.private {
                t.pinned = !t.pinned;
            }
        }
        self.save_soon(cx);
        cx.notify();
    }

    /// Ctrl+Tab and Ctrl+Shift+[ / ]: along the row, wrapping.
    pub fn step(&mut self, by: i64, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.order();
        if order.is_empty() {
            return;
        }
        let i = order.iter().position(|x| *x == self.cur().active).unwrap_or(0) as i64;
        let n = order.len() as i64;
        self.select(order[((i + by) % n + n) as usize % n as usize], window, cx);
    }

    pub fn jump(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let order = self.order();
        let pick = if n == 9 { order.last() } else { order.get(n - 1) };
        if let Some(id) = pick.copied() {
            self.select(id, window, cx);
        }
    }

    pub fn switch_space(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        if n >= self.spaces.len() {
            if n != self.spaces.len() || n >= 9 {
                return;
            }
            let id = self.next;
            self.next += 1;
            self.spaces.push(Space::new(&fill("Space {n}", &[("n", &(n + 1).to_string())]), vec![Tab::new(id, "", "", false, false)], id));
        }
        let target = self.spaces[n].active;
        self.space = n;
        self.select(target, window, cx);
        let name = self.cur().name.clone();
        self.note(&name, cx);
    }

    pub fn toggle_bookmark(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some((url, title)) = self.tab(id).map(|t| (t.url.clone(), t.title.clone())) else { return };
        if url.is_empty() {
            return;
        }
        let added = if self.bookmarks.iter().any(|b| b.url == url) {
            self.bookmarks.retain(|b| b.url != url);
            antarjala_core::sync::mark_bookmark_deleted(&url);
            false
        } else {
            self.bookmarks.push(Bookmark { url, title, folder: String::new() });
            true
        };
        self.save_soon(cx);
        self.note(if added { "Bookmarked" } else { "Bookmark removed" }, cx);
    }

    pub fn copy_address(&mut self, id: u64, cx: &mut Context<Self>) {
        let url = self.tab(id).map(|t| t.url.clone()).unwrap_or_default();
        if !url.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(url));
            self.note("Address copied", cx);
        }
    }

    pub fn paste_and_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) else { return };
        if let Some(url) = address::destination(&text, &self.template(), &self.settings.keywords) {
            let id = self.active();
            self.load(id, &url, window, cx);
        }
    }

    // ---- notes and offers ----

    pub fn offer(&mut self, text: &str, yes: Option<(&str, Act)>, cx: &mut Context<Self>) {
        let wait = if yes.is_some() { None } else { Some(2200) };
        self.offer_for(text, yes, wait, cx);
    }

    /// An offer that goes by itself after `wait` ms (None: it stays until it is answered or replaced).
    pub fn offer_for(&mut self, text: &str, yes: Option<(&str, Act)>, wait: Option<u64>, cx: &mut Context<Self>) {
        self.stamp += 1;
        let stamp = self.stamp;
        self.offer = Some(Offer { text: tr(text).into(), yes: yes.map(|(l, a)| (l.to_string(), a)), stamp });
        if let Some(wait) = wait {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_millis(wait)).await;
                let _ = this.update(cx, |b, cx| {
                    if b.offer.as_ref().map_or(false, |o| o.stamp == stamp) {
                        b.offer = None;
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// A note that goes by itself.
    pub fn note(&mut self, text: &str, cx: &mut Context<Self>) {
        self.offer(text, None, cx);
    }

    /// The newest crash log on the clipboard, and the page to report it on. Nothing goes until the person puts it there.
    pub fn report_crash(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.copy_crash(cx);
        let id = self.new_tab(REPORT_URL, false, None);
        self.select(id, window, cx);
        self.note("Crash log copied. Read it, then paste it in the report: anyone can see it there", cx);
    }

    pub fn copy_crash(&mut self, cx: &mut Context<Self>) {
        if let Some(log) = antarjala_core::crash::latest() {
            cx.write_to_clipboard(ClipboardItem::new_string(log));
            self.note("Crash log copied", cx);
        }
    }

    // ---- the field (Ctrl+L, Ctrl+T) and the switcher (Ctrl+K) ----

    pub fn open_field(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.mode = mode;
        self.panel = None;
        let url = self.tab(self.active()).map(|t| t.url.clone()).unwrap_or_default();
        let text = if mode == Mode::Address && !url.is_empty() { address::editable(&url) } else { String::new() };
        self.typed = text.clone();
        self.quiet = true;
        let place = if mode == Mode::Tabs { "Switch to tab" } else { "Search or enter address" };
        self.field.update(cx, |s, cx| {
            s.set_placeholder(tr(place), window, cx);
            s.set_value(text, window, cx);
            s.select_all(window, cx);
            s.focus(window, cx);
        });
        self.quiet = false;
        self.field_open = true;
        self.refocus = false;
        self.overlay();
        self.refresh_hits(if mode == Mode::Tabs { Some("") } else { None });
        cx.notify();
    }

    /// The active tab has no page yet — whether alone or inside a split view.
    pub fn blank_in_front(&self) -> bool {
        self.tab(self.active()).map_or(false, |t| t.url.is_empty())
    }

    /// Whether something of the browser's is open over the page, so Esc in the page is the browser's.
    /// A passkey card shows only over the page that asked.
    pub fn passkey_card_open(&self) -> bool {
        self.passkey.as_ref().is_some_and(|a| !a.text.is_empty() && self.in_front(a.tab))
    }

    /// Whether a tab's page can be seen: chosen, beside the chosen one, or in the peek.
    pub fn in_front(&self, id: u64) -> bool {
        self.peek.as_ref().map_or_else(|| self.shown().contains(&id), |p| p.tab.id == id)
    }

    pub fn overlay(&mut self) {
        let open = self.field_open
            || self.panel.is_some()
            || self.find_open
            || self.peek.is_some()
            || self.renaming.is_some()
            || self.editing.is_some()
            || self.exts.popup.is_some()
            || self.passkey_card_open();
        self.web.overlay.set(open);
    }

    pub fn close_field(&mut self, cx: &mut Context<Self>) {
        // A blank tab's field is the tab's content: a click elsewhere or Escape leaves it in place.
        if self.blank_in_front() {
            return;
        }
        if self.field_open {
            self.field_open = false;
            self.refocus = true;
            self.overlay();
            self.focus_page(cx);
            cx.notify();
        }
    }

    fn typed_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quiet || !self.field_open {
            return;
        }
        let text = self.field.read(cx).value().to_string();
        let grew = text.len() > self.typed.len();
        self.typed = text.clone();
        self.refresh_hits(Some(&text));
        let at_end = self.field.read(cx).cursor() == text.len();
        if grew && at_end && self.mode == Mode::Address {
            if let Some(done) = address::complete(&text, &self.hits) {
                self.quiet = true;
                let from = text.len();
                self.field.update(cx, |s, cx| {
                    s.set_value(done.clone(), window, cx);
                    s.set_selected_range(from..done.len(), cx);
                });
                self.quiet = false;
            }
        }
        cx.notify();
    }

    /// The suggestions for `text`; `None` when the field just opened on a page.
    pub fn refresh_hits(&mut self, text: Option<&str>) {
        let tabs: Vec<&Tab> = self.spaces.iter().flat_map(|s| s.tabs.iter()).filter(|t| !t.url.is_empty()).collect();
        self.hits = match text {
            None => vec![],
            Some(t) if self.mode == Mode::Tabs && t.trim().is_empty() => {
                let mut all = tabs.clone();
                all.sort_by(|a, b| b.used.cmp(&a.used));
                all.iter().map(|t| Hit { kind: Kind::Tab(t.id), title: t.name(), url: t.url.clone() }).take(12).collect()
            }
            Some(t) => {
                let mut known: Vec<Known> = tabs
                    .iter()
                    .map(|t| Known { kind: Kind::Tab(t.id), title: &t.title, url: &t.url, visits: 0, last: t.used })
                    .collect();
                if self.mode == Mode::Address {
                    known.extend(self.bookmarks.iter().map(|b| Known {
                        kind: Kind::Bookmark,
                        title: &b.title,
                        url: &b.url,
                        visits: 0,
                        last: 0,
                    }));
                    known.extend(self.history.iter().map(|v| Known {
                        kind: Kind::History,
                        title: &v.title,
                        url: &v.url,
                        visits: v.visits,
                        last: v.last,
                    }));
                }
                address::suggest(t, &known)
            }
        };
        self.hit = if self.mode == Mode::Tabs && !self.hits.is_empty() { Some(0) } else { None };
    }

    /// The rows under the field: the hits, then "Search … for …" when something was typed.
    pub fn rows(&self) -> usize {
        let url = self.tab(self.active()).map(|t| t.url.clone()).unwrap_or_default();
        let on_page = !url.is_empty() && self.typed == address::editable(&url);
        self.hits.len() + usize::from(self.mode == Mode::Address && !self.typed.trim().is_empty() && !on_page)
    }

    pub fn move_hit(&mut self, by: i32, cx: &mut Context<Self>) {
        let n = self.rows() as i32;
        if n == 0 {
            return;
        }
        let at = self.hit.map_or(-1, |h| h as i32);
        let next = if by > 0 { if at + 1 >= n { 0 } else { at + 1 } } else if at <= 0 { n - 1 } else { at - 1 };
        self.hit = Some(next as usize);
        cx.notify();
    }

    pub fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.field_open {
            return;
        }
        let text = self.field.read(cx).value().to_string();
        let template = self.template();
        let here = self.active();
        let pick = self.hit;
        let hit = pick.and_then(|i| self.hits.get(i).cloned());
        self.close_field(cx);
        match (self.mode, hit, pick) {
            (_, Some(Hit { kind: Kind::Tab(id), .. }), _) => {
                let blank = self.tab(here).map_or(false, |t| t.url.is_empty() && t.view.is_none());
                self.select(id, window, cx);
                if blank && here != id {
                    self.close(here, window, cx);
                    self.select(id, window, cx);
                }
            }
            (Mode::Address, Some(h), _) => self.load(here, &h.url, window, cx),
            (Mode::Address, None, Some(_)) => {
                let keyword = address::keyword(&text, &self.settings.keywords).map(|(_, u)| u);
                if let Some(u) = keyword.or_else(|| address::search(&text, &template)) {
                    self.load(here, &u, window, cx)
                }
            }
            (Mode::Address, None, None) => {
                if let Some(cmd) = address::palette_commands(&text).first().copied() {
                    if text.trim_start().starts_with('>') || cmd.keywords.iter().any(|k| *k == text.trim().to_lowercase()) {
                        self.run_palette_cmd(cmd.id, window, cx);
                        return;
                    }
                }
                if let Some(u) = address::destination(&text, &template, &self.settings.keywords) {
                    self.load(here, &u, window, cx)
                }
            }
            (Mode::Tabs, _, _) => {}
        }
    }

    // ---- cards ----

    pub fn open_panel(&mut self, which: &str, window: &mut Window, cx: &mut Context<Self>) {
        if which == "settings" {
            return self.open_settings(window, cx);
        }
        if which == "downloads" {
            return self.open_own(DOWNLOADS_URL, "Downloads", window, cx);
        }
        if which == "passwords" {
            return self.open_own(PASSWORDS_URL, "Passwords", window, cx);
        }
        // Extensions live in Settings › Extensions.
        if which == "extensions" {
            self.settings_section = "extensions".into();
            return self.open_settings(window, cx);
        }
        if which == "bookmarks" {
            self.near = antarjala_core::marks::nearby(&store::home());
        }
        if which == "ai" && self.settings.ai_docked {
            if self.panel.as_deref() == Some("ai") {
                self.panel = None;
            }
            self.ai_dock_open = !self.ai_dock_open;
            if self.ai_dock_open {
                self.field_open = false;
                self.refocus = false;
                self.ai_input.update(cx, |s, cx| s.focus(window, cx));
            } else if self.blank_in_front() {
                self.open_field(Mode::Address, window, cx);
            }
            cx.notify();
            return;
        }
        if which == "ai" && self.ai_dock_open {
            self.ai_dock_open = false;
        }
        if self.panel.as_deref() == Some(which) {
            self.close_panel(cx);
            if self.blank_in_front() {
                self.open_field(Mode::Address, window, cx);
            }
            return;
        }
        // The card stands where find is.
        self.close_find(cx);
        self.field_open = false;
        self.refocus = false;
        self.panel = Some(which.to_string());
        self.overlay();
        self.inputs.clear();
        self.query.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        if which == "extensions" {
            for (key, hint) in [("ext_store", "A Chrome Web Store link, or an extension's id"), ("ext_folder", "An unpacked extension's folder, e.g. ~/my-extension")] {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder(tr(hint)));
                self.inputs.push((key.to_string(), input));
            }
        }
        cx.notify();
    }

    pub fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.near = antarjala_core::marks::nearby(&store::home());
        self.open_own(SETTINGS_URL, "Settings", window, cx);
    }

    /// Settings or Downloads as a tab: the one already open in this space, else a new one beside this tab.
    fn open_own(&mut self, url: &str, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.close_panel(cx);
        self.field_open = false;
        let open = self.cur().tabs.iter().find(|t| t.url == url).map(|t| t.id);
        let id = open.unwrap_or_else(|| {
            let id = self.new_tab("", false, Some(self.active()));
            if let Some(t) = self.tab_mut(id) {
                t.url = url.into();
                t.title = title.into();
            }
            id
        });
        self.select(id, window, cx);
    }

    /// Settings' boxes, made the first time its tab is shown (opened, or restored with the session).
    fn ensure_settings_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fill_sync = std::mem::take(&mut self.sync_fill);
        if !self.settings_inputs.is_empty() {
            if fill_sync {
                let p = self.sync_place();
                let port = if p.nas_port == 0 { String::new() } else { p.nas_port.to_string() };
                for (k, v) in [
                    ("sync_folder", p.folder.as_str()), ("sync_webdav_url", &p.webdav_url), ("sync_webdav_user", &p.webdav_user), ("sync_webdav_pass", ""),
                    ("sync_oauth_client_id", &p.oauth_client_id), ("sync_oauth_client_secret", ""), ("sync_oauth_token", ""), ("sync_nas_host", &p.nas_host),
                    ("sync_nas_port", &port), ("sync_nas_user", &p.nas_user), ("sync_nas_pass", ""), ("sync_nas_share", &p.nas_share), ("sync_nas_path", &p.nas_path), ("sync_ssh_key", &p.ssh_key),
                ] {
                    self.sync_input(k, v, window, cx);
                }
            }
            return;
        }
        let place = self.sync_place();
        {
            let engine_hint = fill("Custom engine: {example}", &[("example", "kagi.com/search?q=%s")]);
            let fields = [
                ("custom_engine", self.settings.custom_engine.clone(), engine_hint.as_str()),
                ("wall_value", self.settings.wall_value.clone(), "#hex, or a picture's path"),
                ("space", self.cur().name.clone(), "This space's name"),
                ("kw_word", String::new(), "yt"),
                ("kw_template", String::new(), "youtube.com/results?search_query=%s"),
                ("ext_store", String::new(), "chromewebstore.google.com/detail/…"),
                ("ext_folder", String::new(), "~/my-extension"),
                ("password_app_path", if crate::vault::APPS.iter().any(|a| a.0 == self.settings.password_app) { String::new() } else { self.settings.password_app.clone() }, "/full/path/to/your-adapter"),
                ("bw_server", self.settings.bitwarden_server.clone(), "https://vault.bitwarden.com"),
                ("bw_email", self.settings.bitwarden_email.clone(), "you@example.com"),
                ("bw_password", String::new(), "Master password"),
                ("bw_2fa", String::new(), "2FA code"),
                ("bw_ca_pem", self.settings.bitwarden_ca_pem.clone(), "/path/to/ca.pem (optional)"),
                ("vault_master", String::new(), "Master password"),
                ("vault_master_new", String::new(), "New master password"),
                ("sync_folder", place.folder.clone(), "/path/to/synced-folder"),
                ("sync_webdav_url", place.webdav_url.clone(), "https://nas.example.com/dav"),
                ("sync_webdav_user", place.webdav_user.clone(), "Username"),
                ("sync_webdav_pass", String::new(), "WebDAV password"),
                ("sync_oauth_client_id", place.oauth_client_id.clone(), "OAuth Client ID (optional if built-in)"),
                ("sync_oauth_client_secret", String::new(), "OAuth Client Secret (optional, kept private)"),
                ("sync_oauth_token", String::new(), "Access token (optional manual override)"),
                ("sync_nas_host", place.nas_host.clone(), "nas.local or 192.168.1.10"),
                ("sync_nas_port", if place.nas_port == 0 { String::new() } else { place.nas_port.to_string() }, "Port (default: 22 / 21 / 445 / 2049)"),
                ("sync_nas_user", place.nas_user.clone(), "Username"),
                ("sync_nas_pass", String::new(), "NAS password (kept private)"),
                ("sync_nas_share", place.nas_share.clone(), "Share name or NFS export (/volume1/sync)"),
                ("sync_nas_path", place.nas_path.clone(), "Remote subfolder or local mount path"),
                ("sync_ssh_key", place.ssh_key.clone(), "~/.ssh/id_ed25519 (optional)"),
                ("sync_passphrase", String::new(), "Encryption passphrase (min 8 chars)"),
                ("sync_device_name", self.settings.sync_device_name.clone(), "Linux Laptop"),
                ("ai_endpoint", self.settings.ai_endpoint.clone(), "http://127.0.0.1:11434"),
                ("ai_model", self.settings.ai_model.clone(), "llama3.2"),
                ("ai_api_key", String::new(), "API key"),
            ];
            for (key, value, hint) in fields {
                let masked = matches!(
                    key,
                    "bw_password"
                        | "vault_master"
                        | "vault_master_new"
                        | "sync_webdav_pass"
                        | "sync_oauth_client_secret"
                        | "sync_oauth_token"
                        | "sync_nas_pass"
                        | "sync_passphrase"
                        | "ai_api_key"
                );
                let input = cx.new(|cx| {
                    let s = InputState::new(window, cx).placeholder(tr(hint).to_string()).default_value(value);
                    if masked { s.masked(true) } else { s }
                });
                let k = key.to_string();
                let sub = cx.subscribe_in(&input, window, move |b, s, ev: &InputEvent, w, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. }) && matches!(k.as_str(), "bw_password" | "bw_2fa") {
                        crate::vault::bw_submit(b, w, cx);
                    }
                    if matches!(ev, InputEvent::Change) {
                        let v = s.read(cx).value().to_string();
                        // Another server or account starts over: the password and the code were for the last one.
                        if matches!(k.as_str(), "bw_server" | "bw_email") && !b.bw_busy {
                            crate::vault::bw_reset(b);
                        }
                        match k.as_str() {
                            "custom_engine" => b.settings.custom_engine = v,
                            "wall_value" => b.settings.wall_value = v,
                            "bw_server" => b.settings.bitwarden_server = v.trim().trim_end_matches('/').to_string(),
                            "bw_email" => b.settings.bitwarden_email = v.trim().to_string(),
                            "bw_ca_pem" => b.settings.bitwarden_ca_pem = v.trim().to_string(),
                            "sync_folder" => b.sync_change(|p| p.folder = v.trim().to_string()),
                            "sync_webdav_url" => b.sync_change(|p| p.webdav_url = v.trim().trim_end_matches('/').to_string()),
                            "sync_webdav_user" => b.sync_change(|p| p.webdav_user = v.trim().to_string()),
                            "sync_oauth_client_id" => b.sync_change(|p| p.oauth_client_id = v.trim().to_string()),
                            "sync_nas_host" => b.sync_change(|p| p.nas_host = v.trim().to_string()),
                            "sync_nas_port" => b.sync_change(|p| p.nas_port = v.trim().parse().unwrap_or(0)),
                            "sync_nas_user" => b.sync_change(|p| p.nas_user = v.trim().to_string()),
                            "sync_nas_share" => b.sync_change(|p| p.nas_share = v.trim().to_string()),
                            "sync_nas_path" => b.sync_change(|p| p.nas_path = v.trim().to_string()),
                            "sync_ssh_key" => b.sync_change(|p| p.ssh_key = v.trim().to_string()),
                            "sync_device_name" => b.settings.sync_device_name = v.trim().to_string(),
                            "ai_endpoint" => b.settings.ai_endpoint = v.trim().trim_end_matches('/').to_string(),
                            "ai_model" => b.settings.ai_model = v.trim().to_string(),
                            "space" if !v.trim().is_empty() => b.cur_mut().name = v.trim().to_string(),
                            // Never persist master passwords, 2FA tokens, sync secrets, OAuth tokens, or AI keys in settings.json.
                            "bw_password"
                            | "bw_2fa"
                            | "vault_master"
                            | "vault_master_new"
                            | "sync_webdav_pass"
                            | "sync_oauth_client_secret"
                            | "sync_oauth_token"
                            | "sync_nas_pass"
                            | "sync_passphrase"
                            | "ai_api_key" => return,
                            _ => {}
                        }
                        b.save_soon(cx);
                        cx.notify();
                    }
                });
                self._subs.push(sub);
                self.settings_inputs.push((key.to_string(), input));
            }
        }
    }

    /// Settings › Site keywords › Add: kept only when Keyword.problem has nothing to say.
    pub fn add_keyword(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = |b: &Browser, k: &str, cx: &Context<Self>| {
            b.settings_inputs.iter().find(|(key, _)| key == k).map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default()
        };
        let (word, template) = (value(self, "kw_word", cx), value(self, "kw_template", cx));
        if let Some(problem) = address::keyword_problem(&word, &template, &self.settings.keywords) {
            self.note(&problem, cx);
            return;
        }
        self.settings.keywords.push(store::Keyword { keyword: word.trim().into(), template: address::keyword_address(&template) });
        for (k, i) in &self.settings_inputs {
            if k.starts_with("kw_") {
                i.update(cx, |s, cx| s.set_value("", window, cx));
            }
        }
        self.save_soon(cx);
        cx.notify();
    }

    /// Puts `value` in a settings box, as if typed.
    pub fn sync_input(&mut self, key: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, i)) = self.settings_inputs.iter().find(|(k, _)| k == key) {
            i.update(cx, |s, cx| s.set_value(value.to_string(), window, cx));
        }
    }

    pub fn close_panel(&mut self, cx: &mut Context<Self>) {
        if self.panel.take().is_some() {
            self.refocus = true;
            self.overlay();
            self.focus_page(cx);
            cx.notify();
        }
    }

    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A blank tab and the app's own pages have nothing it could look in.
        if self.tab(self.active()).is_none_or(|t| t.url.is_empty() || own_page(&t.url)) {
            return;
        }
        self.find_open = true;
        self.refocus = false;
        self.overlay();
        self.find.update(cx, |s, cx| {
            s.select_all(window, cx);
            s.focus(window, cx);
        });
        let text = self.find.read(cx).value().to_string();
        if !text.is_empty() {
            web::find(self, &text, cx);
        }
        cx.notify();
    }

    pub fn close_find(&mut self, cx: &mut Context<Self>) {
        if self.find_open {
            self.refocus = true;
            web::find(self, "", cx);
            self.find_open = false;
            self.overlay();
            self.focus_page(cx);
            cx.notify();
        }
    }

    // ---- groups and dragging (TabGroups.swift, PinDrop.swift) ----

    fn space_of(&self, id: u64) -> Option<usize> {
        self.spaces.iter().position(|s| s.tabs.iter().any(|t| t.id == id) || s.groups.iter().any(|g| g.id == id))
    }

    /// A tab let go on `at`, in the space it is in.
    pub fn drop_tab(&mut self, id: u64, at: Drop, cx: &mut Context<Self>) {
        let Some(si) = self.space_of(id) else { return };
        let s = &mut self.spaces[si];
        let target = |x: u64| s.tabs.iter().find(|t| t.id == x).map(|t| (t.pinned, t.group));
        match at {
            Drop::Before(x) => {
                let Some((pinned, group)) = target(x) else { return };
                s.place(id, Some(x), pinned, group);
            }
            Drop::After(x) => {
                let Some((pinned, group)) = target(x) else { return };
                let next = s.tabs.iter().position(|t| t.id == x).and_then(|i| s.tabs[i + 1..].iter().find(|t| t.id != id)).map(|t| t.id);
                s.place(id, next, pinned, group);
            }
            Drop::Heading(g) => {
                let before = s.after_group(g);
                s.place(id, before, false, g);
            }
            Drop::Pins => {
                let before = s.tabs.iter().find(|t| !t.pinned).map(|t| t.id);
                let after_last_pin = s.tabs.iter().rposition(|t| t.pinned).and_then(|i| s.tabs.get(i + 1)).map(|t| t.id);
                s.place(id, after_last_pin.or(before), true, 0);
            }
            Drop::End => s.place(id, None, false, 0),
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub fn add_to_new_group(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(si) = self.space_of(id) else { return };
        let gid = self.next;
        if self.spaces[si].new_group(id, gid).is_none() {
            self.note("A pinned or private tab can't be in a group", cx);
            return;
        }
        self.next += 1;
        self.start_rename(gid, window, cx);
        self.save_soon(cx);
    }

    /// Remove from Group: out of it, just after it.
    pub fn remove_from_group(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(si) = self.space_of(id) {
            let s = &mut self.spaces[si];
            let g = s.tabs.iter().find(|t| t.id == id).map_or(0, |t| t.group);
            if g != 0 {
                let after = s.after_group(g);
                s.place(id, after, false, 0);
            }
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub fn group_mut(&mut self, g: u64) -> Option<&mut Group> {
        self.spaces.iter_mut().flat_map(|s| s.groups.iter_mut()).find(|x| x.id == g)
    }

    pub fn toggle_group(&mut self, g: u64, cx: &mut Context<Self>) {
        if let Some(x) = self.group_mut(g) {
            x.collapsed = !x.collapsed;
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub fn colour_group(&mut self, g: u64, colour: usize, cx: &mut Context<Self>) {
        if let Some(x) = self.group_mut(g) {
            x.colour = colour.min(GROUP_COLOURS.len() - 1);
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub fn start_rename(&mut self, g: u64, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.spaces.iter().find_map(|s| s.group(g)).map(|x| x.name.clone()).unwrap_or_default();
        self.renaming = Some(g);
        self.refocus = false;
        self.rename.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.select_all(window, cx);
            s.focus(window, cx);
        });
        self.overlay();
        cx.notify();
    }

    /// The typed name, kept unless it is empty.
    pub fn finish_rename(&mut self, cx: &mut Context<Self>) {
        let Some(g) = self.renaming.take() else { return };
        let name = self.rename.read(cx).value().trim().to_string();
        if let Some(x) = self.group_mut(g) {
            if !name.is_empty() {
                x.name = name;
            }
        }
        self.refocus = true;
        self.overlay();
        self.save_soon(cx);
        cx.notify();
    }

    pub fn ungroup(&mut self, g: u64, cx: &mut Context<Self>) {
        if let Some(si) = self.space_of(g) {
            self.spaces[si].ungroup(g);
        }
        self.save_soon(cx);
        cx.notify();
    }

    /// Close Group: the group and every tab in it.
    pub fn close_group(&mut self, g: u64, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<u64> = self.spaces.iter().flat_map(|s| s.tabs.iter()).filter(|t| t.group == g).map(|t| t.id).collect();
        for id in ids {
            self.close(id, window, cx);
        }
    }

    /// New Tab in Group: at the group's end, with the field.
    pub fn new_tab_in_group(&mut self, g: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(si) = self.space_of(g) else { return };
        let Some(last) = self.spaces[si].tabs.iter().rev().find(|t| t.group == g).map(|t| t.id) else { return };
        if let Some(x) = self.group_mut(g) {
            x.collapsed = false;
        }
        self.space = si;
        let id = self.new_tab("", false, Some(last));
        self.select(id, window, cx);
        self.open_field(Mode::Address, window, cx);
    }

    // ---- link peek (Peek.swift) ----

    pub fn open_peek(&mut self, url: &str, from: u64, window: &mut Window, cx: &mut Context<Self>) {
        let private = self.tab(from).map_or(false, |t| t.private);
        if !self.settings.peek {
            let n = self.new_tab(url, private, Some(from));
            self.select(n, window, cx);
            return;
        }
        self.close_peek(cx);
        let id = self.next;
        self.next += 1;
        self.peek = Some(Peek { tab: Tab::new(id, url, "", false, private), from });
        if let Some(v) = web::make(self, id, private, window, cx) {
            let handle = v.read(cx).handle();
            if let Some(p) = self.peek.as_mut() {
                p.tab.view = Some(v);
                p.tab.handle = Some(handle.clone());
            }
            web::open(self, &handle, url);
        }
        self.overlay();
        cx.notify();
    }

    pub fn close_peek(&mut self, cx: &mut Context<Self>) {
        if self.peek.take().is_some() {
            self.refocus = true;
            self.overlay();
            self.focus_page(cx);
            cx.notify();
        }
    }

    /// Open as Tab: the peek's page into the row after the tab it came from, loaded as it is.
    pub fn keep_peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Peek { mut tab, from }) = self.peek.take() else { return };
        let si = self.space_of(from).unwrap_or(self.space);
        let s = &mut self.spaces[si];
        let at = s.tabs.iter().position(|t| t.id == from).map_or(s.tabs.len(), |i| i + 1);
        tab.group = s.tabs.iter().find(|t| t.id == from).map_or(0, |t| t.group);
        let id = tab.id;
        s.tabs.insert(at, tab);
        s.tidy();
        self.overlay();
        self.select(id, window, cx);
    }

    // ---- translate (another engine: Google's website translator) ----

    /// Translate Page, or Show Original on a page already translated.
    pub fn translate(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some((url, original)) = self.tab(id).map(|t| (t.url.clone(), t.original.clone())) else { return };
        if let Some(back) = original {
            if let Some(t) = self.tab_mut(id) {
                t.original = None;
            }
            self.load(id, &back, window, cx);
            return;
        }
        if !url.starts_with("http://") && !url.starts_with("https://") {
            self.note("Only a website can be translated", cx);
            return;
        }
        let to = translate_url(&url, &language(&self.settings.translate_to));
        if let Some(t) = self.tab_mut(id) {
            t.original = Some(url);
        }
        self.load(id, &to, window, cx);
    }

    // ---- Home tiles (HomeTiles.swift) ----

    /// The sites of the bookmark folder called Home, in its order; 12 at most.
    pub fn tiles(&self) -> Vec<&Bookmark> {
        self.bookmarks.iter().filter(|b| is_tile(b)).take(12).collect()
    }

    pub fn add_tile(&mut self, url: &str, title: &str, cx: &mut Context<Self>) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            self.note("Only a website's address, http or https, can be a tile.", cx);
            return;
        }
        if self.tiles().iter().any(|b| b.url == url) {
            self.note("That site is a tile already.", cx);
            return;
        }
        if self.tiles().len() >= 12 {
            self.note(&fill("There's room for {n} tiles.", &[("n", "12")]), cx);
            return;
        }
        self.bookmarks.push(Bookmark { url: url.into(), title: title.into(), folder: "Home".into() });
        self.save_soon(cx);
        cx.notify();
    }

    pub fn add_typed_tile(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.tile.read(cx).value().to_string();
        self.adding_tile = false;
        self.tile.update(cx, |s, cx| s.set_value("", window, cx));
        match address::address(&typed).filter(|u| u.starts_with("http")) {
            Some(url) => {
                let title = address::bare(&url);
                self.add_tile(&url, &title, cx);
            }
            None => self.note("That isn't a website's address.", cx),
        }
        self.refocus = true;
        cx.notify();
    }

    /// × on a tile: out of Home, and so off the new tab.
    pub fn remove_tile(&mut self, url: &str, cx: &mut Context<Self>) {
        self.bookmarks.retain(|b| !(is_tile(b) && b.url == url));
        if !self.bookmarks.iter().any(|b| b.url == url) {
            antarjala_core::sync::mark_bookmark_deleted(url);
        }
        self.save_soon(cx);
        cx.notify();
    }

    /// A tile dragged onto another takes its place; nothing else in the bookmarks moves.
    pub fn move_tile(&mut self, from: &str, to: &str, cx: &mut Context<Self>) {
        let slots: Vec<usize> = self.bookmarks.iter().enumerate().filter(|(_, b)| is_tile(b)).map(|(i, _)| i).collect();
        let mut tiles: Vec<Bookmark> = slots.iter().map(|i| self.bookmarks[*i].clone()).collect();
        let (Some(a), Some(b)) = (tiles.iter().position(|t| t.url == from), tiles.iter().position(|t| t.url == to)) else { return };
        let moved = tiles.remove(a);
        tiles.insert(b, moved);
        for (slot, tile) in slots.into_iter().zip(tiles) {
            self.bookmarks[slot] = tile;
        }
        self.save_soon(cx);
        cx.notify();
    }

    // ---- layout ----

    pub fn toggle_layout(&mut self, cx: &mut Context<Self>) {
        self.settings.layout = if self.settings.layout == "top" { "side".into() } else { "top".into() };
        self.save_soon(cx);
        cx.notify();
    }

    pub fn toggle_fold(&mut self, cx: &mut Context<Self>) {
        if self.settings.layout != "top" {
            self.settings.folded = !self.settings.folded;
            self.side_shown = false;
            self.save_soon(cx);
            cx.notify();
        }
    }

    pub fn stop_agent(&mut self, cx: &mut Context<Self>) {
        self.settings.mcp_enabled = false;
        self.agent_active = None;
        self.save_soon(cx);
        self.note("MCP agent stopped", cx);
        cx.notify();
    }

    pub fn run_palette_cmd(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "settings" => self.open_settings(window, cx),
            "passwords" => self.open_panel("passwords", window, cx),
            "downloads" => self.open_panel("downloads", window, cx),
            "history" => self.open_panel("history", window, cx),
            "bookmarks" => self.open_panel("bookmarks", window, cx),
            "extensions" => {
                self.settings_section = "extensions".into();
                self.open_settings(window, cx);
            }
            "sync" => self.sync_now(cx),
            "ai" => self.open_panel("ai", window, cx),
            "compact" => self.toggle_compact_side(cx),
            "fold" => self.toggle_fold(cx),
            "split" => self.split(window, cx),
            "dusk" => web::dusk_here(self, cx),
            "private" => self.new_tab_and_field(true, window, cx),
            _ => {}
        }
    }

    /// The sync place Settings shows, with what is typed for it.
    pub fn sync_place(&self) -> store::SyncPlace {
        self.sync_draft.clone().unwrap_or_else(|| self.settings.sync_place(self.sync_at))
    }

    pub fn sync_change(&mut self, change: impl FnOnce(&mut store::SyncPlace)) {
        let was = self.sync_place();
        let mut p = was.clone();
        change(&mut p);
        if p != was {
            self.sync_draft = Some(p);
        }
    }

    /// Settings shows another place, or the one it shows as it is kept.
    pub fn sync_show(&mut self, at: usize) {
        self.sync_at = at;
        self.sync_draft = None;
        self.sync_fill = true;
        self.sync_status_msg.clear();
    }

    /// This place no longer gets a copy; the ones after it move up.
    pub fn sync_remove(&mut self, cx: &mut Context<Self>) {
        self.sync_let_go();
        self.save_soon(cx);
        cx.notify();
    }

    pub fn sync_let_go(&mut self) {
        if self.sync_at <= self.settings.sync_more.len() && antarjala_core::sync::remove_place(self.sync_at).is_ok() {
            // What sync wrote, and nothing else: the rest here may be newer than the file.
            self.sync_take();
        }
        if self.settings.sync_mode == "off" {
            self.other_devices.clear();
        }
        self.sync_show(0);
    }

    /// The core's word on where sync goes.
    pub fn sync_take(&mut self) {
        let s = store::load_settings();
        for n in 0..store::SYNC_PLACES {
            if n <= s.sync_more.len() {
                self.settings.set_sync_place(n, s.sync_place(n));
            }
        }
        self.settings.sync_more.truncate(s.sync_more.len());
        self.settings.sync_include_vault = s.sync_include_vault;
        self.settings.sync_device_name = s.sync_device_name;
    }

    pub fn start_sync_oauth(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = self.sync_place().mode;
        let get = |b: &Browser, k: &str, cx: &Context<Browser>| {
            b.settings_inputs.iter().find(|(key, _)| key == k).map(|(_, i)| i.read(cx).value().to_string()).unwrap_or_default()
        };
        let cid = get(self, "sync_oauth_client_id", cx);
        let csec = get(self, "sync_oauth_client_secret", cx);
        self.sync_input("sync_oauth_client_secret", "", window, cx);
        match antarjala_core::sync::start_oauth_login(self.sync_at, &mode, &cid, &csec) {
            Ok(start) => {
                self.sync_status_msg = tr("Waiting for browser authorization…").into();
                self.note("Waiting for browser authorization…", cx);
                let id = self.new_tab(&start.auth_url, false, None);
                self.select(id, window, cx);
                std::thread::spawn(move || {
                    for _ in 0..360 {
                        std::thread::sleep(std::time::Duration::from_millis(500));
                        let prog = antarjala_core::sync::oauth_poll();
                        match prog.status.as_str() {
                            "ok" => {
                                crate::ipc::post_ui(move |b, _, cx| {
                                    b.sync_status_msg = prog.message.clone();
                                    b.note(&prog.message, cx);
                                    cx.notify();
                                });
                                break;
                            }
                            "error" => {
                                crate::ipc::post_ui(move |b, _, cx| {
                                    b.sync_status_msg = prog.message.clone();
                                    b.note(&prog.message, cx);
                                    cx.notify();
                                });
                                break;
                            }
                            _ => {}
                        }
                    }
                });
            }
            Err(e) => {
                self.sync_status_msg = e.clone();
                self.note(&e, cx);
            }
        }
        cx.notify();
    }

    /// What a sync brought, and the places it couldn't reach.
    fn sync_done(&mut self, rep: &antarjala_core::sync::SyncReport, had: &[store::Bookmark], cx: &mut Context<Self>) {
        // One changed here meanwhile stays; what came is there again at the next sync.
        if self.bookmarks == had {
            self.bookmarks = store::load("bookmarks.json");
        }
        self.hidden = store::load("hidden.json");
        if rep.keywords_merged > 0 {
            self.settings.keywords = store::load_settings().keywords;
        }
        self.other_devices = antarjala_core::sync::other_devices();
        self.sync_status_msg = fill("Synced ({p} devices, {b} bookmarks)", &[("p", &rep.peers_seen.to_string()), ("b", &rep.bookmarks_merged.to_string())]);
        if let Some((n, why)) = rep.failed.first() {
            self.note(&fill("Sync place {n} couldn't be reached: {why}", &[("n", &n.to_string()), ("why", tr(why))]), cx);
        }
    }

    pub fn sync_now(&mut self, cx: &mut Context<Self>) {
        let tabs: Vec<antarjala_core::sync::SyncTab> = self
            .spaces
            .iter()
            .flat_map(|s| s.tabs.iter())
            .filter(|t| !t.private && (t.url.starts_with("http://") || t.url.starts_with("https://")))
            .map(|t| antarjala_core::sync::SyncTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned })
            .collect();
        let had = self.bookmarks.clone();
        self.sync_status_msg = tr("Syncing…").into();
        cx.notify();
        std::thread::spawn(move || {
            let res = antarjala_core::sync::sync_now(tabs);
            crate::ipc::post_ui(move |b, _, cx| {
                match res {
                    Ok(rep) => {
                        b.sync_done(&rep, &had, cx);
                        if rep.failed.is_empty() {
                            b.note("Sync complete", cx);
                        }
                    }
                    Err(e) => {
                        b.sync_status_msg = e.clone();
                        b.note(&e, cx);
                    }
                }
                cx.notify();
            });
        });
    }

    /// Shows an entry's password and its two-factor code, or hides them. The code's time is counted on the
    /// screen, and drawing it keeps the vault from locking itself: so what is shown hides again in two minutes.
    pub fn reveal(&mut self, id: &str, cx: &mut Context<Self>) {
        cx.notify();
        if self.vault_reveal.remove(id) {
            return;
        }
        let id = id.to_string();
        self.vault_reveal.insert(id.clone());
        cx.spawn(async move |this, cx| {
            for left in (0..120).rev() {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let on = this.update(cx, |b, cx| {
                    if left == 0 {
                        b.vault_reveal.remove(&id);
                    }
                    cx.notify();
                    b.vault_reveal.contains(&id)
                });
                if !on.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn pw_gen_refresh(&mut self) {
        let s = &self.settings;
        if s.gen_mode == "passphrase" {
            self.pw_gen_preview = antarjala_core::crypto::generate_passphrase_opts(
                s.gen_words as usize,
                &s.gen_separator,
                s.gen_capitalize,
                s.gen_include_number,
            );
            self.pw_gen_bits = antarjala_core::crypto::entropy_bits_passphrase(s.gen_words as usize, s.gen_include_number);
        } else {
            self.pw_gen_preview = antarjala_core::crypto::generate_password_opts(
                s.gen_length as usize,
                s.gen_upper,
                s.gen_lower,
                s.gen_digits,
                s.gen_symbols,
                s.gen_avoid_ambiguous,
            );
            self.pw_gen_bits = antarjala_core::crypto::entropy_bits_password(
                s.gen_length as usize,
                s.gen_upper,
                s.gen_lower,
                s.gen_digits,
                s.gen_symbols,
                s.gen_avoid_ambiguous,
            );
        }
    }

    pub fn pw_start_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pw_edit_id.clear();
        for inp in [&self.pw_name, &self.pw_url, &self.pw_user, &self.pw_pass, &self.pw_totp, &self.pw_notes] {
            inp.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.pw_form_open = true;
        self.pw_name.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    pub fn pw_start_edit(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let is_bw = crate::vault::keeper(&self.settings) == crate::vault::Keeper::Bitwarden;
        let Ok(e) = (if is_bw { antarjala_core::bitwarden::get_entry(id) } else { antarjala_core::vault::get_entry(id) }) else { return };
        self.pw_edit_id = e.id;
        let url = e.uris.first().map(|u| u.uri.clone()).unwrap_or_default();
        self.pw_name.update(cx, |s, cx| s.set_value(e.name, window, cx));
        self.pw_url.update(cx, |s, cx| s.set_value(url, window, cx));
        self.pw_user.update(cx, |s, cx| s.set_value(e.user, window, cx));
        self.pw_pass.update(cx, |s, cx| s.set_value(e.pass, window, cx));
        self.pw_totp.update(cx, |s, cx| s.set_value(e.totp, window, cx));
        self.pw_notes.update(cx, |s, cx| s.set_value(e.notes, window, cx));
        self.pw_form_open = true;
        self.pw_name.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    pub fn pw_save_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.pw_name.read(cx).value().trim().to_string();
        let url_raw = self.pw_url.read(cx).value().trim().to_string();
        let user = self.pw_user.read(cx).value().trim().to_string();
        let pass = self.pw_pass.read(cx).value().to_string();
        let totp = self.pw_totp.read(cx).value().trim().to_string();
        let notes = self.pw_notes.read(cx).value().trim().to_string();
        if url_raw.is_empty() && name.is_empty() {
            self.note("Enter a site or name", cx);
            return;
        }
        let uri = if url_raw.is_empty() {
            String::new()
        } else if url_raw.contains("://") {
            url_raw
        } else {
            format!("https://{url_raw}")
        };
        let uris = if uri.is_empty() {
            vec![]
        } else {
            vec![antarjala_core::vault::VaultUri { uri, match_mode: 0 }]
        };
        let entry = antarjala_core::vault::VaultEntry {
            id: self.pw_edit_id.clone(),
            name,
            uris,
            user,
            pass,
            totp,
            notes,
            ..Default::default()
        };
        let is_bw = crate::vault::keeper(&self.settings) == crate::vault::Keeper::Bitwarden;
        // Bitwarden's goes to its server: not while the window waits for it.
        let edit = !entry.id.is_empty();
        let saved_id = entry.id.clone();
        let saved_host = entry.uris.first().map(|u| crate::address::host(&u.uri)).unwrap_or_default();
        let saved_user = entry.user.clone();
        let task = cx.background_executor().spawn(async move {
            match (is_bw, edit) {
                (true, true) => antarjala_core::bitwarden::edit_cipher(entry),
                (true, false) => antarjala_core::bitwarden::save_cipher(entry),
                (false, true) => antarjala_core::vault::edit_entry(entry),
                (false, false) => antarjala_core::vault::save_entry(entry),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let res = task.await;
            let _ = this.update_in(cx, |b, window, cx| match res {
                Ok(_) => {
                    if b.vault_save.as_ref().is_some_and(|ps| {
                        (!saved_host.is_empty() && ps.host == saved_host && ps.user == saved_user)
                            || (!ps.existing_id.is_empty() && ps.existing_id == saved_id)
                    }) {
                        b.vault_save = None;
                    }
                    b.pw_form_open = false;
                    b.pw_edit_id.clear();
                    for inp in [&b.pw_name, &b.pw_url, &b.pw_user, &b.pw_pass, &b.pw_totp, &b.pw_notes] {
                        inp.update(cx, |s, cx| s.set_value("", window, cx));
                    }
                    b.note("Login saved", cx);
                    cx.notify();
                }
                Err(e) => b.note(&e, cx),
            });
        })
        .detach();
    }

    pub fn toggle_ai_dock_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.ai_docked = !self.settings.ai_docked;
        store::save("settings.json", &self.settings);
        if self.settings.ai_docked {
            self.panel = None;
            self.ai_dock_open = true;
            self.ai_input.update(cx, |s, cx| s.focus(window, cx));
        } else {
            self.ai_dock_open = false;
            self.panel = Some("ai".into());
            self.overlay();
            self.ai_input.update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    pub fn check_vault_breaches(&mut self, cx: &mut Context<Self>) {
        if self.vault_hibp_busy {
            return;
        }
        let is_bw = crate::vault::keeper(&self.settings) == crate::vault::Keeper::Bitwarden;
        let pairs = if is_bw {
            antarjala_core::bitwarden::password_pairs()
        } else {
            antarjala_core::vault::password_pairs()
        };
        let pairs = match pairs {
            Ok(p) => p,
            Err(_) => {
                self.vault_hibp_error = tr("Vault is locked").to_string();
                cx.notify();
                return;
            }
        };
        if pairs.is_empty() {
            self.vault_hibp_results.clear();
            self.vault_hibp_checked = true;
            self.vault_hibp_error.clear();
            self.note("No breached passwords found", cx);
            cx.notify();
            return;
        }
        self.vault_hibp_busy = true;
        self.vault_hibp_error.clear();
        cx.notify();
        std::thread::spawn(move || {
            let res = antarjala_core::hibp::audit_entries(&pairs);
            crate::ipc::post_ui(move |b, _, cx| {
                b.vault_hibp_busy = false;
                match res {
                    Ok(map) => {
                        let breached = map.values().filter(|&&c| c > 0).count();
                        b.vault_hibp_results = map;
                        b.vault_hibp_checked = true;
                        b.vault_hibp_error.clear();
                        if breached > 0 {
                            b.note(&fill("Found {n} breached passwords", &[("n", &breached.to_string())]), cx);
                        } else {
                            b.note("No breached passwords found", cx);
                        }
                    }
                    Err(e) => {
                        b.vault_hibp_error = e;
                    }
                }
                cx.notify();
            });
        });
    }

    pub fn ai_summarize(&mut self, cx: &mut Context<Self>) {
        let tid = self.active();
        let settings = self.settings.clone();
        let fallback_title = self.tab(tid).map(|t| t.title.clone()).unwrap_or_default();
        let fallback_url = self.tab(tid).map(|t| t.url.clone()).unwrap_or_default();
        let site_label = address::host(&fallback_url).trim_start_matches("www.").to_string();
        self.ai_busy = true;
        self.ai_error.clear();
        self.ai_answer.clear();
        cx.notify();
        web::eval_json(self, tid, "window.__searchAgentText ? window.__searchAgentText() : JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})", cx, move |res| {
            std::thread::spawn(move || {
                let raw = res.unwrap_or_default();
                let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
                let page = antarjala_core::ai::PageContext {
                    title: v["title"].as_str().unwrap_or(&fallback_title).into(),
                    url: v["url"].as_str().unwrap_or(&fallback_url).into(),
                    text: v["text"].as_str().unwrap_or("").into(),
                };
                let ans = antarjala_core::ai::summarize(&settings, &page);
                crate::ipc::post_ui(move |b, _, cx| {
                    b.ai_busy = false;
                    match ans {
                        Ok(t) => {
                            if b.ai_dock_open {
                                b.ai_history.push(antarjala_core::ai::ChatTurn { role: "user".into(), content: tr("Summarize page").into(), site: site_label.clone() });
                                b.ai_history.push(antarjala_core::ai::ChatTurn { role: "assistant".into(), content: t.clone(), site: site_label });
                                if b.ai_history.len() > 24 {
                                    let drain = b.ai_history.len() - 24;
                                    b.ai_history.drain(..drain);
                                }
                            }
                            b.ai_answer = t;
                        }
                        Err(e) => b.ai_error = e,
                    }
                    cx.notify();
                });
            });
        });
    }

    fn collect_open_pages(
        &mut self,
        tab_ids: Vec<u64>,
        cx: &Context<Self>,
        done: impl FnOnce(Vec<antarjala_core::ai::PageContext>) + 'static,
    ) {
        if tab_ids.is_empty() {
            done(vec![]);
            return;
        }
        let acc = std::rc::Rc::new(std::cell::RefCell::new((tab_ids.len(), Vec::new(), Some(Box::new(done) as Box<dyn FnOnce(Vec<antarjala_core::ai::PageContext>)>))));
        for tid in tab_ids {
            let fallback_title = self.tab(tid).map(|t| t.title.clone()).unwrap_or_default();
            let fallback_url = self.tab(tid).map(|t| t.url.clone()).unwrap_or_default();
            let acc_c = acc.clone();
            web::eval_json(
                self,
                tid,
                "window.__searchAgentText ? window.__searchAgentText() : JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})",
                cx,
                move |res| {
                    let mut st = acc_c.borrow_mut();
                    if let Ok(raw) = res {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                            let text = v["text"].as_str().unwrap_or("").to_string();
                            if !text.trim().is_empty() {
                                st.1.push(antarjala_core::ai::PageContext {
                                    title: v["title"].as_str().unwrap_or(&fallback_title).into(),
                                    url: v["url"].as_str().unwrap_or(&fallback_url).into(),
                                    text,
                                });
                            }
                        }
                    }
                    st.0 = st.0.saturating_sub(1);
                    if st.0 == 0 {
                        let pages = std::mem::take(&mut st.1);
                        if let Some(cb) = st.2.take() {
                            drop(st);
                            cb(pages);
                        }
                    }
                },
            );
        }
    }

    pub fn maybe_auto_sync(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("SEARCH_TEST").is_some() {
            return;
        }
        let mins = self.settings.sync_interval_minutes;
        if mins == 0 {
            return;
        }
        if !antarjala_core::sync::status().configured {
            return;
        }
        let now = store::now();
        if now.saturating_sub(self.last_auto_sync) < u64::from(mins) * 60 {
            return;
        }
        self.last_auto_sync = now;
        let tabs: Vec<antarjala_core::sync::SyncTab> = self
            .spaces
            .iter()
            .flat_map(|s| s.tabs.iter())
            .filter(|t| !t.private && (t.url.starts_with("http://") || t.url.starts_with("https://")))
            .map(|t| antarjala_core::sync::SyncTab { url: t.url.clone(), title: t.title.clone(), pinned: t.pinned })
            .collect();
        let had = self.bookmarks.clone();
        std::thread::spawn(move || {
            // Why it couldn't is in each place's status.
            let rep = antarjala_core::sync::sync_now(tabs).ok();
            crate::ipc::post_ui(move |b, _, cx| {
                if let Some(rep) = &rep {
                    b.sync_done(rep, &had, cx);
                }
                cx.notify();
            });
        });
        let _ = cx;
    }

    pub fn cleanup_idle_agent_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::env::var_os("SEARCH_TEST").is_some() {
            return;
        }
        let last = crate::mcp::last_agent_activity();
        let quiet = store::now().saturating_sub(last);
        // An agent that closed its tabs and said nothing for a minute is done: its bar goes.
        if quiet >= 60 && self.agent_active.is_some() && !self.tabs_all().any(|t| t.agent_owned && !t.private) {
            self.agent_active = None;
            cx.notify();
        }
        if last == 0 || quiet < 1800 {
            return;
        }
        let stale: Vec<u64> = self
            .tabs_all()
            .filter(|t| t.agent_owned && !t.human_took_over && !t.pinned)
            .map(|t| t.id)
            .collect();
        if stale.is_empty() {
            return;
        }
        for id in stale {
            self.close(id, window, cx);
        }
        if !self.tabs_all().any(|t| t.agent_owned && !t.private) {
            self.agent_active = None;
        }
        cx.notify();
    }

    pub fn ai_clear_chat(&mut self, cx: &mut Context<Self>) {
        self.ai_history.clear();
        self.ai_answer.clear();
        self.ai_error.clear();
        cx.notify();
    }

    pub fn ai_ask(&mut self, cx: &mut Context<Self>) {
        let q = self.ai_input.read(cx).value().trim().to_string();
        if q.is_empty() {
            return;
        }
        let settings = self.settings.clone();
        let history = self.ai_history.clone();
        self.ai_busy = true;
        self.ai_error.clear();
        self.ai_answer.clear();
        cx.notify();
        if self.ai_all_tabs {
            let ids: Vec<u64> = self
                .cur()
                .tabs
                .iter()
                .filter(|t| !t.private && t.view.is_some() && (t.url.starts_with("http://") || t.url.starts_with("https://")))
                .take(6)
                .map(|t| t.id)
                .collect();
            self.collect_open_pages(ids, cx, move |pages| {
                std::thread::spawn(move || {
                    let ans = antarjala_core::ai::ask_chat(&settings, &q, &history, &pages);
                    crate::ipc::post_ui(move |b, w, cx| {
                        b.ai_busy = false;
                        match ans {
                            Ok(t) => {
                                let site = tr("All open tabs").to_string();
                                b.ai_history.push(antarjala_core::ai::ChatTurn { role: "user".into(), content: q, site: site.clone() });
                                b.ai_history.push(antarjala_core::ai::ChatTurn { role: "assistant".into(), content: t.clone(), site });
                                if b.ai_history.len() > 24 {
                                    let drain = b.ai_history.len() - 24;
                                    b.ai_history.drain(..drain);
                                }
                                b.ai_answer = t;
                                b.ai_input.update(cx, |s, cx| s.set_value("", w, cx));
                            }
                            Err(e) => b.ai_error = e,
                        }
                        cx.notify();
                    });
                });
            });
            return;
        }
        let tid = self.active();
        let fallback_title = self.tab(tid).map(|t| t.title.clone()).unwrap_or_default();
        let fallback_url = self.tab(tid).map(|t| t.url.clone()).unwrap_or_default();
        let site_label = address::host(&fallback_url).trim_start_matches("www.").to_string();
        web::eval_json(self, tid, "window.__searchAgentText ? window.__searchAgentText() : JSON.stringify({title:document.title,url:location.href,text:(document.body&&document.body.innerText||'').slice(0,24000)})", cx, move |res| {
            std::thread::spawn(move || {
                let raw = res.unwrap_or_default();
                let v: serde_json::Value = serde_json::from_str(&raw).unwrap_or_default();
                let page = antarjala_core::ai::PageContext {
                    title: v["title"].as_str().unwrap_or(&fallback_title).into(),
                    url: v["url"].as_str().unwrap_or(&fallback_url).into(),
                    text: v["text"].as_str().unwrap_or("").into(),
                };
                let pages = if page.text.trim().is_empty() { vec![] } else { vec![page] };
                let ans = antarjala_core::ai::ask_chat(&settings, &q, &history, &pages);
                crate::ipc::post_ui(move |b, w, cx| {
                    b.ai_busy = false;
                    match ans {
                        Ok(t) => {
                            b.ai_history.push(antarjala_core::ai::ChatTurn { role: "user".into(), content: q, site: site_label.clone() });
                            b.ai_history.push(antarjala_core::ai::ChatTurn { role: "assistant".into(), content: t.clone(), site: site_label });
                            if b.ai_history.len() > 24 {
                                let drain = b.ai_history.len() - 24;
                                b.ai_history.drain(..drain);
                            }
                            b.ai_answer = t;
                            b.ai_input.update(cx, |s, cx| s.set_value("", w, cx));
                        }
                        Err(e) => b.ai_error = e,
                    }
                    cx.notify();
                });
            });
        });
    }

    pub fn ai_compare_tabs(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<u64> = self
            .cur()
            .tabs
            .iter()
            .filter(|t| !t.private && t.view.is_some() && (t.url.starts_with("http://") || t.url.starts_with("https://")))
            .take(6)
            .map(|t| t.id)
            .collect();
        if ids.len() < 2 {
            self.note("Open at least two web tabs to compare", cx);
            return;
        }
        let settings = self.settings.clone();
        self.ai_busy = true;
        self.ai_error.clear();
        self.ai_answer.clear();
        cx.notify();
        self.collect_open_pages(ids, cx, move |pages| {
            std::thread::spawn(move || {
                let ans = antarjala_core::ai::compare_tabs(&settings, &pages);
                crate::ipc::post_ui(move |b, _, cx| {
                    b.ai_busy = false;
                    match ans {
                        Ok(t) => {
                            if b.ai_dock_open {
                                let site = tr("All open tabs").to_string();
                                b.ai_history.push(antarjala_core::ai::ChatTurn { role: "user".into(), content: tr("Compare tabs").into(), site: site.clone() });
                                b.ai_history.push(antarjala_core::ai::ChatTurn { role: "assistant".into(), content: t.clone(), site });
                                if b.ai_history.len() > 24 {
                                    let drain = b.ai_history.len() - 24;
                                    b.ai_history.drain(..drain);
                                }
                            }
                            b.ai_answer = t;
                        }
                        Err(e) => b.ai_error = e,
                    }
                    cx.notify();
                });
            });
        });
    }

    pub fn ai_tidy_tabs(&mut self, cx: &mut Context<Self>) {
        let tabs: Vec<(u64, String, String)> = self
            .cur()
            .tabs
            .iter()
            .filter(|t| !t.pinned && !t.private && (t.url.starts_with("http://") || t.url.starts_with("https://")))
            .map(|t| (t.id, t.title.clone(), t.url.clone()))
            .collect();
        if tabs.is_empty() {
            self.note("No open web tabs to tidy", cx);
            return;
        }
        let settings = self.settings.clone();
        self.ai_busy = true;
        self.ai_error.clear();
        cx.notify();
        std::thread::spawn(move || {
            let res = antarjala_core::ai::tidy_tabs(&settings, &tabs);
            crate::ipc::post_ui(move |b, _, cx| {
                b.ai_busy = false;
                match res {
                    Ok(items) => {
                        let mut grouped = 0usize;
                        for (ci, item) in items.iter().enumerate() {
                            let gname = item.group.trim();
                            if gname.is_empty() || b.tab(item.tab_id).is_none() {
                                continue;
                            }
                            let existing = b.cur().groups.iter().find(|g| g.name.eq_ignore_ascii_case(gname)).map(|g| g.id);
                            let gid = match existing {
                                Some(id) => id,
                                None => {
                                    let nid = b.next;
                                    b.next += 1;
                                    if let Some(id) = b.cur_mut().new_group(item.tab_id, nid) {
                                        if let Some(g) = b.cur_mut().groups.iter_mut().find(|x| x.id == id) {
                                            g.name = gname.into();
                                            g.colour = (ci % (GROUP_COLOURS.len() - 1)) + 1;
                                        }
                                        id
                                    } else {
                                        continue;
                                    }
                                }
                            };
                            if let Some(t) = b.tab_mut(item.tab_id) {
                                if !t.pinned && !t.private {
                                    t.group = gid;
                                    grouped += 1;
                                }
                            }
                        }
                        b.cur_mut().tidy();
                        b.save_soon(cx);
                        b.ai_answer = fill("Organized {n} tabs into groups.", &[("n", &grouped.to_string())]);
                    }
                    Err(e) => b.ai_error = e,
                }
                cx.notify();
            });
        });
    }

    pub fn toggle_compact_side(&mut self, cx: &mut Context<Self>) {
        if self.settings.layout != "top" {
            self.settings.side_compact = !self.settings.side_compact;
            self.settings.folded = false;
            self.side_shown = false;
            self.save_soon(cx);
            cx.notify();
        }
    }

    pub fn toggle_sidebar_button(&mut self, cx: &mut Context<Self>) {
        if self.settings.folded || self.settings.side_hides {
            self.settings.folded = false;
            self.settings.side_hides = false;
            self.side_shown = false;
        } else {
            self.settings.side_compact = !self.settings.side_compact;
        }
        self.save_soon(cx);
        cx.notify();
    }

    pub fn settings_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        store::downloads_to(&self.settings.download_folder);
        let keeper = (self.settings.passwords.clone(), self.settings.password_app.clone());
        if keeper != self.offer_keeper {
            self.offer = None;
            self.offer_keeper = keeper;
            crate::vault::passkey_decline(self, cx);
            crate::vault::passkey_keep_key(self);
            crate::web::passkeys_all(self);
        }
        if crate::lang::speak(&self.settings.language) {
            for (input, hint) in [
                (&self.query, "Search"),
                (&self.find, "Find on page"),
                (&self.rename, "Group name"),
                (&self.edit, "Search or enter address"),
                (&self.tile, "Site address"),
                (&self.settings_find, "Find a setting"),
                (&self.downloads_find, "Search downloads"),
            ] {
                input.update(cx, |s, cx| s.set_placeholder(tr(hint), window, cx));
            }
            // Made again in the new language the next time Settings draws them.
            self.settings_inputs.clear();
            self.ensure_settings_inputs(window, cx);
        }
        if self.sync_fill {
            self.ensure_settings_inputs(window, cx);
        }
        web::theme(self, cx);
        web::tune_all(self);
        web::dusk_all(self);
        crate::glass(window, self.settings.glass);
        self.glass_box = None;
        crate::component_theme(self.dark(), cx);
        self.save_soon(cx);
        cx.notify();
    }

    // ---- split view ----

    /// The shortcut: this page beside the next tab (a new one when there is none), or a split taken apart.
    pub fn split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cur().split().is_some() {
            return self.separate(cx);
        }
        let cur = self.active();
        let rest: Vec<u64> = self.cur().tabs.iter().filter(|t| !t.pinned).map(|t| t.id).collect();
        let next = rest.iter().position(|x| *x == cur).and_then(|i| rest.get(i + 1)).copied();
        let free = next.filter(|n| self.cur().split_of(*n).is_none() && self.tab(*n).map_or(false, |t| t.url != SETTINGS_URL));
        let other = free.unwrap_or_else(|| self.new_tab("", false, Some(cur)));
        self.merge(other, cur, window, cx);
    }

    /// Puts `id` on screen beside `with`, joining the split `with` is in: up to four pages.
    pub fn merge(&mut self, id: u64, with: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(si) = self.space_of(with).filter(|s| self.space_of(id) == Some(*s)) else { return };
        if [id, with].iter().any(|t| self.tab(*t).map_or(true, |t| t.url == SETTINGS_URL)) {
            return self.note("Settings can't be split", cx);
        }
        let s = &mut self.spaces[si];
        if id == with || s.split_of(with).map_or(false, |sp| sp.tabs.contains(&id)) {
            return;
        }
        if s.split_of(with).map_or(false, |sp| sp.tabs.len() >= 4) {
            return self.note("A split holds up to four pages", cx);
        }
        for sp in s.splits.iter_mut() {
            sp.tabs.retain(|t| *t != id);
        }
        match s.splits.iter_mut().find(|sp| sp.tabs.contains(&with)) {
            Some(sp) => sp.tabs.push(id),
            None => s.splits.push(Split { tabs: vec![with, id], x: 0.5, y: 0.5 }),
        }
        // In the column it stands right after the tab it joined.
        let group = s.tabs.iter().find(|t| t.id == with).map_or(0, |t| t.group);
        if let Some(t) = s.tabs.iter_mut().find(|t| t.id == with) {
            t.pinned = false;
        }
        let after = s.tabs.iter().position(|t| t.id == with).and_then(|i| s.tabs[i + 1..].iter().find(|t| t.id != id)).map(|t| t.id);
        s.place(id, after, false, group);
        self.select(id, window, cx);
        if self.tab(id).map_or(true, |t| t.url.is_empty()) {
            self.open_field(Mode::Address, window, cx);
        }
    }

    /// One page out of its split; its tab stays open.
    pub fn take_out(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(si) = self.space_of(id) {
            for sp in self.spaces[si].splits.iter_mut() {
                sp.tabs.retain(|t| *t != id);
            }
            self.spaces[si].tidy();
            self.sync_views(cx);
            self.save_soon(cx);
            cx.notify();
        }
    }

    /// The split in front taken apart: its tabs stay open.
    pub fn separate(&mut self, cx: &mut Context<Self>) {
        let s = self.cur_mut();
        let front = s.active;
        s.splits.retain(|sp| !sp.tabs.contains(&front));
        self.sync_views(cx);
        self.save_soon(cx);
        cx.notify();
    }

    /// The next page of the split, or the one before.
    pub fn split_focus(&mut self, right: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sp) = self.cur().split() else { return };
        let (n, at) = (sp.tabs.len(), sp.tabs.iter().position(|t| *t == self.active()).unwrap_or(0));
        let id = sp.tabs[(at + if right { 1 } else { n - 1 }) % n];
        self.select(id, window, cx);
    }

    // ---- sleep ----

    /// Whether a tab may give its page back: not one in front in its space, playing sound, floating,
    /// private, of a site kept awake, with something typed in it, or one an agent is working in.
    fn can_sleep(&self, t: &Tab) -> bool {
        t.view.is_some()
            && !t.private
            && t.typed == 0
            && (!t.agent_owned || t.human_took_over)
            && self.floating.as_ref().map(|f| f.0) != Some(t.id)
            && !self.spaces.iter().any(|s| s.shown().contains(&t.id))
            && !(self.settings.keep_awake && web::paused(&self.settings.awake_sites, &address::host(&t.url)))
            && !t.handle.as_ref().map_or(false, native::playing)
    }

    fn put_to_sleep(&mut self, ids: &[u64], cx: &mut Context<Self>) {
        for id in ids {
            if let Some(t) = self.tab_mut(*id) {
                t.view = None;
                t.handle = None;
            }
        }
        if !ids.is_empty() {
            cx.notify();
        }
    }

    /// Tabs not looked at for a while give their page back, as Search's do.
    pub fn sleep_idle(&mut self, cx: &mut Context<Self>) {
        let minutes = self.settings.sleep_minutes as u64;
        if minutes == 0 {
            return;
        }
        let now = store::now();
        let ids: Vec<u64> = self
            .spaces
            .iter()
            .flat_map(|s| s.tabs.iter())
            .filter(|t| now.saturating_sub(t.used) > minutes * 60 && self.can_sleep(t))
            .map(|t| t.id)
            .collect();
        self.put_to_sleep(&ids, cx);
    }

    /// Memory is low: the tab left longest ago gives its page back, before the system takes one. Never one
    /// left in the last ten seconds, or `keep`; and none at all when tabs are set never to sleep.
    pub fn sleep_oldest(&mut self, keep: u64, cx: &mut Context<Self>) {
        if self.settings.sleep_minutes == 0 {
            return;
        }
        let now = store::now();
        let oldest = self
            .spaces
            .iter()
            .flat_map(|s| s.tabs.iter())
            .filter(|t| t.id != keep && now.saturating_sub(t.used) >= 10 && self.can_sleep(t))
            .min_by_key(|t| t.used)
            .map(|t| t.id);
        if let Some(id) = oldest {
            self.put_to_sleep(&[id], cx);
        }
    }

    // ---- a page whose process went ----

    /// One on screen, or an agent's, is opened again at once, twice; the third time in a row it is said, as on
    /// the phones. Any other opens again when it is next shown.
    pub fn page_died(&mut self, id: u64, cx: &mut Context<Self>) {
        let now = store::now();
        let seen = self.shown().contains(&id) || self.peek.as_ref().is_some_and(|p| p.tab.id == id) || self.floating.as_ref().is_some_and(|f| f.0 == id);
        let Some(t) = self.tab_mut(id) else { return };
        t.deaths = if now.saturating_sub(t.fell) > 60 { 1 } else { t.deaths + 1 };
        t.fell = now;
        t.died = true;
        let again = t.deaths < 3;
        if again && (seen || t.agent_owned) {
            self.revive(id);
        } else if !again && seen {
            let text = format!("{}. {}", tr("This page stopped"), tr("It stopped three times in a row, so it wasn't opened again. Your other tabs are fine."));
            self.offer(&text, Some(("Reload", Rc::new(move |b: &mut Browser, _: &mut Window, _: &mut Context<Browser>| b.revive(id)))), cx);
        }
        cx.notify();
    }

    /// The page opened again in the web view it had, which keeps its way back.
    pub fn revive(&mut self, id: u64) {
        let Some(t) = self.tab_mut(id) else { return };
        t.died = false;
        let (url, handle) = (t.url.clone(), t.handle.clone());
        if let Some(h) = handle {
            web::open(self, &h, &url);
        }
    }

    // ---- every key ----

    /// Runs one of Search's commands; false when it isn't one here (Esc with nothing open).
    pub fn run(&mut self, cmd: Cmd, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let id = self.active();
        let page = self.tab(id).and_then(|t| t.handle.clone());
        use Cmd::*;
        match cmd {
            Escape => {
                if self.vtype.is_some() {
                    crate::vault::virtual_type_cancel(self, true, cx);
                    return true;
                }
                if self.field_open {
                    if self.blank_in_front() && self.mode == Mode::Tabs {
                        self.open_field(Mode::Address, window, cx);
                    } else {
                        self.close_field(cx)
                    }
                } else if self.panel.is_some() {
                    self.close_panel(cx);
                    if self.blank_in_front() {
                        self.open_field(Mode::Address, window, cx);
                    }
                } else if self.find_open {
                    self.close_find(cx)
                } else if self.editing.is_some() {
                    self.stop_editing(cx);
                    self.focus_page(cx)
                } else if self.renaming.is_some() {
                    self.finish_rename(cx)
                } else if self.exts.popup.is_some() {
                    crate::ext::close_popup(self, cx)
                } else if self.passkey_card_open() {
                    crate::vault::passkey_decline(self, cx);
                } else if self.peek.is_some() {
                    self.close_peek(cx)
                } else if self.offer.is_some() {
                    self.offer = None;
                    web::run_js(self, id, "window.__searchVeil && window.__searchVeil.off()");
                    cx.notify();
                } else {
                    return false;
                }
            }
            Address => self.open_field(Mode::Address, window, cx),
            Switcher => self.open_field(Mode::Tabs, window, cx),
            NewTab => self.new_tab_and_field(false, window, cx),
            NewPrivate => self.new_tab_and_field(true, window, cx),
            Close => self.close(id, window, cx),
            Reopen => self.reopen(window, cx),
            Back => {
                if let Some(p) = page {
                    let _ = p.raw().go_back();
                }
            }
            Forward => {
                if let Some(p) = page {
                    let _ = p.raw().go_forward();
                }
            }
            PrevTab => self.step(-1, window, cx),
            NextTab => self.step(1, window, cx),
            Jump(n) => self.jump(n, window, cx),
            Layout => self.toggle_layout(cx),
            Fold => self.toggle_fold(cx),
            CompactSide => self.toggle_compact_side(cx),
            Bookmark => self.toggle_bookmark(id, cx),
            Read => web::read(self, cx),
            Float => web::float(self, cx),
            Hide => web::pick(self, cx),
            Hidden => self.open_panel("hidden", window, cx),
            Find => self.open_find(window, cx),
            FindNext => web::find_step(self, true, cx),
            FindPrev => web::find_step(self, false, cx),
            Duplicate => self.duplicate(id, window, cx),
            CopyAddress => self.copy_address(id, cx),
            PasteGo => self.paste_and_go(window, cx),
            VirtualType => crate::vault::virtual_type_clipboard(self, id, window, cx),
            History => self.open_panel("history", window, cx),
            Bookmarks => self.open_panel("bookmarks", window, cx),
            Downloads => self.open_panel("downloads", window, cx),
            Settings => self.open_panel("settings", window, cx),
            Passwords => self.open_panel("passwords", window, cx),
            Ai => self.open_panel("ai", window, cx),
            Reload => {
                if self.tab(id).is_some_and(|t| t.died) {
                    self.revive(id);
                } else if let Some(p) = page {
                    let _ = p.raw().reload();
                }
            }
            ReloadOrigin => web::reload_origin(self, id),
            ZoomIn => web::zoom(self, 0.1, cx),
            ZoomOut => web::zoom(self, -0.1, cx),
            ZoomReset => web::zoom(self, 0.0, cx),
            Split => self.split(window, cx),
            SplitLeft => self.split_focus(false, window, cx),
            SplitRight => self.split_focus(true, window, cx),
            DuskHere => web::dusk_here(self, cx),
            DuskPause => {
                self.dusk_paused = !self.dusk_paused;
                web::dusk_all(self);
                self.note(if self.dusk_paused { "Darkening paused everywhere" } else { "Darkening back on" }, cx);
            }
            Space(n) => self.switch_space(n, window, cx),
            Fullscreen => window.toggle_fullscreen(),
            Inspect => web::inspect(self, id),
            Quit => self.quit(cx),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{language, translate_url, Group, Space, Tab};

    fn space(spec: &[(u64, bool, u64)]) -> Space {
        let tabs = spec
            .iter()
            .map(|(id, pinned, group)| {
                let mut t = Tab::new(*id, "https://example.org", "", *pinned, false);
                t.group = *group;
                t
            })
            .collect();
        let mut s = Space::new("Home", tabs, 1);
        for g in [100, 200] {
            s.groups.push(Group { id: g, name: format!("G{g}"), collapsed: false, colour: 0 });
        }
        s
    }

    fn ids(s: &Space) -> Vec<(u64, bool, u64)> {
        s.tabs.iter().map(|t| (t.id, t.pinned, t.group)).collect()
    }

    #[test]
    fn groups_and_drops_keep_searchs_rules() {
        // A group's tabs come together at its first tab's place; empty groups go.
        let mut s = space(&[(1, false, 100), (2, false, 0), (3, false, 100), (4, true, 100)]);
        s.tidy();
        assert_eq!(ids(&s), vec![(1, false, 100), (3, false, 100), (2, false, 0), (4, true, 0)]);
        assert_eq!(s.groups.iter().map(|g| g.id).collect::<Vec<_>>(), vec![100]);
        assert_eq!(s.order(), vec![4, 1, 3, 2]);

        // On a row: before it, in its group.
        let mut s = space(&[(1, false, 100), (2, false, 100), (3, false, 0), (4, false, 0)]);
        s.place(4, Some(2), false, 100);
        assert_eq!(ids(&s), vec![(1, false, 100), (4, false, 100), (2, false, 100), (3, false, 0)]);
        // Out of the group onto a loose row; the group stays whole.
        s.place(1, Some(3), false, 0);
        assert_eq!(ids(&s), vec![(4, false, 100), (2, false, 100), (1, false, 0), (3, false, 0)]);
        // Onto a heading: at the group's end.
        let after = s.after_group(100);
        assert_eq!(after, Some(1));
        s.place(3, after, false, 100);
        assert_eq!(ids(&s), vec![(4, false, 100), (2, false, 100), (3, false, 100), (1, false, 0)]);
        // Pinned: out of any group; the last tab out takes the group with it.
        s.place(4, None, true, 100);
        s.place(2, None, true, 0);
        s.place(3, None, true, 0);
        assert_eq!(ids(&s), vec![(1, false, 0), (4, true, 0), (2, true, 0), (3, true, 0)]);
        assert!(s.groups.is_empty());

        // A private tab is never pinned nor grouped, only moved.
        let mut s = space(&[(1, false, 0), (2, false, 0)]);
        s.tabs[1].private = true;
        s.place(2, Some(1), true, 100);
        assert_eq!(ids(&s), vec![(2, false, 0), (1, false, 0)]);
        assert_eq!(s.new_group(2, 300), None);

        // Add to New Group names it by count; Ungroup leaves the tabs where they are.
        let mut s = space(&[(1, false, 0), (2, false, 0)]);
        s.groups.clear();
        assert_eq!(s.new_group(2, 300), Some(300));
        assert_eq!(s.groups[0].name, "Group 1");
        s.ungroup(300);
        assert_eq!(ids(&s), vec![(1, false, 0), (2, false, 0)]);
        assert!(s.groups.is_empty());
    }

    #[test]
    fn translate_goes_to_googles_website_translator() {
        assert_eq!(
            translate_url("https://www.lemonde.fr/a?b=1&c=d e", "en"),
            "https://translate.google.com/translate?sl=auto&tl=en&u=https%3A%2F%2Fwww.lemonde.fr%2Fa%3Fb%3D1%26c%3Dd%20e"
        );
        assert_eq!(language("fr"), "fr");
    }
}
