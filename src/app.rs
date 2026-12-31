//! The main window: what it answers to.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cosmic::app::{Core, Task};
use cosmic::iced::clipboard::dnd::DndAction;
use cosmic::iced::keyboard::{self, Key, Modifiers, key::Named};
use cosmic::iced::widget::scrollable::{AbsoluteOffset, Viewport};
use cosmic::iced::{Event as IcedEvent, Subscription, event, window};
use cosmic::widget::about::About;
use cosmic::widget::menu::{self, KeyBind};
use cosmic::widget::toaster::{Toast, ToastId};
use cosmic::{Element, cosmic_theme::Theme as Colors, widget};
use cosmic_ext_parts::menus::Menus;
use cosmic_ext_parts::{drawer, search};
use typecase_core::catalog::{self, Entry, Sort};
use typecase_core::family::{Family, Kind};
use typecase_core::install::{self, Added, Incoming, NewFile, Unusable};
use typecase_core::net::{Fetch, NetError};
use typecase_core::trash::Thrown;
use typecase_core::{sample, scan};

use crate::help::Drawer;
use crate::notes::Notes;
use crate::pictures::{self, Done, Key as PictureKey, Pictures};
use crate::settings::{Config, SIZE, SIZES};
use crate::state::{Page, Place, State, reveal};
use crate::{Folders, fl, view, words};

/// The width at which the list is still useful beside a drawer.
pub const BESIDE_DRAWER: f32 = 620.0;
/// Below this the sidebar lies over the content.
pub const WIDE: f32 = 650.0;
/// A menu's closing and the key press that caused it reach the app one right after the other.
const SAME_KEY: Duration = Duration::from_millis(200);
const UNDO_LASTS: Duration = Duration::from_secs(15);
/// Google is asked for samples of a new text once the typing stops.
const TYPING: Duration = Duration::from_millis(400);
/// The list of Google's fonts is asked for again after this.
const LIST_FRESH: Duration = Duration::from_secs(24 * 3600);

/// What a start of the program asks of the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Add,
    Show,
}

impl std::fmt::Display for Command {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Command::Add => "add",
            Command::Show => "show",
        })
    }
}

/// The command line in the form the single-instance hand-over wants.
#[derive(Clone, Debug, Default)]
pub struct Cli {
    pub command: Option<Command>,
    /// The files to add, or the name of the font to show.
    pub args: Vec<String>,
}

impl cosmic::app::CosmicFlags for Cli {
    type SubCommand = Command;
    type Args = Vec<String>;

    fn action(&self) -> Option<&Command> {
        self.command.as_ref()
    }

    fn args(&self) -> Vec<&str> {
        self.args.iter().map(String::as_str).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MenuAction {
    Add,
    Quit,
    Undo,
    Search,
    SelectAll,
    Check,
    Favorite,
    Compare,
    Delete,
    Sidebar,
    Larger,
    Smaller,
    UsualSize,
    Shortcuts,
    About,
}

impl menu::Action for MenuAction {
    type Message = Message;

    fn message(&self) -> Message {
        Message::Menu(*self)
    }
}

pub fn keybinds() -> HashMap<KeyBind, MenuAction> {
    use menu::key_bind::Modifier::{Ctrl, Shift};
    let ch = |c: &str| Key::Character(c.into());
    let mut m = HashMap::new();
    let mut bind = |modifiers: Vec<menu::key_bind::Modifier>, key: Key, a: MenuAction| {
        m.insert(KeyBind { modifiers, key }, a);
    };
    bind(vec![Ctrl], ch("o"), MenuAction::Add);
    bind(vec![Ctrl], ch("q"), MenuAction::Quit);
    bind(vec![Ctrl], ch("z"), MenuAction::Undo);
    bind(vec![Ctrl], ch("f"), MenuAction::Search);
    bind(vec![Ctrl], ch("a"), MenuAction::SelectAll);
    bind(vec![], ch(" "), MenuAction::Check);
    bind(vec![Ctrl], ch("d"), MenuAction::Favorite);
    bind(vec![Ctrl], ch("e"), MenuAction::Compare);
    bind(vec![], Key::Named(Named::Delete), MenuAction::Delete);
    bind(vec![], Key::Named(Named::F9), MenuAction::Sidebar);
    bind(vec![Ctrl], ch("+"), MenuAction::Larger);
    bind(vec![Ctrl], ch("="), MenuAction::Larger);
    bind(vec![Ctrl, Shift], ch("+"), MenuAction::Larger);
    bind(vec![Ctrl], ch("-"), MenuAction::Smaller);
    bind(vec![Ctrl], ch("0"), MenuAction::UsualSize);
    for kb in cosmic_keylabel::help_binds() {
        m.insert(kb, MenuAction::Shortcuts);
    }
    m
}

/// The parts of a font's page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Styles,
    Text,
    Characters,
}

/// Something that can be taken back.
#[derive(Clone, Debug)]
pub enum Step {
    Added { what: String, files: Vec<NewFile> },
    Deleted { what: String, gone: Vec<Thrown> },
}

/// A step, and the message that offers its Undo.
struct Taken {
    id: u64,
    step: Step,
    toast: ToastId,
}

#[derive(Clone, Debug)]
pub enum Message {
    None,
    Menu(MenuAction),
    Surface(cosmic::surface::Action<Message>),
    Key {
        key: Key,
        physical: keyboard::key::Physical,
        modifiers: Modifiers,
        repeat: bool,
        captured: bool,
    },
    Modifiers(Modifiers),
    /// The window has the keyboard again: fonts may have come or gone meanwhile.
    Focused,
    Scale(f32),
    Scanned(Arc<Vec<Family>>),
    ScanFailed,
    Picture(Done),
    /// Time to ask Google once more for the samples that did not come.
    SamplesAgain,
    /// Enter was pressed; whether the search box has the keyboard.
    Enter(bool),
    /// Asks for the pictures in view, after a pause for whatever came before.
    Look(u64),
    Go(Place),
    Back,
    Search(String),
    SearchClear,
    FocusSearch,
    SetKind(Option<Kind>),
    SetSort(usize),
    SetScript(usize),
    Sample(String),
    Size(u32),
    Scrolled(Viewport),
    PageScrolled(Viewport),
    /// The pointer came to a row, or left it.
    Hover(usize, bool),
    Characters(String, Arc<Vec<char>>),
    Press(usize),
    Check(usize),
    /// The pointer's other button went down on a row.
    ContextRow(usize),
    RowMenuClosed,
    ClearChecked,
    Favorite(String),
    Delete(Vec<String>),
    Deleted(String, Result<Vec<Thrown>, std::io::ErrorKind>),
    Compare,
    CompareOpen(String),
    CompareWithout(String),
    SetTab(Tab),
    CopyChar(char),
    AddFiles(Vec<PathBuf>),
    /// Whether files are being dragged over the window.
    Dragged(bool),
    Dropped(Vec<u8>),
    AddDone {
        added: Added,
        bad: Unusable,
    },
    Install(String),
    InstallDone(String, Result<Added, NetError>),
    Undo(u64),
    Undone(String, usize),
    /// Undo of adding, and why it failed.
    TakenBack(String, Option<std::io::ErrorKind>),
    /// Google's list from the last time, and whether it is recent enough.
    Stored(Option<Arc<Vec<Entry>>>, bool),
    List(Result<Arc<Vec<Entry>>, NetError>),
    Retry,
    CloseToast(ToastId),
    CloseDrawer,
    Open(String),
}

/// How Google's list is coming along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    NotAsked,
    Loading,
    Here,
    Failed,
}

pub struct App {
    core: Core,
    pub folders: Folders,
    pub state: State,
    pub config: Config,
    pub pictures: Pictures,
    net: Arc<dyn Fetch>,
    pub list: List,
    pub scanned: bool,
    /// The text Google is asked for samples of; it follows the sample text after a pause.
    pub google_text: String,
    pub installing: HashSet<String>,
    /// Google fonts that are written and wait to be found by the next reading of the fonts.
    arriving: Vec<String>,
    /// Google fonts installed here, and since when each is there.
    pub installed_at: HashMap<String, Instant>,
    pub hover: Option<usize>,
    pub offset: f32,
    /// The height the list was last seen to have.
    list_seen: f32,
    /// An added font to show once the fonts are read.
    added: Option<String>,
    pub page_offset: f32,
    pub tab: Tab,
    pub window: (f32, f32),
    /// The real pixels in a logical one.
    pub scale: f32,
    pub sidebar_over: bool,
    pub drawer: Option<Drawer>,
    pub about: About,
    pub notes: Notes<Message>,
    dragged: bool,
    /// When a row's menu last closed.
    row_menu_closed: Option<Instant>,
    /// The first message about an added font says that open programs do not see it yet.
    said_restart: bool,
    pub menus: Menus<Message>,
    keybinds: HashMap<KeyBind, MenuAction>,
    pub menu_keys: HashMap<KeyBind, MenuAction>,
    modifiers: Modifiers,
    steps: Vec<Taken>,
    next_step: u64,
    look: u64,
    /// `SamplesAgain` is on its way.
    again: bool,
    pub search_open: bool,
    pub search_id: widget::Id,
    pub list_id: widget::Id,
    pub page_id: widget::Id,
    pub scripts: Vec<String>,
    pub sorts: Vec<String>,
    /// The characters of the font with this name.
    chars: (String, Arc<Vec<char>>),
    /// A font to open once the fonts are read.
    show: Option<String>,
}

/// Runs `work` away from the window and answers with its message.
fn aside(work: impl FnOnce() -> Message + Send + 'static) -> Task<Message> {
    aside_or(Message::None, work)
}

/// The same for work the window waits for: `failed` is the answer when it breaks off.
fn aside_or(failed: Message, work: impl FnOnce() -> Message + Send + 'static) -> Task<Message> {
    cosmic::task::future(async move { tokio::task::spawn_blocking(work).await.unwrap_or(failed) })
}

fn after(wait: Duration, m: Message) -> Task<Message> {
    cosmic::task::future(async move {
        tokio::time::sleep(wait).await;
        m
    })
}

/// "Lato", "Lato and Abel", or "3 fonts".
fn named(names: &[String]) -> String {
    match names {
        [a, b] => fl!("two-fonts", a = a.as_str(), b = b.as_str()),
        other => some(other),
    }
}

/// "Lato", or "3 fonts".
fn some(names: &[String]) -> String {
    match names {
        [one] => one.clone(),
        many => fl!("fonts-count", n = many.len()),
    }
}

impl App {
    fn scan(&self) -> Task<Message> {
        let user = self.folders.user_fonts();
        aside_or(Message::ScanFailed, move || {
            Message::Scanned(Arc::new(scan::families(&scan::system(), &user)))
        })
    }

    fn list_file(&self) -> PathBuf {
        self.folders.cache.join("google-fonts.json")
    }

    /// Google's list from the last time.
    fn stored(&mut self) -> Task<Message> {
        self.list = List::Loading;
        let file = self.list_file();
        aside(move || {
            let list = std::fs::read(&file).ok().and_then(|b| catalog::parse(&b));
            let fresh = file
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|e| e < LIST_FRESH));
            Message::Stored(list.map(Arc::new), fresh)
        })
    }

    fn fetch_list(&mut self) -> Task<Message> {
        self.list = List::Loading;
        let (net, file) = (self.net.clone(), self.list_file());
        aside(move || {
            Message::List(catalog::fetch(&*net).map(|(raw, list)| {
                pictures::keep(&file, &raw);
                Arc::new(list)
            }))
        })
    }

    pub fn sample(&self) -> &str {
        if self.config.sample.trim().is_empty() {
            words::SAMPLE
        } else {
            &self.config.sample
        }
    }

    pub fn has_sidebar_beside(&self) -> bool {
        self.config.sidebar && self.window.0 >= WIDE
    }

    pub fn search_form(&self) -> search::Form {
        search::form(
            self.window.0,
            self.search_open || !self.state.query.is_empty(),
        )
    }

    pub fn core_ref(&self) -> &Core {
        &self.core
    }

    /// The characters of the open font; none until they are read.
    pub fn characters(&self) -> &[char] {
        match self.state.page() {
            Some(Page::Font { name, .. }) if *name == self.chars.0 => &self.chars.1,
            _ => &[],
        }
    }

    fn read_characters(&self) -> Task<Message> {
        let Some(Page::Font { name, .. }) = self.state.page() else {
            return Task::none();
        };
        let Some(style) = self.state.family(name).map(|f| f.regular().clone()) else {
            return Task::none();
        };
        let name = name.clone();
        aside(move || {
            let all = std::fs::read(&style.file)
                .map(|b| sample::characters_in(&b, style.index))
                .unwrap_or_default();
            Message::Characters(name, Arc::new(all))
        })
    }

    /// The step Ctrl+Z takes back.
    pub fn next_undo(&self) -> Option<&Step> {
        self.steps.last().map(|t| &t.step)
    }

    fn toast(&mut self, text: String) -> Task<Message> {
        self.notes.push(Toast::new(text)).1.map(cosmic::Action::App)
    }

    fn undo_toast(&mut self, text: String, step: Step) -> Task<Message> {
        self.next_step += 1;
        let id = self.next_step;
        let toast = Toast::new(text)
            .action(fl!("undo"), move |_| Message::Undo(id))
            .duration(UNDO_LASTS);
        let (toast, task) = self.notes.push(toast);
        self.steps.push(Taken { id, step, toast });
        task.map(cosmic::Action::App)
    }

    /// Asks for the pictures of what is in view now.
    fn look(&mut self) {
        if self.state.on_list() {
            // The list can be shorter than it was when it was scrolled.
            let all = self.state.rows().len() as f32 * view::row_h(self);
            self.offset = self.offset.min((all - view::list_h(self)).max(0.0));
        }
        let keys: Vec<PictureKey> = view::wanted(self);
        self.pictures.want(keys);
    }

    fn scroll_to(&mut self, y: f32) -> Task<Message> {
        self.offset = y;
        cosmic::iced::widget::operation::scroll_to(
            self.list_id.clone(),
            AbsoluteOffset {
                x: None,
                y: Some(y),
            },
        )
    }

    fn page_to_top(&mut self) -> Task<Message> {
        self.page_offset = 0.0;
        cosmic::iced::widget::operation::scroll_to(
            self.page_id.clone(),
            AbsoluteOffset {
                x: None,
                y: Some(0.0),
            },
        )
    }

    fn follow_cursor(&mut self) -> Task<Message> {
        // The list's height is a guess until it has been seen.
        let height = view::list_h(self).min(self.list_seen);
        match self
            .state
            .cursor
            .and_then(|i| reveal(i, self.offset, height, view::row_h(self)))
        {
            Some(y) => self.scroll_to(y),
            None => Task::none(),
        }
    }

    /// The list is another one now.
    fn list_changed(&mut self) -> Task<Message> {
        self.hover = None;
        match self.state.cursor {
            Some(_) => self.follow_cursor(),
            None => self.scroll_to(0.0),
        }
    }

    fn go(&mut self, place: Place) -> Task<Message> {
        self.sidebar_over = false;
        self.search_open = false;
        self.config.place = place;
        self.state.go(place);
        let list = if place == Place::Google && matches!(self.list, List::NotAsked | List::Failed) {
            self.stored()
        } else {
            Task::none()
        };
        Task::batch([self.list_changed(), list])
    }

    fn open_row(&mut self, i: usize) -> Task<Message> {
        self.state.open_row(i);
        self.after_open()
    }

    fn after_open(&mut self) -> Task<Message> {
        self.hover = None;
        self.tab = Tab::Styles;
        if self.state.on_list() {
            self.scroll_to(0.0)
        } else {
            self.page_to_top()
        }
    }

    fn back(&mut self) -> Task<Message> {
        if self.state.back() && self.state.on_list() {
            // The list is drawn anew and starts at its top.
            let y = self.offset;
            let i = self.state.cursor;
            self.offset = y;
            let y = i
                .and_then(|i| reveal(i, y, view::list_h(self), view::row_h(self)))
                .unwrap_or(y);
            return self.scroll_to(y);
        }
        Task::none()
    }

    fn show_font(&mut self, name: String) -> Task<Message> {
        if self.state.family(&name).is_none() {
            return Task::none();
        }
        let go = self.go(Place::All);
        self.state.open_page(Page::Font {
            name,
            google: false,
        });
        Task::batch([go, self.after_open()])
    }

    /// "Added by you", with the first of the new fonts in view. Fonts read before they arrived leave this for the next
    /// reading.
    fn show_added(&mut self) -> Task<Message> {
        if self
            .added
            .as_ref()
            .is_none_or(|n| self.state.family(n).is_none())
        {
            return Task::none();
        }
        let name = self.added.take().unwrap_or_default();
        let go = self.go(Place::Added);
        self.state.cursor = self.state.rows().iter().position(|r| r.name() == name);
        self.offset = 0.0;
        let y = self
            .state
            .cursor
            .and_then(|i| reveal(i, 0.0, view::list_h(self), view::row_h(self)));
        Task::batch([go, self.scroll_to(y.unwrap_or(0.0))])
    }

    fn add(&mut self, files: Vec<PathBuf>) -> Task<Message> {
        if files.is_empty() {
            return Task::none();
        }
        let fonts = self.folders.fonts();
        let failed = Message::AddDone {
            added: Added::default(),
            bad: Unusable {
                no_font: files
                    .iter()
                    .filter_map(|f| Some(f.file_name()?.to_string_lossy().into_owned()))
                    .collect(),
                ..Unusable::default()
            },
        };
        aside_or(failed, move || {
            let (incoming, bad) = install::read(&files);
            Message::AddDone {
                added: install::add(&incoming, None, &fonts),
                bad,
            }
        })
    }

    fn delete(&mut self, names: Vec<String>) -> Task<Message> {
        let user = self.folders.user_fonts();
        let (fonts, files) = self.state.deletion(&names, &user);
        if files.is_empty() {
            return Task::none();
        }
        // Fonts that share a file with one of `names` go too, so they are named.
        let what = if fonts.len() > names.len() && fonts.len() <= 4 {
            fonts.join(", ")
        } else {
            some(&fonts)
        };
        let data = self.folders.data.clone();
        aside(move || {
            let files: Vec<PathBuf> = files.into_iter().collect();
            let gone = install::remove(&files, &user, &data).map_err(|e| e.kind());
            Message::Deleted(what, gone)
        })
    }

    fn undo(&mut self, id: u64) -> Task<Message> {
        let Some(at) = self.steps.iter().position(|t| t.id == id) else {
            return Task::none();
        };
        let Taken { step, toast, .. } = self.steps.remove(at);
        self.notes.remove(toast);
        let (user, data) = (self.folders.user_fonts(), self.folders.data.clone());
        aside(move || match step {
            Step::Added { what, files } => Message::TakenBack(
                what,
                install::take_back(&files, &user, &data)
                    .err()
                    .map(|e| e.kind()),
            ),
            Step::Deleted { what, gone } => Message::Undone(what, install::put_back(&gone)),
        })
    }

    /// Ends "Installing" for the written fonts that are now found, which get their check. A reading that began
    /// before a font was written does not have it yet.
    fn arrived(&mut self) {
        let (found, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.arriving)
            .into_iter()
            .partition(|name| self.state.family(name).is_some());
        self.arriving = waiting;
        for name in found {
            self.installing.remove(&name);
            self.installed_at.insert(name, Instant::now());
        }
    }

    fn after_adding(&mut self, added: Added, bad: Unusable) -> Task<Message> {
        let mut tasks = Vec::new();
        if let Some(kind) = added.failed {
            cosmic_ext_log::error!("font-write-failed", "A font could not be written: {kind:?}");
            tasks.push(self.toast(fl!("toast-disk")));
        }
        if !bad.damaged.is_empty() {
            let what = bad.damaged.join(", ");
            tasks.push(self.toast(fl!("toast-damaged", what = what)));
        }
        let mut bad = bad.no_font;
        bad.extend(added.unreadable);
        if !bad.is_empty() {
            let what = bad.join(", ");
            tasks.push(self.toast(fl!("toast-unreadable", what = what)));
        }
        if !added.families.is_empty() {
            let what = named(&added.families);
            let text = if std::mem::replace(&mut self.said_restart, true) {
                fl!("toast-added", what = what.clone())
            } else {
                fl!("toast-added-first", what = what.clone())
            };
            tasks.push(self.undo_toast(
                text,
                Step::Added {
                    what,
                    files: added.files,
                },
            ));
            tasks.push(self.scan());
        } else if !added.had.is_empty() {
            tasks.push(self.toast(fl!("toast-had", what = some(&added.had))));
        }
        Task::batch(tasks)
    }

    fn set_size(&mut self, size: u32) -> Task<Message> {
        // The first row in view stays the first.
        let first = self.offset / view::row_h(self);
        self.config.size = size.clamp(*SIZES.start(), *SIZES.end());
        if self.state.on_list() {
            self.scroll_to(first * view::row_h(self))
        } else {
            Task::none()
        }
    }

    fn on_menu(&mut self, a: MenuAction) -> Task<Message> {
        match a {
            MenuAction::Add => cosmic::task::future(async { Message::AddFiles(choose().await) }),
            MenuAction::Quit => {
                self.save();
                cosmic::iced::exit()
            }
            MenuAction::Undo => match self.steps.last() {
                Some(t) => self.undo(t.id),
                None => Task::none(),
            },
            MenuAction::Search => {
                if !self.state.on_list() {
                    while !self.state.on_list() {
                        self.state.back();
                    }
                }
                if self.search_form() == search::Form::Button {
                    // The box has to be drawn before it can take the keyboard.
                    self.search_open = true;
                    return after(Duration::from_millis(30), Message::FocusSearch);
                }
                widget::text_input::focus(self.search_id.clone())
            }
            MenuAction::SelectAll => {
                if self.state.on_list() {
                    self.state.check_all();
                }
                Task::none()
            }
            MenuAction::Check => {
                if let Some(i) = self.state.cursor
                    && self.state.on_list()
                {
                    self.state.toggle(i);
                }
                Task::none()
            }
            MenuAction::Favorite => {
                let names = self.state.targets();
                let all = names.iter().all(|n| self.state.favorites.contains(n));
                for n in names {
                    if all {
                        self.state.favorites.remove(&n);
                    } else {
                        self.state.favorites.insert(n);
                    }
                }
                self.favorites_changed();
                Task::none()
            }
            MenuAction::Compare => self.update_inner(Message::Compare),
            MenuAction::Delete => {
                let names = self.state.deletable();
                self.delete(names)
            }
            MenuAction::Sidebar => {
                if self.window.0 >= WIDE {
                    self.config.sidebar = !self.config.sidebar;
                } else {
                    self.sidebar_over = !self.sidebar_over;
                }
                Task::none()
            }
            MenuAction::Larger => self.set_size(self.config.size + 4),
            MenuAction::Smaller => self.set_size(self.config.size.saturating_sub(4)),
            MenuAction::UsualSize => self.set_size(SIZE),
            MenuAction::Shortcuts => {
                self.toggle_drawer(Drawer::Shortcuts);
                Task::none()
            }
            MenuAction::About => {
                self.toggle_drawer(Drawer::About);
                Task::none()
            }
        }
    }

    fn toggle_drawer(&mut self, d: Drawer) {
        self.drawer = (self.drawer != Some(d)).then_some(d);
    }

    fn favorites_changed(&mut self) {
        self.config.favorites = self.state.favorites.iter().cloned().collect();
        self.config.save();
        self.state.rebuild();
    }

    /// Escape closes the top thing only.
    fn escape(&mut self, captured: bool) -> Task<Message> {
        // A row's menu closes itself on Escape and leaves the key to the window too.
        let row_menu = self
            .row_menu_closed
            .take()
            .is_some_and(|t| t.elapsed() < SAME_KEY);
        if self.menus.escape(captured) || row_menu {
            return Task::none();
        }
        if self.sidebar_over {
            self.sidebar_over = false;
        } else if self.drawer.is_some() {
            self.drawer = None;
        } else if !self.state.on_list() {
            return self.back();
        } else if !self.state.query.is_empty() || self.search_open {
            return self.update_inner(Message::SearchClear);
        } else if !self.state.checked().is_empty() {
            self.state.clear_checked();
        } else if self.state.page().is_some() {
            return self.back();
        }
        Task::none()
    }

    fn on_key(
        &mut self,
        key: Key,
        physical: keyboard::key::Physical,
        modifiers: Modifiers,
        repeat: bool,
        captured: bool,
    ) -> Task<Message> {
        if key == Key::Named(Named::Escape) {
            return if repeat {
                Task::none()
            } else {
                self.escape(captured)
            };
        }
        let bound = self
            .keybinds
            .iter()
            .find(|(kb, _)| kb.matches(modifiers, &key, Some(&physical)))
            .map(|(_, a)| *a);
        if let Some(a) = bound {
            // A text box that took the key wanted it for its text.
            let for_text = matches!(
                a,
                MenuAction::Check | MenuAction::Delete | MenuAction::SelectAll | MenuAction::Undo
            );
            let held = repeat && !matches!(a, MenuAction::Larger | MenuAction::Smaller);
            if held || captured && for_text {
                return Task::none();
            }
            return self.on_menu(a);
        }
        if !self.state.on_list() || !modifiers.is_empty() {
            return Task::none();
        }
        let page = (view::list_h(self) / view::row_h(self)).max(1.0) as isize;
        let by = match key {
            Key::Named(Named::ArrowUp) => -1,
            Key::Named(Named::ArrowDown) => 1,
            Key::Named(Named::PageUp) => -page,
            Key::Named(Named::PageDown) => page,
            Key::Named(Named::Home | Named::End) if !captured => {
                self.state.jump(key == Key::Named(Named::End));
                return self.follow_cursor();
            }
            Key::Named(Named::Enter) if repeat => return Task::none(),
            // A box or button that took the key does its own work, but for the search box: it opens a result.
            Key::Named(Named::Enter) if captured => {
                return cosmic::iced::widget::operation::is_focused(self.search_id.clone())
                    .map(|yes| cosmic::Action::App(Message::Enter(yes)));
            }
            Key::Named(Named::Enter) => return self.update_inner(Message::Enter(true)),
            _ => return Task::none(),
        };
        self.state.move_cursor(by);
        self.follow_cursor()
    }

    fn save(&mut self) {
        self.config.window = (self.window.0 as u32, self.window.1 as u32);
        self.config.save();
    }

    fn update_inner(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::None => {}
            Message::Menu(a) => return self.on_menu(a),
            Message::Surface(a) => self.menus.send(a),
            Message::Key {
                key,
                physical,
                modifiers,
                repeat,
                captured,
            } => return self.on_key(key, physical, modifiers, repeat, captured),
            Message::Modifiers(m) => self.modifiers = m,
            Message::Scale(s) => {
                self.scale = s.max(0.5);
            }
            Message::Focused => {
                if self.scanned {
                    return self.scan();
                }
            }
            Message::Scanned(families) => {
                let first = !self.scanned;
                self.scanned = true;
                self.pictures.forget_changed();
                self.state.set_families(Arc::unwrap_or_clone(families));
                self.arrived();
                if first {
                    cosmic_ext_log::debug!(
                        "fonts-read",
                        "{} families",
                        self.state.count(Place::All)
                    );
                }
                let show = match self.show.take() {
                    Some(name) => self.show_font(name),
                    None => Task::none(),
                };
                let added = self.show_added();
                let scale = match self.core.main_window_id() {
                    Some(id) => {
                        window::scale_factor(id).map(|s| cosmic::Action::App(Message::Scale(s)))
                    }
                    None => Task::none(),
                };
                return Task::batch([show, added, scale]);
            }
            Message::ScanFailed => {
                for name in std::mem::take(&mut self.arriving) {
                    self.installing.remove(&name);
                }
                cosmic_ext_log::error!("fonts-unreadable", "The fonts could not be read");
                self.scanned = true;
            }
            Message::Picture(d) => {
                let was = self.pictures.is_offline();
                self.pictures.done(d);
                if self.pictures.is_offline() && !self.again {
                    self.again = true;
                    let again = after(
                        pictures::AGAIN + Duration::from_secs(1),
                        Message::SamplesAgain,
                    );
                    let toast = if was {
                        Task::none()
                    } else {
                        self.toast(fl!("toast-offline"))
                    };
                    return Task::batch([again, toast]);
                }
            }
            Message::SamplesAgain => self.again = false,
            Message::Enter(open) => {
                let first =
                    (!self.state.query.is_empty() && !self.state.rows().is_empty()).then_some(0);
                if open
                    && self.state.on_list()
                    && let Some(i) = self.state.cursor.or(first)
                {
                    return self.open_row(i);
                }
            }
            Message::Look(n) => {
                if n == self.look {
                    self.google_text = self.sample().to_string();
                }
            }
            Message::Go(place) => return self.go(place),
            Message::Back => return self.back(),
            Message::Search(q) => {
                self.search_open &= !q.is_empty();
                // The results are in the list.
                while !q.is_empty() && !self.state.on_list() {
                    self.state.back();
                }
                self.state.search(q);
                return self.list_changed();
            }
            Message::SearchClear => {
                self.search_open = false;
                self.state.query.clear();
                self.state.rebuild();
                return self.list_changed();
            }
            Message::FocusSearch => return widget::text_input::focus(self.search_id.clone()),
            Message::SetKind(k) => {
                self.state.kind = k;
                self.state.rebuild();
                return self.list_changed();
            }
            Message::SetSort(i) => {
                self.state
                    .set_sort([Sort::Popular, Sort::New, Sort::Name][i.min(2)]);
                self.state.cursor = None;
                return self.list_changed();
            }
            Message::SetScript(i) => {
                self.state.script = i
                    .checked_sub(1)
                    .and_then(|i| words::SCRIPTS.get(i))
                    .map(|s| s.0.to_string());
                self.state.rebuild();
                return self.list_changed();
            }
            Message::Sample(t) => {
                self.config.sample = t.replace(['\n', '\r'], " ");
                self.look += 1;
                return after(TYPING, Message::Look(self.look));
            }
            Message::Size(s) => return self.set_size(s),
            Message::Scrolled(v) => {
                self.offset = v.absolute_offset().y;
                let height = v.bounds().height;
                // Less room, as when the bar for checked fonts comes: the cursor's row stays in view.
                let less = height < std::mem::replace(&mut self.list_seen, height);
                if less
                    && let Some(y) = self
                        .state
                        .cursor
                        .and_then(|i| reveal(i, self.offset, height, view::row_h(self)))
                {
                    return self.scroll_to(y);
                }
            }
            Message::PageScrolled(v) => self.page_offset = v.absolute_offset().y,
            Message::Hover(i, true) => self.hover = Some(i),
            // The next row can report first.
            Message::Hover(i, false) => {
                if self.hover == Some(i) {
                    self.hover = None;
                }
            }
            Message::Characters(name, all) => {
                // The page can be another one by now.
                if matches!(self.state.page(), Some(Page::Font { name: open, .. }) if *open == name)
                {
                    self.chars = (name, all);
                }
            }
            Message::Press(i) => {
                if self.modifiers.control() {
                    self.state.toggle(i);
                } else if self.modifiers.shift() {
                    self.state.check_to(i);
                } else {
                    return self.open_row(i);
                }
            }
            Message::Check(i) => self.state.toggle(i),
            Message::ContextRow(i) => self.state.right_click(i),
            Message::RowMenuClosed => self.row_menu_closed = Some(Instant::now()),
            Message::ClearChecked => self.state.clear_checked(),
            Message::Favorite(name) => {
                if !self.state.favorites.remove(&name) {
                    self.state.favorites.insert(name);
                }
                self.favorites_changed();
            }
            Message::Delete(names) => return self.delete(names),
            Message::Deleted(what, Ok(gone)) => {
                self.state.clear_checked();
                let toast = self.undo_toast(
                    fl!("toast-deleted", what = what.clone()),
                    Step::Deleted { what, gone },
                );
                return Task::batch([toast, self.scan()]);
            }
            Message::Deleted(what, Err(kind)) => {
                cosmic_ext_log::error!(
                    "font-delete-failed",
                    "A font could not be deleted: {kind:?}"
                );
                return self.toast(fl!("toast-delete-failed", what = what));
            }
            Message::Compare => {
                if self.state.can_compare() {
                    self.state.compare();
                    return self.after_open();
                }
            }
            Message::CompareOpen(name) => {
                if let Some(Page::Compare { google, .. }) = self.state.page() {
                    let google = *google;
                    self.state.open_page(Page::Font { name, google });
                    return self.after_open();
                }
            }
            Message::CompareWithout(name) => {
                if let Some(Page::Compare { names, google }) = self.state.page() {
                    let google = *google;
                    let left: Vec<String> = names.iter().filter(|n| **n != name).cloned().collect();
                    self.state.back();
                    if left.len() > 1 {
                        self.state.open_page(Page::Compare {
                            names: left,
                            google,
                        });
                    }
                }
            }
            Message::SetTab(t) => {
                self.tab = t;
                let read = if t == Tab::Characters {
                    self.read_characters()
                } else {
                    Task::none()
                };
                return Task::batch([self.page_to_top(), read]);
            }
            Message::CopyChar(c) => {
                let toast = self.toast(fl!("copied", c = c.to_string()));
                return Task::batch([cosmic::iced::clipboard::write(c.to_string()), toast]);
            }
            Message::AddFiles(files) => return self.add(files),
            Message::Dragged(over) => self.dragged = over,
            Message::Dropped(list) => {
                self.dragged = false;
                return self.add(dropped(&list));
            }
            Message::AddDone { added, bad } => {
                // The files a person chose are shown; an installed Google font stays where it was asked for.
                self.added = added.families.first().cloned();
                return self.after_adding(added, bad);
            }
            Message::Install(name) => {
                if !self.installing.insert(name.clone()) {
                    return Task::none();
                }
                let (net, fonts) = (self.net.clone(), self.folders.fonts());
                let failed = Message::InstallDone(name.clone(), Err(NetError::Unreadable));
                return aside_or(failed, move || {
                    let done = catalog::download(&*net, &name, &|_, _| {}).map(|files| {
                        let (texts, fonts_in): (Vec<_>, Vec<_>) = files
                            .into_iter()
                            .map(|f| Incoming {
                                name: f.name,
                                bytes: f.bytes,
                            })
                            .partition(|f| f.name.ends_with(".txt"));
                        install::add(&fonts_in, texts.first(), &fonts)
                    });
                    Message::InstallDone(name, done)
                });
            }
            Message::InstallDone(name, done) => {
                // A written font goes on "Installing" until it has been found again.
                if done.as_ref().is_ok_and(|a| !a.families.is_empty()) {
                    self.arriving.push(name.clone());
                } else {
                    self.installing.remove(&name);
                }
                return match done {
                    Ok(added) => self.after_adding(added, Unusable::default()),
                    Err(e) => {
                        cosmic_ext_log::error!(
                            "download-failed",
                            "A font from Google could not be added: {e:?}"
                        );
                        self.toast(if e == NetError::Offline {
                            fl!("toast-offline")
                        } else {
                            fl!("toast-add-failed", what = name)
                        })
                    }
                };
            }
            Message::Undo(id) => return self.undo(id),
            Message::Undone(what, lost) => {
                let toast = if lost > 0 {
                    self.toast(fl!("toast-back-failed", n = lost))
                } else {
                    self.toast(fl!("toast-undone", what = what))
                };
                return Task::batch([toast, self.scan()]);
            }
            Message::TakenBack(what, failed) => {
                let toast = match failed {
                    Some(kind) => {
                        cosmic_ext_log::error!(
                            "font-restore-failed",
                            "A font could not be taken back: {kind:?}"
                        );
                        self.toast(fl!("toast-delete-failed", what = what))
                    }
                    None => Task::none(),
                };
                return Task::batch([toast, self.scan()]);
            }
            Message::Stored(list, fresh) => {
                let here = list.is_some();
                if let Some(l) = list {
                    self.state.set_catalog(Arc::unwrap_or_clone(l));
                    self.list = List::Here;
                }
                if !(here && fresh) {
                    let fetch = self.fetch_list();
                    if here {
                        self.list = List::Here;
                    }
                    return fetch;
                }
            }
            Message::List(Ok(l)) => {
                self.state.set_catalog(Arc::unwrap_or_clone(l));
                self.list = List::Here;
                cosmic_ext_log::debug!(
                    "catalog-read",
                    "{} families at Google",
                    self.state.catalog_len()
                );
            }
            Message::List(Err(e)) => {
                cosmic_ext_log::warning!(
                    "catalog-failed",
                    "Google's list could not be read: {e:?}"
                );
                self.list = if self.state.catalog_len() > 0 {
                    List::Here
                } else {
                    List::Failed
                };
            }
            Message::Retry => return self.fetch_list(),
            Message::CloseToast(id) => self.notes.remove(id),
            Message::CloseDrawer => self.drawer = None,
            Message::Open(url) => {
                return aside(move || {
                    let _ = std::process::Command::new("xdg-open").arg(url).status();
                    Message::None
                });
            }
        }
        Task::none()
    }
}

/// The files in a `text/uri-list`.
fn dropped(list: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(list)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| url::Url::parse(l.trim()).ok()?.to_file_path().ok())
        .collect()
}

/// Asks for font files.
async fn choose() -> Vec<PathBuf> {
    use cosmic::dialog::file_chooser::{self, FileFilter};
    let kinds = ["ttf", "otf", "ttc", "otc", "zip"].iter().fold(
        FileFilter::new(&fl!("open-types")),
        |f, e| {
            f.glob(&format!("*.{e}"))
                .glob(&format!("*.{}", e.to_uppercase()))
        },
    );
    let got = file_chooser::open::Dialog::new()
        .title(fl!("open-title"))
        .filter(kinds)
        .open_files()
        .await;
    match got {
        Ok(r) => r
            .urls()
            .iter()
            .filter_map(|u| u.to_file_path().ok())
            .collect(),
        Err(_) => Vec::new(),
    }
}

impl cosmic::Application for App {
    type Executor = cosmic::executor::Default;
    type Flags = Cli;
    type Message = Message;
    const APP_ID: &'static str = crate::APP_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(mut core: Core, flags: Cli) -> (Self, Task<Message>) {
        crate::fl::init();
        core.set_header_title(String::new());
        // The sidebar is the app's own. libcosmic keeps 15 px at the left for its navigation bar, even an empty one.
        core.nav_bar_set_toggled(false);
        core.set_keyboard_nav(true);
        let config = Config::load();
        let folders = Folders::of_user().unwrap_or(Folders {
            home: PathBuf::from("/"),
            data: PathBuf::from("/nonexistent"),
            cache: PathBuf::from("/nonexistent"),
        });
        let net = pictures::web();
        let (menus, menu_actions) = Menus::new("typecase-menu");
        let mut state = State::default();
        state.favorites = config.favorites.iter().cloned().collect();
        state.go(config.place);
        let binds = keybinds();
        let mut app = App {
            core,
            pictures: Pictures::start(net.clone(), folders.cache.clone()),
            folders,
            state,
            net,
            list: List::NotAsked,
            scanned: false,
            google_text: String::new(),
            installing: HashSet::new(),
            arriving: Vec::new(),
            installed_at: HashMap::new(),
            hover: None,
            offset: 0.0,
            list_seen: f32::MAX,
            added: None,
            page_offset: 0.0,
            tab: Tab::Styles,
            window: (config.window.0 as f32, config.window.1 as f32),
            scale: 1.0,
            sidebar_over: false,
            drawer: None,
            about: crate::help::about(),
            notes: Notes::new(Message::CloseToast),
            dragged: false,
            row_menu_closed: None,
            said_restart: false,
            menus,
            menu_keys: crate::help::menu_keys(&binds),
            keybinds: binds,
            modifiers: Modifiers::default(),
            steps: Vec::new(),
            next_step: 0,
            look: 0,
            again: false,
            search_open: false,
            search_id: widget::Id::new("typecase-search"),
            list_id: widget::Id::new("typecase-list"),
            page_id: widget::Id::new("typecase-page"),
            scripts: std::iter::once(fl!("any-script"))
                .chain(words::SCRIPTS.iter().map(|s| s.1.to_string()))
                .collect(),
            sorts: vec![fl!("sort-popular"), fl!("sort-new"), fl!("sort-name")],
            chars: Default::default(),
            show: None,
            config,
        };
        app.google_text = app.sample().to_string();
        let list = if app.config.place == Place::Google {
            app.stored()
        } else {
            Task::none()
        };
        let asked = app.command(flags.command, flags.args);
        let tasks = Task::batch([menu_actions, app.scan(), list, asked]);
        (app, tasks)
    }

    fn header_start(&self) -> Vec<Element<'_, Message>> {
        view::header_start(self)
    }

    fn header_center(&self) -> Vec<Element<'_, Message>> {
        view::header_center(self)
    }

    fn header_end(&self) -> Vec<Element<'_, Message>> {
        view::header_end(self)
    }

    fn on_window_resize(&mut self, id: window::Id, width: f32, height: f32) {
        if self.core.main_window_id() == Some(id) {
            self.window = (width, height);
            self.look();
        }
    }

    // The colors are the new ones only after this call, and every message but a few asks for pictures.
    fn system_theme_update(&mut self, _: &[&'static str], _: &Colors) -> Task<Message> {
        cosmic::task::message(cosmic::Action::App(Message::None))
    }

    fn on_app_exit(&mut self) -> Option<Message> {
        self.save();
        None
    }

    fn on_close_requested(&self, id: window::Id) -> Option<Message> {
        self.menus.closed(id);
        (self.core.main_window_id() == Some(id)).then_some(Message::Menu(MenuAction::Quit))
    }

    fn dbus_activation(&mut self, msg: cosmic::dbus_activation::Message) -> Task<Message> {
        if let cosmic::dbus_activation::Details::ActivateAction { action, args } = msg.msg {
            let command = match action.as_str() {
                "add" => Command::Add,
                "show" => Command::Show,
                _ => return Task::none(),
            };
            let task = self.command(Some(command), args);
            self.look();
            return task;
        }
        Task::none()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            event::listen_with(|e, status, _| {
                let captured = status == event::Status::Captured;
                match e {
                    IcedEvent::Keyboard(keyboard::Event::KeyPressed {
                        key,
                        physical_key,
                        modifiers,
                        repeat,
                        ..
                    }) => {
                        // A character a text box took is not ours.
                        let typed =
                            captured && !modifiers.control() && !matches!(key, Key::Named(_));
                        (!typed).then_some(Message::Key {
                            key,
                            physical: physical_key,
                            modifiers,
                            repeat,
                            captured,
                        })
                    }
                    IcedEvent::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                        Some(Message::Modifiers(m))
                    }
                    IcedEvent::Window(window::Event::Focused) => Some(Message::Focused),
                    _ => None,
                }
            }),
            pictures::results().map(Message::Picture),
            crate::rescaled().map(Message::Scale),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let quiet = matches!(
            message,
            Message::Picture(_) | Message::Hover(..) | Message::Modifiers(_) | Message::Surface(_)
        );
        let task = self.update_inner(message);
        if !quiet {
            self.look();
        }
        task
    }

    fn view(&self) -> Element<'_, Message> {
        drawer::with(
            widget::toaster(
                &self.notes.toasts,
                widget::dnd_destination(
                    view::drop_area(view::content(self), self.dragged),
                    vec![std::borrow::Cow::Borrowed("text/uri-list")],
                )
                // The dragged files stay where they are.
                .action(DndAction::Copy)
                .preferred_action(DndAction::Copy)
                .on_enter(|_, _, _| Message::Dragged(true))
                .on_leave(|| Message::Dragged(false))
                .on_finish(|_, data, _, _, _| Message::Dropped(data)),
            ),
            self.drawer.map(|d| crate::help::drawer(self, d)),
            drawer::place(self.window.0, BESIDE_DRAWER),
        )
    }
}

impl App {
    fn command(&mut self, command: Option<Command>, args: Vec<String>) -> Task<Message> {
        match command {
            Some(Command::Add) => self.add(args.into_iter().map(PathBuf::from).collect()),
            Some(Command::Show) => {
                let name = args.into_iter().next();
                if self.scanned
                    && name
                        .as_ref()
                        .is_some_and(|n| self.state.family(n).is_some())
                {
                    return self.show_font(name.unwrap_or_default());
                }
                self.show = name;
                if self.scanned {
                    self.scan()
                } else {
                    Task::none()
                }
            }
            None => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_files_are_found_in_their_list() {
        let list = b"# from Files\r\nfile:///home/a/My%20Font.ttf\r\nhttps://example.com/x.ttf\r\n";
        assert_eq!(dropped(list), [PathBuf::from("/home/a/My Font.ttf")]);
    }
}
