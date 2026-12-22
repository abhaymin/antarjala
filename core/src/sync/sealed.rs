//! Opt-in experimental envelope. The caller must supply a random 256-bit vault key.
//! This is not a password KDF, OS keyring, or production key lifecycle.
use super::{Manifest, SyncError, MAX_BYTES};
use ring::{aead, hkdf, rand::{SecureRandom, SystemRandom}};
use std::{fs::{self, File, OpenOptions}, io::{Read, Write}, path::{Path, PathBuf}};

const MAGIC: &[u8; 8] = b"ASYN0001";
const HEADER: usize = 8 + 32 + 12;
const TAG_LEN: usize = 16;
pub(crate) const MAX_BLOB: usize = MAX_BYTES + HEADER + TAG_LEN;

pub struct SealedBlob(Vec<u8>);

fn derive_key(master: &[u8; 32], salt: &[u8]) -> Result<aead::LessSafeKey, SyncError> {
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(master);
    let info: [&[u8]; 1] = [b"antarjala-sync-envelope-v1"];
    let okm = prk.expand(&info, &aead::AES_256_GCM).map_err(|_| SyncError::Crypto)?;
    Ok(aead::LessSafeKey::new(aead::UnboundKey::from(okm)))
}

fn nonce(header: &[u8]) -> Result<aead::Nonce, SyncError> {
    aead::Nonce::try_assume_unique_for_key(&header[40..52]).map_err(|_| SyncError::Crypto)
}

impl SealedBlob {
    pub fn seal(manifest: &Manifest, master: &[u8; 32]) -> Result<Self, SyncError> {
        manifest.validate()?;
        let mut plaintext = serde_json::to_vec(manifest).map_err(|_| SyncError::Invalid)?;
        if plaintext.len() > MAX_BYTES { return Err(SyncError::Limit); }
        let mut header = [0; HEADER];
        header[..8].copy_from_slice(MAGIC);
        SystemRandom::new().fill(&mut header[8..]).map_err(|_| SyncError::Crypto)?;
        let key = derive_key(master, &header[8..40])?;
        key.seal_in_place_append_tag(nonce(&header)?, aead::Aad::from(&header), &mut plaintext)
            .map_err(|_| SyncError::Crypto)?;
        let mut bytes = header.to_vec();
        bytes.extend_from_slice(&plaintext);
        Ok(Self(bytes))
    }

    pub fn as_bytes(&self) -> &[u8] { &self.0 }

    /// Authenticate downloaded bytes before deserializing or merging.
    pub fn open(bytes: &[u8], master: &[u8; 32]) -> Result<Manifest, SyncError> {
        if bytes.len() < HEADER + TAG_LEN || bytes.len() > MAX_BLOB ||
            &bytes[..8] != MAGIC {
            return Err(SyncError::Invalid);
        }
        let (header, ciphertext) = bytes.split_at(HEADER);
        let key = derive_key(master, &header[8..40])?;
        let mut body = ciphertext.to_vec();
        let plaintext = key.open_in_place(nonce(header)?, aead::Aad::from(header), &mut body)
            .map_err(|_| SyncError::Crypto)?;
        let manifest: Manifest = serde_json::from_slice(plaintext).map_err(|_| SyncError::Invalid)?;
        manifest.validate()?;
        Ok(manifest)
    }
}

/// A selected, trusted mounted directory. This prototype requires hard-link
/// support for no-overwrite publication. It does not mount shares or manage credentials.
pub struct LocalFolder(PathBuf);

impl LocalFolder {
    pub fn new(root: &Path) -> Result<Self, SyncError> {
        let root = root.canonicalize().map_err(|_| SyncError::Io)?;
        if !root.is_dir() { return Err(SyncError::Invalid); }
        Ok(Self(root))
    }

    /// List complete candidate names only. Partial writes are deliberately ignored.
    pub fn list(&self) -> Result<Vec<String>, SyncError> {
        let mut ids = Vec::new();
        let mut scanned = 0usize;
        for entry in fs::read_dir(&self.0).map_err(|_| SyncError::Io)? {
            scanned += 1;
            if scanned > 20_000 { return Err(SyncError::Limit); }
            let entry = entry.map_err(|_| SyncError::Io)?;
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".sync")) else { continue; };
            if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
                continue;
            }
            if !entry.file_type().map_err(|_| SyncError::Io)?.is_file() { return Err(SyncError::Invalid); }
            ids.push(id.to_owned());
            if ids.len() > 10_000 { return Err(SyncError::Limit); }
        }
        ids.sort_unstable();
        Ok(ids)
    }

    pub fn publish(&self, blob: &SealedBlob) -> Result<String, SyncError> {
        let mut random = [0u8; 32];
        SystemRandom::new().fill(&mut random).map_err(|_| SyncError::Crypto)?;
        let id: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let temp = self.0.join(format!(".{id}.partial"));
        let final_path = self.0.join(format!("{id}.sync"));
        let mut file = OpenOptions::new().write(true).create_new(true).open(&temp)
            .map_err(|_| SyncError::Io)?;
        let result = (|| {
            file.write_all(blob.as_bytes())?;
            file.sync_all()?;
            drop(file);
            fs::hard_link(&temp, &final_path)
        })();
        let _ = fs::remove_file(&temp);
        result.map_err(|_| SyncError::Io)?;
        Ok(id)
    }

    pub fn read(&self, id: &str, master: &[u8; 32]) -> Result<Manifest, SyncError> {
        if id.len() != 64 || !id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(SyncError::Invalid);
        }
        let path = self.0.join(format!("{id}.sync"));
        // Reject obvious symlinks/non-files; the selected directory must be trusted.
        if !fs::symlink_metadata(&path).map_err(|_| SyncError::Io)?.file_type().is_file() {
            return Err(SyncError::Invalid);
        }
        let file = File::open(path).map_err(|_| SyncError::Io)?;
        let mut bytes = Vec::new();
        file.take(MAX_BLOB as u64 + 1).read_to_end(&mut bytes).map_err(|_| SyncError::Io)?;
        SealedBlob::open(&bytes, master)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn envelope_roundtrip_and_authentication() {
        let m = Manifest::new("vault".into()).unwrap();
        let key = [7; 32];
        let blob = SealedBlob::seal(&m, &key).unwrap();
        assert_eq!(SealedBlob::open(blob.as_bytes(), &key).unwrap(), m);
        assert!(SealedBlob::open(blob.as_bytes(), &[8; 32]).is_err());
        let mut tampered = blob.as_bytes().to_vec();
        tampered[HEADER] ^= 1;
        assert!(SealedBlob::open(&tampered, &key).is_err());
        assert!(SealedBlob::open(&blob.as_bytes()[..HEADER], &key).is_err());
        assert_ne!(blob.as_bytes(), SealedBlob::seal(&m, &key).unwrap().as_bytes());
    }
    #[test]
    fn folder_roundtrip_and_invalid_name() {
        let mut random = [0; 16];
        SystemRandom::new().fill(&mut random).unwrap();
        let suffix: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let path = std::env::temp_dir().join(format!("antarjala-sync-test-{suffix}"));
        fs::create_dir(&path).unwrap();
        let folder = LocalFolder::new(&path).unwrap();
        let m = Manifest::new("vault".into()).unwrap();
        let key = [7; 32];
        let blob = SealedBlob::seal(&m, &key).unwrap();
        let id = folder.publish(&blob).unwrap();
        assert_eq!(folder.read(&id, &key).unwrap(), m);
        assert_eq!(folder.read("../secret", &key), Err(SyncError::Invalid));
        fs::remove_dir_all(path).unwrap();
    }
}
