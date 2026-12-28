//! The row at the top of a list: the list's title, and the gray button that adds to the list.

use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{button, icon, row, text};
use cosmic::{Element, theme};

const ICON: u16 = 16;

/// The title, ellipsized, with `end` at the right in all its width. The row is as tall as a button whether or not
/// it has one, so the list below never moves.
pub fn view<'a, M: 'a>(title: impl Into<String>, end: Option<Element<'a, M>>) -> Element<'a, M> {
    let sp = theme::spacing();
    let title = text::title4(title.into())
        .width(Length::Fill)
        .wrapping(Wrapping::None)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
    row::with_capacity(2)
        .spacing(sp.space_xs)
        .align_y(Alignment::Center)
        .height(Length::Fixed(f32::from(sp.space_l)))
        .push(title)
        .push_maybe(end)
        .into()
}

/// The gray button with a plus. Without a message it is off.
pub fn new_button<'a, M: Clone + 'static>(
    label: impl Into<String>,
    on_press: Option<M>,
) -> Element<'a, M> {
    button::standard(label.into())
        .leading_icon(icon::from_name("list-add-symbolic").size(ICON))
        .on_press_maybe(on_press)
        .into()
}
