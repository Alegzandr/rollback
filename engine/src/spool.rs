//! The last minutes on the disk instead of in memory, for those who ask for it.
//!
//! OBS's own buffer only holds memory. In this mode it keeps a few seconds, and every packet it sees comes
//! here. Groups of pictures go to the disk one by one, a second each, from a thread of their own: nothing that
//! makes the video ever waits for the disk. Until a group is written, it is in memory, and can be saved from there.

use std::{
    collections::VecDeque,
    fs::{self, File, OpenOptions},
    io,
    os::windows::fs::{FileExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
};

use anyhow::{Context, Result, ensure};
use windows::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;

use crate::{save::RESERVE, system};

/// The disk gives room back one file at a time: the smaller they are, the less it holds for nothing.
const FILE_BYTES: u64 = 256 * 1024 * 1024;

/// What may wait for the disk, in memory. A disk that is this far behind cannot follow.
const MAX_WAITING: u64 = 512 * 1024 * 1024;

/// What a file needs to know of a packet, as OBS gave it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packet {
    /// `None` for the pictures.
    pub track: Option<u32>,
    pub pts: i64,
    pub dts: i64,
    pub dts_us: i64,
    /// Of `pts` and `dts`, per second.
    pub timebase: i64,
    pub size: usize,
    pub key_frame: bool,
}

/// What a closed group holds: its packets, and their bytes one after the other.
#[derive(Clone)]
pub struct Group {
    pub packets: Arc<Vec<Packet>>,
    body: Arc<Body>,
}

impl Group {
    pub fn read(&self) -> Result<Arc<Waiting>> {
        let (file, offset, size) = match &*lock(&self.body.0) {
            Place::Memory(bytes) => return Ok(bytes.clone()),
            Place::Disk { file, offset, size } => (file.clone(), *offset, *size),
        };
        let mut bytes = vec![0; size];
        let mut done = 0;
        while done < size {
            let read = file.seek_read(&mut bytes[done..], offset + done as u64).context("reading the buffer")?;
            ensure!(read > 0, "the buffer on the disk is cut");
            done += read;
        }
        Ok(Arc::new(Waiting { bytes, counter: None }))
    }
}

struct Body(Mutex<Place>);

enum Place {
    Memory(Arc<Waiting>),
    /// The file leaves the disk with the last group it holds.
    Disk {
        file: Arc<File>,
        offset: u64,
        size: usize,
    },
}

/// Bytes in memory, counted as long as they are there for the disk.
pub struct Waiting {
    pub bytes: Vec<u8>,
    counter: Option<Arc<State>>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        if let Some(counter) = &self.counter {
            counter.waiting.fetch_sub(self.bytes.len() as u64, Ordering::Relaxed);
        }
    }
}

#[derive(Default)]
struct State {
    waiting: AtomicU64,
    /// Full, too slow or gone.
    failed: AtomicBool,
}

pub struct Spool {
    groups: VecDeque<Group>,
    /// The group that the encoder is making.
    packets: Vec<Packet>,
    bytes: Vec<u8>,
    writer: Sender<Weak<Body>>,
    state: Arc<State>,
}

impl Spool {
    pub fn start(folder: PathBuf) -> Self {
        let (writer, groups) = channel();
        let state = Arc::new(State::default());
        let shared = state.clone();
        thread::spawn(move || {
            if let Err(error) = write_groups(&folder, &groups) {
                log::warn!("The buffer cannot stay on the disk: {error:#}");
                shared.failed.store(true, Ordering::Relaxed);
            }
        });
        Self { groups: VecDeque::new(), packets: Vec::new(), bytes: Vec::new(), writer, state }
    }

    /// Takes each encoded packet. `groups`: how many of them, the newest included, still belong to the buffer.
    pub fn add(&mut self, packet: Packet, bytes: &[u8], groups: usize) {
        if self.has_failed() {
            return;
        }
        if packet.key_frame && !self.packets.is_empty() {
            let next = Vec::with_capacity(self.bytes.len());
            self.close(next);
        }
        self.packets.push(packet);
        self.bytes.extend_from_slice(bytes);
        while self.groups.len() + 1 > groups && self.groups.pop_front().is_some() {}
    }

    fn close(&mut self, next: Vec<u8>) {
        let bytes = std::mem::replace(&mut self.bytes, next);
        let packets = Arc::new(std::mem::take(&mut self.packets));
        let size = bytes.len() as u64;
        let waiting = self.state.waiting.fetch_add(size, Ordering::Relaxed) + size;
        let bytes = Arc::new(Waiting { bytes, counter: Some(self.state.clone()) });
        let body = Arc::new(Body(Mutex::new(Place::Memory(bytes))));
        // Fails when the writer stopped, which said so.
        let _ = self.writer.send(Arc::downgrade(&body));
        self.groups.push_back(Group { packets, body });
        if waiting > MAX_WAITING {
            log::warn!("The disk is too slow for the buffer");
            self.state.failed.store(true, Ordering::Relaxed);
        }
    }

    /// The disk is full, too slow or gone. Nothing enters any more.
    pub fn has_failed(&self) -> bool {
        self.state.failed.load(Ordering::Relaxed)
    }

    /// Everything up to now. The groups stay readable after they left the buffer.
    pub fn groups(&self) -> Vec<Group> {
        let bytes = Arc::new(Waiting { bytes: self.bytes.clone(), counter: None });
        let body = Arc::new(Body(Mutex::new(Place::Memory(bytes))));
        let last = Group { packets: Arc::new(self.packets.clone()), body };
        self.groups.iter().cloned().chain([last]).collect()
    }

    /// Bytes that are not on the disk yet.
    pub fn memory(&self) -> u64 {
        self.state.waiting.load(Ordering::Relaxed) + self.bytes.len() as u64
    }
}

/// Ends with the buffer. What left it before its turn is never written.
fn write_groups(folder: &Path, groups: &Receiver<Weak<Body>>) -> Result<()> {
    fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    let (mut current, mut end, mut number) = (None, 0, 0);
    for body in groups {
        let Some(body) = body.upgrade() else { continue };
        // Lets go of the lock at once: a clip may be reading it, and its place changes below.
        let bytes = match &*lock(&body.0) {
            Place::Memory(bytes) => bytes.clone(),
            Place::Disk { .. } => continue,
        };
        let file = match &current {
            Some(file) if end < FILE_BYTES => Arc::clone(file),
            _ => {
                let free = system::free_space(folder)?;
                ensure!(free >= RESERVE + FILE_BYTES, "the disk is almost full");
                (end, number) = (0, number + 1);
                Arc::new(create(&folder.join(format!("{}-{number}", std::process::id())))?)
            }
        };
        let size = bytes.bytes.len();
        write_at(&file, &bytes.bytes, end).context("writing the buffer")?;
        *lock(&body.0) = Place::Disk { file: file.clone(), offset: end, size };
        end += size as u64;
        current = Some(file);
    }
    Ok(())
}

/// Windows deletes it with its last handle, even when this program is ended by force.
fn create(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(true).custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0).open(path)
}

fn write_at(file: &File, mut bytes: &[u8], mut offset: u64) -> io::Result<()> {
    while !bytes.is_empty() {
        let written = file.seek_write(bytes, offset)?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[written..];
        offset += written as u64;
    }
    Ok(())
}

/// What a power cut left there.
pub fn clean(folder: &Path) {
    if folder.exists()
        && let Err(error) = fs::remove_dir_all(folder)
    {
        log::warn!("An old buffer stays in {}: {error}", folder.display());
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn packet(second: i64, key_frame: bool) -> Packet {
        Packet { track: None, pts: second, dts: second, dts_us: second * 1_000_000, timebase: 1, size: 3, key_frame }
    }

    fn files(folder: &Path) -> usize {
        fs::read_dir(folder).map_or(0, Iterator::count)
    }

    fn wait_until(what: &str, done: impl Fn() -> bool) {
        for _ in 0..500 {
            if done() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("never: {what}");
    }

    #[test]
    fn the_last_groups_come_back_from_the_disk() {
        let folder = std::env::temp_dir().join(format!("rollback-spool-{}", std::process::id()));
        let mut spool = Spool::start(folder.clone());
        for second in 0..10u8 {
            spool.add(packet(second.into(), true), &[second; 3], 4);
            spool.add(packet(second.into(), false), &[second + 100; 3], 4);
        }
        // Only the group in the making has no place on the disk.
        wait_until("written", || spool.memory() == 6);
        let groups = spool.groups();
        let read = |group: &Group| group.read().unwrap().bytes.clone();
        assert_eq!(groups.len(), 4);
        assert_eq!(read(&groups[0]), [6, 6, 6, 106, 106, 106]);
        assert_eq!(read(&groups[3]), [9, 9, 9, 109, 109, 109]);
        assert_eq!(groups[0].packets[..], [packet(6, true), packet(6, false)]);

        // A clip being written keeps the file, and nothing else does.
        drop(spool);
        assert_eq!(read(&groups[1]), [7, 7, 7, 107, 107, 107]);
        drop(groups);
        wait_until("deleted", || files(&folder) == 0);
        clean(&folder);
        assert!(!folder.exists());
    }

    #[test]
    fn a_folder_that_cannot_be_used_is_reported() {
        let file = std::env::temp_dir().join(format!("rollback-spool-file-{}", std::process::id()));
        fs::write(&file, "").unwrap();
        let mut spool = Spool::start(file.clone());
        wait_until("reported", || spool.has_failed());
        spool.add(packet(0, true), &[0; 3], 4);
        assert_eq!(spool.memory(), 0);
        fs::remove_file(file).unwrap();
    }
}
