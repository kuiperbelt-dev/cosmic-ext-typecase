//! Small motions: an arrow that turns, a check mark that draws itself, a row that folds away and a value that glides
//! to its new place.
//!
//! - Each widget asks for its own frames. A motion sends no message and needs no timer, so the app's `update` and
//!   `view` do not run for it, and at rest no frame is asked for.
//! - The moment a motion starts is the app's: it keeps an `Instant` when the thing happens and passes it in. A widget's
//!   own memory belongs to its place among its siblings, which another row can take.
//! - `follow_preference`, called once at the start of the app, makes the motions follow the desktop's wish for less
//!   motion: short ones are at their end at once, and `turning` stands still.
//! - An app that builds libcosmic with `a11y` turns on this crate's `a11y` too, or screen readers miss what is in a
//!   `fold`.

use cosmic::anim::smootherstep;
use cosmic::iced::advanced::widget::{Operation, Tree, tree};
use cosmic::iced::advanced::{
    Clipboard, Layout, Renderer as _, Shell, Widget, image, layout, mouse, overlay, renderer, svg,
};
use cosmic::iced::core::clipboard::DndDestinationRectangles;
use cosmic::iced::futures::StreamExt;
use cosmic::iced::widget::canvas::{self, LineCap, LineJoin, Path, Stroke};
use cosmic::iced::{Color, Event, Length, Point, Radians, Rectangle, Size, Vector, window};
use cosmic::widget::icon;
use cosmic::{Element, Renderer, Theme};
use std::cell::Cell;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// One turn of `turning`.
pub const TURN: Duration = Duration::from_millis(1400);
/// How long a check takes to draw itself.
pub const CHECK: Duration = Duration::from_millis(200);
/// How long a row takes to fold away or to open.
pub const FOLD: Duration = Duration::from_millis(180);
/// Between the frames of a motion that repeats.
const LOOP_FRAME: Duration = Duration::from_millis(33);

static STILL: AtomicBool = AtomicBool::new(false);

/// Whether less motion is asked for.
pub fn still() -> bool {
    STILL.load(Ordering::Relaxed)
}

/// How far a motion begun at `since` is, 0 to 1. Always 1 with less motion asked for.
pub fn part(since: Instant, takes: Duration, now: Instant) -> f32 {
    if still() {
        return 1.0;
    }
    (now.saturating_duration_since(since).as_secs_f32() / takes.as_secs_f32()).min(1.0)
}

/// Fast at first and slow at the end, for what arrives. What leaves uses `cosmic::anim::smootherstep`.
pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const REDUCED: (&str, &str) = ("org.freedesktop.appearance", "reduced-motion");
const ANIMATIONS: (&str, &str) = ("org.gnome.desktop.interface", "enable-animations");

/// Asks the settings portal whether less motion is wanted, and keeps listening. It returns at once: the asking is done
/// on a thread of its own. With no portal or no answer the motions stay on.
pub fn follow_preference() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // Without the thread the motions stay on, which is the answer without a portal too.
        let _ = std::thread::Builder::new()
            .name("motion-preference".into())
            .spawn(|| zruntime::block_on(watch()));
    });
}

async fn watch() -> zbus::Result<()> {
    let conn = zbus::Connection::session().await?;
    let portal = zbus::Proxy::new(&conn, PORTAL, PORTAL_PATH, SETTINGS).await?;
    // Listening starts before asking, so that a change between the two is not lost.
    let mut changes = portal.receive_signal("SettingChanged").await?;
    let mut wishes = Wishes::default();
    for setting in [REDUCED, ANIMATIONS] {
        // A desktop that does not have the setting answers with an error.
        if let Ok(reply) = portal.call_method("ReadOne", &setting).await
            && let Ok(value) = reply.body().deserialize::<zbus::OwnedVariant>()
        {
            wishes.take(setting, value);
        }
    }
    while let Some(signal) = changes.next().await {
        let body = signal.body();
        if let Ok((namespace, key, value)) =
            body.deserialize::<(String, String, zbus::OwnedVariant)>()
        {
            wishes.take((&namespace, &key), value);
        }
    }
    Ok(())
}

/// What the portal has said. Either setting is enough for less motion.
#[derive(Default)]
struct Wishes {
    reduced: bool,
    no_animations: bool,
}

impl Wishes {
    fn take(&mut self, setting: (&str, &str), value: zbus::OwnedVariant) {
        if setting == REDUCED {
            self.reduced = u32::try_from(value).is_ok_and(|v| v == 1);
        } else if setting == ANIMATIONS {
            self.no_animations = bool::try_from(value).is_ok_and(|on| !on);
        } else {
            return;
        }
        STILL.store(self.reduced || self.no_animations, Ordering::Relaxed);
    }
}

/// `icon` turning clockwise while `on`, as the sign that work goes on. For round arrows only; other work has
/// libcosmic's spinner. Off, or with less motion asked for, it stands upright. It has the inherited icon color.
pub fn turning<'a, M: 'a>(icon: icon::Handle, size: u16, on: bool) -> Element<'a, M> {
    Element::new(Turning {
        icon,
        size: f32::from(size),
        on,
    })
}

struct Turning {
    icon: icon::Handle,
    size: f32,
    on: bool,
}

/// When this turning began, and the time of the frame being drawn.
#[derive(Default)]
struct Turn(Option<(Instant, Instant)>);

impl<M> Widget<M, Theme, Renderer> for Turning {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Turn>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Turn::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size), Length::Fixed(self.size))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size, self.size)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let turn = tree.state.downcast_mut::<Turn>();
            if self.on && !still() {
                let began = turn.0.map_or(*now, |(began, _)| began);
                turn.0 = Some((began, *now));
                shell.request_redraw_at(*now + LOOP_FRAME);
            } else {
                turn.0 = None;
            }
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let turns = match tree.state.downcast_ref::<Turn>().0 {
            Some((began, now)) if self.on && !still() => {
                (now.saturating_duration_since(began).as_secs_f64() / TURN.as_secs_f64()).fract()
            }
            _ => 0.0,
        };
        let angle = Radians(turns as f32 * std::f32::consts::TAU);
        let bounds = layout.bounds();
        let handle = self.icon.clone().refreshed();
        match handle.data {
            icon::Data::Svg(data) => {
                let mut picture = svg::Svg::new(data).rotation(angle);
                if handle.symbolic {
                    picture = picture.color(style.icon_color).opacity(style.icon_color.a);
                }
                svg::Renderer::draw_svg(renderer, picture, bounds, bounds);
            }
            icon::Data::Image(data) => {
                let picture = image::Image::new(data).rotation(angle);
                image::Renderer::draw_image(renderer, picture, bounds, bounds);
            }
        }
    }
}

/// Whether a `check` is done, and since when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Done {
    /// Done a while ago: the picture is at rest.
    Long,
    /// Done at this moment: it draws itself from then on.
    Now(Instant),
}

/// The colors and the ring of a `check`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CheckLook {
    /// The ring of what is not done.
    pub ring: Color,
    /// The disk of what is done.
    pub fill: Color,
    /// The check mark on the disk.
    pub mark: Color,
    pub ring_width: f32,
}

/// The disk is at its full size after this much of `CHECK`.
const FILLED: f32 = 90.0 / 200.0;
/// The mark starts to draw itself after this much of `CHECK`.
const MARK_FROM: f32 = 70.0 / 200.0;
/// The mark in a square of side 1, from its short end.
const MARK: [(f32, f32); 3] = [(0.28, 0.52), (0.44, 0.67), (0.73, 0.35)];
const MARK_WIDTH: f32 = 0.1;

/// A ring, `size` across, which fills and gets a check mark when done. `None` is the empty ring, and unchecking is
/// immediate. It is only the picture: the button around it, its name and its keys are the app's.
pub fn check<'a, M: 'a>(size: f32, look: CheckLook, done: Option<Done>) -> Element<'a, M> {
    canvas::Canvas::new(Check { look, done })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

struct Check {
    look: CheckLook,
    done: Option<Done>,
}

#[derive(Default)]
struct Checking {
    /// The time of the frame being drawn.
    now: Option<Instant>,
    cache: canvas::Cache<Renderer>,
    /// What the cache holds.
    drawn: Cell<Option<(Option<f32>, CheckLook)>>,
}

impl<M> canvas::Program<M, Theme, Renderer> for Check {
    type State = Checking;

    fn update(
        &self,
        state: &mut Checking,
        event: &Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        if let Event::Window(window::Event::RedrawRequested(now)) = event
            && let Some(Done::Now(since)) = self.done
        {
            state.now = Some(*now);
            if part(since, CHECK, *now) < 1.0 {
                return Some(canvas::Action::request_redraw());
            }
        }
        None
    }

    fn draw(
        &self,
        state: &Checking,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry<Renderer>> {
        let done = self.done.map(|done| match done {
            Done::Long => 1.0,
            Done::Now(since) => part(since, CHECK, state.now.unwrap_or(since)),
        });
        let key = Some((done, self.look));
        if state.drawn.replace(key) != key {
            state.cache.clear();
        }
        let look = self.look;
        vec![state.cache.draw(renderer, bounds.size(), |frame| {
            let side = frame.width().min(frame.height());
            let center = frame.center();
            if done.is_none_or(|done| done < FILLED) {
                let ring = Path::circle(center, (side - look.ring_width) / 2.0);
                let stroke = Stroke::default()
                    .with_color(look.ring)
                    .with_width(look.ring_width);
                frame.stroke(&ring, stroke);
            }
            let Some(done) = done else { return };
            let radius = side / 2.0 * ease_out(done / FILLED);
            if radius > 0.0 {
                frame.fill(&Path::circle(center, radius), look.fill);
            }
            let drawn = ease_out((done - MARK_FROM) / (1.0 - MARK_FROM));
            if drawn > 0.0 {
                let origin = Point::new(center.x - side / 2.0, center.y - side / 2.0);
                let [a, b, c] = MARK.map(|(x, y)| origin + Vector::new(x * side, y * side));
                let stroke = Stroke {
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                        .with_color(look.mark)
                        .with_width(MARK_WIDTH * side)
                };
                frame.stroke(&mark(a, b, c, drawn), stroke);
            }
        })]
    }
}

/// The share `drawn` of the line from `a` over `b` to `c`, by its length.
fn mark(a: Point, b: Point, c: Point, drawn: f32) -> Path {
    let (short, long) = (a.distance(b), b.distance(c));
    let length = drawn * (short + long);
    let between = |from: Point, to: Point, share: f32| from + (to - from) * share;
    Path::new(|path| {
        path.move_to(a);
        if length < short {
            path.line_to(between(a, b, length / short));
        } else {
            path.line_to(b);
            path.line_to(between(b, c, ((length - short) / long).min(1.0)));
        }
    })
}

/// How a `fold` stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fold {
    /// The row is there.
    Open,
    /// It has been opening since then.
    Opening(Instant),
    /// It has been folding away since then. It takes no clicks and no keys.
    Closing(Instant),
}

impl Fold {
    /// The share of the row's height that shows at `now`.
    fn share(self, now: Instant) -> f32 {
        match self {
            Fold::Open => 1.0,
            Fold::Opening(since) => smootherstep(part(since, FOLD, now)),
            Fold::Closing(since) => 1.0 - smootherstep(part(since, FOLD, now)),
        }
    }

    fn moves_at(self, now: Instant) -> bool {
        match self {
            Fold::Open => false,
            Fold::Opening(since) | Fold::Closing(since) => part(since, FOLD, now) < 1.0,
        }
    }
}

/// `row`, folding away or opening. The row is cut off at its bottom edge, not squeezed. `Open` passes everything
/// through, so every row can stand in one of these all the time.
///
/// The app ends a fold: it marks the row `Closing` and takes it out with a task after `FOLD`. Until then the row is
/// 0 high. `Open` brings it back at once. Do the change itself, saving or deleting, before the fold.
///
/// A column's spacing stays around a row that is 0 high, so rows that fold carry their spacing inside.
pub fn fold<'a, M: 'a>(row: impl Into<Element<'a, M>>, state: Fold) -> Element<'a, M> {
    Element::new(Folding {
        row: row.into(),
        fold: state,
    })
}

struct Folding<'a, M> {
    row: Element<'a, M>,
    fold: Fold,
}

/// The share of the height that is shown, and the `Fold` it was worked out for. It changes with a new `Fold` and with
/// a frame.
struct Shown {
    fold: Fold,
    share: f32,
}

impl<M> Folding<'_, M> {
    fn closing(&self) -> bool {
        matches!(self.fold, Fold::Closing(_))
    }

    /// The row's own place, which can be taller than what shows of it.
    fn inner(layout: Layout<'_>) -> Layout<'_> {
        layout.child(0).with_virtual_offset(layout.virtual_offset())
    }

    /// The pointer as the row may see it: not at all while it folds away, and only over the part that shows.
    fn pointer(&self, layout: Layout<'_>, cursor: mouse::Cursor) -> mouse::Cursor {
        let whole = layout.bounds().height >= Self::inner(layout).bounds().height;
        if self.closing() || (!whole && !cursor.is_over(layout.bounds())) {
            mouse::Cursor::Unavailable
        } else {
            cursor
        }
    }
}

impl<M> Widget<M, Theme, Renderer> for Folding<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shown>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shown {
            fold: Fold::Open,
            share: 1.0,
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.row)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.row));
    }

    fn size(&self) -> Size<Length> {
        let row = self.row.as_widget().size();
        match self.fold {
            Fold::Open => row,
            _ => Size::new(row.width, Length::Shrink),
        }
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let shown = tree.state.downcast_mut::<Shown>();
        if shown.fold != self.fold {
            shown.fold = self.fold;
            shown.share = self.fold.share(Instant::now());
        }
        let share = shown.share;
        let row = self
            .row
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let size = row.size();
        let height = if share < 1.0 {
            (size.height * share).round()
        } else {
            size.height
        };
        layout::Node::with_children(Size::new(size.width, height), vec![row])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.row.as_widget_mut().operate(
            &mut tree.children[0],
            Self::inner(layout),
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let shown = tree.state.downcast_mut::<Shown>();
            let share = self.fold.share(*now);
            if share != shown.share {
                shown.share = share;
                shell.invalidate_layout();
            }
            if self.fold.moves_at(*now) {
                shell.request_redraw();
            }
        }
        // A row that folds away hears only from the window, so that motions inside it go on.
        if self.closing() && !matches!(event, Event::Window(_)) {
            return;
        }
        let cursor = self.pointer(layout, cursor);
        self.row.as_widget_mut().update(
            &mut tree.children[0],
            event,
            Self::inner(layout),
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        if self.closing() {
            return mouse::Interaction::None;
        }
        self.row.as_widget().mouse_interaction(
            &tree.children[0],
            Self::inner(layout),
            self.pointer(layout, cursor),
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let row = &self.row;
        let tree = &tree.children[0];
        let inner = Self::inner(layout);
        let cursor = self.pointer(layout, cursor);
        if layout.bounds().height >= inner.bounds().height {
            row.as_widget()
                .draw(tree, renderer, theme, style, inner, cursor, viewport);
        } else if let Some(seen) = layout.bounds().intersection(viewport)
            && seen.height >= 1.0
        {
            renderer.with_layer(seen, |renderer| {
                row.as_widget()
                    .draw(tree, renderer, theme, style, inner, cursor, &seen);
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        if self.closing() {
            return None;
        }
        self.row.as_widget_mut().overlay(
            &mut tree.children[0],
            Self::inner(layout),
            renderer,
            viewport,
            translation,
        )
    }

    fn drag_destinations(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        rectangles: &mut DndDestinationRectangles,
    ) {
        if !self.closing() {
            self.row.as_widget().drag_destinations(
                &tree.children[0],
                Self::inner(layout),
                renderer,
                rectangles,
            );
        }
    }

    #[cfg(feature = "a11y")]
    fn a11y_nodes(
        &self,
        layout: Layout<'_>,
        tree: &Tree,
        cursor: mouse::Cursor,
    ) -> iced_accessibility::A11yTree {
        if self.closing() {
            return iced_accessibility::A11yTree::default();
        }
        self.row
            .as_widget()
            .a11y_nodes(Self::inner(layout), &tree.children[0], cursor)
    }
}

/// A value on its way to where it belongs, for an app's own drawings: it covers the same share of what is left in
/// every stretch of time, so it never overshoots. For a progress bar use `widget::determinate_linear`, which does
/// this itself.
///
/// It belongs in a widget's state, moved once for every frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    at: Option<f32>,
    last: Option<Instant>,
}

/// The longest stretch one step counts, so that a late frame does not jump.
const STEP: f32 = 1.0 / 60.0;
/// Closer than this to its target, a `Glide` is there.
const THERE: f32 = 0.001;

impl Glide {
    /// Moves toward `target`, about `lag` behind it, up to `now`. True: ask for another frame. The first target is
    /// taken without motion, as is every target with less motion asked for.
    pub fn toward(&mut self, target: f32, lag: Duration, now: Instant) -> bool {
        let last = self.last.replace(now);
        let Some(at) = self.at.filter(|_| !still() && !lag.is_zero()) else {
            self.at = Some(target);
            return false;
        };
        let step = last.map_or(STEP, |last| {
            now.saturating_duration_since(last).as_secs_f32().min(STEP)
        });
        let next = at + (target - at) * (1.0 - (-step / lag.as_secs_f32()).exp());
        let there = (target - next).abs() < THERE;
        self.at = Some(if there { target } else { next });
        !there
    }

    /// Where the value is now. 0 before the first target.
    pub fn at(&self) -> f32 {
        self.at.unwrap_or(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::named::screen::Screen;
    use cosmic::iced::window::RedrawRequest;
    use cosmic::widget;

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Row,
        Below,
    }

    fn list(state: Fold) -> Element<'static, Msg> {
        let button = |msg| {
            widget::mouse_area(widget::space::horizontal().width(200.0).height(40.0)).on_press(msg)
        };
        widget::column::with_capacity(2)
            .push(fold(button(Msg::Row), state))
            .push(button(Msg::Below))
            .into()
    }

    fn click(screen: &mut Screen, state: Fold, y: f32) -> Vec<Msg> {
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        screen.send(list(state), press, Some(Point::new(100.0, y)))
    }

    #[test]
    fn a_row_that_folds_away_takes_no_click_and_ends_at_no_height() {
        let mut screen = Screen::new(400.0, 300.0);
        screen.frame(list(Fold::Open), Instant::now());
        assert_eq!(click(&mut screen, Fold::Open, 5.0), [Msg::Row]);

        let since = Instant::now();
        screen.frame(list(Fold::Closing(since)), since + FOLD / 2);
        assert_eq!(click(&mut screen, Fold::Closing(since), 5.0), []);

        screen.frame(list(Fold::Closing(since)), since + FOLD);
        // What was below the row is where the row was.
        assert_eq!(click(&mut screen, Fold::Closing(since), 5.0), [Msg::Below]);
    }

    #[test]
    fn a_short_motion_asks_for_no_frame_once_it_is_over() {
        let look = CheckLook {
            ring: Color::WHITE,
            fill: Color::WHITE,
            mark: Color::BLACK,
            ring_width: 2.0,
        };
        let since = Instant::now();
        let motions: [(Duration, &dyn Fn() -> Element<'static, ()>); 3] = [
            (CHECK, &|| check(20.0, look, Some(Done::Now(since)))),
            (FOLD, &|| {
                fold(widget::space::vertical().height(40.0), Fold::Opening(since))
            }),
            (FOLD, &|| {
                fold(widget::space::vertical().height(40.0), Fold::Closing(since))
            }),
        ];
        for (takes, view) in motions {
            let mut screen = Screen::new(400.0, 300.0);
            let during = screen.frame(view(), since + takes / 2);
            assert_eq!(during, RedrawRequest::NextFrame);
            assert_eq!(screen.frame(view(), since + takes), RedrawRequest::Wait);
        }

        let lag = Duration::from_millis(30);
        let mut glide = Glide::default();
        assert!(!glide.toward(0.0, lag, since));
        let mut frames = 1;
        while glide.toward(1.0, lag, since + frames * LOOP_FRAME) {
            frames += 1;
            assert!(frames < 100);
        }
        assert_eq!(glide.at(), 1.0);
    }
}
