// What every Antarjāla shares, desktop and phone. Nothing here knows of a window or a web view.

pub mod address;
pub mod ai;
pub mod bitwarden;
pub mod brand;
pub mod crash;
pub mod crypto;
pub mod hibp;
#[cfg(target_os = "linux")]
pub mod keepassxc;
pub mod import;
pub mod lang;
pub mod marks;
pub mod passkey;
pub mod phone;
pub mod rules;
pub mod store;
pub mod sync;
pub mod sync_cloud;
pub mod sync_nas;
pub mod vault;

// Experimental immutable bookmark generations use a separate wire format.
#[cfg(feature = "sync-crypto")]
pub mod sync_generations;

/// Desktop opts into hybrid key exchange. Keep standalone phone builds portable.
pub fn tls_provider() -> rustls::crypto::CryptoProvider {
    #[cfg(feature = "hybrid-tls")]
    { rustls::crypto::aws_lc_rs::default_provider() }
    #[cfg(not(feature = "hybrid-tls"))]
    { rustls::crypto::ring::default_provider() }
}

#[cfg(all(test, feature = "hybrid-tls"))]
#[test]
fn hybrid_first_with_classical_fallback() {
    let p = tls_provider();
    assert_eq!(p.kx_groups[0].name(), rustls::NamedGroup::X25519MLKEM768);
    assert!(p.kx_groups.iter().any(|g| g.name() == rustls::NamedGroup::X25519));
}

#[cfg(test)]
mod tests {
    /// Cargo can't read os/app.properties, so the version is there and here: the same one.
    #[test]
    fn one_version_everywhere() {
        let app = include_str!("../../os/app.properties");
        assert_eq!(app.trim(), format!("MARKETING_VERSION = {}", env!("CARGO_PKG_VERSION")));
        assert!(include_str!("../../Cargo.toml").contains(&format!("version = \"{}\"", env!("CARGO_PKG_VERSION"))));
    }
}
