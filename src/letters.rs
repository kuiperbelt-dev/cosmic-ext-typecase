//! A sample's picture at its true size. What does not fit fades out at the edge: the toolkit's own image widget would
//! shrink it, and its crop is not followed by the software renderer.

use cosmic::iced::core::widget::Tree;
use cosmic::iced::core::{
    Layout, Rectangle, Renderer as _, Size, Widget, border, image, layout, mouse, renderer,
};
use cosmic::iced::gradient::Linear;
use cosmic::iced::{Background, Color, Degrees, Length, Point};
use cosmic::widget::image::Handle;
use cosmic::{Element, Renderer, Theme};

pub struct Letters {
    handle: Handle,
    /// In logical pixels.
    size: Size,
    scale: f32,
    /// The color behind the picture, which a cut end fades into.
    back: Option<Color>,
}

/// How long the fading end is.
const FADE: f32 = 40.0;

impl Letters {
    /// `width` and `height` of the picture, and the real pixels in a logical one.
    pub fn new(handle: Handle, width: u32, height: u32, scale: f32) -> Letters {
        Letters {
            handle,
            size: Size::new(width as f32 / scale, height as f32 / scale),
            scale,
            back: None,
        }
    }

    pub fn on(mut self, back: Color) -> Letters {
        self.back = Some(back);
        self
    }
}

impl<M> Widget<M, Theme, Renderer> for Letters {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Shrink, Length::Shrink, self.size))
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(shown) = bounds.intersection(viewport) else {
            return;
        };
        // On whole real pixels, or the letters are smeared over two.
        let whole = |v: f32| (v * self.scale).round() / self.scale;
        let place = Rectangle::new(Point::new(whole(bounds.x), whole(bounds.y)), self.size);
        let draw = |renderer: &mut Renderer| {
            image::Renderer::draw_image(
                renderer,
                image::Image {
                    handle: self.handle.clone(),
                    filter_method: image::FilterMethod::Linear,
                    rotation: cosmic::iced::Radians(0.0),
                    border_radius: border::Radius::default(),
                    opacity: 1.0,
                    snap: true,
                },
                place,
                place,
            );
        };
        if bounds.width + 1.0 < self.size.width {
            renderer.with_layer(shown, draw);
            if let Some(back) = self.back {
                let wide = FADE.min(bounds.width);
                let end = Rectangle {
                    x: bounds.x + bounds.width - wide,
                    width: wide,
                    ..bounds
                };
                let fade = Linear::new(Degrees(90.0))
                    .add_stop(0.0, Color { a: 0.0, ..back })
                    .add_stop(1.0, back);
                // A layer of its own: in one layer pictures lie over everything else.
                renderer.with_layer(shown, |r| {
                    r.fill_quad(
                        renderer::Quad {
                            bounds: end,
                            ..renderer::Quad::default()
                        },
                        Background::Gradient(fade.into()),
                    );
                });
            }
        } else {
            draw(renderer);
        }
    }
}

impl<'a, M: 'a> From<Letters> for Element<'a, M> {
    fn from(l: Letters) -> Element<'a, M> {
        Element::new(l)
    }
}
