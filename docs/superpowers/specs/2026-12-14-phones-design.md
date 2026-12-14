# Antarjāla on Android and iPhone

Status: draft, waiting for approval. Nothing here is built yet.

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

Android first. An emulator runs on this machine, so every step can be tested here; iPhone can only be built and tested on the Mac, after a push. This reverses the advice given on 14 December, which was made before we knew that WPE Android's engine comes ready-built.

## What the person sees

```
 ┌────────────────────────┐   ┌────────────────────────┐
 │                        │   │ Tabs             Done  │
 │                        │   │ ┌────────┐ ┌────────┐  │
 │       the page         │   │ │ page   │ │ page   │  │
 │                        │   │ │ picture│ │ picture│  │
 │                        │   │ └ Title ×┘ └ Title ×┘  │
 │                        │   │ ┌────────┐             │
 │                        │   │ │        │             │
 ├────────────────────────┤   │ └ Title ×┘             │
 │ ‹  ( example.com )  ▢3 │   │ Private      + New tab │
 └────────────────────────┘   └────────────────────────┘
```

- **The bar** sits at the bottom, within reach of the thumb: back, the site's name, and the number of open tabs. It slides away as the page scrolls down and returns on scrolling up.
- **The address**: a tap on the site's name turns it into the full address, selected, with the keyboard up and suggestions above it. This is the desktop rule: name when idle, address when editing. A tap on the page puts the name back.
- **More**: a long press on the site's name opens reload, forward, find on page, share, reader, add to the new tab page, and Settings.
- **Tabs**: the count opens a grid of page pictures. × or a swipe closes a tab. Private tabs have their own grid, are never saved, and are gone when the app closes.
- **New tab page**: the desktop's background and site tiles, with the address field ready.
- **Settings**: Appearance, Language, Search, Privacy, Passwords and About, using the desktop's wording where it exists.
- Arabic and Urdu are mirrored. Text follows the phone's text size, and touch targets are at least 48 px on Android and 44 pt on iPhone.
- Every button has a name for TalkBack and VoiceOver.

## How it is built

**Core (Rust).** A new crate, `core/`, takes `address.rs`, `rules.rs`, `lang.rs` and `store.rs` out of `src/`; none of them touches the window today. The desktop then uses the crate, with no change in behaviour. The phones call it through one C function that takes and returns JSON: open the data folder, suggest, go, tab changed, setting changed, words for a language. On the phones the system gives the data folder, so the core takes it as a parameter instead of reading `$HOME`.

**Tabs on the phones** are the same `session.json` as on the desktop, written after each change, so a tab survives the system closing the app. Only the front tab and the two used before it keep a live page; the rest keep their picture and address, and reload when opened.

**Shared files** (`bridge.js`, `page.js`, `reader.js`, `shield.json`, `dark.css`, `light.css`, `lang/`) are packed as they are.

**Android (`android/`).** Kotlin and Jetpack Compose over WPE Android, pinned to one commit and one engine version. We build its thin Java and C++ layer ourselves and use its ready-built engine. The current source has custom schemes, downloads, permission questions, find, page pictures and autofill. It has no way to add three things we need:

| Needed | For |
|---|---|
| Scripts that run before the page's own | reader, find, dark pages |
| Messages from a page to the app | everything in `bridge.js` |
| Content rule lists | ad blocking |

WebKit's GLib interface, which the Linux desktop uses for all three, is the one WPE offers too, so our patch connects it to Java: a user content manager given to each view as it is made, and one method for each row above. The patch lives in `android/wpe.patch`.

**iPhone (`ios/`).** Swift and SwiftUI over `WKWebView`, which has all three. The rule-list code follows `src/native.rs` on macOS.

**Passwords** come from the phone's own autofill service, so Bitwarden, 1Password and the system's keeper work through it. We store none.

**Permissions** (camera, microphone, location) are refused until the person allows them for that site.

## Steps, each ending in something that runs

1. **Core split.** Every desktop suite passes unchanged.
2. **Android proof.** One screen on the emulator that loads a page, blocks an ad, receives a message from the page and turns it dark. It also gives the real download size and memory use. **If any of the three patched abilities cannot work, or the download is over 120 MB, we stop and come back to the user.**
3. **Android app**: the bar, address, tabs, new tab page, settings, downloads, private tabs, languages.
4. **iPhone proof**, the same screen on the Mac's simulator.
5. **iPhone app.**

## How it is checked

- The core keeps its unit tests and gains one for each call the phones make.
- The app runs a test script format like the desktop's, with touch steps (`tap`, `swipe`, `type`, `expect`), and takes a picture at each `mark`.
- Android runs on an emulator at Android 12 and at the newest version. Scrolling, battery use and the camera need a real phone.
- Every screen is looked at in light and dark, in English, Hindi, Tamil and Urdu, and at the largest text size.
- The download size and the memory used by three open pages are recorded for each release.

## Risks

- **Security updates.** A bundled engine is only as new as our last release, so each WebKit security release needs a new Android release from us. iPhones get theirs from Apple.
- **Engine version.** WPE Android's last release, 0.3.3 of March 2026, carries WebKit 2.50.6. Its current source uses 2.55.1.1, which is a development version, and the features listed above come from that source. Step 2 starts from the current source; we move to a stable engine before any public release.
- **Size.** 95 MB is an estimate. The current engine package alone is 63 MB in a stronger compression than Android uses.
- **Memory.** Each page runs in its own process, and Android closes apps that use too much. The limit of three live pages is a first guess that step 2 measures.
- **App Store review** is Apple's decision.

## Needed from the user, and when

- Before step 4: leave to push, and the Mac.
- Before anyone else can install the iPhone app: an Apple developer account.
- Before a Play Store listing: a Google developer account. Installing the file directly needs none.
