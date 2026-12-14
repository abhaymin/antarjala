# Phones: shared core and one-screen proofs — implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A one-screen Antarjāla runs on Android with bundled WebKit, the same screen is written for iPhone, and both use the desktop's Rust code for addresses and languages.

**Architecture:** `core/` becomes a library crate that the desktop uses as before. Phones call it through one C function taking and returning JSON. Android draws with Kotlin over a patched WPE Android; iPhone with SwiftUI over WKWebView.

**Tech stack:** Rust, Kotlin, WPE Android `d640b64543da9e1d04ec8ad723cf862425d7c2a4` with engine 2.55.1.1, NDK 29.0.14206865, SwiftUI.

**Spec:** `docs/superpowers/specs/2026-12-14-phones-design.md`, steps 1, 2 and 4. The full apps (steps 3 and 5) get their own plans once the proofs answer the open questions.

## Global constraints

- WebKit only. Android 12 (API 31) or later, 64-bit. iOS 17 or later.
- The desktop's behaviour does not change.
- WPE changes live in `android/wpe.patch`; nothing is posted to outside projects.
- Not pushed without the user's word.
- No password, key or email in the repository.

## Review focus

1. A page that posts a message before the app is listening: it arrives, in order.
2. Text typed with emoji, Tamil or quotes reaches the core and comes back unchanged (JNI's "modified UTF-8" breaks emoji).
3. A request the core does not know or cannot read answers `{"error":…}`; it never crashes the app.
4. A block list that fails to compile is reported; pages still load.
5. The web process dies: the app stays up and the page can be reloaded.

## Task 1: `core/` crate

**Files:** create `core/Cargo.toml`, `core/src/lib.rs`; move `src/{address,rules,lang,store}.rs` to `core/src/`; modify `Cargo.toml`, `src/main.rs`, `tools/selftest/*` only if a path breaks.

**Produces:** crate `antarjala-core` with public modules `address`, `lang`, `rules`, `store`; `store::set_home(PathBuf)`, which wins over `$SEARCH_HOME`. `src/main.rs` has `use antarjala_core::{address, lang, rules, store};`, so `crate::address` and the rest keep working.

- [x] Move the files with `git mv`, fix `include_str!` paths, make the repository a workspace
- [x] Test `store::set_home` : after `set_home(d)`, `home() == d`
- [x] `cargo test --workspace --release`: the 22 existing tests and the new one pass
- [x] Cross-check: `cargo check -p antarjala-core --target aarch64-linux-android` and `aarch64-apple-ios`
- [x] All Linux suites: 26, 8, 39, 16, 4, 11. Commit

## Task 2: one call for the phones

**Files:** create `core/src/phone.rs`.

**Produces:** `pub fn call(request: &str) -> String`; C symbols `antarjala_call(const char*) -> char*` and `antarjala_free(char*)`; JNI symbol `Java_antarjala_phone_Core_call` taking and returning `byte[]` (UTF-8).

| Request | Answer |
|---|---|
| `{"op":"open","dir":"/x","lang":"hi"}` | `{"ok":true}` |
| `{"op":"go","text":"example.com"}` | `{"url":"https://example.com"}`, or `{"url":null}` when refused |
| `{"op":"editable","url":"https://example.com/"}` | `{"text":"example.com"}` |
| `{"op":"host","url":"https://www.example.com/a"}` | `{"text":"example.com"}` |
| `{"op":"word","text":"Reload"}` | `{"text":"…"}` in the language opened with |

- [x] Tests: each row above; `"தமிழ் 😀 \"x\""` comes back inside the search address; `"{"`, `{}` and `{"op":"nope"}` each answer with `error`
- [x] Implement, run, commit

## Task 3: WPE patch — scripts, messages, block lists

**Files:** create `android/wpe.patch`, `android/wpe.sh` (clones the pinned commit beside the repository, applies the patch, fetches the engine for both processors).

**Produces, on `org.wpewebkit.wpeview.WebPage`:**
`void addUserScript(String source, boolean atStart, boolean topOnly)`,
`void addMessageHandler(String name, MessageHandler handler)` with `interface MessageHandler { void onMessage(String body); }`,
`static void compileContentFilter(String dir, String id, String json, FilterCallback done)` with `interface FilterCallback { void onResult(ContentFilter filterOrNull, String errorOrNull); }`,
`void setContentFilter(ContentFilter filterOrNull)`.

- [x] Write the patch, following the file's own JNI patterns; build the library for x86_64
- [x] Proved by task 4's script

## Task 4: the Android proof

**Files:** create `android/` (Gradle project, `app/src/main/java/antarjala/phone/{MainActivity,Core,Script}.kt`), `tools/selftest/phone.test`, `tools/selftest/run-android.sh`.

One screen: the page, and the bar at the bottom. It shows the site's name; a tap makes it the address, selected; a tap on the page puts the name back. Light and dark follow the phone.

`phone.test` uses the desktop's step names: `type`, `press enter`, `expect url`, `expect part`, `js … => …`, `mark`, plus `tap`.

- [x] Steps: a page loads; `bridge.js` runs before the page's own script; a message arrives; the shield blocks a request that loads with the shield off; `__searchDusk(true)` answers `darkened`; an address typed with the real keyboard path loads; tap on the page ends editing; killing the web process leaves the app up and a reload works
- [x] Passes on Android 12 and Android 17 (API 37) emulators; look at each picture in light and dark
- [x] Commit

## Task 5: page isolation

**Files:** `android/wpe.patch`.

- [x] Failing check first. Found: the page process has the app's own user and security label, and that user owns the app's files (`cookies.sqlite`, mode 0600). Reading one from inside the page process was not tried
- [x] `android:isolatedProcess="true"` on the web process services; fix what it breaks (fonts, media plugins and temporary files sit in the app's private folder)
- [ ] Not reached. Check: the page process runs as another user and cannot read the app's files; task 4's script still passes, with text drawn in Latin, Devanagari, Tamil and Arabic
- [x] Stopped: no graphics for an isolated process. See the design, "What step 2 found"

## Task 6: numbers

- [x] (one page; the proof has no tabs) Release APK for arm64: size. Memory with one and three pages open on the emulator. Written into the spec

## Task 7: the iPhone proof, written here and run on the Mac

**Files:** create `ios/` (`App.swift`, `Script.swift`, `core.h`, `Info.plist`; no Xcode project yet), `ios/build.sh` (builds the core for device and simulator, then the app), `tools/selftest/run-ios.sh`.

Same screen, same `phone.test`.

- [x] Write it; the core builds for `aarch64-apple-ios` and `aarch64-apple-ios-sim`
- [x] Commit. It is **untested** until the Mac runs `ios/build.sh`
