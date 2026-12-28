//! What the core sees on this computer and at Google, with times. Reads only.
//!
//!   look          the installed families
//!   look google   the catalog, a sample and one family's files, kept nowhere

use std::path::PathBuf;
use std::time::Instant;
use typecase_core::{catalog, group, net::Web, scan};

fn main() {
    let t = Instant::now();
    if std::env::args().nth(1).as_deref() == Some("google") {
        let web = Web::default();
        let (raw, list) = catalog::fetch(&web).unwrap();
        println!(
            "{} families, {} bytes, {:?}",
            list.len(),
            raw.len(),
            t.elapsed()
        );
        for name in ["Lobster", "Buda", "Molle", "Noto Color Emoji"] {
            let e = list.iter().find(|e| e.name == name).unwrap();
            let t = Instant::now();
            let got =
                catalog::sample(&web, name, e.regular(), "Quiz the brown fox").map(|b| b.len());
            println!(
                "sample {name} {:?}: {got:?}, {:?}",
                e.regular(),
                t.elapsed()
            );
        }
        for name in ["Inter", "Poppins"] {
            let t = Instant::now();
            let files = catalog::download(&web, name, &|_, _| {}).unwrap();
            println!(
                "{name} in {:?}: {:?}",
                t.elapsed(),
                files
                    .iter()
                    .map(|f| (&f.name, f.bytes.len()))
                    .collect::<Vec<_>>()
            );
        }
        return;
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let all = scan::families(
        &scan::system(),
        &scan::user_folders(&home, &home.join(".local/share")),
    );
    let every: Vec<usize> = (0..all.len()).collect();
    let rows = group::rows(&all, &every);
    println!(
        "{} families, {} rows, {:?}",
        all.len(),
        rows.len(),
        t.elapsed()
    );
    for r in rows {
        match r {
            group::Row::One(i) => println!(
                "{:?} {:?} {} ({}) {:?}",
                all[i].kind,
                all[i].origin,
                all[i].name,
                all[i].styles.len(),
                all[i].license
            ),
            group::Row::Group { name, members, .. } => println!("GROUP {name}: {}", members.len()),
        }
    }
}
