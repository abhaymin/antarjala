# Antarjāla and Jñānadvāra: look, platforms, size, security, agents, sync

The plan as approved on 5 December 2026. Later decisions replace parts of it: see ROADMAP.md, and the phones design and plan beside this one.

## Context

Two browsers replicate Search: the Rust one (`search-rs`, GPUI) and the V one (`search-v`, GTK). The canvas "Search replicas — redesign from the videos" describes how they should look; only one slice of it is built, so the apps do not match it yet. You have also set what matters beyond the look:

- The Rust app becomes **Antarjāla** and the V app becomes **Jñānadvāra**, each with its icon.
- No purple backgrounds: pastel or noir, from your palette images.
- A plan for which source builds on which platform, phones included.
- File size, security, and the core features (ad blocking, dark mode, full Chrome extensions) are first-class.
- The unique selling point: a connector that lets AI agents and command-line tools drive the browser, over MCP and an API, in the style of BrowserOS neo. It belongs on the canvas too.
- Sync across platforms.
- Installers that bring whatever the system lacks, on Linux, macOS and Windows.

This is several months of work. It is laid out as tracks in order, each ending in something you can run.

**What approving this starts:** you said "run the plan", so the tracks run in order, beginning with Tracks 0, 1 and 2. That includes creating the two private GitHub repositories and pushing to them, setting up the Windows machine in kiri, and handing Mac checks to your Mac session. I stop only for the items under "What I need from you" and the taste calls. Before each of Tracks 3 to 7 I post a short note of what I am about to build, so you can redirect; I do not wait for an answer.

## Which source builds where

| Platform | Antarjāla (Rust) | Jñānadvāra (V) |
|---|---|---|
| Linux | Builds and runs today | Builds and runs today |
| macOS | Code written, never compiled | No. Its window is GTK + WebKitGTK, which is Linux only |
| Windows | Code written, never compiled | No, same reason |
| Android | Core yes, window no | No |
| iOS | Core yes, window no | No |

- **The Rust source is the one that reaches all five.** Read in the libraries' code: GPUI's platform selector starts only on macOS, Linux and Windows, and its web-view wrapper has only those three. Some of its Apple drawing code is shared with iOS, but there is no iOS or Android window or input layer, so it cannot draw the window on a phone today.
- **Phones therefore get a thin native shell each** (Swift + the system web view on iOS, Kotlin + the system web view on Android) over the same Rust core: address rules, ad-block rules, storage, the extension runtime, sync. `shared/` (page scripts, styles, block list, the extension shim) is used unchanged everywhere. Using the system web view keeps the phone apps to a few MB.
- **Jñānadvāra stays the small Linux build** (1.8 MB today).
- Consequence for new code: sync and the agent connector are written free of any window code from the start, so they move into the phone core without a rewrite.

## Track 0: palette, names, icons (first, small)

**Backgrounds: pastel or noir, no purple.** The purple today is in the apps' built-in gradients (default peach → lavender, "dusk" blue → purple), the Antarjāla icon's indigo ground, and the backdrop of the Glass board.

| Name | Kind | Runs from → to (sampled from your images) |
|---|---|---|
| Wheat (new default) | Pastel | cream `#FFF8EE` → melon `#FEDAB8` |
| Melon | Pastel | wheat `#FEF2DC` → soft orange `#FFC98F` |
| Lagoon | Pastel | silver lake `#D5E3E3` → lagoon `#7799A5` |
| Tide | Pastel | `#82C0CC` → `#16697A` |
| Seaweed | Noir | seaweed `#254A50` → `#0E1F22` |
| Noir | Noir | `#1E1E1E` → `#0B0B0B` |

- Old names (dawn, sea, moss, dusk) leave the choices; a profile that saved one opens with the nearest new one.
- "A colour" gets the palette as one-click swatches, with the #hex box kept. "A picture" stays.
- Tab-group colours keep their purple dot (a user-picked dot, not a background) unless you say otherwise.
- The rule is saved to project memory.
- Files: `gradient()` and `settings_rows` in `search-rs/src/view.rs`; `page.v`, `panels.v`; SPEC "Background".

**Names and icons, applied now.**
- Rust → **Antarjāla**: binary, window class and app id `antarjala`. V → **Jñānadvāra**: `jnanadvara`. Window titles, About, on-screen text, `.desktop` files, scripts, SPEC and README follow.
- Only names you can see change. The inner ones stay (`search-ext://`, the extensions' script world, `SEARCH_HOME`, `SEARCH_POSE`), so installed extensions keep working.
- Icons are the two marks on the canvas, as drawn. One colour change, which is my reading of your no-purple note: Antarjāla's indigo ground becomes noir (`#131313`) with a lagoon net and amber jewels. Jñānadvāra keeps its deep green. If you want the indigo kept, say so and it is one file.
- Built as: SVG masters at the board's four detail levels, PNGs 16–512, a Windows `.ico`, the window's own icon (`WindowOptions.icon` in GPUI; default window icon in GTK), and a `.desktop` file whose window class matches. For running from this folder they install under your home (`~/.local/share/applications` and `~/.local/share/icons`); packages install them system-wide. The macOS `.icns` is made in the macOS build.
- Your data: each app moves its old data folder to the new name once, at first start. Saved passwords sit in the desktop keyring under their existing entry names, which do not change, so none are lost.
- Canvas, republished in this track: the recoloured icon board and Glass backdrop, plus the new boards from Tracks 5 and 6 (two for agents, one for sync), so the design carries those features before they are built.

## Track 1: make the apps match the canvas

**The gap today**

| Board | The canvas shows | The apps today |
|---|---|---|
| Side tabs | Pins as 34 px tiles with a favicon chip; rows 28 px / 12.5 px; the live tab says its **site**, "Not secure" on http; foot: home, bookmarks · downloads, extensions; Settings is a tab row | Bare pin letters (my card change removed their ground); rows 30 px / 13 px, heavier; live tab says the title; foot: gear · extensions |
| The field | 560×50, radius 14, lower in the page, page dimmed 74%; suggestions in their own card, one line each with icon and "Switch to tab"; typed-ahead completion; refusal shakes, reddens and says why; look-alike names shown as `xn--…` | Near the top, no dimming, two-line rows in the same card, none of the feedback |
| Split View | Two cards, grip, bright edge on the focused half, pair boxed in the column | Rust: one card with a divider; V: two cards, nothing else |
| Settings | A tab with sections, "Find a setting", grouped rows, picture choices | A floating card; V's switches draw as black discs |
| Icons only / Glass | 52 px icon column, either side | Does not exist |
| Tabs on top | 40 px strip, 150 px tabs, site pill | 186 px tabs saying titles |
| Icon set | 28 icons, used everywhere | 15, mostly in the column |

Also in the code: Rust has no hover names on buttons, neither app draws a keyboard focus ring, the Rust row close button is an 18 px target.

How each row was checked: Side tabs, and V's Split and Settings, from screenshots taken this afternoon; the field and Rust's Settings from screenshots taken at 01:5x today plus the current code, unchanged there since; Rust's Split, tabs on top and icons-only from the code. The baseline re-shoots all of them.

**The loop (/autoresearch).** Change one thing → build → tests → screenshot each board's state → score → keep or put back.
- Boards are copied into the repo (`design/boards/`) and rendered to 1280×820 with headless Chromium.
- `tools/match/shoot.sh <port> <board>` starts the app with a seeded profile per board and takes the screenshot (spectacle + xwininfo; never xdotool). States that files cannot express (field open with text, a refusal) use one permanent env var, `SEARCH_POSE`, which does nothing unless set.
- For the Rust app I first try GPUI's headless renderer (it exists for Linux in the test support), which would draw the window's own parts with no desktop involved; the page area is not scored anyway. If it does not work, the desktop screenshot is the fallback, with the repeat-shot rule below.
- `tools/match/score.py` checks a short list of probes per board (points and scan lines on the window's own parts) against the board's render: sizes within 1 px, colours within a small tolerance. Output is `passed / total` per board per port. Fonts, page content, hover, dragging and motion are not scored; they go on the side-by-side sheet for you. The Glass board is scored on sizes only.
- Keep a change only if its board scores higher, no other board drops on a repeat shot, tests pass (13 Rust, 6 V), and the ordinary release binary has not grown more than 1% from its baseline (more needs a stated reason).
- Checkpoints use the git index, scoped per port folder, so one port's revert can never wipe the other's work. `SPEC.md`, `shared/`, `design/`, `tools/` are edited by me only.
- A finished board's key sizes are added to the headless test (`search-rs/src/ui_test.rs`) so they cannot regress.

**Order** (Rust first for each board, then V by a background agent, then SPEC):
1. Harness and baseline scores.
2. First experiment: can the Rust app draw a 26%-clear veil over a web page? If not, the page dims itself and only the field cards are drawn above it.
3. Side tabs. 4. The field. 5. Split View.
6. Settings as a tab (`search://settings`), drawn by the app, reusing today's rows. Only the app can open that address: typing, links, redirects and extensions cannot reach or script it; one test per port proves it.
7. Tabs on top and the icons-only layout. 8. The other 13 icons, used everywhere.
9. Feel: hover names, 2 px focus ring, 24 px targets, 120 ms fades (off under reduced motion), a High contrast switch.

Taste calls I bring to you: Inter or the system font; rounded outer window corners on Linux; refined icon versions if you want them later.

## Track 2: repositories, build and test on every desktop, install with what is missing, stay small

**Two private GitHub repositories** (GitHub sign-in on this machine already has the rights; checked).
- `antarjala` and `jnanadvara`, private, under your signed-in account.
- Folders are renamed to match: `search-rs/` → `antarjala/`, `search-v/` → `jnanadvara/`. Each becomes its own git repository. The present top-level repository has no commits (only a staged index), so it is retired; nothing is lost. The upstream `Search/` clone stays outside both.
- `antarjala` is the home of what both apps share: `shared/`, `SPEC.md`, `ROADMAP.md`, `PORTING.md`, `design/`, `tools/`.
- `jnanadvara` carries a copy of `shared/` and `SPEC.md`, refreshed by one script; its test run fails if the copy has drifted. (A copy, not a submodule, so a private-to-private link never needs extra credentials.)
- Commits are authored with your GitHub no-reply address, so your email is not written into history. First push is `main` on each. I commit at each kept step from here on, since the repositories are what the Mac reads.
- Never committed: build outputs, test profiles, anything under a `SEARCH_HOME`, keys or tokens.

**macOS: your Mac session.**
- I see five Remote Control sessions and cannot tell which machine each is on, so I need the Mac session's name from you (see below).
- I send it exact steps: pull `antarjala`, build, run the tests, start the app in each board's pose, screenshot. It pushes logs, screenshots and any fixes to a `mac-check` branch, which I fetch and read. Its report is checked against what it pushed before I call anything done.
- The Mac also builds the `.dmg` and `.icns`. Building there costs no CI minutes; on private repositories macOS CI minutes are billed at ten times the Linux rate.

**Windows: a Windows machine in kiri.**
- kiri is your Docker-compatible engine, and the `dockurr/windows` image is already pulled. No Windows machine is installed in it yet.
- First start downloads Windows 11 from Microsoft (about 6 GB) and installs it unattended (20 to 40 minutes), into a disk file of up to 64 GB under `vm/` beside the repositories. This machine has 921 GB free, 32 cores, 46 GB of memory and KVM, so it fits. It runs unactivated, which is how that image works.
- Its ports are bound to this machine only: the screen viewer (8006) and SSH (2222). A first-boot script turns on Windows' own SSH server with a key, so I can run commands inside it.
- Build: I first try building the Windows `.exe` on this machine (cross-build; `clang-cl` and `lld-link` are already here, the Rust Windows target and Microsoft's headers get added). If that fails, Rust and the Microsoft build tools go inside the Windows machine and it builds there.
- Test: copy the installer in through the shared folder, run it, and watch the window through the viewer in my browser pane: screenshots of each board's pose, clicks and typing through the viewer.
- Risk: the Windows machine has no real graphics card. If GPUI cannot draw with Windows' software renderer there, I can still prove install, start-up and web-view behaviour, but the look on Windows would need a real PC.
- The "WebView2 is missing" path of the installer is tested on an older Windows 10 image that lacks it.

**Linux packages and the size report** are built on this machine.

**CI (GitHub Actions)** comes last in this track: Linux on every push; Windows on demand; macOS left to the Mac. Releases attach packages and checksums.

Expect a round of fixes: this is the first time the macOS and Windows code is compiled.

**Installers that bring only what the system lacks**

(Updated by your message mid-run: every format below is now in scope, AppImage included.)

| OS | Packages | Dependencies |
|---|---|---|
| Linux | AppImage, `.deb`, `.rpm`, Flathub | `.deb` / `.rpm` declare WebKitGTK 4.1, GTK 3, libsoup 3, libsecret, curl (plus libcrypto for Jñānadvāra) so the package manager adds only what is missing; the AppImage carries them; Flathub gets them from the GNOME runtime |
| macOS | `.dmg`, Intel + Apple silicon | None: the web view is part of macOS |
| Windows | Setup `.exe`, `.msi`, portable `.zip` | Setup and MSI run Microsoft's WebView2 bootstrapper only if WebView2 is absent; the portable zip says so on first start if it is missing; C runtime linked in |

A download page offers the right package for the visitor's system first, with the others beside it.

- The Linux list above comes from the linked libraries. Some are only loaded while running (the graphics loader, media codecs), so the final list is taken from a clean system image that loads a page and plays a video.
- An AppImage would have to carry WebKitGTK itself (well over 100 MB, to confirm), which defeats the size goal, so it is left out.
- Packages carry the icons and names from Track 0.

**Size as a feature**

Measured on Linux today (the program file alone; "to download" is the same file compressed with xz):

| Build | On disk | To download | Budget |
|---|---|---|---|
| Jñānadvāra (V) | 1.84 MB | 0.41 MB | ≤ 2.5 MB on disk |
| Antarjāla (Rust), ordinary release | 49.6 MB | 12.0 MB | not shipped |
| Antarjāla (Rust), `small` profile | 23.1 MB | 6.7 MB | ≤ 20 MB on disk, ≤ 8 MB to download |

- The `small` Rust figure is from a 13:29 build, before the card change; it is re-measured when packages are built.
- Jñānadvāra's file still carries its debug symbols. An earlier build dropped to 0.87 MB once stripped, so the shipped file should be near 1 MB; measured in this track.
- For scale: Search itself is about 14 MB installed on a Mac. Source size: Rust 7,787 lines, V 8,892 lines, shared files 116 KB.
- macOS and Windows sizes are unknown until those builds exist. Phone apps should be a few MB because they use the system web view; that is an estimate.

- Packages always ship the `small` profile. Then I find what the weight is (a per-crate size report) and cut it: unused image codecs, bundled assets, a second graphics backend.
- Speed stays a goal: if the smallest setting costs speed, I measure both and show you the trade before choosing.
- The budgets are targets for this track; Antarjāla is over its budget today. The `small` build takes about 43 minutes, so it runs for packages, not per change. `tools/size.sh` prints both apps' sizes against budget.

## Track 3: security

1. **Permissions first.** Confirm that camera, microphone, location, notifications and screen capture are refused unless you allow them per site; build the prompt (Search's own files for this are still unported).
2. **Addresses.** Look-alike names, refusal of dangerous schemes, https first with a clear warning on fallback, a connection line on the site card, a plain error page for bad certificates.
3. **Tracking.** Strip click IDs, send Global Privacy Control, "Copy Clean Link".
4. **Extensions.** The install sheet lists what the extension asks for; the runtime enforces host permissions on every call; private tabs stay invisible to extensions (already so).
5. **The agent connector and sync** follow the rules in their own tracks.
6. **Web-view sandbox** confirmed on, downloads never auto-open, HTTP sign-in prompt.
7. **Supply chain.** Dependency audit in CI, checksums beside every package, signed packages where you provide a certificate.
8. `SECURITY.md`: what is defended, what is not, and one test per rule above.

## Track 4: the core features, equal on every platform

| Feature | Linux | macOS | Windows | iOS | Android |
|---|---|---|---|---|---|
| Ad blocking | Works | Written, uncompiled | To check: WebView2 has no rule-list API, so requests are filtered one by one | System rule lists | Per-request filter |
| Dark mode for pages | Works | Shared script | Shared script | Shared script | Shared script |
| Chrome extensions | Works, in their own script world | Needs the same script world (available) | Needs it via the debugging protocol | Script world available | No script worlds: sites with strict script rules will refuse some content scripts |

Only the Linux column is tested. Every other cell is what I expect from each system's web view and is confirmed when that platform first builds.

**Full Chrome extensions** gets its own measured loop: a list of ten widely used extensions with a scripted check each (uBlock Origin Lite, Dark Reader, Bitwarden, SponsorBlock, Unhook, Return YouTube Dislike, Vimium and three more). The score is how many pass, per port. Failures decide which APIs come next; `declarativeNetRequest` is first because modern ad blockers need it. Known open faults go in at the start: Return YouTube Dislike shows no counts, Unhook's hiding does not hold in V, calls from subframes get no answer.

## Track 5: the agent connector (the USP)

**What it is.** Any AI agent or command-line tool can see and drive the browser you are signed in to, under your eye.
- `antarjala mcp` / `jnanadvara mcp`: an MCP server over stdio that relays to the running window through a private local socket. Works with any MCP client by adding one line of config.
- The same calls as a local API (loopback only, token required) and as a command line: `antarjala ctl tabs`, `open`, `snapshot`, `click`, `read`, `shot`.
- Tools, first set: list / open / close / select tabs, navigate, snapshot (the page as an outline with numbered handles), act on a handle (click, fill, type, press, select, scroll), read the page as text, find, wait, screenshot, downloads, history search. Running arbitrary script in a page is a separate switch, off by default.
- The page half lives in one shared file, `shared/agent.js`, so both ports behave the same; each port adds only the socket, the routing and the tab operations. The protocol is written into SPEC.

**Safety rules**
- Off until you turn it on. Each new client must be approved once, with a scope: read only, or read and act.
- An agent works in its own tab group, marked with the "Agent at work" icon; a bar on the page says who is driving and has a Stop button.
- Never visible to agents: private tabs, passwords, Settings, extension pages.
- Per-site "always ask"; an activity log you can read and clear.
- Page content is handed to agents as data, labelled as untrusted.
- The local API checks its token and the request's origin, so a web page cannot call it.

**On the canvas (new boards):** "Agents: connect" (Settings section with the switch, approved clients and their scopes, the config line to copy, the approval prompt) and "An agent at work" (the group in the column, the bar on the page, the activity log).

## Track 6: sync across platforms

- One setting: **a sync folder**. Any drive that appears as a folder works. Which of your drives do, as far as I know (confirmed when this track starts):

| Drive | macOS | Windows | Linux |
|---|---|---|---|
| iCloud Drive | Built in | Apple's iCloud app | No official app |
| Google Drive | Google's app | Google's app | No official app |
| Dropbox | Yes | Yes | Yes, official app |
| OneDrive | Microsoft's app | Built in | No official app |
| Box | Box Drive | Box Drive | No official app |
| NAS, direct or over Tailscale / NetBird | Mounted share | Mounted share | Mounted share |

- So on Linux only Dropbox and a NAS work out of the box. For the other four the app offers to set up an rclone mount (rclone speaks all of them), which then looks like a folder. Building our own connector for each provider is the alternative; it costs size and adds sign-in code to secure, so I would only do it if the mount proves poor.
- Synced: bookmarks and tiles, site keywords, chosen settings, the extension list, open tabs per device ("Tabs on your other devices"), history if you switch it on.
- Never synced: passwords. They stay in each device's keyring.
- Each device writes only its own files and merges the others' on read, so two devices never fight over one file. Deletions are remembered so they do not come back.
- Encrypted with a passphrase before anything is written, because cloud drives can read what they hold.
- On phones: iCloud Drive on iOS and the system file picker on Android. A drive with no phone folder may need a direct NAS (WebDAV) option; decided when Track 7 starts.
- On the canvas: one "Sync" board (the Settings section and "Tabs on your other devices").

## Track 7: phones

1. **Spike.** Split the Rust core from the window code; prove it compiles for Android and iOS; one screen per phone that loads a page with ad blocking, dark mode and one extension.
2. **Phone board on the canvas**, then the shells: tabs, the field, Settings, sync.
3. Not on phones: the agent connector (it is for desktops).
- I cannot run iOS from this machine; it needs a Mac or CI plus your Apple developer account. I believe extension support on iOS has a precedent in the App Store (Orion; to confirm), but review is a risk I cannot remove.
- The spike also settles whether GPUI could draw on iOS after all; if it can, the iOS shell shrinks.

## Order, and what can run side by side

1. Track 0 (palette, names, icons), then the folder renames, the two repositories and the first push.
2. Track 1 (the look). Alongside it, since they touch different files: the Windows machine installing itself, Linux packages and the size report, and the Mac check as soon as you name the session.
3. Then, each announced with a short note first: Track 5 (agent connector), Track 3 (security), Track 4's extension loop, Track 6 (sync), Track 7 (phones).
ROADMAP.md is rewritten to this order.

## What I need from you, when each comes up

- **The name of your Mac session.** Tell me which is on the Mac, or start a fresh one there for this work and tell me its name. The Mac needs GitHub access to the private `antarjala` repository. Everything else proceeds without this.
- **To ship without warnings:** an Apple Developer ID (macOS, iOS) and a Windows signing certificate. Unsigned builds still run, with the system's warning.
- **App identifiers** (for example `org.yourdomain.antarjala`): a domain or namespace you own.

## How each track is checked

- Track 0: both apps start under their new names with their icons in the task bar; old profile and passwords still there; no purple in any built-in background.
- Track 1: score table before and after each board, tests green, a side-by-side sheet per board; hover, dragging and the shake listed for you to try by hand.
- Track 2: both repositories exist, are private, and hold a clean first push (checked with `gh repo view`); Linux packages install on a clean system image; the Mac session's pushed logs and screenshots show the build, tests and each pose; the Windows machine shows the installer running and the app's window (or the stated graphics limit); sizes printed against budget.
- Track 3: one automated test per rule in `SECURITY.md`.
- Track 4: the extension list's pass count, per port.
- Track 5: a real MCP client (Claude Code) lists tabs, opens a page, fills a form and reads it back; refusals tested (private tab, no approval, web page calling the API).
- Track 6: two profiles on one machine sharing a folder converge after edits on both sides, including a deletion; the folder's files are unreadable without the passphrase.
- Track 7: the spike apps run on an Android emulator and, once you provide a Mac or CI, an iOS simulator.

Until the Mac session and the Windows machine have each run a build, macOS and Windows remain unbuilt and unverified.
