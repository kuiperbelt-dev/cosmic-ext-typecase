//! What is given out, in every format it is offered in.

use std::borrow::Cow;
use std::path::PathBuf;

use cosmic::iced::clipboard::mime::AsMimeTypes;

use super::{TEXT, URI_LIST};

/// The key with which a sandboxed program gets the files from the FileTransfer portal.
const PORTAL: &str = "application/vnd.portal.filetransfer";
/// The names plain text is asked for under.
const TEXTS: [&str; 3] = [TEXT, "text/plain", "UTF8_STRING"];
/// The longest file name that is offered, in bytes.
const NAME: usize = 120;

/// One thing on its way to another program, to be dragged with [`source`](super::source) or put on the clipboard
/// with `cosmic::iced::clipboard::write_data`.
///
/// The formats are offered in the order of `docs/DRAG-AND-DROP.md`, whatever order they are added in: the app's own
/// and the thing itself, a named file, files, pictures, text with its look, plain text. Formats of one kind keep the
/// order they were added in. A format without contents is not offered.
#[derive(Clone, Debug, Default)]
pub struct Load {
    pub(super) title: String,
    formats: Vec<(Cow<'static, str>, Vec<u8>)>,
}

impl Load {
    /// `title` hangs on the pointer while the thing is dragged.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            formats: Vec::new(),
        }
    }

    /// A format with its contents, such as a live card, `text/vcard`, `text/markdown` or `image/png`.
    pub fn own(mut self, format: impl Into<Cow<'static, str>>, bytes: impl Into<Vec<u8>>) -> Self {
        let (format, bytes) = (format.into(), bytes.into());
        if !bytes.is_empty() {
            let at = self
                .formats
                .partition_point(|(have, _)| rank(have) <= rank(&format));
            self.formats.insert(at, (format, bytes));
        }
        self
    }

    /// A file that is not on disk, under its name.
    pub fn named(self, name: &str, bytes: impl Into<Vec<u8>>) -> Self {
        let format = format!("application/octet-stream;name=\"{}\"", offered_name(name));
        self.own(format, bytes)
    }

    /// Files on this computer. They have to be complete, and to stay for at least an hour after a drop.
    pub fn files(self, files: &[PathBuf]) -> Self {
        let list: String = files.iter().filter_map(|f| address(f)).collect();
        self.own(URI_LIST, list)
    }

    /// The portal's key for the same files, see `portal_key`.
    pub fn portal(self, key: Option<String>) -> Self {
        self.own(PORTAL, key.unwrap_or_default())
    }

    /// Plain text that reads well in a message. Every drag should have it.
    pub fn text(mut self, text: impl Into<String>) -> Self {
        let text = text.into().into_bytes();
        for format in TEXTS {
            self = self.own(format, text.clone());
        }
        self
    }
}

fn rank(format: &str) -> u8 {
    match format {
        PORTAL => 2,
        URI_LIST => 3,
        "text/markdown" | "text/html" => 5,
        _ if TEXTS.contains(&format) => 6,
        _ if format.starts_with("application/octet-stream") => 1,
        _ if format.starts_with("image/") => 4,
        _ => 0,
    }
}

/// `name` as it may stand in a format: `_` for what would end it or make a folder of it, no leading dots, and short,
/// with its ending kept.
fn offered_name(name: &str) -> String {
    let clean: String = name
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end()
        .chars()
        .map(|c| match c {
            '"' | '/' | '\\' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let (mut stem, ending) = match clean.rfind('.') {
        Some(at) if at > 0 && clean.len() - at <= 16 => clean.split_at(at),
        _ => (clean.as_str(), ""),
    };
    while stem.len() + ending.len() > NAME {
        let mut chars = stem.chars();
        chars.next_back();
        stem = chars.as_str();
    }
    match stem {
        "" => format!("file{ending}"),
        stem => format!("{stem}{ending}"),
    }
}

/// The line of a `text/uri-list` for a file; `None` for a path that is not absolute.
fn address(path: &std::path::Path) -> Option<String> {
    use std::fmt::Write;
    use std::os::unix::ffi::OsStrExt;

    if !path.is_absolute() {
        return None;
    }
    let mut line = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            line.push(b.into());
        } else {
            let _ = write!(line, "%{b:02X}");
        }
    }
    line.push_str("\r\n");
    Some(line)
}

impl AsMimeTypes for Load {
    fn available(&self) -> Cow<'static, [String]> {
        self.formats.iter().map(|(f, _)| f.to_string()).collect()
    }

    fn as_bytes(&self, mime_type: &str) -> Option<Cow<'static, [u8]>> {
        self.formats
            .iter()
            .find(|(f, _)| f.eq_ignore_ascii_case(mime_type))
            .map(|(_, bytes)| Cow::Owned(bytes.clone()))
    }
}

/// The FileTransfer portal's key for `files`, to hand to [`Load::portal`] before the drag starts. `None` where there
/// is no portal, a file cannot be opened, or there are more files than one bus message carries.
#[cfg(all(feature = "portal", target_os = "linux"))]
pub fn portal_key(files: Vec<PathBuf>) -> cosmic::iced::Task<Option<String>> {
    use cosmic::iced::Task;
    use std::os::unix::fs::OpenOptionsExt;

    /// The most file descriptors a session bus takes in one message.
    const MOST: usize = 16;

    // `O_PATH`: the portal needs no more, and nothing of the file is read. Opening may still take long, where a file is
    // on a phone or a server, so it has a thread of its own.
    let (done, opened) = cosmic::iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let open = |f: &PathBuf| {
            std::fs::File::options()
                .read(true)
                .custom_flags(libc::O_PATH)
                .open(f)
                .ok()
        };
        let files = (files.len() <= MOST)
            .then(|| files.iter().map(open).collect::<Option<Vec<_>>>())
            .flatten();
        let _ = done.send(files);
    });
    Task::future(async move { opened.await.ok().flatten() }).then(|files| match files {
        Some(files) => cosmic::command::file_transfer_send(false, true, files).map(Result::ok),
        None => Task::done(None),
    })
}
