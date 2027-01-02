//! The widget a drag out of the window begins in.

use cosmic::Element;
use cosmic::iced::advanced::text::{Ellipsize, EllipsizeHeightLimit};
use cosmic::iced::clipboard::dnd::DndAction;
use cosmic::iced::core::clipboard::{DndSource, IconSurface, start_dnd};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::core::widget::{Operation, Tree, tree};
use cosmic::iced::core::{Clipboard, Shell, layout, mouse, overlay, renderer};
use cosmic::iced::{Event, Length, Point, Rectangle, Size, Vector, window};
use cosmic::widget::{Widget, container, row, text};
use cosmic::{iced::core::Layout, theme};

use super::Load;

/// A press that moves this far is a drag.
const THRESHOLD: f32 = 8.0;
/// The width of what hangs on the pointer.
const WIDTH: f32 = 240.0;

/// `content`, and what is dragged out of it. `window` is the window it is in.
///
/// `load` is asked when a drag starts, never while the window is drawn; with `None` nothing is dragged. The drag
/// starts where the pointer leaves the window, which leaves drags inside the window to the app, as for a list that
/// is sorted by dragging. [`Source::at_once`] starts it as soon as a press on the content moves.
///
/// A drag out is a copy: nothing is ever to be removed because of one.
pub fn source<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    window: Option<window::Id>,
    load: impl Fn() -> Option<Load> + 'a,
) -> Source<'a, Message> {
    Source {
        content: content.into(),
        window,
        load: Box::new(load),
        at_once: false,
        on_begin: None,
        on_start: None,
        on_end: None,
    }
}

pub struct Source<'a, Message> {
    content: Element<'a, Message>,
    window: Option<window::Id>,
    load: Box<dyn Fn() -> Option<Load> + 'a>,
    at_once: bool,
    on_begin: Option<Message>,
    on_start: Option<Message>,
    on_end: Option<Message>,
}

impl<Message> Source<'_, Message> {
    /// The drag starts when a press on the content moves.
    pub fn at_once(mut self) -> Self {
        self.at_once = true;
        self
    }

    /// [`Source::at_once`] for an app whose load takes time to make: `message` says that a press has moved, and the
    /// drag starts at the first event after which `load` has it.
    pub fn on_begin(mut self, message: Message) -> Self {
        self.on_begin = Some(message);
        self.at_once()
    }

    /// Sent when the thing is on the pointer. The window hears no more of that press.
    pub fn on_start(mut self, message: Message) -> Self {
        self.on_start = Some(message);
        self
    }

    /// Sent when the button goes up after a press on the content that became no drag.
    pub fn on_end(mut self, message: Message) -> Self {
        self.on_end = Some(message);
        self
    }
}

#[derive(Default)]
struct Press {
    at: Option<Point>,
    moved: bool,
    /// The drag has started. The toolkit may hand over more moves of the same press before the app has heard of it.
    gone: bool,
}

fn on_the_pointer(title: String) -> Element<'static, ()> {
    let label = text::body(title)
        .wrapping(Wrapping::None)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
        .width(Length::Fill);
    // A row keeps no state, which the state given with the icon has to match.
    row![
        container(label)
            .padding(theme::spacing().space_xs)
            .width(Length::Fixed(WIDTH))
            .class(cosmic::style::Container::Tooltip)
    ]
    .into()
}

impl<Message: Clone + 'static> Widget<Message, cosmic::Theme, cosmic::Renderer>
    for Source<'_, Message>
{
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Press>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Press::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        content.layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        operation: &mut dyn Operation,
    ) {
        let content = self.content.as_widget_mut();
        content.operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let press = tree.state.downcast_mut::<Press>();
        let released = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        );
        // A press let go before the drag could start is a click.
        let start = if press.gone || released {
            false
        } else if self.at_once {
            press.moved
        } else {
            matches!(event, Event::Mouse(mouse::Event::CursorMoved { position })
                if !viewport.contains(*position))
        };
        let load = if start { (self.load)() } else { None };
        // The window hears nothing of the release once another program may get the thing: what was pressed is let go
        // here, with the pointer nowhere, so that it does not count as a click.
        let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let (passed, passed_cursor) = match load {
            Some(_) => (&release, mouse::Cursor::Unavailable),
            None => (event, cursor),
        };
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            passed,
            layout,
            passed_cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if let Some((load, window)) = load.zip(self.window) {
            *press = Press {
                gone: true,
                ..Press::default()
            };
            if let Some(message) = self.on_start.clone() {
                shell.publish(message);
            }
            start_dnd(
                clipboard,
                false,
                Some(DndSource::Surface(window)),
                Some(IconSurface::new(
                    on_the_pointer(load.title.clone()),
                    tree::State::None,
                    Vector::new(12.0, 8.0),
                )),
                Box::new(load),
                DndAction::Copy,
            );
            return;
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                *press = Press {
                    at: cursor.position_over(layout.bounds()),
                    ..Press::default()
                };
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if press.at.is_some()
                    && let Some(message) = self.on_end.clone()
                {
                    shell.publish(message);
                }
                *press = Press::default();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if self.at_once => {
                // The cursor, not the event: inside a page that scrolls the two are apart.
                if let Some((at, now)) = press.at.zip(cursor.position())
                    && !press.moved
                    && at.distance(now) > THRESHOLD
                {
                    press.moved = true;
                    match self.on_begin.clone() {
                        Some(message) => shell.publish(message),
                        // Nothing to wait for: the next event starts the drag.
                        None => shell.request_redraw(),
                    }
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &cosmic::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut cosmic::Renderer,
        theme: &cosmic::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, cosmic::Theme, cosmic::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }

    fn drag_destinations(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        renderer: &cosmic::Renderer,
        places: &mut cosmic::iced::core::clipboard::DndDestinationRectangles,
    ) {
        self.content
            .as_widget()
            .drag_destinations(&tree.children[0], layout, renderer, places);
    }

    #[cfg(feature = "a11y")]
    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        tree: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        let content = self.content.as_widget();
        content.a11y_nodes(layout, &tree.children[0], cursor)
    }
}

impl<'a, Message: Clone + 'static> From<Source<'a, Message>> for Element<'a, Message> {
    fn from(source: Source<'a, Message>) -> Self {
        Element::new(source)
    }
}
