//! Google Fonts: the list of families, a sample of one, and its files.
//!
//! The list and the files come from the addresses fonts.google.com itself uses. They need no key and are not
//! documented, so everything read from them is checked and nothing is trusted: hosts, names, sizes.

use serde::Deserialize;

use crate::family::Kind;
use crate::net::{Fetch, NetError};

const LIST: &str = "https://fonts.google.com/metadata/fonts";
/// The largest list, sample and font file that is taken.
const LIST_MOST: u64 = 40_000_000;
const SAMPLE_MOST: u64 = 2_000_000;
const FILE_MOST: u64 = 80_000_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: Kind,
    /// Weight, and whether it is italic. By weight, upright first.
    pub styles: Vec<(u16, bool)>,
    /// The writing systems, as Google names them: `latin`, `cyrillic`.
    pub scripts: Vec<String>,
    /// 1 is the most popular.
    pub popularity: u32,
    /// `2026-12-06`.
    pub added: String,
}

impl Entry {
    /// The style of the sample: as in `Family::regular`.
    pub fn regular(&self) -> (u16, bool) {
        self.styles
            .iter()
            .copied()
            .min_by_key(|(w, i)| (*i, w.abs_diff(400), *w))
            .unwrap_or((400, false))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Popular,
    New,
    Name,
}

/// Puts entries in order.
pub fn sort(entries: &mut [Entry], by: Sort) {
    match by {
        Sort::Popular => entries.sort_by_key(|e| e.popularity),
        Sort::New => {
            entries.sort_by(|a, b| (&b.added, a.popularity).cmp(&(&a.added, b.popularity)))
        }
        Sort::Name => entries.sort_by_key(|e| e.name.to_lowercase()),
    }
}

/// The list as it came, for keeping, and what is in it.
pub fn fetch(net: &dyn Fetch) -> Result<(Vec<u8>, Vec<Entry>), NetError> {
    let raw = net.get(LIST, LIST_MOST)?;
    let entries = parse(&raw).ok_or(NetError::Unreadable)?;
    Ok((raw, entries))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawList {
    family_metadata_list: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntry {
    family: String,
    category: String,
    #[serde(default)]
    classifications: Vec<String>,
    #[serde(default)]
    subsets: Vec<String>,
    fonts: std::collections::BTreeMap<String, serde::de::IgnoredAny>,
    #[serde(default)]
    popularity: Option<u32>,
    #[serde(default)]
    date_added: Option<String>,
}

/// Google puts `)]}'` in front of its answers so that no web page can run them.
fn json(raw: &[u8]) -> &[u8] {
    let start = raw.iter().position(|b| *b == b'{').unwrap_or(raw.len());
    &raw[start..]
}

/// `None` when it is not the list, or no family in it can be read. A family that cannot be read is left out.
pub fn parse(raw: &[u8]) -> Option<Vec<Entry>> {
    let list: RawList = serde_json::from_slice(json(raw)).ok()?;
    let entries: Vec<Entry> = list
        .family_metadata_list
        .into_iter()
        .filter_map(|v| serde_json::from_value::<RawEntry>(v).ok())
        .filter_map(entry)
        .collect();
    (!entries.is_empty()).then_some(entries)
}

fn entry(raw: RawEntry) -> Option<Entry> {
    let mut styles: Vec<(u16, bool)> = raw
        .fonts
        .keys()
        .filter_map(|k| match k.strip_suffix('i') {
            Some(w) => Some((w.parse().ok()?, true)),
            None => Some((k.parse().ok()?, false)),
        })
        .collect();
    styles.sort_unstable();
    if styles.is_empty() || raw.family.is_empty() {
        return None;
    }
    let symbols =
        raw.classifications.iter().any(|c| c == "Symbols") || raw.family.ends_with("Emoji");
    let kind = match raw.category.as_str() {
        _ if symbols => Kind::Symbols,
        "Serif" => Kind::Serif,
        "Monospace" => Kind::Mono,
        "Handwriting" => Kind::Hand,
        "Display" => Kind::Display,
        _ => Kind::Sans,
    };
    Some(Entry {
        name: raw.family,
        kind,
        styles,
        scripts: raw.subsets.into_iter().filter(|s| s != "menu").collect(),
        popularity: raw.popularity.unwrap_or(u32::MAX),
        added: raw.date_added.unwrap_or_default(),
    })
}

/// A small font with only the letters of `text`.
pub fn sample(
    net: &dyn Fetch,
    name: &str,
    style: (u16, bool),
    text: &str,
) -> Result<Vec<u8>, NetError> {
    let css = net.get(&sample_address(name, style, text), 200_000)?;
    let css = String::from_utf8(css).map_err(|_| NetError::Unreadable)?;
    let url = font_address(&css).ok_or(NetError::Unreadable)?;
    net.get(&url, SAMPLE_MOST)
}

fn sample_address(name: &str, (weight, italic): (u16, bool), text: &str) -> String {
    let mut letters: Vec<char> = text.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    let letters: String = letters.into_iter().collect();
    format!(
        "https://fonts.googleapis.com/css2?family={}:ital,wght@{},{weight}&text={}",
        encoded(name),
        u8::from(italic),
        encoded(&letters)
    )
    .replace(
        ":ital,wght@0,",
        // A family without italics refuses a request that speaks of them.
        ":wght@",
    )
}

/// The first font address in a style sheet, if it is one of Google's.
fn font_address(css: &str) -> Option<String> {
    let start = css.find("url(")? + 4;
    let end = start + css[start..].find(')')?;
    let url = css[start..end].trim_matches(['"', '\'']);
    from_google(url).then(|| url.to_string())
}

fn from_google(url: &str) -> bool {
    url.starts_with("https://fonts.gstatic.com/")
}

fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b => format!("%{b:02X}"),
        })
        .collect()
}

/// A file of a family: its name without folders, and what is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub name: String,
    pub bytes: Vec<u8>,
}

#[derive(Deserialize)]
struct RawFiles {
    manifest: RawManifest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawManifest {
    #[serde(default)]
    files: Vec<RawText>,
    file_refs: Vec<RawRef>,
}

#[derive(Deserialize)]
struct RawText {
    filename: String,
    contents: String,
}

#[derive(Deserialize)]
struct RawRef {
    filename: String,
    url: String,
}

/// The whole family with its license, for installing. `step` hears how many of how many files are here.
pub fn download(
    net: &dyn Fetch,
    name: &str,
    step: &dyn Fn(usize, usize),
) -> Result<Vec<File>, NetError> {
    let raw = net.get(
        &format!(
            "https://fonts.google.com/download/list?family={}",
            encoded(name)
        ),
        SAMPLE_MOST,
    )?;
    let list: RawFiles = serde_json::from_slice(json(&raw)).map_err(|_| NetError::Unreadable)?;
    let wanted = wanted(&list.manifest.file_refs);
    if wanted.is_empty() {
        return Err(NetError::Unreadable);
    }
    let mut files = Vec::new();
    for (i, r) in wanted.iter().enumerate() {
        step(i, wanted.len());
        files.push(File {
            name: last_part(&r.filename),
            bytes: net.get(&r.url, FILE_MOST)?,
        });
    }
    step(wanted.len(), wanted.len());
    for t in list.manifest.files {
        let name = last_part(&t.filename);
        if ["OFL.txt", "LICENSE.txt", "UFL.txt"].contains(&name.as_str()) {
            files.push(File {
                name,
                bytes: t.contents.into_bytes(),
            });
        }
    }
    Ok(files)
}

/// The variable fonts where there are some: one or two files with every weight under the family's own name. The
/// ready-made ones in `static/` can be split into families such as "Inter 18pt".
fn wanted(all: &[RawRef]) -> Vec<&RawRef> {
    let fonts = |fixed: bool| -> Vec<&RawRef> {
        all.iter()
            .filter(|r| from_google(&r.url) && is_font_name(&r.filename))
            .filter(|r| r.filename.starts_with("static/") == fixed)
            .collect()
    };
    let main = fonts(false);
    if main.is_empty() { fonts(true) } else { main }
}

fn is_font_name(name: &str) -> bool {
    let n = name.to_lowercase();
    n.ends_with(".ttf") || n.ends_with(".otf")
}

fn last_part(name: &str) -> String {
    name.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const TWO: &str = r#"{"axisRegistry": [], "familyMetadataList": [
        {"family": "ABeeZee", "category": "Sans Serif", "classifications": [], "subsets": ["menu", "latin"],
         "fonts": {"400i": {"slant": 4}, "400": {}}, "popularity": 47, "dateAdded": "2012-09-30", "new": 1},
        {"family": "Broken", "category": "Serif", "fonts": 7},
        {"family": "Buda", "category": "Display", "fonts": {"300": {}}, "popularity": 9, "dateAdded": "2010-01-01"},
        {"family": "Icons", "category": "Monospace", "classifications": ["Symbols"], "fonts": {"400": {}}},
        {"family": "Noto Emoji", "category": "Sans Serif", "fonts": {"400": {}}}]}"#;

    struct Fake(HashMap<String, Vec<u8>>);
    impl Fetch for Fake {
        fn get(&self, url: &str, _: u64) -> Result<Vec<u8>, NetError> {
            self.0.get(url).cloned().ok_or(NetError::Status(404))
        }
    }

    #[test]
    fn a_family_that_cannot_be_read_does_not_spoil_the_list() {
        let list = parse(format!(")]}}'\n{TWO}").as_bytes()).unwrap();
        let names: Vec<&str> = list.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["ABeeZee", "Buda", "Icons", "Noto Emoji"]);
        assert_eq!(list[3].kind, Kind::Symbols);
        assert_eq!(list[0].styles, [(400, false), (400, true)]);
        assert_eq!(list[0].scripts, ["latin"]);
        assert_eq!(list[1].regular(), (300, false));
        assert_eq!(list[2].kind, Kind::Symbols);
        assert!(parse(b"<html>sorry</html>").is_none());
        assert!(parse(br#"{"familyMetadataList": []}"#).is_none());
    }

    #[test]
    fn the_three_orders() {
        let mut l = parse(TWO.as_bytes()).unwrap();
        let mut order = |by| {
            sort(&mut l, by);
            l.iter().map(|e| e.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(
            order(Sort::Popular),
            ["Buda", "ABeeZee", "Icons", "Noto Emoji"]
        );
        assert_eq!(order(Sort::New), ["ABeeZee", "Buda", "Icons", "Noto Emoji"]);
        assert_eq!(
            order(Sort::Name),
            ["ABeeZee", "Buda", "Icons", "Noto Emoji"]
        );
    }

    #[test]
    fn a_sample_is_asked_for_with_each_letter_once() {
        assert_eq!(
            sample_address("Open Sans", (400, false), "abba é"),
            "https://fonts.googleapis.com/css2?family=Open%20Sans:wght@400&text=%20ab%C3%A9"
        );
        assert_eq!(
            sample_address("Molle", (400, true), "a"),
            "https://fonts.googleapis.com/css2?family=Molle:ital,wght@1,400&text=a"
        );
    }

    #[test]
    fn only_google_is_asked_for_fonts() {
        let css = |u: &str| format!("@font-face {{ src: url({u}) format('truetype'); }}");
        assert!(font_address(&css("https://fonts.gstatic.com/l/font?kit=x")).is_some());
        assert_eq!(
            font_address(&css("https://fonts.gstatic.com.example.com/x")),
            None
        );
        assert_eq!(font_address(&css("http://fonts.gstatic.com/x")), None);
        assert_eq!(font_address("nothing"), None);
    }

    fn family(refs: &str) -> Fake {
        let list = format!(
            r#")]}}'{{"zipName": "X.zip", "manifest": {{"files": [{{"filename": "OFL.txt", "contents": "free"}},
            {{"filename": "README.txt", "contents": "no"}}], "fileRefs": [{refs}]}}}}"#
        );
        let mut m = HashMap::from([(
            "https://fonts.google.com/download/list?family=My%20Font".to_string(),
            list.into_bytes(),
        )]);
        for n in ["a", "b"] {
            m.insert(
                format!("https://fonts.gstatic.com/{n}"),
                n.as_bytes().to_vec(),
            );
        }
        Fake(m)
    }

    #[test]
    fn variable_fonts_are_taken_and_ready_made_ones_only_without_them() {
        let both = family(
            r#"{"filename": "static/My_18pt-Thin.ttf", "url": "https://fonts.gstatic.com/a"},
               {"filename": "My[wght].ttf", "url": "https://fonts.gstatic.com/b"}"#,
        );
        let steps = std::cell::RefCell::new(vec![]);
        let got = download(&both, "My Font", &|n, of| steps.borrow_mut().push((n, of))).unwrap();
        let names: Vec<&str> = got.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["My[wght].ttf", "OFL.txt"]);
        assert_eq!(got[0].bytes, b"b");
        assert_eq!(steps.into_inner(), [(0, 1), (1, 1)]);
        let fixed =
            family(r#"{"filename": "static/My-Thin.ttf", "url": "https://fonts.gstatic.com/a"}"#);
        assert_eq!(
            download(&fixed, "My Font", &|_, _| {}).unwrap()[0].name,
            "My-Thin.ttf"
        );
    }

    #[test]
    fn a_list_without_usable_files_is_an_error() {
        for refs in [
            "",
            r#"{"filename": "a.ttf", "url": "https://example.com/a"}"#,
            r#"{"filename": "a.sh", "url": "https://fonts.gstatic.com/a"}"#,
        ] {
            assert_eq!(
                download(&family(refs), "My Font", &|_, _| {}),
                Err(NetError::Unreadable),
                "{refs}"
            );
        }
        let missing = family(r#"{"filename": "a.ttf", "url": "https://fonts.gstatic.com/gone"}"#);
        assert_eq!(
            download(&missing, "My Font", &|_, _| {}),
            Err(NetError::Status(404))
        );
    }
}
