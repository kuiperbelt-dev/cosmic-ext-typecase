//! The applet's name in the lists of COSMIC's panel and dock.

use std::fs;
use std::io;
use std::path::Path;

use crate::write;

const BARS: [&str; 2] = [
    "com.system76.CosmicPanel.Panel",
    "com.system76.CosmicPanel.Dock",
];

/// Puts the applet's desktop id `new` in the place of `old`, on panel and dock. `config` is the user's `~/.config`. The
/// applet calls it when it starts: the panel can start it by a hidden desktop file under the old ID, but COSMIC Settings
/// leaves that one out, and drops it when the panel is rearranged.
///
/// Where `new` is on the same bar already, `old` goes. True when a list was changed.
pub fn rename_applet(config: &Path, old: &str, new: &str) -> io::Result<bool> {
    let (old, new) = (format!("\"{old}\""), format!("\"{new}\""));
    let mut changed = false;
    for bar in BARS {
        let place = config.join("cosmic").join(bar).join("v1");
        let mut lists = Vec::new();
        for list in ["plugins_wings", "plugins_center"] {
            let path = place.join(list);
            match fs::read_to_string(&path) {
                Ok(text) => lists.push((path, text)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        let there = lists.iter().any(|(_, text)| text.contains(&new));
        for (path, mut text) in lists {
            let Some(at) = text.find(&old) else { continue };
            let mut end = at + old.len();
            if there {
                let rest = &text[end..];
                if let Some(after) = rest.trim_start().strip_prefix(',') {
                    end = text.len() - after.len();
                }
            }
            text.replace_range(at..end, if there { "" } else { &new });
            write(&path, &text)?;
            changed = true;
        }
    }
    Ok(changed)
}
