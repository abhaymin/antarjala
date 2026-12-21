# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Users
One owner first: a developer who lives in the browser across a Linux desktop, a Mac, Windows, an iPhone and an Android phone, signed in to everything, and increasingly hands browsing work to AI agents. They judge every screen against the real Search browser and its review videos.

## Product Purpose
Antarjāla is a browser that replicates Search's calm, card-like interface on every system, built on WebKit everywhere. Success means it feels as finished as Search on a desktop, stays small and fast, keeps the user's data locked to them, and follows them from device to device.

## Positioning
The browser an agent can drive while you watch: an MCP server, a local API and a command line built in, scoped per agent, working in its own tab group with a Stop bar. Sync and passwords travel only as locked files through storage the user already owns (a cloud drive folder, their NAS), never through a server of ours.

## Operating Context
- Desktop: Rust and GPUI on Linux, macOS and Windows. Phones: Swift over WKWebView on iPhone, Kotlin over WPE WebKit on Android, both over a shared Rust core (`core/`).
- The smaller V port, Jñānadvāra, is the Linux-only sibling and shares `shared/` and `SPEC.md`.
- Agents connect from MCP clients such as Claude Code and Cursor, and from scripts.

## Capabilities and Constraints
- WebKit only, on every system (WinCairo on Windows, WPE on Android). No Chromium, WebView2 or Gecko.
- Ad blocking, page dark mode and Chrome extensions on every system where the engine allows.
- 25 interface languages, international and Indic, with right-to-left mirroring.
- Sync (expanded 21 Dec 2026): encrypted, user-owned storage chosen in Settings. Direct Google Drive, OneDrive and Dropbox APIs; iCloud Drive through supported OS/file-provider access; NAS via SFTP (SSH), FTPS/explicit legacy FTP, SMB, NFS and WebDAV; and local folders. No project-operated server. See `SYNC.md` for requirements, platform limitations and acceptance gates.
- Password manager (decided 15 Dec 2026): Antarjāla's own vault, locked by a master password and opened with Touch ID, Windows Hello, the desktop keyring or the phone's unlock. It syncs, locked, with everything else. It replaces "passwords never leave this device". The existing links to Bitwarden (rbw), KeePassXC and the OS keychain stay as import sources or alternatives.
- Agent connector (decided 15 Dec 2026): desktops only for now (Linux, macOS, Windows). Off until switched on, each agent approved once with a scope, private tabs, passwords, Settings and extension pages never shown, page content handed over as untrusted text. Phones show an agent's tab group through Sync but cannot be driven.
- No server operated by the project; no account to create.

## Brand Commitments
- Names: Antarjāla (this app) and Jñānadvāra (the V sibling), each with its own icon.
- Backgrounds and icons pastel or noir from the owner's palettes; never the standard purple.
- Voice: Search's own: plain, short, sentence case.

## Evidence on Hand
- Approved design boards in `design/boards/` and the canvas "Search replicas — redesign from the videos".
- No users, metrics, reviews or press. None may be invented.

## Product Principles
1. Search is the bar: copy its calm, then match it pixel for pixel on every system.
2. The user's data is theirs: locked before it leaves the device, kept in storage they chose.
3. Agents work in the open: scoped, visible, stoppable, and never shown secrets.
4. Small and fast beat clever: a feature that costs size or speed has to earn it.
5. Every language is first class, including Indic scripts and right-to-left.

## Accessibility & Inclusion
Keyboard reachable with a visible focus ring, 44 pt / 48 dp touch targets on phones, text that grows with the system (capped where a bar has one line), reduced motion respected, contrast at WCAG AA.
