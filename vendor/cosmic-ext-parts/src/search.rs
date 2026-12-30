//! The search box in the middle of the header, and its narrow form: a magnifier in the header that opens the box over
//! the content, as wide as the window.

use cosmic::Element;
use cosmic::iced::Length;
use cosmic::widget::{self, button, icon, text};

use crate::named::alone;

/// Where the search is in a window of some width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Form {
    /// The box, this wide, in the middle of the header.
    Header(f32),
    /// The magnifier in the header.
    Button,
    /// The box as the first line of the content, and no magnifier.
    Line,
}

/// The form in a window `width` wide. `open`: the box was asked for, or has text in it.
pub fn form(width: f32, open: bool) -> Form {
    if width >= 960.0 {
        Form::Header(320.0)
    } else if width >= 648.0 {
        Form::Header(260.0)
    } else if open {
        Form::Line
    } else {
        Form::Button
    }
}

/// The box. `hint` says what is searched. `on_clear` is the cross at its end: it clears the text, and closes the
/// box of a narrow window when there is none.
pub fn field<'a, M: Clone + 'static>(
    form: Form,
    id: widget::Id,
    hint: String,
    query: &'a str,
    on_input: impl Fn(String) -> M + 'a,
    on_clear: M,
) -> Element<'a, M> {
    let width = match form {
        Form::Header(w) => Length::Fixed(w),
        Form::Button | Form::Line => Length::Fill,
    };
    let field = widget::search_input(hint, query)
        .id(id)
        .on_input(on_input)
        .width(width);
    alone(if query.is_empty() && form != Form::Line {
        field
    } else {
        field.on_clear(on_clear)
    })
}

/// The magnifier. `tip` names it and its key.
pub fn magnifier<'a, M: Clone + 'static>(tip: String, on_press: M) -> Element<'a, M> {
    // The header is 32 px high inside at every density: more padding than 8 cuts the icon.
    let padding = cosmic::theme::spacing().space_xxs.min(8);
    widget::tooltip(
        button::icon(icon::from_name("system-search-symbolic").size(16))
            .padding(padding)
            .on_press(on_press),
        text::body(tip),
        widget::tooltip::Position::Bottom,
    )
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_is_in_the_header_where_the_header_has_room() {
        assert_eq!(form(1100.0, false), Form::Header(320.0));
        assert_eq!(form(960.0, true), Form::Header(320.0));
        assert_eq!(form(959.0, true), Form::Header(260.0));
        assert_eq!(form(648.0, false), Form::Header(260.0));
    }

    #[test]
    fn a_narrow_window_has_a_magnifier_until_the_box_is_open() {
        assert_eq!(form(647.0, false), Form::Button);
        assert_eq!(form(647.0, true), Form::Line);
        assert_eq!(form(460.0, false), Form::Button);
        assert_eq!(form(360.0, true), Form::Line);
    }
}
