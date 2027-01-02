//! The area itself: it registers as a drop target, draws the outline and reads what arrives.

use cosmic::Element;
use cosmic::iced::clipboard::dnd::{
    self, DndAction, DndDestinationRectangle, DndEvent, OfferEvent,
};
use cosmic::iced::core::clipboard::DndDestinationRectangles;
use cosmic::iced::core::layout::{self, Layout};
use cosmic::iced::core::renderer::{self, Quad, Renderer as _};
use cosmic::iced::core::widget::{Operation, Tree, tree};
use cosmic::iced::core::{Clipboard, Shell, overlay};
use cosmic::iced::id::Internal;
use cosmic::iced::{Border, Color, Event, Length, Point, Rectangle, Size, Vector, mouse};
use cosmic::widget::{Id, Widget};

use super::{Given, Wants};

/// The outline's width.
const OUTLINE: f32 = 2.0;

pub(super) struct Area<'a, Message> {
    id: Id,
    content: Element<'a, Message>,
    wants: Wants,
    given: Box<dyn Fn(Given, Point) -> Message>,
}

impl<'a, Message> Area<'a, Message> {
    pub(super) fn new(
        content: Element<'a, Message>,
        wants: Wants,
        given: Box<dyn Fn(Given, Point) -> Message>,
    ) -> Self {
        Self {
            id: Id::unique(),
            content,
            wants,
            given,
        }
    }

    /// The number the drop events name this area by. The tree keeps the id from one view to the next.
    fn number(&self) -> u128 {
        match &self.id.0 {
            Internal::Unique(n) | Internal::Custom(n, _) => u128::from(*n),
            Internal::Set(_) => 0,
        }
    }

    fn push_place(&self, layout: Layout<'_>, places: &mut DndDestinationRectangles) {
        let formats = self.wants.formats();
        // A place that names no format would take all of them.
        if formats.is_empty() {
            return;
        }
        let bounds = layout.bounds();
        places.push(DndDestinationRectangle {
            id: self.number(),
            rectangle: dnd::Rectangle {
                x: f64::from(bounds.x),
                y: f64::from(bounds.y),
                width: f64::from(bounds.width),
                height: f64::from(bounds.height),
            },
            mime_types: formats,
            actions: DndAction::Copy,
            preferred: DndAction::Copy,
        });
    }
}

#[derive(Default)]
struct State {
    /// Something this area can take is over it.
    over: bool,
    at: Point,
}

impl<Message: 'static> Widget<Message, cosmic::Theme, cosmic::Renderer> for Area<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn id(&self) -> Option<Id> {
        Some(self.id.clone())
    }

    fn set_id(&mut self, id: Id) {
        self.id = id;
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
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        let Event::Dnd(DndEvent::Offer(id, offer)) = event else {
            return;
        };
        // Also when the content has captured it: every text field captures `Leave`.
        let state = tree.state.downcast_mut::<State>();
        let mine = *id == Some(self.number());
        let was = state.over;
        match offer {
            OfferEvent::Leave => state.over = false,
            _ if !mine => return,
            OfferEvent::Enter { x, y, .. } | OfferEvent::Motion { x, y } => {
                state.over = true;
                state.at = Point::new(*x as f32, *y as f32);
            }
            OfferEvent::LeaveDestination | OfferEvent::Drop => state.over = false,
            OfferEvent::Data { data, mime_type } => {
                let what = self.wants.read(mime_type, data.clone());
                shell.publish((self.given)(what, state.at));
            }
            OfferEvent::SelectedAction(_) => {}
        }
        if was != state.over {
            shell.request_redraw();
        }
        // Leaving is heard by every area; the rest is for this one alone.
        if mine && !matches!(offer, OfferEvent::LeaveDestination) {
            shell.capture_event();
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
        if !tree.state.downcast_ref::<State>().over {
            return;
        }
        let Some(bounds) = layout.bounds().intersection(viewport) else {
            return;
        };
        let cosmic = theme.cosmic();
        // A layer of its own, over the pictures in the content.
        renderer.with_layer(bounds, |renderer| {
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: Border {
                        color: cosmic.accent_color().into(),
                        width: OUTLINE,
                        radius: cosmic.corner_radii.radius_s.into(),
                    },
                    ..Quad::default()
                },
                Color::TRANSPARENT,
            );
        });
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
        places: &mut DndDestinationRectangles,
    ) {
        let mut inside = DndDestinationRectangles::new();
        self.content.as_widget().drag_destinations(
            &tree.children[0],
            layout,
            renderer,
            &mut inside,
        );
        // The place pushed last is asked first. Areas in the content come before this one; a place that would rather
        // move, as a text field would, comes after it, since a move may remove the original.
        let mut inside = inside.into_rectangles();
        inside.reverse();
        let (mut moving, mut copying): (Vec<_>, Vec<_>) = inside
            .into_iter()
            .partition(|place| place.preferred == DndAction::Move);
        places.append(&mut moving);
        self.push_place(layout, places);
        places.append(&mut copying);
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
