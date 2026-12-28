// Search's keyboard. On macOS it is Search's own (⌘, ⌥, ⌃1–9 for spaces);
// on Linux and Windows ⌘ is Ctrl, ⌥ is Alt and the spaces are on Alt+1–9.
// One table for every way a key arrives: GPUI's keystrokes, GTK's key events
// while a WebKitGTK page has the keyboard, and the page script's combos.

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Address,
    Switcher,
    NewTab,
    NewPrivate,
    Close,
    Reopen,
    Back,
    Forward,
    PrevTab,
    NextTab,
    Jump(usize),
    Layout,
    Fold,
    CompactSide,
    Bookmark,
    Read,
    Float,
    Hide,
    Hidden,
    Find,
    FindNext,
    FindPrev,
    Duplicate,
    CopyAddress,
    PasteGo,
    VirtualType,
    History,
    Bookmarks,
    Downloads,
    Settings,
    Passwords,
    Ai,
    Reload,
    ReloadOrigin,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Split,
    SplitLeft,
    SplitRight,
    DuskHere,
    DuskPause,
    Space(usize),
    Escape,
    Fullscreen,
    Inspect,
    Quit,
}

/// The modifiers held: `primary` is ⌘ on macOS and Ctrl elsewhere.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mods {
    pub primary: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

pub const MAC: bool = cfg!(target_os = "macos");

/// `key` is GPUI's name for it: the unshifted character, or `escape`, `tab`,
/// `left`, `right`, `pageup`, `pagedown`, `f5`, `f11`.
pub fn command(mac: bool, m: Mods, key: &str) -> Option<Cmd> {
    use Cmd::*;
    let p = m.primary;
    // The split's own modifier: ⌃ with ⌘ on the Mac, Alt with Ctrl elsewhere.
    let beside = if mac { m.ctrl } else { m.alt };
    let digit = key.parse::<usize>().ok().filter(|d| (1..=9).contains(d));
    let space_key = if mac { m.ctrl && !m.alt } else { m.alt && !m.ctrl };
    Some(match key {
        "escape" if !p && !m.alt => Escape,
        "f5" => Reload,
        "f11" => Fullscreen,
        "f12" => Inspect,
        "left" if p && beside => SplitLeft,
        "right" if p && beside => SplitRight,
        "left" if (mac && p) || (!mac && m.alt && !p) => Back,
        "right" if (mac && p) || (!mac && m.alt && !p) => Forward,
        "tab" if m.ctrl => {
            if m.shift {
                PrevTab
            } else {
                NextTab
            }
        }
        "pageup" if p && !mac => PrevTab,
        "pagedown" if p && !mac => NextTab,
        _ if !p && space_key && !m.shift && digit.is_some() => Space(digit.unwrap() - 1),
        _ if !p => return None,
        "d" if m.alt && m.shift => DuskPause,
        "n" if m.alt => Split,
        "s" if m.alt => CompactSide,
        "l" if m.alt => Passwords,
        "v" if m.alt => VirtualType,
        "r" if m.alt => ReloadOrigin,
        _ if m.alt => return None,
        k if m.shift => match k {
            "[" | "{" => PrevTab,
            "]" | "}" => NextTab,
            "n" => NewPrivate,
            "t" => Reopen,
            "s" => Layout,
            "b" => Bookmark,
            "r" => Read,
            "p" => Float,
            "h" => Hide,
            "u" => Hidden,
            "c" => CopyAddress,
            "v" => PasteGo,
            "j" => Downloads,
            "o" => Bookmarks,
            "a" => Ai,
            "g" => FindPrev,
            "i" => Inspect,
            "d" => DuskHere,
            "=" | "+" => ZoomIn,
            _ => return None,
        },
        k => match k {
            "l" => Address,
            "k" => Switcher,
            "t" => NewTab,
            "w" => Close,
            "q" => Quit,
            "[" => Back,
            "]" => Forward,
            "s" => Fold,
            "f" => Find,
            "g" => FindNext,
            "d" => Duplicate,
            "y" => History,
            "," => Settings,
            "r" => Reload,
            "=" | "+" => ZoomIn,
            "-" => ZoomOut,
            "0" => ZoomReset,
            _ if digit.is_some() => Jump(digit.unwrap()),
            _ => return None,
        },
    })
}

/// A GTK key's name as GPUI writes it.
pub fn gtk_key(name: &str, unicode: Option<char>) -> String {
    match name {
        "Escape" => "escape".into(),
        "Tab" | "ISO_Left_Tab" => "tab".into(),
        "Left" => "left".into(),
        "Right" => "right".into(),
        "Page_Up" => "pageup".into(),
        "Page_Down" => "pagedown".into(),
        "F5" => "f5".into(),
        "F11" => "f11".into(),
        "F12" => "f12".into(),
        _ => unicode.filter(|c| !c.is_control()).map(|c| c.to_lowercase().to_string()).unwrap_or_default(),
    }
}

/// A combo as the page script writes it ("ctrl+shift+t", "cmd+alt+l").
pub fn from_combo(mac: bool, combo: &str) -> Option<Cmd> {
    let parts: Vec<&str> = combo.split('+').collect();
    let key = if combo.ends_with("++") { "+" } else { parts.last()? };
    let has = |m: &str| parts[..parts.len() - 1].contains(&m);
    let ctrl = has("ctrl");
    let m = Mods { primary: if mac { has("cmd") } else { ctrl }, ctrl, shift: has("shift"), alt: has("alt") };
    command(mac, m, key)
}

/// Every combo the browser takes from a page, for the page script to hold back.
pub fn page_combos(mac: bool) -> Vec<String> {
    let keys = "abcdefghijklmnopqrstuvwxyz0123456789[],=-+".chars().map(|c| c.to_string()).chain(
        ["tab", "left", "right", "pageup", "pagedown", "f5", "f11", "f12"].map(String::from),
    );
    let mut out = vec![];
    for k in keys {
        for (ctrl, cmd, alt, shift) in [false, true].iter().flat_map(|a| [false, true].map(move |b| (*a, b))).flat_map(|(a, b)| {
            [false, true].iter().flat_map(move |c| [false, true].map(move |d| (a, b, *c, d))).collect::<Vec<_>>()
        }) {
            if cmd && !mac {
                continue;
            }
            let combo = format!(
                "{}{}{}{}{k}",
                if ctrl { "ctrl+" } else { "" },
                if cmd { "cmd+" } else { "" },
                if alt { "alt+" } else { "" },
                if shift { "shift+" } else { "" }
            );
            if from_combo(mac, &combo).is_some() {
                out.push(combo);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Cmd::*;

    fn linux(ctrl: bool, shift: bool, alt: bool, k: &str) -> Option<Cmd> {
        command(false, Mods { primary: ctrl, ctrl, shift, alt }, k)
    }

    fn mac(cmd: bool, ctrl: bool, shift: bool, alt: bool, k: &str) -> Option<Cmd> {
        command(true, Mods { primary: cmd, ctrl, shift, alt }, k)
    }

    // The Linux half is the table search-v/keys.v carries.
    #[test]
    fn keys_do_what_search_does() {
        let cases = [
            ((true, false, false, "l"), Some(Address)),
            ((true, false, false, "k"), Some(Switcher)),
            ((true, false, false, "t"), Some(NewTab)),
            ((true, true, false, "n"), Some(NewPrivate)),
            ((true, true, false, "t"), Some(Reopen)),
            ((true, false, false, "["), Some(Back)),
            ((true, true, false, "{"), Some(PrevTab)),
            ((true, true, false, "]"), Some(NextTab)),
            ((true, false, false, "tab"), Some(NextTab)),
            ((true, true, false, "tab"), Some(PrevTab)),
            ((true, false, false, "3"), Some(Jump(3))),
            ((true, false, false, "9"), Some(Jump(9))),
            ((false, false, true, "2"), Some(Space(1))),
            ((true, false, true, "n"), Some(Split)),
            ((true, false, true, "left"), Some(SplitLeft)),
            ((true, false, true, "l"), Some(Passwords)),
            ((true, false, true, "v"), Some(VirtualType)),
            ((true, true, true, "d"), Some(DuskPause)),
            ((true, true, false, "d"), Some(DuskHere)),
            ((true, false, false, "d"), Some(Duplicate)),
            ((false, false, true, "left"), Some(Back)),
            ((false, false, false, "escape"), Some(Escape)),
            ((false, false, false, "f5"), Some(Reload)),
            ((false, false, false, "f12"), Some(Inspect)),
            ((true, false, false, ","), Some(Settings)),
            ((true, false, false, "a"), None),
            ((true, false, false, "c"), None),
            ((false, false, false, "t"), None),
        ];
        for ((c, s, a, k), want) in cases {
            assert_eq!(linux(c, s, a, k), want, "linux {c} {s} {a} {k}");
        }
        // The Mac keeps Search's own: ⌘ for the browser, ⌃1–9 for spaces, ⌃⌘←/→ in a split.
        assert_eq!(mac(true, false, false, false, "t"), Some(NewTab));
        assert_eq!(mac(false, true, false, false, "t"), None);
        assert_eq!(mac(false, true, false, false, "3"), Some(Space(2)));
        assert_eq!(mac(false, false, false, true, "3"), None);
        assert_eq!(mac(true, true, false, false, "left"), Some(SplitLeft));
        assert_eq!(mac(true, false, false, false, "left"), Some(Back));
        assert_eq!(mac(true, false, false, true, "l"), Some(Passwords));
        assert_eq!(mac(true, false, false, true, "v"), Some(VirtualType));
        assert_eq!(mac(false, true, false, false, "tab"), Some(NextTab));

        assert_eq!(gtk_key("ISO_Left_Tab", None), "tab");
        assert_eq!(gtk_key("T", Some('T')), "t");
        assert_eq!(gtk_key("bracketleft", Some('[')), "[");
        assert_eq!(gtk_key("Return", Some('\r')), "");
        assert_eq!(from_combo(false, "ctrl+shift+t"), Some(Reopen));
        assert_eq!(from_combo(true, "cmd+alt+l"), Some(Passwords));
        assert_eq!(from_combo(false, "ctrl+c"), None);
        let combos = page_combos(false);
        assert!(combos.contains(&"ctrl+t".to_string()) && combos.contains(&"alt+3".to_string()));
        assert!(!combos.contains(&"ctrl+c".to_string()) && !combos.iter().any(|c| c.contains("cmd")));
    }
}
