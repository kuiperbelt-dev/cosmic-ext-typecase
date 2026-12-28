//! The whole way on real font files, in folders of the test's own.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use cosmic_text::fontdb::Database;
use typecase_core::family::{Family, Kind, License, Origin};
use typecase_core::install::{self, Added, Incoming};
use typecase_core::sample::{self, Ask};
use typecase_core::scan;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}
fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(fixture(name)).unwrap()
}
fn families(folder: &Path, user: &[PathBuf]) -> Vec<Family> {
    let mut db = Database::new();
    db.load_fonts_dir(folder);
    scan::families(&db, user)
}

fn paths(added: &Added) -> Vec<PathBuf> {
    added.files.iter().map(|f| f.path.clone()).collect()
}
fn one(name: &str, bytes: Vec<u8>) -> Incoming {
    Incoming {
        name: name.into(),
        bytes,
    }
}
/// Caveat as another version of itself.
fn newer() -> Vec<u8> {
    let mut b = bytes("Caveat.ttf");
    b.extend([0; 4]);
    b
}

type Tables = Vec<([u8; 4], Vec<u8>)>;

fn tables(font: &[u8]) -> Tables {
    let n32 = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
    let count = u16::from_be_bytes([font[4], font[5]]) as usize;
    (0..count)
        .map(|i| 12 + i * 16)
        .map(|at| {
            let (from, len) = (n32(at + 8), n32(at + 12));
            (
                font[at..at + 4].try_into().unwrap(),
                font[from..from + len].to_vec(),
            )
        })
        .collect()
}

/// A font file of `tables`, to lie at `base` in its file.
fn build(tables: &Tables, base: usize) -> Vec<u8> {
    let mut head = vec![0, 1, 0, 0];
    head.extend((tables.len() as u16).to_be_bytes());
    head.extend([0; 6]);
    let start = base + 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in tables {
        head.extend(tag);
        head.extend([0; 4]);
        head.extend(((start + body.len()) as u32).to_be_bytes());
        head.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
    }
    head.extend(body);
    head
}

fn collection(fonts: &[Vec<u8>]) -> Vec<u8> {
    let mut head = b"ttcf\0\x01\0\0".to_vec();
    head.extend((fonts.len() as u32).to_be_bytes());
    let start = head.len() + 4 * fonts.len();
    let mut body = Vec::new();
    for f in fonts {
        let at = start + body.len();
        head.extend((at as u32).to_be_bytes());
        body.extend(build(&tables(f), at));
    }
    head.extend(body);
    head
}

#[test]
fn families_have_their_kind_origin_and_license() {
    let all = families(&fixture(""), &[]);
    let seen: Vec<(&str, Kind, Origin)> = all
        .iter()
        .map(|f| (f.name.as_str(), f.kind, f.origin))
        .collect();
    assert_eq!(
        seen,
        [
            ("Caveat", Kind::Hand, Origin::System),
            ("Fraunces", Kind::Serif, Origin::System),
            ("JetBrains Mono", Kind::Mono, Origin::System),
        ]
    );
    let own = families(&fixture(""), &[fixture("")]);
    assert!(own.iter().all(|f| f.origin == Origin::User));
    let ofl = License::Free("Open Font License");
    assert!(all.iter().all(|f| f.license == ofl));
}

#[test]
fn a_font_is_added_removed_and_brought_back() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts");
    let user = [fonts.clone()];
    let (incoming, bad) = install::read(&[fixture("Caveat.ttf"), fixture("OFL.txt")]);
    assert_eq!(bad.no_font, ["OFL.txt"]);
    let license = Incoming {
        name: "OFL.txt".into(),
        bytes: b"free".to_vec(),
    };
    let added = install::add(&incoming, Some(&license), &fonts);
    assert_eq!(added.families, ["Caveat"]);
    assert_eq!(
        paths(&added),
        [
            fonts.join("typecase/Caveat/Caveat.ttf"),
            fonts.join("typecase/Caveat/OFL.txt")
        ]
    );
    let again = install::add(&incoming, None, &fonts);
    assert_eq!(
        (again.files.len(), again.had),
        (0, vec!["Caveat".to_string()])
    );

    let here = families(&fonts, &user);
    assert_eq!((here.len(), here[0].origin), (1, Origin::User));
    let gone = install::remove(&here[0].files, &user, dir.path()).unwrap();
    assert!(
        !fonts.join("typecase/Caveat").exists(),
        "the license goes along"
    );
    assert!(families(&fonts, &user).is_empty());
    assert_eq!(install::put_back(&gone), 0);
    assert_eq!(families(&fonts, &user)[0].name, "Caveat");
    assert!(fonts.join("typecase/Caveat/OFL.txt").exists());
}

#[test]
fn undo_of_adding_leaves_nothing_behind() {
    let dir = tempfile::tempdir().unwrap();
    let (incoming, _) = install::read(&[fixture("Caveat.ttf")]);
    let added = install::add(&incoming, None, dir.path());
    install::take_back(&added.files, &[dir.path().into()], dir.path()).unwrap();
    assert_eq!(
        std::fs::read_dir(dir.path().join("typecase"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn another_file_of_the_same_name_is_kept_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("typecase/Caveat");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Caveat.ttf"), "older").unwrap();
    let (incoming, _) = install::read(&[fixture("Caveat.ttf")]);
    let added = install::add(&incoming, None, dir.path());
    assert_eq!(paths(&added), [folder.join("Caveat 2.ttf")]);
    assert_eq!(std::fs::read(folder.join("Caveat.ttf")).unwrap(), b"older");
}

#[test]
fn system_fonts_are_not_removed() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("system/a.ttf");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "a").unwrap();
    let e = install::remove(
        std::slice::from_ref(&file),
        &[dir.path().join("fonts")],
        dir.path(),
    )
    .unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
    assert!(file.exists());
}

#[test]
fn a_removal_that_stops_halfway_brings_the_first_files_back() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts");
    std::fs::create_dir_all(&fonts).unwrap();
    let here = fonts.join("a.ttf");
    std::fs::write(&here, "a").unwrap();
    let files = [here.clone(), fonts.join("missing.ttf")];
    assert!(install::remove(&files, &[fonts], dir.path()).is_err());
    assert!(here.exists());
}

#[test]
fn a_zip_file_gives_its_fonts_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fonts.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    for (name, body) in [
        ("Caveat/../../Caveat.ttf", bytes("Caveat.ttf")),
        ("__MACOSX/Caveat/._Caveat.ttf", bytes("Caveat.ttf")),
        ("readme.txt", b"hello".to_vec()),
        ("broken.ttf", b"no font".to_vec()),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip.finish().unwrap();
    let (fonts, bad) = install::read(std::slice::from_ref(&path));
    assert_eq!(
        fonts.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
        ["Caveat.ttf"]
    );
    assert_eq!(bad.no_font, ["broken.ttf"]);
    let raw = std::fs::read(&path).unwrap();
    std::fs::write(&path, &raw[..raw.len() / 2]).unwrap();
    let (fonts, bad) = install::read(&[path]);
    assert_eq!((fonts.len(), bad.no_font.len()), (0, 0));
    assert_eq!(bad.damaged, ["fonts.zip"]);
}

fn ask(text: &str) -> Ask {
    Ask {
        font: Arc::new(bytes("Caveat.ttf")),
        index: 0,
        weight: 400,
        text: text.into(),
        size: 32.0,
        line: 48.0,
        width: None,
        color: [10, 20, 30],
    }
}

#[test]
fn a_sample_is_drawn_in_its_color_and_as_wide_as_its_text() {
    let short = sample::draw(&ask("Quiz")).unwrap();
    let long = sample::draw(&ask("Quiz the brown fox")).unwrap();
    assert_eq!((short.height, long.height), (48, 48));
    assert!(long.width > short.width * 2);
    let inked: Vec<&[u8]> = short.rgba.chunks(4).filter(|p| p[3] == 255).collect();
    assert!(inked.len() > 50);
    assert!(inked.iter().all(|p| p[..3] == [10, 20, 30]));
    assert!(
        sample::draw(&Ask {
            font: Arc::new(b"no font".to_vec()),
            ..ask("a")
        })
        .is_none()
    );
}

#[test]
fn long_text_wraps_at_the_width() {
    let p = sample::draw(&Ask {
        width: Some(160.0),
        ..ask("Quiz the brown fox about jazz")
    })
    .unwrap();
    assert!(p.width <= 160, "{}", p.width);
    assert!(
        p.height >= 96 && p.height.is_multiple_of(48),
        "{}",
        p.height
    );
}

#[test]
fn a_font_without_the_letters_shows_its_own() {
    let caveat = bytes("Caveat.ttf");
    assert_eq!(sample::text_for(&caveat, 0, "the fox"), "the fox");
    let own = sample::text_for(&caveat, 0, "Привет");
    assert!(
        own.chars()
            .all(|c| "Quiz the brown fox about jazz".contains(c)),
        "{own}"
    );
    assert!(own.chars().count() >= 8, "{own}");
}

#[test]
fn each_character_is_in_its_own_cell() {
    let p = sample::draw_cells(&ask("Qz")).unwrap();
    assert_eq!((p.width, p.height), (96, 48));
    let inked = |from: usize, to: usize| {
        (0..48)
            .flat_map(|y| (from..to).map(move |x| (y * 96 + x) * 4 + 3))
            .filter(|at| p.rgba[*at] > 0)
            .count()
    };
    assert!(inked(0, 48) > 30 && inked(48, 96) > 30);
    assert_eq!(inked(44, 52), 0, "nothing at the border of the two");
}

#[test]
fn deleting_takes_every_file_of_a_font() {
    let dir = tempfile::tempdir().unwrap();
    let (system, fonts) = (dir.path().join("system"), dir.path().join("fonts"));
    let user = [fonts.clone()];
    std::fs::create_dir_all(&system).unwrap();
    std::fs::copy(fixture("Caveat.ttf"), system.join("Caveat.ttf")).unwrap();
    for b in [bytes("Caveat.ttf"), newer()] {
        install::add(&[one("Caveat.ttf", b)], None, &fonts);
    }
    let all = families(dir.path(), &user);
    assert_eq!((all.len(), all[0].styles.len()), (1, 1));
    let folder = fonts.join("typecase/Caveat");
    assert_eq!(
        all[0].files,
        [
            folder.join("Caveat 2.ttf"),
            folder.join("Caveat.ttf"),
            system.join("Caveat.ttf")
        ]
    );
}

#[test]
fn undo_of_adding_leaves_a_later_file_of_the_same_name() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("fonts");
    let user = [fonts.clone()];
    let first = install::add(&[one("Caveat.ttf", bytes("Caveat.ttf"))], None, &fonts);
    install::remove(&paths(&first), &user, dir.path()).unwrap();
    let second = install::add(&[one("Caveat.ttf", newer())], None, &fonts);
    assert_eq!(paths(&first), paths(&second));
    install::take_back(&first.files, &user, dir.path()).unwrap();
    assert!(paths(&second)[0].exists());
    install::take_back(&second.files, &user, dir.path()).unwrap();
    assert!(!paths(&second)[0].exists());
    let trash = std::fs::read_dir(dir.path().join("Trash/files")).unwrap();
    assert_eq!(trash.count(), 2, "nothing is gone for good");
}

#[test]
fn a_collection_names_each_family_and_the_place_of_its_font() {
    let dir = tempfile::tempdir().unwrap();
    let file = collection(&[bytes("Fraunces.ttf"), bytes("Caveat.ttf")]);
    assert_eq!(install::families_in(&file), ["Fraunces", "Caveat"]);
    std::fs::write(dir.path().join("two.ttc"), file).unwrap();
    let all = families(dir.path(), &[]);
    assert_eq!(
        (all[0].name.as_str(), all[0].regular().index),
        ("Caveat", 1)
    );
    assert_eq!(all[0].files, all[1].files);
    let mut endless = b"ttcf\0\x01\0\0".to_vec();
    endless.extend([0xFF; 8]);
    assert!(install::families_in(&endless).is_empty());
    let caveat = bytes("Caveat.ttf");
    assert!(
        install::families_in(&caveat[..caveat.len() - 100]).is_empty(),
        "a download that stopped early"
    );
}

#[test]
fn a_damaged_entry_does_not_end_the_zip_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("fonts.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mark = [0xAB; 5000];
    for (name, body) in [
        ("damaged.ttf", mark.to_vec()),
        ("Caveat.ttf", bytes("Caveat.ttf")),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip.finish().unwrap();
    let mut raw = std::fs::read(&path).unwrap();
    let at = raw.windows(5000).position(|w| w == mark).unwrap();
    raw[at + 9] = 1;
    std::fs::write(&path, raw).unwrap();
    let (fonts, bad) = install::read(&[path]);
    assert_eq!((fonts.len(), fonts[0].name.as_str()), (1, "Caveat.ttf"));
    assert_eq!(bad.no_font, ["damaged.ttf"]);
}

#[test]
fn names_from_outside_stay_in_the_folder_and_get_an_ending() {
    let dir = tempfile::tempdir().unwrap();
    let fonts = dir.path().join("a/fonts");
    let added = install::add(&[one("../../../evil", bytes("Caveat.ttf"))], None, &fonts);
    let path = &paths(&added)[0];
    assert_eq!(path.parent().unwrap(), fonts.join("typecase/Caveat"));
    assert_eq!(families(&fonts, &[]).len(), 1, "{path:?} is found again");
    let mut hostile = tables(&bytes("Caveat.ttf"));
    let name = &mut hostile.iter_mut().find(|t| &t.0 == b"name").unwrap().1;
    // "Caveat" in the two-byte letters of the name table becomes "/../..".
    let wide = |s: &str| s.bytes().flat_map(|b| [0, b]).collect::<Vec<u8>>();
    for at in 0..name.len() - 12 {
        if name[at..at + 12] == wide("Caveat") {
            name[at..at + 12].copy_from_slice(&wide("/../.."));
        }
    }
    let hostile = build(&hostile, 0);
    assert_eq!(install::families_in(&hostile), ["/../.."]);
    let added = install::add(&[one("x.ttf", hostile)], None, &fonts);
    assert!(paths(&added)[0].starts_with(fonts.join("typecase")));
    assert!(
        !paths(&added)[0]
            .components()
            .any(|c| c == std::path::Component::ParentDir)
    );
}

#[test]
fn a_font_with_giant_letters_is_not_drawn() {
    let mut t = tables(&bytes("Caveat.ttf"));
    // 16 units to the size instead of 1000: every letter is 62 times as large.
    let head = &mut t.iter_mut().find(|t| &t.0 == b"head").unwrap().1;
    head[18..20].copy_from_slice(&16u16.to_be_bytes());
    let giant = Ask {
        font: Arc::new(build(&t, 0)),
        size: 96.0,
        ..ask("Quiz the brown fox about jazz")
    };
    assert!(sample::draw(&giant).is_none());
    assert!(sample::draw_cells(&giant).is_none());
    assert!(
        sample::draw(&Ask {
            font: Arc::new(bytes("Caveat.ttf")),
            ..giant
        })
        .is_some()
    );
}

#[test]
fn overlapping_ranges_of_characters_are_walked_once() {
    let mut t = tables(&bytes("Caveat.ttf"));
    let groups = 300u32;
    let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
    cmap.extend((16 + 12 * groups).to_be_bytes());
    cmap.extend([0; 4]);
    cmap.extend(groups.to_be_bytes());
    for _ in 0..groups {
        for n in [0x3000u32, 0x10_FFFF, 1] {
            cmap.extend(n.to_be_bytes());
        }
    }
    t.iter_mut().find(|t| &t.0 == b"cmap").unwrap().1 = cmap;
    let all = sample::characters_in(&build(&t, 0), 0);
    assert!(all.is_sorted() && all.windows(2).all(|w| w[0] != w[1]));
    assert!(all.len() < 0x40000, "{}", all.len());
}
