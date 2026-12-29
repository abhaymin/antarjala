// Windows: puts the app icon into the .exe (Explorer, the task bar, Alt+Tab).
// The .rc is compiled with rc.exe on Windows, or llvm-rc when cross-building.
fn main() {
    println!("cargo:rerun-if-changed=icons/antarjala.ico");
    trial();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("icons/antarjala.ico");
    let rc = out.join("antarjala.rc");
    std::fs::write(&rc, format!("1 ICON \"{}\"\n", ico.display().to_string().replace('\\', "/"))).unwrap();
    let res = out.join("antarjala.res");
    let tool = if cfg!(windows) { "rc.exe" } else { "llvm-rc" };
    let ok = std::process::Command::new(tool).arg("/fo").arg(&res).arg(&rc).status().map(|s| s.success()).unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        println!("cargo:warning=no resource compiler ({tool}): the .exe has no icon");
    }
}

/// What About says after the version: nothing for a release, which GitHub builds from a tag; ` beta (2026-12-28)` for
/// every other build, the day it was made (UTC).
fn trial() {
    for dir in ["src", "core/src", "shared"] {
        println!("cargo:rerun-if-changed={dir}");
    }
    println!("cargo:rerun-if-env-changed=GITHUB_REF_TYPE");
    let mut said = String::new();
    if std::env::var("GITHUB_REF_TYPE").as_deref() != Ok("tag") {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let (y, m, d) = date((now / 86400) as i64);
        said = format!(" beta ({y}-{m:02}-{d:02})");
    }
    println!("cargo:rustc-env=TRIAL={said}");
}

/// The date so many days after 1 January 1970 (Howard Hinnant's civil_from_days).
fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let (era, doe) = (z.div_euclid(146097), z.rem_euclid(146097));
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}
