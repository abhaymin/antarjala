# Antarjāla on Android and iPhone

Status: approved 14 December 2026, with seven changes approved later that day. Built so far: a one-screen proof for each phone; on the iPhone also tabs, the menu, bookmarks, history, downloads and Settings (round 4 in `mac-phones/REPORT.md`).

## Why

The plan of 5 December puts Antarjāla on five systems: Linux, Windows, macOS, Android and iOS. The rule of 6 December is that pages run on WebKit everywhere, never Chromium or Gecko. On 14 December the user accepted an Android download of about 95 MB to keep that rule.

## Goals

- One app per phone that feels like Antarjāla: the same names, colours, icons, 24 languages and address rules.
- Ad blocking and dark pages work from the first release, from the same files the desktop uses.
- Each release runs the shared self-test scripts, as the desktop does.

## Not in the first release

- Chrome extensions, sync and link peek. Extensions need `src/ext.rs` separated from the desktop window first; that is its own design.
- Split view, developer tools, spaces and the agent connector. They stay on the desktop.
- Jñānadvāra on phones. It stays a desktop browser.
- Tablet layouts. The phone layout runs on a tablet, only larger.

It would be a failure if the app fell back to Android's built-in Chromium view, lost open tabs when the system closes it, or sent browsing data anywhere.

## Constraints

- Android: version 12 or later, 64-bit processors only. WPE Android supports nothing older.
- iPhone: iOS 17 or later (our call). Building needs the Mac. Installing on a phone needs an Apple account, and the App Store needs the paid developer programme.
- Backgrounds and icons are pastel or noir, never purple.
- No comments, issues or pull requests on WPE Android or any other outside project. Our changes stay in this repository.
- WPE Android is LGPL 2.1. We ship it as its own library files and publish the source of our changes with each release.

## Approaches

1. **Native screens over a shared Rust core (chosen).** Kotlin on Android and Swift on iPhone draw the screens; Rust decides addresses, suggestions, storage and languages. Two sets of screens to write, but each feels right on its phone.
2. **Draw the screens in Rust with GPUI.** One set of screens, but GPUI has no window or touch keyboard for either phone, so we would have to write both.
3. **Android's built-in web view.** A download of a few MB, but it is Chromium. The user ruled it out.

## Order

Android first. This machine can run Android's emulator once it is installed, so most steps can be tested here; iPhone can only be built and tested on the Mac, after a push. This reverses the advice given on 14 December, which was made before we knew that WPE Android's engine comes ready-built.

The first Android release is for the user's own phone, installed as a file. A Play Store listing follows once the conditions under Risks are met; from then on the store delivers updates. The app makes no update checks of its own.

## What the person sees

```
 ┌────────────────────────┐   ┌────────────────────────┐
 │                        │   │ Tabs                   │
 │                        │   │ ┌────────┐ ┌────────┐  │
 │       the page         │   │ │ page   │ │ page   │  │
 │                        │   │ │ picture│ │ picture│  │
 │                        │   │ └ Title ×┘ └ Title ×┘  │
 │                        │   │ ┌────────┐             │
 │                        │   │ │        │             │
 ╰────────────────────────╯   │ └ Title ×┘             │
 │ ‹ (⋯  example.com  ) ▢3 │   │ +   Tabs|Private  Done │
 └────────────────────────┘   └────────────────────────┘
```

- **The bar** sits at the bottom, within reach of the thumb: back, the site's name, and the number of open tabs. It shrinks to a strip with the site's name as the page scrolls down and returns on scrolling up; below iOS 26 it does not shrink. It is solid, and Settings can move it to the top.
- **The address**: a tap on the site's name turns it into the full address, selected, with the keyboard up and suggestions above it. This is the desktop rule: name when idle, address when editing. A tap on the page puts the name back.
- **More**: the menu button in the bar, or a long press on the site's name, opens reload, forward, find on page, share, reader, bookmark, bookmarks, history, downloads and Settings. It also has the desktop's two switches for the site in front: Block ads and trackers, and Darken this site.
- **Tabs**: the count opens a grid of page pictures. × or a swipe closes a tab. Private tabs have their own grid, are never saved, and are gone when the app closes.
- **New tab page**: a pastel background and site tiles (the bookmarks in the `Home` folder), with the address field ready.
- **Bookmarks and history** are plain lists with a search field. History can be cleared by day or all at once.
- **Links from other apps** open in a new tab. On Android the app can be made the default browser from the first release. On iPhone that needs Apple's approval, requested once there is a developer account.
- **Settings**: Appearance, Language, Search, Privacy, Passwords and About, using the desktop's wording where it exists.
- Arabic and Urdu are mirrored. Text follows the phone's text size, and touch targets are at least 48 px on Android and 44 pt on iPhone.
- Every button has a name for TalkBack and VoiceOver.

## How it is built

**Core (Rust).** A new crate, `core/`, takes `address.rs`, `rules.rs`, `lang.rs` and `store.rs` out of `src/`; none of them touches the window today. The desktop then uses the crate, with no change in behaviour. The phones call it through one C function that takes and returns JSON: open the data folder, suggest, go, tab changed, setting changed, words for a language. On the phones the system gives the data folder, so the core takes it as a parameter instead of reading `$HOME`. The phones pass their own first-run settings: tiles on, the Wheat background, and dark pages following the phone's theme. The desktop's defaults stay as they are.

**Tabs on the phones** are the same `session.json` as on the desktop, written after each change, so a tab survives the system closing the app. Only the front tab and the two used before it keep a live page; the rest keep their picture and address, and reload when opened.

**Shared files** (`bridge.js`, `page.js`, `reader.js`, `shield.json`, `lang/`) are packed as they are. Page darkening is in `page.js`. The screens' colours are copied from the palette in `src/view.rs`.

**Android (`android/`).** Kotlin and Jetpack Compose over WPE Android, pinned to one commit and one engine version. We build its thin Java and C++ layer ourselves and use its ready-built engine. The current source has custom schemes, downloads, permission questions, find, page pictures and autofill. It has no way to add three things we need:

| Needed | For |
|---|---|
| Scripts that run before the page's own | reader, find, dark pages |
| Messages from a page to the app | everything in `bridge.js` |
| Content rule lists | ad blocking |

WebKit's GLib interface, which the Linux desktop uses for all three, is the one WPE offers too, so our patch connects it to Java: each view already has a user content manager, and the patch adds one method for each row above. The patch lives in `android/wpe.patch`.

**iPhone (`ios/`).** Swift and SwiftUI over `WKWebView`, which has all three. The rule-list code follows `src/native.rs` on macOS.

**Passwords** come from the phone's own autofill service, so Bitwarden, 1Password and the system's keeper work through it. We store none.

**Permissions** (camera, microphone, location) are refused until the person allows them for that site.

## Steps, each ending in something that runs

1. **Core split.** Every desktop suite passes unchanged.
2. **Android proof.** One screen on the emulator that loads a page, blocks an ad, receives a message from the page and turns it dark. It also gives the real download size and memory use. It also answers the two open questions under Risks, page isolation and TalkBack. **We stop and come back to the user if any of the three patched abilities cannot work, or if page processes cannot be isolated.** The download has no upper limit: the user accepted a bigger one for a bundled WebKit.
3. **Android app**: the bar, address, tabs, new tab page, settings, downloads, private tabs, languages.
4. **iPhone proof**, the same screen on the Mac's simulator. Its code is written beside step 2, at the user's request, and stays untested until the Mac runs it.
5. **iPhone app.**

## How it is checked

- The core keeps its unit tests and gains one for each call the phones make.
- The app runs a test script format like the desktop's, with touch steps (`tap`, `swipe`, `type`, `expect`), and takes a picture at each `mark`.
- Android runs on an emulator at Android 12 and at the newest version. WPE Android keeps sessions in memory on emulators by default, because disk caches have crashed there. We turn disk sessions on for the test of staying signed in; if that crashes, the test moves to a real phone. Scrolling, battery use and the camera need a real phone in any case.
- Every screen is looked at in light and dark, in English, Hindi, Tamil and Urdu, and at the largest text size.
- The download size and the memory used by three open pages are recorded for each release.

## Risks

- **Page isolation (Android).** WebKit runs each page in its own process so that a hostile page cannot reach the rest of the app. WPE Android starts those processes without Android's isolation, so they run as the same user as the app and could reach its files, such as cookies and history. Step 2 tries `isolatedProcess` for page processes. We do not release to anyone, the user included, for everyday browsing without it.
- **TalkBack (Android).** WPE Android has no code that describes page content to a screen reader, so TalkBack would read our buttons but not the page. Step 2 finds out what adding it would take. Until then it is a stated limit of the Android app.
- **Security updates.** A bundled engine is only as new as our last release, so each WebKit security release needs a new Android release from us. iPhones get theirs from Apple.
- **Engine version.** WPE Android's last release, 0.3.3 of March 2026, carries WebKit 2.50.6. Its current source uses 2.55.1.1, which is a development version, and the features listed above come from that source. Step 2 starts from the current source; before any public release we move to a stable engine. If no ready-built stable package fits the current source, we build that engine ourselves with the project's own tools, which makes each security update slower to ship.
- **Size.** 95 MB is an estimate. The current engine package alone is 63 MB in a stronger compression than Android uses.
- **Memory.** Each page runs in its own process, and Android closes apps that use too much. The limit of three live pages is a first guess that step 2 measures.
- **App Store review** is Apple's decision.

## What step 2 found (14 December 2026)

Emulators only, Android 12 and 17, no real phone yet.

- **The three patched abilities work**: scripts before the page's own, messages from the page, and the block list. `tools/selftest/phone.test` passes 29 of 29 on both, in light and dark, on the minified build. `android/wpe.sh` rebuilds the engine package from a fresh clone.
- **Page processes cannot be isolated the way this engine draws today; two routes are untried.** Drawing without the graphics chip is tried next, before more Android screens. The trial (Android 12) got the page process running as an isolated user with its libraries loaded. It then stopped with `gralloc-mapper is missing`: Android refuses an isolated process the graphics service (`hwbinder`), and the policy on both versions forbids it the graphics device too. WPE draws inside the page process. The untried routes are drawing without the graphics chip, which would be slower, and WebKit's separate graphics process, which is engine work. The trial is kept in `android/isolation-trial.patch` (a whole patch, in place of `wpe.patch`). Today the page process has the app's own user, which owns `cookies.sqlite`. By the rule under Risks, step 3 waits for the user's decision.
- **TalkBack**: the engine package is built without any accessibility support, so it needs an engine build of our own as well as code to pass the page's outline to Android.
- **Size**: 102 MB (101,558,438 bytes, unsigned) for real phones (arm64); WebKit itself is 48 MB of it. This package is built, never run: no arm64 phone yet.
- **Memory**, all processes, x86_64 emulator: 138 to 149 MB empty, 290 to 300 MB with the English Wikipedia article on India. Three pages are not measured: the proof has one.
- **First page after an install**: WebKit unpacks about 200 media files then. From a cold start to the page: 2.2 to 2.5 seconds after an install, 0.6 to 0.7 after that, on a quiet machine; up to 30 seconds on a fully loaded one, so the test waits up to a minute for each check.
- **iPhone proof**: built on the Mac mini (M4, Xcode 27.2) at the first try, from `fb0a7f1`. `phone.test` passes 29 of 29 in light and in dark on the iPhone 17 Pro simulator, iOS 26.5. Not run: a real iPhone, landscape, other iOS versions. The desktop's five suites pass on macOS too: 26, 8, 39, 16 and 4. Results and pictures are on the branch `mac-phones`.

## Sizes, speed and stability (14 December 2026)

The screens are drawn in `design/boards/` (`iPhone*`, `Android*`, `PhoneSizes`) and on the canvas. They are drawings: the apps have only the page and its bar. The sources are in the report "Phone browser design and performance", kept beside this repository. Nothing here has been measured on a real phone.

**Sizes.** Colours, icons, wording and the page as a card are the desktop's. Sizes are not: 28 px rows are too small to touch, and at 2.625 pixels per dp, a common Android density, only multiples of 8 dp are whole pixels.

| Part | iPhone (pt) | Android (dp) |
|---|---|---|
| Bar, full and shrunk | 56, 32 | 56, 32 |
| Address field, drawn and to touch | 44, 44 | 40, 48 |
| Rows in lists and menus | 56 | 56 |
| Side margin, gap | 16, 8 | 16, 8 |
| Corners: page and card, choice | 16, 8 | 16, 8 |
| Icon | 24, line 1.5 | 24, line 1.5 |
| Body text | 17 | 16 |
| Finest line | 1 pixel | 1 pixel |

Space for the system's bars is asked of the phone, never fixed. A width that comes from text, and anything centred, is rounded to a whole pixel by the app. Checked on the drawings at 3x and 2.625x, box edges only: all others are whole, except two Android parts that fall on half a pixel, the switch's knob and the sheet's handle. Hairlines and rings were not checked.

**Speed, our targets.** First frame, typically: 0.5 s on a mid-range Android phone, 0.4 s on the oldest iPhone supported. While the bar or the tabs move: 99 of 100 frames on time on Android, under 5 ms of delay a second on iPhone. The page is resized at most once for a movement of the bar, after it ends, and not at all when the keyboard opens for the address.

**Stability, our targets.** No tab is ever lost. A page that stops is reloaded quietly, at most twice, then says it stopped. Three live pages until memory is measured. An engine update every two to four weeks on Android, within seven days of a security notice.

**Built in the proofs.** The bar at these sizes with Back and the address, the page as a card, and the bar's text stopping at 1.3 times. The menu button and the tab count come with what they open. The keyboard lifts the bar over a page that keeps its size; a text box in the page still makes the page shorter. Back is off on the first page, and the page survives a change of the phone's language, which makes Android build the screen again; its history does not yet. Android: 44 of 44 checks on the 12 and 17 emulators, light and dark, the long name on both, and the language check on 17. On both phones a page that cannot open says so, with Reload and a way back; a long name keeps its end; and an address being edited has the whole bar, a ring and a clear button. On Android the reason itself is the engine's, in English. iPhone has a loading line, which the boards don't; Android has none. At 2.625x the bar is 147 pixels, the field 105 and the margin 42; no white page in a screen recording of a cold start at night; the app targets Android 16. Urdu at double text size was looked at on 17 only. iPhone: the same changes pass 36 of 36 checks in the simulator, light and dark, and the app is installed on a real iPhone 15 Pro Max (iOS 27.3) as com.abhaymenon.antarjala; it has not been opened there yet. A cold first page at night is still white for about 0.08 s in one recording, down from 0.3. While an address is edited over a white page at night, white shows in the two corners beside the keyboard's round top.

**Known and left.** On Android the first page straight after an install took 2 to 4 seconds in most tries and more than 5 in some, and once its card was seen black before the page was drawn; later starts took 1.1 to 1.5. Darkening a page recolours its emoji, on all systems. The page is inverted as a whole, and setting single letters back would mean rewriting the page's own text.

**Our calls, not asked about.** The bar stays on Views and UIKit; Compose and SwiftUI are for the lists and Settings. On Android the page ends above the bar.

**Changes to the first design, all approved by the user on 14 December 2026.**

1. The bar shrinks to a strip with the site's name while reading. The approved design hides it.
2. A menu button in the bar, besides the long press. Without it nothing shows that there is a menu, and a new tab has no way to Settings.
3. In the tab grid, Done sits where the tab count was, and New tab at the other side, so a second tap in the same place doesn't open a tab.
4. The bar can be moved to the top in Settings.
5. The text in the bar stops growing at about 1.3 times. All other text follows the phone fully.
6. The bar is solid on both phones, though the desktop has Glass on by default.
7. Below iOS 26 the bar does not shrink.

## Needed from the user, and when

- Before step 2: leave to download Android's emulator, two system images and the NDK from Google, and the ready-built engine from wpewebkit.org. Several GB in all.
- During step 3: an Android phone, version 12 or later, connected by USB.
- Before step 4: leave to push, and the Mac.
- Before anyone else can install the iPhone app: an Apple developer account.
- Before a Play Store listing: a Google developer account. Google is also adding developer checks for apps installed as files; we confirm the rules when step 3 ends.
