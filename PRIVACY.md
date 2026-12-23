# Privacy policy

Antarjāla has no project-operated backend server, no user account, and no telemetry.

## What stays on your device
- History, bookmarks, open tabs, reading progress, site preferences, and downloads stay inside your local app data folder (`~/.local/share/antarjala` on Linux, `~/Library/Application Support/antarjala` on macOS, `%APPDATA%\antarjala` on Windows, or the sandboxed app directory on Android and iOS).
- Local passwords (`vault.enc`) and API or sync keys (`ai.key`, `sync.key`) stay on your device with owner-only permissions (`0600` on Unix).

## Optional network features (off until you enable them)
- Bitwarden and Vaultwarden connect directly from your device to the server URL you choose (`vault.bitwarden.com`, `vault.bitwarden.eu`, or a self-hosted Vaultwarden instance).
- Encrypted sync writes end-to-end encrypted snapshots only to the destination you configure: a synced Folder, Google Drive, OneDrive, iCloud+, Dropbox, WebDAV, SSH/SFTP, FTP/FTPS, SMB, or NFS.
- The AI assistant sends extracted page text only when you click Summarize page, Compare tabs, Ask, or Tidy tabs, directly to the provider you choose. Local Ollama keeps traffic on your machine.
- Password breach checking (Have I Been Pwned) runs only when you click Check breaches (HIBP). It computes a SHA-1 hash on your device and sends only the first 5 characters to `api.pwnedpasswords.com` with `Add-Padding: true`. Your passwords and full hashes never leave your device.
- Translate Page opens the current URL in Google's website translator when you invoke it.
- The Chrome Web Store is contacted directly when you open or install an extension from the store.
