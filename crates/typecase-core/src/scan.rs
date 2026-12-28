//! What is installed on this computer.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use cosmic_text::fontdb;
pub use cosmic_text::fontdb::Database;
use ttf_parser::{Face, Tag, name_id};

use crate::family::{Family, Kind, License, Origin, Style, style_name};

/// The folders fonts can be removed from: the user's own.
pub fn user_folders(home: &Path, data: &Path) -> Vec<PathBuf> {
    vec![data.join("fonts"), home.join(".fonts")]
}

/// Every font programs can use, from the folders fontconfig names.
pub fn system() -> Database {
    let mut db = Database::new();
    db.load_system_fonts();
    db
}

/// The fonts of `db` as families, by name. `user`: the user's own folders.
pub fn families(db: &Database, user: &[PathBuf]) -> Vec<Family> {
    let mut found: BTreeMap<String, Family> = BTreeMap::new();
    for face in db.faces() {
        let path = match &face.source {
            fontdb::Source::File(p) | fontdb::Source::SharedFile(p, _) => p.clone(),
            fontdb::Source::Binary(_) => continue,
        };
        let Some((name, _)) = face.families.first() else {
            continue;
        };
        let Some(read) = db
            .with_face_data(face.id, |bytes, index| {
                Face::parse(bytes, index).ok().map(|f| Read::from(&f))
            })
            .flatten()
        else {
            continue;
        };
        let origin = if user.iter().any(|u| path.starts_with(u)) {
            Origin::User
        } else {
            Origin::System
        };
        let italic = face.style != fontdb::Style::Normal;
        let family = found
            .entry(name.trim().to_string())
            .or_insert_with(|| Family {
                name: name.trim().to_string(),
                kind: read.kind,
                origin,
                styles: Vec::new(),
                license: read.license.clone(),
                files: Vec::new(),
            });
        family.files.push(path.clone());
        if origin == Origin::User {
            family.origin = Origin::User;
        }
        let mut add = |name: String, weight: u16| {
            family.styles.push(Style {
                name,
                weight,
                italic,
                file: path.clone(),
                index: face.index,
            });
        };
        match read.weights {
            Some((min, max)) => (1..=9)
                .map(|w| w * 100)
                .filter(|w| (min..=max).contains(w))
                .for_each(|w| add(style_name(w, italic), w)),
            None => add(
                read.style
                    .unwrap_or_else(|| style_name(face.weight.0, italic)),
                face.weight.0,
            ),
        }
    }
    let mut all: Vec<Family> = found
        .into_values()
        .filter(|f| !f.styles.is_empty())
        .collect();
    for f in &mut all {
        f.files.sort();
        f.files.dedup();
        f.styles
            .sort_by(|a, b| (a.weight, a.italic, &a.name).cmp(&(b.weight, b.italic, &b.name)));
        // The same style from the user's folder and the system's, or from two formats of one font.
        f.styles
            .dedup_by(|a, b| a.weight == b.weight && a.italic == b.italic && a.name == b.name);
    }
    all.sort_by_key(|f| f.name.to_lowercase());
    all
}

/// What the scan takes from the font file itself.
struct Read {
    kind: Kind,
    license: License,
    style: Option<String>,
    /// The weights a variable font covers.
    weights: Option<(u16, u16)>,
}

impl From<&Face<'_>> for Read {
    fn from(face: &Face) -> Read {
        Read {
            kind: kind(face),
            license: license(face),
            style: name(face, name_id::TYPOGRAPHIC_SUBFAMILY)
                .or_else(|| name(face, name_id::SUBFAMILY)),
            weights: face
                .variation_axes()
                .into_iter()
                .find(|a| a.tag == Tag::from_bytes(b"wght"))
                .map(|a| (a.min_value.ceil() as u16, a.max_value.floor() as u16))
                .filter(|(min, max)| (*min..=*max).any(|w| w % 100 == 0)),
        }
    }
}

/// An entry of the font's name table, the English one where there are several.
pub(crate) fn name(face: &Face, id: u16) -> Option<String> {
    let all = || {
        face.names()
            .into_iter()
            .filter(move |n| n.name_id == id && n.is_unicode())
    };
    all()
        .find(|n| n.language_id == 0x0409)
        .or_else(|| all().next())
        .and_then(|n| n.to_string())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn license(face: &Face) -> License {
    let text = name(face, name_id::LICENSE).unwrap_or_default();
    let url = name(face, name_id::LICENSE_URL).unwrap_or_default();
    known_license(&text, &url)
}

/// `text` and `url`: what the font says about its license.
pub fn known_license(text: &str, url: &str) -> License {
    let both = format!("{text} {url}").to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| both.contains(w));
    if has(&[
        "open font license",
        "scripts.sil.org/ofl",
        "openfontlicense.org",
    ]) {
        License::Free("Open Font License")
    } else if has(&["apache license", "apache.org/licenses"]) {
        License::Free("Apache License")
    } else if has(&["ubuntu font licence", "ubuntu font license"]) {
        License::Free("Ubuntu Font License")
    } else if has(&[
        "gnu general public license",
        "gnu freefont",
        "gnu.org/licenses/gpl",
    ]) {
        License::Free("GPL")
    } else if has(&["public domain", "creativecommons.org/publicdomain", "cc0"]) {
        License::Free("Public domain")
    } else if text.is_empty() {
        License::Unknown
    } else {
        License::Other(text.to_string())
    }
}

/// The kinds of the families Google Fonts has, by name (`tools/gen-kinds.py`). Few of them say it themselves.
static KNOWN: LazyLock<HashMap<&'static str, Kind>> = LazyLock::new(|| {
    include_str!("../data/kinds.txt")
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .flat_map(|(kind, names)| {
            let kind = match kind {
                "Serif" => Kind::Serif,
                "Monospace" => Kind::Mono,
                "Handwriting" => Kind::Hand,
                "Display" => Kind::Display,
                "Symbols" => Kind::Symbols,
                _ => Kind::Sans,
            };
            names.split('\t').map(move |n| (n, kind))
        })
        .collect()
});

/// The kind Google gives the family, else what the font says it is: fixed width first, then its family class, then its Panose numbers, then its name.
fn kind(face: &Face) -> Kind {
    let os2 = face
        .raw_face()
        .table(Tag::from_bytes(b"OS/2"))
        .unwrap_or_default();
    let class = os2.get(30).copied().unwrap_or(0);
    let panose = [32, 33].map(|i| os2.get(i).copied().unwrap_or(0));
    let name = name(face, name_id::TYPOGRAPHIC_FAMILY)
        .or_else(|| name_of(face))
        .unwrap_or_default();
    if let Some(k) = KNOWN.get(name.as_str()) {
        return *k;
    }
    // Sign fonts are often fixed in width, and have no letters.
    if face.glyph_index('a').is_none() && face.glyph_index('A').is_none() && is_symbols(&name) {
        return Kind::Symbols;
    }
    if face.is_monospaced() || panose == [2, 9] || name.contains("Mono") {
        return Kind::Mono;
    }
    // Families every Linux has whose files say something else, or nothing.
    if ["C059", "P052", "URW Bookman", "AR PL UMing"]
        .iter()
        .any(|n| name.starts_with(n))
    {
        return Kind::Serif;
    }
    if ["Z003", "AR PL UKai"].iter().any(|n| name.starts_with(n)) {
        return Kind::Hand;
    }
    from_numbers(class, panose).unwrap_or_else(|| from_name(&name))
}

fn name_of(face: &Face) -> Option<String> {
    name(face, name_id::FAMILY)
}

fn is_symbols(name: &str) -> bool {
    let n = name.to_lowercase();
    ["symbol", "emoji", "icon", "dingbat", "awesome", "math"]
        .iter()
        .any(|w| n.contains(w))
}

/// `class`: the high byte of `sFamilyClass`. `panose`: family kind and serif style. `None` when they say nothing.
fn from_numbers(class: u8, panose: [u8; 2]) -> Option<Kind> {
    match class {
        1..=5 | 7 => return Some(Kind::Serif),
        8 => return Some(Kind::Sans),
        9 => return Some(Kind::Display),
        10 => return Some(Kind::Hand),
        12 => return Some(Kind::Symbols),
        _ => {}
    }
    match panose {
        [2, 2..=10] => Some(Kind::Serif),
        [2, 11..=15] => Some(Kind::Sans),
        [3, _] => Some(Kind::Hand),
        [4, _] => Some(Kind::Display),
        [5, _] => Some(Kind::Symbols),
        _ => None,
    }
}

fn from_name(name: &str) -> Kind {
    let n = name.to_lowercase();
    let has = |w: &str| n.contains(w);
    if has("mono") || has("courier") || has("typewriter") {
        Kind::Mono
    } else if is_symbols(name) {
        Kind::Symbols
    } else if has("script") || has("hand") || has("chancery") {
        Kind::Hand
    } else if has("serif") && !has("sans") || has("roman") || has("slab") {
        Kind::Serif
    } else {
        Kind::Sans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fonts_own_numbers_say_the_kind() {
        assert_eq!(
            from_numbers(2, [2, 11]),
            Some(Kind::Serif),
            "the class wins"
        );
        assert_eq!(from_numbers(8, [0, 0]), Some(Kind::Sans));
        assert_eq!(from_numbers(10, [0, 0]), Some(Kind::Hand));
        assert_eq!(from_numbers(0, [2, 10]), Some(Kind::Serif));
        assert_eq!(from_numbers(0, [2, 11]), Some(Kind::Sans));
        assert_eq!(from_numbers(0, [2, 0]), None, "any serif style");
        assert_eq!(from_numbers(0, [0, 0]), None);
    }

    #[test]
    fn a_name_says_the_kind_where_the_numbers_do_not() {
        assert_eq!(from_name("Noto Sans Thai"), Kind::Sans);
        assert_eq!(from_name("Noto Serif Thai"), Kind::Serif);
        assert_eq!(from_name("Sans Serif Pro"), Kind::Sans);
        assert_eq!(from_name("Liberation Mono"), Kind::Mono);
        assert_eq!(from_name("Noto Color Emoji"), Kind::Symbols);
        assert_eq!(from_name("Z003 Chancery"), Kind::Hand);
    }

    #[test]
    fn licenses_are_known_by_text_or_address() {
        let ofl = License::Free("Open Font License");
        assert_eq!(
            known_license(
                "This Font Software is licensed under the SIL Open Font License, Version 1.1.",
                ""
            ),
            ofl
        );
        assert_eq!(known_license("", "http://scripts.sil.org/OFL"), ofl);
        assert_eq!(
            known_license("", "http://www.apache.org/licenses/LICENSE-2.0"),
            License::Free("Apache License")
        );
        assert_eq!(
            known_license("This computer font is part of GNU FreeFont.", ""),
            License::Free("GPL")
        );
        assert_eq!(
            known_license("For one computer only", ""),
            License::Other("For one computer only".into())
        );
        assert_eq!(known_license("", "http://example.com"), License::Unknown);
    }
}
