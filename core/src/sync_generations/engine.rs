//! One explicit, bounded sync pass. No background scheduling or live browser capture.
//! The caller retains its original manifest until this returns successfully.
use super::{sealed::{LocalFolder, SealedBlob}, Manifest, SyncError};

pub trait Store {
    type Error;
    fn list(&self) -> Result<Vec<String>, Self::Error>;
    fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, Self::Error>;
    fn publish(&self, blob: &SealedBlob) -> Result<String, Self::Error>;
}

impl Store for LocalFolder {
    type Error = SyncError;
    fn list(&self) -> Result<Vec<String>, Self::Error> { LocalFolder::list(self) }
    fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, Self::Error> { LocalFolder::read(self, id, key) }
    fn publish(&self, blob: &SealedBlob) -> Result<String, Self::Error> { LocalFolder::publish(self, blob) }
}

#[derive(Debug, PartialEq, Eq)]
pub enum RunError<E> { Store(E), Model(SyncError), Cancelled, TooManyObjects, Verification }

#[derive(Debug, PartialEq, Eq)]
pub struct RunResult {
    pub manifest: Manifest,
    pub scanned: usize,
    pub published: Option<String>,
}

/// Dedicated directory/app folder per vault. Never delete remote objects. Any unreadable,
/// foreign-vault or conflicting generation aborts the pass; do not silently skip it.
/// Cancellation is cooperative between operations, not during an HTTP request.
pub fn sync_once<S: Store>(
    store: &S, local: &Manifest, key: &[u8; 32], cancelled: impl Fn() -> bool,
) -> Result<RunResult, RunError<S::Error>> {
    if cancelled() { return Err(RunError::Cancelled); }
    local.validate().map_err(RunError::Model)?;
    let mut ids = store.list().map_err(RunError::Store)?;
    ids.sort_unstable();
    ids.dedup();
    // Fail closed before unbounded download work. Compaction requires its own design.
    if ids.len() > 128 { return Err(RunError::TooManyObjects); }
    let mut merged = local.clone();
    let mut remote: Option<Manifest> = None;
    for id in &ids {
        if cancelled() { return Err(RunError::Cancelled); }
        let item = store.read(id, key).map_err(RunError::Store)?;
        merged = merged.merge(&item).map_err(RunError::Model)?;
        if serde_json::to_vec(&merged).map_err(|_| RunError::Model(SyncError::Invalid))?.len() > super::MAX_BYTES {
            return Err(RunError::Model(SyncError::Limit));
        }
        remote = Some(match remote {
            None => item,
            Some(previous) => previous.merge(&item).map_err(RunError::Model)?,
        });
    }
    if cancelled() { return Err(RunError::Cancelled); }
    // If the remote union already represents every record, no new write is needed.
    let published = if remote.as_ref() == Some(&merged) {
        None
    } else {
        let blob = SealedBlob::seal(&merged, key).map_err(RunError::Model)?;
        let id = store.publish(&blob).map_err(RunError::Store)?;
        // A cancellation or verification failure may leave a valid orphaned generation.
        if cancelled() { return Err(RunError::Cancelled); }
        let verified = store.read(&id, key).map_err(RunError::Store)?;
        if verified != merged { return Err(RunError::Verification); }
        Some(id)
    };
    if cancelled() { return Err(RunError::Cancelled); }
    Ok(RunResult { manifest: merged, scanned: ids.len(), published })
}

#[cfg(feature = "sync-network")]
mod cloud {
    use super::*;
    use crate::sync_generations::cloud::{CloudError, Dropbox, GoogleDrive, OneDrive};

    impl Store for Dropbox<'_> {
        type Error = CloudError;
        fn list(&self) -> Result<Vec<String>, Self::Error> { Dropbox::list(self) }
        fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, Self::Error> { Dropbox::read(self, id, key) }
        fn publish(&self, blob: &SealedBlob) -> Result<String, Self::Error> { Dropbox::publish(self, blob) }
    }

    impl Store for GoogleDrive<'_> {
        type Error = CloudError;
        fn list(&self) -> Result<Vec<String>, Self::Error> {
            Ok(GoogleDrive::list(self)?.into_iter().map(|o| o.id).collect())
        }
        fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, Self::Error> { GoogleDrive::read(self, id, key) }
        fn publish(&self, blob: &SealedBlob) -> Result<String, Self::Error> { Ok(GoogleDrive::publish(self, blob)?.id) }
    }

    impl Store for OneDrive<'_> {
        type Error = CloudError;
        fn list(&self) -> Result<Vec<String>, Self::Error> {
            Ok(OneDrive::list(self)?.into_iter().map(|o| o.id).collect())
        }
        fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, Self::Error> { OneDrive::read(self, id, key) }
        fn publish(&self, blob: &SealedBlob) -> Result<String, Self::Error> { Ok(OneDrive::publish(self, blob)?.id) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync_generations::{Bookmark, Record, Revision};
    use std::{cell::RefCell, collections::BTreeMap};

    #[derive(Default)]
    struct Memory(RefCell<BTreeMap<String, Vec<u8>>>);
    impl Store for Memory {
        type Error = SyncError;
        fn list(&self) -> Result<Vec<String>, SyncError> { Ok(self.0.borrow().keys().cloned().collect()) }
        fn read(&self, id: &str, key: &[u8; 32]) -> Result<Manifest, SyncError> {
            let data = self.0.borrow();
            SealedBlob::open(data.get(id).ok_or(SyncError::Io)?, key)
        }
        fn publish(&self, blob: &SealedBlob) -> Result<String, SyncError> {
            let mut data = self.0.borrow_mut();
            let id = data.len().to_string();
            data.insert(id.clone(), blob.as_bytes().to_vec());
            Ok(id)
        }
    }
    fn edit(device: &str, id: &str) -> Manifest {
        let mut m = Manifest::new("vault".into()).unwrap();
        m.records.insert(id.into(), Record {
            revision: Revision { counter: 1, device: device.into() },
            bookmark: Some(Bookmark { title: id.into(), url: "https://example.com".into() }),
        });
        m
    }
    #[test]
    fn two_devices_converge_and_unchanged_pass_is_read_only() {
        let store = Memory::default();
        let key = [7; 32];
        let a = edit("a", "first");
        let b = edit("b", "second");
        assert!(sync_once(&store, &a, &key, || false).unwrap().published.is_some());
        let merged = sync_once(&store, &b, &key, || false).unwrap();
        assert_eq!(merged.manifest.records.len(), 2);
        let result = sync_once(&store, &a, &key, || false).unwrap();
        assert_eq!(result.manifest, merged.manifest);
        assert!(result.published.is_none());
        assert_eq!(store.0.borrow().len(), 2);
    }
    #[test]
    fn bad_object_aborts_without_writing_and_cancellation_is_respected() {
        let store = Memory::default();
        let a = edit("a", "first");
        store.0.borrow_mut().insert("bad".into(), vec![0; 128]);
        assert!(sync_once(&store, &a, &[7; 32], || false).is_err());
        assert_eq!(store.0.borrow().len(), 1);
        assert_eq!(sync_once(&store, &a, &[7; 32], || true), Err(RunError::Cancelled));
    }
}
