//! Takes along what goes by an app's ID when the app gets a new one: `cosmic_config`, folders with the ID as their name,
//! a login item, the applet's place in the panel, and the user's choice of default apps. Folders with the package's
//! name stay where they are and are not for this crate.
//!
//! Call [`carry`] first in `main` of every program of the app: `cosmic_config` and most apps make their folders when they
//! are first asked for, and a folder that exists is left as it is.
//!
//! ```no_run
//! use cosmic_ext_new_id::{carry, home_folders, Carried};
//! let moved = carry(&home_folders("org.example.old_name", "org.example.NewName"));
//! if let Carried::Failed(e) = moved {
//!     eprintln!("the settings of the earlier version were not taken over: {e}");
//! }
//! ```
//!
//! The old folders are only read, so the earlier version still works with them.

mod copy;
mod default_app;
mod login;
mod panel;

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

pub use default_app::rename_default_app;
pub use login::{LoginItem, carry_login_item};
pub use panel::rename_applet;

/// A folder under its old and its new name, both in the same place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub old: PathBuf,
    pub new: PathBuf,
}

impl Folder {
    /// `old` and `new` in the folder `place`.
    pub fn within(place: &Path, old: &str, new: &str) -> Folder {
        Folder {
            old: place.join(old),
            new: place.join(new),
        }
    }

    fn waits(&self) -> bool {
        self.old.is_dir()
            && fs::symlink_metadata(&self.new).is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    }
}

/// What [`carry`] did.
#[derive(Debug)]
#[must_use]
pub enum Carried {
    /// There was nothing to take over, or another start has done it.
    Nothing,
    Done,
    /// Nothing has changed, and the next start tries again if the new folders are still not there.
    Failed(io::Error),
}

/// `$XDG_*_HOME`, or its usual place below the home folder. `None` without either.
pub fn xdg(variable: &str, usual: &str) -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    absolute(variable).or_else(|| absolute("HOME").map(|home| home.join(usual)))
}

/// The folders that go by an app's ID: data, state, `cosmic_config`'s state and, last, its settings.
pub fn home_folders(old: &str, new: &str) -> Vec<Folder> {
    let state = xdg("XDG_STATE_HOME", ".local/state");
    [
        xdg("XDG_DATA_HOME", ".local/share"),
        state.clone(),
        state.map(|s| s.join("cosmic")),
        xdg("XDG_CONFIG_HOME", ".config").map(|c| c.join("cosmic")),
    ]
    .into_iter()
    .flatten()
    .map(|place| Folder::within(&place, old, new))
    .collect()
}

/// Copies each folder that is there under its old name and not under its new one: all of them, or none.
///
/// The last one is the one that counts, the settings: it gets its name after the others. When several programs start
/// at once, one copies and the others wait for it.
pub fn carry(folders: &[Folder]) -> Carried {
    if !folders.iter().any(Folder::waits) {
        return Carried::Nothing;
    }
    let lock = match lock(folders) {
        Ok(lock) => lock,
        Err(e) => return Carried::Failed(e),
    };
    // Another start may have done it since.
    let waiting: Vec<&Folder> = folders.iter().filter(|f| f.waits()).collect();
    if waiting.is_empty() {
        return Carried::Nothing;
    }
    if lock.is_some() {
        for folder in &waiting {
            copy::remove_parts(&folder.new);
        }
    }
    match copy::all(&waiting) {
        Ok(()) => Carried::Done,
        Err(e) => Carried::Failed(e),
    }
}

fn locked_folder(folders: &[Folder]) -> Option<&Path> {
    let there = folders.iter().rev().find(|f| f.old.is_dir());
    there.map(|f| f.old.as_path())
}

/// Locks the old folder itself, so that no lock file is left anywhere. The lock ends with the process. `None` on a file
/// system without locks: two copies at once are still whole there, since each gets its name in one step.
fn lock(folders: &[Folder]) -> io::Result<Option<File>> {
    let folder = locked_folder(folders).ok_or(io::ErrorKind::NotFound)?;
    let file = File::open(folder)?;
    Ok(file.lock().is_ok().then_some(file))
}

/// Replaces the file in one step. Where it is a link, the file behind it.
fn write(path: &Path, text: &str) -> io::Result<()> {
    let path = fs::canonicalize(path)?;
    let mut part = path.clone().into_os_string();
    part.push(format!(".{}.part", std::process::id()));
    fs::write(&part, text)
        .and_then(|()| fs::rename(&part, &path))
        .inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })
}
