//! The user's own copy of the login item. The desktop's settings write one to turn an item of the system off.

use std::fs;
use std::io;
use std::path::Path;

/// What [`carry_login_item`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
pub enum LoginItem {
    /// The user has no item under the old ID, or has one under the new ID already.
    Nothing,
    /// The user's item has the new ID now, and starts the app at login. The old one is gone: it would start a second.
    On,
    /// The user's item was copied, and it is off. The old one stays, for the earlier version. A program that was started by the system's item under the new ID ends
    /// now: this login was the first that knew of the new ID.
    Off,
}

/// Gives `autostart/<old>.desktop` in `config`, the user's `~/.config`, the new ID.
pub fn carry_login_item(config: &Path, old: &str, new: &str) -> io::Result<LoginItem> {
    let place = config.join("autostart");
    let target = place.join(format!("{new}.desktop"));
    if fs::symlink_metadata(&target).is_ok() {
        return Ok(LoginItem::Nothing);
    }
    let source = place.join(format!("{old}.desktop"));
    let text = match fs::read(&source) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(LoginItem::Nothing),
        Err(e) => return Err(e),
    };
    if !is_off(&text) {
        fs::rename(&source, &target)?;
        return Ok(LoginItem::On);
    }
    let part = place.join(format!(".{new}.{}.part", std::process::id()));
    fs::write(&part, &text)
        .and_then(|()| fs::rename(&part, &target))
        .inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })?;
    Ok(LoginItem::Off)
}

/// An empty one, such as a link to `/dev/null`, is off as well.
fn is_off(text: &[u8]) -> bool {
    let text = String::from_utf8_lossy(text);
    let off = |line: &str| {
        line.split_once('=').is_some_and(|(key, value)| {
            matches!(
                (key.trim(), value.trim()),
                ("Hidden", "true") | ("X-GNOME-Autostart-enabled", "false")
            )
        })
    };
    text.trim().is_empty() || text.lines().any(off)
}
