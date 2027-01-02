//! "Show in Files": the file, picked out in the file manager.

use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::process::{Command, Stdio};

const FILES: &str = "org.freedesktop.FileManager1";

/// Asks a running file manager to pick out `file`; with none running, opens the folder it is in with whatever
/// the desktop opens folders with. Waits for both, so call it off the interface's thread.
// Some apps' clippy.toml keeps `Command::new` for the one module that starts their own programs.
#[allow(clippy::disallowed_methods)]
pub fn show(file: &Path) -> io::Result<()> {
    if zruntime::block_on(ask_files(file)).is_ok_and(|asked| asked) {
        return Ok(());
    }
    let status = Command::new("xdg-open")
        .arg(file.parent().unwrap_or(file))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other("xdg-open failed"))
    }
}

/// Whether a file manager that is already running took the request. None is started for it: that could bring up
/// one the person does not use.
async fn ask_files(file: &Path) -> zbus::Result<bool> {
    let conn = zbus::Connection::session().await?;
    let owned = conn
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &FILES,
        )
        .await?;
    if !owned.body().deserialize::<bool>()? {
        return Ok(false);
    }
    conn.call_method(
        Some(FILES),
        "/org/freedesktop/FileManager1",
        Some(FILES),
        "ShowItems",
        &(vec![file_uri(file)], ""),
    )
    .await?;
    Ok(true)
}

fn file_uri(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/') {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}
