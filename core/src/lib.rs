// What every Antarjāla shares, desktop and phone. Nothing here knows of a window or a web view.

pub mod address;
pub mod ai;
pub mod bitwarden;
pub mod crypto;
pub mod hibp;
pub mod lang;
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
