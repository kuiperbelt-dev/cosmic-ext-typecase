//! Adding font files for this user, and taking them away. No password is needed: everything stays in the user's
//! folder, where every program looks.

use std::hash::{Hash, Hasher};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use cosmic_text::fontdb::{Database, Source};
use ttf_parser::{Face, fonts_in_collection};

use crate::trash::{self, Thrown};

/// The folder in the user's fonts folder that new fonts go to.
const FOLDER: &str = "typecase";
/// The largest font file, and the most that is added at a time.
const FONT_MOST: u64 = 200_000_000;
const ALL_MOST: u64 = 1_000_000_000;
/// The most fonts in one collection file.
const FONTS_MOST: u32 = 200;
const ZIP_FILES: usize = 3000;

/// Font files to add, with the texts that go along.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Incoming {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// A file that was added, and what was in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewFile {
    pub path: PathBuf,
    sum: u64,
}

fn sum(bytes: &[u8]) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// What adding did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Added {
    /// The new files. Undo takes them away.
    pub files: Vec<NewFile>,
    /// The families in them, by name.
    pub families: Vec<String>,
    /// Families that were here with the same files already.
    pub had: Vec<String>,
    /// Files that hold no font or could not be read, by name.
    pub unreadable: Vec<String>,
    /// The disk is full or the folder is read-only: nothing more was added after this.
    pub failed: Option<std::io::ErrorKind>,
}

/// The families in a font file, by the names the scan gives them. Empty when it is none.
pub fn families_in(bytes: &[u8]) -> Vec<String> {
    // A file can claim billions of fonts.
    if fonts_in_collection(bytes).is_some_and(|n| n > FONTS_MOST) {
        return Vec::new();
    }
    let mut db = Database::new();
    db.load_font_source(Source::Binary(Arc::new(bytes.to_vec())));
    let mut names: Vec<String> = Vec::new();
    for face in db.faces() {
        let readable =
            db.with_face_data(face.id, |b, i| Face::parse(b, i).is_ok_and(|f| whole(&f)));
        if let Some((name, _)) = face.families.first()
            && readable == Some(true)
            && !names.iter().any(|n| n == name.trim())
        {
            names.push(name.trim().to_string());
        }
    }
    names
}

/// Whether every table the font lists is in the file. A download that stopped early still has a name, but no program
/// can use it.
fn whole(face: &Face) -> bool {
    let raw = face.raw_face();
    raw.table_records
        .into_iter()
        .all(|t| u64::from(t.offset) + u64::from(t.length) <= raw.data.len() as u64)
}

/// The files that gave no font, by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unusable {
    /// They could not be read or hold no font.
    pub no_font: Vec<String>,
    /// Zip files that cannot be opened, as after a download that stopped halfway.
    pub damaged: Vec<String>,
}

/// Reads the files the user chose: fonts, zip files with fonts in them, and folders.
pub fn read(paths: &[PathBuf]) -> (Vec<Incoming>, Unusable) {
    let mut r = Reader::new();
    for p in paths {
        let before = (r.fonts.len(), r.bad.no_font.len(), r.bad.damaged.len());
        if p.is_dir() {
            r.folder(p, 0);
        } else if is_zip(p) {
            match std::fs::File::open(p) {
                Ok(file) => r.zip(&name_of(p), file),
                Err(_) => r.bad.damaged.push(name_of(p)),
            }
        } else {
            r.file(p);
        }
        if (r.fonts.len(), r.bad.no_font.len(), r.bad.damaged.len()) == before {
            r.bad.no_font.push(name_of(p));
        }
    }
    (r.fonts, r.bad)
}

/// [`read`] for one file that is not on disk: a font or a zip file, under the name it came with.
pub fn read_bytes(name: String, bytes: &[u8]) -> (Vec<Incoming>, Unusable) {
    let mut r = Reader::new();
    if bytes.starts_with(ZIP_START) {
        r.zip(&name, std::io::Cursor::new(bytes));
    } else if !r.take(name.clone(), bytes) {
        r.bad.no_font.push(name.clone());
    }
    // A zip file without a single font in it.
    if r.fonts.is_empty() && r.bad == Unusable::default() {
        r.bad.no_font.push(name);
    }
    (r.fonts, r.bad)
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_font(name: &str) -> bool {
    let n = name.to_lowercase();
    [".ttf", ".otf", ".ttc", ".otc"]
        .iter()
        .any(|e| n.ends_with(e))
}

const ZIP_START: &[u8] = b"PK\x03\x04";

/// Whether a file starts as a zip file does.
pub fn is_zip(p: &Path) -> bool {
    let mut start = [0u8; 4];
    std::fs::File::open(p).is_ok_and(|mut f| f.read_exact(&mut start).is_ok()) && start == ZIP_START
}

struct Reader {
    fonts: Vec<Incoming>,
    bad: Unusable,
    /// How many bytes may still be read. Everything is in memory until it is added.
    left: u64,
}

impl Reader {
    fn new() -> Self {
        Self {
            fonts: Vec::new(),
            bad: Unusable::default(),
            left: ALL_MOST,
        }
    }

    /// Takes what is read from `from` if it is a font. `false`: it is none, could not be read, or is too large.
    fn take(&mut self, name: String, from: impl Read) -> bool {
        let limit = self.left.min(FONT_MOST);
        let mut bytes = Vec::new();
        // The size a zip file claims can be a lie.
        let got = from.take(limit + 1).read_to_end(&mut bytes);
        self.left = self.left.saturating_sub(bytes.len() as u64);
        if got.is_err() || bytes.len() as u64 > limit {
            return false;
        }
        if families_in(&bytes).is_empty() {
            return false;
        }
        self.fonts.push(Incoming { name, bytes });
        true
    }

    fn file(&mut self, p: &Path) {
        let taken = std::fs::File::open(p).is_ok_and(|f| self.take(name_of(p), f));
        if !taken {
            self.bad.no_font.push(name_of(p));
        }
    }

    fn folder(&mut self, folder: &Path, depth: usize) {
        let Ok(list) = std::fs::read_dir(folder) else {
            return;
        };
        let mut paths: Vec<PathBuf> = list.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            let Ok(kind) = p.symlink_metadata() else {
                continue;
            };
            if kind.is_dir() && depth < 4 {
                self.folder(&p, depth + 1);
            } else if kind.is_file() && is_font(&name_of(&p)) {
                self.file(&p);
            }
        }
    }

    fn zip(&mut self, zip_name: &str, from: impl Read + Seek) {
        let Ok(mut zip) = zip::ZipArchive::new(from) else {
            self.bad.damaged.push(zip_name.to_string());
            return;
        };
        for i in 0..zip.len().min(ZIP_FILES) {
            let path = zip.name_for_index(i).unwrap_or_default().to_string();
            let name = path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_string();
            // A Mac puts a shadow of each file beside it.
            if !is_font(&name) || name.starts_with('.') || path.starts_with("__MACOSX") {
                continue;
            }
            let taken = match zip.by_index(i) {
                Ok(file) => self.take(name.clone(), file),
                Err(_) => false,
            };
            if !taken {
                self.bad.no_font.push(name);
            }
        }
    }
}

/// Puts fonts into `fonts` (`~/.local/share/fonts`), each family in a folder of its own. `license` is laid beside them.
pub fn add(incoming: &[Incoming], license: Option<&Incoming>, fonts: &Path) -> Added {
    let mut added = Added::default();
    let mut folders: Vec<PathBuf> = Vec::new();
    for one in incoming {
        let families = families_in(&one.bytes);
        let Some(first) = families.first() else {
            added.unreadable.push(one.name.clone());
            continue;
        };
        let folder = fonts.join(FOLDER).join(safe(first));
        let put = std::fs::create_dir_all(&folder)
            .and_then(|()| put(&folder, &font_name(&one.name, &one.bytes), &one.bytes));
        let list = match put {
            Ok(Some(path)) => {
                added.files.push(NewFile {
                    path,
                    sum: sum(&one.bytes),
                });
                if !folders.contains(&folder) {
                    folders.push(folder);
                }
                &mut added.families
            }
            Ok(None) => &mut added.had,
            Err(e) => {
                added.failed = Some(e.kind());
                break;
            }
        };
        for f in families {
            if !list.contains(&f) {
                list.push(f);
            }
        }
    }
    if let Some(l) = license {
        for folder in folders {
            if let Ok(Some(path)) = put(&folder, &safe(&l.name), &l.bytes) {
                added.files.push(NewFile {
                    path,
                    sum: sum(&l.bytes),
                });
            }
        }
    }
    let new = added.families.clone();
    added.had.retain(|f| !new.contains(f));
    added
}

/// The files written aside so far. Two adds at a time must not share one.
static ASIDE: AtomicU64 = AtomicU64::new(0);

/// `name` as a file name with an ending programs know a font by.
fn font_name(name: &str, bytes: &[u8]) -> String {
    let name = safe(name);
    if is_font(&name) {
        return name;
    }
    let ending = match bytes.get(..4) {
        Some(b"ttcf") => "ttc",
        Some(b"OTTO") => "otf",
        _ => "ttf",
    };
    format!("{name}.{ending}")
}

/// Writes a file under `name`, or `name` with a number when another file has it. `None`: the same file is there.
/// It is written aside first: a program that looks meanwhile never sees half a font.
fn put(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<Option<PathBuf>> {
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, "ttf"));
    for n in 1..1000 {
        let file = folder.join(if n == 1 {
            name.to_string()
        } else {
            format!("{stem} {n}.{ending}")
        });
        match std::fs::read(&file) {
            Ok(there) if there == bytes => return Ok(None),
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let aside = folder.join(format!(
            ".{}.{}.part",
            std::process::id(),
            ASIDE.fetch_add(1, Ordering::Relaxed)
        ));
        let done = std::fs::write(&aside, bytes).and_then(|()| std::fs::hard_link(&aside, &file));
        let _ = std::fs::remove_file(&aside);
        return done.map(|()| Some(file));
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// A name that is a plain file name everywhere.
fn safe(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let s = s.trim().trim_start_matches('.').to_string();
    let mut s = if s.is_empty() { "font".into() } else { s };
    while s.len() > 150 {
        s.remove(0);
    }
    s
}

/// Moves the fonts `add` put there to the trash, for its Undo; the license goes along when no font is left. A file
/// that is another one by now stays.
pub fn take_back(files: &[NewFile], user: &[PathBuf], data: &Path) -> std::io::Result<()> {
    let ours: Vec<PathBuf> = files
        .iter()
        .filter(|f| f.path.extension().is_some_and(|e| e != "txt"))
        .filter(|f| std::fs::read(&f.path).is_ok_and(|b| sum(&b) == f.sum))
        .map(|f| f.path.clone())
        .collect();
    remove(&ours, user, data).map(|_| ())
}

/// Removes a family's empty folder.
fn tidy(file: &Path) {
    if let Some(folder) = file.parent()
        && folder
            .parent()
            .and_then(Path::file_name)
            .is_some_and(|n| n == FOLDER)
    {
        // Fails, as it should, when something is left in it.
        let _ = std::fs::remove_dir(folder);
    }
}

/// Moves font files to the trash, with the license beside them when no font is left there. Either all of them go or
/// none. `user`: the user's own folders; a file outside them is refused.
pub fn remove(files: &[PathBuf], user: &[PathBuf], data: &Path) -> std::io::Result<Vec<Thrown>> {
    if files.iter().any(|f| !user.iter().any(|u| f.starts_with(u))) {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let mut gone: Vec<Thrown> = Vec::new();
    for f in files {
        match trash::throw(f, data) {
            Ok(t) => gone.push(t),
            Err(e) => {
                put_back(&gone);
                return Err(e);
            }
        }
    }
    for f in files {
        let Some(folder) = f.parent().filter(|p| {
            p.parent()
                .and_then(Path::file_name)
                .is_some_and(|n| n == FOLDER)
        }) else {
            continue;
        };
        let left: Vec<PathBuf> = std::fs::read_dir(folder)
            .map(|l| l.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        if left
            .iter()
            .all(|p| p.extension().is_some_and(|e| e == "txt"))
        {
            gone.extend(left.iter().filter_map(|p| trash::throw(p, data).ok()));
            tidy(f);
        }
    }
    Ok(gone)
}

/// Brings removed files back. How many could not come back.
pub fn put_back(gone: &[Thrown]) -> usize {
    gone.iter().filter(|t| trash::put_back(t).is_err()).count()
}
