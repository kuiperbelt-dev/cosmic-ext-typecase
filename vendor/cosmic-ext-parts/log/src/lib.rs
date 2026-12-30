// SPDX-License-Identifier: MIT

//! Lines for the system log, each with a level, the program's name and a fixed name for its kind.
//!
//! ```no_run
//! cosmic_ext_log::start("cosmic-ext-calendar", env!("CARGO_PKG_VERSION"));
//! cosmic_ext_log::error!("sync-failed", "Calendar sync failed: no answer, {} tries", 3);
//! ```
//!
//! Lines go to systemd's journal through its socket. Where there is none (a Flatpak, another system),
//! and when standard error is a terminal, they are printed there with their time in UTC. Debug lines
//! are written only with `KUIPERBELT_LOG=debug`. For test runs, `KUIPERBELT_LOG=stderr` prints every
//! line, debug included, and sends nothing to the journal. A process that has not called [`start`],
//! such as a test run, sends nothing there either. Nothing here blocks, fails or panics.
//!
//! Never log names, titles, paths, addresses or contents.

use std::fmt::Arguments;
use std::io::{IsTerminal, Write};
use std::os::unix::net::UnixDatagram;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SOCKET: &str = "/run/systemd/journal/socket";
/// Characters of one line; the rest is cut off.
const LONGEST: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// Something the person asked for or counts on did not happen.
    Error = 3,
    /// It went on, but not as it should.
    Warning = 4,
    /// A rare fact that dates a story.
    Info = 6,
    /// Only while looking for a fault.
    Debug = 7,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
            Self::Debug => "debug",
        }
    }
}

struct Log {
    program: &'static str,
    journal: Option<UnixDatagram>,
    print: bool,
    debug: bool,
}

static LOG: OnceLock<Log> = OnceLock::new();

impl Log {
    fn new(program: &'static str) -> Self {
        let asked = std::env::var_os("KUIPERBELT_LOG").unwrap_or_default();
        let journal = UnixDatagram::unbound().ok().filter(|socket| {
            asked != "stderr"
                && socket.set_nonblocking(true).is_ok()
                && socket.connect(SOCKET).is_ok()
        });
        Self {
            program,
            print: journal.is_none() || std::io::stderr().is_terminal(),
            journal,
            debug: asked == "debug" || asked == "stderr",
        }
    }

    fn write(&self, level: Level, kind: &str, text: &str) {
        let sent = self
            .journal
            .as_ref()
            .is_some_and(|socket| socket.send(&entry(self.program, level, kind, text)).is_ok());
        if self.print || !sent {
            let _ = writeln!(
                std::io::stderr(),
                "{} {} {}: {text}",
                utc(SystemTime::now()),
                self.program,
                level.word()
            );
        }
    }
}

/// Call first in `main`: names the program in the log, notes its start, and logs a crash of any thread
/// by its place in the code.
pub fn start(program: &'static str, version: &str) {
    if name(program) {
        crate::info!("started", "Started, version {version}");
    }
}

/// [`start`] for a program that runs often and briefly, such as the client behind a shortcut: its start
/// is noted only at debug level.
pub fn start_quietly(program: &'static str, version: &str) {
    if name(program) {
        crate::debug!("started", "Started, version {version}");
    }
}

/// False: already named.
fn name(program: &'static str) -> bool {
    if LOG.set(Log::new(program)).is_err() {
        return false;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info
            .location()
            .map_or_else(String::new, |l| format!(" at {}:{}", l.file(), l.line()));
        crate::error!("internal-fault", "Internal fault{place}");
        // The panic's own words may hold private text, and standard error often ends in the system log.
        if std::io::stderr().is_terminal() || LOG.get().is_some_and(|log| log.debug) {
            before(info);
        }
    }));
    true
}

/// Use the macros [`error!`], [`warning!`], [`info!`] and [`debug!`].
#[doc(hidden)]
pub fn line(level: Level, kind: &'static str, text: Arguments) {
    // Every program calls `start` first, so a process without a name is a test run: standard error only.
    // It is not kept, so that a line ahead of `start` does not take the name's place.
    let unnamed;
    let log = match LOG.get() {
        Some(log) => log,
        None => {
            unnamed = Log {
                journal: None,
                print: true,
                ..Log::new(env!("CARGO_PKG_NAME"))
            };
            &unnamed
        }
    };
    if level == Level::Debug && !log.debug {
        return;
    }
    log.write(level, kind, &one_line(&text.to_string()));
}

#[macro_export]
macro_rules! error {
    ($kind:literal, $($text:tt)+) => { $crate::line($crate::Level::Error, $kind, format_args!($($text)+)) };
}
#[macro_export]
macro_rules! warning {
    ($kind:literal, $($text:tt)+) => { $crate::line($crate::Level::Warning, $kind, format_args!($($text)+)) };
}
#[macro_export]
macro_rules! info {
    ($kind:literal, $($text:tt)+) => { $crate::line($crate::Level::Info, $kind, format_args!($($text)+)) };
}
#[macro_export]
macro_rules! debug {
    ($kind:literal, $($text:tt)+) => { $crate::line($crate::Level::Debug, $kind, format_args!($($text)+)) };
}

/// Line breaks would start a new field in the journal.
fn one_line(text: &str) -> String {
    text.chars()
        .take(LONGEST)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// The journal's own form: one `FIELD=value` per line.
fn entry(program: &str, level: Level, kind: &str, text: &str) -> Vec<u8> {
    format!(
        "PRIORITY={}\nSYSLOG_IDENTIFIER={program}\nKUIPERBELT_KIND={kind}\nMESSAGE={text}\n",
        level as u8
    )
    .into_bytes()
}

/// `2026-12-29T22:08:30.123Z`.
fn utc(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let (days, seconds) = (since.as_secs() / 86400, since.as_secs() % 86400);
    // Days to a date with years that begin in March, so the leap day comes last.
    let z = days + 719_468;
    let (era, day) = (z / 146_097, z % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let in_year = day - (365 * year + year / 4 - year / 100);
    let march = (5 * in_year + 2) / 153;
    let month = if march < 10 { march + 3 } else { march - 9 };
    format!(
        "{:04}-{month:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        era * 400 + year + u64::from(month <= 2),
        in_year - (153 * march + 2) / 5 + 1,
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        since.subsec_millis()
    )
}
