# Round 5: every screen measured, and the desktop's backgrounds on the iPhone (2026-12-15)

- New in Appearance, as on the desktop: the background behind a blank tab is Off, A colour (the desktop's nine),
  A gradient or A picture; Strength 100, 70 or 40% (the plain ground laid over it, as the desktop does); and the
  page As a card or Edge to edge. The core keeps and checks them (`wall`, `wall_strength`, `page_card`).
- `phone-look.test` pictures every screen and writes where each word, icon and box is (`shot`), run in light,
  dark, Urdu and the largest text. Read side by side, it found and these were fixed:
  - icons and site letters stayed 24 points beside text four times larger; they now grow with the text (up to
    twice) and are drawn sharp enough for it. Tiles and tab cards keep their own size;
  - Settings titles were medium weight and notes two sizes: one type now for every setting;
  - four choices wrapped as three and one; they now share lines evenly (two and two);
  - in History the time sat between two lines; it is now on the title's line, and under it at the largest text;
  - swatch names were broken mid-word at the largest text; two to a line there, names kept whole;
  - site tiles on a dark background had no edge; a fine line now.
- The menu's slight scale (0.96) is iOS's own for a sheet that does not fill the screen; left as it is.
- Tests, all passed: phone 36, phone-tabs 45, phone-menu 57 (also at the largest text), phone-settings 53 (light
  and dark), phone-place 14 (English, Urdu), phone-rtl, phone-look, phone-speed. Core 12 of 12. Speed as before:
  switching pages 5 ms, menu 4 ms, history 8 ms, memory 28 to 34 MB.

# Round 4: the menu, bookmarks, history, downloads and Settings on the iPhone (2026-12-15)

Same Mac and simulator (iPhone 17 Pro, iOS 26.5). New: `ios/Menu.swift`, `Shelf.swift` (bookmarks, history,
downloads), `Settings.swift`, `Offers.swift` (what is offered while typing), `Rows.swift`, `Downloads.swift`;
25 new words in all 25 languages; core calls for settings, sites, history, bookmarks, downloads and suggestions.

- Tests, all passed: phone 36, phone-tabs 45, phone-tabs-again 9, phone-menu 57 (also at the largest text size),
  phone-settings 36, phone-place 14 (English, Urdu, Tamil), phone-speed. Core tests 12 of 12.
- Speed (simulator): switching live pages 5 ms, menu open 4 ms, suggestions 2 ms (worst 14) beside the screen's
  work, history screen 7 ms with 5000 entries filled in after 0.45 s, 103 tabs scrolled with no late picture.
  Memory 28 to 34 MB.
- Found and fixed by the tests: history saved before the page had its title; Settings changes were lost while
  Settings covered the screen; the suggestions card stretched to the top; "Switch to tab" cut at the largest
  text; a language read from the right, chosen while the app runs, left screens half turned.

## Known and left
- The reading strip needs iOS 26; on 17 to 25 the bar stays full size.
- Links from other apps open here only once Apple approves the app as a default browser. Camera, microphone and
  location stay refused. The photo-saving question is in English only.
- Not installed on the iPhone in this round: it was not reachable from the Mac.

# Round 2: the approved bar, and a real iPhone, b5dad9d (2026-12-14)

Same Mac and simulator as round 1. `light/`, `dark/` and `build.log` are now this round's; round 1's are in git.

- Simulator build: first try, no changes. Two warnings: `contentEdgeInsets` (App.swift:158) and
  `traitCollectionDidChange` (App.swift:282), both deprecated.
- phone.test: light 36 passed, 0 failed; dark 36 passed, 0 failed (a third run, dark, while recording: the same).
- Seen right: the bar with Back and the name; the page's lower corners and line; the bar over the keyboard while
  the page keeps its size; the name still there after the page's process dies.
- A text box at the foot of a page, tapped with a real touch: WebKit moves it above the keyboard, the bar stays
  under (`light/text-box.png`), and the page comes back when the keyboard closes. One plain page, light only.
- First page after an install, dark: blank white for about 0.08 s (10.237 to 10.315 s), from about 0.3 s. Not
  quite gone. One recording, and the test page is white itself.

## Real iPhone (15 Pro Max, iOS 27.3), identifier com.abhaymenon.antarjala
- The Xcode project opens and builds as written.
- The first install was refused, 0xe8008012: the profile did not have the phone. `-target` names no device, so
  Xcode never adds it. device.sh now builds the scheme with `-destination id=<phone>` and
  `-allowProvisioningDeviceRegistration`. After that it installed.
- Signed under the team's wildcard profile. The phone is now in it; it runs out on 2027-12-14.
- Not opened yet: the phone was locked. No page has been loaded on it and there is no picture.

## Small things
- With the address being edited on a white page in dark mode, the page shows white in the two corners beside the
  keyboard's round top (`dark/address.png`).
- Xcode warns about the traditional headermap style; `ALWAYS_SEARCH_USER_PATHS = NO` would quiet it. Left alone.

## Not done
- Desktop tests were not run again; landscape; other iOS versions; large text.

# Round 1: iPhone proof and desktop on macOS, fb0a7f1 (2026-12-14)

Mac mini M4, macOS 27.3 (26C60), Xcode 27.2 (27B52), cargo 1.100.0. Source: fb0a7f1, unchanged.
Simulator: iPhone 17 Pro, iOS 26.5.

- iPhone build: first try, one warning (`contentEdgeInsets` deprecated, App.swift:120). In build.log the
  checkout's own path was cut from the lines; nothing else.
- phone.test: light 29 passed, 0 failed; dark 29 passed, 0 failed.
- Desktop `cargo build --release`: builds, 5 warnings (unused code).
- Desktop self-tests: full 26/0, extensions 8/0, input 39/0, split 16/0, inspect 4/0.

## Seen
- Dark mode, first page: the page's area is empty white for about 0.3 s before its text (from a screen
  recording: white at 11.445 s, text at 11.762 s). `load` shows the web view before it has anything to
  paint. On Reload after a stopped page it is about one frame. The test page is white itself, so it was
  not measured on a dark page.
- After the page's process dies the bar shows the placeholder, not the site's name.
- Darkening a page also recolours the emoji (brown and orange face).
- Otherwise fine: text readable, bar clear of the home indicator's area and the keyboard, page below the
  Dynamic Island's area. Simulator screenshots do not draw the island or the indicator.

## Not done
- Desktop pictures at each MARK; cargo test; a real iPhone; landscape; other iOS versions.
