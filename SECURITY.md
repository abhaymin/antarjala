# Security Policy

## Threat Model & Protections

- **Encrypted local vault (`vault.enc`):** Uses Argon2id key derivation and Bitwarden CipherString Type 2 (AES-256-CBC + HMAC-SHA256 verified in constant time before decryption). Memory is zeroized on lock via `zeroize`.
- **Direct Bitwarden / Vaultwarden client:** Implements native prelogin, PBKDF2-SHA256 / Argon2id KDF, HKDF-Expand-only key stretch, RSA-OAEP org key unwrap, and TLS verification via `rustls` + `ring` (with optional custom root CA PEM for self-hosted servers).
- **Zero-server encrypted sync:** Snapshots are encrypted on-device with Argon2id + CipherString Type 2 before writing to disk or uploading to WebDAV. Passphrases and WebDAV passwords are stored only in private `sync.key` (`0600` on Unix) and never serialized in `settings.json`.
- **Private credentials:** Master passwords, 2FA codes, sync passphrases, WebDAV passwords, and AI API keys (`ai.key`) are never stored in `settings.json` and sensitive desktop inputs are cleared immediately upon submit.
- **HTTPS-only autofill:** Autofill refuses non-HTTPS origins by default (loopback `localhost` / `127.0.0.1` / `[::1]` excepted).
- **MCP agent firewall:** The built-in MCP server is **off by default**. When enabled, it excludes private tabs, `search://` pages, `chrome-extension://` pages, `file://` / `javascript:` URLs, and `<input type="password">` / payment autocomplete inputs. Page content is wrapped in `<untrusted_page_content>` framing.

## Reporting a Vulnerability

Please report security issues privately through GitHub Security Advisories for this repository instead of opening a public issue. Include reproduction steps, platform/version, and potential impact. We will acknowledge reports within 72 hours and coordinate a fix before public disclosure.

## Auditing

Run automated checks locally before release:
```bash
cargo test --workspace
cargo audit
```
