#![cfg_attr(not(test), warn(clippy::print_stderr, clippy::print_stdout))]

#[macro_use]
mod say;

use std::path::PathBuf;

use cosmic::iced::{Limits, Size};
use cosmic_ext_typecase::NAME;
use cosmic_ext_typecase::app::{App, Cli, Command};
use cosmic_ext_typecase::settings::Config;
use cosmic_ext_typecase::viewer::Viewer;

const USAGE: &str = "usage: cosmic-ext-typecase [FONT FILE...]\n       cosmic-ext-typecase --show FONT NAME\n       cosmic-ext-typecase --version | --help";

fn main() {
    // `args()` panics on text that is not UTF-8.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let words: Vec<&str> = args.iter().filter_map(|a| a.to_str()).collect();
    match words.first() {
        Some(&("--version" | "-V" | "--help" | "-h")) => {
            cosmic_ext_log::start_quietly(NAME, env!("CARGO_PKG_VERSION"));
        }
        _ => cosmic_ext_log::start(NAME, env!("CARGO_PKG_VERSION")),
    }
    match words.first() {
        Some(&("--version" | "-V")) => {
            answer!("{NAME} {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Some(&("--help" | "-h")) => {
            answer!("{USAGE}");
            return;
        }
        _ => {}
    }
    let limits = Limits::NONE.min_width(360.0).min_height(400.0);
    let settings = cosmic::app::Settings::default().size_limits(limits);
    cosmic_ext_parts::motion::follow_preference();
    let done = match words.as_slice() {
        [] if args.is_empty() => window(settings, Cli::default()),
        ["--show", name] => window(
            settings,
            Cli {
                command: Some(Command::Show),
                args: vec![name.to_string()],
            },
        ),
        [first, ..] if first.starts_with("--") => {
            say!("{USAGE}");
            std::process::exit(2);
        }
        _ => {
            let files: Vec<PathBuf> = args.into_iter().map(PathBuf::from).collect();
            cosmic::app::run::<Viewer>(settings.size(Size::new(640.0, 520.0)), files)
        }
    };
    if done.is_err() {
        cosmic_ext_log::error!("window-stopped", "The window stopped on a fault");
        std::process::exit(1);
    }
}

fn window(settings: cosmic::app::Settings, cli: Cli) -> cosmic::iced::Result {
    let (w, h) = Config::load().window;
    cosmic::app::run_single_instance::<App>(settings.size(Size::new(w as f32, h as f32)), cli)
}
