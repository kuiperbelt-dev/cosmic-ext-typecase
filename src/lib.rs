//! Typecase: the fonts on this computer and Google's, for the COSMIC desktop.

#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

#[macro_use]
mod say;
pub mod app;
pub mod fl;
pub mod help;
mod letters;
mod notes;
pub mod pictures;
pub mod settings;
pub mod state;
pub mod view;
pub mod viewer;
pub mod words;

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_ID: &str = "dev.kuiperbelt.Typecase";
pub const NAME: &str = "cosmic-ext-typecase";

/// UTC time of day with milliseconds, for log lines.
pub fn clock() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let s = t.as_secs() % 86_400;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        s / 3600,
        s / 60 % 60,
        s % 60,
        t.subsec_millis()
    )
}

/// The real pixels in a logical one, each time they change. The size at the start is asked for with
/// `window::scale_factor`.
pub(crate) fn rescaled() -> cosmic::iced::Subscription<f32> {
    use cosmic::iced::{Event, event, window};
    event::listen_with(|e, _, _| match e {
        Event::Window(window::Event::Rescaled(s)) => Some(s),
        _ => None,
    })
}

/// The user's folders, as the desktop names them.
#[derive(Clone, Debug)]
pub struct Folders {
    pub home: PathBuf,
    /// `~/.local/share`
    pub data: PathBuf,
    /// The app's own in `~/.cache`.
    pub cache: PathBuf,
}

impl Folders {
    /// `None` without a home folder.
    pub fn of_user() -> Option<Folders> {
        let home = PathBuf::from(std::env::var_os("HOME").filter(|h| !h.is_empty())?);
        let xdg = |name: &str, usual: &str| {
            std::env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(usual))
        };
        Some(Folders {
            data: xdg("XDG_DATA_HOME", ".local/share"),
            cache: xdg("XDG_CACHE_HOME", ".cache").join(NAME),
            home,
        })
    }

    /// Where new fonts go.
    pub fn fonts(&self) -> PathBuf {
        self.data.join("fonts")
    }

    /// Where the user's own fonts are.
    pub fn user_fonts(&self) -> Vec<PathBuf> {
        typecase_core::scan::user_folders(&self.home, &self.data)
    }
}
