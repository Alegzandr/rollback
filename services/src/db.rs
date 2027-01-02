//! The library: which files Rollback created, and what the user did with them.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Serialize, de::DeserializeOwned};

use crate::probe::Media;

/// One entry per version, applied in order. Never change an entry that was released: add one.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE clips (
        id INTEGER PRIMARY KEY,
        app TEXT NOT NULL,
        taken_at INTEGER NOT NULL,      -- When the shortcut was pressed, in Unix milliseconds.
        duration REAL NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        fps REAL NOT NULL,
        codec TEXT NOT NULL,
        hdr INTEGER NOT NULL,
        audio_tracks INTEGER NOT NULL,
        favorite INTEGER NOT NULL DEFAULT 0
    ) STRICT;
    CREATE INDEX clips_by_time ON clips (taken_at);

    -- A clip and its exports. A clip has exactly one file without a destination: itself.
    CREATE TABLE files (
        id INTEGER PRIMARY KEY,
        clip_id INTEGER NOT NULL REFERENCES clips (id) ON DELETE CASCADE,
        destination TEXT,
        folder TEXT NOT NULL,
        name TEXT NOT NULL,
        size INTEGER NOT NULL,
        UNIQUE (folder, name)
    ) STRICT;
    CREATE INDEX files_by_clip ON files (clip_id);

    -- Files still to move. The new name is chosen before the copy, so that a cut can be resumed.
    CREATE TABLE moves (
        file_id INTEGER PRIMARY KEY REFERENCES files (id) ON DELETE CASCADE,
        folder TEXT NOT NULL,
        name TEXT
    ) STRICT;

    -- Originals of the files that were copied, to delete.
    CREATE TABLE leftovers (path TEXT PRIMARY KEY) STRICT;

    CREATE TABLE memory (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
",
    "
    -- Exports are gone: a clip is a single file.
    DELETE FROM files WHERE destination IS NOT NULL;
    ALTER TABLE files DROP COLUMN destination;
    -- The user kept a moment of the recording, which is now the whole clip.
    ALTER TABLE clips ADD COLUMN adjusted INTEGER NOT NULL DEFAULT 0;
",
    "
    -- Files already exported, to give them again. They belong to the user, who may change or delete them.
    CREATE TABLE exports (
        path TEXT PRIMARY KEY,
        clip_id INTEGER NOT NULL REFERENCES clips (id) ON DELETE CASCADE,
        recipe TEXT NOT NULL,           -- Everything that decided of the content.
        stamp TEXT NOT NULL             -- Of the file as it was written.
    ) STRICT;
    CREATE INDEX exports_by_clip ON exports (clip_id);
",
    "
    -- The user deleted it: hidden, until its file goes to the recycle bin.
    ALTER TABLE clips ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0;
",
    "
    -- What the user did with clips that left, in case their file comes back.
    CREATE TABLE gone (
        name TEXT NOT NULL,
        size INTEGER NOT NULL,
        favorite INTEGER NOT NULL,
        adjusted INTEGER NOT NULL,
        PRIMARY KEY (name, size)
    ) STRICT;
",
];

pub struct Db(Connection);

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub id: i64,
    pub app: String,
    pub taken_at: i64,
    pub media: Media,
    pub favorite: bool,
    pub folder: PathBuf,
    pub name: String,
    /// What is left is the moment that the user kept.
    pub adjusted: bool,
    /// Bytes.
    pub size: u64,
}

impl Clip {
    pub fn path(&self) -> PathBuf {
        self.folder.join(&self.name)
    }

    /// The folder of its previews. Another one once adjusted: those of the recording may still be
    /// in the making, and must never show again.
    pub fn preview(&self) -> String {
        if self.adjusted { format!("{}-{:.0}", self.id, self.media.duration * 1000.0) } else { self.id.to_string() }
    }
}

/// A clip that is not in the library yet.
pub struct NewClip<'a> {
    pub path: &'a Path,
    pub app: &'a str,
    pub taken_at: i64,
    pub media: &'a Media,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClipFile {
    pub id: i64,
    pub clip_id: i64,
    pub folder: PathBuf,
    pub name: String,
    pub size: u64,
}

impl ClipFile {
    pub fn path(&self) -> PathBuf {
        self.folder.join(&self.name)
    }

    fn read(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get("id")?,
            clip_id: row.get("clip_id")?,
            folder: PathBuf::from(row.get::<_, String>("folder")?),
            name: row.get("name")?,
            size: row.get::<_, i64>("size")? as u64,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    pub file: ClipFile,
    pub folder: PathBuf,
    /// Chosen when the copy started.
    pub name: Option<String>,
}

const SELECT_CLIPS: &str = "
    SELECT c.*, f.folder, f.name, f.size FROM clips c JOIN files f ON f.clip_id = c.id";

fn read_clip(row: &Row) -> rusqlite::Result<Clip> {
    Ok(Clip {
        id: row.get("id")?,
        app: row.get("app")?,
        taken_at: row.get("taken_at")?,
        media: Media {
            duration: row.get("duration")?,
            width: row.get("width")?,
            height: row.get("height")?,
            fps: row.get("fps")?,
            codec: row.get("codec")?,
            hdr: row.get("hdr")?,
            audio_tracks: row.get::<_, i64>("audio_tracks")? as usize,
            // Read from the file when needed: there is one per second.
            key_frames: Vec::new(),
        },
        favorite: row.get("favorite")?,
        folder: PathBuf::from(row.get::<_, String>("folder")?),
        name: row.get("name")?,
        adjusted: row.get("adjusted")?,
        size: row.get::<_, i64>("size")? as u64,
    })
}

/// Paths come from Windows's own folders and from config.toml, which is text.
fn text(path: &Path) -> Result<&str> {
    path.to_str().with_context(|| format!("path that is not text: {}", path.display()))
}

fn folder_and_name(path: &Path) -> Result<(&str, &str)> {
    let folder = path.parent().context("a file without a folder")?;
    Ok((text(folder)?, path.file_name().and_then(|name| name.to_str()).context("a file without a name")?))
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path).with_context(|| format!("opening {}", path.display()))?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        connection.busy_timeout(Duration::from_secs(5))?;
        // Writes go to a log first: a power cut never leaves a broken library.
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.pragma_update(None, "foreign_keys", true)?;
        let version: usize = connection.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))? as usize;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(version) {
            let change = connection.transaction()?;
            change.execute_batch(migration)?;
            change.pragma_update(None, "user_version", index as i64 + 1)?;
            change.commit()?;
        }
        Ok(Self(connection))
    }

    pub fn add_clip(&mut self, clip: &NewClip) -> Result<i64> {
        let (folder, name) = folder_and_name(clip.path)?;
        let media = clip.media;
        let change = self.0.transaction()?;
        // Never the number of a clip that left: its pictures could show again under the new one.
        let id: i64 = change.query_row(
            "SELECT 1 + MAX((SELECT IFNULL(MAX(id), 0) FROM clips),
                            IFNULL((SELECT CAST(value AS INTEGER) FROM memory WHERE key = 'last_clip'), 0))",
            [],
            |row| row.get(0),
        )?;
        change.execute("INSERT OR REPLACE INTO memory (key, value) VALUES ('last_clip', ?1)", [id.to_string()])?;
        change.execute(
            "INSERT INTO clips (id, app, taken_at, duration, width, height, fps, codec, hdr, audio_tracks)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                clip.app,
                clip.taken_at,
                media.duration,
                media.width,
                media.height,
                media.fps,
                media.codec,
                media.hdr,
                media.audio_tracks as i64
            ],
        )?;
        change.execute(
            "INSERT INTO files (clip_id, folder, name, size) VALUES (?1, ?2, ?3, ?4)",
            params![id, folder, name, clip.size as i64],
        )?;
        // The same file as before: its name holds the second it was taken, and its size tells a moment
        // from the whole recording.
        let file = params![name, clip.size as i64, id];
        change.execute(
            "UPDATE clips SET favorite = gone.favorite, adjusted = gone.adjusted
             FROM gone WHERE gone.name = ?1 AND gone.size = ?2 AND clips.id = ?3",
            file,
        )?;
        change.execute("DELETE FROM gone WHERE name = ?1 AND size = ?2", params![name, clip.size as i64])?;
        change.commit()?;
        Ok(id)
    }

    /// The file of the clip now only holds the moment that the user kept.
    pub fn set_adjusted(&mut self, clip_id: i64, duration: f64, size: u64) -> Result<()> {
        let change = self.0.transaction()?;
        change.execute("UPDATE clips SET adjusted = 1, duration = ?2 WHERE id = ?1", params![clip_id, duration])?;
        change.execute("UPDATE files SET size = ?2 WHERE clip_id = ?1", params![clip_id, size as i64])?;
        change.commit()?;
        Ok(())
    }

    /// From the most recent to the oldest, without those that the user deleted.
    pub fn clips(&self) -> Result<Vec<Clip>> {
        let mut query = self
            .0
            .prepare_cached(&format!("{SELECT_CLIPS} WHERE c.deleted = 0 ORDER BY c.taken_at DESC, c.id DESC"))?;
        Ok(query.query_map([], read_clip)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn clip(&self, id: i64) -> Result<Option<Clip>> {
        let mut query = self.0.prepare_cached(&format!("{SELECT_CLIPS} WHERE c.id = ?1"))?;
        Ok(query.query_row([id], read_clip).optional()?)
    }

    pub fn has_file(&self, path: &Path) -> Result<bool> {
        let (folder, name) = folder_and_name(path)?;
        let mut query = self.0.prepare_cached("SELECT 1 FROM files WHERE folder = ?1 AND name = ?2")?;
        Ok(query.exists([folder, name])?)
    }

    pub fn files(&self) -> Result<Vec<ClipFile>> {
        let mut query = self.0.prepare_cached("SELECT * FROM files ORDER BY clip_id, id")?;
        Ok(query.query_map([], ClipFile::read)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Hides clips, or brings them back.
    pub fn set_deleted(&mut self, ids: &[i64], deleted: bool) -> Result<()> {
        let change = self.0.transaction()?;
        for id in ids {
            change.execute("UPDATE clips SET deleted = ?2 WHERE id = ?1", params![id, deleted])?;
        }
        change.commit()?;
        Ok(())
    }

    /// The clips that the user deleted, whose file is still there.
    pub fn deleted(&self) -> Result<Vec<Clip>> {
        let mut query = self.0.prepare_cached(&format!("{SELECT_CLIPS} WHERE c.deleted = 1"))?;
        Ok(query.query_map([], read_clip)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Its star and its state are kept aside, for a file that the user puts back.
    pub fn remove_clip(&mut self, id: i64) -> Result<()> {
        let change = self.0.transaction()?;
        change.execute(
            "INSERT OR REPLACE INTO gone (name, size, favorite, adjusted)
             SELECT f.name, f.size, c.favorite, c.adjusted FROM clips c JOIN files f ON f.clip_id = c.id
             WHERE c.id = ?1 AND (c.favorite OR c.adjusted)",
            [id],
        )?;
        change.execute("DELETE FROM clips WHERE id = ?1", [id])?;
        change.commit()?;
        Ok(())
    }

    pub fn set_favorite(&self, id: i64, favorite: bool) -> Result<bool> {
        Ok(self.0.execute("UPDATE clips SET favorite = ?2 WHERE id = ?1", params![id, favorite])? > 0)
    }

    pub fn recall<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let mut query = self.0.prepare_cached("SELECT value FROM memory WHERE key = ?1")?;
        let value: Option<String> = query.query_row([key], |row| row.get(0)).optional()?;
        // Written by another version, it may not be understood: as if it were absent.
        Ok(value.and_then(|value| serde_json::from_str(&value).ok()))
    }

    pub fn remember(&self, key: &str, value: &impl Serialize) -> Result<()> {
        self.0.execute(
            "INSERT INTO memory (key, value) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = excluded.value",
            [key, &serde_json::to_string(value)?],
        )?;
        Ok(())
    }

    pub fn forget(&self, key: &str) -> Result<()> {
        self.0.execute("DELETE FROM memory WHERE key = ?1", [key])?;
        Ok(())
    }

    pub fn add_export(&self, clip_id: i64, recipe: &str, path: &Path, stamp: &str) -> Result<()> {
        self.0.execute(
            "INSERT OR REPLACE INTO exports (path, clip_id, recipe, stamp) VALUES (?1, ?2, ?3, ?4)",
            params![text(path)?, clip_id, recipe, stamp],
        )?;
        Ok(())
    }

    /// The files made from this clip with this recipe, and their stamps.
    pub fn exports(&self, clip_id: i64, recipe: &str) -> Result<Vec<(PathBuf, String)>> {
        let mut query = self.0.prepare_cached("SELECT path, stamp FROM exports WHERE clip_id = ?1 AND recipe = ?2")?;
        let exports = query.query_map(params![clip_id, recipe], |row| {
            Ok((PathBuf::from(row.get::<_, String>("path")?), row.get("stamp")?))
        })?;
        Ok(exports.collect::<rusqlite::Result<_>>()?)
    }

    /// Asks for these files to go to other folders.
    pub fn plan_moves(&mut self, moves: &[(i64, PathBuf)]) -> Result<()> {
        let change = self.0.transaction()?;
        for (file_id, folder) in moves {
            change.execute(
                "INSERT OR REPLACE INTO moves (file_id, folder) VALUES (?1, ?2)",
                params![file_id, text(folder)?],
            )?;
        }
        change.commit()?;
        Ok(())
    }

    /// What is left to move, one whole clip after the other, from the most recent.
    pub fn moves(&self) -> Result<Vec<Move>> {
        let mut query = self.0.prepare_cached(
            "SELECT f.*, m.folder AS new_folder, m.name AS new_name
             FROM moves m JOIN files f ON f.id = m.file_id JOIN clips c ON c.id = f.clip_id
             ORDER BY c.taken_at DESC, c.id",
        )?;
        let moves = query.query_map([], |row| {
            Ok(Move {
                file: ClipFile::read(row)?,
                folder: PathBuf::from(row.get::<_, String>("new_folder")?),
                name: row.get("new_name")?,
            })
        })?;
        Ok(moves.collect::<rusqlite::Result<_>>()?)
    }

    pub fn name_move(&self, file_id: i64, name: &str) -> Result<()> {
        self.0.execute("UPDATE moves SET name = ?2 WHERE file_id = ?1", params![file_id, name])?;
        Ok(())
    }

    pub fn drop_move(&self, file_id: i64) -> Result<()> {
        self.0.execute("DELETE FROM moves WHERE file_id = ?1", [file_id])?;
        Ok(())
    }

    pub fn drop_moves(&self) -> Result<()> {
        self.0.execute("DELETE FROM moves", [])?;
        Ok(())
    }

    /// The file is now at its new place. `leftover` tells that the original has to be deleted.
    pub fn finish_move(&mut self, file: &ClipFile, new: &Path, leftover: bool) -> Result<()> {
        let (folder, name) = folder_and_name(new)?;
        let old = file.path();
        let change = self.0.transaction()?;
        change.execute("UPDATE files SET folder = ?2, name = ?3 WHERE id = ?1", params![file.id, folder, name])?;
        change.execute("DELETE FROM moves WHERE file_id = ?1", [file.id])?;
        if leftover {
            change.execute("INSERT OR REPLACE INTO leftovers (path) VALUES (?1)", [text(&old)?])?;
        }
        change.commit()?;
        Ok(())
    }

    pub fn leftovers(&self) -> Result<Vec<PathBuf>> {
        let mut query = self.0.prepare_cached("SELECT path FROM leftovers")?;
        Ok(query.query_map([], |row| row.get::<_, String>(0).map(PathBuf::from))?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn drop_leftover(&self, path: &Path) -> Result<()> {
        self.0.execute("DELETE FROM leftovers WHERE path = ?1", [text(path)?])?;
        Ok(())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn memory() -> Db {
        Db::prepare(Connection::open_in_memory().unwrap()).unwrap()
    }

    pub fn add(db: &mut Db, path: &str, taken_at: i64, size: u64) -> i64 {
        let media = Media { duration: 300.0, width: 1920, height: 1080, fps: 82.5, ..Media::default() };
        db.add_clip(&NewClip { path: Path::new(path), app: "CS2", taken_at, media: &media, size }).unwrap()
    }

    #[test]
    fn clips_go_from_the_most_recent() {
        let mut db = memory();
        let (old, new) = (add(&mut db, "/clips/a.mp4", 1, 10), add(&mut db, "/clips/b.mp4", 2, 20));
        let clips = db.clips().unwrap();
        assert_eq!(
            clips.iter().map(|c| (c.id, c.size, c.adjusted)).collect::<Vec<_>>(),
            [(new, 20, false), (old, 10, false)]
        );
        assert_eq!(clips[1].path(), Path::new("/clips/a.mp4"));
        assert_eq!(clips[1].media.fps, 82.5);

        db.set_adjusted(new, 30.0, 2).unwrap();
        let clip = db.clip(new).unwrap().unwrap();
        assert_eq!((clip.adjusted, clip.media.duration, clip.size), (true, 30.0, 2));

        assert!(db.set_favorite(new, true).unwrap());
        assert!(!db.set_favorite(99, true).unwrap());
        assert!(db.clip(new).unwrap().unwrap().favorite);

        db.remove_clip(old).unwrap();
        assert_eq!(db.files().unwrap().len(), 1);
        assert!(!db.has_file(Path::new("/clips/a.mp4")).unwrap());
    }

    #[test]
    fn a_file_that_comes_back_has_its_star() {
        let mut db = memory();
        let moment = add(&mut db, "/clips/a.mp4", 1, 10);
        db.set_favorite(moment, true).unwrap();
        db.set_adjusted(moment, 30.0, 2).unwrap();
        db.remove_clip(moment).unwrap();
        let state = |db: &Db, id| db.clip(id).unwrap().map(|clip| (clip.favorite, clip.adjusted));
        // The recording that the moment came from is another file.
        let recording = add(&mut db, "/clips/a.mp4", 1, 10);
        assert_eq!(state(&db, recording), Some((false, false)));
        db.remove_clip(recording).unwrap();
        let back = add(&mut db, "/other/a.mp4", 1, 2);
        assert_eq!(state(&db, back), Some((true, true)));
        // Only what it was when it last left.
        db.set_favorite(back, false).unwrap();
        db.remove_clip(back).unwrap();
        let again = add(&mut db, "/clips/a.mp4", 1, 2);
        assert_eq!(state(&db, again), Some((false, true)));
    }

    #[test]
    fn a_number_is_never_given_twice() {
        let mut db = memory();
        let (first, last) = (add(&mut db, "/clips/a.mp4", 1, 10), add(&mut db, "/clips/b.mp4", 2, 10));
        db.remove_clip(last).unwrap();
        let next = add(&mut db, "/clips/c.mp4", 3, 10);
        assert!(first < last && last < next);
        for id in [first, next] {
            db.remove_clip(id).unwrap();
        }
        assert!(next < add(&mut db, "/clips/d.mp4", 4, 10));
    }

    #[test]
    fn a_library_with_exports_is_understood() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(MIGRATIONS[0]).unwrap();
        connection.pragma_update(None, "user_version", 1).unwrap();
        let clip = "INSERT INTO clips VALUES (1, 'cs2', 1, 300, 1920, 1080, 60, 'av1', 0, 2, 0);
            INSERT INTO files VALUES (1, 1, NULL, '/clips', 'a.mp4', 10), (2, 1, 'discord', '/clips/Exports', 'a.mp4', 5)";
        connection.execute_batch(clip).unwrap();
        let clips = Db::prepare(connection).unwrap().clips().unwrap();
        assert_eq!(clips.iter().map(|c| (c.path(), c.size)).collect::<Vec<_>>(), [("/clips/a.mp4".into(), 10)]);
    }

    #[test]
    fn things_are_remembered() {
        let db = memory();
        assert_eq!(db.recall::<u32>("a").unwrap(), None);
        db.remember("a", &3).unwrap();
        db.remember("a", &4).unwrap();
        assert_eq!(db.recall::<u32>("a").unwrap(), Some(4));
        assert_eq!(db.recall::<String>("a").unwrap(), None);
        db.forget("a").unwrap();
        assert_eq!(db.recall::<u32>("a").unwrap(), None);
    }
}
