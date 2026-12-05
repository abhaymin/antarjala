// Windows: puts the app icon into the .exe (Explorer, the task bar, Alt+Tab).
// The .rc is compiled with rc.exe on Windows, or llvm-rc when cross-building.
fn main() {
    println!("cargo:rerun-if-changed=icons/antarjala.ico");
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
