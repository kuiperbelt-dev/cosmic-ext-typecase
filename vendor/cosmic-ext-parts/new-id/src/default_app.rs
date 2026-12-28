//! The user's choice of the app that opens a kind of file.

use std::fs;
use std::io;
use std::path::Path;

use crate::write;

/// Puts `new` in the place of `old` in the user's `mimeapps.list`. `config` is the user's `~/.config`; the IDs come without
/// `.desktop`. The app calls it when it starts: a hidden desktop file under the old ID keeps opening the files, but
/// COSMIC Files then lists the app twice under "Open with".
///
/// True when the file was changed.
pub fn rename_default_app(config: &Path, old: &str, new: &str) -> io::Result<bool> {
    let path = config.join("mimeapps.list");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    let (old, new) = (format!("{old}.desktop"), format!("{new}.desktop"));
    let lines: Vec<String> = text.split('\n').map(|l| renamed(l, &old, &new)).collect();
    let after = lines.join("\n");
    if after == text {
        return Ok(false);
    }
    write(&path, &after).map(|()| true)
}

/// A line is `type=app;app;`. An app stands in it once.
fn renamed(line: &str, old: &str, new: &str) -> String {
    let Some((kind, apps)) = line.split_once('=') else {
        return line.into();
    };
    let mut apps: Vec<&str> = apps.split(';').collect();
    let Some(at) = apps.iter().position(|app| *app == old) else {
        return line.into();
    };
    apps[at] = new;
    let mut n = 0;
    apps.retain(|app| {
        n += usize::from(*app == new);
        *app != new || n == 1
    });
    format!("{kind}={}", apps.join(";"))
}
