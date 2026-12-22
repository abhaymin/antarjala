//! In-process native ABI for explicit mounted-folder sync. Not registered in agent RPC.
//! The caller owns and validates the selected folder, manifest capture and user consent.
use super::{engine, keyvault, sealed::LocalFolder, Manifest, MAX_BYTES};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{ffi::{c_char, CString}, path::Path, panic::{catch_unwind, AssertUnwindSafe}};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    folder: String,
    manifest: Manifest,
}

fn run(input: &[u8]) -> Value {
    let Ok(req) = serde_json::from_slice::<Request>(input) else { return json!({"ok":false,"error":"invalid_request"}); };
    if req.folder.is_empty() || req.folder.len() > 4096 || !Path::new(&req.folder).is_absolute() {
        return json!({"ok":false,"error":"invalid_folder"});
    }
    if req.manifest.validate().is_err() { return json!({"ok":false,"error":"invalid_manifest"}); }
    let Ok(key) = keyvault::load(&req.manifest.vault_id) else { return json!({"ok":false,"error":"vault_key_unavailable"}); };
    let Ok(folder) = LocalFolder::new(Path::new(&req.folder)) else { return json!({"ok":false,"error":"folder_unavailable"}); };
    match engine::sync_once(&folder, &req.manifest, key.as_bytes(), || false) {
        Ok(result) => json!({"ok":true,"manifest":result.manifest,"scanned":result.scanned,"published":result.published.is_some()}),
        Err(_) => json!({"ok":false,"error":"sync_failed"}),
    }
}

fn response(value: Value) -> *mut c_char {
    CString::new(value.to_string()).map_or(std::ptr::null_mut(), CString::into_raw)
}

/// Create a fresh random vault key in the OS keyring. Explicit user action only.
/// Never invoke to recover an existing vault. Return an owned JSON C string.
#[no_mangle]
pub extern "C" fn antarjala_sync_create_vault_v1() -> *mut c_char {
    let result = catch_unwind(|| match keyvault::create() {
        Ok((id, _key)) => json!({"ok":true,"vault_id":id}),
        Err(_) => json!({"ok":false,"error":"vault_create_failed"}),
    });
    response(result.unwrap_or_else(|_| json!({"ok":false,"error":"internal"})))
}

/// Input: UTF-8 JSON bytes, not NUL-terminated. Returns an owned JSON C string.
/// Blocking, run off the UI thread. The caller must serialize per-profile writes.
///
/// # Safety
/// The non-null input pointer must designate len initialized, readable bytes for
/// the entire call. Only the matching free function may release returned pointers.
#[no_mangle]
pub unsafe extern "C" fn antarjala_sync_mounted_v1(input: *const u8, len: usize) -> *mut c_char {
    if input.is_null() || len == 0 || len > MAX_BYTES + 8192 {
        return response(json!({"ok":false,"error":"invalid_request"}));
    }
    let value = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: the caller promises a readable slice; length is bounded above.
        run(unsafe { std::slice::from_raw_parts(input, len) })
    }));
    response(value.unwrap_or_else(|_| json!({"ok":false,"error":"internal"})))
}

/// # Safety
/// p must be null or a still-owned pointer returned by the ABI above, exactly once.
#[no_mangle]
pub unsafe extern "C" fn antarjala_sync_free_v1(p: *mut c_char) {
    if !p.is_null() {
        // SAFETY: ABI ownership contract.
        drop(unsafe { CString::from_raw(p) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_input_rejected_before_keyring_access() {
        assert_eq!(run(b"not-json")["error"], "invalid_request");
        let request = br#"{"folder":"relative","manifest":{"version":1,"vault_id":"vault","records":{}}}"#;
        assert_eq!(run(request)["error"], "invalid_folder");
        let pointer = unsafe { antarjala_sync_mounted_v1(std::ptr::null(), 10) };
        assert!(!pointer.is_null());
        unsafe { antarjala_sync_free_v1(pointer) };
    }
}
