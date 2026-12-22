# Synchronization: user-owned cloud storage and NAS

Status: required design; no provider is implemented or certified by this document.

Applies equally to Antarjāla (Rust) and Jñānadvāra (VLang). First-party synchronization logic must be Rust or VLang, preferably a shared Rust core exposed to VLang via a narrow native FFI. Platform file pickers, OS credential stores and mounted network filesystems are permitted platform dependencies. No project-operated server, remote database or browser-account service.

## Required storage adapters

| Provider | Connection | Authentication and boundaries |
| --- | --- | --- |
| Google Drive | Drive API; optional mounted Drive folder | OAuth authorization code with PKCE; prefer app-specific scope, or user-authorized file scope for a visible export folder. |
| Microsoft OneDrive | Microsoft Graph; optional synced folder | OAuth authorization code with PKCE; prefer app-folder permission and validate supported account types. |
| iCloud+ (iCloud Drive) | User-authorized iCloud Drive folder/file provider or native Apple container; Windows iCloud Drive folder | OS-managed Apple authentication. Linux and Android require an actually available, authorized filesystem/file-provider route; do not collect Apple passwords, session cookies or depend on undocumented web APIs. Show unavailable where no supported route exists. |
| Dropbox | Dropbox API; optional synced folder | OAuth authorization code with PKCE, App Folder access and minimal file metadata/content scopes. |
| Local NAS via SSH | SFTP subsystem over SSH | Verify host key before transfers; support key/passphrase and password auth where policy permits; no arbitrary remote shell commands. |
| Local NAS via FTP | FTPS preferred; FTP explicit legacy mode only | Validate TLS certificates for FTPS. FTP credentials and network metadata are unencrypted; disable by default, require a clear warning and confirmation, and restrict to trusted local networks. Payload is still encrypted before transfer. |
| Local NAS via SMB | SMB 2/3 mounted share; optional native SMB client later | OS-managed credentials; prefer SMB 3 encryption where supported; do not support SMB1. |
| Local NAS via NFS | OS-mounted NFS export | OS-managed mount/authentication, preferably NFSv4 and Kerberos where available; require selected directory and appropriate filesystem permissions. No root privileges requested by the browser. |
| Local NAS via WebDAV | HTTPS WebDAV | TLS certificate verification and dedicated account or token. HTTP requires explicit legacy opt-in. |
| Local folder | User-selected filesystem directory | Local permissions. Useful as a backup or test transport. |

For API providers, register public native clients and obtain required provider consent/verification; never embed confidential client secrets. Keep refresh tokens and NAS credentials in the local OS credential store, not sync files, source code, logs or agent-accessible IPC.

iCloud+ is the subscription tier; the relevant storage service is iCloud Drive. Do not claim a direct iCloud Drive REST adapter for every OS.

## Sync behaviour

- Off by default. Settings > Sync offers provider, Add connection, Test connection, Choose folder, Sync now, Pause, Disconnect, device list, last success, next attempt, progress and a concise error. Do not display connected unless a real authenticated read/write probe succeeds.
- First release: one selected primary location per profile, optional independently encrypted backup destinations (not simultaneous multi-master provider replication). Multiple providers can be added and switched deliberately after a verified copy. Never delete a remote dataset on disconnect or provider change without explicit separate confirmation.
- Use opaque per-device records and versioned manifests. Authenticate and decrypt before merge; merge stable IDs, logical revisions and deletion tombstones deterministically. Keep local edits during outages; don't interpret absence, partial downloads or corrupted objects as deletion. Publish via provider-supported atomic/revision-aware operations or immutable generations and validated manifests; verify checksums and handle concurrent updates. Reconcile after an interrupted write.
- Include opt-in categories: bookmarks, pins, tab groups, workspaces, ordinary open tabs, preferences, history (off by default), and the separately encrypted browser vault after its security review. Sync only user-approved extension IDs/preferences; never automatically run executable extension content from remote storage.
- Exclude private tabs/history/downloads, website cookies, browsing session tokens, passwords in plaintext, OAuth/NAS secrets, autofill pending data, local filesystem paths, temporary files, and browser executable/script payloads. Remote storage is untrusted; never execute downloaded data.
- Use a versioned authenticated encryption format with audited Rust cryptography, random nonces, a master-password KDF (Argon2id with recorded parameters and per-vault salt) and OS keyring integration. Separate encryption/authentication keys and per-device credentials as appropriate. No homemade crypto. All bytes containing user data must be encrypted before entering any adapter, including mounted local/NAS storage; encrypt manifests containing sensitive metadata. Document recovery, revocation, key rotation, limits and threat model before shipping. No pretend revocation of already-copied offline data.
- All I/O runs asynchronously off the UI thread. Respect explicit sync frequency, metered-network preferences, retries with exponential backoff, provider quotas, cancellation and offline mode. No silent data loss.

## Implementation sequence and acceptance gates

1. Shared Rust sync model, versioned envelope, credential interface, deterministic merge and filesystem adapter; expose explicit safe operations via VLang FFI. Test two devices, conflict, tamper, wrong key, interrupted writes, private-data exclusion, restore and offline recovery.
2. Google Drive, OneDrive, Dropbox API adapters with OAuth/PKCE; verify least privilege, cancellation, expiry/revocation, refresh, quota and account/provider mismatch; test against controlled accounts with no real user browsing data.
3. iCloud Drive and platform file-provider integration, including availability and placeholder/offline handling. Windows/macOS and authorized mounted folders only where supported.
4. SFTP and FTPS/legacy FTP adapters; verify host keys and TLS validation, connection failure handling and restricted legacy opt-in. SMB/NFS mounted-share support and WebDAV; test NAS permission errors and concurrent writes.
5. Native Rust/VLang Settings UI, cross-device tests and compatibility matrix; audit data/credential exclusions, release only passing adapters. Do not mark unavailable, untested or stubbed providers as supported.

## References

- Google: https://developers.google.com/workspace/drive/api/guides/appdata and https://developers.google.com/workspace/drive/api/guides/api-specific-auth
- Microsoft: https://learn.microsoft.com/en-us/graph/onedrive-sharepoint-appfolder
- Dropbox: https://developers.dropbox.com/oauth-guide
- Apple: https://support.apple.com/en-in/118443 and https://developer.apple.com/documentation/uikit/providing-access-to-directories

## Compatibility of the experimental bookmark bridge

The desktop and phone clients continue to use the existing `sync`, `sync_cloud`
and `sync_nas` modules with per-device `.enc` snapshots. Their configuration,
credential handling and on-disk format are unchanged.

The optional `sync_generations` module is a separate bookmark-only prototype.
Its `.sync` files use random names and keys. They cannot be imported as
`.enc` snapshots. Use a separate test directory and vault. There is no automatic
migration or fallback between formats. The VLang bridge targets only this
prototype. Enabling it does not change the active browser's credential storage.

- `sync-crypto` enables manifests, encryption and bounded reconciliation.
- `sync-network` adds Google Drive, OneDrive Personal, Dropbox and HTTPS WebDAV.
- `sync-keyring` stores the prototype vault key in the OS keyring.
- `sync-ffi` exposes vault creation and mounted-folder sync to trusted native callers.

Run `cargo test -p antarjala-core --features sync-network,sync-ffi --locked`
and build the shared library with
`cargo rustc -p antarjala-core --features sync-ffi --lib --crate-type cdylib --locked`.
The caller must serialize profile writes, enforce privacy exclusions, and run
blocking calls off the UI thread. Mounted folders require hard links. The engine
stops above 128 generations. Key recovery, compaction, replay protection and
live provider testing remain outstanding for the prototype.
