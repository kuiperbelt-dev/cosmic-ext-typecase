//! The desktop's trash, for the files of a font that is removed: Undo brings them back, and so does Files later on.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// A file in the trash, and where it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thrown {
    pub was: PathBuf,
    at: PathBuf,
    info: PathBuf,
}

/// Moves `file` to the trash in `data` (`~/.local/share`). Nothing is lost when it fails.
pub fn throw(file: &Path, data: &Path) -> io::Result<Thrown> {
    let (files, infos) = (data.join("Trash/files"), data.join("Trash/info"));
    std::fs::create_dir_all(&files)?;
    std::fs::create_dir_all(&infos)?;
    let name = file
        .file_name()
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?
        .to_string_lossy()
        .into_owned();
    let body = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        escaped(file),
        date(SystemTime::now())
    );
    for n in 1..10_000 {
        let free = if n == 1 {
            name.clone()
        } else {
            format!("{n} {name}")
        };
        let info = infos.join(format!("{free}.trashinfo"));
        // Making the info file takes the name: two programs cannot get the same one.
        let mut made = match std::fs::File::create_new(&info) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let at = files.join(&free);
        if at.symlink_metadata().is_ok() {
            std::fs::remove_file(&info)?;
            continue;
        }
        let moved = made
            .write_all(body.as_bytes())
            .and_then(|()| move_file(file, &at));
        if let Err(e) = moved {
            let _ = std::fs::remove_file(&info);
            return Err(e);
        }
        return Ok(Thrown {
            was: file.to_path_buf(),
            at,
            info,
        });
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

/// Puts the file back. A file that has its place by now stays, and this one stays in the trash.
pub fn put_back(t: &Thrown) -> io::Result<()> {
    if t.was.symlink_metadata().is_ok() {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    if let Some(folder) = t.was.parent() {
        std::fs::create_dir_all(folder)?;
    }
    move_file(&t.at, &t.was)?;
    let _ = std::fs::remove_file(&t.info);
    Ok(())
}

/// Moves a file, also to another disk.
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match std::fs::rename(from, to) {
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
            if let Err(e) = std::fs::copy(from, to) {
                let _ = std::fs::remove_file(to);
                return Err(e);
            }
            std::fs::remove_file(from)
        }
        other => other,
    }
}

/// A path as the trash writes it: like a web address.
fn escaped(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    path.as_os_str()
        .as_bytes()
        .iter()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'_' | b'.' | b'~' => {
                (*b as char).to_string()
            }
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// `2026-12-27T17:45:00`, in universal time.
fn date(at: SystemTime) -> String {
    let s = at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, rest) = (s / 86_400, s % 86_400);
    // Days since 0000-03-01, in eras of 400 years.
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (day, month) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
        rest / 3600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn dates_are_right_around_leap_days() {
        let at = |s| date(UNIX_EPOCH + Duration::from_secs(s));
        assert_eq!(at(0), "1970-01-01T00:00:00");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00");
        assert_eq!(at(1_798_411_100), "2026-12-27T22:38:20");
    }

    #[test]
    fn a_thrown_file_comes_back_and_leaves_no_trace() {
        let dir = tempfile::tempdir().unwrap();
        let font = dir.path().join("fonts/Größe 1.ttf");
        std::fs::create_dir_all(font.parent().unwrap()).unwrap();
        std::fs::write(&font, "a").unwrap();
        let t = throw(&font, dir.path()).unwrap();
        assert!(!font.exists());
        let info =
            std::fs::read_to_string(dir.path().join("Trash/info/Größe 1.ttf.trashinfo")).unwrap();
        assert!(info.contains("/fonts/Gr%C3%B6%C3%9Fe%201.ttf\n"), "{info}");
        put_back(&t).unwrap();
        assert_eq!(std::fs::read_to_string(&font).unwrap(), "a");
        assert_eq!(
            std::fs::read_dir(dir.path().join("Trash/info"))
                .unwrap()
                .count(),
            0
        );
    }

    #[test]
    fn two_files_of_one_name_both_come_back() {
        let dir = tempfile::tempdir().unwrap();
        let font = dir.path().join("A.ttf");
        std::fs::write(&font, "one").unwrap();
        let one = throw(&font, dir.path()).unwrap();
        std::fs::write(&font, "two").unwrap();
        let two = throw(&font, dir.path()).unwrap();
        put_back(&one).unwrap();
        assert_eq!(std::fs::read_to_string(&font).unwrap(), "one");
        assert!(put_back(&two).is_err(), "the place is taken");
        assert_eq!(std::fs::read_to_string(&font).unwrap(), "one");
        std::fs::remove_file(&font).unwrap();
        put_back(&two).unwrap();
        assert_eq!(std::fs::read_to_string(&font).unwrap(), "two");
    }
}
