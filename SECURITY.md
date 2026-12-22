# Security policy

## Protections

- The local vault (`vault.enc`) uses Argon2id key derivation and Bitwarden CipherString Type 2 (AES-256-CBC + HMAC-SHA256 verified in constant time before decryption). Keys are zeroized in memory on lock.
- The direct Bitwarden and Vaultwarden client handles prelogin, PBKDF2-SHA256 or Argon2id KDF, HKDF-Expand-only key stretch, RSA-OAEP organization key unwrap, and TLS verification via `rustls` + `ring`, with optional custom root CA PEM for self-hosted servers.
- Sync snapshots are encrypted on-device with Argon2id + CipherString Type 2 before writing to disk or uploading to Folder, Google Drive, OneDrive, iCloud+, Dropbox, WebDAV, SSH/SFTP, FTP/FTPS, SMB, or NFS. Passphrases, OAuth tokens, and passwords are stored only in owner-only `sync.key` (`0600` on Unix) and never serialized in `settings.json`.
- Master passwords, 2FA codes, sync passphrases, server passwords, and AI API keys (`ai.key`) stay out of `settings.json`. Sensitive desktop inputs clear immediately on submit.
- Autofill refuses non-HTTPS origins by default, except loopback (`localhost`, `127.0.0.1`, `[::1]`).
- The built-in MCP server is off by default. When enabled, it blocks private tabs, `search://` pages, `chrome-extension://` pages, `file://` and `javascript:` URLs, and password or payment inputs. Page content is wrapped in `<untrusted_page_content>` tags.

## Reporting a vulnerability

Report security issues privately through GitHub Security Advisories for this repository instead of opening a public issue. Include reproduction steps, platform and version, and potential impact. We will acknowledge reports within 72 hours and coordinate a fix before public disclosure.

## Auditing

Run automated checks locally before release:
```bash
cargo test --workspace
cargo audit
```
