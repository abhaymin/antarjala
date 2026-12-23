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

## Desktop download checks

Downloads stay on the machine. Only an explicit **Send SHA-256 to VirusTotal** click requests a file report. This discloses a fingerprint that can identify the file, your IP address and account to VirusTotal. The request contains no file content, original URL, path or browser cookies. Private downloads and private tabs are excluded.

For a licensed account, provision a password entry in the OS credential store with service `antarjala.virustotal` and account `api-v3`. The password is the API key. Removing the entry disables requests. Never put a key in the source, profile or sync folder. Review [VirusTotal's usage terms](https://docs.virustotal.com/reference/public-vs-premium-api) before enabling the feature. Public keys are restricted to noncommercial use and subject to quotas. No key is bundled.

On Linux, installing ClamAV with current signatures at the conventional executable path `/usr/bin/clamscan` enables **Scan locally**. This separate action works offline. Results apply to the file at check time. Missing reports, errors and zero detections never establish that a file is safe.

Only common document and media types are eligible for direct opening. Review other files in the file manager. A detection blocks the download row's open action for this session. This does not quarantine or delete files, prevent opening them elsewhere, or guarantee that file contents stay unchanged.

## Hybrid TLS

Desktop Rust downloads prefer X25519MLKEM768 through rustls and allow classical fallback for compatibility. Core clients using the selected provider share this preference. Native web views, standalone mobile builds, external SSH clients and mounted shares have independent transport policies. This does not change saved data formats or provide post-quantum authentication.
