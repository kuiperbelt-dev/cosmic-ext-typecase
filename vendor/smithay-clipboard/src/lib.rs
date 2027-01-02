//! Smithay Clipboard
//!
//! Provides access to the Wayland clipboard for gui applications. The user
//! should have surface around.

#![deny(clippy::all, clippy::if_not_else, clippy::enum_glob_use)]
use std::borrow::Cow;
use std::ffi::c_void;
use std::io::Result;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sctk::reexports::calloop::channel::{self, Sender};
use sctk::reexports::client::backend::Backend;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::Connection;

#[cfg(feature = "dnd")]
pub mod dnd;
pub mod mime;
mod state;
pub mod text;
mod wait;
mod worker;

use mime::{AllowedMimeTypes, AsMimeTypes, MimeType};
use state::Target;
use text::Text;

pub type SimpleClipboard = Clipboard<WlSurface>;

/// How long a read on the thread that owns the [`Clipboard`], which is the one that draws, waits in all for the
/// program that owns the selection.
pub const TIME_LIMIT: Duration = Duration::from_secs(1);

/// How long a read by [`load_elsewhere`] waits for the next byte.
pub const IDLE_LIMIT: Duration = Duration::from_secs(10);

/// The answer to a load, and how many bytes of it have come.
type Reply = (Receiver<Result<(Vec<u8>, MimeType)>>, Arc<AtomicUsize>);
type Ask = Box<dyn Fn(Cow<'static, [MimeType]>, Target) -> Reply + Send>;

/// Asks the newest clipboard's thread, from any thread.
static ASK: Mutex<Option<Ask>> = Mutex::new(None);

/// Loads from the clipboard without the [`Clipboard`], so a thread that draws nothing can wait.
/// `None` when the process has no Wayland clipboard.
pub fn load_elsewhere<D: AllowedMimeTypes>() -> Option<Result<D>> {
    let ask = ASK.lock().unwrap_or_else(|e| e.into_inner());
    let reply = ask.as_ref()?(D::allowed(), Target::Clipboard);
    drop(ask);
    let (reply, received) = reply;
    Some(answer(wait::while_it_comes(&reply, &received, IDLE_LIMIT)))
}

fn receive<D: TryFrom<(Vec<u8>, MimeType)>>((reply, _): Reply) -> Result<D> {
    answer(reply.recv_timeout(TIME_LIMIT))
}

fn answer<D: TryFrom<(Vec<u8>, MimeType)>>(
    waited: std::result::Result<Result<(Vec<u8>, MimeType)>, mpsc::RecvTimeoutError>,
) -> Result<D> {
    match waited {
        Ok(res) => res.and_then(|(data, mime)| {
            D::try_from((data, mime)).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "Failed to load data of the requested type.",
                )
            })
        }),
        Err(mpsc::RecvTimeoutError::Timeout) => Err(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "the clipboard's owner did not answer.",
        )),
        // The clipboard thread is dead, however we shouldn't crash downstream,
        // so propogating an error.
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err(std::io::Error::new(std::io::ErrorKind::Other, "clipboard is dead."))
        },
    }
}

fn ask<T>(
    sender: &Sender<worker::Command<T>>,
    allowed: Cow<'static, [MimeType]>,
    target: Target,
) -> Reply {
    // A channel for each load: a late answer goes nowhere instead of to the next one.
    let (reply_sender, reply) = mpsc::channel();
    let received = Arc::new(AtomicUsize::new(0));
    let _ =
        sender.send(worker::Command::Load(allowed, target, reply_sender, received.clone()));
    (reply, received)
}

/// Access to a Wayland clipboard.
pub struct Clipboard<T> {
    request_sender: Sender<worker::Command<T>>,
    request_receiver: Receiver<Result<(Vec<u8>, MimeType)>>,
    clipboard_thread: Option<std::thread::JoinHandle<()>>,
    connection: Connection,
}

impl<T: 'static + Send + Clone> Clipboard<T> {
    /// Creates new clipboard which will be running on its own thread with its
    /// own event queue to handle clipboard requests.
    ///
    /// # Safety
    ///
    /// `display` must be a valid `*mut wl_display` pointer, and it must remain
    /// valid for as long as `Clipboard` object is alive.
    pub unsafe fn new(display: *mut c_void) -> Self {
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let connection = Connection::from_backend(backend);

        // Create channel to send data to clipboard thread.
        let (request_sender, rx_chan) = channel::channel();
        // Create channel to get data from the clipboard thread.
        let (clipboard_reply_sender, request_receiver) = mpsc::channel();

        let name = String::from("smithay-clipboard");
        let clipboard_thread =
            worker::spawn(name, connection.clone(), rx_chan, clipboard_reply_sender);

        let sender = request_sender.clone();
        *ASK.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Box::new(move |allowed, target| ask(&sender, allowed, target)));

        Self { request_receiver, request_sender, clipboard_thread, connection }
    }

    /// Load custom clipboard data.
    ///
    /// Load the requested type from a clipboard on the last observed seat.
    pub fn load<D: AllowedMimeTypes + 'static>(&self) -> Result<D> {
        self.load_inner(Target::Clipboard, D::allowed())
    }

    /// Load clipboard data.
    ///
    /// Loads content from a clipboard on a last observed seat.
    pub fn load_text(&self) -> Result<String> {
        self.load::<Text>().map(|t| t.0)
    }

    /// Load custom primary clipboard data.
    ///
    /// Load the requested type from a primary clipboard on the last observed
    /// seat.
    pub fn load_primary<D: AllowedMimeTypes + 'static>(&self) -> Result<D> {
        self.load_inner(Target::Primary, D::allowed())
    }

    /// Load primary clipboard data.
    ///
    /// Loads content from a  primary clipboard on a last observed seat.
    pub fn load_primary_text(&self) -> Result<String> {
        self.load_primary::<Text>().map(|t| t.0)
    }

    /// Load clipboard data for sepecific mime types.
    ///
    /// Loads content from a  primary clipboard on a last observed seat.
    pub fn load_mime<D: TryFrom<(Vec<u8>, MimeType)>>(
        &self,
        allowed: impl Into<Cow<'static, [MimeType]>>,
    ) -> Result<D> {
        self.load_inner(Target::Clipboard, allowed).and_then(|d| {
            D::try_from(d).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "Failed to load data of the requested type.",
                )
            })
        })
    }

    /// Load primary clipboard data for specific mime types.
    ///
    /// Loads content from a  primary clipboard on a last observed seat.
    pub fn load_primary_mime<D: TryFrom<(Vec<u8>, MimeType)>>(
        &self,
        allowed: impl Into<Cow<'static, [MimeType]>>,
    ) -> Result<D> {
        self.load_inner(Target::Primary, allowed).and_then(|d| {
            D::try_from(d).map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "Failed to load data of the requested type.",
                )
            })
        })
    }

    /// Store custom data to a clipboard.
    ///
    /// Stores data of the provided type to a clipboard on a last observed seat.
    pub fn store<D: AsMimeTypes + Send + 'static>(&self, data: D) {
        self.store_inner(data, Target::Clipboard);
    }

    /// Store to a clipboard.
    ///
    /// Stores to a clipboard on a last observed seat.
    pub fn store_text<D: Into<String>>(&self, text: D) {
        self.store(Text(text.into()));
    }

    /// Store custom data to a primary clipboard.
    ///
    /// Stores data of the provided type to a primary clipboard on a last
    /// observed seat.
    pub fn store_primary<D: AsMimeTypes + Send + 'static>(&self, data: D) {
        self.store_inner(data, Target::Primary);
    }

    /// Store to a primary clipboard.
    ///
    /// Stores to a primary clipboard on a last observed seat.
    pub fn store_primary_text<D: Into<String>>(&self, text: D) {
        self.store_primary(Text(text.into()));
    }

    fn load_inner<D: TryFrom<(Vec<u8>, MimeType)> + 'static>(
        &self,
        target: Target,
        allowed: impl Into<Cow<'static, [MimeType]>>,
    ) -> Result<D> {
        receive(ask(&self.request_sender, allowed.into(), target))
    }

    fn store_inner<D: AsMimeTypes + Send + 'static>(&self, data: D, target: Target) {
        let request = worker::Command::Store(Box::new(data), target);
        let _ = self.request_sender.send(request);
    }
}

impl<T> Drop for Clipboard<T> {
    fn drop(&mut self) {
        // Shutdown smithay-clipboard.
        let _ = self.request_sender.send(worker::Command::Exit);
        if let Some(clipboard_thread) = self.clipboard_thread.take() {
            let _ = clipboard_thread.join();
        }
    }
}
