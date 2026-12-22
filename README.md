# Antarjāla

A calm, WebKit-based browser for **Linux, Windows, macOS, Android, and iOS** built around a shared Rust core (`core/`), with a Zen-style collapsible sidebar, a built-in encrypted password vault, direct zero-plugin Bitwarden / Vaultwarden sign-in, zero-server encrypted sync, a built-in MCP server for AI agents, and an optional local-first AI assistant.

## Highlights

- **Calm desktop layout:** Page-as-a-card, Wheat/Melon/Lagoon/Tide/Seaweed/Noir backgrounds, Glass blur, resizable **Split View** (up to 4 panes), **Spaces** (`Alt+1–9`), colour-coded **Tab Groups**, and **Link Peek** (`Shift+click`).
- **Collapsible sidebar:** Switch between **Expanded (232 px)**, **56 px Compact Icons-Only Rail** (`Ctrl+Alt+S` / `Cmd+Option+S`), and **Folded Auto-Hide** (`Ctrl+S` / `Cmd+S`) with an 8 px edge pill.
- **Built-in vault & direct Bitwarden / Vaultwarden:** Encrypted local `vault.enc` (Argon2id + AES-256-CBC + HMAC-SHA256) plus native Bitwarden / Vaultwarden REST + crypto sync with no extension required.
- **Zero-server encrypted sync:** Sync bookmarks, keywords, hidden elements, open tabs across devices, and (optionally) `vault.enc` via **Google Drive** (`appDataFolder`), **OneDrive** (`approot`), **iCloud+ Drive**, **Dropbox**, any synced **Folder** (Syncthing, Nextcloud), **WebDAV**, or local NAS via **SSH/SFTP**, **FTP/FTPS**, **SMB**, or **NFS**. All payloads are encrypted on-device (Argon2id + CipherString Type 2) before leaving disk; tokens and passwords stay in private `0o600` `sync.key`.
- **Native MCP server (`antarjala --mcp`):** Off by default. Connects Claude Code, Cursor, Codex, OpenCode, Zed, or Antigravity to **background tabs** across **15 tools** (`browser_run`, `browser_snapshot`, `browser_read`, `browser_grep`, `browser_wait`, `browser_act` batch+diff, `browser_download`, `browser_screenshot`, etc.) with a live Agent Banner, human-takeover protection, idle tab cleanup, and a strict secret firewall blocking private tabs, Settings, extension pages, and password/payment fields.
- **Optional BYOK / Local AI Assistant (`Ctrl+Shift+A`):** Off by default. Summarize pages, ask multi-turn follow-up questions, compare open tabs, or tidy tabs via local Ollama or your own Gemini, OpenAI, Anthropic, or OpenRouter key (kept in a private `0600` file).
- **Daily-driver controls:** Single-instance URL handoff, per-Space cookie containers, optional always-visible sidebar URL bar, address-bar command palette (`>sync`, `>ai`, `>compact`, `>split`), built-in ad blocker, Reading Mode, Dusk dark pages, Chrome extensions runtime, and **25 interface languages** (including Indic scripts and RTL).

## Build from Source

### Linux
Requires `libwebkit2gtk-4.1-dev`, `libsecret-1-dev`, and Vulkan dev libraries.
```bash
cargo test --workspace --offline
cargo build --release --offline
./install.sh
```
To make it your default browser on Linux:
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

## MCP Configuration

Enable **Settings › AI & Agent › Enable MCP server**, then add Antarjāla to your MCP client:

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

## Keyboard Shortcuts

| Action | Linux / Windows | macOS |
| :--- | :--- | :--- |
| Address bar / Command palette (`>`) | `Ctrl+L` | `Cmd+L` |
| Tab switcher | `Ctrl+K` | `Cmd+K` |
| Toggle compact icon rail | `Ctrl+Alt+S` | `Cmd+Option+S` |
| Toggle auto-hide sidebar | `Ctrl+S` | `Cmd+S` |
| Switch top / side layout | `Ctrl+Shift+S` | `Cmd+Shift+S` |
| Split View | `Ctrl+Alt+N` | `Cmd+Option+N` |
| Passwords | `Ctrl+Alt+L` | `Cmd+Option+L` |
| AI Assistant | `Ctrl+Shift+A` | `Cmd+Shift+A` |
| Spaces 1–9 | `Alt+1–9` | `Ctrl+1–9` |

## Documentation

- [SPEC.md](SPEC.md) — shared contract across Antarjāla and Jñānadvāra
- [SECURITY.md](SECURITY.md) — threat model, cryptography, MCP firewall, and disclosure
- [PRIVACY.md](PRIVACY.md) — local-first data policy
- [LICENSE](LICENSE) — MIT
