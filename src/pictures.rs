//! Samples as pictures: drawn on threads of their own, kept while there is room. Samples of Google's fonts are
//! fetched first, and their small font files kept in the cache folder.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime};

use cosmic::iced::Subscription;
use cosmic::widget::image::Handle;
use futures::channel::mpsc;
use typecase_core::catalog;
use typecase_core::net::{Fetch, NetError, Web};
use typecase_core::sample::{self, Ask};

/// The most the kept pictures may take, and the small font files on disk.
const BUDGET: usize = 64 << 20;
const DISK_BUDGET: u64 = 100 << 20;
/// A sample that could not be fetched is tried again after this.
pub const AGAIN: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    File(PathBuf, u32),
    Google { name: String, italic: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    /// One line, as wide as it gets.
    Line,
    /// Wrapped at this many pixels.
    Wrapped(u32),
    /// Each character in a cell of the line height.
    Cells,
}

/// What a picture shows. Sizes are in real pixels, in tenths where they need not be whole.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub source: Source,
    pub weight: u16,
    pub text: String,
    pub shape: Shape,
    pub size: u32,
    pub line: u32,
    pub color: [u8; 3],
}

#[derive(Clone, Debug)]
pub struct Shown {
    pub handle: Handle,
    pub width: u32,
    pub height: u32,
    /// The font lacks the letters that were asked for, and shows some of its own.
    pub other: bool,
}

#[derive(Clone, Debug)]
pub struct Done {
    key: Key,
    /// When the font file was last changed, before it was read.
    time: Option<SystemTime>,
    got: Result<Shown, Failed>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failed {
    Offline,
    /// It will not work the next time either.
    ForGood,
}

struct Kept {
    shown: Shown,
    used: u64,
    time: Option<SystemTime>,
}

struct Miss {
    why: Failed,
    at: Instant,
    time: Option<SystemTime>,
}

type Queue = Arc<(Mutex<VecDeque<Key>>, Condvar)>;

pub struct Pictures {
    kept: HashMap<Key, Kept>,
    bytes: usize,
    turn: u64,
    failed: HashMap<Key, Miss>,
    /// Handed to a thread and not back yet.
    busy: HashSet<Key>,
    draw: Queue,
    fetch: Queue,
}

static RESULTS: Mutex<Option<mpsc::UnboundedReceiver<Done>>> = Mutex::new(None);

impl Pictures {
    pub fn start(net: Arc<dyn Fetch>, cache: PathBuf) -> Pictures {
        let (tx, rx) = mpsc::unbounded();
        *RESULTS.lock().expect("results lock") = Some(rx);
        let (draw, fetch) = (Queue::default(), Queue::default());
        for (queue, threads) in [(&draw, 3), (&fetch, 6)] {
            for n in 0..threads {
                let (queue, tx) = (queue.clone(), tx.clone());
                let (net, cache) = (net.clone(), cache.clone());
                std::thread::Builder::new()
                    .name(format!("sample-{n}"))
                    .spawn(move || {
                        loop {
                            let key = {
                                let mut q = queue.0.lock().expect("queue lock");
                                loop {
                                    match q.pop_front() {
                                        Some(k) => break k,
                                        None => q = queue.1.wait(q).expect("queue wait"),
                                    }
                                }
                            };
                            let time = file_time(&key);
                            // A font file can be broken in ways the drawing code does not expect.
                            let got =
                                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                                    picture(&key, &*net, &cache)
                                }))
                                .unwrap_or(Err(Failed::ForGood));
                            if tx.unbounded_send(Done { key, time, got }).is_err() {
                                return;
                            }
                        }
                    })
                    .expect("a sample thread starts");
            }
        }
        let folder = cache.join("samples");
        std::thread::spawn(move || prune(&folder, DISK_BUDGET));
        Pictures {
            kept: HashMap::new(),
            bytes: 0,
            turn: 0,
            failed: HashMap::new(),
            busy: HashSet::new(),
            draw,
            fetch,
        }
    }

    pub fn get(&self, key: &Key) -> Option<&Shown> {
        self.kept.get(key).map(|k| &k.shown)
    }

    /// The last try gave no picture: the font is broken, Google has no sample of it, or there is no connection.
    pub fn is_missing(&self, key: &Key) -> bool {
        self.failed.contains_key(key)
    }

    /// The last try found no connection.
    pub fn is_offline(&self) -> bool {
        self.failed.values().any(|m| m.why == Failed::Offline)
    }

    /// What is in view now. It replaces what still waits: samples that have scrolled away are not drawn.
    pub fn want(&mut self, keys: Vec<Key>) {
        self.turn += 1;
        for queue in [&self.draw, &self.fetch] {
            for left in queue.0.lock().expect("queue lock").drain(..) {
                self.busy.remove(&left);
            }
        }
        let (mut draw, mut fetch) = (VecDeque::new(), VecDeque::new());
        for key in keys {
            if let Some(k) = self.kept.get_mut(&key) {
                k.used = self.turn;
                continue;
            }
            let again = self
                .failed
                .get(&key)
                .is_none_or(|m| m.why == Failed::Offline && m.at.elapsed() > AGAIN);
            if again && !self.busy.contains(&key) {
                match key.source {
                    Source::File(..) => draw.push_back(key),
                    Source::Google { .. } => fetch.push_back(key),
                }
            }
        }
        for (queue, new) in [(&self.draw, draw), (&self.fetch, fetch)] {
            self.busy.extend(new.iter().cloned());
            *queue.0.lock().expect("queue lock") = new;
            queue.1.notify_all();
        }
    }

    pub fn done(&mut self, d: Done) {
        self.busy.remove(&d.key);
        match d.got {
            Ok(shown) => {
                self.failed.retain(|_, m| m.why == Failed::ForGood);
                self.bytes += size(&shown);
                let old = self.kept.insert(
                    d.key,
                    Kept {
                        shown,
                        used: self.turn,
                        time: d.time,
                    },
                );
                self.bytes -= old.map_or(0, |o| size(&o.shown));
                self.make_room();
            }
            Err(f) => {
                self.failed.insert(
                    d.key,
                    Miss {
                        why: f,
                        at: Instant::now(),
                        time: d.time,
                    },
                );
            }
        }
    }

    /// Forgets what is known of font files that are other ones by now, or gone.
    pub fn forget_changed(&mut self) {
        let mut times: HashMap<PathBuf, Option<SystemTime>> = HashMap::new();
        let mut same = |key: &Key, time: Option<SystemTime>| match &key.source {
            Source::File(p, _) => {
                *times.entry(p.clone()).or_insert_with(|| file_time(key)) == time && time.is_some()
            }
            Source::Google { .. } => true,
        };
        self.kept.retain(|key, k| same(key, k.time));
        self.failed.retain(|key, m| same(key, m.time));
        self.bytes = self.kept.values().map(|k| size(&k.shown)).sum();
    }

    /// Lets go of the pictures that were not in view for longest. Those in view stay.
    fn make_room(&mut self) {
        if self.bytes <= BUDGET {
            return;
        }
        let mut old: Vec<(u64, Key)> = self
            .kept
            .iter()
            .filter(|(_, k)| k.used < self.turn)
            .map(|(key, k)| (k.used, key.clone()))
            .collect();
        old.sort_by_key(|(used, _)| *used);
        for (_, key) in old {
            if self.bytes <= BUDGET * 3 / 4 {
                break;
            }
            if let Some(k) = self.kept.remove(&key) {
                self.bytes -= size(&k.shown);
            }
        }
    }
}

fn file_time(key: &Key) -> Option<SystemTime> {
    match &key.source {
        Source::File(p, _) => std::fs::metadata(p).ok()?.modified().ok(),
        Source::Google { .. } => None,
    }
}

fn size(s: &Shown) -> usize {
    s.width as usize * s.height as usize * 4
}

pub fn results() -> Subscription<Done> {
    Subscription::run_with(1u8, |_| {
        RESULTS
            .lock()
            .expect("results lock")
            .take()
            .expect("the threads started")
    })
}

fn picture(key: &Key, net: &dyn Fetch, cache: &Path) -> Result<Shown, Failed> {
    let (bytes, index) = match &key.source {
        Source::File(path, index) => (std::fs::read(path).map_err(|_| Failed::ForGood)?, *index),
        Source::Google { name, italic } => (
            small_font(name, (key.weight, *italic), &key.text, net, cache)?,
            0,
        ),
    };
    let text = match (&key.source, key.shape) {
        (Source::File(..), Shape::Line | Shape::Wrapped(_)) => {
            sample::text_for(&bytes, index, &key.text)
        }
        _ => key.text.clone(),
    };
    let other = text != key.text;
    let ask = Ask {
        font: Arc::new(bytes),
        index,
        weight: key.weight,
        text,
        size: key.size as f32 / 10.0,
        line: key.line as f32 / 10.0,
        width: match key.shape {
            Shape::Wrapped(w) => Some(w as f32),
            _ => None,
        },
        color: key.color,
    };
    let p = match key.shape {
        Shape::Cells => sample::draw_cells(&ask),
        _ => sample::draw(&ask),
    }
    .ok_or(Failed::ForGood)?;
    Ok(Shown {
        width: p.width,
        height: p.height,
        handle: Handle::from_rgba(p.width, p.height, p.rgba),
        other,
    })
}

/// The font with the letters of `text`, from the cache folder or from Google.
fn small_font(
    name: &str,
    style: (u16, bool),
    text: &str,
    net: &dyn Fetch,
    cache: &Path,
) -> Result<Vec<u8>, Failed> {
    let mut letters: Vec<char> = text.chars().collect();
    letters.sort_unstable();
    letters.dedup();
    let mut hash = std::hash::DefaultHasher::new();
    (name, style, letters).hash(&mut hash);
    let folder = cache.join("samples");
    let file = folder.join(format!("{:016x}.ttf", hash.finish()));
    if let Ok(bytes) = std::fs::read(&file)
        && sample::is_font(&bytes)
    {
        return Ok(bytes);
    }
    let bytes = catalog::sample(net, name, style, text).map_err(|e| match e {
        NetError::Offline | NetError::Status(429 | 500..) => Failed::Offline,
        _ => Failed::ForGood,
    })?;
    if !sample::is_font(&bytes) {
        return Err(Failed::ForGood);
    }
    keep(&file, &bytes);
    Ok(bytes)
}

/// Writes a file of the cache whole or not at all. When it fails, the thing is fetched again next time.
pub fn keep(file: &Path, bytes: &[u8]) {
    let aside = file.with_extension(format!("{:?}.part", std::thread::current().id()));
    let _ = file
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&aside, bytes))
        .and_then(|()| std::fs::rename(&aside, file));
}

/// Deletes the oldest files until the folder is within `most` bytes.
fn prune(folder: &Path, most: u64) {
    let Ok(list) = std::fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = list
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    files.sort();
    let mut all: u64 = files.iter().map(|f| f.1).sum();
    for (_, len, path) in files {
        if all <= most {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            all -= len;
        }
    }
}

/// The real network.
pub fn web() -> Arc<dyn Fetch> {
    Arc::new(Web::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cache_folder_loses_its_oldest_files_first() {
        let dir = tempfile::tempdir().unwrap();
        for (i, name) in ["old", "middle", "new"].iter().enumerate() {
            let f = std::fs::File::create(dir.path().join(name)).unwrap();
            f.set_len(100).unwrap();
            f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(i as u64 * 1000 + 1000))
                .unwrap();
        }
        prune(dir.path(), 250);
        assert!(!dir.path().join("old").exists());
        assert!(dir.path().join("middle").exists() && dir.path().join("new").exists());
    }

    fn caveat() -> Vec<u8> {
        include_bytes!("../crates/typecase-core/tests/fixtures/Caveat.ttf").to_vec()
    }

    struct Counting(Mutex<Vec<String>>, Result<Vec<u8>, NetError>);
    impl Fetch for Counting {
        fn get(&self, url: &str, _: u64) -> Result<Vec<u8>, NetError> {
            self.0.lock().unwrap().push(url.into());
            if url.contains("googleapis") {
                return Ok(b"src: url(https://fonts.gstatic.com/x)".to_vec());
            }
            self.1.clone()
        }
    }

    #[test]
    fn a_sample_is_fetched_once_for_texts_with_the_same_letters() {
        let dir = tempfile::tempdir().unwrap();
        let net = Counting(Mutex::default(), Ok(caveat()));
        let get = |text| small_font("Lato", (400, false), text, &net, dir.path()).unwrap();
        assert_eq!(get("abba"), caveat());
        assert_eq!(get("bab"), caveat());
        assert_eq!(
            net.0.lock().unwrap().len(),
            2,
            "one style sheet and one font"
        );
        get("abc");
        assert_eq!(net.0.lock().unwrap().len(), 4);
    }

    #[test]
    fn what_is_still_in_view_is_drawn_when_asked_for_again() {
        let dir = tempfile::tempdir().unwrap();
        let net = Arc::new(Counting(Mutex::default(), Err(NetError::Offline)));
        let mut p = Pictures::start(net, dir.path().into());
        let mut results = RESULTS.lock().unwrap().take().unwrap();
        let font = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/crates/typecase-core/tests/fixtures/Caveat.ttf"
        );
        let keys: Vec<Key> = (0..40)
            .map(|n| Key {
                source: Source::File(font.into(), 0),
                weight: 400,
                text: format!("{n} fox"),
                shape: Shape::Line,
                size: 320,
                line: 480,
                color: [0; 3],
            })
            .collect();
        for _ in 0..5 {
            p.want(keys.clone());
        }
        let end = Instant::now() + Duration::from_secs(20);
        while keys.iter().any(|k| p.get(k).is_none()) && Instant::now() < end {
            match results.try_recv() {
                Ok(d) => p.done(d),
                Err(_) => std::thread::sleep(Duration::from_millis(2)),
            }
        }
        assert_eq!(keys.iter().filter(|k| p.get(k).is_none()).count(), 0);
        assert!(p.busy.is_empty());
    }

    #[test]
    fn a_sample_that_is_no_font_is_not_kept_and_a_spoiled_one_is_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        let get = |answer: &[u8]| {
            let net = Counting(Mutex::default(), Ok(answer.to_vec()));
            small_font("Lato", (400, false), "a", &net, dir.path())
        };
        assert_eq!(get(b"sorry"), Err(Failed::ForGood));
        assert_eq!(get(&caveat()), Ok(caveat()));
        let list = std::fs::read_dir(dir.path().join("samples")).unwrap();
        for f in list.flatten() {
            std::fs::write(f.path(), "").unwrap();
        }
        assert_eq!(get(&caveat()), Ok(caveat()));
    }

    fn still(files: &[PathBuf], bytes_each: u32) -> Pictures {
        let mut p = Pictures {
            kept: HashMap::new(),
            bytes: 0,
            turn: 0,
            failed: HashMap::new(),
            busy: HashSet::new(),
            draw: Queue::default(),
            fetch: Queue::default(),
        };
        for f in files {
            p.turn += 1;
            let key = key_of(f);
            let time = file_time(&key);
            let got = Ok(Shown {
                handle: Handle::from_bytes(Vec::new()),
                width: bytes_each / 4,
                height: 1,
                other: false,
            });
            p.done(Done { key, time, got });
        }
        p
    }

    fn key_of(file: &Path) -> Key {
        Key {
            source: Source::File(file.into(), 0),
            weight: 400,
            text: "a".into(),
            shape: Shape::Line,
            size: 320,
            line: 480,
            color: [0; 3],
        }
    }

    #[test]
    fn a_font_file_that_changed_is_drawn_anew() {
        let dir = tempfile::tempdir().unwrap();
        let files = ["same", "changed", "gone"].map(|n| dir.path().join(n));
        files.iter().for_each(|f| std::fs::write(f, "a").unwrap());
        let mut p = still(&files, 400);
        std::fs::File::options()
            .write(true)
            .open(&files[1])
            .and_then(|f| f.set_modified(SystemTime::UNIX_EPOCH))
            .unwrap();
        std::fs::remove_file(&files[2]).unwrap();
        p.forget_changed();
        let here = files.each_ref().map(|f| p.get(&key_of(f)).is_some());
        assert_eq!((here, p.bytes), ([true, false, false], 400));
    }

    #[test]
    fn the_pictures_seen_last_are_kept() {
        let files: Vec<PathBuf> = (0..10).map(|n| format!("/{n}").into()).collect();
        let p = still(&files, BUDGET as u32 / 8);
        assert!(p.bytes <= BUDGET);
        assert!(p.get(&key_of(&files[0])).is_none());
        assert!(p.get(&key_of(&files[9])).is_some());
    }

    #[test]
    fn a_missing_connection_is_not_kept() {
        let dir = tempfile::tempdir().unwrap();
        let net = Counting(Mutex::default(), Err(NetError::Offline));
        let got = small_font("Lato", (400, false), "a", &net, dir.path());
        assert_eq!(got, Err(Failed::Offline));
        assert!(!dir.path().join("samples").exists());
    }
}
