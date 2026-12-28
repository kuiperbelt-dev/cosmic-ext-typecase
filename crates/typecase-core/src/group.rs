//! The many families of one design, such as Noto Sans for each writing system, as one row.

use crate::family::{Family, Origin};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// The place of a family in the list.
    One(usize),
    /// `head`: the family that stands for the group. `members`: all of them, `head` too.
    Group {
        name: String,
        head: usize,
        members: Vec<usize>,
    },
}

/// Designs that come as one family for each writing system or region, the longer names first.
const DESIGNS: [&str; 7] = [
    "Noto Sans Mono",
    "Noto Serif Display",
    "Noto Sans Display",
    "Noto Serif",
    "Noto Sans",
    "AR PL UKai",
    "AR PL UMing",
];

/// The group `family` is in, where its design has several families. Only the system's families are put together.
pub fn of(family: &Family) -> Option<&'static str> {
    (family.origin == Origin::System)
        .then(|| design(&family.name))
        .flatten()
}

/// The design a family belongs to.
fn design(name: &str) -> Option<&'static str> {
    DESIGNS
        .into_iter()
        .find(|d| name == *d || name.strip_prefix(d).is_some_and(|r| r.starts_with(' ')))
}

/// The rows for `families` (places in `all`, in the order shown): one for a group where several of it are shown.
pub fn rows(all: &[Family], families: &[usize]) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for &i in families {
        let Some(d) = of(&all[i]) else {
            rows.push(Row::One(i));
            continue;
        };
        let there = rows
            .iter_mut()
            .find(|r| matches!(r, Row::Group { name, .. } if name == d));
        match there {
            Some(Row::Group { head, members, .. }) => {
                members.push(i);
                if all[i].name == d {
                    *head = i;
                }
            }
            _ => rows.push(Row::Group {
                name: d.to_string(),
                head: i,
                members: vec![i],
            }),
        }
    }
    for r in &mut rows {
        if let Row::Group { members, .. } = r
            && let [only] = members[..]
        {
            *r = Row::One(only);
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::family::{Kind, License, Style};

    fn family(name: &str, origin: Origin) -> Family {
        Family {
            name: name.into(),
            kind: Kind::Sans,
            origin,
            styles: vec![Style {
                name: "Regular".into(),
                weight: 400,
                italic: false,
                file: "a.ttf".into(),
                index: 0,
            }],
            license: License::Unknown,
            files: Vec::new(),
        }
    }

    #[test]
    fn the_writing_systems_of_noto_are_one_row_headed_by_the_plain_one() {
        let all: Vec<Family> = [
            "Lato",
            "Noto Color Emoji",
            "Noto Sans Adlam",
            "Noto Sans",
            "Noto Sans Mono",
            "Noto Sans Thai",
            "Noto Sansation",
        ]
        .map(|n| family(n, Origin::System))
        .to_vec();
        assert_eq!(
            rows(&all, &[0, 1, 2, 3, 4, 5, 6]),
            [
                Row::One(0),
                Row::One(1),
                Row::Group {
                    name: "Noto Sans".into(),
                    head: 3,
                    members: vec![2, 3, 5]
                },
                Row::One(4),
                Row::One(6),
            ]
        );
    }

    #[test]
    fn a_font_the_user_added_keeps_its_own_row() {
        let all = [
            family("Noto Sans Adlam", Origin::System),
            family("Noto Sans Thai", Origin::User),
            family("Noto Sans Lao", Origin::System),
        ];
        assert_eq!(
            rows(&all, &[0, 1, 2]),
            [
                Row::Group {
                    name: "Noto Sans".into(),
                    head: 0,
                    members: vec![0, 2]
                },
                Row::One(1)
            ]
        );
    }
}
