//! The sidebar: COSMIC's panel and rows, with what libcosmic's own navigation bar cannot hold. That one is a single
//! widget over a model of icon and text. It has no count or mark at the right, no headings, one right-click menu for
//! all rows, and no widget ids for its rows.

use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::advanced::widget::{Tree, tree};
use cosmic::iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::keyboard::{self, Key};
use cosmic::iced::{Alignment, Background, Color, Event, Length, Rectangle, Size};
use cosmic::widget::button::Style;
use cosmic::widget::{self, button, column, container, icon, text};
use cosmic::{Element, Renderer, Theme, theme};
use std::cell::Cell;
use std::rc::Rc;

use crate::named::alone;

/// The height of a row, as in libcosmic's navigation bar.
pub const ROW_H: f32 = 32.0;
const ICON: u16 = 16;
const DOT: f32 = 12.0;
/// How far a level stands in, as in libcosmic's navigation bar.
const INDENT: u16 = 16;

/// A place to go. `on_press` is sent by a click, by Enter and by Space.
pub struct Row<'a, M> {
    lead: Option<Element<'a, M>>,
    name: String,
    trail: Option<Element<'a, M>>,
    wraps: bool,
    under: bool,
    open: bool,
    id: Option<widget::Id>,
    on_press: M,
    on_press_down: Option<M>,
}

pub fn row<'a, M: Clone + 'static>(name: impl Into<String>, on_press: M) -> Row<'a, M> {
    Row {
        lead: None,
        name: name.into(),
        trail: None,
        wraps: false,
        under: false,
        open: false,
        id: None,
        on_press,
        on_press_down: None,
    }
}

impl<'a, M: Clone + 'static> Row<'a, M> {
    /// The system icon with this name before the row's own.
    pub fn icon(self, name: &'static str) -> Self {
        self.lead(icon::from_name(name).size(ICON))
    }

    /// A dot in a color that is data, such as a calendar's.
    pub fn dot(self, color: Color) -> Self {
        self.lead(
            container(widget::space::horizontal().width(DOT).height(DOT)).class(
                theme::Container::custom(move |_| container::Style {
                    background: Some(color.into()),
                    border: cosmic::iced::Border {
                        radius: (DOT / 2.0).into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            ),
        )
    }

    /// Anything else before the name.
    pub fn lead(mut self, lead: impl Into<Element<'a, M>>) -> Self {
        self.lead = Some(lead.into());
        self
    }

    /// How many wait, at the right. Zero shows nothing.
    pub fn count(self, n: usize) -> Self {
        if n == 0 {
            return self;
        }
        self.trail(text::caption(n.to_string()))
    }

    /// The lock of a list that cannot be changed.
    pub fn lock(self) -> Self {
        self.trail(icon::from_name("changes-prevent-symbolic").size(ICON))
    }

    /// Anything else at the right, in place of a count or lock.
    pub fn trail(mut self, trail: impl Into<Element<'a, M>>) -> Self {
        self.trail = Some(trail.into());
        self
    }

    /// A name too long for one line wraps, and the row grows to hold all of it.
    pub fn wraps(mut self) -> Self {
        self.wraps = true;
        self
    }

    /// Belongs to the [`section`] above it: its content stands further in, its pill is as wide as the others.
    pub fn under(mut self) -> Self {
        self.under = true;
        self
    }

    /// The row whose place is shown.
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// Sent as soon as the pointer presses the row, where a drag can begin. The click still comes with the release.
    pub fn on_press_down(mut self, message: M) -> Self {
        self.on_press_down = Some(message);
        self
    }

    /// The name the row is known by among the window's widgets.
    pub fn id(mut self, id: widget::Id) -> Self {
        self.id = Some(id);
        self
    }
}

impl<'a, M: Clone + 'static> From<Row<'a, M>> for Element<'a, M> {
    fn from(r: Row<'a, M>) -> Self {
        let sp = theme::spacing();
        let name = text::body(r.name).width(Length::Fill);
        let name = if r.wraps {
            name.wrapping(Wrapping::WordOrGlyph)
        } else {
            name.wrapping(Wrapping::None)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
        };
        // The row's own spacing is the rest of the step.
        let step = INDENT.saturating_sub(sp.space_xxs);
        let line = widget::row::with_capacity(4)
            .spacing(sp.space_xxs)
            .align_y(Alignment::Center)
            .push_maybe(r.under.then(|| widget::space::horizontal().width(step)))
            .push_maybe(r.lead)
            .push(name)
            .push_maybe(r.trail);
        // A row that can grow is held to the height of the others by a strut beside its content.
        let line: Element<'a, M> = if r.wraps {
            widget::row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(widget::space::vertical().height(ROW_H))
                .push(container(line).padding([sp.space_xxxs, 0]))
                .into()
        } else {
            line.into()
        };
        let open = r.open;
        let focus = Rc::new(Cell::new(false));
        let space = Space {
            focused: focus.clone(),
            on_press: r.on_press.clone(),
        };
        let line = cosmic::iced::widget::stack![line, Element::new(space)];
        let style = move |accent: bool, tint: Option<f32>| {
            let focus = focus.clone();
            Box::new(move |focused: bool, t: &Theme| {
                focus.set(focused);
                look(t, accent, focused, tint)
            })
        };
        // A plain container would give its content the theme's text color in place of the button's.
        let height = if r.wraps {
            Length::Shrink
        } else {
            Length::Fixed(ROW_H)
        };
        let line = container(line);
        let line = if r.wraps {
            line
        } else {
            line.center_y(Length::Fill)
        };
        let line = line.class(theme::Container::custom(|_| container::Style::default()));
        let b = button::custom(line)
            .padding([0, sp.space_s])
            .width(Length::Fill)
            .height(height)
            .class(theme::Button::Custom {
                active: style(open, open.then_some(0.2)),
                disabled: Box::new(move |t| look(t, open, false, None)),
                hovered: style(true, Some(0.3)),
                pressed: style(true, Some(0.25)),
            })
            .on_press(r.on_press);
        let b = match r.on_press_down {
            Some(m) => b.on_press_down(m),
            None => b,
        };
        match r.id {
            Some(id) => alone(b.id(id)),
            None => b.into(),
        }
    }
}

/// The colors of libcosmic's navigation bar. `tint` is the strength of the pill behind the row.
fn look(t: &Theme, accent: bool, focused: bool, tint: Option<f32>) -> Style {
    let c = t.cosmic();
    let accent_text: Color = c.accent_text_color().into();
    let on = if accent {
        accent_text
    } else {
        t.current_container().component.on.into()
    };
    let mut s = Style::new();
    s.background = tint.map(|a| {
        let mut pill: Color = c.palette.neutral_5.into();
        pill.a = a;
        Background::Color(pill)
    });
    s.border_radius = c.corner_radii.radius_m.into();
    s.text_color = Some(on);
    s.icon_color = Some(on);
    if focused {
        s.border_width = 1.0;
        s.border_color = accent_text;
    }
    s
}

/// The title over a group of rows.
pub fn heading<'a, M: 'static>(label: impl Into<String>) -> Element<'a, M> {
    let sp = theme::spacing();
    container(text::caption_heading(label.into()))
        .padding([sp.space_xxs, sp.space_s, 0, sp.space_s])
        .into()
}

/// A [`heading`] that opens and closes the rows under it. A click, Enter and Space send `on_press`. The arrow shows
/// which it is; `count` is the sum of the counts of the rows, shown while they are closed.
pub fn section<'a, M: Clone + 'static>(
    label: impl Into<String>,
    open: bool,
    count: usize,
    on_press: M,
) -> Element<'a, M> {
    let sp = theme::spacing();
    let arrow = if open {
        "pan-down-symbolic"
    } else {
        "pan-end-symbolic"
    };
    let line = widget::row::with_capacity(3)
        .spacing(sp.space_xxs)
        .align_y(Alignment::Center)
        .push(icon::from_name(arrow).size(ICON))
        .push(
            text::caption_heading(label.into())
                .wrapping(Wrapping::None)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                .width(Length::Fill),
        )
        .push_maybe((!open && count > 0).then(|| text::caption(count.to_string())));
    let focus = Rc::new(Cell::new(false));
    let space = Space {
        focused: focus.clone(),
        on_press: on_press.clone(),
    };
    let line = cosmic::iced::widget::stack![line, Element::new(space)];
    let style = move |tint: Option<f32>| {
        let focus = focus.clone();
        Box::new(move |focused: bool, t: &Theme| {
            focus.set(focused);
            look(t, false, focused, tint)
        })
    };
    let line = container(line)
        .center_y(Length::Fill)
        .class(theme::Container::custom(|_| container::Style::default()));
    button::custom(line)
        .padding([0, sp.space_s])
        .width(Length::Fill)
        .height(Length::Fixed(ROW_H))
        .class(theme::Button::Custom {
            active: style(None),
            disabled: Box::new(move |t| look(t, false, false, None)),
            hovered: style(Some(0.3)),
            pressed: style(Some(0.25)),
        })
        .on_press(on_press)
        .into()
}

/// The panel behind the rows. `foot` stays below them when they scroll. `over`: it lies over the content, so nothing
/// may shine through.
pub fn panel<'a, M: 'static>(
    rows: Vec<Element<'a, M>>,
    foot: Option<Element<'a, M>>,
    width: Length,
    over: bool,
) -> Element<'a, M> {
    panel_under(None, rows, foot, width, over)
}

/// A [`panel`] with `head` above the rows, which stays when they scroll.
pub fn panel_under<'a, M: 'static>(
    head: Option<Element<'a, M>>,
    rows: Vec<Element<'a, M>>,
    foot: Option<Element<'a, M>>,
    width: Length,
    over: bool,
) -> Element<'a, M> {
    let sp = theme::spacing();
    let rows = container(column::with_children(rows).spacing(sp.space_xxs)).padding(sp.space_xxs);
    let head = head.map(|h| container(h).padding([sp.space_xxs, sp.space_xxs, 0, sp.space_xxs]));
    let body = column::with_capacity(3)
        .push_maybe(head)
        .push(
            widget::scrollable(rows)
                .class(theme::iced::Scrollable::Minimal)
                .height(Length::Fill),
        )
        .push_maybe(foot.map(|f| container(f).padding(sp.space_xxs)));
    container(body)
        .width(width)
        .height(Length::Fill)
        .class(theme::Container::custom(move |t| {
            let mut s = widget::nav_bar::nav_bar_style(t);
            if over {
                let c = t.cosmic();
                s.background = Some(Background::Color(Color {
                    a: 1.0,
                    ..Color::from(c.primary(false).base)
                }));
                s.border.width = 1.0;
                s.border.color = c.primary(false).divider.into();
            }
            s
        }))
        .into()
}

/// Lies in a button without being seen and sends `on_press` when Space is pressed while the button has the keyboard.
/// libcosmic's buttons know only Enter. A button tells whether it has the keyboard only to its style, so the style
/// notes it in `focused` each time the button is drawn.
struct Space<M> {
    focused: Rc<Cell<bool>>,
    on_press: M,
}

impl<M: Clone> Widget<M, Theme, Renderer> for Space<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Cell<bool>>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Cell::new(false))
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        tree: &Tree,
        _: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        tree.state
            .downcast_ref::<Cell<bool>>()
            .set(self.focused.get());
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let focused = tree.state.downcast_ref::<Cell<bool>>();
        // Scrolled out of view it is not drawn, and does not learn that the keyboard went elsewhere.
        if !viewport.intersects(&layout.bounds()) {
            focused.set(false);
        }
        if focused.get() && is_space(event) {
            shell.publish(self.on_press.clone());
            shell.capture_event();
        }
    }
}

/// A press of Space without other keys.
fn is_space(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character(c),
            modifiers,
            ..
        }) if c.as_str() == " " && modifiers.is_empty()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::named::screen::Screen;
    use cosmic::iced::Point;
    use cosmic::iced::keyboard::{Location, Modifiers, key::Named, key::Physical};
    const NONE: [u8; 0] = [];
    use cosmic::widget::Id;

    fn key(key: Key, modifiers: Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    fn two(ids: [&Id; 2]) -> Element<'static, u8> {
        let rows = vec![
            row("One", 1)
                .icon("folder-symbolic")
                .count(3)
                .id(ids[0].clone())
                .into(),
            row("Two", 2).lock().open(true).id(ids[1].clone()).into(),
        ];
        panel(
            rows,
            Some(row("Foot", 3).into()),
            Length::Fixed(240.0),
            false,
        )
    }

    #[test]
    fn enter_and_space_open_the_row_that_has_the_keyboard() {
        let (a, b) = (Id::new("a"), Id::new("b"));
        let mut screen = Screen::new(240.0, 400.0);
        let none = Modifiers::empty();
        for (id, sends) in [(&a, 1), (&b, 2)] {
            assert_eq!(screen.show(two([&a, &b]), Some(id)), Some(id.clone()));
            for press in [Key::Named(Named::Enter), Key::Character(" ".into())] {
                assert_eq!(screen.send(two([&a, &b]), key(press, none), None), [sends]);
            }
            let other = key(Key::Character("x".into()), none);
            assert_eq!(screen.send(two([&a, &b]), other, None), NONE);
            let ctrl_space = key(Key::Character(" ".into()), Modifiers::CTRL);
            assert_eq!(screen.send(two([&a, &b]), ctrl_space, None), NONE);
        }
    }

    #[test]
    fn space_without_the_keyboard_on_a_row_opens_nothing() {
        let (a, b) = (Id::new("a"), Id::new("b"));
        let mut screen = Screen::new(240.0, 400.0);
        screen.show(two([&a, &b]), None);
        let space = key(Key::Character(" ".into()), Modifiers::empty());
        assert_eq!(screen.send(two([&a, &b]), space, None), NONE);
    }

    #[test]
    fn space_does_not_open_a_row_out_of_view_that_had_the_keyboard() {
        let ids: Vec<Id> = (0..9).map(|n| Id::new(format!("row-{n}"))).collect();
        let list = || {
            let rows = (0..9u8).map(|n| row("Row", n).id(ids[usize::from(n)].clone()).into());
            panel(rows.collect(), None, Length::Fill, false)
        };
        let mut screen = Screen::new(240.0, 200.0);
        screen.show(list(), Some(&ids[0]));
        let down = Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -9999.0 },
        });
        screen.send(list(), down, Some(Point::new(100.0, 100.0)));
        screen.show(list(), Some(&ids[8]));
        let space = key(Key::Character(" ".into()), Modifiers::empty());
        assert_eq!(screen.send(list(), space, None), [8]);
    }

    #[test]
    fn rows_are_32_high_with_8_between_and_the_foot_is_at_the_bottom() {
        use mouse::Event::{ButtonPressed, ButtonReleased};
        let (a, b) = (Id::new("a"), Id::new("b"));
        let mut screen = Screen::new(240.0, 400.0);
        let mut click = |y: f32| {
            let at = Some(Point::new(120.0, y));
            screen.show(two([&a, &b]), None);
            let down = Event::Mouse(ButtonPressed(mouse::Button::Left));
            screen.send(two([&a, &b]), down, at);
            screen.send(
                two([&a, &b]),
                Event::Mouse(ButtonReleased(mouse::Button::Left)),
                at,
            )
        };
        // Panel padding 8, a row to 40, a gap to 48, a row to 80.
        for (y, sends) in [
            (6.0, vec![]),
            (10.0, vec![1]),
            (38.0, vec![1]),
            (44.0, vec![]),
            (50.0, vec![2]),
            (78.0, vec![2]),
            (84.0, vec![]),
            // 400 - 8 - 32 = 360.
            (356.0, vec![]),
            (362.0, vec![3]),
            (390.0, vec![3]),
        ] {
            assert_eq!(click(y), sends, "{y}");
        }
    }

    #[test]
    fn a_wrapping_row_grows_only_for_a_name_too_long_for_one_line() {
        use mouse::Event::{ButtonPressed, ButtonReleased};
        let list = || {
            let rows = vec![
                row("Short", 1).wraps().into(),
                row("A name far too long for one line of this narrow panel", 2)
                    .wraps()
                    .into(),
            ];
            panel(rows, None, Length::Fixed(240.0), false)
        };
        let mut screen = Screen::new(240.0, 400.0);
        let mut click = |y: f32| {
            let at = Some(Point::new(120.0, y));
            screen.show(list(), None);
            screen.send(list(), Event::Mouse(ButtonPressed(mouse::Button::Left)), at);
            screen.send(
                list(),
                Event::Mouse(ButtonReleased(mouse::Button::Left)),
                at,
            )
        };
        // The short row is 8 to 40 as ever; the long one starts at 48 and reaches below 80.
        assert_eq!(click(38.0), [1]);
        assert_eq!(click(44.0), NONE);
        assert_eq!(click(50.0), [2]);
        assert_eq!(click(86.0), [2]);
    }

    #[test]
    fn the_open_row_and_the_focused_row_can_be_told_apart() {
        let t = Theme::dark();
        let accent = Some(Color::from(t.cosmic().accent_text_color()));
        let (plain, open, focused) = (
            look(&t, false, false, None),
            look(&t, true, false, Some(0.2)),
            look(&t, false, true, None),
        );
        assert_ne!(plain.text_color, accent);
        assert!(plain.background.is_none());
        assert_eq!((open.text_color, open.icon_color), (accent, accent));
        assert!(open.background.is_some());
        assert_eq!((plain.border_width, open.border_width), (0.0, 0.0));
        assert_eq!(
            (focused.border_width, Some(focused.border_color)),
            (1.0, accent)
        );
    }

    /// Notes the text and icon colors it is drawn with.
    struct Ink(Rc<Cell<Option<(Color, Color)>>>);

    impl<M> Widget<M, Theme, Renderer> for Ink {
        fn size(&self) -> Size<Length> {
            Size::new(Length::Fixed(10.0), Length::Fixed(10.0))
        }
        fn layout(&mut self, _: &mut Tree, _: &Renderer, _: &layout::Limits) -> layout::Node {
            layout::Node::new(Size::new(10.0, 10.0))
        }
        fn draw(
            &self,
            _: &Tree,
            _: &mut Renderer,
            _: &Theme,
            style: &renderer::Style,
            _: Layout<'_>,
            _: mouse::Cursor,
            _: &Rectangle,
        ) {
            self.0.set(Some((style.text_color, style.icon_color)));
        }
    }

    #[test]
    fn what_stands_in_the_open_row_is_drawn_in_the_accent_color() {
        let accent = Color::from(Theme::dark().cosmic().accent_text_color());
        for (open, all_accent) in [(true, true), (false, false)] {
            let ink = Rc::new(Cell::new(None));
            let line: Element<'_, u8> = row("One", 1)
                .lead(Element::new(Ink(ink.clone())))
                .open(open)
                .into();
            Screen::new(240.0, 32.0).show(line, None);
            let (text, icon) = ink.get().expect("drawn");
            assert_eq!((text == accent, icon == accent), (all_accent, all_accent));
        }
    }

    #[test]
    fn a_count_of_zero_shows_nothing() {
        assert!(row("A", 1).count(0).trail.is_none());
        assert!(row("A", 1).count(1).trail.is_some());
    }
}
