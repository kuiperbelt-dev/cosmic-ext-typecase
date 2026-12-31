//! The drawer for settings, keyboard shortcuts, About and details: beside the content while both have room, over it
//! where not.
//!
//! libcosmic can place its context drawer both ways, but moves the content to another place in the widget tree when
//! the drawer opens over it. The content then loses its scroll places, the keyboard and what is selected in its
//! fields. Here the content keeps its place whether the drawer is closed, beside it or over it. The drawer looks like
//! libcosmic's, which cannot be taken out of its window.

use cosmic::iced::widget::scrollable::{AbsoluteOffset, scroll_to};
use cosmic::iced::widget::{opaque, stack};
use cosmic::iced::{Alignment, Length, Padding};
use cosmic::widget::{
    button, column, container, icon, layer_container, row, scrollable, space, text,
};
use cosmic::{Element, cosmic_theme, theme};

/// The narrowest and widest drawer, as in libcosmic.
pub const MIN: f32 = 344.0;
pub const MAX: f32 = 480.0;
/// Between the content and the drawer, and below the drawer.
const GAP: f32 = 8.0;
/// What a drawer over the content leaves to see of it, as long as the drawer is not at its narrowest.
const SEEN: f32 = 360.0;

/// From this width on the drawer's content has wide margins.
const WIDE: f32 = 392.0;

/// Where the drawer goes, and how wide it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Beside(f32),
    Over(f32),
}

/// The place of the drawer in a window that has `room` for the content and the drawer together. The content gets no
/// narrower than `needs`.
pub fn place(room: f32, needs: f32) -> Place {
    let beside = room - needs - GAP;
    if beside >= MIN {
        Place::Beside(beside.min(MAX))
    } else {
        Place::Over((room - SEEN - GAP).clamp(MIN, MAX).min(room))
    }
}

fn body() -> cosmic::widget::Id {
    cosmic::widget::Id::new("drawer-body")
}

/// Scrolls the drawer to its top, for when it shows something else than before.
pub fn to_top<M: Send + 'static>() -> cosmic::iced::Task<M> {
    let top = AbsoluteOffset {
        x: None,
        y: Some(0.0),
    };
    scroll_to(body(), top)
}

/// What the drawer shows.
pub struct Drawer<'a, M> {
    title: Option<String>,
    content: Element<'a, M>,
    footer: Option<Element<'a, M>>,
    close: String,
    on_close: M,
}

/// A drawer with `content`, which scrolls. `close` is the label of the button at its top.
pub fn drawer<'a, M: Clone + 'static>(
    content: impl Into<Element<'a, M>>,
    close: impl Into<String>,
    on_close: M,
) -> Drawer<'a, M> {
    Drawer {
        title: None,
        content: content.into(),
        footer: None,
        close: close.into(),
        on_close,
    }
}

impl<'a, M: Clone + 'static> Drawer<'a, M> {
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Stays below the content when that scrolls.
    pub fn footer(mut self, footer: impl Into<Element<'a, M>>) -> Self {
        self.footer = Some(footer.into());
        self
    }
}

/// The width the content has.
pub fn content_room(room: f32, needs: f32, open: bool) -> f32 {
    match place(room, needs) {
        Place::Beside(drawer) if open => room - drawer - GAP,
        _ => room,
    }
}

/// `content` with the drawer that is open. It goes around everything `Application::view` returns, also while no
/// drawer is open.
pub fn with<'a, M: Clone + 'static>(
    content: impl Into<Element<'a, M>>,
    drawer: Option<Drawer<'a, M>>,
    place: Place,
) -> Element<'a, M> {
    let (beside, over) = match (drawer, place) {
        (None, _) => (None, None),
        (Some(d), Place::Beside(w)) => (Some(panel(d, w, false)), None),
        (Some(d), Place::Over(w)) => (None, Some(panel(d, w, true))),
    };
    let content = container(content).width(Length::Fill).height(Length::Fill);
    let side = beside.unwrap_or_else(|| space::horizontal().width(Length::Shrink).into());
    let mut layers = stack![row::with_capacity(2).push(content).push(side)]
        .width(Length::Fill)
        .height(Length::Fill);
    if let Some(over) = over {
        layers = layers.push(
            container(opaque(over))
                .width(Length::Fill)
                .align_x(Alignment::End),
        );
    }
    layers.into()
}

fn panel<'a, M: Clone + 'static>(d: Drawer<'a, M>, width: f32, over: bool) -> Element<'a, M> {
    let sp = theme::spacing();
    let side = if width < WIDE { sp.space_s } else { sp.space_l };
    let title: Element<'a, M> = match d.title {
        Some(t) => text::title4(t).width(Length::Fill).into(),
        None => space::horizontal().into(),
    };
    let close = button::text(d.close)
        .trailing_icon(icon::from_name("go-next-symbolic"))
        .on_press(d.on_close);
    let head = row::with_capacity(2)
        .align_y(Alignment::Center)
        .padding([sp.space_m, side])
        .push(title)
        .push(close);
    let below = if d.footer.is_some() { 0 } else { sp.space_l };
    let body = scrollable(container(d.content).padding([0, side, below, side])).id(body());
    let body = column::with_capacity(3)
        .push(head)
        .push(body.height(Length::Fill))
        .push_maybe(d.footer.map(|f| container(f).padding([sp.space_xxs, side])));
    let drawer = layer_container(body)
        .layer(cosmic_theme::Layer::Primary)
        .class(theme::Container::ContextDrawer { transparent: !over })
        .width(Length::Fill)
        .height(Length::Fill);
    container(drawer)
        .width(Length::Fixed(if over { width } else { width + GAP }))
        .height(Length::Fill)
        .padding(Padding {
            left: if over { 0.0 } else { GAP },
            bottom: GAP,
            ..Padding::ZERO
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::named::screen::Screen;
    use cosmic::iced::{Event, Point, mouse};
    use cosmic::widget::{self, Id};

    #[test]
    fn the_drawer_is_beside_the_content_from_the_width_that_holds_both() {
        // 648 + 8 + 344 = 1000.
        assert_eq!(place(1000.0, 648.0), Place::Beside(344.0));
        assert!(matches!(place(999.0, 648.0), Place::Over(_)));
        // The content keeps its 648 until the drawer has its full 480: 648 + 8 + 480 = 1136.
        assert_eq!(place(1100.0, 648.0), Place::Beside(444.0));
        assert_eq!(place(1136.0, 648.0), Place::Beside(480.0));
        assert_eq!(place(2000.0, 648.0), Place::Beside(480.0));
        assert_eq!(place(712.0, 360.0), Place::Beside(344.0));
    }

    #[test]
    fn a_drawer_over_the_content_is_as_wide_as_libcosmics() {
        assert_eq!(place(900.0, 648.0), Place::Over(480.0));
        // 800 - 360 - 8.
        assert_eq!(place(800.0, 648.0), Place::Over(432.0));
        assert_eq!(place(460.0, 360.0), Place::Over(344.0));
        // Never wider than the window.
        assert_eq!(place(320.0, 360.0), Place::Over(320.0));
    }

    #[test]
    fn only_an_open_drawer_beside_the_content_takes_from_it() {
        assert_eq!(content_room(1100.0, 648.0, true), 648.0);
        assert_eq!(content_room(1500.0, 648.0, true), 1012.0);
        assert_eq!(content_room(1100.0, 648.0, false), 1100.0);
        assert_eq!(content_room(800.0, 648.0, true), 800.0);
    }

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        At(f32),
        Under,
        In,
        Close,
        Typed,
    }

    fn view(open: bool, place: Place, field: &Id) -> Element<'static, Msg> {
        let tall = space::vertical().width(Length::Fill).height(5000.0);
        let list = widget::scrollable(widget::mouse_area(tall).on_press(Msg::Under))
            .on_scroll(|v| Msg::At(v.absolute_offset().y))
            .width(Length::Fill)
            .height(Length::Fill);
        let content = widget::column::with_capacity(2)
            .push(
                widget::text_input("", "")
                    .id(field.clone())
                    .on_input(|_| Msg::Typed),
            )
            .push(list);
        let inner = widget::mouse_area(space::vertical().width(Length::Fill).height(600.0))
            .on_press(Msg::In);
        let open = open.then(|| drawer(inner, "Close", Msg::Close));
        with(content, open, place)
    }

    fn wheel() -> Event {
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Pixels { x: 0.0, y: -100.0 },
        })
    }

    fn press() -> Event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
    }

    #[test]
    fn the_content_keeps_its_scroll_place_and_the_keyboard() {
        for place in [Place::Beside(344.0), Place::Over(344.0)] {
            let field = Id::new("field");
            let mut screen = Screen::new(1000.0, 600.0);
            screen.show(view(false, place, &field), Some(&field));
            let mut offset = 0.0;
            for open in [false, true, true, false, true] {
                let focus = screen.show(view(open, place, &field), None);
                assert_eq!(focus, Some(field.clone()), "{place:?} {open}");
                offset += 100.0;
                let at = Some(Point::new(100.0, 300.0));
                let sent = screen.send(view(open, place, &field), wheel(), at);
                assert_eq!(sent, [Msg::At(offset)], "{place:?} {open}");
            }
        }
    }

    #[test]
    fn a_press_on_the_drawer_does_not_reach_what_is_under_it() {
        let field = Id::new("field");
        for place in [Place::Beside(344.0), Place::Over(344.0)] {
            let mut screen = Screen::new(1000.0, 600.0);
            let mut at = |open: bool, x: f32, y: f32| {
                screen.show(view(open, place, &field), None);
                screen.send(view(open, place, &field), press(), Some(Point::new(x, y)))
            };
            assert_eq!(at(true, 200.0, 300.0), [Msg::Under]);
            assert_eq!(at(true, 800.0, 300.0), [Msg::In], "{place:?}");
            // The drawer's own margin.
            assert_eq!(at(true, 660.0, 300.0), [], "{place:?}");
            assert_eq!(at(false, 800.0, 300.0), [Msg::Under]);
        }
    }

    #[test]
    fn the_button_at_the_top_right_closes_the_drawer() {
        let field = Id::new("field");
        for place in [Place::Beside(344.0), Place::Over(344.0)] {
            let mut screen = Screen::new(1000.0, 600.0);
            let at = Some(Point::new(950.0, 42.0));
            screen.show(view(true, place, &field), None);
            assert_eq!(screen.send(view(true, place, &field), press(), at), []);
            let up = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
            let sent = screen.send(view(true, place, &field), up, at);
            assert_eq!(sent, [Msg::Close], "{place:?}");
        }
    }
}
