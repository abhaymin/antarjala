//! OS credential-store boundary for randomly generated vault keys.
//! Never create a replacement key on read failure. No password KDF or recovery UI yet.
use super::SyncError;
use ring::rand::{SecureRandom, SystemRandom};
use zeroize::Zeroizing;

const SERVICE: &str = "Antarjala.Sync.Vault.v1";

pub struct VaultKey(Zeroizing<[u8; 32]>);

impl VaultKey {
    pub fn as_bytes(&self) -> &[u8; 32] { &self.0 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError { Invalid, Unavailable, Missing, AlreadyExists, Verification, Random }

fn valid_vault_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn entry(id: &str) -> Result<keyring::Entry, KeyError> {
    if !valid_vault_id(id) { return Err(KeyError::Invalid); }
    keyring::Entry::new(SERVICE, id).map_err(|_| KeyError::Unavailable)
}

fn decode(secret: Vec<u8>) -> Result<VaultKey, KeyError> {
    let secret = Zeroizing::new(secret);
    let mut key = Zeroizing::new([0u8; 32]);
    if secret.len() != 32 { return Err(KeyError::Invalid); }
    key.copy_from_slice(&secret);
    Ok(VaultKey(key))
}

/// Lookup only; missing, locked or inaccessible stores never trigger key generation.
pub fn load(id: &str) -> Result<VaultKey, KeyError> {
    let entry = entry(id)?;
    match entry.get_secret() {
        Ok(secret) => decode(secret),
        Err(keyring::Error::NoEntry) => Err(KeyError::Missing),
        Err(_) => Err(KeyError::Unavailable),
    }
}

/// Explicit initial provisioning or import. Use only under a single profile writer;
/// the platform keyring does not provide a portable atomic create-if-absent operation.
pub fn import_new(id: &str, key: &[u8; 32]) -> Result<(), KeyError> {
    let entry = entry(id)?;
    match entry.get_secret() {
        Ok(existing) => {
            let _existing = Zeroizing::new(existing);
            return Err(KeyError::AlreadyExists);
        }
        Err(keyring::Error::NoEntry) => {}
        Err(_) => return Err(KeyError::Unavailable),
    }
    entry.set_secret(key).map_err(|_| KeyError::Unavailable)?;
    let stored = load(id)?;
    if stored.as_bytes() != key { return Err(KeyError::Verification); }
    Ok(())
}

/// Explicitly create a new vault with a random ID and independent random key.
/// This is not a recovery mechanism and must not be called for an existing vault.
pub fn create() -> Result<(String, VaultKey), KeyError> {
    let rng = SystemRandom::new();
    let mut id = [0u8; 32];
    let mut key = Zeroizing::new([0u8; 32]);
    rng.fill(&mut id).map_err(|_| KeyError::Random)?;
    rng.fill(&mut *key).map_err(|_| KeyError::Random)?;
    let id: String = id.iter().map(|b| format!("{b:02x}")).collect();
    import_new(&id, &key)?;
    Ok((id, VaultKey(key)))
}

impl From<KeyError> for SyncError {
    fn from(_: KeyError) -> Self { SyncError::Crypto }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_invalid_ids_and_key_lengths_without_os_access() {
        assert!(!valid_vault_id("../vault"));
        assert!(valid_vault_id(&"a".repeat(64)));
        assert!(decode(vec![0; 31]).is_err());
        assert_eq!(decode(vec![7; 32]).unwrap().as_bytes(), &[7; 32]);
    }
}
