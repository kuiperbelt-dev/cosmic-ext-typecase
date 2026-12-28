//! What the window shows, without the window: places, the rows of the list, the open pages, what is selected.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use typecase_core::catalog::{self, Entry, Sort};
use typecase_core::family::{Family, Kind, Origin};
use typecase_core::group;

/// How many fonts can be compared at a time.
pub const COMPARE_MOST: usize = 4;

/// The rows of the sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Place {
    #[default]
    All,
    Added,
    Favorites,
    System,
    Google,
}

impl Place {
    pub const HERE: [Place; 4] = [Place::All, Place::Added, Place::Favorites, Place::System];
}

/// What lies over the list. The last one is shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Page {
    /// The families of one design, by its name.
    Group(String),
    Font {
        name: String,
        google: bool,
    },
    Compare {
        names: Vec<String>,
        /// Google's fonts, shown with Google's samples.
        google: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Font(String),
    Group {
        name: String,
        /// The family its sample is in.
        head: String,
        count: usize,
    },
}

impl Row {
    pub fn name(&self) -> &str {
        match self {
            Row::Font(name) | Row::Group { name, .. } => name,
        }
    }
}

#[derive(Default)]
pub struct State {
    families: Vec<Family>,
    by_name: HashMap<String, usize>,
    catalog: Vec<Entry>,
    in_catalog: HashMap<String, usize>,
    pub favorites: BTreeSet<String>,
    pub place: Place,
    pub kind: Option<Kind>,
    pub query: String,
    pub sort: Sort,
    /// Only Google's fonts with this writing system.
    pub script: Option<String>,
    pages: Vec<Page>,
    rows: Vec<Row>,
    /// The row the keyboard is on.
    pub cursor: Option<usize>,
    checked: BTreeSet<String>,
    anchor: Option<String>,
}

impl State {
    pub fn set_families(&mut self, families: Vec<Family>) {
        self.by_name = index(families.iter().map(|f| &f.name));
        self.families = families;
        let here = &self.by_name;
        // Google's fonts can be checked without being here.
        let in_catalog = (self.place == Place::Google).then_some(&self.in_catalog);
        self.checked
            .retain(|n| here.contains_key(n) || in_catalog.is_some_and(|c| c.contains_key(n)));
        self.pages.retain_mut(|p| match p {
            Page::Font { name, google } => *google || here.contains_key(name),
            Page::Compare { names, google } => {
                names.retain(|n| *google || here.contains_key(n));
                names.len() > 1
            }
            Page::Group(_) => true,
        });
        let was = self.cursor;
        self.rebuild();
        // The font at the cursor is gone: the next one takes its place.
        if self.cursor.is_none() && !self.rows.is_empty() {
            self.cursor = was.map(|i| i.min(self.rows.len() - 1));
        }
    }

    pub fn set_catalog(&mut self, catalog: Vec<Entry>) {
        self.catalog = catalog;
        self.sort_catalog();
    }

    pub fn set_sort(&mut self, sort: Sort) {
        self.sort = sort;
        self.sort_catalog();
    }

    fn sort_catalog(&mut self) {
        catalog::sort(&mut self.catalog, self.sort);
        self.in_catalog = index(self.catalog.iter().map(|e| &e.name));
        self.rebuild();
    }

    pub fn family(&self, name: &str) -> Option<&Family> {
        self.by_name.get(name).map(|i| &self.families[*i])
    }

    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.in_catalog.get(name).map(|i| &self.catalog[*i])
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    pub fn page(&self) -> Option<&Page> {
        self.pages.last()
    }

    /// The page Back leads to; `None`: the list.
    pub fn under(&self) -> Option<&Page> {
        self.pages.iter().rev().nth(1)
    }

    /// The page shown is a list of rows: the place itself, or a group.
    pub fn on_list(&self) -> bool {
        matches!(self.page(), None | Some(Page::Group(_)))
    }

    pub fn catalog_len(&self) -> usize {
        self.catalog.len()
    }

    /// How many families a place has, before the search.
    pub fn count(&self, place: Place) -> usize {
        match place {
            Place::Google => self.catalog.len(),
            _ => self
                .families
                .iter()
                .filter(|f| self.is_in(f, place))
                .count(),
        }
    }

    fn is_in(&self, f: &Family, place: Place) -> bool {
        match place {
            Place::All => true,
            Place::Added => f.origin == Origin::User,
            Place::System => f.origin == Origin::System,
            Place::Favorites => self.favorites.contains(&f.name),
            Place::Google => false,
        }
    }

    /// Call after a change to the place, kind, search, language or favorites. The cursor stays on its font. Fonts that
    /// are no longer in the list are not checked any more: nothing happens to a font nobody sees.
    pub fn rebuild(&mut self) {
        let was = self.cursor.and_then(|i| self.rows.get(i)).cloned();
        let words = words(&self.query);
        let fits =
            |name: &str, kind: Kind| self.kind.is_none_or(|k| k == kind) && matches(name, &words);
        self.rows = if self.place == Place::Google {
            self.catalog
                .iter()
                .filter(|e| fits(&e.name, e.kind))
                .filter(|e| self.script.as_ref().is_none_or(|s| e.scripts.contains(s)))
                .map(|e| Row::Font(e.name.clone()))
                .collect()
        } else {
            let shown: Vec<usize> = (0..self.families.len())
                .filter(|i| self.is_in(&self.families[*i], self.place))
                .filter(|i| fits(&self.families[*i].name, self.families[*i].kind))
                .collect();
            let group = match self.page() {
                Some(Page::Group(g)) => Some(g.clone()),
                _ => None,
            };
            self.grouped(&shown, group.as_deref())
        };
        self.cursor = was.and_then(|r| self.rows.iter().position(|x| x.name() == r.name()));
        if self.on_list() && !self.checked.is_empty() {
            let shown: BTreeSet<&str> = self.rows.iter().map(Row::name).collect();
            self.checked.retain(|n| shown.contains(n.as_str()));
        }
    }

    /// `open`: the group whose families are the list. A search shows every family it finds.
    fn grouped(&self, shown: &[usize], open: Option<&str>) -> Vec<Row> {
        let font = |i: usize| Row::Font(self.families[i].name.clone());
        if open.is_none() && (!self.query.trim().is_empty() || self.place == Place::Favorites) {
            return shown.iter().map(|i| font(*i)).collect();
        }
        if let Some(open) = open {
            return shown
                .iter()
                .filter(|i| group::of(&self.families[**i]) == Some(open))
                .map(|i| font(*i))
                .collect();
        }
        group::rows(&self.families, shown)
            .into_iter()
            .map(|r| match r {
                group::Row::One(i) => font(i),
                group::Row::Group {
                    name,
                    head,
                    members,
                } => Row::Group {
                    name,
                    head: self.families[head].name.clone(),
                    count: members.len(),
                },
            })
            .collect()
    }

    pub fn go(&mut self, place: Place) {
        self.pages.clear();
        self.place = place;
        self.cursor = None;
        self.query.clear();
        self.kind = None;
        self.clear_checked();
        self.rebuild();
    }

    /// The search box has `query` now. A search starts out in all kinds.
    pub fn search(&mut self, query: String) {
        if self.query.is_empty() && !query.is_empty() {
            self.kind = None;
        }
        self.query = query;
        self.cursor = None;
        self.rebuild();
    }

    /// Opens the comparison of the checked fonts.
    pub fn compare(&mut self) {
        if self.can_compare() {
            let names = self.checked.iter().cloned().collect();
            let google = self.place == Place::Google;
            self.open_page(Page::Compare { names, google });
        }
    }

    pub fn open_page(&mut self, page: Page) {
        self.pages.push(page);
        self.rebuild();
    }

    /// Opens what row `i` stands for.
    pub fn open_row(&mut self, i: usize) {
        let page = match self.rows.get(i) {
            Some(Row::Font(name)) => Page::Font {
                name: name.clone(),
                google: self.place == Place::Google,
            },
            Some(Row::Group { name, .. }) => {
                let group = Page::Group(name.clone());
                self.cursor = None;
                self.clear_checked();
                self.pages.push(group);
                self.rebuild();
                return;
            }
            None => return,
        };
        self.cursor = Some(i);
        self.pages.push(page);
    }

    /// One page back. The cursor is on the row that was opened. `false` on the list itself.
    pub fn back(&mut self) -> bool {
        let Some(left) = self.pages.pop() else {
            return false;
        };
        self.rebuild();
        match left {
            Page::Group(name) => {
                self.clear_checked();
                self.cursor = self.rows.iter().position(|r| r.name() == name);
            }
            // Keys pressed after a comparison act on the row the cursor is on.
            Page::Compare { .. } => self.clear_checked(),
            Page::Font { .. } => {}
        }
        true
    }

    /// Moves the cursor by `by` rows; it stops at both ends.
    pub fn move_cursor(&mut self, by: isize) {
        let last = self.rows.len().saturating_sub(1);
        self.cursor = (!self.rows.is_empty()).then(|| match self.cursor {
            Some(i) => i.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => 0,
        });
    }

    /// The cursor to the first row, or to the last.
    pub fn jump(&mut self, to_end: bool) {
        self.cursor = self
            .rows
            .len()
            .checked_sub(1)
            .map(|last| if to_end { last } else { 0 });
    }

    /// The pointer's other button went down on row `i`: the menu is about it, or about the checked rows if it is one
    /// of them.
    pub fn right_click(&mut self, i: usize) {
        let Some(row) = self.rows.get(i) else {
            return;
        };
        if !self.checked.contains(row.name()) {
            self.clear_checked();
        }
        self.cursor = Some(i);
    }

    pub fn checked(&self) -> &BTreeSet<String> {
        &self.checked
    }

    pub fn clear_checked(&mut self) {
        self.checked.clear();
        self.anchor = None;
    }

    /// Checks or unchecks a font. Groups cannot be checked.
    pub fn toggle(&mut self, i: usize) {
        if let Some(name) = self.can_check(i) {
            if !self.checked.remove(&name) {
                self.checked.insert(name.clone());
            }
            self.anchor = Some(name);
            self.cursor = Some(i);
        }
    }

    /// Checks everything from the last checked row to this one.
    pub fn check_to(&mut self, i: usize) {
        let from = self
            .anchor
            .as_ref()
            .and_then(|a| self.rows.iter().position(|r| r.name() == a))
            .or(self.cursor)
            .unwrap_or(i);
        let names: Vec<String> = (from.min(i)..=from.max(i))
            .filter_map(|i| self.can_check(i))
            .collect();
        self.checked.extend(names);
        self.cursor = Some(i);
    }

    pub fn check_all(&mut self) {
        // All of Google's fonts is nothing to act on.
        if self.place == Place::Google {
            return;
        }
        let names: Vec<String> = (0..self.rows.len())
            .filter_map(|i| self.can_check(i))
            .collect();
        self.checked.extend(names);
    }

    fn can_check(&self, i: usize) -> Option<String> {
        match self.rows.get(i) {
            Some(Row::Font(name)) => Some(name.clone()),
            _ => None,
        }
    }

    /// The fonts an action from the menu is about: the open one, the checked ones, else the one at the cursor.
    pub fn targets(&self) -> Vec<String> {
        match self.page() {
            Some(Page::Font { name, google }) => {
                (!google).then(|| name.clone()).into_iter().collect()
            }
            Some(Page::Compare { names, google }) => {
                if *google {
                    Vec::new()
                } else {
                    names.clone()
                }
            }
            // Google's fonts are not here to act on.
            _ if self.place == Place::Google => Vec::new(),
            _ if !self.checked.is_empty() => self.checked.iter().cloned().collect(),
            _ => self
                .cursor
                .and_then(|i| self.can_check(i))
                .into_iter()
                .collect(),
        }
    }

    /// The targets that can be deleted: the user's own.
    pub fn deletable(&self) -> Vec<String> {
        self.targets()
            .into_iter()
            .filter(|n| self.family(n).is_some_and(|f| f.origin == Origin::User))
            .collect()
    }

    /// What deleting `names` takes: the files in the folders `user`, and every font in them. A collection file holds
    /// several fonts.
    pub fn deletion(&self, names: &[String], user: &[PathBuf]) -> (Vec<String>, BTreeSet<PathBuf>) {
        let files: BTreeSet<PathBuf> = names
            .iter()
            .filter_map(|n| self.family(n))
            .flat_map(|f| &f.files)
            .filter(|f| user.iter().any(|u| f.starts_with(u)))
            .cloned()
            .collect();
        let fonts = self
            .families
            .iter()
            .filter(|f| f.files.iter().any(|x| files.contains(x)))
            .map(|f| f.name.clone())
            .collect();
        (fonts, files)
    }

    pub fn can_compare(&self) -> bool {
        (2..=COMPARE_MOST).contains(&self.checked.len()) && self.on_list()
    }
}

fn index<'a>(names: impl Iterator<Item = &'a String>) -> HashMap<String, usize> {
    names.enumerate().map(|(i, n)| (n.clone(), i)).collect()
}

fn words(query: &str) -> Vec<String> {
    query.split_whitespace().map(plain).collect()
}

/// Every word of the search is somewhere in the name, written with or without its spaces.
fn matches(name: &str, words: &[String]) -> bool {
    let name = plain(name);
    let tight = name.replace(' ', "");
    words.iter().all(|w| name.contains(w) || tight.contains(w))
}

/// Without capitals and the usual accents.
fn plain(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à'..='å' => 'a',
            'è'..='ë' => 'e',
            'ì'..='ï' => 'i',
            'ò'..='ö' | 'ø' => 'o',
            'ù'..='ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}

/// The rows of a list with rows of one height that are to be built, with a few above and below what is in view.
pub fn built(offset: f32, view_h: f32, row_h: f32, rows: usize) -> std::ops::Range<usize> {
    const AROUND: usize = 3;
    let first = (offset.max(0.0) / row_h) as usize;
    let last = ((offset.max(0.0) + view_h) / row_h).ceil() as usize;
    first.saturating_sub(AROUND).min(rows)..(last + AROUND).min(rows)
}

/// Where the list has to be for row `i` to be in view whole. `None`: it is.
pub fn reveal(i: usize, offset: f32, view_h: f32, row_h: f32) -> Option<f32> {
    let top = i as f32 * row_h;
    if top < offset {
        Some(top)
    } else if top + row_h > offset + view_h {
        Some((top + row_h - view_h).max(0.0))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use typecase_core::family::{License, Style};

    fn family(name: &str, kind: Kind, origin: Origin) -> Family {
        Family {
            name: name.into(),
            kind,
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

    fn entry(name: &str, popularity: u32, script: &str) -> Entry {
        Entry {
            name: name.into(),
            kind: Kind::Sans,
            styles: vec![(400, false)],
            scripts: vec![script.into()],
            popularity,
            added: String::new(),
        }
    }

    fn state() -> State {
        let mut s = State::default();
        s.set_families(vec![
            family("Caveat", Kind::Hand, Origin::User),
            family("JetBrains Mono", Kind::Mono, Origin::User),
            family("Lato", Kind::Sans, Origin::System),
            family("Noto Sans", Kind::Sans, Origin::System),
            family("Noto Sans Thai", Kind::Sans, Origin::System),
        ]);
        s.set_catalog(vec![entry("Abel", 2, "latin"), entry("Rubik", 1, "hebrew")]);
        s
    }

    fn names(s: &State) -> Vec<&str> {
        s.rows().iter().map(Row::name).collect()
    }

    #[test]
    fn places_kinds_and_search_narrow_the_list() {
        let mut s = state();
        assert_eq!(names(&s), ["Caveat", "JetBrains Mono", "Lato", "Noto Sans"]);
        s.query = "NOTO th".into();
        s.rebuild();
        assert_eq!(names(&s), ["Noto Sans Thai"], "a search looks into groups");
        s.query = "jetbrainsmono".into();
        s.rebuild();
        assert_eq!(names(&s), ["JetBrains Mono"]);
        s.query.clear();
        s.kind = Some(Kind::Hand);
        s.rebuild();
        assert_eq!(names(&s), ["Caveat"]);
        s.kind = None;
        s.go(Place::System);
        assert_eq!(names(&s), ["Lato", "Noto Sans"]);
        s.go(Place::Google);
        assert_eq!(names(&s), ["Rubik", "Abel"], "the popular one first");
        s.script = Some("latin".into());
        s.rebuild();
        assert_eq!(names(&s), ["Abel"]);
    }

    #[test]
    fn a_group_opens_and_back_is_on_its_row() {
        let mut s = state();
        s.toggle(0);
        s.open_row(3);
        assert!(
            s.checked().is_empty(),
            "what is checked is always in the list"
        );
        assert_eq!(names(&s), ["Noto Sans", "Noto Sans Thai"]);
        s.open_row(1);
        assert_eq!(
            s.page(),
            Some(&Page::Font {
                name: "Noto Sans Thai".into(),
                google: false
            })
        );
        assert!(s.back());
        assert_eq!(s.cursor, Some(1));
        assert!(s.back());
        assert_eq!((names(&s).len(), s.cursor), (4, Some(3)));
        assert!(!s.back());
    }

    #[test]
    fn a_deleted_font_leaves_no_page_and_no_check() {
        let mut s = state();
        s.toggle(0);
        s.toggle(1);
        s.compare();
        s.set_families(vec![family("Lato", Kind::Sans, Origin::System)]);
        assert_eq!(s.page(), None);
        assert!(s.checked().is_empty());
    }

    #[test]
    fn after_a_deletion_the_cursor_is_on_the_next_font() {
        let mut s = state();
        s.move_cursor(1);
        let rest: Vec<Family> = s.families[1..].to_vec();
        s.set_families(rest);
        assert_eq!(names(&s)[s.cursor.unwrap()], "JetBrains Mono");
        s.move_cursor(100);
        s.set_families(vec![family("Lato", Kind::Sans, Origin::System)]);
        assert_eq!(s.cursor, Some(0), "the last one is gone: the one before it");
        s.set_families(Vec::new());
        assert_eq!(s.cursor, None);
    }

    #[test]
    fn a_font_a_search_hides_is_not_checked_any_more() {
        let mut s = state();
        s.toggle(0);
        s.open_row(0);
        s.back();
        assert_eq!(
            s.deletable(),
            ["Caveat"],
            "a look at a page changes nothing"
        );
        s.query = "lato".into();
        s.rebuild();
        s.move_cursor(1);
        assert!(s.deletable().is_empty());
    }

    #[test]
    fn a_search_in_a_group_finds_a_single_family() {
        let mut s = state();
        s.open_row(3);
        s.query = "thai".into();
        s.rebuild();
        assert_eq!(names(&s), ["Noto Sans Thai"]);
    }

    #[test]
    fn deleting_names_every_font_in_the_files_and_leaves_the_systems() {
        let with = |name: &str, files: &[&str]| Family {
            files: files.iter().map(PathBuf::from).collect(),
            ..family(name, Kind::Sans, Origin::User)
        };
        let mut s = State::default();
        s.set_families(vec![
            with("Caveat", &["/home/two.ttc", "/usr/caveat.ttf"]),
            with("Fraunces", &["/home/two.ttc"]),
            with("Lato", &["/home/lato.ttf"]),
        ]);
        let (fonts, files) = s.deletion(&["Caveat".into()], &["/home".into()]);
        assert_eq!(fonts, ["Caveat", "Fraunces"]);
        assert_eq!(files, BTreeSet::from(["/home/two.ttc".into()]));
    }

    #[test]
    fn checking_a_range_leaves_groups_out() {
        let mut s = state();
        s.toggle(1);
        s.check_to(3);
        assert_eq!(s.targets(), ["JetBrains Mono", "Lato"]);
        assert_eq!(s.deletable(), ["JetBrains Mono"]);
        s.compare();
        s.back();
        s.move_cursor(-1);
        assert_eq!(
            s.targets(),
            ["Lato"],
            "after a comparison, keys act on the cursor's row"
        );
        s.go(Place::Google);
        s.toggle(0);
        s.toggle(1);
        assert!(s.can_compare());
        assert!(
            s.targets().is_empty(),
            "Google's fonts are not here to act on"
        );
    }

    #[test]
    fn the_cursor_stays_on_its_font_and_stops_at_the_ends() {
        let mut s = state();
        s.move_cursor(1);
        s.move_cursor(-1);
        assert_eq!(s.cursor, Some(0));
        s.move_cursor(100);
        assert_eq!(s.cursor, Some(3));
        s.move_cursor(-1);
        s.go(Place::All);
        assert_eq!(s.cursor, None);
        s.move_cursor(2);
        s.move_cursor(2);
        s.kind = Some(Kind::Sans);
        s.rebuild();
        assert_eq!(
            s.cursor.map(|i| names(&s)[i].to_string()),
            Some("Lato".into())
        );
    }

    #[test]
    fn only_rows_near_the_view_are_built() {
        assert_eq!(built(0.0, 500.0, 100.0, 2000), 0..8);
        assert_eq!(built(1050.0, 500.0, 100.0, 2000), 7..19);
        assert_eq!(built(9e9, 500.0, 100.0, 20), 20..20);
        assert_eq!(built(0.0, 500.0, 100.0, 0), 0..0);
    }

    #[test]
    fn the_list_moves_only_as_far_as_needed() {
        assert_eq!(reveal(2, 0.0, 500.0, 100.0), None);
        assert_eq!(reveal(5, 0.0, 500.0, 100.0), Some(100.0));
        assert_eq!(reveal(1, 300.0, 500.0, 100.0), Some(100.0));
    }
}
