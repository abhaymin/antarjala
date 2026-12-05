# Porting inventory: Search (Swift) to antarjala and jnanadvara

Every one of the 262 Swift files in `Search/Sources/Search/` (154,825 lines), with what it does and whether `antarjala/` (Rust, GPUI) and `jnanadvara/` (V, GTK3) carry it. Status comes from `SPEC.md` and from a keyword search of `antarjala/src`, `jnanadvara` and `shared`; priority P1 is what a person notices in daily browsing, P2 is nice to have, P3 is rare.

## Summary

### By status

| Status | Files | Lines |
|---|---:|---:|
| Replicated | 50 | 38,998 |
| Partly | 26 | 45,892 |
| Not replicated (Apple-only) | 38 | 11,458 |
| To do | 148 | 58,477 |
| **Total** | **262** | **154,825** |

### By area

| Area | Files | Lines |
|---|---:|---:|
| Window & tabs | 57 | 44,885 |
| Field & address | 18 | 5,929 |
| Pages & engine | 41 | 16,048 |
| Privacy & security | 15 | 4,058 |
| Extensions | 25 | 19,330 |
| Passwords & forms | 14 | 8,125 |
| Bookmarks & history & import | 19 | 10,636 |
| Spaces & groups | 18 | 9,323 |
| Settings & prefs | 6 | 7,672 |
| Media | 7 | 3,170 |
| AI & agent | 12 | 14,675 |
| Sync & Apple services | 6 | 3,108 |
| Infrastructure | 17 | 4,694 |
| Other | 7 | 3,172 |
| **Total** | **262** | **154,825** |

### Area by status (files)

| Area | Replicated | Partly | Not replicated (Apple-only) | To do |
|---|---:|---:|---:|---:|
| Window & tabs | 20 | 4 | 12 | 21 |
| Field & address | 4 | 1 | 0 | 13 |
| Pages & engine | 8 | 3 | 2 | 28 |
| Privacy & security | 2 | 2 | 1 | 10 |
| Extensions | 2 | 8 | 4 | 11 |
| Passwords & forms | 3 | 1 | 8 | 2 |
| Bookmarks & history & import | 5 | 3 | 0 | 11 |
| Spaces & groups | 2 | 1 | 0 | 15 |
| Settings & prefs | 0 | 2 | 0 | 4 |
| Media | 2 | 0 | 0 | 5 |
| AI & agent | 0 | 0 | 1 | 11 |
| Sync & Apple services | 0 | 0 | 4 | 2 |
| Infrastructure | 2 | 1 | 5 | 9 |
| Other | 0 | 0 | 1 | 6 |

## Full table

| File | Lines | What it does | Area | Status | Notes |
|---|---:|---|---|---|---|
| App.swift | 2805 | The app entry point, window, content view, menus and key monitor. | Window & tabs | Partly | P3: Mac menu bar and app-level commands have no equivalent; window, keys and look are in view.rs/app.v |
| Archive.swift | 330 | Keeps the tabs Search closed by itself, as Arc's archive does. | Window & tabs | To do | P2: no archive list |
| Browser.swift | 12422 | The window's model: tabs, selection, field state, panels and the shared stores. | Window & tabs | Partly | P2: core in browser.rs/app.v; one window only, many Search states missing (see rows) |
| Closing.swift | 111 | Closes tabs left alone for a set time, as Arc does. | Window & tabs | To do | P2: only sleeping, no auto-close |
| ColumnMenu.swift | 70 | Right-click menu for empty places of the column (new tab, folder, paste). | Window & tabs | To do | P2: only tab and group menus |
| DownloadFlight.swift | 232 | Animates a new download's file into the downloads button. | Window & tabs | To do | P3: not done |
| DownloadsFloat.swift | 317 | Downloads card floating beside its button. | Window & tabs | To do | P3: panel only |
| Find.swift | 162 | Find on Page state: the words, switches and the page's last answer. | Window & tabs | Replicated | Ctrl+F/G; find bar in view.rs, panels.v |
| Fold.swift | 1591 | Folds the column away with Ctrl+S, with an edge strip to bring it back. | Window & tabs | Replicated | SPEC "Fold", side_hides |
| FullScreenLights.swift | 75 | Window buttons drawn in macOS full screen. | Window & tabs | Not replicated (Apple-only) | macOS full-screen chrome |
| FullScreenReturn.swift | 169 | Returns to a page's full screen after Cmd-Tab. | Window & tabs | Not replicated (Apple-only) | macOS full-screen Spaces |
| FullScreenReveal.swift | 182 | Pushes bars down when the macOS menu bar slides in. | Window & tabs | Not replicated (Apple-only) | macOS menu bar |
| FullScreenTitle.swift | 34 | Names WebKit's full-screen window so screen-share pickers list it. | Window & tabs | Not replicated (Apple-only) | macOS window picker |
| Glass.swift | 357 | The window as glass: see-through, blurred, tinted. | Window & tabs | Replicated | SPEC "Glass"; glass in settings.json |
| IconBackdrop.swift | 266 | A backdrop behind a pinned icon that would vanish into its square. | Window & tabs | To do | P3: not done |
| Icons.swift | 1033 | Fetches and keeps each site's own icon. | Window & tabs | Replicated | favicons in native.rs, ffi.v; used in rows and pins |
| InternalPages.swift | 183 | Settings, History, Downloads and other panels, each in a tab of its own. | Window & tabs | Partly | P3: replicas show them as cards, not tabs |
| KeyLayout.swift | 129 | Shortcuts that work on non-Latin keyboard layouts. | Window & tabs | To do | P2: check GTK/GPUI key handling |
| Lights.swift | 204 | The window's three buttons set in from the corner. | Window & tabs | Replicated | SPEC "Look"; lights in view.rs, style.css |
| LiquidTab.swift | 297 | The live tab under a pane of Liquid Glass. | Window & tabs | Not replicated (Apple-only) | macOS 26 Liquid Glass |
| Little.swift | 1000 | A small window for a link from another app or a tab (Little Arc style). | Window & tabs | To do | P2: no small window |
| MenuImages.swift | 25 | Asks AppKit in macOS 27 to show menu item images. | Window & tabs | Not replicated (Apple-only) | AppKit menus |
| MergeHint.swift | 85 | Drop marks and a hint when a carried tab would join a split. | Window & tabs | To do | P3: not done |
| PaneStage.swift | 1395 | The one stage holding every page of Split View. | Window & tabs | Replicated | SPEC "split view" (resizable); Ctrl+Alt+N |
| Peek.swift | 522 | Shift-click opens a link in a panel over the page. | Window & tabs | Replicated | SPEC "Link peek"; peek in web.rs, browser.rs, page.js |
| PinDrop.swift | 141 | Carrying a tab across the line between pins and tabs. | Window & tabs | Replicated | SPEC "Dragging a tab"; ui_test.rs |
| PinPreview.swift | 247 | Hover card of a pin: page picture, title, unread count. | Window & tabs | To do | P3: not done |
| Pins.swift | 239 | Pinned tabs, same in every window, per space. | Window & tabs | Replicated | SPEC "Tabs: order, groups, dragging"; pinned in session.json |
| Plate.swift | 307 | The shared building blocks of every panel: plate, title, cards, search field. | Window & tabs | Replicated | panels in view.rs, panels.v |
| PopoverSide.swift | 255 | Keeps a popover's arrow clear of its corners. | Window & tabs | Not replicated (Apple-only) | NSPopover-only polish |
| Screenshots.swift | 215 | Shows the Mac's screenshots at the top of Downloads. | Window & tabs | Not replicated (Apple-only) | macOS screenshot shortcuts |
| Scripting.swift | 188 | Read-only AppleScript for windows, tabs, spaces and profiles. | Window & tabs | Not replicated (Apple-only) | AppleScript |
| Session.swift | 221 | What was open last time: addresses, names, the front tab. | Window & tabs | Replicated | session.json; restored lazily (SPEC) |
| Sharing.swift | 53 | File > Share to AirDrop, Mail, Messages and other Mac services. | Window & tabs | Not replicated (Apple-only) | macOS share sheet |
| Side.swift | 3352 | The column: widths, rows, pins, fold, held edges, right or left. | Window & tabs | Replicated | SPEC "Look", side_width, side_position; view.rs, app.v |
| SideIcons.swift | 401 | The column as icons only. | Window & tabs | To do | P3: not done |
| Sleep.swift | 692 | Puts unused tabs to sleep; keep awake per site. | Window & tabs | Replicated | SPEC "tab sleep + keep awake"; sleep_minutes |
| Split.swift | 140 | The model of tabs shown side by side, 2 to 4. | Window & tabs | Replicated | SPEC "split view"; split in browser.rs |
| SplitControls.swift | 38 | A small capsule over a split page to move, detach or close it. | Window & tabs | To do | P3: not done |
| SplitTabItem.swift | 434 | A split's one place in the column, as lines under each other. | Window & tabs | Replicated | SPEC "split view"; browser.rs, view.rs |
| SplitView.swift | 517 | The page area while Split View is on, with the field and find bar over each page. | Window & tabs | Replicated | SPEC "split view"; Ctrl+Alt+N |
| Stage.swift | 1624 | The page area, the loading line and the "never came" sentence. | Window & tabs | Replicated | view.rs pages stack |
| Swipe.swift | 242 | Two fingers sideways go back or forward. | Window & tabs | To do | P3: not done |
| Tab.swift | 5019 | One web view per tab, kept alive so switching is instant. | Window & tabs | Replicated | SPEC "Session restored lazily"; Tab in browser.rs, app.v |
| TabBar.swift | 2902 | The column and the strip of tabs: titles, live pill, rows, pins. | Window & tabs | Replicated | SPEC "Look" and tab menu; view.rs, app.v |
| TabDrag.swift | 560 | Drag and drop of tabs onto rows, pins, groups, split stage and strip. | Window & tabs | Replicated | SPEC "Dragging a tab"; ui_test.rs, groups_test.v |
| TabJumps.swift | 36 | Previous and Next Visited Tab, walked one press at a time. | Window & tabs | To do | P3: not done |
| TabLift.swift | 114 | A small window carrying a dragged tab off its row. | Window & tabs | To do | P3: drag stays inside the window |
| TabMemory.swift | 61 | Shows a tab's memory use in place of its title on hover. | Window & tabs | To do | P3: not done |
| TabShortcutHint.swift | 28 | Shows the number key that jumps to a tab. | Window & tabs | To do | P3: not done |
| TabSwitcher.swift | 734 | Ctrl-Tab shows tabs as pictures in last-used order. | Window & tabs | Partly | P2: Ctrl+K list only; no picture switcher |
| TidyTitles.swift | 253 | Tidies tab titles with Apple's on-device FoundationModels. | Window & tabs | Not replicated (Apple-only) | On-device AI |
| Twins.swift | 485 | The same tabs in every window. | Window & tabs | To do | P3: single window |
| UnreadBadge.swift | 90 | Reads "(3)" off a page's title as an unread count on pins. | Window & tabs | To do | P3: not done |
| WindowCorners.swift | 89 | Squares the window's corners while the column is folded. | Window & tabs | Not replicated (Apple-only) | macOS window corners |
| Windows.swift | 1132 | Several windows, each with its tabs. | Window & tabs | To do | P1: one window only |
| WindowTitle.swift | 80 | Names the window for the page in front. | Window & tabs | To do | P3: not done |
| Address.swift | 173 | Turns typed text into a URL, a file path or a search. | Field & address | Replicated | address.rs, address.v; SPEC "Typing", 23-case table |
| AddressCommands.swift | 203 | Lets whole words typed in the field (settings, history) run in-app commands. | Field & address | To do | P2: no command words in the field |
| AddressLine.swift | 180 | Optional always-visible address of the front page at the column top, with the site-card button. | Field & address | To do | P2: field appears only on Ctrl+L |
| AtRest.swift | 341 | Works out the registrable domain and security note shown for the live tab. | Field & address | To do | P2: no address at rest on the live tab |
| AtRestLine.swift | 162 | Draws the live tab's site at rest: dim subdomain, ink domain, "Not secure" for http. | Field & address | To do | P2: no address at rest on the live tab |
| Engine.swift | 91 | The list of search engines and the default. | Field & address | Replicated | settings.json engine, custom_engine; address.rs |
| EngineSuggest.swift | 229 | Search-engine suggestions under the field's own rows. | Field & address | To do | P2: only local suggestions |
| Fuzzy.swift | 114 | Typo-tolerant matching in the address field. | Field & address | To do | P2: suggestions need every word |
| HotKey.swift | 100 | A system-wide key that raises the address field over any app. | Field & address | To do | P3: global hot key not done |
| Keyword.swift | 83 | Site keywords such as "yt cats". | Field & address | Replicated | SPEC "Site keywords"; keywords in settings.json; address.rs |
| Launcher.swift | 893 | The address field raised over any app, answering like Ctrl+L. | Field & address | To do | P3: no global launcher |
| LinkChooser.swift | 116 | What the space-asking panel lists and remembers. | Field & address | To do | P3: not done |
| LinkChooserPanel.swift | 418 | Panel asking which space a link from another app opens in. | Field & address | To do | P3: not done |
| Omnibox.swift | 1161 | What is typed in the field and what answers it. | Field & address | Replicated | SPEC "The field"; address.rs, field.v, view.rs |
| SiteCard.swift | 1020 | The card under the live tab: connection, copy, print, zoom, blocker, sound, float. | Field & address | Partly | P2: site switches (Ctrl+L) done; connection, print, sound missing |
| SiteSearch.swift | 398 | Tab after a site's name in the field to search that site. | Field & address | To do | P2: only keywords |
| TabOffers.swift | 146 | Field answers in a list under the tab itself. | Field & address | To do | P3: not done |
| Toolbar.swift | 101 | The address above the page with back, forward, reload and extensions. | Field & address | To do | P2: layouts are side or top strip only |
| AutoScroll.swift | 107 | Middle-click auto-scroll toward the pointer, as on Windows. | Pages & engine | To do | P3: not done |
| BlockedPopups.swift | 249 | Shows a notice for a window a page asked for and was refused, with a way to allow it. | Pages & engine | To do | P2: popups blocked silently |
| CaptivePortal.swift | 398 | Detects a Wi-Fi sign-in page after a network change. | Pages & engine | To do | P3: not done |
| CaptivePortalBar.swift | 48 | "Wi-Fi sign-in required" pill with a button to open the login page. | Pages & engine | To do | P3: not done |
| CompositionReturn.swift | 38 | Keeps the Return that ends an IME composition from reaching the page. | Pages & engine | To do | P3: check on WebKitGTK |
| Curtain.swift | 888 | Hides elements by selector per site and keeps them hidden. | Pages & engine | Replicated | SPEC "Hide elements"; hidden.json, shared/veil.js |
| DataPages.swift | 267 | Draws an XML or feed opened on its own as a foldable tree. | Pages & engine | To do | P3: not done |
| DevMode.swift | 185 | Developer Mode per site: full address and a bar with Inspector and cache-skipping reload. | Pages & engine | To do | P3: only the Inspector key |
| DevToolsPackages.swift | 990 | Optional signed developer-tool bundles downloaded beside Web Inspector. | Pages & engine | To do | P3: not done |
| Dialogs.swift | 572 | Answers alert, confirm, prompt, file chooser and HTTP-auth questions a page asks. | Pages & engine | Partly | P2: only toolkit defaults, no card-style answers or auth prompt |
| DNSRetry.swift | 234 | Retries a page once when a name lookup fails. | Pages & engine | To do | P3: not done |
| Dusk.swift | 775 | Dark pages for sites with no dark look; per site, paused everywhere. | Pages & engine | Replicated | SPEC "Darken light pages"; dusk, dusk_off in settings.json |
| DuskColours.swift | 833 | Darkens a page's own CSS colour rules for dark mode. | Pages & engine | Partly | P2: inversion only, not colour-true twins |
| Fetching.swift | 890 | Downloads: a list with progress, resume data and the saved history. | Pages & engine | Replicated | SPEC cards: downloads (+ pill); downloads.json |
| FrameRate.swift | 156 | Runs pages at 120 Hz on fast screens. | Pages & engine | Not replicated (Apple-only) | macOS WebKit 60 Hz cap, not a Linux issue |
| FrameZoom.swift | 38 | Applies page zoom to frames that loaded hidden. | Pages & engine | To do | P3: check on WebKitGTK |
| FullScreenEscape.swift | 422 | Esc pressed twice to leave a page's full screen. | Pages & engine | To do | P3: not done |
| GoToSelection.swift | 177 | Right-click menu "Go to <selected address>" in a new tab. | Pages & engine | To do | P3: not done |
| Hidden.swift | 154 | The list of what is hidden on a site and the way back. | Pages & engine | Replicated | Ctrl+Shift+U; hidden.json |
| HomeTheme.swift | 457 | A painted background behind the blank tab: colour, gradient, picture. | Pages & engine | Replicated | SPEC "Background"; wall, wall_strength |
| HTTPAuthentication.swift | 100 | Sign-in prompt for HTTP Basic and Digest sites, remembered by realm. | Pages & engine | To do | P2: no auth prompt |
| ImageBackdrop.swift | 24 | Neutral dark ground behind an image opened on its own. | Pages & engine | To do | P3: not done |
| ImageMenu.swift | 419 | Right-click menu on an image: open, download, copy. | Pages & engine | To do | P2: only WebKit's default menu |
| Inspector.swift | 400 | Web Inspector on the front tab with its keys. | Pages & engine | Replicated | SPEC; devtools in web.rs, ffi.v, keys.v (Ctrl+Shift+I) |
| KeptScroll.swift | 36 | Keeps scroll on back for pages that restore it themselves. | Pages & engine | To do | P3: not done |
| LocalText.swift | 23 | Shows a local file that reads as text instead of downloading it. | Pages & engine | To do | P3: not done |
| Markdown.swift | 1074 | Turns markdown into the HTML reading mode shows. | Pages & engine | To do | P3: not done |
| PageDrafts.swift | 73 | Warns about hand-edited form fields before leaving a page. | Pages & engine | To do | P3: not done |
| PageFind.swift | 1121 | The page-side find with a count and the selected match. | Pages & engine | Replicated | Ctrl+F/G; WebKit find controller in native.rs |
| PointerLock.swift | 213 | Grants a page's pointer lock request so games can use the mouse as a camera. | Pages & engine | To do | P3: check on WebKitGTK |
| PopupGesture.swift | 236 | Lets one new window open only for a recent real click or key. | Pages & engine | To do | P2: popups simply refused (set_javascript_can_open_windows_automatically false) |
| Reader.swift | 622 | Reading mode: the article and nothing around it. | Pages & engine | Replicated | SPEC "reading mode"; shared/reader.js |
| Scrollbars.swift | 47 | Overlay scroll bars that fade when idle. | Pages & engine | To do | P3: not done |
| SessionCookies.swift | 708 | Keeps session cookies across a quit, as Chrome does with restored tabs. | Pages & engine | To do | P1: unverified, check that session sign-ins survive a relaunch |
| SiteStyles.swift | 302 | Your own CSS for a site, as Arc's Boosts. | Pages & engine | To do | P3: only hidden elements |
| Snap.swift | 618 | Capture: a picture of part of the page. | Pages & engine | To do | P3: no capture |
| StatusLine.swift | 163 | Shows where a link goes at the bottom of the page. | Pages & engine | To do | P2: not done |
| Substitutions.swift | 93 | The Mac's text replacements and smart quotes in pages. | Pages & engine | Not replicated (Apple-only) | macOS text substitutions |
| Translate.swift | 1154 | Translates the page on this Mac with Apple's Translation framework. | Pages & engine | Partly | P3: Google's web translator used instead (SPEC); Apple Translation is Apple-only |
| UserScripts.swift | 562 | Your own .js files with a UserScript header run on matching sites. | Pages & engine | To do | P2: not done |
| WheelGlide.swift | 182 | Glides a mouse wheel's notches over a few frames. | Pages & engine | To do | P3: check on WebKitGTK |
| AdWalls.swift | 161 | Lets a few sites' ad-block tests pass so their anti-adblock walls do not appear. | Privacy & security | To do | P3: no wall workarounds in shield.json |
| CaptureChoices.swift | 145 | Stores per-site answers for camera, microphone, location and notifications. | Privacy & security | To do | P1: no site permission prompts or memory |
| CleanLink.swift | 75 | Copy Clean Link: strips tracking parameters from an address. | Privacy & security | To do | P3: not done |
| ClientCertificates.swift | 322 | Lets you pick a keychain identity when a site asks for a client certificate. | Privacy & security | Not replicated (Apple-only) | Keychain identities |
| CustomFilters.swift | 419 | User-added ad-block filter lists. | Privacy & security | To do | P3: only the built-in shield.json list |
| FilterRules.swift | 271 | Builds WebKit content rule lists from the ad-block rules. | Privacy & security | Replicated | shared/shield.json; native.rs, rules.rs |
| Notifications.swift | 503 | Web notifications with a permission card per site. | Privacy & security | To do | P1: no notification permission or delivery |
| PageQuestions.swift | 180 | The site permission question on the page or in a popup window. | Privacy & security | To do | P1: no camera, microphone, location or notification prompts |
| Privacy.swift | 157 | Global Privacy Control header and WebKit's intelligent tracking prevention. | Privacy & security | To do | P2: not done |
| Proxy.swift | 395 | An HTTP CONNECT or SOCKS5 proxy for everything Search fetches. | Privacy & security | To do | P3: not done |
| Shield.swift | 335 | The ad blocker, per-site pause, built-in list as rule lists. | Privacy & security | Replicated | SPEC "Ad blocker"; shared/shield.json; shield, shield_paused |
| ShieldSettings.swift | 119 | Settings card for the blocker: site list and custom lists. | Privacy & security | Partly | P3: on/off and paused sites done; no custom lists |
| SiteLocation.swift | 228 | Gives a page that you let ask the Mac's position. | Privacy & security | To do | P2: no location answer |
| SoundCloudAds.swift | 47 | Blocks SoundCloud's audio-ad request. | Privacy & security | To do | P3: not in shield.json |
| YouTubeAds.swift | 701 | Strips YouTube's ads out of the player's own data. | Privacy & security | Partly | P2: shield.json blocks some YouTube ad addresses; player-data stripping missing |
| Crx.swift | 307 | Fetches a Chrome Web Store CRX3, checks its signature and unpacks it. | Extensions | Replicated | SPEC Chrome extensions; ext.rs, ext.v |
| ExtensionCapture.swift | 498 | Screen and camera recording for extensions like Loom. | Extensions | To do | P3: desktopCapture not carried |
| ExtensionDevtools.swift | 635 | chrome.devtools panels for extensions. | Extensions | To do | P3: SPEC "Not carried" |
| ExtensionExternal.swift | 186 | Lets a website message an extension that lists it in externally_connectable. | Extensions | To do | P3: not done |
| ExtensionFetch.swift | 953 | Sends an extension's cross-site fetch with SameSite=Lax cookies (WebKit workaround). | Extensions | Not replicated (Apple-only) | WKWebExtension workaround |
| ExtensionFiles.swift | 42 | Replaces an extension folder without removing the installed copy first. | Extensions | Partly | P3: ext.rs copies in; no atomic swap seen |
| ExtensionNative.swift | 585 | Chrome native messaging to apps on this machine. | Extensions | To do | P3: SPEC "Not carried" |
| ExtensionOffscreen.swift | 285 | Offscreen documents owned by an extension. | Extensions | Partly | P3: SPEC stubs offscreen |
| ExtensionOptionalGrants.swift | 146 | Keeps permissions an extension asked for later, as Chrome does. | Extensions | Partly | P3: SPEC grants everything |
| ExtensionPageScript.swift | 311 | Runs an extension's script in a page whose CSP refused it. | Extensions | Partly | P3: script worlds in ext.rs avoid the CSP problem on Linux |
| ExtensionPopup.swift | 547 | An extension's popup in a card of the browser's own. | Extensions | Replicated | SPEC "UI": popup card 800x600, Esc/x closes |
| ExtensionRedirectPolicy.swift | 127 | Limits a website's redirect to extension pages the manifest exposes. | Extensions | To do | P3: declarativeNetRequest not applied |
| ExtensionReturnNavigation.swift | 106 | Tracks where an extension return navigation came from during a redirect. | Extensions | To do | P3: not done |
| Extensions.swift | 3290 | Chrome extensions on Apple's WKWebExtension: install, load, tabs, permissions. | Extensions | Partly | P2: own runtime in ext.rs/ext.v; jnanadvara still in progress, limits per SPEC |
| ExtensionSandbox.swift | 123 | Serves manifest "sandbox" pages apart from the extension's origin. | Extensions | To do | P3: not done |
| ExtensionShims.swift | 7985 | The Chrome APIs WebKit lacks (bookmarks, history, downloads, side panel, etc.) filled in. | Extensions | Partly | P2: ext.js carries runtime, storage, tabs, scripting; cookies, downloads, history, bookmarks, webRequest, DNR, contextMenus not carried |
| ExtensionSiteAccess.swift | 337 | Per-extension "Runs on" site access. | Extensions | To do | P3: not done |
| ExtensionSocket.swift | 187 | WebSocket relay for an extension service worker (WebKit main-thread deadlock). | Extensions | Not replicated (Apple-only) | WKWebExtension workaround |
| ExtensionsUI.swift | 549 | Settings page: installed extensions, store link or folder install. | Extensions | Partly | P3: install, list, pin done; no Runs on, no Safari apps |
| ExtensionWatch.swift | 313 | Tab-group and idle events for extensions. | Extensions | To do | P3: not done |
| ExtensionWorkerRecovery.swift | 197 | Recovers an extension's native background worker and its port subscriptions. | Extensions | Not replicated (Apple-only) | WKWebExtension internals |
| RecordingIndicator.swift | 249 | A pill saying an extension is recording the screen or camera. | Extensions | To do | P3: no extension capture |
| SafariApps.swift | 206 | Lists Safari web extensions inside Mac apps. | Extensions | Not replicated (Apple-only) | Safari/Mac apps |
| SidePanel.swift | 973 | A side panel beside the page for extensions. | Extensions | Partly | P3: SPEC stubs sidePanel |
| StoreRelay.swift | 193 | Makes the Chrome Web Store show "Add to Chrome" for this browser. | Extensions | To do | P3: install is by link or id |
| Accounts.swift | 330 | Lists the saved accounts under a focused sign-in box; a click fills the form. | Passwords & forms | Replicated | forms.js, vault.rs/vault.v; the Mac's passkey rows are Apple-only |
| AppleKeeper.swift | 710 | Keeps a pairing with Apple Passwords alive across quits and relaunches. | Passwords & forms | Not replicated (Apple-only) | Apple Passwords helper |
| ApplePasswords.swift | 843 | Offers Apple Passwords accounts under the sign-in box by talking to its helper. | Passwords & forms | Not replicated (Apple-only) | Apple Passwords app |
| ApplePasswordsOffer.swift | 114 | Quiet row offering to turn on Apple Passwords under a sign-in box. | Passwords & forms | Not replicated (Apple-only) | Apple Passwords app |
| ApplePasswordsProtocol.swift | 685 | The messages and key arithmetic Apple's Passwords helper speaks. | Passwords & forms | Not replicated (Apple-only) | Apple Passwords app |
| ApplePasswordsSettings.swift | 242 | Settings card to connect, enter the pairing code and disconnect Apple Passwords. | Passwords & forms | Not replicated (Apple-only) | Apple Passwords app |
| Cards.swift | 935 | Saved payment cards and addresses filled into a checkout. | Passwords & forms | To do | P2: not done |
| CardsUI.swift | 265 | The question after a card form and the list with Add, Edit, Remove in Settings. | Passwords & forms | To do | P2: not done |
| Forms.swift | 1418 | Tells the browser about focus, full screen and sign-ins so passwords are offered for saving. | Passwords & forms | Replicated | shared/forms.js; vault; SPEC "Passwords" |
| MeCard.swift | 184 | Fills your own details from the Contacts "My Card". | Passwords & forms | Not replicated (Apple-only) | Contacts app |
| Passkeys.swift | 1432 | Passkeys and security keys through macOS AuthenticationServices. | Passwords & forms | Not replicated (Apple-only) | AuthenticationServices passkeys |
| Passwords.swift | 296 | The passwords panel, shown only after proving who you are. | Passwords & forms | Partly | P3: Ctrl+Alt+L panel and OS store done; no Touch ID style re-check |
| SecureInput.swift | 93 | Stops macOS Secure Event Input from sticking after a password field. | Passwords & forms | Not replicated (Apple-only) | macOS Secure Event Input |
| Vault.swift | 578 | Passwords kept in the OS's store keyed by site and account. | Passwords & forms | Replicated | vault.rs (keyring), vault.v (libsecret); SPEC "Passwords" |
| Bookmarks.swift | 1927 | Bookmarks with folders, shown as the app's own list you can drag into and right-click. | Bookmarks & history & import | Partly | P1: bookmarks.json and a panel exist; folder management, drag and right-click menus missing |
| BookmarksBar.swift | 535 | The bookmarks bar above the page, with folders and a drop target. | Bookmarks & history & import | To do | P2: no bar |
| BookmarksExport.swift | 59 | File > Export Bookmarks as a Netscape HTML page. | Bookmarks & history & import | To do | P2: no export |
| BookmarksFile.swift | 227 | Reads and writes the Netscape bookmarks HTML every browser exports. | Bookmarks & history & import | To do | P2: no HTML import or export |
| History.swift | 964 | The history file, its suggestions and frecency. | Bookmarks & history & import | Replicated | history.json; SPEC "Suggestions"; panels |
| HomeGrid.swift | 63 | A blank tab's grid of the Home bookmark folder's sites. | Bookmarks & history & import | Replicated | SPEC Home tiles (tiles) |
| HomeTiles.swift | 968 | Site tiles on a new tab with +, remove and reorder. | Bookmarks & history & import | Replicated | SPEC Home tiles; add_tile, move_tile in browser.rs |
| Import.swift | 1653 | Reads another browser's bookmarks, history, passwords and cookies on this machine. | Bookmarks & history & import | Partly | P1: bookmarks only (chrome_bookmarks in store.rs); history, passwords missing |
| ImportArc.swift | 358 | Reads Arc's sidebar spaces, pins and favourites. | Bookmarks & history & import | To do | P2: only Arc's Chromium bookmarks are read |
| ImportFile.swift | 403 | Brings in what another browser exported to a file. | Bookmarks & history & import | To do | P2: not done |
| ImportGeckoTabs.swift | 99 | Reads a Firefox or Zen session's open tabs and groups. | Bookmarks & history & import | To do | P3: not done |
| ImportPanel.swift | 684 | The sheet to choose a browser, profile and what to bring over. | Bookmarks & history & import | Partly | P2: bookmarks from Chrome, Chromium, Brave, Edge, Vivaldi, Arc; no history, passwords, tabs or Firefox |
| ImportRecord.swift | 60 | Remembers what was brought from each browser so Replace can undo it. | Bookmarks & history & import | To do | P3: not done |
| ImportSession.swift | 351 | Reads a Chromium browser's open tabs and groups from its Session file. | Bookmarks & history & import | To do | P3: not done |
| ImportSidebars.swift | 648 | Reads the spaces of three more Arc-like browsers. | Bookmarks & history & import | To do | P3: not done |
| ImportWebKit.swift | 328 | Reads Orion's and other WebKit browsers' bookmarks and history. | Bookmarks & history & import | To do | P3: not done |
| ImportZen.swift | 463 | Reads Zen's spaces, pins and folders. | Bookmarks & history & import | To do | P3: not done |
| Loot.swift | 129 | The memory of what was downloaded, one click from the file manager. | Bookmarks & history & import | Replicated | downloads.json; downloads panel |
| Recall.swift | 717 | The history and bookmarks panels with removal of a line. | Bookmarks & history & import | Replicated | SPEC cards; panels in view.rs, panels.v |
| BrowserPinFolders.swift | 261 | Folders among the pinned rows as the column and menus use them. | Spaces & groups | To do | P2: no pin folders |
| FolderPeek.swift | 266 | Hover look into a folded pin folder. | Spaces & groups | To do | P3: no pin folders |
| LiveFolders.swift | 393 | A pin folder filled from an RSS or Atom feed. | Spaces & groups | To do | P3: no pin folders |
| MovePicked.swift | 169 | Moves several picked tabs into a folder or group together. | Spaces & groups | To do | P2: no multi-select |
| OneWindow.swift | 472 | All profiles' spaces in one window. | Spaces & groups | To do | P3: no profiles |
| PinFolders.swift | 490 | Folders among the pinned rows, as in Arc. | Spaces & groups | To do | P2: no pin folders |
| PinFolderViews.swift | 286 | A pin folder's heading row and its menu. | Spaces & groups | To do | P2: no pin folders |
| PinIconHome.swift | 113 | Clicking a pin's icon takes it back to its home page. | Spaces & groups | To do | P3: not done |
| Profiles.swift | 460 | Whole separate browsers in one app: own cookies, history and bookmarks. | Spaces & groups | To do | P2: one profile only |
| SpaceGradient.swift | 923 | A space's gradient colours and look picker. | Spaces & groups | To do | P3: spaces have no colour or gradient |
| SpaceRoutes.swift | 277 | Opens links to chosen sites in a chosen space. | Spaces & groups | To do | P3: not done |
| Spaces.swift | 1678 | Spaces: separate tab sets in one window, each with its own sign-ins. | Spaces & groups | Partly | P2: names, tabs, Alt+1-9 done; separate cookies, colours, icons, per-space downloads missing |
| SpacesExport.swift | 383 | Saves every space to a bookmarks page or a file. | Spaces & groups | To do | P3: not done |
| SpacesSpread.swift | 1339 | Shows every space's column side by side. | Spaces & groups | To do | P3: not done |
| SpaceSwipe.swift | 1183 | Two-finger swipes and mouse wheel to page between spaces. | Spaces & groups | To do | P3: only Alt+1-9 |
| SpaceWheel.swift | 183 | Reads a mouse wheel's notches as steps between spaces. | Spaces & groups | To do | P3: not done |
| TabGroup.swift | 34 | A named section of ordinary tabs in a space. | Spaces & groups | Replicated | session.json groups; groups.v |
| TabGroups.swift | 413 | Group layout: headings, drops and frames. | Spaces & groups | Replicated | SPEC "Groups"; groups.v, browser.rs |
| Prefs.swift | 2464 | Every setting in one observable place. | Settings & prefs | Partly | P2: settings.json carries the SPEC's fields; many Search prefs missing |
| Settings.swift | 2333 | Settings: sections down the left, cards of rows on the right. | Settings & prefs | Partly | P2: panel exists with SPEC's fields; most sections and the ⌘F search missing |
| SettingsIndex.swift | 1561 | The list of every setting, used for the "find a setting" field. | Settings & prefs | To do | P2: no settings search |
| Shortcuts.swift | 731 | Stores the keys you changed on top of the menu defaults. | Settings & prefs | To do | P2: keys fixed |
| ShortcutsPage.swift | 263 | Settings page listing every command with its key, rebindable. | Settings & prefs | To do | P2: keys fixed |
| ThemesPage.swift | 320 | The Themes page: families, presets, tuning. | Settings & prefs | To do | P3: only light/dark/system, background, glass |
| Float.swift | 1883 | Keeps a video playing in a small always-on-top window. | Media | Replicated | SPEC "float video" (Ctrl+Shift+P); native.rs, page.v |
| LiveRate.swift | 62 | Stops live video from jumping by smoothing its speed nudges. | Media | To do | P3: check on WebKitGTK |
| MediaKeys.swift | 233 | Gives the media keys back once a tab pauses. | Media | To do | P3: not done |
| MeetPiP.swift | 579 | Google Meet's own small window as Chrome shows it. | Media | To do | P3: not done |
| NativePiP.swift | 165 | The floating video as the OS's own picture in picture. | Media | Replicated | SPEC "float video": macOS and Windows PiP, Linux own window |
| Player.swift | 206 | Shows what plays in another tab at the column's foot with pause and a click to go there. | Media | To do | P2: no now-playing row |
| VideoKeys.swift | 42 | Space and arrows on a video's own controls. | Media | To do | P3: not done |
| AgentBanner.swift | 365 | Window banner and tab dot showing a coding agent's question and activity. | AI & agent | To do | P3: SPEC lists agent sockets as not replicated |
| AgentControl.swift | 1984 | Lets a coding agent (Claude Code, Codex) drive the open window over a local socket once allowed. | AI & agent | To do | P3: SPEC lists agent sockets as not replicated |
| AgentTrust.swift | 465 | Remembers an agent by its code signature so "Always allow" is not asked again. | AI & agent | To do | P3: SPEC lists agent sockets as not replicated |
| AI.swift | 187 | The AI add-on's switch, providers and settings. | AI & agent | To do | P2: no AI add-on |
| AIAssist.swift | 616 | Summarize Page and Ask About This Page panel with the model's plain-text answer. | AI & agent | To do | P2: no AI add-on (remote providers could be done) |
| AIClient.swift | 318 | Isolated HTTP session that talks only to the chosen AI provider. | AI & agent | To do | P2: no AI add-on |
| AIEngine.swift | 588 | Downloads and runs a local model engine so AI runs on this Mac. | AI & agent | Not replicated (Apple-only) | On-device AI (SPEC: not replicated) |
| AIPage.swift | 371 | Extracts the visible page text and frames it for the model. | AI & agent | To do | P2: no AI add-on |
| AISignIn.swift | 99 | Sign in to OpenRouter by OAuth with PKCE and trade the code for a key. | AI & agent | To do | P3: no AI add-on |
| Bench.swift | 8259 | A Unix-socket driver letting a script operate the open browser without taking the window. | AI & agent | To do | P3: SPEC lists bench sockets as not replicated |
| PageHands.swift | 757 | Scripts and real clicks an agent or the bench uses to work a page. | AI & agent | To do | P3: bench and agent not ported |
| PageOutline.swift | 666 | The page as an outline for an agent's tools. | AI & agent | To do | P3: agent not ported |
| Handoff.swift | 82 | Offers the page in front to iPhone, iPad and other Macs. | Sync & Apple services | Not replicated (Apple-only) | Handoff |
| ICloudStandIn.swift | 78 | iCloud played by a folder for the two-Mac test. | Sync & Apple services | Not replicated (Apple-only) | iCloud |
| ICloudSync.swift | 1912 | Syncs tabs, pins, spaces, bookmarks and settings through iCloud. | Sync & Apple services | Not replicated (Apple-only) | iCloud |
| Sync.swift | 479 | Syncs Macs through a folder you choose. | Sync & Apple services | To do | P3: not done (could use any synced folder) |
| SyncDefault.swift | 60 | Turns iCloud sync and Handoff on for a new install. | Sync & Apple services | Not replicated (Apple-only) | iCloud, Handoff |
| SyncMerge.swift | 497 | The plain merge rules for syncing items by stamp. | Sync & Apple services | To do | P3: no sync at all (folder sync is cross-platform) |
| BenchSeams.swift | 91 | Test-only hooks that fake full screen, hidden or minimised for the bench. | Infrastructure | To do | P3: bench not ported |
| DateOrder.swift | 21 | Swift workaround for macOS 27.2 SDK Date comparison operators. | Infrastructure | Not replicated (Apple-only) | Swift/SDK only, no equivalent needed |
| Design.swift | 988 | The colour pairs and sizes of the look, light and dark. | Infrastructure | Replicated | SPEC "Look"; Pal in view.rs, shared/light.css, dark.css |
| FoldFrames.swift | 350 | Bench probe timing the fold slide frame by frame. | Infrastructure | To do | P3: bench not ported |
| Links.swift | 733 | Takes http and https links from other apps and opens them as tabs. | Infrastructure | Partly | P1: no default-browser registration or hand-off to a running instance; command-line URLs work (main.rs, main.v) |
| LoadTurns.swift | 137 | Loads background pages a few at a time. | Infrastructure | To do | P3: not done |
| PaceFrames.swift | 162 | Bench probe timing space swipes frame by frame. | Infrastructure | To do | P3: bench not ported |
| PerfLog.swift | 77 | Test-only main-thread timing log. | Infrastructure | To do | P3: bench tool |
| Registrable.swift | 25 | Finds a host's registrable domain from the public suffix list. | Infrastructure | To do | P3: not done |
| Relaunch.swift | 58 | Relaunches the app after an update using macOS open. | Infrastructure | Not replicated (Apple-only) | macOS bundle relaunch |
| ScrollFrames.swift | 324 | Bench probe timing scroll frames. | Infrastructure | To do | P3: bench not ported |
| Store.swift | 661 | Where everything is kept and the test-run isolation. | Infrastructure | Replicated | SPEC "Files"; store.rs, store.v, SEARCH_HOME |
| Stuck.swift | 80 | Winds down a WKWebView page process that kept running. | Infrastructure | Not replicated (Apple-only) | WKWebView process |
| Trim.swift | 61 | Hands compiled-rule memory back to macOS. | Infrastructure | Not replicated (Apple-only) | macOS memory |
| UpdateNotice.swift | 224 | "Update ready" card with Restart. | Infrastructure | To do | P3: SPEC says signed self-update not replicated |
| Updater.swift | 671 | Checks a signed feed, fetches and stages a newer build. | Infrastructure | To do | P3: SPEC says signed self-update not replicated |
| WebProcess.swift | 31 | Reads the memory of a WKWebView's web process. | Infrastructure | Not replicated (Apple-only) | WKWebView |
| About.swift | 92 | The About window with icon, name, version and a What's New button. | Other | To do | P3: no About window |
| EmailTypo.swift | 100 | Suggests a fix for a typo in the news-by-email address. | Other | To do | P3: only for the newsletter box |
| IPhoneAsk.swift | 235 | Waitlist offers for the iPhone beta. | Other | Not replicated (Apple-only) | iPhone app |
| OptIn.swift | 528 | News by email and iPhone beta opt-in forms. | Other | To do | P3: project marketing, probably skip |
| Webmail.swift | 265 | Opens mailto: links in a chosen webmail's compose page. | Other | To do | P3: not done |
| Welcome.swift | 603 | The first-run pages. | Other | To do | P3: not done |
| WhatsNew.swift | 1349 | The card after an update and the What's New settings page. | Other | To do | P3: not done |

## To do, P1 first

Partly and To do rows, by priority, then area, then file. Lines are the Swift file size.

### P1 (8 files)

- **Windows.swift** (Window & tabs, 1132 lines, To do): one window only
- **SessionCookies.swift** (Pages & engine, 708 lines, To do): unverified, check that session sign-ins survive a relaunch
- **CaptureChoices.swift** (Privacy & security, 145 lines, To do): no site permission prompts or memory
- **Notifications.swift** (Privacy & security, 503 lines, To do): no notification permission or delivery
- **PageQuestions.swift** (Privacy & security, 180 lines, To do): no camera, microphone, location or notification prompts
- **Bookmarks.swift** (Bookmarks & history & import, 1927 lines, Partly): bookmarks.json and a panel exist; folder management, drag and right-click menus missing
- **Import.swift** (Bookmarks & history & import, 1653 lines, Partly): bookmarks only (chrome_bookmarks in store.rs); history, passwords missing
- **Links.swift** (Infrastructure, 733 lines, Partly): no default-browser registration or hand-off to a running instance; command-line URLs work (main.rs, main.v)

### P2 (53 files)

- **Archive.swift** (Window & tabs, 330 lines, To do): no archive list
- **Browser.swift** (Window & tabs, 12422 lines, Partly): core in browser.rs/app.v; one window only, many Search states missing (see rows)
- **Closing.swift** (Window & tabs, 111 lines, To do): only sleeping, no auto-close
- **ColumnMenu.swift** (Window & tabs, 70 lines, To do): only tab and group menus
- **KeyLayout.swift** (Window & tabs, 129 lines, To do): check GTK/GPUI key handling
- **Little.swift** (Window & tabs, 1000 lines, To do): no small window
- **TabSwitcher.swift** (Window & tabs, 734 lines, Partly): Ctrl+K list only; no picture switcher
- **AddressCommands.swift** (Field & address, 203 lines, To do): no command words in the field
- **AddressLine.swift** (Field & address, 180 lines, To do): field appears only on Ctrl+L
- **AtRest.swift** (Field & address, 341 lines, To do): no address at rest on the live tab
- **AtRestLine.swift** (Field & address, 162 lines, To do): no address at rest on the live tab
- **EngineSuggest.swift** (Field & address, 229 lines, To do): only local suggestions
- **Fuzzy.swift** (Field & address, 114 lines, To do): suggestions need every word
- **SiteCard.swift** (Field & address, 1020 lines, Partly): site switches (Ctrl+L) done; connection, print, sound missing
- **SiteSearch.swift** (Field & address, 398 lines, To do): only keywords
- **Toolbar.swift** (Field & address, 101 lines, To do): layouts are side or top strip only
- **BlockedPopups.swift** (Pages & engine, 249 lines, To do): popups blocked silently
- **Dialogs.swift** (Pages & engine, 572 lines, Partly): only toolkit defaults, no card-style answers or auth prompt
- **DuskColours.swift** (Pages & engine, 833 lines, Partly): inversion only, not colour-true twins
- **HTTPAuthentication.swift** (Pages & engine, 100 lines, To do): no auth prompt
- **ImageMenu.swift** (Pages & engine, 419 lines, To do): only WebKit's default menu
- **PopupGesture.swift** (Pages & engine, 236 lines, To do): popups simply refused (set_javascript_can_open_windows_automatically false)
- **StatusLine.swift** (Pages & engine, 163 lines, To do): not done
- **UserScripts.swift** (Pages & engine, 562 lines, To do): not done
- **Privacy.swift** (Privacy & security, 157 lines, To do): not done
- **SiteLocation.swift** (Privacy & security, 228 lines, To do): no location answer
- **YouTubeAds.swift** (Privacy & security, 701 lines, Partly): shield.json blocks some YouTube ad addresses; player-data stripping missing
- **Extensions.swift** (Extensions, 3290 lines, Partly): own runtime in ext.rs/ext.v; jnanadvara still in progress, limits per SPEC
- **ExtensionShims.swift** (Extensions, 7985 lines, Partly): ext.js carries runtime, storage, tabs, scripting; cookies, downloads, history, bookmarks, webRequest, DNR, contextMenus not carried
- **Cards.swift** (Passwords & forms, 935 lines, To do): not done
- **CardsUI.swift** (Passwords & forms, 265 lines, To do): not done
- **BookmarksBar.swift** (Bookmarks & history & import, 535 lines, To do): no bar
- **BookmarksExport.swift** (Bookmarks & history & import, 59 lines, To do): no export
- **BookmarksFile.swift** (Bookmarks & history & import, 227 lines, To do): no HTML import or export
- **ImportArc.swift** (Bookmarks & history & import, 358 lines, To do): only Arc's Chromium bookmarks are read
- **ImportFile.swift** (Bookmarks & history & import, 403 lines, To do): not done
- **ImportPanel.swift** (Bookmarks & history & import, 684 lines, Partly): bookmarks from Chrome, Chromium, Brave, Edge, Vivaldi, Arc; no history, passwords, tabs or Firefox
- **BrowserPinFolders.swift** (Spaces & groups, 261 lines, To do): no pin folders
- **MovePicked.swift** (Spaces & groups, 169 lines, To do): no multi-select
- **PinFolders.swift** (Spaces & groups, 490 lines, To do): no pin folders
- **PinFolderViews.swift** (Spaces & groups, 286 lines, To do): no pin folders
- **Profiles.swift** (Spaces & groups, 460 lines, To do): one profile only
- **Spaces.swift** (Spaces & groups, 1678 lines, Partly): names, tabs, Alt+1-9 done; separate cookies, colours, icons, per-space downloads missing
- **Prefs.swift** (Settings & prefs, 2464 lines, Partly): settings.json carries the SPEC's fields; many Search prefs missing
- **Settings.swift** (Settings & prefs, 2333 lines, Partly): panel exists with SPEC's fields; most sections and the ⌘F search missing
- **SettingsIndex.swift** (Settings & prefs, 1561 lines, To do): no settings search
- **Shortcuts.swift** (Settings & prefs, 731 lines, To do): keys fixed
- **ShortcutsPage.swift** (Settings & prefs, 263 lines, To do): keys fixed
- **Player.swift** (Media, 206 lines, To do): no now-playing row
- **AI.swift** (AI & agent, 187 lines, To do): no AI add-on
- **AIAssist.swift** (AI & agent, 616 lines, To do): no AI add-on (remote providers could be done)
- **AIClient.swift** (AI & agent, 318 lines, To do): no AI add-on
- **AIPage.swift** (AI & agent, 371 lines, To do): no AI add-on

### P3 (113 files)

- **App.swift** (Window & tabs, 2805 lines, Partly): Mac menu bar and app-level commands have no equivalent; window, keys and look are in view.rs/app.v
- **DownloadFlight.swift** (Window & tabs, 232 lines, To do): not done
- **DownloadsFloat.swift** (Window & tabs, 317 lines, To do): panel only
- **IconBackdrop.swift** (Window & tabs, 266 lines, To do): not done
- **InternalPages.swift** (Window & tabs, 183 lines, Partly): replicas show them as cards, not tabs
- **MergeHint.swift** (Window & tabs, 85 lines, To do): not done
- **PinPreview.swift** (Window & tabs, 247 lines, To do): not done
- **SideIcons.swift** (Window & tabs, 401 lines, To do): not done
- **SplitControls.swift** (Window & tabs, 38 lines, To do): not done
- **Swipe.swift** (Window & tabs, 242 lines, To do): not done
- **TabJumps.swift** (Window & tabs, 36 lines, To do): not done
- **TabLift.swift** (Window & tabs, 114 lines, To do): drag stays inside the window
- **TabMemory.swift** (Window & tabs, 61 lines, To do): not done
- **TabShortcutHint.swift** (Window & tabs, 28 lines, To do): not done
- **Twins.swift** (Window & tabs, 485 lines, To do): single window
- **UnreadBadge.swift** (Window & tabs, 90 lines, To do): not done
- **WindowTitle.swift** (Window & tabs, 80 lines, To do): not done
- **HotKey.swift** (Field & address, 100 lines, To do): global hot key not done
- **Launcher.swift** (Field & address, 893 lines, To do): no global launcher
- **LinkChooser.swift** (Field & address, 116 lines, To do): not done
- **LinkChooserPanel.swift** (Field & address, 418 lines, To do): not done
- **TabOffers.swift** (Field & address, 146 lines, To do): not done
- **AutoScroll.swift** (Pages & engine, 107 lines, To do): not done
- **CaptivePortal.swift** (Pages & engine, 398 lines, To do): not done
- **CaptivePortalBar.swift** (Pages & engine, 48 lines, To do): not done
- **CompositionReturn.swift** (Pages & engine, 38 lines, To do): check on WebKitGTK
- **DataPages.swift** (Pages & engine, 267 lines, To do): not done
- **DevMode.swift** (Pages & engine, 185 lines, To do): only the Inspector key
- **DevToolsPackages.swift** (Pages & engine, 990 lines, To do): not done
- **DNSRetry.swift** (Pages & engine, 234 lines, To do): not done
- **FrameZoom.swift** (Pages & engine, 38 lines, To do): check on WebKitGTK
- **FullScreenEscape.swift** (Pages & engine, 422 lines, To do): not done
- **GoToSelection.swift** (Pages & engine, 177 lines, To do): not done
- **ImageBackdrop.swift** (Pages & engine, 24 lines, To do): not done
- **KeptScroll.swift** (Pages & engine, 36 lines, To do): not done
- **LocalText.swift** (Pages & engine, 23 lines, To do): not done
- **Markdown.swift** (Pages & engine, 1074 lines, To do): not done
- **PageDrafts.swift** (Pages & engine, 73 lines, To do): not done
- **PointerLock.swift** (Pages & engine, 213 lines, To do): check on WebKitGTK
- **Scrollbars.swift** (Pages & engine, 47 lines, To do): not done
- **SiteStyles.swift** (Pages & engine, 302 lines, To do): only hidden elements
- **Snap.swift** (Pages & engine, 618 lines, To do): no capture
- **Translate.swift** (Pages & engine, 1154 lines, Partly): Google's web translator used instead (SPEC); Apple Translation is Apple-only
- **WheelGlide.swift** (Pages & engine, 182 lines, To do): check on WebKitGTK
- **AdWalls.swift** (Privacy & security, 161 lines, To do): no wall workarounds in shield.json
- **CleanLink.swift** (Privacy & security, 75 lines, To do): not done
- **CustomFilters.swift** (Privacy & security, 419 lines, To do): only the built-in shield.json list
- **Proxy.swift** (Privacy & security, 395 lines, To do): not done
- **ShieldSettings.swift** (Privacy & security, 119 lines, Partly): on/off and paused sites done; no custom lists
- **SoundCloudAds.swift** (Privacy & security, 47 lines, To do): not in shield.json
- **ExtensionCapture.swift** (Extensions, 498 lines, To do): desktopCapture not carried
- **ExtensionDevtools.swift** (Extensions, 635 lines, To do): SPEC "Not carried"
- **ExtensionExternal.swift** (Extensions, 186 lines, To do): not done
- **ExtensionFiles.swift** (Extensions, 42 lines, Partly): ext.rs copies in; no atomic swap seen
- **ExtensionNative.swift** (Extensions, 585 lines, To do): SPEC "Not carried"
- **ExtensionOffscreen.swift** (Extensions, 285 lines, Partly): SPEC stubs offscreen
- **ExtensionOptionalGrants.swift** (Extensions, 146 lines, Partly): SPEC grants everything
- **ExtensionPageScript.swift** (Extensions, 311 lines, Partly): script worlds in ext.rs avoid the CSP problem on Linux
- **ExtensionRedirectPolicy.swift** (Extensions, 127 lines, To do): declarativeNetRequest not applied
- **ExtensionReturnNavigation.swift** (Extensions, 106 lines, To do): not done
- **ExtensionSandbox.swift** (Extensions, 123 lines, To do): not done
- **ExtensionSiteAccess.swift** (Extensions, 337 lines, To do): not done
- **ExtensionsUI.swift** (Extensions, 549 lines, Partly): install, list, pin done; no Runs on, no Safari apps
- **ExtensionWatch.swift** (Extensions, 313 lines, To do): not done
- **RecordingIndicator.swift** (Extensions, 249 lines, To do): no extension capture
- **SidePanel.swift** (Extensions, 973 lines, Partly): SPEC stubs sidePanel
- **StoreRelay.swift** (Extensions, 193 lines, To do): install is by link or id
- **Passwords.swift** (Passwords & forms, 296 lines, Partly): Ctrl+Alt+L panel and OS store done; no Touch ID style re-check
- **ImportGeckoTabs.swift** (Bookmarks & history & import, 99 lines, To do): not done
- **ImportRecord.swift** (Bookmarks & history & import, 60 lines, To do): not done
- **ImportSession.swift** (Bookmarks & history & import, 351 lines, To do): not done
- **ImportSidebars.swift** (Bookmarks & history & import, 648 lines, To do): not done
- **ImportWebKit.swift** (Bookmarks & history & import, 328 lines, To do): not done
- **ImportZen.swift** (Bookmarks & history & import, 463 lines, To do): not done
- **FolderPeek.swift** (Spaces & groups, 266 lines, To do): no pin folders
- **LiveFolders.swift** (Spaces & groups, 393 lines, To do): no pin folders
- **OneWindow.swift** (Spaces & groups, 472 lines, To do): no profiles
- **PinIconHome.swift** (Spaces & groups, 113 lines, To do): not done
- **SpaceGradient.swift** (Spaces & groups, 923 lines, To do): spaces have no colour or gradient
- **SpaceRoutes.swift** (Spaces & groups, 277 lines, To do): not done
- **SpacesExport.swift** (Spaces & groups, 383 lines, To do): not done
- **SpacesSpread.swift** (Spaces & groups, 1339 lines, To do): not done
- **SpaceSwipe.swift** (Spaces & groups, 1183 lines, To do): only Alt+1-9
- **SpaceWheel.swift** (Spaces & groups, 183 lines, To do): not done
- **ThemesPage.swift** (Settings & prefs, 320 lines, To do): only light/dark/system, background, glass
- **LiveRate.swift** (Media, 62 lines, To do): check on WebKitGTK
- **MediaKeys.swift** (Media, 233 lines, To do): not done
- **MeetPiP.swift** (Media, 579 lines, To do): not done
- **VideoKeys.swift** (Media, 42 lines, To do): not done
- **AgentBanner.swift** (AI & agent, 365 lines, To do): SPEC lists agent sockets as not replicated
- **AgentControl.swift** (AI & agent, 1984 lines, To do): SPEC lists agent sockets as not replicated
- **AgentTrust.swift** (AI & agent, 465 lines, To do): SPEC lists agent sockets as not replicated
- **AISignIn.swift** (AI & agent, 99 lines, To do): no AI add-on
- **Bench.swift** (AI & agent, 8259 lines, To do): SPEC lists bench sockets as not replicated
- **PageHands.swift** (AI & agent, 757 lines, To do): bench and agent not ported
- **PageOutline.swift** (AI & agent, 666 lines, To do): agent not ported
- **Sync.swift** (Sync & Apple services, 479 lines, To do): not done (could use any synced folder)
- **SyncMerge.swift** (Sync & Apple services, 497 lines, To do): no sync at all (folder sync is cross-platform)
- **BenchSeams.swift** (Infrastructure, 91 lines, To do): bench not ported
- **FoldFrames.swift** (Infrastructure, 350 lines, To do): bench not ported
- **LoadTurns.swift** (Infrastructure, 137 lines, To do): not done
- **PaceFrames.swift** (Infrastructure, 162 lines, To do): bench not ported
- **PerfLog.swift** (Infrastructure, 77 lines, To do): bench tool
- **Registrable.swift** (Infrastructure, 25 lines, To do): not done
- **ScrollFrames.swift** (Infrastructure, 324 lines, To do): bench not ported
- **UpdateNotice.swift** (Infrastructure, 224 lines, To do): SPEC says signed self-update not replicated
- **Updater.swift** (Infrastructure, 671 lines, To do): SPEC says signed self-update not replicated
- **About.swift** (Other, 92 lines, To do): no About window
- **EmailTypo.swift** (Other, 100 lines, To do): only for the newsletter box
- **OptIn.swift** (Other, 528 lines, To do): project marketing, probably skip
- **Webmail.swift** (Other, 265 lines, To do): not done
- **Welcome.swift** (Other, 603 lines, To do): not done
- **WhatsNew.swift** (Other, 1349 lines, To do): not done
