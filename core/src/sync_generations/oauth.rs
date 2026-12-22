//! Stage 2 request preparation only; no callback listener or token exchange.
//! A future adapter must bind the attempt to its registered client and redirect URI.
use super::{Provider, SyncError, Transport};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use ring::{digest, rand::{SecureRandom, SystemRandom}};

/// Deliberately not Debug, Clone or Serialize: the verifier is a temporary secret.
pub struct AuthorizationAttempt {
    provider: Provider,
    state: String,
    verifier: String,
    challenge: String,
}

impl AuthorizationAttempt {
    pub fn new(provider: Provider) -> Result<Self, SyncError> {
        if provider.transport() != Transport::OAuthApi {
            return Err(SyncError::Invalid);
        }
        let rng = SystemRandom::new();
        let mut random = [0u8; 32];
        rng.fill(&mut random).map_err(|_| SyncError::Crypto)?;
        let verifier = URL_SAFE_NO_PAD.encode(random);
        rng.fill(&mut random).map_err(|_| SyncError::Crypto)?;
        let state = URL_SAFE_NO_PAD.encode(random);
        let challenge = URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()).as_ref());
        Ok(Self { provider, state, verifier, challenge })
    }

    pub fn state(&self) -> &str { &self.state }
    pub fn challenge(&self) -> &str { &self.challenge }
    pub fn challenge_method(&self) -> &'static str { "S256" }

    /// Consume the attempt even on mismatch. The caller still must validate
    /// its exact callback URI, expiry, client registration and returned issuer.
    pub fn complete(self, provider: Provider, returned_state: &str) -> Result<String, SyncError> {
        if provider != self.provider || returned_state != self.state {
            return Err(SyncError::Invalid);
        }
        Ok(self.verifier)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pkce_and_state_are_bound_to_attempt() {
        let attempt = AuthorizationAttempt::new(Provider::GoogleDrive).unwrap();
        let state = attempt.state().to_owned();
        let challenge = attempt.challenge().to_owned();
        let verifier = attempt.complete(Provider::GoogleDrive, &state).unwrap();
        assert_eq!(verifier.len(), 43);
        assert_eq!(challenge, URL_SAFE_NO_PAD.encode(digest::digest(&digest::SHA256, verifier.as_bytes()).as_ref()));
        let attempt = AuthorizationAttempt::new(Provider::Dropbox).unwrap();
        assert!(attempt.complete(Provider::Dropbox, "incorrect").is_err());
        let attempt = AuthorizationAttempt::new(Provider::OneDrive).unwrap();
        let state = attempt.state().to_owned();
        assert!(attempt.complete(Provider::Dropbox, &state).is_err());
        assert!(AuthorizationAttempt::new(Provider::Sftp).is_err());
    }
}
