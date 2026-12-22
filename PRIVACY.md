# Privacy Policy

Antarjāla has **no project-operated backend server, no user account, and no telemetry**.

## What Stays on Your Device
- History, bookmarks, open tabs, reading progress, site preferences, and downloads stay inside your local app data folder (`~/.local/share/antarjala` on Linux, `~/Library/Application Support/antarjala` on macOS, `%APPDATA%\antarjala` on Windows, or the sandboxed app directory on Android/iOS).
- Local passwords (`vault.enc`) and API/sync keys (`ai.key`, `sync.key`) stay on your device with owner-only permissions (`0600` on Unix).

## Optional Network Features (Only When Enabled by You)
- **Bitwarden / Vaultwarden:** Connects directly from your device to the server URL you choose (`vault.bitwarden.com`, `vault.bitwarden.eu`, or your self-hosted Vaultwarden instance).
- **Encrypted Sync:** Writes end-to-end encrypted snapshots only to the folder or WebDAV server you configure.
- **AI Assistant:** Sends extracted page text only when you click **Summarize page**, **Ask**, or **Tidy tabs**, directly to the provider you choose (local Ollama keeps traffic on your machine).
- **Translate Page:** Opens the current URL in Google's website translator when invoked.
- **Chrome Web Store:** Connects directly when you open or install an extension from the store.
