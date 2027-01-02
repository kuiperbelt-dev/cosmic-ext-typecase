//! What is dragged in from another program and out to one, as `docs/DRAG-AND-DROP.md` has it.
//!
//! Out: a [`Load`] holds one thing in every format it is offered in, and [`source`] goes around the content it is
//! dragged out of. The same [`Load`] can go to the clipboard.
//!
//! [`area`] goes around the content that takes a drop. The app says what it wants in [`Wants`] and gets a [`Given`].
//! While something it can take is over it, the area has an outline. A drop is only ever a copy.
//!
//! A browser of the Chromium kind hands a dragged picture over as `application/octet-stream;name="..."`, a format
//! whose name changes with the file, and a browser's list of addresses names no file. Both take the app's copy of
//! `cosmic-ext-parts/smithay-clipboard`, which matches `;*`, reads on past such a list, and stops a read at
//! [`MAX_BYTES`] or after some seconds without a byte.

use std::borrow::Cow;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};

use cosmic::Element;

mod load;
mod source;
mod widget;

pub use load::Load;
#[cfg(all(feature = "portal", target_os = "linux"))]
pub use load::portal_key;
pub use source::{Source, source};

/// A file handed over with its name.
const NAMED: &str = "application/octet-stream;*";
const URI_LIST: &str = "text/uri-list";
const TEXT: &str = "text/plain;charset=utf-8";
const IMAGES: [&str; 5] = [
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "image/bmp",
];

/// The most a dropped thing may hold. The clipboard library's copy has the same limit.
pub const MAX_BYTES: usize = 100 << 20;

/// What an area takes. The order in which formats are asked for is fixed here, whatever order the app names them in.
#[derive(Clone, Debug, Default)]
pub struct Wants {
    own: Vec<Cow<'static, str>>,
    files: bool,
    pictures: bool,
    fonts: bool,
    text: bool,
    not: Vec<&'static str>,
}

impl Wants {
    /// Nothing: an area that wants nothing takes no drop.
    pub fn new() -> Self {
        Self::default()
    }

    /// A format the app names itself, such as a live card or `text/vcard`. It comes before all others.
    pub fn own(mut self, format: impl Into<Cow<'static, str>>) -> Self {
        self.own.push(format.into());
        self
    }

    /// Files on this computer, and a file handed over as its contents.
    pub fn files(mut self) -> Self {
        self.files = true;
        self
    }

    pub fn pictures(mut self) -> Self {
        self.pictures = true;
        self
    }

    /// Font files (TrueType, OpenType, collections) and ZIP files, handed over as their contents. An area that does
    /// not name this gets [`Given::Nothing`] for them.
    pub fn fonts(mut self) -> Self {
        self.fonts = true;
        self
    }

    pub fn text(mut self) -> Self {
        self.text = true;
        self
    }

    /// A drag that offers `format` is not for this area: nothing is marked and nothing is taken. For what an app
    /// gives itself, when it should not land in it again. Needs the app's copy of the patched clipboard library.
    pub fn not(mut self, format: &'static str) -> Self {
        self.not.push(format);
        self
    }

    /// The formats asked for, the most wanted first.
    fn formats(&self) -> Vec<Cow<'static, str>> {
        let mut formats = self.own.clone();
        if self.files || self.pictures || self.fonts {
            formats.push(NAMED.into());
        }
        if self.files {
            formats.push(URI_LIST.into());
        }
        if self.pictures {
            formats.extend(IMAGES.map(Cow::Borrowed));
        }
        if self.text {
            formats.push(TEXT.into());
        }
        // The clipboard library's copy reads a leading `!` as "not where this is offered". An area that asks for
        // nothing else registers no place.
        if !formats.is_empty() {
            formats.extend(self.not.iter().map(|f| format!("!{f}").into()));
        }
        formats
    }

    /// What arrived as the format `mime`.
    fn read(&self, mime: &str, bytes: Vec<u8>) -> Given {
        // A read that failed or was stopped arrives with no bytes.
        if bytes.is_empty() || bytes.len() > MAX_BYTES {
            return Given::Nothing;
        }
        if self.own.iter().any(|own| own == mime) {
            return Given::Own {
                format: mime.to_string(),
                bytes,
            };
        }
        if mime == URI_LIST {
            return read_addresses(&bytes);
        }
        if mime == TEXT {
            return match String::from_utf8(bytes) {
                // Some programs put a zero byte behind their text.
                Ok(text) => match text.trim_end_matches('\0') {
                    "" => Given::Nothing,
                    text => Given::Text(text.to_string()),
                },
                Err(_) => Given::Nothing,
            };
        }
        let font = || self.fonts.then(|| font_kind(&bytes)).flatten();
        let Some(ext) = kind(&bytes).or_else(font) else {
            return Given::Nothing;
        };
        let stem = mime
            .strip_prefix("application/octet-stream;name=")
            .and_then(|n| safe_name(n.trim_matches('"')))
            .map(|n| match n.rsplit_once('.') {
                Some((stem, _)) if !stem.is_empty() => stem.to_string(),
                _ => n,
            });
        Given::File { stem, ext, bytes }
    }
}

/// A list that names a file is a list of files; else it is a list of web addresses.
fn read_addresses(list: &[u8]) -> Given {
    let text = String::from_utf8_lossy(list);
    let lines = || text.lines().map(str::trim);
    if lines().any(|l| l.starts_with("file:")) {
        let mut paths = paths_of_uri_list(list);
        paths.retain(|p| p.exists());
        return if paths.is_empty() {
            Given::Nothing
        } else {
            Given::Files(paths)
        };
    }
    let links: Vec<String> = lines()
        .filter(|l| l.starts_with("http://") || l.starts_with("https://"))
        .map(str::to_string)
        .collect();
    if links.is_empty() {
        Given::Nothing
    } else {
        Given::Links(links)
    }
}

/// What a drop holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Given {
    /// A format the app named with [`Wants::own`].
    Own {
        format: String,
        bytes: Vec<u8>,
    },
    /// Files on this computer that exist.
    Files(Vec<PathBuf>),
    /// A file's contents. `stem` is the name it came with, safe to use in a folder, without its ending; `ext` is what
    /// the contents are.
    File {
        stem: Option<String>,
        ext: &'static str,
        bytes: Vec<u8>,
    },
    Text(String),
    /// Web addresses. They are never fetched.
    Links(Vec<String>),
    /// Something was dropped and it cannot be used.
    Nothing,
}

/// `content`, taking what `wants` names.
///
/// Where areas overlap, an area inside `content` wins over this one.
pub fn area<'a, Message: 'static>(
    content: impl Into<Element<'a, Message>>,
    wants: Wants,
    given: impl Fn(Given) -> Message + 'static,
) -> Element<'a, Message> {
    area_at(content, wants, move |what, _| given(what))
}

/// [`area`] for an app that needs to know where in the window the drop was.
pub fn area_at<'a, Message: 'static>(
    content: impl Into<Element<'a, Message>>,
    wants: Wants,
    given: impl Fn(Given, cosmic::iced::Point) -> Message + 'static,
) -> Element<'a, Message> {
    Element::new(widget::Area::new(content.into(), wants, Box::new(given)))
}

/// The ending that fits the contents, for the pictures and documents the apps take.
fn kind(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        [b'B', b'M', ..] => Some("bmp"),
        [b'%', b'P', b'D', b'F', b'-', ..] => Some("pdf"),
        _ => None,
    }
}

/// The ending of a font file or a ZIP file, by its contents. WOFF is not one: nothing here installs it.
fn font_kind(b: &[u8]) -> Option<&'static str> {
    match b {
        [0, 1, 0, 0, ..] | [b't', b'r', b'u', b'e', ..] => Some("ttf"),
        [b'O', b'T', b'T', b'O', ..] => Some("otf"),
        [b't', b't', b'c', b'f', ..] => Some("ttc"),
        [b'P', b'K', 3, 4, ..] => Some("zip"),
        _ => None,
    }
}

/// The last part of a name a stranger chose, as a file name: no folders, no control characters, no leading dots, at
/// most 120 bytes. `None` where nothing is left.
pub fn safe_name(name: &str) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next()?;
    let clean: String = last.chars().filter(|c| !c.is_control()).collect();
    let mut clean = clean
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end();
    while clean.len() > 120 {
        let mut chars = clean.chars();
        chars.next_back();
        clean = chars.as_str();
    }
    (!clean.is_empty()).then(|| clean.to_string())
}

/// Writes a new file into `folder`, named after `stem` (else "Picture") with a number where the name is taken. No
/// file is ever written over.
pub fn save(folder: &Path, stem: Option<&str>, ext: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let stem = stem
        .and_then(safe_name)
        .unwrap_or_else(|| "Picture".to_string());
    for n in 0.. {
        let name = if n == 0 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let path = folder.join(name);
        match fs::File::create_new(&path) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) {
                    let _ = fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    unreachable!("the numbers do not end")
}

/// The files a `text/uri-list` names, as paths.
pub fn paths_of_uri_list(data: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(data)
        .lines()
        .filter_map(|l| l.trim().strip_prefix("file://"))
        .map(|p| percent_decode(p.strip_prefix("localhost").unwrap_or(p)))
        .collect()
}

fn percent_decode(s: &str) -> PathBuf {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |x: u8| (x as char).to_digit(16);
        match (
            b[i],
            b.get(i + 1).and_then(|c| hex(*c)),
            b.get(i + 2).and_then(|c| hex(*c)),
        ) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    OsString::from_vec(out).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hostile_name_never_leaves_the_folder_or_writes_over_a_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("x.png"), "mine").unwrap();
        for (offered, saved) in [
            ("../../.bashrc", "bashrc.png"),
            ("/etc/x", "x (1).png"),
            ("", "Picture.png"),
            ("..", "Picture (1).png"),
        ] {
            let mime = format!("application/octet-stream;name=\"{offered}\"");
            let given = Wants::new().pictures().read(&mime, b"\x89PNG".to_vec());
            let Given::File { stem, ext, bytes } = given else {
                panic!("not taken as a picture: {offered}");
            };
            let path = save(dir.path(), stem.as_deref(), ext, &bytes).unwrap();
            assert_eq!(path, dir.path().join(saved));
        }
        assert_eq!(
            fs::read_to_string(dir.path().join("x.png")).unwrap(),
            "mine"
        );
    }
}
