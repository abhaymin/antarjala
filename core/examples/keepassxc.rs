//! Tries a running KeePassXC by hand: `keepassxc connect`, then `KEPT='{…}' keepassxc list https://a.example/`.
//! The password for `save` comes on standard input.
fn main() {
    #[cfg(target_os = "linux")]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let mut input = String::new();
        if args.first() == Some(&"save") {
            let _ = std::io::stdin().read_line(&mut input);
        }
        // Several in one go, parted by "+": choosing a login follows a list.
        for one in args.split(|a| *a == "+") {
            println!("{:?}", antarjala_core::keepassxc::run(one, &input, &std::env::var("KEPT").unwrap_or_default()));
        }
    }
}
