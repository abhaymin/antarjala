# Antarjāla

A WebKit-based browser for Linux, Windows, macOS, Android, and iOS built on a shared Rust core (`core/`). It includes a collapsible sidebar, a local encrypted password vault, direct Bitwarden and Vaultwarden sign-in, encrypted sync across 10 backends, a built-in MCP server, and an optional AI assistant.

## Highlights

- Page-as-a-card desktop layout with Wheat, Melon, Lagoon, Tide, Seaweed, and Noir backgrounds, Glass blur, resizable Split View (up to 4 panes), Spaces (`Alt+1–9`), colour-coded Tab Groups, and Link Peek (`Shift+click`).
- Collapsible sidebar with three modes: Expanded (232 px), 56 px compact icon rail (`Ctrl+Alt+S` / `Cmd+Option+S`), and auto-hide folded (`Ctrl+S` / `Cmd+S`) with an 8 px edge pill.
- Encrypted local vault (`vault.enc`, Argon2id + AES-256-CBC + HMAC-SHA256) plus direct Bitwarden and Vaultwarden REST and crypto sync without extensions.
- Encrypted sync for bookmarks, keywords, hidden elements, open tabs across devices, and optionally `vault.enc` via Google Drive (`appDataFolder`), OneDrive (`approot`), iCloud+ Drive, Dropbox, synced Folder (Syncthing, Nextcloud), WebDAV, SSH/SFTP, FTP/FTPS, SMB, or NFS. Payloads are encrypted on-device before leaving disk; credentials stay in owner-only `sync.key`.
- Built-in MCP server (`antarjala --mcp`), off by default. Connects Claude Code, Cursor, Codex, OpenCode, Zed, or Antigravity to background tabs across 15 tools (`browser_run`, `browser_snapshot`, `browser_read`, `browser_grep`, `browser_wait`, `browser_act` batch+diff, `browser_download`, `browser_screenshot`, and others) with a live agent banner, human-takeover protection, idle tab cleanup, and a secret firewall blocking private tabs, Settings, extension pages, and password or payment fields.
- Optional AI assistant (`Ctrl+Shift+A`), off by default. Summarize pages, ask multi-turn follow-up questions, compare open tabs, or tidy tabs via local Ollama or your own Gemini, OpenAI, Anthropic, or OpenRouter key (kept in an owner-only file).
- Single-instance URL handoff, per-Space cookie containers, optional always-visible sidebar URL bar, address-bar command palette (`>sync`, `>ai`, `>compact`, `>split`), built-in ad blocker, Reading Mode, Dusk dark pages, Chrome extensions runtime, and 25 interface languages including Indic scripts and RTL.

## Install a download

Take a file from [Releases](https://github.com/abhaymin/antarjala/releases/latest).

Linux, 64-bit, from 2024 or later (Ubuntu 24.04, Debian 13, Fedora 40), with WebKitGTK 4.1 and a Vulkan driver:
```bash
sudo apt install libwebkit2gtk-4.1-0 libsecret-1-0 libvulkan1 libxkbcommon-x11-0
tar -xzf antarjala-linux-x86_64.tar.gz
./antarjala-linux-x86_64/install.sh
```

Android 12 or later, 64-bit: open the `.apk` on the phone and allow the install when Android asks.

## Build from source

### Linux
Requires `libwebkit2gtk-4.1-dev`, `libsecret-1-dev`, and Vulkan dev libraries.
```bash
cargo test --workspace --offline
cargo build --release --offline
./install.sh
```
To set it as your default browser on Linux:
```bash
xdg-settings set default-web-browser antarjala.desktop
```

### Windows (cross-build from Linux)
```bash
CARGO_TARGET_DIR=target/win cargo xwin build --profile wincross --target x86_64-pc-windows-msvc
```

### Android
```bash
./android/build.sh arm64-v8a Release
```

## MCP configuration

Turn on Settings › AI & Agent › Enable MCP server, then add Antarjāla to your MCP client:

```json
{
  "mcpServers": {
    "antarjala": {
      "command": "antarjala",
      "args": ["--mcp"]
    }
  }
}
```

## Keyboard shortcuts

| Action | Linux / Windows | macOS |
| :--- | :--- | :--- |
| Address bar / Command palette (`>`) | `Ctrl+L` | `Cmd+L` |
| Tab switcher | `Ctrl+K` | `Cmd+K` |
| Toggle compact icon rail | `Ctrl+Alt+S` | `Cmd+Option+S` |
| Toggle auto-hide sidebar | `Ctrl+S` | `Cmd+S` |
| Switch top / side layout | `Ctrl+Shift+S` | `Cmd+Shift+S` |
| Split View | `Ctrl+Alt+N` | `Cmd+Option+N` |
| Bookmarks | `Ctrl+Shift+O` | `Cmd+Shift+O` |
| Passwords | `Ctrl+Alt+L` | `Cmd+Option+L` |
| AI Assistant | `Ctrl+Shift+A` | `Cmd+Shift+A` |
| Spaces 1–9 | `Alt+1–9` | `Ctrl+1–9` |

## Documentation

- [SPEC.md](SPEC.md) — shared contract across Antarjāla and Jñānadvāra
- [SECURITY.md](SECURITY.md) — threat model, cryptography, MCP firewall, and disclosure
- [PRIVACY.md](PRIVACY.md) — local-first data policy
- [LICENSE](LICENSE) — MIT
