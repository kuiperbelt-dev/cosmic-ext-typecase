//! Copies of folders that get their name only when all are complete.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, FileTimes};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use crate::Folder;

/// Copies all, then names all. After an error nothing is left of any.
pub fn all(folders: &[&Folder]) -> io::Result<()> {
    let parts: Vec<PathBuf> = folders.iter().map(|f| part(&f.new)).collect();
    let done = folders
        .iter()
        .zip(&parts)
        .try_for_each(|(folder, part)| tree(&folder.old, part))
        .and_then(|()| name(folders, &parts));
    if done.is_err() {
        for part in &parts {
            let _ = fs::remove_dir_all(part);
        }
    }
    done
}

fn name(folders: &[&Folder], parts: &[PathBuf]) -> io::Result<()> {
    for (n, (folder, part)) in folders.iter().zip(parts).enumerate() {
        if let Err(e) = fs::rename(part, &folder.new) {
            for (folder, part) in folders[..n].iter().zip(parts) {
                let _ = fs::rename(&folder.new, part);
            }
            return Err(e);
        }
        if let Some(place) = folder.new.parent() {
            let _ = File::open(place).and_then(|d| d.sync_all());
        }
    }
    Ok(())
}

/// `.<name>.` and `.part`, around the process id.
fn ends(new: &Path) -> (OsString, &'static str) {
    let mut start = OsString::from(".");
    start.push(new.file_name().unwrap_or_default());
    start.push(".");
    (start, ".part")
}

fn part(new: &Path) -> PathBuf {
    let (mut name, end) = ends(new);
    name.push(std::process::id().to_string());
    name.push(end);
    new.with_file_name(name)
}

/// Removes what a start that was cut off has left. Only for the holder of the lock.
pub fn remove_parts(new: &Path) {
    let (start, end) = ends(new);
    let entries = new.parent().and_then(|place| fs::read_dir(place).ok());
    for entry in entries.into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.as_encoded_bytes();
        let id = name
            .strip_prefix(start.as_encoded_bytes())
            .and_then(|rest| rest.strip_suffix(end.as_bytes()));
        if id.is_some_and(|id| !id.is_empty() && id.iter().all(u8::is_ascii_digit)) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Files, folders and links with their permissions and times. Sockets and pipes are left out.
fn tree(from: &Path, to: &Path) -> io::Result<()> {
    DirBuilder::new().mode(0o700).create(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type()?;
        if kind.is_dir() {
            tree(&source, &target)?;
        } else if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&source)?, &target)?;
        } else if kind.is_file() {
            match file(&source, &target) {
                // A file that a running program wrote aside and has renamed since.
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                other => other?,
            }
        }
    }
    let meta = fs::metadata(from)?;
    let folder = File::open(to)?;
    folder.set_times(times(&meta)?)?;
    fs::set_permissions(to, meta.permissions())?;
    folder.sync_all()
}

fn file(from: &Path, to: &Path) -> io::Result<()> {
    let meta = fs::metadata(from)?;
    fs::copy(from, to)?;
    let copy = File::open(to)?;
    copy.set_times(times(&meta)?)?;
    copy.sync_all()
}

fn times(meta: &fs::Metadata) -> io::Result<FileTimes> {
    Ok(FileTimes::new()
        .set_accessed(meta.accessed()?)
        .set_modified(meta.modified()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another program makes the settings folder while the copy is made. The state has its name by then.
    #[test]
    fn a_name_that_cannot_be_given_takes_the_others_back() {
        let home = std::env::temp_dir().join(format!("new-id-names-{}", std::process::id()));
        let folders = ["state", "config"].map(|p| Folder::within(&home.join(p), "old", "New"));
        let parts = folders.each_ref().map(|f| f.new.with_file_name("part"));
        for part in &parts {
            fs::create_dir_all(part).unwrap();
        }
        fs::create_dir_all(home.join("config/New/made by another")).unwrap();
        let result = name(&folders.each_ref(), &parts);
        let there = ["state/New", "state/part", "config/New/made by another"]
            .map(|p| home.join(p).exists());
        fs::remove_dir_all(&home).unwrap();
        assert!(result.is_err());
        assert_eq!(there, [false, true, true]);
    }
}
