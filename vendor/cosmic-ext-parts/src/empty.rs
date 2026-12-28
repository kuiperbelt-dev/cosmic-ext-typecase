//! The page shown where there is nothing to show: icon, title, at most one line, one accent button and one gray.

use cosmic::iced::{Alignment, Length};
use cosmic::widget::{JustifyContent, button, column, container, flex_row, icon, text};
use cosmic::{Element, theme};

/// As large as COSMIC Files' icon in an empty folder.
const ICON: u16 = 64;
const MAX_W: f32 = 400.0;

pub struct Page<M> {
    icon: &'static str,
    title: String,
    line: Option<String>,
    buttons: Vec<(String, M)>,
}

/// A page with the system icon `icon`. An empty title leaves the icon alone, for a wait too short to speak of.
pub fn page<M: Clone + 'static>(icon: &'static str, title: impl Into<String>) -> Page<M> {
    Page {
        icon,
        title: title.into(),
        line: None,
        buttons: Vec::new(),
    }
}

impl<M: Clone + 'static> Page<M> {
    pub fn line(mut self, line: impl Into<String>) -> Self {
        self.line = Some(line.into());
        self
    }

    /// The buttons, as label and message: the first in the accent color, the second gray. There are no more than two.
    pub fn buttons(mut self, buttons: impl IntoIterator<Item = (String, M)>) -> Self {
        self.buttons = buttons.into_iter().take(2).collect();
        self
    }

    /// The page in the middle of all the room there is.
    pub fn view<'a>(self) -> Element<'a, M> {
        let sp = theme::spacing();
        let mut buttons: Vec<Element<'a, M>> = Vec::with_capacity(2);
        for (i, (label, m)) in self.buttons.into_iter().enumerate() {
            buttons.push(match i {
                0 => button::suggested(label).on_press(m).into(),
                _ => button::standard(label).on_press(m).into(),
            });
        }
        let centered = |t: cosmic::widget::Text<'a, cosmic::Theme>| t.align_x(Alignment::Center);
        let body = column::with_capacity(4)
            .spacing(sp.space_s)
            .align_x(Alignment::Center)
            .max_width(MAX_W)
            .push(icon::from_name(self.icon).size(ICON))
            .push_maybe((!self.title.is_empty()).then(|| centered(text::title4(self.title))))
            .push_maybe(self.line.map(|l| centered(text::body(l))))
            .push_maybe((!buttons.is_empty()).then(|| {
                // The row centers its buttons in all the width there is, but calls itself only as wide as up to the
                // last one: centered by the column as well, they would stand too far right.
                container(
                    flex_row(buttons)
                        .spacing(sp.space_xs)
                        .justify_content(JustifyContent::CENTER),
                )
                .width(Length::Fill)
            }));
        container(body)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .padding(sp.space_s)
            .into()
    }
}
