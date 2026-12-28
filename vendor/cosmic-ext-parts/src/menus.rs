//! The menu bar's popups: each opens when asked for, and Escape or a click elsewhere leaves the bar ready for the next.
//!
//! - Opening a menu can take two surface actions: close the popup that has its id, then open the new one with the same
//!   id. Every `Task` runs on its own on a pool of threads, so one task for each action lets the second overtake the
//!   first, and the menu closes before it shows. Here all of them go through one queue that one task reads.
//! - The bar does not notice when the compositor closes its menu, and then takes the next click for the one that closes
//!   it. Its state belongs to its widget id, so a menu closed from outside gives the bar its other id, and with it a
//!   fresh state.
//! - A menu takes Escape itself when it has the keyboard, and the app is told of the same key press. So the app asks
//!   `escape` first: it says whether the key was the menu's, and closes a menu that did not take it.

use cosmic::Task;
use cosmic::iced::futures::channel::mpsc;
use cosmic::iced::runtime::platform_specific::wayland::popup::SctkPopupSettings;
use cosmic::iced::window;
use cosmic::surface::Action;
use cosmic::widget;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// The menu's closing and the key press that caused it reach the app one right after the other.
const SAME_KEY: Duration = Duration::from_millis(500);

type PopupSettings = Box<dyn Fn() -> SctkPopupSettings + Send + Sync>;

/// `M` is the app's message.
pub struct Menus<M> {
    queue: mpsc::UnboundedSender<Action<M>>,
    /// The bar's two ids; `second` says which one it has now.
    ids: [widget::Id; 2],
    second: Cell<bool>,
    /// The open menu. Its submenus are not counted.
    open: Cell<Option<window::Id>>,
    /// Popups closed from here whose end has not been reported yet. A new menu can already have the same id.
    closing: RefCell<Vec<window::Id>>,
    /// When a menu last closed itself.
    closed_itself: Cell<Option<Instant>>,
}

impl<M: 'static> Menus<M> {
    /// `name` is the bar's own among the window's widgets. The task runs for as long as the app does.
    pub fn new(name: &str) -> (Self, Task<cosmic::Action<M>>)
    where
        M: Send,
    {
        let (queue, actions) = mpsc::unbounded();
        let menus = Self {
            queue,
            ids: [
                widget::Id::new(format!("{name}-1")),
                widget::Id::new(format!("{name}-2")),
            ],
            second: Cell::new(false),
            open: Cell::new(None),
            closing: RefCell::default(),
            closed_itself: Cell::new(None),
        };
        let read = Task::stream(actions).map(cosmic::Action::Surface);
        (menus, read)
    }

    /// The id to build the bar with.
    pub fn id(&self) -> widget::Id {
        self.ids[usize::from(self.second.get())].clone()
    }

    /// Passes on what the bar asked for.
    pub fn send(&self, action: Action<M>) {
        match &action {
            // With a menu open, another popup is one of its submenus.
            Action::Popup(settings, ..) if self.open.get().is_none() => {
                let settings = settings.downcast_ref::<PopupSettings>().map(|s| s());
                self.open.set(settings.filter(|s| s.grab).map(|s| s.id));
            }
            Action::DestroyPopup(id) if self.open.get() == Some(*id) => {
                self.open.set(None);
                self.closing.borrow_mut().push(*id);
                self.closed_itself.set(Some(Instant::now()));
            }
            // Both ids know the bar's size, so a bar that is folded for lack of room stays folded.
            Action::ResponsiveMenuBar {
                menu_bar,
                limits,
                size,
            } if self.ids.contains(menu_bar) => {
                for id in &self.ids {
                    self.pass(Action::ResponsiveMenuBar {
                        menu_bar: id.clone(),
                        limits: *limits,
                        size: *size,
                    });
                }
                return;
            }
            _ => {}
        }
        self.pass(action);
    }

    /// Escape was pressed; `captured` says whether a widget took it. True when the key was for a menu, which is closed
    /// then, and nothing else may answer it.
    pub fn escape(&self, captured: bool) -> bool {
        let itself = self.closed_itself.take();
        let Some(id) = self.open.get() else {
            return captured && itself.is_some_and(|t| t.elapsed() < SAME_KEY);
        };
        self.send(Action::DestroyPopup(id));
        self.closed_itself.set(None);
        self.renew();
        true
    }

    /// To be told of every surface that ended, from `Application::on_close_requested`.
    pub fn closed(&self, id: window::Id) {
        let mut closing = self.closing.borrow_mut();
        if let Some(i) = closing.iter().position(|c| *c == id) {
            closing.swap_remove(i);
        } else if self.open.get() == Some(id) {
            self.open.set(None);
            self.renew();
        }
    }

    fn renew(&self) {
        self.second.set(!self.second.get());
    }

    fn pass(&self, action: Action<M>) {
        // Fails only when the reading task is gone, which is when the app ends.
        let _ = self.queue.unbounded_send(action);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::surface::action::{LiveSettings, destroy_popup, simple_popup};

    fn popup(id: window::Id, parent: window::Id) -> Action<()> {
        simple_popup::<()>(
            LiveSettings::default,
            move || SctkPopupSettings {
                parent,
                id,
                positioner: Default::default(),
                parent_size: None,
                grab: true,
                close_with_children: false,
                input_zone: None,
            },
            None::<fn() -> cosmic::Element<'static, cosmic::Action<()>>>,
        )
    }

    fn menus() -> (Menus<()>, window::Id, window::Id) {
        let (m, _) = Menus::new("bar");
        (m, window::Id::unique(), window::Id::unique())
    }

    #[test]
    fn a_menu_closed_from_outside_renews_the_bar_once() {
        let (m, window, menu) = menus();
        let first = m.id();
        m.send(popup(menu, window));
        assert_eq!(m.id(), first);
        m.closed(menu);
        assert_ne!(m.id(), first);
        assert!(!m.escape(false));
        m.closed(menu);
        assert_ne!(m.id(), first);
    }

    #[test]
    fn a_menu_the_bar_closed_leaves_the_bar_alone() {
        let (m, window, menu) = menus();
        let first = m.id();
        m.send(popup(menu, window));
        m.send(destroy_popup(menu));
        m.closed(menu);
        assert_eq!(m.id(), first);
        assert!(!m.escape(false));
    }

    #[test]
    fn the_late_end_of_a_menu_does_not_count_for_the_next_one_with_its_id() {
        let (m, window, menu) = menus();
        let first = m.id();
        m.send(popup(menu, window));
        m.send(destroy_popup(menu));
        m.send(popup(menu, window));
        m.closed(menu);
        assert_eq!(m.id(), first);
        assert!(m.escape(false));
        assert_ne!(m.id(), first);
    }

    #[test]
    fn a_submenu_that_ends_leaves_its_menu_open() {
        let (m, window, menu) = menus();
        let (sub, deeper) = (window::Id::unique(), window::Id::unique());
        m.send(popup(menu, window));
        m.send(popup(sub, menu));
        m.send(popup(deeper, sub));
        m.closed(deeper);
        m.closed(sub);
        assert!(m.escape(false));
    }

    #[test]
    fn close_closes_the_open_menu_and_only_that() {
        let (m, window, menu) = menus();
        assert!(!m.escape(false));
        m.closed(window);
        m.send(popup(menu, window));
        assert!(m.escape(false));
        assert!(!m.escape(false));
    }

    #[test]
    fn a_menu_that_took_escape_itself_keeps_the_key_from_the_window_once() {
        let (m, id, parent) = menus();
        m.send(popup(id, parent));
        m.send(destroy_popup(id));
        assert!(m.escape(true), "the menu's key");
        assert!(!m.escape(true), "the next one is the window's");
    }

    #[test]
    fn escape_that_no_widget_took_is_the_windows_after_a_menu_closed() {
        let (m, id, parent) = menus();
        m.send(popup(id, parent));
        m.send(destroy_popup(id));
        assert!(!m.escape(false));
    }

    #[test]
    fn a_menu_closed_by_escape_leaves_the_next_captured_escape_to_the_window() {
        let (m, id, parent) = menus();
        m.send(popup(id, parent));
        assert!(m.escape(false));
        assert!(!m.escape(true));
    }
}
