//! The small window for a font file opened in Files: what it looks like, and Install.

use std::path::PathBuf;

use cosmic::app::{Core, Task};
use cosmic::iced::{Alignment, Length, Subscription};
use cosmic::widget::{self, button, column, container, row, text};
use cosmic::{Element, cosmic_theme::Theme as Colors, theme};
use typecase_core::family::Family;
use typecase_core::{install, scan};

use crate::pictures::{self, Done, Key, Pictures, Shape, Source};
use crate::view::{Ink, ink, sample};
use crate::{Folders, fl, words};

/// A family in one of the files.
#[derive(Clone, Debug)]
pub struct Found {
    file: PathBuf,
    /// The place and weight of the style that stands for it.
    index: u32,
    weight: u16,
    name: String,
    /// All its styles are installed.
    here: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Reading,
    Ready,
    Installing,
    Installed,
    Failed,
}

#[derive(Clone, Debug)]
pub enum Message {
    Found(Vec<Found>),
    Picture(Done),
    Install,
    Installed(bool),
    Show,
    Close,
    Scale(f32),
    /// The colors changed.
    Look,
}

pub struct Viewer {
    core: Core,
    files: Vec<PathBuf>,
    folders: Option<Folders>,
    found: Vec<Found>,
    state: State,
    /// What to say when no file has a font.
    why_none: String,
    pictures: Pictures,
    width: f32,
    scale: f32,
}

fn read(files: &[PathBuf], folders: Option<&Folders>) -> Vec<Found> {
    let user = folders.map(Folders::user_fonts).unwrap_or_default();
    let here = scan::families(&scan::system(), &user);
    files
        .iter()
        .flat_map(|f| {
            let mut db = scan::Database::new();
            if std::fs::read(f).is_ok_and(|b| !install::families_in(&b).is_empty()) {
                let _ = db.load_font_file(f);
            }
            scan::families(&db, &[]).into_iter().map(|one| Found {
                file: f.clone(),
                index: one.regular().index,
                weight: one.regular().weight,
                here: is_here(&one, &here),
                name: one.name,
            })
        })
        .collect()
}

/// A zip file is not damaged: Add font files takes it.
fn why_none(files: &[PathBuf]) -> String {
    if files.iter().any(|f| install::is_zip(f)) {
        return fl!("viewer-zip");
    }
    let names: Vec<_> = files
        .iter()
        .filter_map(|f| Some(f.file_name()?.to_string_lossy()))
        .collect();
    fl!("viewer-damaged", what = names.join(", "))
}

fn is_here(one: &Family, here: &[Family]) -> bool {
    here.iter().find(|h| h.name == one.name).is_some_and(|h| {
        one.styles.iter().all(|s| {
            h.styles
                .iter()
                .any(|x| (x.weight, x.italic, &x.name) == (s.weight, s.italic, &s.name))
        })
    })
}

impl Viewer {
    fn keys(&self, f: &Found) -> [Key; 4] {
        let ink = Ink {
            scale: self.scale,
            color: ink(),
        };
        let room = Shape::Wrapped((self.width - 64.0).max(200.0) as u32);
        let key = |text: &str, size, shape| {
            let source = Source::File(f.file.clone(), f.index);
            ink.key(source, f.weight, text, size, shape)
        };
        [
            key(&f.name, 44.0, Shape::Line),
            key(words::SAMPLE, 26.0, room),
            key(words::LETTERS, 20.0, room),
            key(words::FIGURES, 20.0, room),
        ]
    }

    fn look(&mut self) {
        let keys = self.found.iter().flat_map(|f| self.keys(f)).collect();
        self.pictures.want(keys);
    }
}

impl cosmic::Application for Viewer {
    type Executor = cosmic::executor::Default;
    type Flags = Vec<PathBuf>;
    type Message = Message;
    const APP_ID: &'static str = crate::APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, files: Vec<PathBuf>) -> (Self, Task<Message>) {
        crate::fl::init();
        let title = match files.as_slice() {
            [one] => one
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            many => fl!("fonts-count", n = many.len()),
        };
        core.set_header_title(title);
        let folders = Folders::of_user();
        let cache = folders
            .as_ref()
            .map_or_else(|| PathBuf::from("/nonexistent"), |f| f.cache.clone());
        let (list, of) = (files.clone(), folders.clone());
        let found = cosmic::task::future(async move {
            Message::Found(
                tokio::task::spawn_blocking(move || read(&list, of.as_ref()))
                    .await
                    .unwrap_or_default(),
            )
        });
        let v = Viewer {
            core,
            files,
            folders,
            found: Vec::new(),
            state: State::Reading,
            why_none: String::new(),
            pictures: Pictures::start(pictures::web(), cache),
            width: 640.0,
            scale: 1.0,
        };
        (v, found)
    }

    fn on_window_resize(&mut self, _: cosmic::iced::window::Id, width: f32, _: f32) {
        self.width = width;
        self.look();
    }

    // The colors are the new ones only after this call.
    fn system_theme_update(&mut self, _: &[&'static str], _: &Colors) -> Task<Message> {
        cosmic::task::message(cosmic::Action::App(Message::Look))
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch(
            [
                pictures::results().map(Message::Picture),
                crate::rescaled().map(Message::Scale),
                cosmic::iced::keyboard::listen().filter_map(|e| match e {
                    cosmic::iced::keyboard::Event::KeyPressed {
                        key: cosmic::iced::keyboard::Key::Character(c),
                        modifiers,
                        ..
                    } if modifiers.control() && matches!(c.as_str(), "q" | "w") => {
                        Some(Message::Close)
                    }
                    cosmic::iced::keyboard::Event::KeyPressed {
                        key:
                            cosmic::iced::keyboard::Key::Named(
                                cosmic::iced::keyboard::key::Named::Enter,
                            ),
                        repeat: false,
                        ..
                    } => Some(Message::Install),
                    _ => None,
                }),
            ],
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Found(f) => {
                self.state = if f.is_empty() {
                    self.why_none = why_none(&self.files);
                    State::Failed
                } else if f.iter().all(|f| f.here) {
                    State::Installed
                } else {
                    State::Ready
                };
                self.found = f;
                self.look();
                if let Some(id) = self.core.main_window_id() {
                    return cosmic::iced::window::scale_factor(id)
                        .map(|s| cosmic::Action::App(Message::Scale(s)));
                }
            }
            Message::Picture(d) => self.pictures.done(d),
            // Enter comes here too, also when nothing is offered.
            Message::Install if self.state != State::Ready => {}
            Message::Install => {
                let Some(fonts) = self.folders.as_ref().map(Folders::fonts) else {
                    return Task::none();
                };
                self.state = State::Installing;
                let files = self.files.clone();
                return cosmic::task::future(async move {
                    let done = tokio::task::spawn_blocking(move || {
                        let (incoming, _) = install::read(&files);
                        let added = install::add(&incoming, None, &fonts);
                        if let Some(kind) = added.failed {
                            cosmic_ext_log::error!(
                                "font-write-failed",
                                "A font could not be written: {kind:?}"
                            );
                        }
                        added.failed.is_none()
                            && !(added.families.is_empty() && added.had.is_empty())
                    })
                    .await;
                    Message::Installed(done.unwrap_or(false))
                });
            }
            Message::Installed(true) => self.state = State::Installed,
            Message::Installed(false) => {
                self.state = State::Ready;
                self.core.set_header_title(fl!("toast-disk"));
            }
            Message::Show => {
                let name = self
                    .found
                    .first()
                    .map(|f| f.name.clone())
                    .unwrap_or_default();
                let started = std::env::current_exe().and_then(|me| {
                    std::process::Command::new(me)
                        .args(["--show", &name])
                        .spawn()
                });
                if let Err(e) = started {
                    cosmic_ext_log::error!(
                        "window-start-failed",
                        "The main window did not start: {:?}",
                        e.kind()
                    );
                    return Task::none();
                }
                return cosmic::iced::exit();
            }
            Message::Scale(s) => {
                self.scale = s.max(0.5);
                self.look();
            }
            Message::Look => self.look(),
            Message::Close => return cosmic::iced::exit(),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let sp = theme::spacing();
        let scale = self.scale;
        if self.state == State::Failed {
            return cosmic_ext_parts::empty::page("font-symbolic", self.why_none.clone()).view();
        }
        let fonts = self
            .found
            .iter()
            .fold(column::with_capacity(4).spacing(sp.space_l), |c, f| {
                let one = self
                    .keys(f)
                    .iter()
                    .fold(column::with_capacity(4).spacing(sp.space_s), |c, k| {
                        c.push(sample(&self.pictures, k, scale))
                    });
                c.push(one)
            });
        let busy = self.state == State::Installing || self.state == State::Reading;
        let action = if self.state == State::Installed {
            button::suggested(fl!("viewer-show")).on_press(Message::Show)
        } else {
            button::suggested(if self.state == State::Installing {
                fl!("installing")
            } else {
                fl!("viewer-install", n = self.found.len().max(1))
            })
            .on_press_maybe((!busy).then_some(Message::Install))
        };
        let foot = row::with_capacity(3)
            .spacing(sp.space_xs)
            .align_y(Alignment::Center)
            .push_maybe((self.state == State::Installed).then(|| text::body(fl!("installed"))))
            .push(widget::space::horizontal().width(Length::Fill))
            .push(action);
        column::with_capacity(2)
            .push(
                widget::scrollable(
                    container(fonts)
                        .padding([0, sp.space_m])
                        .width(Length::Fill),
                )
                .height(Length::Fill),
            )
            .push(container(foot).padding(sp.space_s))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bold_font_is_not_here_when_only_the_regular_one_is() {
        let mut db = scan::Database::new();
        db.load_fonts_dir(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/crates/typecase-core/tests/fixtures"
        ));
        let here = scan::families(&db, &[]);
        let mut one = here[0].clone();
        assert!(is_here(&one, &here));
        one.styles[0].weight = 700;
        one.styles[0].name = "Bold".into();
        assert!(!is_here(&one, &here));
        one.name = "Other".into();
        assert!(!is_here(&one, &here));
    }
}
