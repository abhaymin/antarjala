# Round 9: passwords held by default on the desktop (2026-12-16)

The owner asked for the password manager to "hold by default". In the browser's own store (the desktop's
keyring), a sign-in is now saved as soon as the page moves on, without asking. A bar says so, with Undo, for
8 seconds. Undo removes a new password, or puts back the one a changed password replaced. The same password
again is neither saved nor mentioned. Settings › Passwords › When you sign in: "Save on its own" (the default)
or "Ask each time" (the old offer). Private tabs still save nothing.

- Passwords kept by an app (Bitwarden through rbw, pass, your own adapter) are still asked about first: an
  adapter has no way to delete, so a new one could not be undone.
- Phones: unchanged. The iPhone and Android hand sign-ins to the phone's own password manager, which decides
  when to save.
- 9 new words, in all 25 languages.

## Tests
- New `tools/selftest/passwords-own.test`, with tools/selftest/login served on 127.0.0.1:8766: 12 passed,
  0 failed. It writes selftest-dave@127.0.0.1 to the login keychain; it was removed afterwards.
- `cargo test --bin antarjala` 19/0; core 12/0. One core run while the desktop tests ran failed
  `site_keywords_go_where_they_say_and_nowhere_else`; 9 runs since passed. That test was not changed.
- Desktop self-tests: full 26/0, input 39/0, split 19/0.

## Not done
- passwords.test (an app through rbw) needs Linux and a test Vaultwarden; not run, and the app path is
  unchanged.
- No pictures of the bar.

# Round 8: the desktop's own download manager, in parts at once (2026-12-15)

Downloads on the desktop now run in the browser itself (`src/fetch.rs`), as threads of the app: no
helper program and no service. Files from blob: or data: addresses are still left to the engine.

- **In parts at once.** The first request asks for the whole file from byte 0. If the server answers in
  ranges, the file is split into up to 6 parts of at least 2 MB each, and each part is asked for on
  its own connection. The first part reuses that first answer. A server without ranges sends the file
  in one piece.
- **Pause and resume** pick up each part where it stopped. What's needed to go on is kept beside the
  file ("name.part.json", never for a private tab's), so a download also resumes after the app is
  closed. Resuming sends If-Range, so a file that changed on the server isn't stitched together.
- **Signed in.** The page's cookies go with the download, so files behind a sign-in still come.
- **Certificates** are checked against the system's own trust store (rustls-platform-verifier), as
  the pages are. TLS uses ring, which the project already had. aws-lc was avoided: it would have
  needed a C library built on every system. rustls marks ring as lacking the newer post-quantum key
  exchange; connections are otherwise as safe.
- **Links that run out.** A refusal (401, 403, 404, 410, 412, 416), or a whole file sent where one part
  was asked for, clears the file and its entry. The reason stays at the top of Downloads until closed.
  A connection that drops is retried 4 times, then the file is paused.
- **The panel:** "8.2 MB of 16.8 MB · 1.5 MB/s · 6 s left · 6 parts". A bar for each part, as wide as
  its share of the file. Pause, Resume, Try again, Show in Folder, and Remove from list.
- **New crates** (the owner approved the download): ureq 3.6, ureq-proto, utf8-zero,
  rustls-platform-verifier, its Android part, jni, webpki-roots and two small ones. No existing crate
  changed version.
- **Words:** "{n} parts", in all 25 languages.

## Tests
- `src/fetch.rs`, 5 new unit tests against a small server inside the test:
  - a 9 MB file arrives in 4 parts on 4 connections at once;
  - paused, then resumed as if after a restart, it comes out whole and in order;
  - a server without ranges sends it in one piece;
  - an expiring link and a refused one are cleared;
  - a private download keeps nothing on disk.
- `tools/selftest/downloads.test` (new), in the real app: 9 passed. It downloads 16 MB from a page,
  pauses and resumes it, checks the file's SHA-256, then checks that a refused link is cleared and its
  reason kept. `serve.py` gains `/big.bin` for it.
- Desktop unit tests 18/18. Self-tests: full 26, extensions 8, input 39, inspect 4, split 19.
  - Split failed once (5 passed, 17 failed) while other test windows were on screen. The commit
    before this round failed the same way (6 passed, 16 failed). Alone, it passes. Not caused by this
    round.
- Core 12/12.

## Gaps closed after this round (same day)
- **Sizes and times in every language.** "3,1 Mo", "16,8 MB", "1 Std. 2 Min.", "5 秒": the units and
  the decimal sign come from each language's word list (7 new words in all 25 languages). A new unit
  test checks English, French, German, Russian and Japanese from their own lists.
- **Form downloads.** A page now says when it sends a form with POST (also `form.submit()` from a
  script). A download that answers such a form, within 20 s, is left to the web engine: it still has
  the form's fields. Such a download comes in one piece, without parts.
- **Engine downloads on the Mac were listed without their file** (older bug): wry's "finished" on the
  Mac never says where the file went. The browser now remembers where it told the engine to put each
  one. This covers blob: and data: files too.
- **Pictures on the Mac.** With `SEARCH_MARKS=<folder>` set, the self-test's `mark` holds still (up
  to 2 minutes) until a file named after the mark appears in that folder, so a picture can be taken
  in time. Without it, nothing changes.
- `downloads.test` gains the form download (its SHA-256 checks the fields arrived): 12 passed.

# Round 7: Downloads as a download manager on the iPhone (2026-12-15)

Merged main (c5f3580) first, as f534662: no conflicts, everything passed again.

- **Each row:** the file's type, its name, a progress bar, "950 KB of 3.1 MB · 265 KB/s · 8s left", and one
  button: pause, resume or try again. Above the list: "1 downloading · 265 KB/s".
- **Pause and resume** go on from where the file stopped (WebKit's resume data, kept on disk; private
  downloads keep it in memory only). Without it, the file starts over from its link.
- **Only on screen.** Nothing downloads behind other apps or a locked phone, and no time is asked of
  iOS for it (the owner's call: Apple or Google may question it). Put away, every download is paused
  where it is; back, a note says so. The screen locks as usual.
- **Links that run out.** If the server refuses (403, 410), or a resumed file comes back empty or short,
  the file and its entry are removed. The reason stays at the top of Downloads until closed, and is
  also said in a note. When iOS resumes from saved data it never shows the app the server's reply, so
  an empty or short file after resuming counts as refused. A dropped connection that can go on becomes
  Paused instead.
- **More ways in.** Paste a link in the field to download it. Long-press a link on a page for
  "Download linked file". "Clear finished" takes finished entries off the list; their files stay.
- **A row's menu:** Open, Share, Save to Files, Show in Files, Copy download link, Download again,
  Remove from list, Delete file (asks first).
- **Core:** `download` takes `size` and `paused`, and keeps an entry's place and `when`. New op
  `downloads_tidy`. The core test that compared the exact JSON now checks fields, because each entry
  now carries `when`. That is a stated change of expected output.
- **Words:** 23 new, in all 25 languages.
- **Test server:** `tools/selftest/serve.py` replaces `http.server`. It adds `/slow.bin` (3 MB at about
  256 KB/s, with Range and ETag), `/expiring.bin` (410 on any resume) and `/refused.bin` (403).

## Tests
- phone-downloads.test (new): 32 passed. It covers a download from a page, pause and resume with the
  file's SHA-256 checked, being put away mid-download, an expiring link, a refused one, a pasted link,
  and Clear finished.
- All 17 earlier runs pass (groups 42, ease 34, phone 44, tabs 45, menu 57 and at the largest text,
  settings 58 light and dark, place in English and Urdu, look ×5, speed). Core 12/12. Desktop
  `cargo check` passes.

## Not done
- Desktop: a download manager with parallel parts, inside the app. It needs a Rust HTTP library, and
  that is a download waiting for the owner's yes.
- Android: taken by the Linux session; it waits for this push for the core and the words.
- Passwords saved by default: not started.

# Round 6: tab groups, themes for tabs, and easier reading (2026-12-15)

- Tab groups on the iPhone, kept in the desktop's own session format (`groups`, and each tab's `group`), with the
  desktop's six colours. A group is made from a tab's menu (Add to New Group, Add to Group, Remove from Group), and
  its header in the tab grid has New Tab in Group, Rename, Colour, Collapse/Expand, Ungroup and Close Group. A
  page opened from a tab in a group joins the group. Each card is tinted with its group's colour.
- Private tabs have groups of their own, kept in memory only and never written. The desktop allows no private
  group ("A pinned or private tab can't be in a group"); the phone differs here on purpose.
- Themes for tabs: "Behind the tab grid too" (the desktop's `wall_behind`) puts your background behind the tab grid
  and its groups; "Private tabs: Always dark / Like other tabs" (`private_look`, new) decides whether private tabs
  and their groups keep the noir look.
- Easier reading, first in Appearance (`text_size`, `easy_read`, `calm`, new in the core):
  - Text size for older eyes: Like my phone, Large, Larger, Largest. The app's words, at once and on every screen,
    and the pages' text (115, 135, 160%), wrapped again to fit, as Safari's own text size does;
  - Easier to read pages, which can help with dyslexia: a plain font (Verdana, already on the phone), more room
    between letters, words and lines, no justified or italic text. Code and icon fonts are left alone. No
    dyslexia font is bundled: OpenDyslexic would be a download;
  - Fewer distractions, for ADHD: nothing on a page animates, and nothing plays until it is tapped; the app's own
    motion stops too.
- From the experience review: switches sit under their label at the largest text; History's top grows with the
  text and an address keeps to one line; recent pages wait above the keyboard before typing; the empty Private
  screen has a New private tab button; "Clear History" is "Clear history". The sixth finding (a teal dot in place of
  a letter) was wrong: the test page has that icon of its own.
- 18 new phrases in all 25 languages.
- New tests: phone-groups (42 steps) and phone-ease (34 steps). Two expected outputs changed on purpose: the
  core's `tabs` answer now carries `"groups":[]`, and phone-menu and phone-settings choose "Clear history".
- Tests, all passed: phone-groups 42, phone-ease 34, phone 36, phone-tabs 45 and again 9, phone-menu 57 (also at
  the largest text), phone-settings 58 (light and dark), phone-place 14 (English, Urdu), phone-rtl, phone-look
  (light, dark, Urdu, largest), phone-speed. Core 12 of 12; the desktop builds. Speed as before: switching pages
  5 ms, a new tab 7 ms, the grid of 103 tabs 2.5 ms, scrolling it with none late, memory 29 MB.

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
