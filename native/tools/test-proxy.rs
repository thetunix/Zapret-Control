//! Harmless QA child. Never opens a socket, reads Telegram settings or changes the system.
#![windows_subsystem = "windows"]
fn main() {
    if std::env::var("ZCC_QA_FIXTURE").as_deref() != Ok("inert-subprocess")
        || std::env::args().skip(1).ne(["--portable"])
    {
        return;
    }
    let dir = std::env::current_dir().unwrap();
    if !dir.join("fixture-marker").is_file() { return; }
    use std::io::Write;
    let mut f=std::fs::OpenOptions::new().create(true).append(true).open(dir.join("starts.txt")).unwrap();
    writeln!(f,"{}",std::process::id()).unwrap();
    std::thread::sleep(std::time::Duration::from_secs(90));
}
