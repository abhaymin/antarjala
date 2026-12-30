//! Which browser this build is: Antarjāla, or Jñānadvāra for iPhone, Mac and Android when built with `APP_BRAND=jnanadvara`.
//! Only what a person sees, and where the system keeps their passwords, differs. Names the two sync by stay the same.

const JNANADVARA: bool = match option_env!("APP_BRAND") {
    None => false,
    Some(v) => match v.as_bytes() {
        b"" | b"antarjala" => false,
        b"jnanadvara" => true,
        _ => panic!("APP_BRAND is antarjala or jnanadvara"),
    },
};

const fn pick(antarjala: &'static str, jnanadvara: &'static str) -> &'static str {
    if JNANADVARA { jnanadvara } else { antarjala }
}

pub const NAME: &str = pick("Antarjāla", "Jñānadvāra");
/// The name in plain letters, for other programs.
pub const ID: &str = pick("antarjala", "jnanadvara");
/// The data folder. On Linux `jnanadvara` belongs to the Jñānadvāra written in V: a trial build must not open it.
pub const FOLDER: &str = pick("antarjala", if cfg!(target_os = "linux") { "jnanadvara-trial" } else { "jnanadvara" });
/// As a password server lists this device.
pub const DEVICE: &str = pick("Antarjala", "Jnanadvara");
/// What a password server is told is asking.
pub const AGENT: &str = pick("Antarjala/0.3", "Jnanadvara/0.3");
/// The background a phone starts with.
pub const WALL: &str = pick("wheat", "seaweed");
/// The new tab's first background on a desktop: its kind and its value.
pub const DESKTOP_WALL: (&str, &str) = (pick("none", "gradient"), pick("", "seaweed"));

// The system's password store: two apps on one Mac must never meet in it. Antarjāla's names can't change, or its
// saved passwords would be lost.
pub const PASSWORDS: &str = pick("Search (search-rs)", "Jnanadvara");
pub const VIRUSTOTAL: &str = pick("antarjala.virustotal", "jnanadvara.virustotal");
pub const SYNC_KEYS: &str = pick("Antarjala.Sync.Vault.v1", "Jnanadvara.Sync.Vault.v1");

/// What the name means, and what draws the desktop browser.
pub fn about() -> String {
    if JNANADVARA {
        // The sentence the Linux Jñānadvāra shows, already in every language.
        crate::lang::tr("“The door of knowledge”: a quiet web browser. GTK draws the browser; your system's web engine draws the pages.").replace("GTK", "GPUI")
    } else {
        crate::lang::tr("“The net between”: a quiet web browser. GPUI draws the browser; your system's web engine draws the pages.").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_browser_has_its_own_names() {
        // Antarjāla's own never change: saved passwords are found by them.
        let own = [AGENT, NAME, ID, WALL, PASSWORDS, VIRUSTOTAL, SYNC_KEYS, DESKTOP_WALL.0, FOLDER];
        let antarjala = ["Antarjala/0.3", "Antarjāla", "antarjala", "wheat", "Search (search-rs)", "antarjala.virustotal", "Antarjala.Sync.Vault.v1", "none", "antarjala"];
        assert_eq!(JNANADVARA, option_env!("APP_BRAND") == Some("jnanadvara"));
        assert!(own.iter().zip(antarjala).all(|(a, b)| (*a == b) != JNANADVARA), "{own:?}");
        assert!(!about().contains("GTK") && about().contains("GPUI"));
    }
}
