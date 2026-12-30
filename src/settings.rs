//! What is kept from one start to the next, with cosmic-config.

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};

use crate::state::Place;

pub const SIZE: u32 = 32;
pub const SIZES: std::ops::RangeInclusive<u32> = 12..=96;

#[derive(Clone, Debug, PartialEq, Eq, CosmicConfigEntry)]
#[version = 1]
pub struct Config {
    pub favorites: Vec<String>,
    /// The user's own sample text; empty for the usual one.
    pub sample: String,
    /// The size of the samples.
    pub size: u32,
    pub place: Place,
    pub sidebar: bool,
    /// The window's width and height.
    pub window: (u32, u32),
}

impl Default for Config {
    fn default() -> Self {
        Config {
            favorites: Vec::new(),
            sample: String::new(),
            size: SIZE,
            place: Place::All,
            sidebar: true,
            window: (1100, 720),
        }
    }
}

impl Config {
    /// The saved settings, or the defaults when none are saved or the store cannot be opened.
    pub fn load() -> Config {
        let mut c = match handle() {
            Some(h) => Config::get_entry(&h).unwrap_or_else(|(_, partial)| partial),
            None => Config::default(),
        };
        c.size = c.size.clamp(*SIZES.start(), *SIZES.end());
        c.window = (c.window.0.clamp(360, 8000), c.window.1.clamp(400, 8000));
        c
    }

    pub fn save(&self) {
        if let Some(h) = handle()
            && self.write_entry(&h).is_err()
        {
            cosmic_ext_log::error!("settings-save-failed", "The settings could not be saved");
        }
    }
}

fn handle() -> Option<cosmic_config::Config> {
    cosmic_config::Config::new(crate::APP_ID, Config::VERSION).ok()
}
