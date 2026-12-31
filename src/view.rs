//! What the main window shows.

use std::time::Instant;

use cosmic::iced::{Alignment, Background, Border, Length};
use cosmic::widget::menu::{Item, ItemHeight, ItemWidth};
use cosmic::widget::text_input::StyleSheet as _;
use cosmic::widget::{self, button, column, container, icon, row, text};
use cosmic::{Apply, Element, theme};
use cosmic_ext_parts::motion::{self, CheckLook, Done};
use cosmic_ext_parts::{drawer, empty, list_head, named, search, sidebar};
use typecase_core::catalog::{Entry, Sort};
use typecase_core::family::{Family, Origin, Style, style_name};

use crate::app::{App, BESIDE_DRAWER, List, MenuAction, Message, Step, Tab, WIDE};
use crate::fl;
use crate::letters::Letters;
use crate::pictures::{Key, Pictures, Shape, Shown, Source};
use crate::settings::SIZES;
use crate::state::{Page, Place, Row, State, built};
use crate::words;

const SIDEBAR_W: f32 = 224.0;
const MENU_WIDTH: u16 = 280;
/// The check box at the left of a row.
const CHECK_W: f32 = 32.0;
const INSTALL_W: f32 = 120.0;
/// The line with a font's name.
const NAME_LINE: f32 = 17.0;
const LINE: f32 = 1.5;
/// The side of a character's cell, and the size of the character in it.
const CELL: f32 = 48.0;
const CELL_SIZE: f32 = 26.0;
/// The name at the top of a font's page.
const TITLE: f32 = 40.0;

/// The height of a row of the list.
pub fn row_h(app: &App) -> f32 {
    let around = 2.0 * f32::from(theme::spacing().space_xs);
    (app.config.size as f32 * LINE).ceil() + NAME_LINE + around
}

/// The width of a row's actions: two icon buttons and some room.
fn actions_w() -> f32 {
    let sp = theme::spacing();
    2.0 * (16.0 + 2.0 * f32::from(sp.space_xxs)) + f32::from(sp.space_xxs)
}

/// The height the list has, about: the bars above it take two lines, or more in a narrow window.
pub fn list_h(app: &App) -> f32 {
    (app.window.1 - 200.0).max(100.0)
}

/// The width of the content, without its edges.
fn pane_w(app: &App) -> f32 {
    let room = drawer::content_room(app.window.0, BESIDE_DRAWER, app.drawer.is_some());
    let side = if app.has_sidebar_beside() {
        SIDEBAR_W + f32::from(theme::spacing().space_xxs)
    } else {
        0.0
    };
    (room - side - 2.0 * f32::from(theme::spacing().space_xs)).max(200.0)
}

/// The width of what scrolls on a page. Wrapped text and the characters are drawn to it, so it must not be too wide.
fn page_w(app: &App) -> f32 {
    let sp = theme::spacing();
    // The window's own edges, and the gap that is there also without a sidebar.
    let gap = if app.has_sidebar_beside() {
        0
    } else {
        sp.space_xxs
    };
    pane_w(app) - f32::from(sp.space_s + 2 * sp.space_xxs + gap)
}

/// The color letters have in the content, for the pictures of them.
pub fn ink() -> [u8; 3] {
    let c = theme::active().cosmic().on_bg_color();
    [c.red, c.green, c.blue].map(|v| (v * 255.0).round() as u8)
}

/// Makes the keys of pictures on this screen.
#[derive(Clone, Copy)]
pub struct Ink {
    pub scale: f32,
    pub color: [u8; 3],
}

impl Ink {
    pub fn key(self, source: Source, weight: u16, text: &str, size: f32, shape: Shape) -> Key {
        let tenths = |v: f32| (v * self.scale * 10.0).round() as u32;
        let line = match shape {
            Shape::Cells => CELL,
            _ => (size * LINE).ceil(),
        };
        Key {
            source,
            weight,
            text: text.to_string(),
            shape: match shape {
                Shape::Wrapped(w) => Shape::Wrapped((w as f32 * self.scale) as u32),
                s => s,
            },
            size: tenths(size),
            line: tenths(line),
            color: self.color,
        }
    }
}

fn ink_of(app: &App) -> Ink {
    Ink {
        scale: app.scale,
        color: ink(),
    }
}

fn of_style(s: &Style) -> (Source, u16) {
    (Source::File(s.file.clone(), s.index), s.weight)
}

fn of_entry(e: &Entry, (weight, italic): (u16, bool)) -> (Source, u16) {
    (
        Source::Google {
            name: e.name.clone(),
            italic,
        },
        weight,
    )
}

/// The text of Google's samples: the user's own, or one in the chosen writing system.
fn google_text(app: &App) -> &str {
    let script = app
        .state
        .script
        .as_ref()
        .and_then(|s| words::SCRIPTS.iter().find(|x| x.0 == s));
    match script {
        Some(s) if app.config.sample.trim().is_empty() => s.2,
        _ => &app.google_text,
    }
}

/// The sample of a row of the list.
fn row_key(app: &App, r: &Row) -> Option<Key> {
    let size = app.config.size as f32;
    if app.state.place == Place::Google {
        let e = app.state.entry(r.name())?;
        let (source, weight) = of_entry(e, e.regular());
        return Some(ink_of(app).key(source, weight, google_text(app), size, Shape::Line));
    }
    let name = match r {
        Row::Font(name) => name,
        Row::Group { head, .. } => head,
    };
    let (source, weight) = of_style(app.state.family(name)?.regular());
    Some(ink_of(app).key(source, weight, app.sample(), size, Shape::Line))
}

/// A font's page: the styles with their names, and where each is.
fn styles(app: &App, name: &str, google: bool) -> Vec<(String, Source, u16)> {
    if google {
        let Some(e) = app.state.entry(name) else {
            return Vec::new();
        };
        e.styles
            .iter()
            .map(|s| {
                let (source, weight) = of_entry(e, *s);
                (style_name(s.0, s.1), source, weight)
            })
            .collect()
    } else {
        app.state
            .family(name)
            .into_iter()
            .flat_map(|f| &f.styles)
            .map(|s| {
                let (source, weight) = of_style(s);
                (s.name.clone(), source, weight)
            })
            .collect()
    }
}

fn regular(app: &App, name: &str, google: bool) -> Option<(Source, u16)> {
    if google {
        app.state.entry(name).map(|e| of_entry(e, e.regular()))
    } else {
        app.state.family(name).map(|f| of_style(f.regular()))
    }
}

fn title_key(app: &App, name: &str, google: bool) -> Option<Key> {
    let (source, weight) = regular(app, name, google)?;
    Some(ink_of(app).key(source, weight, name, TITLE, Shape::Line))
}

/// The height of a style on a font's page.
fn style_h(app: &App) -> f32 {
    (app.config.size as f32 * LINE).ceil() + 18.0
}

fn style_keys(app: &App, name: &str, google: bool) -> Vec<(String, Key)> {
    let text = if google {
        google_text(app)
    } else {
        app.sample()
    };
    styles(app, name, google)
        .into_iter()
        .map(|(label, source, weight)| {
            let key = ink_of(app).key(source, weight, text, app.config.size as f32, Shape::Line);
            (label, key)
        })
        .collect()
}

/// The pieces of text a font is judged by: the sample large, the letters and figures, and the sample small.
fn text_keys(app: &App, name: &str, google: bool, width: f32) -> Vec<Key> {
    let Some((source, weight)) = regular(app, name, google) else {
        return Vec::new();
    };
    let sample = if google {
        google_text(app)
    } else {
        app.sample()
    };
    let small = [sample; 4].join(". ");
    let key = |text: &str, size: f32| {
        ink_of(app).key(
            source.clone(),
            weight,
            text,
            size,
            Shape::Wrapped(width as u32),
        )
    };
    vec![
        key(sample, app.config.size as f32),
        key(words::LETTERS, 22.0),
        key(words::FIGURES, 22.0),
        key(&small, 16.0),
        key(&small, 12.0),
    ]
}

fn compare_columns(app: &App, n: usize) -> (bool, f32) {
    let w = page_w(app);
    let beside = w / n as f32 >= 190.0;
    let gap = f32::from(theme::spacing().space_m);
    (beside, if beside { w / n as f32 - gap } else { w - gap })
}

fn per_line(app: &App) -> usize {
    ((page_w(app) / CELL) as usize).max(1)
}

/// The lines of the characters page that are to be built, and how many there are.
fn char_lines(app: &App) -> (std::ops::Range<usize>, usize) {
    let lines = app.characters().len().div_ceil(per_line(app));
    (built(app.page_offset, list_h(app), CELL, lines), lines)
}

fn char_key(app: &App, line: usize) -> Option<(Key, &[char])> {
    let Some(Page::Font { name, google }) = app.state.page() else {
        return None;
    };
    let chars = app.characters().chunks(per_line(app)).nth(line)?;
    let (source, weight) = regular(app, name, *google)?;
    let text: String = chars.iter().collect();
    Some((
        ink_of(app).key(source, weight, &text, CELL_SIZE, Shape::Cells),
        chars,
    ))
}

/// The pictures of what is in view.
pub fn wanted(app: &App) -> Vec<Key> {
    match app.state.page() {
        None | Some(Page::Group(_)) => {
            let rows = app.state.rows();
            // In a list of Google's fonts only what is in view is fetched.
            built(app.offset, list_h(app), row_h(app), rows.len())
                .filter_map(|i| row_key(app, &rows[i]))
                .collect()
        }
        Some(Page::Font { name, google }) => {
            let mut keys: Vec<Key> = title_key(app, name, *google).into_iter().collect();
            match app.tab {
                Tab::Styles => {
                    let all = style_keys(app, name, *google);
                    let each = style_h(app) + f32::from(theme::spacing().space_xs);
                    let seen = built(app.page_offset, list_h(app), each, all.len());
                    keys.extend(
                        all.into_iter()
                            .map(|(_, k)| k)
                            .take(seen.end)
                            .skip(seen.start),
                    )
                }
                Tab::Text => keys.extend(text_keys(app, name, *google, page_w(app))),
                Tab::Characters => keys.extend(
                    char_lines(app)
                        .0
                        .filter_map(|l| char_key(app, l).map(|k| k.0)),
                ),
            }
            keys
        }
        Some(Page::Compare { names, google }) => {
            let (_, w) = compare_columns(app, names.len());
            names
                .iter()
                .flat_map(|n| text_keys(app, n, *google, w))
                .collect()
        }
    }
}

/// The picture of a sample. Before it is drawn its line is empty.
pub fn sample<'a, M: 'static>(pictures: &Pictures, key: &Key, scale: f32) -> Element<'a, M> {
    sample_on(
        pictures,
        key,
        scale,
        theme::active().cosmic().bg_color().into(),
    )
}

/// `back`: the color behind it, which a sample too long for its place fades into.
fn sample_on<'a, M: 'static>(
    pictures: &Pictures,
    key: &Key,
    scale: f32,
    back: cosmic::iced::Color,
) -> Element<'a, M> {
    let height = key.line as f32 / 10.0 / scale;
    match pictures.get(key) {
        Some(Shown {
            handle,
            width,
            height,
            ..
        }) => {
            let letters = Letters::new(handle.clone(), *width, *height, scale);
            // Only one line runs on past its place. Wrapped text and characters end inside it.
            match key.shape {
                Shape::Line => letters.on(back).into(),
                _ => letters.into(),
            }
        }
        None if pictures.is_missing(key) => {
            container(text::caption(fl!("no-sample")).class(theme::Text::Custom(muted)))
                .center_y(Length::Fixed(height))
                .into()
        }
        None => widget::space::vertical()
            .height(Length::Fixed(height))
            .into(),
    }
}

/// The color of second lines.
pub fn muted(t: &cosmic::Theme) -> cosmic::iced::widget::text::Style {
    let mut c: cosmic::iced::Color = t.cosmic().on_bg_color().into();
    c.a = 0.75;
    cosmic::iced::widget::text::Style {
        color: Some(c),
        ..Default::default()
    }
}

fn caption<'a>(s: String) -> Element<'a, Message> {
    text::caption(s)
        .class(theme::Text::Custom(muted))
        .wrapping(cosmic::iced::core::text::Wrapping::None)
        .ellipsize(cosmic::iced::core::text::Ellipsize::End(
            cosmic::iced::core::text::EllipsizeHeightLimit::Lines(1),
        ))
        .into()
}

pub fn header_start(app: &App) -> Vec<Element<'_, Message>> {
    let st = &app.state;
    let when = |can: bool, label: String, action: MenuAction| {
        if can {
            Item::Button(label, None, action)
        } else {
            Item::ButtonDisabled(label, None, action)
        }
    };
    let undo = match app.next_undo() {
        Some(Step::Added { what, .. }) => fl!("menu-undo-added", what = what.as_str()),
        Some(Step::Deleted { what, .. }) => fl!("menu-undo-deleted", what = what.as_str()),
        None => fl!("menu-undo"),
    };
    let targets = st.targets();
    let here = st.on_list() && st.place != Place::Google;
    let favorite = !targets.is_empty() && targets.iter().all(|n| st.favorites.contains(n));
    let file = vec![
        Item::Button(fl!("menu-add"), None, MenuAction::Add),
        Item::Divider,
        Item::Button(fl!("menu-quit"), None, MenuAction::Quit),
    ];
    let edit = vec![
        when(app.next_undo().is_some(), undo, MenuAction::Undo),
        Item::Divider,
        Item::Button(fl!("menu-search"), None, MenuAction::Search),
        when(here, fl!("menu-select-all"), MenuAction::SelectAll),
        when(
            st.on_list() && st.cursor.is_some(),
            fl!("menu-check"),
            MenuAction::Check,
        ),
        Item::Divider,
        if targets.is_empty() {
            Item::ButtonDisabled(fl!("menu-favorite"), None, MenuAction::Favorite)
        } else {
            Item::CheckBox(fl!("menu-favorite"), None, favorite, MenuAction::Favorite)
        },
        when(st.can_compare(), fl!("menu-compare"), MenuAction::Compare),
        when(
            !st.deletable().is_empty(),
            fl!("menu-delete"),
            MenuAction::Delete,
        ),
    ];
    let shown = if app.window.0 >= WIDE {
        app.config.sidebar
    } else {
        app.sidebar_over
    };
    let view = vec![
        Item::CheckBox(fl!("menu-sidebar"), None, shown, MenuAction::Sidebar),
        Item::Divider,
        Item::Button(fl!("menu-larger"), None, MenuAction::Larger),
        Item::Button(fl!("menu-smaller"), None, MenuAction::Smaller),
        Item::Button(fl!("menu-usual-size"), None, MenuAction::UsualSize),
        Item::Divider,
        Item::Button(fl!("menu-shortcuts"), None, MenuAction::Shortcuts),
        Item::Divider,
        Item::Button(fl!("menu-about"), None, MenuAction::About),
    ];
    vec![
        widget::nav_bar_toggle()
            .active(shown)
            .on_toggle(Message::Menu(MenuAction::Sidebar))
            .into(),
        named::alone(
            widget::responsive_menu_bar()
                .item_height(ItemHeight::Dynamic(40))
                .item_width(ItemWidth::Uniform(MENU_WIDTH))
                .into_element(
                    app.core_ref(),
                    &app.menu_keys,
                    app.menus.id(),
                    Message::Surface,
                    vec![
                        (fl!("menu-file"), file),
                        (fl!("menu-edit"), edit),
                        (fl!("menu-view"), view),
                    ],
                ),
        ),
    ]
}

fn search_box(app: &App, form: search::Form) -> Element<'_, Message> {
    let what = if app.state.place == Place::Google {
        fl!("search-google")
    } else {
        fl!("search-here")
    };
    search::field(
        form,
        app.search_id.clone(),
        what,
        app.state.query.as_str(),
        Message::Search,
        Message::SearchClear,
    )
}

pub fn header_center(app: &App) -> Vec<Element<'_, Message>> {
    match app.search_form() {
        f @ search::Form::Header(_) => vec![search_box(app, f)],
        _ => Vec::new(),
    }
}

pub fn header_end(app: &App) -> Vec<Element<'_, Message>> {
    if matches!(app.search_form(), search::Form::Header(_)) {
        return Vec::new();
    }
    vec![search::magnifier(
        fl!("search-tip"),
        Message::Menu(MenuAction::Search),
    )]
}

fn side(app: &App, over: bool) -> Element<'_, Message> {
    let st = &app.state;
    let place = |p: Place, name: String, icon: &'static str| {
        sidebar::row(name, Message::Go(p))
            .icon(icon)
            .count(st.count(p))
            .open(st.place == p)
            .into()
    };
    let rows = vec![
        sidebar::heading(fl!("side-here")),
        place(Place::All, fl!("place-all"), "font-symbolic"),
        place(Place::Added, fl!("place-added"), "avatar-default-symbolic"),
        place(Place::Favorites, fl!("place-favorites"), "starred-symbolic"),
        place(Place::System, fl!("place-system"), "computer-symbolic"),
        sidebar::heading(fl!("side-more")),
        place(
            Place::Google,
            fl!("place-google"),
            "folder-download-symbolic",
        ),
    ];
    sidebar::panel(rows, None, Length::Fixed(SIDEBAR_W), over)
}

/// `page` with a frame around it while files are dragged over it.
pub fn drop_area<'a>(page: Element<'a, Message>, dragged: bool) -> Element<'a, Message> {
    let frame = container(widget::space::horizontal())
        .width(Length::Fill)
        .height(Length::Fill)
        .class(theme::Container::custom(move |theme| {
            let accent = theme.cosmic().accent_color();
            let mut style = container::Style::default();
            if dragged {
                style.background = Some(Background::Color(cosmic::iced::Color {
                    a: 0.1,
                    ..accent.into()
                }));
                style.border = Border {
                    color: accent.into(),
                    width: 2.0,
                    radius: theme.cosmic().radius_s().into(),
                };
            }
            style
        }));
    cosmic::iced::widget::stack![page, frame].into()
}

pub fn content(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let page = match app.state.page() {
        None | Some(Page::Group(_)) => list_page(app),
        Some(Page::Font { name, google }) => font_page(app, name, *google),
        Some(Page::Compare { names, google }) => compare_page(app, names, *google),
    };
    let page = container(page)
        .padding([0, sp.space_xs])
        .width(Length::Fill)
        .height(Length::Fill);
    let beside = app.has_sidebar_beside().then(|| side(app, false));
    let base = row::with_capacity(2)
        .spacing(sp.space_xxs)
        .push(named::alone(container(beside.unwrap_or_else(|| {
            widget::space::horizontal().width(0).into()
        }))))
        .push(named::alone(page));
    // The stack is there without the overlay too, so the content keeps its place in it.
    let mut layers = cosmic::iced::widget::stack([base.into()]);
    if app.sidebar_over && app.window.0 < WIDE {
        let rest = widget::mouse_area(
            widget::space::horizontal()
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .on_press(Message::Menu(MenuAction::Sidebar));
        layers = layers.push(row::with_capacity(2).push(side(app, true)).push(rest));
    }
    layers.into()
}

/// One of a few choices beside each other.
fn chip<'a>(label: String, on: bool, m: Message) -> Element<'a, Message> {
    let b = if on {
        button::suggested(label)
    } else {
        button::standard(label)
    };
    b.on_press(m).into()
}

fn wrapping<'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let sp = theme::spacing();
    cosmic::iced::widget::Row::with_children(items)
        .spacing(sp.space_xxs)
        .align_y(Alignment::Center)
        .wrap()
        .into()
}

/// The usual text box, but without the accent ring under the pointer: only the box with the keyboard has it.
fn quiet_under_pointer() -> theme::TextInput {
    use theme::TextInput::Default as Usual;
    theme::TextInput::Custom {
        active: Box::new(|t| t.active(&Usual)),
        error: Box::new(|t| t.error(&Usual)),
        hovered: Box::new(|t| t.active(&Usual)),
        focused: Box::new(|t| t.focused(&Usual)),
        disabled: Box::new(|t| t.disabled(&Usual)),
    }
}

/// The sample text and its size.
fn sample_bar(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let size = app.config.size;
    row::with_capacity(4)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        .push(
            widget::text_input(words::SAMPLE, app.config.sample.as_str())
                .on_input(Message::Sample)
                .style(quiet_under_pointer())
                .width(Length::Fill),
        )
        .push(caption(fl!("size")))
        .push(widget::slider(SIZES, size, Message::Size).width(Length::Fixed(110.0)))
        .push(text::caption(size.to_string()).width(Length::Fixed(20.0)))
        .into()
}

fn back_link<'a>(label: String) -> Element<'a, Message> {
    button::text(label)
        .leading_icon(icon::from_name("go-previous-symbolic").size(16))
        .padding([0, theme::spacing().space_s, 0, 0])
        .on_press(Message::Back)
        .into()
}

fn place_name(st: &State) -> String {
    match st.place {
        Place::All => fl!("place-all"),
        Place::Added => fl!("place-added"),
        Place::Favorites => fl!("place-favorites"),
        Place::System => fl!("place-system"),
        Place::Google => fl!("place-google"),
    }
}

fn list_page(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let st = &app.state;
    let mut chips = vec![chip(
        fl!("kind-all"),
        st.kind.is_none(),
        Message::SetKind(None),
    )];
    for k in words::KINDS {
        chips.push(chip(
            words::kind(k),
            st.kind == Some(k),
            Message::SetKind(Some(k)),
        ));
    }
    if st.place == Place::Google {
        let sort = match st.sort {
            Sort::Popular => 0,
            Sort::New => 1,
            Sort::Name => 2,
        };
        let script = st
            .script
            .as_ref()
            .and_then(|s| words::SCRIPTS.iter().position(|x| x.0 == s))
            .map_or(0, |i| i + 1);
        chips.push(widget::dropdown(&app.sorts, Some(sort), Message::SetSort).into());
        chips.push(widget::dropdown(&app.scripts, Some(script), Message::SetScript).into());
    }
    let mut c = column::with_capacity(6).spacing(sp.space_xs);
    if app.search_form() == search::Form::Line {
        c = c.push(search_box(app, search::Form::Line));
    }
    if let Some(Page::Group(name)) = st.page() {
        c = c.push(
            row::with_capacity(2)
                .spacing(sp.space_xs)
                .align_y(Alignment::Center)
                .push(back_link(place_name(st)))
                .push(text::heading(name.clone())),
        );
    } else {
        // Files do not go to Google's list, and the empty page has a button of its own.
        let add = (st.place != Place::Google && !offers_to_add(app))
            .then(|| list_head::new_button(fl!("add-files"), Some(Message::Menu(MenuAction::Add))));
        c = c.push(list_head::view(place_name(st), add));
    }
    c = c.push(wrapping(chips)).push(sample_bar(app));
    c = c.push(match nothing(app) {
        Some(e) => e,
        None => list(app),
    });
    if !st.checked().is_empty() {
        c = c.push(selection_bar(app));
    }
    c.into()
}

fn is_narrowed(app: &App) -> bool {
    let st = &app.state;
    !st.query.trim().is_empty() || st.kind.is_some() || st.script.is_some()
}

/// The page for no added fonts is there, with its button.
fn offers_to_add(app: &App) -> bool {
    let st = &app.state;
    app.scanned && st.place == Place::Added && st.rows().is_empty() && !is_narrowed(app)
}

/// What stands in place of the list when it has no rows.
fn nothing(app: &App) -> Option<Element<'_, Message>> {
    let st = &app.state;
    if !st.rows().is_empty() {
        return None;
    }
    let add = (fl!("add-files"), Message::Menu(MenuAction::Add));
    let page = match st.place {
        Place::Google if app.list == List::Failed => {
            empty::page("network-disconnected-symbolic", fl!("empty-google"))
                .buttons([(fl!("try-again"), Message::Retry)])
        }
        Place::Google if app.list != List::Here => return Some(loading()),
        _ if !app.scanned && st.place != Place::Google => {
            return Some(widget::space::vertical().height(Length::Fill).into());
        }
        _ if is_narrowed(app) => empty::page("system-search-symbolic", fl!("empty-search")),
        Place::Favorites => empty::page("starred-symbolic", fl!("empty-favorites"))
            .line(fl!("empty-favorites-line")),
        Place::Added => empty::page("font-symbolic", fl!("empty-added"))
            .buttons([add, (fl!("place-google"), Message::Go(Place::Google))]),
        _ => empty::page("font-symbolic", fl!("empty-search")),
    };
    Some(page.view())
}

/// A moving sign that the list is on its way.
fn loading<'a>() -> Element<'a, Message> {
    let sp = theme::spacing();
    let body = column::with_capacity(2)
        .spacing(sp.space_s)
        .align_x(Alignment::Center)
        .push(widget::indeterminate_circular().size(48.0))
        .push(text::title4(fl!("loading")));
    container(body)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
}

fn list(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let rows = app.state.rows();
    let h = row_h(app);
    let range = built(app.offset, list_h(app), h, rows.len());
    let gap = |n: usize| widget::space::vertical().height(Length::Fixed(n as f32 * h));
    let mut c = cosmic::iced::widget::Column::with_capacity(range.len() + 2).push(gap(range.start));
    for i in range.clone() {
        c = c.push(font_row(app, i, &rows[i]));
    }
    c = c.push(gap(rows.len() - range.end));
    let list = widget::scrollable(
        container(c)
            .padding([0, sp.space_s, 0, 0])
            .width(Length::Fill),
    )
    .id(app.list_id.clone())
    .on_scroll(Message::Scrolled)
    .width(Length::Fill)
    .height(Length::Fill);
    // One level deeper than what scrolls on a page. At the same place, a page would take over how far the list is
    // scrolled.
    named::alone(named::alone(list))
}

/// The second words of a row: what the font is.
fn about_row(app: &App, r: &Row) -> String {
    let system = |f: &Family| (f.origin == Origin::System).then(|| fl!("system"));
    let mut parts = vec![r.name().to_string()];
    match r {
        Row::Group { count, .. } => {
            let count = *count;
            parts.push(fl!("system"));
            parts.push(if r.name().starts_with("Noto") {
                fl!("group-count", n = count)
            } else {
                fl!("fonts-count", n = count)
            });
        }
        Row::Font(name) if app.state.place == Place::Google => {
            parts.extend(
                app.state
                    .entry(name)
                    .map(|e| fl!("styles", n = e.styles.len())),
            );
        }
        Row::Font(name) => {
            if let Some(f) = app.state.family(name) {
                parts.extend(system(f));
                parts.push(fl!("styles", n = f.styles.len()));
            }
        }
    }
    parts.join(" · ")
}

fn star<'a>(app: &App, name: &str) -> Element<'a, Message> {
    let on = app.state.favorites.contains(name);
    let (icon, tip) = if on {
        ("starred-symbolic", fl!("favorite-off"))
    } else {
        ("non-starred-symbolic", fl!("favorite-add"))
    };
    button::icon(icon::from_name(icon).size(16))
        .selected(on)
        .tooltip(tip)
        .on_press(Message::Favorite(name.to_string()))
        .into()
}

fn trash<'a>(name: &str) -> Element<'a, Message> {
    button::icon(icon::from_name("edit-delete-symbolic").size(16))
        .tooltip(fl!("delete"))
        .on_press(Message::Delete(vec![name.to_string()]))
        .into()
}

/// The mark of an installed font. One installed just now draws itself.
fn installed_mark<'a>(since: Option<Instant>) -> Element<'a, Message> {
    let theme = theme::active();
    let c = theme.cosmic();
    let look = CheckLook {
        ring: c.success_color().into(),
        fill: c.success_color().into(),
        mark: c.on_success_color().into(),
        ring_width: 2.0,
    };
    motion::check(16.0, look, Some(since.map_or(Done::Long, Done::Now)))
}

/// "Install", or how far that is.
fn install<'a>(app: &App, name: &str) -> Element<'a, Message> {
    if app.state.family(name).is_some() {
        return row::with_capacity(2)
            .spacing(theme::spacing().space_xxs)
            .align_y(Alignment::Center)
            .push(installed_mark(app.installed_at.get(name).copied()))
            .push(caption(fl!("installed")))
            .into();
    }
    let busy = app.installing.contains(name);
    let label = if busy {
        fl!("installing")
    } else {
        fl!("install")
    };
    // The spinner's place is kept, so the button does not move.
    let spinner: Element<'a, Message> = if busy {
        widget::indeterminate_circular().size(16.0).into()
    } else {
        widget::space::horizontal().width(16).into()
    };
    row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .align_y(Alignment::Center)
        .push(spinner)
        .push(
            button::standard(label)
                .on_press_maybe((!busy).then(|| Message::Install(name.to_string()))),
        )
        .into()
}

fn font_row<'a>(app: &'a App, i: usize, r: &Row) -> Element<'a, Message> {
    let sp = theme::spacing();
    let st = &app.state;
    let google = st.place == Place::Google;
    let font = matches!(r, Row::Font(_));
    let (hover, cursor) = (app.hover == Some(i), st.cursor == Some(i));
    let checked = st.checked().contains(r.name());
    let near = hover || cursor;

    let check: Element<'a, Message> = if font && (near || !st.checked().is_empty()) {
        let mark = widget::checkbox(checked).on_toggle(move |_| Message::Check(i));
        // The box is small; all of the room around it takes the click.
        let room = container(mark)
            .width(Length::Fill)
            .center_y(Length::Fixed(f32::from(sp.space_l)));
        widget::mouse_area(room).on_press(Message::Check(i)).into()
    } else {
        widget::space::horizontal().width(0).into()
    };
    let own = st
        .family(r.name())
        .is_some_and(|f| f.origin == Origin::User);
    let actions: Element<'a, Message> = if google {
        install(app, r.name())
    } else if font {
        row::with_capacity(2)
            .push_maybe((own && near).then(|| trash(r.name())))
            .push(star(app, r.name()))
            .into()
    } else {
        icon::from_name("go-next-symbolic").size(16).into()
    };
    let right = if google { INSTALL_W } else { actions_w() };
    let edge = f32::from(sp.space_xs);
    let picture = match row_key(app, r) {
        Some(k) => sample_on(
            &app.pictures,
            &k,
            app.scale,
            row_color(&theme::active(), hover, checked),
        ),
        None => widget::space::vertical().into(),
    };
    let body = row::with_capacity(3)
        .align_y(Alignment::Center)
        .push(container(check).width(Length::Fixed(CHECK_W)))
        .push(
            column::with_capacity(2)
                .width(Length::Fill)
                .push(caption(about_row(app, r)))
                .push(picture),
        )
        .push(
            container(actions)
                .width(Length::Fixed(right))
                .align_x(Alignment::End),
        );
    let body = container(body)
        .padding([0.0, edge])
        .width(Length::Fill)
        .center_y(Length::Fixed(row_h(app)))
        .class(theme::Container::custom(move |t| {
            row_style(t, hover, checked, cursor)
        }));
    let area = widget::mouse_area(body)
        .on_press(Message::Press(i))
        .on_right_press(Message::ContextRow(i))
        .on_enter(Message::Hover(i, true))
        .on_exit(Message::Hover(i, false));
    // Never taken away, so the widgets inside keep their state.
    let menu = row_menu(app, r).map(|items| widget::menu::items(&app.menu_keys, items));
    widget::context_menu(area, menu)
        .on_surface_action(Message::Surface)
        .on_close(Message::RowMenuClosed)
        .into()
}

/// The right-click menu of a row: what the Edit menu offers for it, or for the checked rows if it is one of them.
fn row_menu(app: &App, r: &Row) -> Option<Vec<Item<MenuAction, String>>> {
    let st = &app.state;
    let Row::Font(name) = r else {
        return None;
    };
    let checked = st.checked().contains(name);
    let compare = checked && st.can_compare();
    let compare_item =
        compare.then(|| Item::Button(fl!("menu-compare"), None, MenuAction::Compare));
    if st.place == Place::Google {
        return compare_item.map(|item| vec![item]);
    }
    let about: Vec<&String> = if checked {
        st.checked().iter().collect()
    } else {
        vec![name]
    };
    let favorite = about.iter().all(|n| st.favorites.contains(*n));
    let own = about
        .iter()
        .any(|n| st.family(n).is_some_and(|f| f.origin == Origin::User));
    let mut items = vec![Item::CheckBox(
        fl!("menu-favorite"),
        None,
        favorite,
        MenuAction::Favorite,
    )];
    items.extend(compare_item);
    items.push(if own {
        Item::Button(fl!("menu-delete"), None, MenuAction::Delete)
    } else {
        Item::ButtonDisabled(fl!("menu-delete"), None, MenuAction::Delete)
    });
    Some(items)
}

/// The color of a row, without what shines through.
fn row_color(t: &cosmic::Theme, hover: bool, checked: bool) -> cosmic::iced::Color {
    let c = t.cosmic();
    let under: cosmic::iced::Color = c.bg_color().into();
    let component = &c.background(false).component;
    let over: cosmic::iced::Color = if checked {
        component.selected.into()
    } else if hover {
        component.hover.into()
    } else {
        return under;
    };
    let mix = |a: f32, b: f32| a * over.a + b * (1.0 - over.a);
    cosmic::iced::Color::from_rgb(
        mix(over.r, under.r),
        mix(over.g, under.g),
        mix(over.b, under.b),
    )
}

fn row_style(
    t: &cosmic::Theme,
    hover: bool,
    checked: bool,
    cursor: bool,
) -> cosmic::iced::widget::container::Style {
    let c = t.cosmic();
    cosmic::iced::widget::container::Style {
        background: Some(Background::Color(row_color(t, hover, checked))),
        border: Border {
            radius: c.corner_radii.radius_s.into(),
            width: if cursor { 1.0 } else { 0.0 },
            color: c.accent.base.into(),
        },
        ..Default::default()
    }
}

fn selection_bar(app: &App) -> Element<'_, Message> {
    let sp = theme::spacing();
    let st = &app.state;
    let tipped = |b: Element<'static, Message>, tip: String| -> Element<'static, Message> {
        widget::tooltip(b, text::caption(tip), widget::tooltip::Position::Top).into()
    };
    let compare: Element<'static, Message> = button::standard(fl!("compare"))
        .on_press_maybe(st.can_compare().then_some(Message::Compare))
        .into();
    let compare = if st.can_compare() {
        compare
    } else {
        tipped(compare, fl!("compare-tip"))
    };
    let mut bar = row::with_capacity(5)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        .padding([0, 0, sp.space_xs, 0])
        .push(text::body(fl!("selected", n = st.checked().len())))
        .push(button::text(fl!("clear")).on_press(Message::ClearChecked))
        .push(widget::space::horizontal().width(Length::Fill));
    // Google's fonts are not here to delete.
    if st.place != Place::Google {
        let own = st.deletable();
        let label = if st.checked().len() > 1 && !own.is_empty() {
            fl!("delete-count", n = own.len())
        } else {
            fl!("delete")
        };
        let none = own.is_empty();
        let delete: Element<'static, Message> = button::standard(label)
            .leading_icon(icon::from_name("edit-delete-symbolic").size(16))
            .on_press_maybe((!none).then_some(Message::Delete(own)))
            .into();
        bar = bar.push(if none {
            tipped(delete, fl!("delete-system"))
        } else {
            delete
        });
    }
    bar.push(compare).into()
}

/// The part of a page below its head, which scrolls.
fn scrolled<'a>(app: &App, c: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let sp = theme::spacing();
    widget::scrollable(
        container(c)
            .padding([0, sp.space_s, sp.space_s, 0])
            .width(Length::Fill),
    )
    .id(app.page_id.clone())
    .on_scroll(Message::PageScrolled)
    .width(Length::Fill)
    .height(Length::Fill)
    .apply(named::alone)
}

fn font_page<'a>(app: &'a App, name: &'a str, google: bool) -> Element<'a, Message> {
    let sp = theme::spacing();
    let scale = app.scale;
    let family = app.state.family(name).filter(|_| !google);
    let mut facts: Vec<String> = Vec::new();
    if let Some(f) = family {
        facts.push(words::kind(f.kind));
        if f.origin == Origin::System {
            facts.push(fl!("system"));
        }
        facts.push(fl!("styles", n = f.styles.len()));
        facts.extend(words::license(&f.license));
    } else if let Some(e) = app.state.entry(name) {
        facts.push(words::kind(e.kind));
        facts.push(fl!("styles", n = e.styles.len()));
    }
    let actions: Element<'_, Message> = if google {
        install(app, name)
    } else {
        let own = family.is_some_and(|f| f.origin == Origin::User);
        row::with_capacity(2)
            .spacing(sp.space_xxs)
            .align_y(Alignment::Center)
            .push(star(app, name))
            .push_maybe(own.then(|| {
                button::standard(fl!("delete"))
                    .leading_icon(icon::from_name("edit-delete-symbolic").size(16))
                    .on_press(Message::Delete(vec![name.to_string()]))
            }))
            .into()
    };
    // The name in the font itself. Where that cannot be read, or is not there, the desktop's font says it.
    let key = title_key(app, name, google);
    let missing = key.as_ref().is_some_and(|k| app.pictures.is_missing(k));
    let other = key
        .as_ref()
        .and_then(|k| app.pictures.get(k))
        .is_some_and(|s| s.other);
    let no_latin = google
        && app
            .state
            .entry(name)
            .is_some_and(|e| !e.scripts.iter().any(|s| s == "latin"));
    let title = column::with_capacity(2)
        .push_maybe((missing || other || no_latin).then(|| text::title3(name)))
        .push_maybe(
            key.filter(|_| !missing)
                .map(|k| sample(&app.pictures, &k, scale)),
        );
    let mut tabs = vec![
        chip(
            fl!("tab-styles"),
            app.tab == Tab::Styles,
            Message::SetTab(Tab::Styles),
        ),
        chip(
            fl!("tab-text"),
            app.tab == Tab::Text,
            Message::SetTab(Tab::Text),
        ),
    ];
    if !google {
        tabs.push(chip(
            fl!("tab-characters"),
            app.tab == Tab::Characters,
            Message::SetTab(Tab::Characters),
        ));
    }
    let body: Element<'_, Message> = match app.tab {
        Tab::Styles => style_keys(app, name, google)
            .into_iter()
            .fold(
                column::with_capacity(16).spacing(sp.space_xs),
                |c, (label, k)| {
                    c.push(
                        column::with_capacity(2)
                            .height(Length::Fixed(style_h(app)))
                            .push(caption(label))
                            .push(sample(&app.pictures, &k, scale)),
                    )
                },
            )
            .into(),
        Tab::Text => text_keys(app, name, google, page_w(app))
            .iter()
            .fold(column::with_capacity(5).spacing(sp.space_m), |c, k| {
                c.push(sample(&app.pictures, k, scale))
            })
            .into(),
        Tab::Characters => characters(app, scale),
    };
    let back = match app.state.under() {
        Some(Page::Group(g)) => g.clone(),
        Some(Page::Compare { .. }) => fl!("compare"),
        _ => place_name(&app.state),
    };
    column::with_capacity(6)
        .spacing(sp.space_xs)
        .push(back_link(back))
        .push(
            row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(
                    column::with_capacity(2)
                        .width(Length::Fill)
                        .push(title)
                        .push(text::caption(facts.join(" · ")).class(theme::Text::Custom(muted))),
                )
                .push(actions),
        )
        .push(wrapping(tabs))
        .push_maybe((app.tab != Tab::Characters).then(|| sample_bar(app)))
        .push(scrolled(app, body))
        .into()
}

/// All characters of the font. A click copies one.
fn characters(app: &App, scale: f32) -> Element<'_, Message> {
    let (range, lines) = char_lines(app);
    let gap = |n: usize| widget::space::vertical().height(Length::Fixed(n as f32 * CELL));
    let mut c = cosmic::iced::widget::Column::new().push(gap(range.start));
    for l in range.clone() {
        let Some((key, chars)) = char_key(app, l) else {
            continue;
        };
        let cells = chars.iter().fold(row::with_capacity(chars.len()), |r, ch| {
            let cell = button::custom(widget::space::horizontal())
                .class(theme::Button::Icon)
                .width(Length::Fixed(CELL))
                .height(Length::Fixed(CELL))
                .on_press(Message::CopyChar(*ch));
            r.push(cell)
        });
        c = c.push(
            cosmic::iced::widget::stack([sample(&app.pictures, &key, scale), cells.into()])
                .height(Length::Fixed(CELL)),
        );
    }
    c.push(gap(lines - range.end)).into()
}

/// The names stay at the top while the texts below them scroll. Too narrow for columns, the texts follow each other,
/// each under its name.
fn compare_page<'a>(app: &'a App, names: &'a [String], google: bool) -> Element<'a, Message> {
    let sp = theme::spacing();
    let scale = app.scale;
    let (beside, w) = compare_columns(app, names.len());
    let open = |name: &str| {
        let words = text::heading(name.to_string())
            .wrapping(cosmic::iced::core::text::Wrapping::None)
            .ellipsize(cosmic::iced::core::text::Ellipsize::End(
                cosmic::iced::core::text::EllipsizeHeightLimit::Lines(1),
            ));
        button::custom(container(words).center_y(Length::Fill))
            .class(theme::Button::Link)
            .padding(0)
            .height(Length::Fixed(f32::from(sp.space_l)))
            .on_press(Message::CompareOpen(name.to_string()))
    };
    let close = |name: &str| {
        button::icon(icon::from_name("window-close-symbolic").size(16))
            .tooltip(fl!("close"))
            .on_press(Message::CompareWithout(name.to_string()))
    };
    let head = |name: &'a String| -> Element<'a, Message> {
        let line = row::with_capacity(3)
            .spacing(sp.space_xxs)
            .align_y(Alignment::Center)
            .push(container(open(name)).width(Length::Fill));
        if beside {
            column::with_capacity(2)
                .spacing(sp.space_xxs)
                .width(Length::Fixed(w))
                .push(line.push(close(name)))
                .push_maybe(google.then(|| install(app, name)))
                .into()
        } else {
            line.push_maybe(google.then(|| install(app, name)))
                .push(close(name))
                .into()
        }
    };
    let texts = |name: &String| {
        text_keys(app, name, google, w)
            .iter()
            .fold(column::with_capacity(6).spacing(sp.space_m), |c, k| {
                c.push(sample(&app.pictures, k, scale))
            })
    };
    let heads = names.iter().map(head).collect::<Vec<_>>();
    let (heads, body): (Element<'_, Message>, Element<'_, Message>) = if beside {
        let body = names
            .iter()
            .map(|n| texts(n).width(Length::Fixed(w)).into())
            .collect::<Vec<_>>();
        (
            row::with_children(heads).spacing(sp.space_m).into(),
            row::with_children(body).spacing(sp.space_m).into(),
        )
    } else {
        let body = names
            .iter()
            .map(|n| {
                column::with_capacity(2)
                    .spacing(sp.space_xs)
                    .push(text::heading(n.clone()))
                    .push(texts(n))
                    .into()
            })
            .collect::<Vec<_>>();
        (
            column::with_children(heads).spacing(sp.space_xxs).into(),
            column::with_children(body).spacing(sp.space_l).into(),
        )
    };
    column::with_capacity(4)
        .spacing(sp.space_xs)
        .push(back_link(place_name(&app.state)))
        .push(sample_bar(app))
        .push(container(heads).padding([0, sp.space_s, 0, 0]))
        .push(scrolled(app, body))
        .into()
}
