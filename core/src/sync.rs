//! Experimental, bookmark-only sync model. No browser state or credentials are captured.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_ENTRIES: usize = 10_000;
pub const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncError {
    Invalid, DifferentVault, DivergentRevision, Limit, Crypto, Io,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    pub counter: u64,
    pub device: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bookmark {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub revision: Revision,
    // None is an explicit deletion; absent records are not deletions.
    pub bookmark: Option<Bookmark>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    pub vault_id: String,
    pub records: BTreeMap<String, Record>,
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 &&
        id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_bookmark(b: &Bookmark) -> bool {
    if b.title.len() > 4096 || b.url.len() > 16384 ||
        b.url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let Some(rest) = b.url.strip_prefix("https://").or_else(|| b.url.strip_prefix("http://")) else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    !authority.is_empty() && !authority.contains('@') && !authority.contains('\\')
}

impl Manifest {
    pub fn new(vault_id: String) -> Result<Self, SyncError> {
        let m = Self { version: 1, vault_id, records: BTreeMap::new() };
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<(), SyncError> {
        if self.version != 1 || !valid_id(&self.vault_id) {
            return Err(SyncError::Invalid);
        }
        if self.records.len() > MAX_ENTRIES {
            return Err(SyncError::Limit);
        }
        for (id, record) in &self.records {
            if !valid_id(id) || !valid_id(&record.revision.device) ||
                record.revision.counter == 0 ||
                record.bookmark.as_ref().is_some_and(|b| !valid_bookmark(b)) {
                return Err(SyncError::Invalid);
            }
        }
        Ok(())
    }

    pub fn next_revision(&self, device: &str) -> Result<Revision, SyncError> {
        self.validate()?;
        if !valid_id(device) { return Err(SyncError::Invalid); }
        let counter = self.records.values().map(|r| r.revision.counter)
            .max().unwrap_or(0).checked_add(1).ok_or(SyncError::Limit)?;
        Ok(Revision { counter, device: device.to_owned() })
    }

    pub fn merge(&self, other: &Self) -> Result<Self, SyncError> {
        self.validate()?;
        other.validate()?;
        if self.vault_id != other.vault_id { return Err(SyncError::DifferentVault); }
        let mut merged = self.clone();
        for (id, incoming) in &other.records {
            if let Some(current) = merged.records.get(id) {
                match incoming.revision.cmp(&current.revision) {
                    std::cmp::Ordering::Less => continue,
                    std::cmp::Ordering::Equal => {
                        if current != incoming { return Err(SyncError::DivergentRevision); }
                        continue;
                    }
                    std::cmp::Ordering::Greater => {}
                }
            }
            merged.records.insert(id.clone(), incoming.clone());
            if merged.records.len() > MAX_ENTRIES { return Err(SyncError::Limit); }
        }
        Ok(merged)
    }
}

/// Provider identifiers are configuration metadata, not evidence of connectivity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    GoogleDrive, OneDrive, IcloudDrive, Dropbox, Sftp, Ftps, Ftp, Smb, Nfs, Webdav, LocalFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport { OAuthApi, MountedFolder, Sftp, Ftps, LegacyFtp, Webdav }

impl Provider {
    pub fn transport(self) -> Transport {
        match self {
            Self::GoogleDrive | Self::OneDrive | Self::Dropbox => Transport::OAuthApi,
            Self::IcloudDrive | Self::Smb | Self::Nfs | Self::LocalFolder => Transport::MountedFolder,
            Self::Sftp => Transport::Sftp,
            Self::Ftps => Transport::Ftps,
            Self::Ftp => Transport::LegacyFtp,
            Self::Webdav => Transport::Webdav,
        }
    }
}

#[cfg(feature = "sync-crypto")]
pub mod sealed;
#[cfg(feature = "sync-crypto")]
pub mod engine;
#[cfg(feature = "sync-keyring")]
pub mod keyvault;
#[cfg(feature = "sync-ffi")]
pub mod native;
#[cfg(feature = "sync-crypto")]
pub mod oauth;
#[cfg(feature = "sync-network")]
pub mod cloud;

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest(device: &str, counter: u64, deleted: bool) -> Manifest {
        let mut m = Manifest::new("vault".into()).unwrap();
        m.records.insert("bookmark".into(), Record {
            revision: Revision { counter, device: device.into() },
            bookmark: if deleted { None } else { Some(Bookmark {
                title: "Example".into(), url: "https://example.com/".into(),
            }) },
        });
        m
    }
    #[test]
    fn merge_is_deterministic_and_preserves_deletion() {
        let a = manifest("a", 1, false);
        let b = manifest("b", 1, true);
        let merged = a.merge(&b).unwrap();
        assert_eq!(merged, b.merge(&a).unwrap());
        assert_eq!(merged, merged.merge(&merged).unwrap());
        assert!(merged.records["bookmark"].bookmark.is_none());
        assert_eq!(merged, merged.merge(&Manifest::new("vault".into()).unwrap()).unwrap());
        assert_eq!(merged.next_revision("c").unwrap().counter, 2);
    }
    #[test]
    fn rejects_revision_collision_and_foreign_vault() {
        let a = manifest("a", 1, false);
        assert_eq!(a.merge(&manifest("a", 1, true)), Err(SyncError::DivergentRevision));
        assert_eq!(a.merge(&Manifest::new("other".into()).unwrap()), Err(SyncError::DifferentVault));
    }
    #[test]
    fn rejects_unsafe_bookmark_urls() {
        let mut m = manifest("a", 1, false);
        for url in ["file:///private", "https://user:secret@example.com", "javascript:alert(1)"] {
            m.records.get_mut("bookmark").unwrap().bookmark.as_mut().unwrap().url = url.into();
            assert_eq!(m.validate(), Err(SyncError::Invalid));
        }
    }
    #[test]
    fn provider_wire_ids_are_stable() {
        assert_eq!(serde_json::to_string(&Provider::OneDrive).unwrap(), "\"one_drive\"");
        assert_eq!(Provider::Ftp.transport(), Transport::LegacyFtp);
        assert_eq!(Provider::Nfs.transport(), Transport::MountedFolder);
    }
}
