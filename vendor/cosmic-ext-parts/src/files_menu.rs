//! An app's own entry in the right-click menu of COSMIC Files: one entry of the person's list of actions there. The
//! list is theirs, so it is edited as text: their entries, comments and fields this code does not know stay byte for
//! byte.

use std::fs;
use std::io::{self, Write};
use std::ops::Range;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::new_id::xdg;

const FILE: &str = "cosmic/com.system76.CosmicFiles/v1/context_actions";

/// What the entry runs, and for what it shows.
#[derive(Clone, Copy, Debug)]
pub struct Action {
    /// The program's name; an entry that names it with a folder in front is the same one.
    pub program: &'static str,
    /// The words after it, as Files reads them: `%F` stands for all picked paths.
    pub words: &'static str,
    pub selection: Selection,
}

/// The picked things the entry shows for, by Files' own names.
#[derive(Clone, Copy, Debug)]
pub enum Selection {
    Any,
    Files,
    Folders,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    On,
    Off,
    /// The file is there and is not a list: it is left alone.
    Unreadable,
}

#[derive(Clone, Debug)]
pub struct FilesMenu {
    pub action: Action,
    /// The person's list.
    pub file: PathBuf,
    /// The system's lists, which Files reads while the person has none.
    pub defaults: Vec<PathBuf>,
}

impl FilesMenu {
    pub fn from_env(action: Action) -> Option<FilesMenu> {
        let file = xdg("XDG_CONFIG_HOME", ".config")?.join(FILE);
        let shared =
            std::env::var_os("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into());
        let defaults = std::env::split_paths(&shared)
            .map(|dir| dir.join(FILE))
            .collect();
        Some(FilesMenu {
            action,
            file,
            defaults,
        })
    }

    pub fn state(&self) -> State {
        let Ok(text) = self.read() else {
            return State::Unreadable;
        };
        match List::of(&text, &self.action) {
            Some(list) if list.items.iter().any(|item| item.ours) => State::On,
            Some(_) => State::Off,
            None => State::Unreadable,
        }
    }

    /// Adds our entry under `name`, or takes it out. An entry of ours that is there already stays as it is.
    pub fn set(&self, on: bool, name: &str) -> io::Result<()> {
        for _ in 0..5 {
            if self.try_set(on, name)? {
                return Ok(());
            }
        }
        Err(io::ErrorKind::ResourceBusy.into())
    }

    /// False when the list was changed by someone else meanwhile, so that it has to be read again.
    fn try_set(&self, on: bool, name: &str) -> io::Result<bool> {
        let text = self.read()?;
        let list = List::of(&text, &self.action)
            .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidData))?;
        let new = if on {
            if list.items.iter().any(|item| item.ours) {
                return Ok(true);
            }
            list.with(&text, &self.action.entry(name))
        } else {
            if !list.items.iter().any(|item| item.ours) {
                return Ok(true);
            }
            list.without(&text)
        };
        if List::of(&new, &self.action).is_none() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        self.write(&text, &new)
    }

    fn read(&self) -> io::Result<String> {
        for file in std::iter::once(&self.file).chain(&self.defaults) {
            match fs::read_to_string(file) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                read => return read,
            }
        }
        Ok("[\n]\n".to_owned())
    }

    /// Puts `text` in the place of `before` in one step, unless the list is no longer that. A link stays a link. Files
    /// skips the changes of names that start with `.atomicwrite`.
    fn write(&self, before: &str, text: &str) -> io::Result<bool> {
        let file = fs::canonicalize(&self.file).unwrap_or_else(|_| self.file.clone());
        let folder = file.parent().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(folder)?;
        let part = folder.join(format!(
            ".atomicwrite-{}-{}",
            self.action.program,
            std::process::id()
        ));
        let written = (|| {
            let mut new = fs::File::create(&part)?;
            if let Ok(old) = fs::metadata(&file) {
                new.set_permissions(fs::Permissions::from_mode(old.permissions().mode()))?;
            }
            new.write_all(text.as_bytes())?;
            new.sync_all()?;
            if self.read()? != before {
                return Ok(false);
            }
            fs::rename(&part, &file)?;
            Ok(true)
        })();
        if !matches!(written, Ok(true)) {
            let _ = fs::remove_file(&part);
        }
        written
    }
}

impl Action {
    /// The text of the entry under `name`, as it goes into the list.
    fn entry(&self, name: &str) -> String {
        // Quoting a string cannot fail.
        let name = ron::to_string(name).unwrap_or_default();
        let step = ron::to_string(&format!("{} {}", self.program, self.words)).unwrap_or_default();
        format!(
            "    (\n        name: {name},\n        confirm: false,\n        selection: {:?},\n        \
             steps: [{step}],\n    ),\n",
            self.selection
        )
    }

    /// Whether every step of the entry starts this program with the words that stand before the
    /// picked paths, whatever its name and the rest say.
    fn is(&self, entry: &str) -> bool {
        #[derive(Deserialize)]
        struct Steps {
            #[serde(default)]
            steps: Vec<String>,
        }
        let fixed = || {
            let words = self.words.split_whitespace();
            words.take_while(|word| !word.starts_with('%'))
        };
        ron::from_str::<Steps>(entry).is_ok_and(|entry| {
            !entry.steps.is_empty()
                && entry.steps.iter().all(|step| {
                    let mut words = step.split_whitespace();
                    let program = words.next().map(Path::new).and_then(Path::file_name);
                    program.is_some_and(|p| p == self.program)
                        && fixed().all(|word| words.next() == Some(word))
                })
        })
    }
}

struct Item {
    /// From its first character to its last, without the comma.
    text: Range<usize>,
    comma: Option<usize>,
    ours: bool,
}

/// Where the entries of a list stand in its text.
struct List {
    items: Vec<Item>,
    /// The list's closing bracket.
    close: usize,
}

impl List {
    fn of(text: &str, action: &Action) -> Option<List> {
        ron::from_str::<Vec<IgnoredAny>>(text).ok()?;
        let bytes = text.as_bytes();
        let mut items = Vec::new();
        let mut depth = 0usize;
        // The entry being read, from its first character to after its last.
        let mut item: Option<Range<usize>> = None;
        let mut at = 0;
        // Attributes before the list have brackets of their own.
        let mut listed = false;
        while at < bytes.len() {
            let after = match bytes[at] {
                b' ' | b'\t' | b'\r' | b'\n' => {
                    at += 1;
                    continue;
                }
                b'/' if bytes.get(at + 1) == Some(&b'/') => {
                    at = find(bytes, at, b"\n")?;
                    continue;
                }
                b'/' if bytes.get(at + 1) == Some(&b'*') => {
                    at = after_comment(bytes, at)?;
                    continue;
                }
                b'#' if !listed => {
                    at = find(bytes, at, b"]")? + 1;
                    continue;
                }
                b'[' if !listed => {
                    listed = true;
                    at += 1;
                    continue;
                }
                b']' if depth == 0 => {
                    items.extend(
                        item.take()
                            .map(|text_| Item::new(action, text, text_, None)),
                    );
                    return Some(List { items, close: at });
                }
                b',' if depth == 0 => {
                    items.extend(
                        item.take()
                            .map(|text_| Item::new(action, text, text_, Some(at))),
                    );
                    at += 1;
                    continue;
                }
                b'(' | b'[' | b'{' => {
                    depth += 1;
                    at + 1
                }
                b')' | b']' | b'}' => {
                    depth = depth.checked_sub(1)?;
                    at + 1
                }
                b'"' | b'\'' => after_quoted(bytes, at)?,
                b'r' if raw_string(bytes, at).is_some() => {
                    let hashes = raw_string(bytes, at)?;
                    let end = format!("\"{}", "#".repeat(hashes));
                    find(bytes, at + hashes + 2, end.as_bytes())? + end.len()
                }
                _ => at + 1,
            };
            item.get_or_insert(at..after).end = after;
            at = after;
        }
        None
    }

    /// `entry` as the last one.
    fn with(&self, text: &str, entry: &str) -> String {
        let mut new = text[..self.close].to_owned();
        if let Some(last) = self.items.last().filter(|item| item.comma.is_none()) {
            new.insert(last.text.end, ',');
        }
        new.truncate(new.trim_end_matches([' ', '\t']).len());
        if !new.ends_with('\n') {
            new.push('\n');
        }
        new.push_str(entry);
        new.push_str(&text[self.close..]);
        new
    }

    /// Without our entries, each with its comma and the lines it alone stood on.
    fn without(&self, text: &str) -> String {
        let mut new = text.to_owned();
        for item in self.items.iter().rev().filter(|item| item.ours) {
            let mut start = item.text.start;
            let mut end = item.comma.map_or(item.text.end, |comma| comma + 1);
            let line = text[..start].trim_end_matches([' ', '\t']).len();
            let rest = text[end..].trim_start_matches([' ', '\t', '\r']);
            if text[..line].ends_with('\n') && rest.starts_with('\n') {
                start = line;
                end = text.len() - rest.len() + 1;
            }
            new.replace_range(start..end, "");
        }
        new
    }
}

impl Item {
    fn new(action: &Action, whole: &str, text: Range<usize>, comma: Option<usize>) -> Item {
        let ours = action.is(&whole[text.clone()]);
        Item { text, comma, ours }
    }
}

fn find(bytes: &[u8], from: usize, what: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(what.len())
        .position(|w| w == what)
        .map(|n| from + n)
}

/// After a `/* */` comment, which may hold others.
fn after_comment(bytes: &[u8], mut at: usize) -> Option<usize> {
    let mut depth = 0usize;
    while at + 1 < bytes.len() {
        match &bytes[at..at + 2] {
            b"/*" => depth += 1,
            b"*/" => depth -= 1,
            _ => {
                at += 1;
                continue;
            }
        }
        at += 2;
        if depth == 0 {
            return Some(at);
        }
    }
    None
}

/// After a string or a character.
fn after_quoted(bytes: &[u8], start: usize) -> Option<usize> {
    let mut at = start + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b if b == bytes[start] => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

/// The number of `#` of a raw string that starts at `at`.
fn raw_string(bytes: &[u8], at: usize) -> Option<usize> {
    let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
    if at > 0 && word(&bytes[at - 1]) && bytes[at - 1] != b'b' {
        return None;
    }
    let hashes = bytes[at + 1..].iter().take_while(|&&b| b == b'#').count();
    (bytes.get(at + 1 + hashes) == Some(&b'"')).then_some(hashes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persons_own_actions_survive_on_and_off() {
        let theirs = r##"// mine
[
    (name: "Shrink ], (", confirm: true, newer: Some((a: [1])), steps: ["mogrify -resize 50% %F"]),
    /* kept */ (name: r#"Both "#, steps: ["cp %f /tmp", "cosmic-ext-canopus --path %f"]) // last
]
"##;
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("context_actions");
        fs::write(&file, theirs).unwrap();
        let menu = FilesMenu {
            action: Action {
                program: "cosmic-ext-canopus",
                words: "--path %F",
                selection: Selection::Any,
            },
            file: file.clone(),
            defaults: Vec::new(),
        };
        menu.set(true, "Past versions").unwrap();
        menu.set(true, "Past versions").unwrap();
        let on = fs::read_to_string(&file).unwrap();
        assert_eq!(menu.state(), State::On);
        assert_eq!(on.matches("--path %F").count(), 1);
        // Renamed by the person, with a full path: still ours.
        fs::write(
            &file,
            on.replace(
                "cosmic-ext-canopus --path %F",
                "/usr/bin/cosmic-ext-canopus --path %f",
            ),
        )
        .unwrap();
        menu.set(false, "Past versions").unwrap();
        assert_eq!(menu.state(), State::Off);
        let off = fs::read_to_string(&file).unwrap();
        // Their text, with the one comma that the entry after it needed.
        assert_eq!(off, theirs.replace("%f\"]) // last", "%f\"]), // last"));

        fs::write(&file, "[(name: ").unwrap();
        assert_eq!(menu.state(), State::Unreadable);
        assert!(menu.set(true, "Past versions").is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "[(name: ");
    }
}
