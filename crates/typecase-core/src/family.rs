//! What a font family is to the user.

use std::path::PathBuf;

/// The kinds the list can be narrowed to, as Google Fonts names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Sans,
    Serif,
    Mono,
    Hand,
    Display,
    /// Icons and signs. Under "All" only.
    Symbols,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// In the user's own fonts folder: it can be removed.
    User,
    System,
}

/// What the license lets people do, as far as the file says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum License {
    /// Free for every use: its short name.
    Free(&'static str),
    /// The text in the file, which is not one of the known free ones.
    Other(String),
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Style {
    pub name: String,
    pub weight: u16,
    pub italic: bool,
    pub file: PathBuf,
    /// The place of the font in a collection file.
    pub index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    pub name: String,
    pub kind: Kind,
    pub origin: Origin,
    /// By weight, upright before italic.
    pub styles: Vec<Style>,
    pub license: License,
    /// Every file with a font of this name, each once: also those whose styles are in another one already.
    pub files: Vec<PathBuf>,
}

impl Family {
    /// The style that stands for the family: upright, as near to Regular as there is.
    pub fn regular(&self) -> &Style {
        self.styles
            .iter()
            .min_by_key(|s| (s.italic, s.weight.abs_diff(400), s.weight))
            .expect("a family has a style")
    }
}

/// The usual English name of a weight and slant.
pub fn style_name(weight: u16, italic: bool) -> String {
    let w = match weight {
        0..=149 => "Thin",
        150..=249 => "ExtraLight",
        250..=349 => "Light",
        350..=449 => "Regular",
        450..=549 => "Medium",
        550..=649 => "SemiBold",
        650..=749 => "Bold",
        750..=849 => "ExtraBold",
        _ => "Black",
    };
    match (w, italic) {
        ("Regular", true) => "Italic".into(),
        (w, true) => format!("{w} Italic"),
        (w, false) => w.into(),
    }
}
