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

## Experimental implementation increment

The Rust core now includes a bookmark-only versioned manifest, logical revisions,
explicit deletion tombstones and deterministic merge. The opt-in
`sync-crypto` feature adds an authenticated AES-256-GCM envelope with per-object
random HKDF salt and nonce, plus immutable publication to an explicitly selected
local directory using hard links (unsupported filesystems fail closed). Stage 2
preparation adds randomized OAuth S256 PKCE/state generation and provider
binding. The VLang catalog mirrors the Rust provider identifiers and transport
categories; it is not yet connected to Rust through FFI.

**Not production ready:** no account registration, authorization URL/callback or
token exchange, cloud requests, keyring/password KDF, key recovery, sync worker,
remote discovery, replay detection, live browser capture or settings UI. The
folder prototype requires a trusted directory, does not guarantee crash
durability or support every mounted filesystem, and does not mount NAS/cloud
shares. It does not accept passwords as vault keys. No provider has passed the
acceptance gates; no live data is synchronized. Future capture must enforce
private-data and sensitive URL exclusions separately.

Verification to run: `cargo test -p antarjala-core --features sync-crypto --locked`
from Antarjāla and `v test sync_provider_test.v` from Jñānadvāra.
Tests were authored but not executed in the development environment.
### Stage 2 native network prototype

The optional `sync-network` Rust feature adds provider-specific authorization
URLs and code exchange/refresh over HTTPS for Google Drive, personal OneDrive,
and Dropbox. It restricts desktop callbacks to explicit loopback origins, binds
state and redirect path, and expires pending attempts after ten minutes. The
caller must bind a loopback listener and use an external system browser; neither
is wired yet. Provider registrations are required; for Dropbox select App Folder
access, for Google register a desktop client, and for OneDrive register a public
client supporting personal accounts. Never supply a confidential web-client secret.
Tokens are in-memory only; account identity binding, OS keyring, revocation,
cancellation, retry policy, logging audit, and secret-memory handling remain open.

Dropbox implements bounded listing, immutable random-name upload and authenticated
download of sealed bookmark manifests. No other cloud file-transfer adapter yet.
Dropbox app registration and granted scopes must be independently verified; no
live tests, automated reconciliation, data migration, or connected UI. HTTP redirects
are not followed; TLS uses the platform verifier and ring. Network calls block
and must never run on the UI thread. Unknown upload outcomes can leave orphaned
encrypted objects; do not automatically delete or overwrite any remote object.
Tests: `cargo test -p antarjala-core --features sync-network --locked`.
Source tests authored; not yet compiled or run.
### Cloud transfer and reconciliation increment

The `sync-network` prototype now includes Google Drive appDataFolder listing,
resumable creation and authenticated download; personal OneDrive app-root listing,
conflict-failing upload sessions and authenticated download; and the existing
Dropbox adapter. OneDrive preauthenticated transfer URLs are restricted to the
documented consumer hosts and never receive the Graph bearer. Unknown hosts,
permissions, partial writes and incomplete pagination fail closed. Google upload
uses a single final range of a resumable session. No live provider account has
validated these endpoints/scopes; in particular OneDrive upload-session permission
compatibility and alternate transfer hosts must be tested. No broad scope fallback.

The `sync-crypto` engine offers an explicit bounded merge pass over all three
cloud adapters or a selected trusted mounted folder (including iCloud Drive,
SMB and NFS where mounted and supporting hard links). It merges encrypted
bookmark generations, verifies new writes by rereading, never treats absence as
deletion, and returns the merged manifest only on success. Cancellation is
cooperative between I/O calls. Separate directories/accounts per vault are
required. Limit is 128 complete generations per pass; safe compaction, replay
protection, full crash durability, keyring, app capture, FFI, UI and direct
SSH/FTP/WebDAV adapters remain open. No cloud/NAS connection is marked ready.
Tests cover two-device convergence and failure/cancellation; not yet executed.

HTTPS WebDAV also has a prototype adapter with explicit collection URL and in-memory Basic credentials, bounded Depth:1 listing, conditional create and authenticated encrypted read. No plaintext HTTP or redirect handling, no collection creation, no credential persistence. It requires a server honoring HTTP conditional writes and must be tested against actual NAS implementations. Direct SSH/FTP remain pending.

The optional `sync-keyring` feature adds a dedicated OS keyring namespace for random 256-bit vault keys, explicit creation/import, zeroizing owned key buffers, and lookup without accidental replacement on error. Platform keyring availability and explicit import/recovery flow remain untested. The import operation requires a single profile writer; OS keyring APIs lack a portable atomic create-if-absent operation. OAuth/NAS credential persistence, password KDF and recovery UI are still pending.

An opt-in `sync-ffi` native in-process ABI (`antarjala_sync_create_vault_v1`, `antarjala_sync_mounted_v1`, `antarjala_sync_free_v1`) lets VLang invoke explicit mounted-folder passes using a key stored in the OS keyring. It accepts bounded UTF-8 JSON, returns owned JSON with coarse errors, and never returns the raw key. The first adapter is not wired to live browser state; call off the UI thread, only after user opt-in, and serialize profile writes. Build/test the ABI before enabling in either application. Cloud/NAS credential setup through this ABI remains pending.
