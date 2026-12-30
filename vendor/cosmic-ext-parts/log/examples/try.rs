fn main() {
    cosmic_ext_log::start("cosmic-ext-log-try", env!("CARGO_PKG_VERSION"));
    cosmic_ext_log::warning!("busy", "Busy, try {} of 3\nPRIORITY=0", 2);
    cosmic_ext_log::debug!("detail", "Only with KUIPERBELT_LOG=debug");
    let _ = std::thread::spawn(|| panic!("private words")).join();
    cosmic_ext_log::error!("failed", "It did not work");
}
