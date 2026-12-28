//! Sample texts, and names for kinds, licenses and writing systems.

use typecase_core::family::{Kind, License};

use crate::fl;

/// Has every letter of the alphabet.
pub const SAMPLE: &str = "Sphinx of black quartz, judge my vow";
pub const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ abcdefghijklmnopqrstuvwxyz";
pub const FIGURES: &str = "0123456789 &@#%$€£ .,:;!?()[]{}“”‘’*/+–=";

pub const KINDS: [Kind; 5] = [
    Kind::Sans,
    Kind::Serif,
    Kind::Mono,
    Kind::Hand,
    Kind::Display,
];

pub fn kind(k: Kind) -> String {
    match k {
        Kind::Sans => fl!("kind-sans"),
        Kind::Serif => fl!("kind-serif"),
        Kind::Mono => fl!("kind-mono"),
        Kind::Hand => fl!("kind-hand"),
        Kind::Display => fl!("kind-display"),
        Kind::Symbols => fl!("kind-symbols"),
    }
}

/// The license in one line. `None`: the font says nothing.
pub fn license(l: &License) -> Option<String> {
    match l {
        License::Free(name) => {
            let name = *name;
            Some(fl!("license-free", name = name))
        }
        License::Other(text) => {
            let line = text.lines().next().unwrap_or_default().trim();
            let mut short: String = line.chars().take(60).collect();
            if short.len() < line.len() {
                short.push('…');
            }
            Some(fl!("license-other", text = short))
        }
        License::Unknown => None,
    }
}

/// The writing systems to choose from: Google's name, ours, and a line of text in it.
pub const SCRIPTS: [(&str, &str, &str); 18] = [
    ("latin", "Latin", SAMPLE),
    ("arabic", "Arabic", "نص حكيم له سر قاطع وذو شأن عظيم"),
    ("armenian", "Armenian", "Բոլոր մարդիկ ծնվում են ազատ"),
    ("bengali", "Bengali", "সমস্ত মানুষ স্বাধীনভাবে জন্মগ্রহণ করে"),
    (
        "chinese-simplified",
        "Chinese (simplified)",
        "人人生而自由，在尊严和权利上一律平等",
    ),
    (
        "chinese-traditional",
        "Chinese (traditional)",
        "人人生而自由，在尊嚴和權利上一律平等",
    ),
    ("cyrillic", "Cyrillic", "Съешь же ещё этих мягких булок"),
    ("devanagari", "Devanagari", "सभी मनुष्यों को गौरव और अधिकार"),
    ("georgian", "Georgian", "ყველა ადამიანი იბადება თავისუფალი"),
    ("greek", "Greek", "Ξεσκεπάζω την ψυχοφθόρα βδελυγμία"),
    ("gujarati", "Gujarati", "બધા મનુષ્યો સ્વતંત્ર જન્મે છે"),
    ("hebrew", "Hebrew", "עטלף אבק נס דרך מזגן שהתפוצץ"),
    ("japanese", "Japanese", "いろはにほへと ちりぬるを 永遠"),
    ("khmer", "Khmer", "មនុស្សទាំងអស់កើតមកមានសេរីភាព"),
    ("korean", "Korean", "다람쥐 헌 쳇바퀴에 타고파"),
    ("tamil", "Tamil", "மனிதப் பிறவியினர் சகலரும்"),
    ("thai", "Thai", "เป็นมนุษย์สุดประเสริฐเลิศคุณค่า"),
    (
        "vietnamese",
        "Vietnamese",
        "Mọi người sinh ra đều được tự do",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_has_every_letter() {
        let s = SAMPLE.to_lowercase();
        assert_eq!(('a'..='z').find(|c| !s.contains(*c)), None);
    }

    #[test]
    fn a_long_license_is_one_short_line() {
        let text = format!("{}\nmore", "word ".repeat(40));
        let got = license(&License::Other(text)).unwrap();
        assert!(
            got.ends_with('…') && !got.contains('\n') && got.len() < 130,
            "{got}"
        );
        assert_eq!(license(&License::Unknown), None);
    }
}
