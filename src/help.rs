//! The drawer: the keyboard shortcuts and the About page.

use std::collections::HashMap;

use cosmic::widget::about::About;
use cosmic::widget::menu::KeyBind;
use cosmic::widget::menu::key_bind::Modifier;
use cosmic::{Element, widget};
use cosmic_ext_parts::drawer;
use cosmic_ext_parts::feedback::feedback_link;
use cosmic_keylabel::{Row, Section};

use crate::app::{App, MenuAction, Message, keybinds};
use crate::fl;

const AUTHOR: &str = "Preston Brown";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawer {
    Shortcuts,
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Fonts,
    Moving,
    Window,
}

/// The group and name each action has in the shortcuts view.
fn describe(a: &MenuAction) -> (Group, String) {
    use Group::{Fonts, Moving, Window};
    use MenuAction as A;
    match a {
        A::Add => (Fonts, fl!("menu-add")),
        A::Undo => (Fonts, fl!("menu-undo")),
        A::SelectAll => (Fonts, fl!("menu-select-all")),
        A::Check => (Fonts, fl!("menu-check")),
        A::Favorite => (Fonts, fl!("menu-favorite")),
        A::Compare => (Fonts, fl!("menu-compare")),
        A::Delete => (Fonts, fl!("menu-delete")),
        A::Search => (Moving, fl!("menu-search")),
        A::Larger => (Window, fl!("menu-larger")),
        A::Smaller => (Window, fl!("menu-smaller")),
        A::UsualSize => (Window, fl!("menu-usual-size")),
        A::Sidebar => (Window, fl!("menu-sidebar")),
        A::Shortcuts => (Window, fl!("menu-shortcuts")),
        A::About => (Window, fl!("menu-about")),
        A::Quit => (Window, fl!("menu-quit")),
    }
}

/// The key map as the menus print it. A menu has room for one key, so the other forms of a key are left out.
pub fn menu_keys(binds: &HashMap<KeyBind, MenuAction>) -> HashMap<KeyBind, MenuAction> {
    let mut shown = cosmic_keylabel::for_menus(binds);
    shown.retain(|kb, a| {
        !matches!(a, MenuAction::Shortcuts | MenuAction::Larger)
            || !kb.modifiers.contains(&Modifier::Shift)
                && kb.key != cosmic::iced::keyboard::Key::Character("=".into())
    });
    shown
}

/// Every key the window answers: the key map, and the keys handled outside it.
pub fn shortcuts() -> Vec<Section<Group>> {
    let mut sections = cosmic_keylabel::sections(&keybinds(), describe);
    let outside = [
        (Group::Moving, fl!("shortcuts-rows"), "↑, ↓"),
        (Group::Moving, fl!("shortcuts-pages"), "Page Up, Page Down"),
        (Group::Moving, fl!("shortcuts-ends"), "Home, End"),
        (Group::Moving, fl!("shortcuts-open"), "Enter"),
        (Group::Moving, fl!("shortcuts-tab"), "Tab, Shift+Tab"),
        (Group::Moving, fl!("shortcuts-escape"), "Esc"),
    ];
    for (group, label, key) in outside {
        if let Some(s) = sections.iter_mut().find(|s| s.group == group) {
            s.rows.push(Row {
                label,
                keys: vec![key.to_string()],
            });
        }
    }
    sections
}

fn shortcuts_view<'a>() -> Element<'a, Message> {
    let sections = shortcuts()
        .into_iter()
        .map(|s| {
            let title = match s.group {
                Group::Fonts => fl!("shortcuts-fonts"),
                Group::Moving => fl!("shortcuts-moving"),
                Group::Window => fl!("shortcuts-window"),
            };
            s.rows
                .into_iter()
                .fold(widget::settings::section().title(title), |section, r| {
                    // The keys keep their width and a long label wraps.
                    section.add(widget::settings::item_row(vec![
                        widget::text::body(r.label)
                            .width(cosmic::iced::Length::Fill)
                            .into(),
                        widget::text::body(r.keys.join(", ")).into(),
                    ]))
                })
                .into()
        })
        .collect();
    widget::settings::view_column(sections).into()
}

pub fn about() -> About {
    About::default()
        .name(fl!("app-title"))
        .icon(widget::icon::from_name(crate::APP_ID))
        .version(env!("CARGO_PKG_VERSION"))
        .author(AUTHOR)
        .comments(fl!("about-comments"))
        .license("GPL-3.0-or-later")
        .license_url("https://spdx.org/licenses/GPL-3.0-or-later.html")
        .links([
            (fl!("repository"), env!("CARGO_PKG_REPOSITORY").to_string()),
            (
                fl!("send-feedback"),
                feedback_link("typecase", env!("CARGO_PKG_VERSION")),
            ),
        ])
}

pub fn drawer(app: &App, which: Drawer) -> drawer::Drawer<'_, Message> {
    let with = |content| drawer::drawer(content, fl!("close"), Message::CloseDrawer);
    match which {
        Drawer::Shortcuts => with(shortcuts_view()).title(fl!("shortcuts-title")),
        Drawer::About => with(widget::about(&app.about, |url| {
            Message::Open(url.to_string())
        })),
    }
}
