# Antarjāla and Jñānadvāra: Search, replicated — the spec both browsers follow

Two replicas of [driceroland/Search](https://github.com/driceroland/Search) (Swift, macOS):

- `antarjala/` (Rust): **GPUI** draws the browser; the OS's own engine draws the pages
  through wry and gpui-webview (WebKitGTK on Linux, WKWebView on macOS, WebView2 on
  Windows). Written for all three; built and run here on Linux only. On Linux GPUI runs
  on X11 (XWayland under Wayland), the only way WebKitGTK can be embedded.
- `jnanadvara/` (V): GTK3 + WebKitGTK 4.1, called through C. Linux only: neither GTK3
  nor WebKitGTK has a maintained macOS or Windows build.

Same look, same files on disk, same keys. `shared/` holds what both embed at build
time; `shared/LICENSE` is Search's MIT licence, whose reader script and ad-block rules
are reused.

## Look (GPUI: antarjala/src/view.rs; GTK: shared/style.css, light.css, dark.css)

Colours are Search's `Design.swift` pairs (light · dark): ground 1.0·0.11, ink 0.09·0.93,
muted 0.55·0.58, faint 0.83·0.32, hairline 0.91·0.20, wash 0.937·0.175 (the live tab),
hover 0.965·0.15. Sidebar 232 px (176–440), rows 28 px, titles 12.5 pt, 2 px between rows,
10 px side padding, row radius 9. No title bar: three window lights at the sidebar's top
(the Mac's own lights on macOS).

Glass (Settings › Appearance, on by default): the window is see-through and blurred
behind (KWin's blur on Linux, the OS's own on macOS and Windows); the column is the
ground at 0.62 alpha (0.55 dark) under the frame grey at (1 − Transparency) × 0.31,
Glass.swift's mostTint. Rows and pins on glass are washes of ink (0.075 live, 0.04 hover,
0.045 pins). The page stays opaque.

The page as a card (Design.swift's cardGap and cardRadius; Search's default since 1.0.5,
Settings › Tabs › The page: **As a card** or **Edge to edge**, `page_card`):

- With the tabs down the side, the page sits 8 px from the window's top, bottom and far
  edge, and against the column. Its corners are 10 px round, with a 1 px edge of ink at 8%
  and a shadow (y 1, blur 6, black at 7%, 35% in dark).
- The window and the column are then the frame grey (0.955 · 0.075), and the column has no
  hairline: the card's edge is the boundary.
- Edge to edge instead (no gap, square corners, the column white with its hairline) when the
  setting is off, with the tabs across the top, in full screen, and with the column folded
  away by Ctrl+S.
- antarjala can't clip a web page, so it paints a quarter-round piece of the frame over each
  corner and fills the card behind the page with the page's own background colour, which
  `bridge.js` reports (`searchPage` `{"bg": "rgb(…)"}`). On Glass it leaves the corners
  square. jnanadvara clips the page itself.

The column's top band is 52 px: the three lights, then back, forward and reload as three
26 px doors (4 px apart, 7 px corners). Across the top the same three doors sit at the
strip's far end.

Icons are drawn, never text glyphs: a 16 px grid, 1.5 px strokes, round caps and joins,
taking the colour of the text beside them. The set and its paths are `icon()` in
antarjala/src/view.rs (back, forward, reload, plus, close, home, bookmark, download,
puzzle, settings, search, lock-open, down, up, right).

GTK widget tree and CSS names (jnanadvara; antarjala draws the same in GPUI):

    window.search[.dark]                 client-side decorated, empty titlebar
      box.frame (h)
        revealer > box.side (v)          hidden by fold (Ctrl+S) and by the top layout
          eventbox.drag > box.lights     button.light.close / .min / .max
          flowbox.pins                   button.pin (letter or favicon)
          scrolledwindow > listbox.rows  listboxrow.row[.live][.private] > box: image|label.mark, label.title, button.x
          button.newtab                  "+  New tab"
          box.foot                       button.door (settings), label.space (space name)
        box.main (v)
          box.strip                      top layout only: lights, button.chip[.live] per tab, button.plus
          overlay.stage
            stack.pages                  one child per loaded tab (its view, or paned.split), "blank" = box.wall
            box.card.field               the one field: entry, box.site (switches), listbox.hits
            box.card.switcher            Ctrl+K
            box.card.panel               history / bookmarks (settings, passwords and downloads are tabs of their own)
            box.find                     Ctrl+F
            box.offer                    "Save password?" and other one-line offers

## Splits

A split shows two, three or four pages of one space at once; a tab is in one split at most. Drop a tab on the middle of another tab's row to merge them (the row is outlined); a drop on a row's edge only moves it. A tab's menu has Show Beside This Page and Take Out of Split, and the shortcut pairs the page with the next tab, or with a new blank one ready to type in. Two pages stand side by side; a third goes under the second, a fourth under the first. The lines between them drag, and the page in use has the lagoon edge. Choosing any tab of a split shows the whole split. Settings can't be in one. `session.json` keeps each space's `splits` as lists of tab positions; where the lines were isn't kept.

## Developer tools

F12, Ctrl+Shift+I or a tab's Inspect Page opens the engine's own inspector, and the key closes it again (not yet on Windows, where it stays until its own window is closed: wry cannot tell that it is open). On Linux it docks at the foot of the page's card, in the app's light or dark; in a page too narrow for it, it gets a window of its own.

## Languages

Every label, button and message comes from `shared/lang/<code>.json`, whose keys are the English text (`en.json` lists them with notes for translators). A word with no translation shows in English. `language` in `settings.json` is a code, `"en"`, or empty for the desktop's. Sentences with a name or a number in them are whole, with `{slots}`, since word order differs. Not translated: what is said to extensions, which may compare it with Chrome's own words; names of products; names people gave. `tools/check-lang.py` checks the files.

## A tab's own address

A tab shows its page's title. A click brings a tab to the front; a click on the one already in front puts its address where the title was, all of it selected. Return opens what was typed (an address, a search or a site keyword, as in the field); Esc, or a click anywhere else, brings the title back and changes nothing. Pins, Settings and blank tabs don't do this.

## Typing (address.*)

`destination(typed)`: an absolute or `~/` path to a regular file → `file://`; else Search's
`Address.url(from:)` (scheme taken at its word if http/https/file/about/data; else must look
like a host; local names get http, the rest https); else the chosen engine's search URL
with the words percent-encoded (unreserved `A-Za-z0-9-._~` kept). Same 23-case table in both.

Suggestions (`suggest(text, history, bookmarks, tabs)`): open tabs, bookmarks and history
whose URL (without scheme and `www.`) or title contains every word; ranked: open tab first,
then host-prefix matches, then bookmarks, then visits, then recency; at most 8. Inline
completion: when the top hit's bare address starts with what was typed, the field finishes
it with the rest selected.

## Files (`$SEARCH_HOME`, default `~/.local/share/antarjala` or `jnanadvara`, each moved once from its old name `search-rs` / `search-v` at first start; antarjala uses `~/Library/Application Support/antarjala` on macOS and `%APPDATA%\antarjala` on Windows)

Same JSON in both, so a file from one opens in the other.

- `settings.json` — `{"engine":"google","custom_engine":"","theme":"system","layout":"side",
  "folded":false,"side_width":232,"shield":true,"shield_paused":[],"language":"",
  "keep_awake":false,"awake_sites":[],"dusk":false,"dusk_off":[],"wall":"none",
  "wall_value":"","sleep_minutes":30,"glass":true,"glass_clear":0.5,
  "keywords":[{"keyword":"yt","template":"https://www.youtube.com/results?search_query=%s"}],
  "peek":true,"translate_to":"","side_position":"left","side_hides":false,"side_compact":false,
  "hide_new_tab_row":false,"wall_behind":false,"wall_strength":1.0,"tiles":false,
  "page_card":true}`
  (`keywords` defaults to `[]`; `translate_to` "" means the desktop's language, from `$LANG`, else `en`.)
  Every field may be missing: a missing one is its default, so either port reads the other's
  file and an older file.
- `session.json` — `{"space":0,"spaces":[{"name":"Home","active":0,
  "groups":[{"id":1,"name":"Group 1","collapsed":false,"colour":0}],
  "tabs":[{"url":"","title":"","pinned":false,"group":0}]}]}`
  (`group` 0 = in no group; group ids are positive and unique across the file; `colour` is an
  index into the group colours, 0 = none.)
- `history.json` — `[{"url":"","title":"","visits":1,"last":1733400000}]`, newest first, at most 5000
- `bookmarks.json` — `[{"url":"","title":"","folder":""}]`
- `hidden.json` — `{"host":[{"selector":"","label":"","date":1733400000}]}`
- `downloads.json` — `[{"url":"","path":"","done":true}]`
- **Moving bookmarks** (Settings › General › Other browsers; `core/src/marks.rs`): read from the other browsers on the
  computer (Chrome's kind, each profile; Firefox's kind, from its daily backup; and the other of ours) or from the HTML
  file every browser exports, and written as that file. Folders are kept, one that is here already stays as it is, and
  only http(s) addresses come in. History and open tabs aren't brought in. Tests: `marks`, `move.sh`, and the core's own.
- **The two browsers sync with each other**: one format from one core, so a folder or account given to both carries
  bookmarks and keywords both ways, deletions too. Test: `tools/selftest/both.sh` (in Antarjāla's repository).
- Home tiles are the bookmarks whose `folder` is `Home` (any case), in their order in
  `bookmarks.json`; at most 12 are drawn.
- Passwords: the OS's store. antarjala: the `keyring` crate (Secret Service, macOS Keychain,
  Windows Credential Manager), service `Search (antarjala)`, account `user@host`.
  jnanadvara: libsecret, schema `app.search.port.Password`, attributes `host`, `user`.
  Both keep `passwords.json` (site and account only, never the password) for the lists.

## Keys (macOS: Search's own; Linux and Windows: ⌘ → Ctrl, ⌥ → Alt, ⌃1–9 → Alt+1–9)

| Keys | Does |
|---|---|
| Ctrl+L | the field, with this page's address and its switches |
| Ctrl+K | switch tab |
| Ctrl+T / Ctrl+Shift+N | new tab / new private tab |
| Ctrl+W / Ctrl+Shift+T | close / reopen closed |
| Ctrl+[ Ctrl+] (Alt+← Alt+→) | back, forward |
| Ctrl+Shift+[ Ctrl+Shift+] / Ctrl+Tab Ctrl+Shift+Tab | previous, next tab |
| Ctrl+1–8, Ctrl+9 | jump to tab, last tab |
| Ctrl+Shift+S / Ctrl+S | tabs on the side or top / fold the sidebar |
| Ctrl+Shift+B | bookmark this page |
| Ctrl+Shift+R | reading mode |
| Ctrl+Shift+P | float the video |
| Ctrl+Shift+H / Ctrl+Shift+U | hide something / what is hidden here |
| Ctrl+F, Ctrl+G, Ctrl+Shift+G | find, next, previous |
| Ctrl+D | duplicate tab |
| Ctrl+Shift+C / Ctrl+Shift+V | copy address / paste and go |
| Ctrl+Y / Ctrl+Shift+O / Ctrl+Shift+J / Ctrl+, / Ctrl+Alt+L | history / bookmarks / downloads / settings / passwords |
| Ctrl+R, F5 / Ctrl+Alt+R | reload / reload from origin |
| Ctrl+= Ctrl+- Ctrl+0 | zoom in, out, actual size |
| Ctrl+Alt+N / Ctrl+Alt+← → | split the current page / move between its pages |
| F12, Ctrl+Shift+I | developer tools, open or closed |
| Ctrl+Shift+D / Ctrl+Alt+Shift+D | darken this site / pause darkening everywhere |
| Alt+1–9 | spaces |
| Esc | puts away whatever is open |

## Tabs: order, groups, dragging (Search's TabGroups.swift, PinDrop.swift, TabDrag.swift)

A space's `tabs` are kept in the order the column shows them. Pins are drawn first, as squares,
in their order among `tabs`; the rest follow as rows. Rules, kept after every change:

- A pinned tab and a private tab are never in a group.
- A group's tabs sit next to each other in `tabs`. After any move, each group's tabs are gathered
  at its first tab's place, in their order.
- A group with no tabs left goes away.

Every step along the row (Ctrl+Tab, Ctrl+1–9, the tab picked after a close) uses that one order:
pins, then rows.

Groups (Search's names and menu):

- Tab menu › **Add to New Group**: a group named `Group N` (N = groups in the space + 1) holding
  the tab, with its name ready to type. **Remove from Group** takes a tab out.
- The group's heading row: colour dot, name, and a chevron that folds and unfolds it. A folded
  group shows only its live tab.
- The heading's menu (right-click): New Tab in Group, Rename Group, Collapse/Expand Group,
  Colour (None, Blue, Green, Orange, Red, Violet: Spaces.colours), Ungroup Tabs, Close Group.
- Colours (light and dark alike): none `#737885`, blue `#4285F5`, green `#33A873`,
  orange `#F59E33`, red `#E65466`, violet `#9E66E6`. The heading's dot wears the colour; an open
  group's rows get a 3 px bar of it at their left.

Dragging a tab (a row, a pin, or a chip across the top) and letting go:

- On a row: the tab goes before that row, unpinned, and into that row's group (or out of any).
- On a group's heading: into the group, at its end.
- On a pin, or on the pins' area: pinned, before that pin or at the end. When there are no pins,
  the area shows as a dashed line, "Drop here to pin", while a tab is being dragged.
- On + New tab: at the end, unpinned, in no group.
- A private tab can't be pinned and goes in no group; it only changes place.

## Site keywords (Keyword.swift)

`yt cats` goes to the keyword's address with `%s` swapped for the words (percent-encoded as an
engine search is), whatever the default engine is. A keyword matches when the typed text starts
with it (any case), then a space, then at least one more character. It is checked before any
other reading of the typed text, in the field and in paste and go. The field's last row then
reads "Search <name> for “<words>”", where <name> is the template's host without `www.`.

A template is saved only when it is http or https, has `%s` exactly once, and that `%s` is in the
path, query or fragment, never in the host or before an `@`. A template typed without a scheme
gets `https://`. Settings › General › Site keywords lists them (word · name · Delete), with two
fields and an Add button. Add refuses, saying why:

- an empty word: "A word to type first, like yt"
- a word with a space: "One word, with no spaces in it"
- a word already taken: "<word> already goes to <name>"
- a bad template: "An http or https address with %s once, where the words go"

## Link peek (Peek.swift)

Shift-click on a link (http or https, left button, no other modifier) is caught by `page.js`.
The page posts `searchPeek` `{"url": …}` and the click goes no further. With Settings › General ›
**Peek at links (Shift-click)** on (the default), the link opens in a panel over the page, which
stays where it was underneath. With it off, the link opens as a new tab next to this one.

- The panel's page is a tab of its own, held outside the row, private if the tab it came from is.
- The panel sits 28 px in from the stage's sides and bottom and 52 px from its top. A 40 px bar
  above it shows the page's host, **Open as Tab** and **×**.
- Esc or × puts it away. Choosing another tab puts it away.
- Open as Tab moves the panel's page into the row after the tab it came from and selects it,
  loading nothing twice.

## Translate (Translate.swift; another engine)

Search translates on the Mac, with Apple's Translation framework. Linux and Windows have no
translator of their own, so here **Translate Page (Google)** sends the page's address to
Google's website translator:

    https://translate.google.com/translate?sl=auto&tl=<lang>&u=<the address, percent-encoded>

This loads `<host-with-dashes>.translate.goog`. It is offered under the site's address (Ctrl+L)
and in the tab menu, and runs only when chosen: nothing translates by itself. A translated tab
offers **Show Original**, which loads the address it had before. `<lang>` comes from Settings ›
General › Translate to (the desktop's language by default). Unlike Search's, the address leaves
the machine.

## Background, hiding and moving (HomeTheme.swift, HomeTiles.swift, Prefs.swift)

Settings › Appearance:

- **Background** (Off, a colour, a gradient, a picture). This is the old "wall". Pastel or noir only, never purple:
  - Gradients (`wall_value`, two stops at 160°): `wheat` #FFF8EE → #FEDAB8 (the default), `melon` #FEF2DC → #FFC98F, `lagoon` #D5E3E3 → #7799A5, `tide` #82C0CC → #16697A, `seaweed` #254A50 → #0E1F22, `noir` #1E1E1E → #0B0B0B. Names saved before the change open as: dawn → wheat, sea → lagoon, moss → tide, dusk → seaweed; anything unknown → wheat.
  - "A colour" offers swatches: #D5E3E3 silver lake, #7799A5 lagoon, #254A50 seaweed, #FEF2DC wheat, #FEDAB8 melon, #FFF8EE cream, #EDE7E3 stone, #FFA62B amber, #131313 noir; the #hex box stays.
- **Strength** (100%, 70%, 40%): the background blended with the ground.
- **Behind the sidebar**: on a blank tab, with Glass off and no split, the background fills the
  whole window. The column and the strip are then the ground at 0.6 alpha over it.

Settings › Tabs:

- **Sidebar on** the left or the right (`side_position`).
- **Sidebar** (`side_compact`): **Expanded** (full resizable column, default 232 px) or **Icons
  only** (a 56 px vertical icon rail with tooltips). The toggle button in the column's header
  (`side-toggle`, or `Ctrl+Alt+S` / `Cmd+Option+S`) switches between Expanded and Icons only, and
  pins a folded or auto-hidden sidebar back open.
- **Hide the sidebar until the pointer is at its edge** (`side_hides`, or `Ctrl+S` / `Cmd+S`
  `folded`). The column is then out of the layout. An 8 px strip with a subtle pill at the window's
  edge brings it back over the page (or pushes the page aside where native views sit above drawn
  chrome), and it goes again once the pointer leaves it.
- **Hide the New tab row** (`hide_new_tab_row`).
- **Site tiles on a new tab** (`tiles`). A blank tab shows the Home tiles, under where the field
  sits:
  - Each tile is the site's icon (or letter) and its name, and opens the site.
  - × on hover hides a tile (takes it out of Home).
  - Dragging a tile onto another moves it to that place.
  - A last **+** tile asks for an address and adds it.
  - Tab menu › **Add to Home Tiles** adds the page.

## Chrome extensions (Extensions.swift, Crx.swift; `shared/ext.js`, antarjala/src/ext.rs)

Search runs extensions on Apple's WKWebExtension. WebKitGTK has no extension runtime, so
both ports carry one of their own. `shared/ext.js` is the page half (`chrome.*`); each port
keeps the browser half: install, files, storage, and the routes messages take.

**Install.** Settings › Extensions (the ⧉ door at the column's foot):

- A Chrome Web Store link or a bare id (32 letters a–p) is fetched from
  `https://clients2.google.com/service/update2/crx?response=redirect&prodversion=156.0.0.0&acceptformat=crx2,crx3&x=id%3D<id>%26uc`
  (with `curl`). The CRX3 is checked as Crx.swift checks it, and refused unless both hold:
  - the header's `signed_header_data.crx_id`, written as letters, is the id asked for, and
    an RSA key in the header hashes (SHA-256, first 16 bytes, as letters) to that id;
  - that key's PKCS#1 v1.5 SHA-256 signature verifies over
    `"CRX3 SignedData\x00" + u32le(len(signed_header_data)) + signed_header_data + zip`.
- A folder is loaded unpacked: copied in, with id = letters(SHA-256(its real path)[..16]).
- Refused: a zip entry that would leave the folder, a theme, and a manifest that isn't version 2 or 3.

Files live in `extensions/<id>/`. `extensions.json` is
`[{"id":"","name":"","version":"","enabled":true,"from_store":true,"pinned":true,"source":""}]`.
Storage is `extensions/<id>.local.json` and `<id>.sync.json`; `session` is kept in memory only.

**Pages.** An extension's files are served from `search-ext://<id>/<path>`
(`http://search-ext.<id>/<path>` on Windows):

- Its background, popup and options pages are web views of their own on that scheme, with
  `ext.js` set up as `{token, os, kind: "background"|"popup", id, exts: [...]}`. An MV3
  service worker runs in a page made for it at `_search_background.html` (at the root, so a
  bundler that finds its chunks from the page address looks in the right folder), with `importScripts`
  done by synchronous XHR, each file resolved against the worker's own script and run as a classic
  script (so its top-level declarations are globals even under `'use strict'`). The background view is never shown.
- Those pages look like Chrome to the extension: Chrome's user agent (some extensions take
  WebKit's for Safari and go down Safari's paths), `Symbol.dispose` where WebKit lacks it, and
  the hosts the manifest grants are allowed across origins, as Chrome allows an extension.
- **Native messaging** (a password manager's desktop app: KeePassXC, Bitwarden's or 1Password's
  app) works as in Chrome, for an extension that asks for `nativeMessaging`, from its own pages
  only. The host's manifest is looked for in this browser's `NativeMessagingHosts` folder, then
  where Chrome and Chromium keep theirs (`~/.config/{google-chrome,chromium}/NativeMessagingHosts`,
  `/etc/opt/chrome/…`, `/etc/chromium/…`; the `Library` folders on macOS), so an app already set up
  for Chrome or Chromium needs nothing more. The name must follow Chrome's rules, the manifest's
  `name` and `type: "stdio"` must match, `path` must be absolute, and the extension's
  `chrome-extension://<id>/` must be in `allowed_origins`. The program starts with that origin as
  its argument; messages are 4-byte native-order lengths and JSON, at most 1 MB from the host.
  Failures carry Chrome's `lastError` words ("not found", "forbidden", "Native host has exited.").
  Windows' registry lookup is not done yet.
- Web pages may load only the files listed in `web_accessible_resources`. The handler goes
  by which web view is asking, never by a header: WebKit sends no Referer to a custom
  scheme. A page's own CSP still applies to such a file: a site whose `script-src` lists
  only nonces refuses an extension's injected script. On Linux the scheme is registered as
  CORS-enabled and secure, so a page or content script may also `fetch` those files.
- A content script sees its extension's `chrome` and `browser` as arguments, and on the global
  object while it first runs (bundles such as webextension-polyfill check the global as they
  load); all extensions share one script world, so the global is put back afterwards.

**Content scripts.** These run in a script world of their own, named `search-extensions`, as
Chrome's isolated worlds do (Linux: WebKitGTK's script worlds). The page can't reach their
`chrome.*`, and its CSP and Trusted Types don't stop them. All extensions share that one
world, where Chrome gives each its own.

- `ext.js` is injected into that world, in all frames, at document start.
- Each `content_scripts` entry is a user script in the world, with the entry's `matches` as
  its allow list and `exclude_matches` as its block list, at document start or end.
- An entry's source is `window.__searchExt.runScript({token, ext, run_at, css}, function (chrome, browser) { <its js files, joined> })`.
- `"world": "MAIN"` entries go in the page's own world, as they are, without `chrome`.
- On an OS without script worlds as wry drives it (macOS, Windows: written, not built here),
  the scripts ride in the page's own setup and `ext.js` matches them itself. There, every page
  parses every content script, and a site that enforces Trusted Types (YouTube) refuses their
  `innerHTML` and `script.src`, as it did on Linux before the world.
- Private tabs get no extensions.

**Packets.** `ext.js` posts JSON with `token` (one per launch), `ext`, `op` and `n`. It posts
to the `searchExt` message handler (in the world, and in extension pages), or else through
wry's IPC as `{h:"searchExt", m}`. The browser answers with
`window.__searchExt.deliver({token, kind, ...})`, evaluated in the world (tabs) or the page.
Kinds:

- `answer` `{n, value, none, error}`
- `message` `{msg, sender, reply:{to, n}}`; the receiver posts `op:"reply"`, and the browser
  routes it to `reply.to` (`{"tab":id}`, `{"bg":ext}` or `{"popup":ext}`)
- `changed` `{area, changes}`
- `connect`, `port` and `portClosed` (ports)
- `event` `{name, args}`: `runtime.onInstalled` once after install (else `runtime.onStartup`),
  `tabs.onUpdated` (status complete), `tabs.onActivated`, `tabs.onRemoved`,
  `action.onClicked` for a button without a popup
- `run` (`scripting.executeScript`, answered `[{frameId:0, result}]`) and `css`

A packet from an extension's page speaks only for that extension. A packet from a tab speaks
only if the tab isn't private and the extension is on. `sender.url` for an extension's page
is the page's own address.

**Routes.** `runtime.sendMessage` from a tab or the popup goes to the background (or to the
popup when there is no background); from the background, it goes to the popup.
`tabs.sendMessage` goes to the tab's world. A listener that neither answers nor returns
`true` or a promise answers `undefined`. With no listener, the sender gets "Could not
establish connection. Receiving end does not exist."

**Carried:**

- `runtime`: id, getURL, getManifest, sendMessage, onMessage, connect, onConnect, onInstalled,
  onStartup, getPlatformInfo, openOptionsPage, reload, setUninstallURL
- `storage`: local, sync and session (get with keys or defaults, set, remove, clear,
  getBytesInUse, getKeys, onChanged); `i18n`: default locale and the UI's, placeholders,
  `@@` names; `extension.getURL`
- `tabs`: query (active, pinned, url patterns), get, create, update, remove, reload,
  sendMessage, connect; their events
- `windows` (one window); `action`/`browserAction` (badge text, title, icon, popup, openPopup,
  onClicked); `scripting.executeScript` (func+args or files) and insertCSS
- `alarms` (timers in the background); `notifications.create` (a note at the window's foot);
  `permissions` (everything granted)

**Stubbed** (they answer, and do nothing): contextMenus/menus, declarativeNetRequest (rules
are not applied), webRequest (events never fire), webNavigation, commands, offscreen,
sidePanel, identity (sign-in refused), tts, dynamic content scripts.

**Not carried:** cookies, downloads, history, bookmarks, debugger, nativeMessaging,
proxy, devtools panels, frame-level messaging (all frames run scripts; only the top frame
hears messages), and incognito.

**UI.**

- Pinned extensions' buttons sit beside ⧉ (and before + across the top), with their badge.
- A click opens the popup over the page, next to the column's foot (top right when tabs are
  across the top), 10 px in from the card's edges. As in Chrome it has no bar of its own: the
  page alone on a 1 px hairline with a soft shadow (0 8 28, 22% black).
- It takes the size the popup reports for its body, at most 800 × 600.
- Esc, the button again, or a press anywhere on the page closes it.
- Options open in the same card at 720 × 560. So does any of the extension's own pages it
  opens with `tabs.create` or `tabs.update`: a tab has no `chrome.*` for it.

`SEARCH_CONSOLE=1` writes pages' and extension pages' consoles to stdout, for whoever works on
an extension here.

An icon path an extension gives (`action.setIcon`) is read relative to the page that gives it.
Calls are numbered per frame, and answers are evaluated in a tab's top frame, so a content
script in a subframe runs but gets no answers.

Checked in both ports with real store packages (jnanadvara before the last change to
`ext.js`'s call numbering): Dark Reader in both; Unhook fully in antarjala, and in jnanadvara
its install, popup and storage round trip, while its hiding on YouTube did not hold there
(cause not found). In antarjala: Unhook (popup, sync storage, content script with CSS, a
web-accessible script injected into YouTube, onInstalled opening its welcome tab) and Dark
Reader (an MV3 service worker, content scripts in all frames messaging it both ways,
`scripting.executeScript`, its full popup). Return YouTube Dislike installs, and its background
and content script run and read storage, but it shows no counts; the cause wasn't found.

Password managers from the Chrome Web Store, in antarjala on Alpine (Xvfb), against local test
servers only:

- **Bitwarden**, signed in to a self-hosted Vaultwarden: log in, lock and unlock after a restart,
  sync, the popup's autofill suggestion, and Fill; the submitted password matched the vault's.
- **KeePassXC-Browser** with KeePassXC 2.7 and its host registered for Chromium: the extension
  started `keepassxc-proxy`, paired with the open database ("Connect", then KeePassXC's own
  association prompt), offered the entry in its in-page menu under the user name field, and
  filled both fields; the submitted password matched the database's.
- **1Password** and **Proton Pass** install, and their backgrounds start (1Password's WASM core
  loads, and it looks for its desktop app over native messaging and is told there is none). Both
  popups stay on their loading screen; neither could go further without an account with that
  service. Known gaps: 1Password loads its in-page code with `import()` from a content script,
  which WebKit doesn't run for a script world; and WebKit applies a site's Content-Security-Policy
  to an extension's files that the page loads, which Chrome exempts.

## Password managers (antarjala/core/src/{crypto,vault,bitwarden}.rs, antarjala/src/vault.rs, jnanadvara/vault.v; `shared/forms.js`, `shared/keepers/`)

Settings › Passwords › "Who keeps your passwords" (setting `passwords`):
- `browser` (default): Built-in encrypted self-vault (`vault.enc`, Argon2id + CipherString Type 2 AES-256-CBC + HMAC-SHA256 Encrypt-then-MAC) in `antarjala-core`, shared across Desktop, Android, iOS, and Jñānadvāra (via `libantarjala_core.so`). Supports device-key wrapping in OS keyring / Android Keystore / iOS Keychain, optional master password, auto-lock (`vault_lock_minutes`), clipboard auto-clear (`vault_clipboard_seconds`), HTTPS-only autofill (`vault_require_https`), password generator, health check, TOTP (RFC 6238), and Bitwarden JSON / CSV import & export.
- `vault_stay_open` (Settings › "Stay unlocked after a restart", off by default; `bitwarden`, and a `browser` vault with a
  master password): the vault's key is kept in the system's keyring, and a start opens the vault with it. Only if it was
  open when the browser closed or crashed (`bitwarden.open` / `vault.open` in the browser's folder, dated when last used),
  and not for longer than `vault_lock_minutes`: what was locked, by hand or by itself, stays locked. It is not the master
  password given: a passkey whose login is marked for a re-prompt, or whose site requires verification, still asks. Signing out, or the
  switch turned off with `passkey_password` on, takes Bitwarden's key out. Tests: `TEST="stay-1 stay-2 stay-3 stay-4"`.
- `bitwarden`: Direct zero-plugin Bitwarden / Vaultwarden integration in `antarjala-core` (US `vault.bitwarden.com`, EU `vault.bitwarden.eu`, or any self-hosted Vaultwarden URL + optional custom CA PEM via `bitwarden_ca_pem`). Supports PBKDF2-SHA256 & Argon2id, HKDF-Expand-only stretch, 2FA/TOTP, RSA-OAEP org keys, encrypted offline cache (`bitwarden_cache.enc`), and full cipher create/update (`encryptedFor`)/delete for Undo. Zero extensions and zero external `rbw` CLI required.
  **Passkeys** (`shared/passkeys.js`, `core/src/passkey.rs`; Linux, Android and iPhone, where the web view offers a
  browser none of its own): with
  `bitwarden` chosen, pages get `navigator.credentials` and `PublicKeyCredential`, and passkeys are made, kept and used
  from the vault in Bitwarden's own form (`login.fido2Credentials`). Each time the browser's own card asks: Save or
  Replace, Sign in, or one button per account; Not now, Close, Escape, the page giving up or being left all say no. "Use external", which
  hands the request to the engine's own passkeys, is offered only on the Mac and Windows: WebKitGTK has none. A
  locked vault, a site that requires verification, or a login marked "master password re-prompt" (unless it was given in
  the last 5 minutes) puts the master password's box in the card. A new one replaces the same site and account's, else
  goes into your login for that account, else a new login; never an organization's. Whose page it is comes from the
  address the engine loaded (iPhone: of the frame that wrote), never from the page, and a request counts only once the top frame has said back a code
  frames can't hear. ES256, no attestation, https (or localhost) only, not from a frame. On the desktop a page's conditional request (`mediation: "conditional"`)
  waits until "Choose a passkey for …" is picked in the list under the field, which then shows the card; "Not now" there leaves it waiting. Phones refuse it.
  With `passkey_password` off (Settings › "Ask for the master password for passkeys", on by default) the yes on the card
  is enough: also where a site requires verification, which is then told it was done, and while the vault is locked. Its
  key is then kept in the system's keyring (Android: wrapped by the Keystore; iPhone: the Keychain, for this
  device alone), opens the vault for that one passkey and nothing else, and is removed when the setting goes back on, on signing out, or when another keeper is chosen. A login
  marked "master password re-prompt" still asks.
  With any other keeper but an extension, passkeys are kept in the browser's own vault under the same rules. A site is
  told the person was checked only if the vault's master password was given in the last 5 minutes (or the setting is
  off); a vault without one never asks for it, and says so to a site that requires it. In Jñānadvāra, whose own
  passwords are in the keyring, that vault holds the passkeys alone, its key in the keyring.
- Which page a saved sign-in is for (`crypto::same_site`, mode 0): the same site, as Bitwarden has it. One saved on
  `example.com` is offered on `login.example.com` too, and the other way. What a site is comes from the Public Suffix
  List, built in as `core/src/suffixes.txt`: `a.github.io` and `b.github.io` are two sites, and so are `a.co.uk` and
  `b.co.uk`; an IP address and a name of one word are only themselves. This holds for `browser`, `bitwarden` and `app` (there, of what its adapter
  lists: `pass.sh` looks for the page's whole host alone, KeePassXC matches in its own way);
  Bitwarden's host, starts-with, exact, pattern and never matches are kept.
- One saved for another address of the site says which under its name, and comes after this address's own; it is left out
  where one with the same name and password is there already. It is only ever filled by picking its row: the
  keyboard mark in the field types this address's own login alone, and shows the list for any other.
- A new password never writes over another address's login: with none for this address it is saved as one of its own, and
  not offered at all where the site has that name and password already.
- iPhone: sign-ins are looked up by the page that asked (`WKFrameInfo.securityOrigin`, top frame), never by the
  tab's address, and are written only where `location.origin` is still that site.
- iPhone: a new key for the built-in vault is made only where the Keychain says there is none and there is no vault
  file. Where it can't be read, or the vault won't open, the vault stays closed and Settings offers no master password.
  Taking the master password away keeps the key first, and stops if that fails (`phone-vault.test`).
- `system` (mobile): Hands autofill off to the OS password manager service.
- `app`: a password manager's app, through an adapter (setting `password_app`): `rbw` (Bitwarden, any
  server, Vaultwarden included, through [rbw](https://github.com/doy/rbw)), `pass` (browserpass's layout,
  `<site>/<user>`), or the full path of your own. `password_app` is set only from Settings, never by an
  extension, a page or sync: it is a program the browser runs. `shared/keepers` also has a draft for 1Password,
  not offered: it has not been run against the real program, and 1Password's developer terms don't allow it here.
  `keepassxc` (Linux, `core/src/keepassxc.rs`) is no script: the core speaks to the running KeePassXC over its own
  browser socket (NaCl box), with no extension. "Connect" asks once, in KeePassXC's own dialog; the key it gives is kept
  in the system's keyring. It asks its owner itself before it hands anything out, so nothing is asked of it by a page or
  by focus, only when a row is picked. It is told the site as it is, http and port included, since it matches on them. A changed password is asked about
  once more in its own window, where Cancel is the default; refused, nothing changes and the browser says so.
- **One in use, two behind it.** `passwords` is the one in use: it alone lists under a field, is asked when a page opens,
  and is saved to. `password_second` (Settings › "Look here second"; empty, `bitwarden`, or an app's name) is behind it,
  and the browser's own vault is always the last. Each is a row at the list's end ("Look in {name}…") and is
  contacted only when that row is picked, for that list alone. A password filled from one of them isn't offered for
  saving in the one in use. Tests: `signin-second`, `keepassxc` (needs the real program and a made-up database).
- **Bring in passwords** (Settings › Passwords; `core/src/import.rs`): a CSV from Google, Apple, 1Password, Dashlane,
  KeePass and others, or Bitwarden's JSON, read on the device. It says first what is new, already here, different, or left
  out, and adds only new ones: a login that has another password here keeps it. They go
  to the browser's own passwords whichever manager is in use: Antarjāla's vault, Jñānadvāra's keyring. Then it offers to delete the file, which
  anyone can read. Locked files, ZIPs and KeePass databases are refused with what to do instead. Test: `import`.
- **Save passwords to a file** (beside it): the browser's own logins as a CSV in Apple's columns, which the others read and
  either of ours brings in. Written whole or not at all, readable by the user alone (0600); a locked vault or an empty
  one writes nothing. Passkeys never go into it. Sync doesn't carry passwords between Antarjāla's vault and
  Jñānadvāra's keyring: this file does. Tests: `marks`, `tools/selftest/move.sh` (in Antarjāla's repository).
- `extension`: a password manager's extension (Bitwarden, 1Password, Proton Pass, KeePassXC-Browser).
  The browser injects no sign-in script, offers nothing and fills nothing.

The sign-in script runs in the top frame only, in a script world of its own where the engine has worlds
(Linux: `search-forms`), so the page can't post for it or call it; its handler is registered only in that
world and the page's bridge is refused for it. It fills only on a real click (`isTrusted`), and draws
the accounts in a closed shadow root. Its words come with the accounts, as `__searchAccounts`'s last argument, in the
language chosen (`lang::MENU`); English without it.
The list comes up on a press in a sign-in field, and once by itself where the page puts the cursor in an empty
password field. A sign-in that asks for the name on a page of its own counts: `autocomplete="username"` or `webauthn`,
a field named so, or an email field on a page that says it is a sign-in; not a search box, a phone number or a
newsletter. The name given there is kept in memory for the password asked for next. Fields in open web components are
found; those in closed ones and in frames are not. A press in a sign-in field with nothing saved for the site says so. The list's
looks are a sheet made in script (`adoptedStyleSheets`): a site's `style-src` refuses a `<style>`, and the list then
lies unstyled under the page. Tests: `signin*.test`, with real clicks (`pageclick`).
The list by hand: a row is one login, by its id, so two with one name fill each their own. Up and Down choose a row, Enter
takes it, Escape and Tab close the list; typing in a name field keeps the rows that have what is typed. The first row is
chosen at once where the field was pressed or the account was just named; a list that came by itself waits for an arrow,
and with no row chosen Enter is the page's. Real keys only (`isTrusted`), and only from the field the list is for.
Whatever is said back to a page (accounts, a password, a passkey) runs only if `location.origin` is the site it is
for: the engine can give the address of a page still on its way while the one before is there.
What the script says of a password: `sent` (a form submitted, its button, Enter), which is saved or offered when the
page moves on; `typed` (a new password written or generated, not sent), which only lights the mark on the Passwords
button, for the site may never take it. The mark's Save changes the password alone; its Edit opens the whole login.
Under a two-factor field the list has the logins that have a code; under a new-password field, Generate, made as the
generator in Passwords is set. A generated password is copied, and cleared as any copied password is.

Typing by the browser's own keyboard, for fields that refuse a paste: the keyboard mark in a password field types the
clipboard, or the one saved login if it is empty, as key presses to that page alone. Never on an agent's tab, until the person
brings it to the front themselves (it is then theirs, as any other), on plain
http where "HTTPS only" is on, or outside http(s); it stops if the tab, its site or the window's focus changes.

The list stays inside the window and scrolls; each name shows once, the one the page asks for (typed, or
written on the page) first. Generated passphrases are six words of the EFF's long list (CC BY 3.0 US), 77 bits.

An adapter is a program run with arguments (never through a shell), the browser waiting at most 20 s
(5 minutes for `unlock`):

| Call | Does | Prints |
|---|---|---|
| `list <url>` | The sign-ins that may belong to the page | JSON `[{"id", "user", "uris": [...], "has_totp"}]` (`has_totp` if known); never a password |
| `get <id>` | One sign-in's password | the password, first line |
| `code <id>` | One sign-in's two-factor code | the code, first line |
| `save <url> <user> [id]` | Saves a new sign-in, or changes `id`'s password; the password on stdin | nothing |
| `unlock` | Unlocks in the manager's own window (pinentry, its app); the browser never sees the master password | nothing |

Exit 0 is done, 3 locked (the menu under the field offers "Unlock …"), 4 not set up, anything else an
error whose last stderr line is shown. The browser keeps only the entries whose `uris` belong to the
page's host (the same site, as above), and checks again before filling.

## Versions and crash logs

- About names the version, and for any build GitHub didn't make from a tag " beta" and the day it was made.
- Desktop: a failure (a panic, a signal, Jñānadvāra ending with a code) is written to `crashes/` in the browser's folder,
  readable by its owner alone: version, system, engine, where it failed and the calls that led there, as places in the
  program. What a failure's words quote, addresses, and the folders files lie in are left out. The last ten stay.
- The next start says so, once, with Report…: it copies the newest log and opens the repository's new-issue page. The
  person reads it, pastes it and sends it. The browser itself sends nothing. About has Copy and Report too.
- The phones keep none of their own: TestFlight and Google Play collect theirs.

## Settings is a tab

- Opened by the gear in the column's foot, the menu or the keyboard: the Settings tab already in this space, else a new one beside the current tab. Its address is `search://settings`, its row shows the gear.
- Only the app opens it. Typed text never becomes that address (it is searched), a new tab is never made at it, nothing navigates a tab to it or away from it, extensions' `tabs.create` / `tabs.update` included. It has no web page, so nothing can script it.
- Left: "Settings", a "Find a setting" box, and the sections General, Appearance, Tabs, Browsing, Downloads, Privacy, Passwords, Extensions, About, each with its icon. Right: the section's title, then its settings in boxes by group (a small upper-case group name above each box). A row is a title (13 px, medium) and one line saying what it does (12 px, muted), its control at the right, or under it when wide (chips, swatches, pictures, a text box).
- "Find a setting" searches every section's titles and lines; matches are grouped by section.
- Tabs and The page are chosen by pictures of the window they give. About names Search as the idea this browser began from.

## Where downloads go

Settings › Downloads, in both desktop browsers, and the Settings button on the Downloads page.

- `download_folder`: a folder's full path, "" for the desktop's own Downloads. Chosen in the desktop's window, never by a page or an agent. While it isn't there (a drive unplugged), files go to the desktop's folder and the row says so.
- `download_ask`: each download asks for its place and name first; Cancel stops it. In Antarjāla a file only the engine can fetch (a page's own, a form's answer) is asked about when it has come, and Cancel leaves it in the folder.
- `download_forget`: finished downloads aren't written to `downloads.json`, so the list goes with the browser. Files stay, and so do rows of downloads that didn't finish.
- An agent's `browser_download` goes to the same folder, never asks and never takes another file's name.

Tests: `download-settings`, and the core's and `downloads_test.v`'s own.

## Passwords and Downloads in Jñānadvāra (managers.v)

Tabs of the app's own, as Settings is and under the same rule, at `search://passwords` and `search://downloads`; those two addresses also open them when typed whole in the app's own field. Passwords can do what Antarjāla's can with Bitwarden, laid out another way; Downloads can stop a file on its way but not pause it. Both are the same shape: a list, and the card of the one chosen in it. Up and Down move through the list, Return goes into the card, Esc back out. With under 680 px for the page, one of the two is shown at a time, with Back.

- Passwords. Left: search, the filters that would leave something with their counts (Bitwarden only), a line per login with small marks. Right: a line each for site, username, password, 2FA code and notes, with Copy and Reveal. What is revealed hides after two minutes, or as the page or the login is left; a 2FA code shows the seconds it has left, red for the last five, and is asked for again only as it runs out. Edit turns the same lines into boxes. A keyring login has a site, a username and a password only: an edit keeps the new one first and lets the old one go only then, and never writes over another login.
- Downloads. What is on its way, each on a card with how far it is and Cancel; under it a timeline by day. The chosen file's card has what can be done with it.

## Synchronization (planned)

User-owned encrypted storage must support Google Drive, OneDrive, iCloud Drive, Dropbox, NAS via SSH/SFTP, FTP/FTPS, SMB, NFS and WebDAV, and local folders. The shared contract and release gates are in `SYNC.md`; no adapter is claimed implemented yet.

## Features and where they stand (both ports)

- [x] Jñānadvāra's own colours (Settings › Appearance › Colours, `skin`): `plain` (these), `lamp` (green and cream, as its
  phones; the lamp's doorway stands around the field on a new tab where there is room) and `desktop` (the GTK theme's own,
  only where it suits light or dark and its words are at least 7:1 on its ground, else plain). Test: `skins`
- [x] Cards keep inside a small window, find is put away with its page, and tabs on top have the column's buttons. Test: `layout`
- [x] Look: column, pins, rows, + New tab, door, lights; tabs across the top; fold; light/dark; Glass
- [x] The field: suggestions (tabs, bookmarks, history), inline completion, the site's switches; Ctrl+K switcher
- [x] Session restored lazily (a restored tab has no page until shown); tab sleep + keep awake
- [x] Every key above; tab menu (pin, duplicate, copy address, bookmark, close others, close)
- [x] Cards: history, bookmarks (+ bring in from Chrome, Chromium, Brave, Edge, Vivaldi, Arc), downloads (+ pill), passwords, what's hidden here, settings
- [x] Ad blocker (shared/shield.json; WebKit rule lists on Linux/macOS, `rules.rs` on Windows), paused per site
- [x] Hide elements (picker, per-site sheet), reading mode (shared/reader.js), find
- [x] Private tabs, splits of up to four pages (resizable), spaces
- [x] Passwords: saved once a sign-in moves on, with Undo (or offered first, Settings › Passwords › When you sign in), saved accounts listed under the field
- [x] Darken light pages (inversion), float video (Linux: own window; macOS/Windows: the OS's picture in picture), wall behind the blank tab
- [x] Tab groups; dragging tabs to reorder, pin, unpin and group them
- [x] Site keywords
- [x] Link peek
- [x] Translate Page (Google)
- [x] Background strength and behind the sidebar; sidebar left/right, hiding by itself, New tab row hidden; Home tiles
- [x] Chrome extensions, with the limits above
- [x] The page as a card, the top band's back / forward / reload, the drawn icon set

- [x] Up to three sync places at once (desktop), each with a method, address and secrets of its own and a full encrypted copy. A sync goes to all of them together; of each device's copies the newest counts; one that can't be reached is named and stops none. Place 1 is always the first in use: removing it moves the others up. `sync_more` holds places 2 and 3, `sync.key` their secrets. The phones have one place. Test: `sync-places`
- [x] Zero-server E2E encrypted Sync (Folder, Google Drive `appDataFolder`, OneDrive `approot`, iCloud+ Drive, Dropbox, WebDAV, SSH/SFTP, FTP/FTPS, SMB, and NFS; Argon2id + CipherString Type 2, tombstones, open-tab handoff, optional `vault.enc` sync, periodic auto-sync interval, secrets exclusively in `0o600` `sync.key`)
- [x] Built-in MCP server (`antarjala --mcp` stdio bridge + live `mcp.sock` on Unix / authenticated `mcp.port` loopback TCP on Windows, 15 tools including background-first `browser_tab_open`/`navigate`, `browser_name_session`, `browser_snapshot`, `browser_read`, `browser_grep`, `browser_wait`, `browser_act` batch+diff, `browser_run`, `browser_download`, `browser_screenshot` (the page alone, also of a background tab), idle agent tab auto-cleanup, dedicated session tab group + Stop banner, secret firewall)
- [x] Calm BYOK / local-first AI Assistant (`Ctrl+Shift+A` / `Cmd+Shift+A`, Ollama / Gemini / OpenAI / Anthropic / OpenRouter, `0o600` `ai.key`, `<untrusted_page_content>` framing, Summarize / Multi-turn Ask / Compare tabs / Tidy Tabs)
- [x] Single-instance URL handoff IPC (Unix socket / Windows authenticated loopback TCP)
- [x] Per-Space cookie containers (`space_containers`), optional always-visible sidebar URL bar (`show_address_bar`), and address-bar command palette (`>cmd` and exact aliases)
- [x] Zen-style collapsible sidebar (Expanded 232 px / 56 px Compact Icons-Only Rail / Folded Auto-Hide with 8 px edge pill)

How the new ones were checked. Model tests in both ports (group rules, every drop, keywords
and their refusals, translate addresses). antarjala drives its column headlessly with GPUI Kit's
pointer: drags onto rows, a pin, a heading and out of a group, the + tile, and the hidden
sidebar's edge. Both ports were also run for real with hooks that call the same functions a
click would, and screenshots taken. In antarjala a click with Shift held, dispatched on a
link inside a real page, opened the peek; Esc inside an extension's popup closed it; and
quitting with extensions running left exit code 0. Not driven by a real hand in either
port: menus popping, hovering a tile's ×, and dragging tiles; in jnanadvara, Shift-click itself.

Page scripts reach the browser through `shared/bridge.js` (wry's IPC) in antarjala and
WebKit's message handlers in jnanadvara; veil.js and forms.js use whichever is there.

Not replicated: Sync with iCloud, Handoff, AppleScript, Apple's
Passwords app, Office Commun's signed self-update, and the grain over the glass.

## The address agents connect to

With the MCP switch on, both browsers also answer at `http://127.0.0.1:<port>/mcp` (MCP's streamable HTTP, one JSON answer per POST), shown in Settings › AI & Agent with buttons that copy it, and the settings with its key. The port and key are kept in `mcp.http` (0600), so a program's settings go on working. Refused: no or a wrong key (401), any `Origin` or another `Host` (403), the switch off (503). What a refused request still sends is read before the connection closes, or the program would never see the answer.
