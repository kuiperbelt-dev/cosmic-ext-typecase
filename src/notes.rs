//! The messages over the list: the newest two, so that several actions do not cover it.

use std::collections::VecDeque;

use cosmic::Task;
use cosmic::widget::toaster::{Toast, ToastId, Toasts};
use slotmap::SlotMap;

const MOST: usize = 2;

pub struct Notes<M> {
    pub toasts: Toasts<M>,
    /// The toaster does not say which id it gives a message. Its ids come from a slot map, so one that sees the same
    /// insertions and removals gives the same ones.
    ids: SlotMap<ToastId, ()>,
    shown: VecDeque<ToastId>,
}

impl<M: Clone + Send + 'static> Notes<M> {
    pub fn new(on_close: fn(ToastId) -> M) -> Self {
        Self {
            toasts: Toasts::new(on_close),
            ids: SlotMap::default(),
            shown: VecDeque::new(),
        }
    }

    /// Shows `toast`, and takes the oldest away when there are too many.
    pub fn push(&mut self, toast: Toast<M>) -> (ToastId, Task<M>) {
        while self.shown.len() >= MOST {
            if let Some(&oldest) = self.shown.front() {
                self.remove(oldest);
            }
        }
        let id = self.ids.insert(());
        self.shown.push_back(id);
        (id, self.toasts.push(toast))
    }

    pub fn remove(&mut self, id: ToastId) {
        self.toasts.remove(id);
        self.ids.remove(id);
        self.shown.retain(|s| *s != id);
    }
}
