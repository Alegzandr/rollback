//! Runs the real services, and talks to them as the interface does.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Local};
use serde_json::{Value, json};

use crate::{
    Host, Options, Problem, Saved, Services, SoundDevices, Status,
    cleanup::GB,
    probe::probe,
    testing::{Folder, make_clip},
};

struct Desk {
    bin: PathBuf,
    free: Arc<AtomicU64>,
    /// 0: unplugged.
    disk: Arc<AtomicU32>,
    startup: AtomicBool,
}

impl Host for Desk {
    fn check_settings(&self, text: &str) -> Result<()> {
        ensure!(!text.contains("F12"), "refused");
        Ok(())
    }

    fn space(&self, folder: &Path) -> Result<(u64, u64)> {
        ensure!(folder.is_dir(), "no such folder");
        Ok((self.free.load(Ordering::Relaxed), 1000 * GB))
    }

    fn same_disk(&self, a: &Path, b: &Path) -> bool {
        use std::os::unix::fs::MetadataExt;
        fs::metadata(a).unwrap().dev() == fs::metadata(b).unwrap().dev()
    }

    fn disk(&self, _: &Path) -> Option<u32> {
        Some(self.disk.load(Ordering::Relaxed)).filter(|disk| *disk > 0)
    }

    fn recycle(&self, file: &Path) -> Result<()> {
        fs::rename(file, self.bin.join(file.file_name().context("no name")?))?;
        Ok(())
    }

    fn engine_memory(&self) -> u64 {
        60_000_000
    }

    fn sound_devices(&self) -> Result<SoundDevices> {
        Ok(SoundDevices::default())
    }

    fn preview_alert(&self, _: u32) {}

    fn starts_with_windows(&self) -> bool {
        self.startup.load(Ordering::Relaxed)
    }

    fn start_with_windows(&self, start: bool) -> Result<()> {
        self.startup.store(start, Ordering::Relaxed);
        Ok(())
    }
}

struct Desktop {
    folder: Folder,
    free: Arc<AtomicU64>,
    disk: Arc<AtomicU32>,
    services: Option<Services>,
}

impl Desktop {
    fn new(name: &str) -> Self {
        let folder = Folder::new(name);
        for part in ["data", "clips", "bin"] {
            fs::create_dir(folder.join(part)).unwrap();
        }
        let mut desktop = Self {
            folder,
            free: Arc::new(AtomicU64::new(500 * GB)),
            disk: Arc::new(AtomicU32::new(1)),
            services: None,
        };
        desktop.start();
        desktop
    }

    fn start(&mut self) {
        let options = Options {
            data_dir: self.folder.join("data"),
            default_folder: self.folder.join("clips"),
            ffmpeg: "ffmpeg".into(),
            pipe: self.folder.join("pipe").to_str().unwrap().into(),
        };
        let host = Desk {
            bin: self.folder.join("bin"),
            free: Arc::clone(&self.free),
            disk: Arc::clone(&self.disk),
            startup: true.into(),
        };
        self.services = Some(Services::start(options, host).unwrap());
    }

    fn services(&self) -> &Services {
        self.services.as_ref().unwrap()
    }

    fn connect(&self) -> Client {
        let start = Instant::now();
        loop {
            match UnixStream::connect(self.folder.join("pipe")) {
                Ok(stream) => {
                    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
                    return Client { reader: BufReader::new(stream), next: 0 };
                }
                Err(error) if start.elapsed() > Duration::from_secs(5) => panic!("{error}"),
                Err(_) => thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    /// Saves a clip as the engine does.
    fn save(&self, minute: u32) -> PathBuf {
        let path = self.folder.join("clips").join(format!("2026-12-28_20-{minute:02}-00_cs2.mp4"));
        make_clip(&path, 3, "320x180", 30);
        self.services().clip_saved(Saved {
            path: path.clone(),
            app: "cs2".into(),
            taken_at: at(minute),
            game_hidden: false,
        });
        path
    }

    fn game(&self, in_front: bool) {
        self.services().set_status(Status { game_in_front: in_front, ..Status::default() });
    }
}

fn at(minute: u32) -> DateTime<Local> {
    DateTime::from_timestamp(1_798_000_000 + i64::from(minute) * 60, 0).unwrap().into()
}

struct Client {
    reader: BufReader<UnixStream>,
    next: u64,
}

impl Client {
    fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let message = json!({ "id": self.next, "method": method, "params": params });
        self.reader.get_mut().write_all(format!("{message}\n").as_bytes()).unwrap();
        loop {
            let mut line = String::new();
            assert!(self.reader.read_line(&mut line).unwrap() > 0, "disconnected during {method}");
            let answer: Value = serde_json::from_str(&line).unwrap();
            if answer["id"] == self.next {
                let error = answer["error"]["code"].as_str().map(str::to_owned);
                return error.map_or_else(|| Ok(answer["result"].clone()), Err);
            }
        }
    }

    fn snapshot(&mut self) -> Value {
        self.call("snapshot", Value::Null).unwrap()
    }

    /// Waits for the snapshot to look as expected.
    fn wait(&mut self, what: &str, expected: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let snapshot = self.snapshot();
            if expected(&snapshot) {
                return snapshot;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "never happened: {what}\n{snapshot:#}");
            thread::sleep(Duration::from_millis(30));
        }
    }
}

fn count(snapshot: &Value) -> usize {
    snapshot["clips"].as_array().unwrap().len()
}

#[test]
fn a_game_that_hides_is_named_until_the_next_clip() {
    let desktop = Desktop::new("hidden");
    let mut client = desktop.connect();
    let path = desktop.save(1);
    let hidden = path.with_file_name("hidden.mp4");
    fs::copy(&path, &hidden).unwrap();
    desktop.services().clip_saved(Saved { path: hidden, app: "VALORANT".into(), taken_at: at(2), game_hidden: true });
    client.wait("the hidden game", |s| s["hiddenGame"] == "VALORANT");
    desktop.save(3);
    client.wait("a good clip", |s| s["hiddenGame"].is_null());
}

#[test]
fn a_saved_clip_appears_and_opens() {
    let desktop = Desktop::new("open");
    let mut client = desktop.connect();
    assert_eq!(count(&client.snapshot()), 0);
    desktop.services().save_failed(Problem::DiskFull);
    client.wait("the warning", |s| s["problem"] == "diskFull");

    let path = desktop.save(1);
    let snapshot = client.wait("the clip", |s| count(s) == 1 && s["clips"][0]["thumbnail"] == true);
    let clip = &snapshot["clips"][0];
    assert_eq!((clip["app"].as_str(), &clip["adjusted"]), (Some("cs2"), &json!(false)));
    assert!(snapshot["problem"].is_null());
    assert_eq!(snapshot["space"]["used"], fs::metadata(&path).unwrap().len());
    assert_eq!(snapshot["space"]["limit"], 100 * GB);

    let id = json!({ "id": clip["id"] });
    assert_eq!(client.call("clip.path", id.clone()).unwrap(), json!(path));
    let details = client.call("clip.open", id.clone()).unwrap();
    assert_eq!((details["keyFrames"].as_array().unwrap().len(), &details["audioTracks"]), (3, &json!(2)));

    let favorite = json!({ "id": clip["id"], "favorite": true });
    client.call("clip.favorite", favorite).unwrap();
    assert_eq!(client.snapshot()["clips"][0]["favorite"], true);
    client.call("remember", json!({ "view": "list" })).unwrap();
    assert_eq!(client.snapshot()["memory"]["view"], "list");
    assert_eq!(client.call("clip.open", json!({ "id": 99 })), Err("clipMissing".into()));

    // The user deletes the file in Windows.
    fs::remove_file(&path).unwrap();
    client.call("refresh", Value::Null).unwrap();
    client.wait("the clip leaves", |s| count(s) == 0);
}

#[test]
fn clips_already_on_the_disk_are_found() {
    let mut desktop = Desktop::new("import");
    desktop.services = None;
    for name in ["2026-12-27_20-00-00_osu!.mp4", "holidays.mp4", ".rollback-moment-1.mp4"] {
        let path = desktop.folder.join("clips").join(name);
        make_clip(&path, 1, "320x180", 30);
        assert!(Command::new("touch").args(["-d", "1 hour ago"]).arg(&path).status().unwrap().success());
    }
    desktop.start();
    let snapshot = desktop.connect().wait("the clip", |s| count(s) == 1);
    assert_eq!(snapshot["clips"][0]["app"], "osu!");
    assert!(!desktop.folder.join("clips/.rollback-moment-1.mp4").exists());
    assert!(desktop.folder.join("clips/holidays.mp4").exists());
}

fn part(clip: &Value, start: f64, end: f64) -> Value {
    json!({ "clipId": clip["id"], "start": start, "end": end, "stretch": true })
}

#[test]
fn a_moment_replaces_the_recording() {
    let desktop = Desktop::new("moment");
    let path = desktop.save(1);
    let recording = fs::read(&path).unwrap();
    let mut client = desktop.connect();
    let clip = client.wait("the clip", |s| count(s) == 1)["clips"][0].clone();
    client.call("clip.favorite", json!({ "id": clip["id"], "favorite": true })).unwrap();

    // Refused by Windows: nothing changes.
    let bin = desktop.folder.join("bin");
    fs::rename(&bin, bin.with_extension("away")).unwrap();
    assert_eq!(client.call("moment.keep", part(&clip, 1.0, 2.5)), Err("recycleFailed".into()));
    assert_eq!(fs::read(&path).unwrap(), recording);
    fs::rename(bin.with_extension("away"), &bin).unwrap();
    desktop.free.store(4 * GB, Ordering::Relaxed);
    assert_eq!(client.call("moment.keep", part(&clip, 1.0, 2.5)), Err("diskFull".into()));
    desktop.free.store(500 * GB, Ordering::Relaxed);
    assert!(client.call("moment.keep", part(&clip, 1.0, 9.0)).is_err());

    let size = client.call("moment.keep", part(&clip, 1.0, 2.5)).unwrap();
    let snapshot = client.snapshot();
    assert_eq!((&snapshot["clips"][0]["adjusted"], &snapshot["clips"][0]["size"]), (&json!(true), &size));
    let adjusted = &snapshot["clips"][0];
    assert_eq!((&adjusted["id"], &adjusted["favorite"], count(&snapshot)), (&clip["id"], &json!(true), 1));
    let media = probe(&path).unwrap();
    assert_eq!((media.key_frames[0], media.audio_tracks), (0.0, 2));
    // The pictures that wait for each other at the end may come along.
    assert!((media.duration - 1.5).abs() < 0.15, "{}", media.duration);
    assert_eq!(adjusted["duration"], media.duration);
    assert_eq!(adjusted["size"], fs::metadata(&path).unwrap().len());
    assert_eq!(fs::read(bin.join(path.file_name().unwrap())).unwrap(), recording);
    assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);

    // Its previews are its own, and it can be adjusted again.
    client.wait("the picture", |s| s["clips"][0]["thumbnail"] == true && s["clips"][0]["preview"] != clip["preview"]);
    client.call("moment.keep", part(&clip, 0.0, 0.5)).unwrap();
    let duration = client.snapshot()["clips"][0]["duration"].as_f64().unwrap();
    assert!(duration < 0.7);

    // Kept whole, it is not written again.
    let kept = fs::read(&path).unwrap();
    client.call("moment.keep", part(&clip, 0.0, duration)).unwrap();
    assert_eq!(fs::read(&path).unwrap(), kept);
}

/// A sum of the encoded pictures of a file.
fn pictures(path: &Path) -> Vec<u8> {
    let args =
        ["-i", path.to_str().unwrap(), "-map", "0:v:0", "-c", "copy", "-bsf:v", "h264_mp4toannexb", "-f", "md5", "-"];
    crate::testing::ffmpeg().read(&args).unwrap()
}

#[test]
fn a_clip_is_exported_for_every_site() {
    let desktop = Desktop::new("export");
    let path = desktop.save(1);
    let mut client = desktop.connect();
    let clip = client.wait("the clip", |s| count(s) == 1)["clips"][0].clone();
    let recording = fs::read(&path).unwrap();
    let order = |destination: &str| json!({ "clipId": clip["id"], "destination": destination, "stretch": true });
    for (destination, size) in
        [("discord", (320, 180)), ("youtube", (320, 180)), ("vertical", (1080, 1920)), ("x", (320, 180))]
    {
        client.call("export.start", order(destination)).unwrap();
        let snapshot = client.wait(destination, |s| {
            assert_ne!(s["export"]["state"], "failed", "{destination}");
            s["export"]["state"] == "done"
        });
        let file = PathBuf::from(client.call("export.path", Value::Null).unwrap().as_str().unwrap());
        assert_eq!(file, desktop.folder.join(format!("clips/Exports/2026-12-28_20-01-00_cs2_{destination}.mp4")));
        assert_eq!(snapshot["export"]["size"], fs::metadata(&file).unwrap().len());
        let media = probe(&file).unwrap();
        // A single track: most players only play the first one.
        assert_eq!((media.width, media.height), size, "{destination}");
        assert_eq!((media.audio_tracks, media.codec.as_str()), (1, "h264"), "{destination}");
        assert!((media.duration - 3.0).abs() < 0.15, "{destination}: {}", media.duration);
        // Encoded again only where the site asks for less than the clip.
        let copied = ["discord", "youtube"].contains(&destination);
        assert_eq!(pictures(&file) == pictures(&path), copied, "{destination}");
    }
    // The clip is as it was, and the exports are not clips.
    assert_eq!(fs::read(&path).unwrap(), recording);
    client.call("refresh", Value::Null).unwrap();
    assert_eq!(count(&client.snapshot()), 1);

    // One at a time, and the clip stays in place meanwhile.
    fs::remove_dir_all(desktop.folder.join("clips/Exports")).unwrap();
    client.call("export.start", order("vertical")).unwrap();
    assert_eq!(client.call("export.start", order("x")), Err("exportBusy".into()));
    assert_eq!(client.call("moment.keep", part(&clip, 0.0, 1.0)), Err("clipBusy".into()));
    assert!(desktop.services().is_busy());
    client.call("export.cancel", Value::Null).unwrap();
    client.wait("the end", |s| s["export"]["state"] == "cancelled");

    desktop.free.store(4 * GB, Ordering::Relaxed);
    client.call("export.start", order("discord")).unwrap();
    client.wait("the refusal", |s| s["export"]["code"] == "diskFull");
    let left = fs::read_dir(desktop.folder.join("clips/Exports")).unwrap();
    assert!(left.flatten().all(|entry| !entry.file_name().to_string_lossy().starts_with('.')));
}

#[test]
fn an_export_is_not_made_twice() {
    let mut desktop = Desktop::new("again");
    let path = desktop.save(1);
    let mut client = desktop.connect();
    let clip = client.wait("the clip", |s| count(s) == 1)["clips"][0].clone();
    let export = |client: &mut Client, destination: &str| {
        let order = json!({ "clipId": clip["id"], "destination": destination, "stretch": true });
        client.call("export.start", order).unwrap();
        let end = client.wait("the end", |s| s["export"]["state"] != "running")["export"].clone();
        assert_eq!(end["state"], "done", "{end}");
        let file = PathBuf::from(client.call("export.path", Value::Null).unwrap().as_str().unwrap());
        assert_eq!(end["size"], fs::metadata(&file).unwrap().len());
        file
    };
    let folder = desktop.folder.join("clips/Exports");
    let names = || fs::read_dir(&folder).unwrap().count();
    let first = export(&mut client, "x");
    let written = fs::metadata(&first).unwrap().modified().unwrap();

    // Given again, even after a restart, and on a full disk as nothing is written.
    desktop.services = None;
    desktop.start();
    client = desktop.connect();
    desktop.free.store(0, Ordering::Relaxed);
    assert_eq!(export(&mut client, "x"), first);
    assert_eq!((names(), fs::metadata(&first).unwrap().modified().unwrap()), (1, written));
    desktop.free.store(500 * GB, Ordering::Relaxed);

    // Another site is another file.
    assert_ne!(export(&mut client, "discord"), first);

    // Changed by the user: theirs stays, and a new one is made.
    fs::write(&first, "changed").unwrap();
    let second = export(&mut client, "x");
    assert_ne!(second, first);
    assert_eq!(fs::read(&first).unwrap(), b"changed");
    assert_eq!(export(&mut client, "x"), second);

    // Deleted.
    fs::remove_file(&second).unwrap();
    assert_eq!(export(&mut client, "x"), second);
    assert!(probe(&second).is_ok());

    // Made by a version of Rollback with other settings.
    let db = rusqlite::Connection::open(desktop.folder.join("data/library.db")).unwrap();
    assert!(db.execute("UPDATE exports SET recipe = recipe || ' -old'", []).unwrap() > 0);
    let third = export(&mut client, "x");
    assert!(third != second && third != first);

    // The clip is no longer the same.
    client.call("moment.keep", part(&clip, 1.0, 2.5)).unwrap();
    let shorter = export(&mut client, "x");
    assert_ne!(shorter, third);
    assert!(probe(&shorter).unwrap().duration < probe(&third).unwrap().duration);
    assert!(path.exists());
}

/// Both voices of a clip are in what the others will hear.
#[test]
fn the_microphone_is_in_the_exported_sound() {
    let desktop = Desktop::new("voice");
    let path = desktop.folder.join("clips/2026-12-28_20-01-00_cs2.mp4");
    // Nothing from the PC, a tone in the microphone.
    let made = Command::new("ffmpeg")
        .args(["-loglevel", "error", "-nostdin", "-y", "-f", "lavfi", "-i", "testsrc2=s=320x180:r=30:d=2"])
        .args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=2", "-f", "lavfi", "-i", "sine=440:r=48000:d=2"])
        .args(["-map", "0", "-map", "1", "-map", "2", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac"])
        .arg(&path)
        .status();
    assert!(made.unwrap().success());
    desktop.services().clip_saved(Saved { path, app: "cs2".into(), taken_at: at(1), game_hidden: false });
    let mut client = desktop.connect();
    let clip = client.wait("the clip", |s| count(s) == 1)["clips"][0]["id"].clone();
    client.call("export.start", json!({ "clipId": clip, "destination": "discord", "stretch": true })).unwrap();
    client.wait("the export", |s| s["export"]["state"] == "done");
    let file = client.call("export.path", Value::Null).unwrap();
    let args = ["-i", file.as_str().unwrap(), "-map", "0:a:0", "-ac", "1", "-f", "s16le", "-"];
    let sound = crate::testing::ffmpeg().read(&args).unwrap();
    let loudest = sound.as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes(*s).unsigned_abs()).max();
    assert!(loudest > Some(1_000), "{loudest:?}");
}

/// The settings only take whole GB, far more than test clips: the limit goes through the file.
fn set_limit(desktop: &Desktop, bytes: u64) {
    let text = format!("max_space = {}", bytes as f64 / GB as f64);
    fs::write(desktop.folder.join("data/config.toml"), text).unwrap();
}

#[test]
fn old_clips_leave_when_the_space_runs_out() {
    let desktop = Desktop::new("clean");
    let mut client = desktop.connect();
    let first = desktop.save(1);
    let size = fs::metadata(&first).unwrap().len();
    set_limit(&desktop, size * 5 / 2);
    desktop.save(2);
    let snapshot = client.wait("two clips", |s| count(s) == 2);
    client.call("clip.favorite", json!({ "id": snapshot["clips"][1]["id"], "favorite": true })).unwrap();

    // Nothing leaves during a game, even above the limit.
    desktop.game(true);
    desktop.save(3);
    client.wait("three clips", |s| count(s) == 3 && s["space"]["excessClips"] == 1);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(count(&client.snapshot()), 3);
    desktop.game(false);
    // The oldest is a favorite: the second one leaves.
    let snapshot = client.wait("a clip leaves", |s| count(s) == 2);
    assert_eq!(snapshot["clips"][1]["favorite"], true);
    assert!(first.exists());
    assert!(desktop.folder.join("bin/2026-12-28_20-02-00_cs2.mp4").exists());

    // Lowering the limit removes nothing by itself.
    set_limit(&desktop, size * 5 / 4);
    let snapshot = client.wait("the excess", |s| s["space"]["used"].as_u64() > s["space"]["limit"].as_u64());
    assert_eq!((count(&snapshot), &snapshot["space"]["excessClips"]), (2, &json!(0)), "the last clip stays");
    set_limit(&desktop, size);
    client.wait("the pause", |s| s["space"]["paused"] == true);
}

#[test]
fn deleted_clips_leave_once_it_cannot_be_undone() {
    let mut desktop = Desktop::new("delete");
    let mut client = desktop.connect();
    let paths: Vec<_> = (1..=4).map(|minute| desktop.save(minute)).collect();
    let snapshot = client.wait("four clips", |s| {
        count(s) == 4 && s["clips"].as_array().unwrap().iter().all(|clip| clip["thumbnail"] == true)
    });
    // From the oldest, like the paths.
    let ids: Vec<_> = (0..4).rev().map(|index| snapshot["clips"][index]["id"].clone()).collect();
    let in_bin = |desktop: &Desktop, path: &Path| desktop.folder.join("bin").join(path.file_name().unwrap()).exists();
    let until = |what: &str, done: &dyn Fn() -> bool| {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < Duration::from_secs(5), "never happened: {what}");
            thread::sleep(Duration::from_millis(20));
        }
    };

    // Hidden at once, and brought back as it was.
    client.call("clips.delete", json!({ "ids": [ids[0], ids[1]] })).unwrap();
    let hidden = client.snapshot();
    assert_eq!(count(&hidden), 2);
    assert!(hidden["space"]["used"].as_u64() < snapshot["space"]["used"].as_u64());
    desktop.services().core.library_signal.notify();
    thread::sleep(Duration::from_millis(200));
    assert!(paths[0].exists() && paths[1].exists());
    client.call("clips.restore", json!({ "ids": [ids[0], ids[1]] })).unwrap();
    assert_eq!(client.snapshot()["clips"], snapshot["clips"]);

    // Only what was settled leaves, and it cannot come back.
    client.call("clips.delete", json!({ "ids": [ids[0]] })).unwrap();
    client.call("clips.delete", json!({ "ids": [ids[1]] })).unwrap();
    client.call("clips.settle", json!({ "ids": [ids[0]] })).unwrap();
    until("the first one leaves", &|| in_bin(&desktop, &paths[0]));
    assert!(paths[1].exists());
    assert_eq!(client.call("clips.restore", json!({ "ids": [ids[0]] })), Err("clipMissing".into()));
    assert_eq!(client.call("clips.delete", json!({ "ids": [ids[0], ids[2]] })), Err("clipMissing".into()));
    assert_eq!(count(&client.snapshot()), 2);

    // The window closes for a game: the file waits for its end.
    desktop.game(true);
    drop(client);
    thread::sleep(Duration::from_millis(200));
    assert!(paths[1].exists());
    desktop.game(false);
    until("the second one leaves", &|| in_bin(&desktop, &paths[1]));

    // A clip that Windows keeps comes back.
    let mut client = desktop.connect();
    let bin = desktop.folder.join("bin");
    fs::rename(&bin, desktop.folder.join("away")).unwrap();
    client.call("clips.delete", json!({ "ids": [ids[2]] })).unwrap();
    client.call("clips.settle", json!({ "ids": [ids[2]] })).unwrap();
    client.wait("the refusal", |s| count(s) == 2 && s["space"]["recycleFailed"] == true);
    fs::rename(desktop.folder.join("away"), &bin).unwrap();

    // A PC that stops in between.
    client.call("clips.delete", json!({ "ids": [ids[3]] })).unwrap();
    desktop.services = None;
    drop(client);
    assert!(paths[3].exists());
    desktop.start();
    until("the last one leaves", &|| in_bin(&desktop, &paths[3]));
    assert_eq!(count(&desktop.connect().snapshot()), 1);
}

#[test]
fn clips_follow_the_folder_when_asked() {
    // Usually another disk than the temporary folder, so that the copy is tested too.
    let other = PathBuf::from(format!("/dev/shm/rollback-move-{}", std::process::id()));
    for (name, target) in [("same", None), ("other", Some(other.clone()))] {
        let desktop = Desktop::new(name);
        let target = target.unwrap_or_else(|| desktop.folder.join("new"));
        let mut client = desktop.connect();
        let old = [desktop.save(1), desktop.save(2)];
        let clip = client.wait("the clips", |s| count(s) == 2)["clips"][0].clone();
        // A clip being watched waits for its turn.
        client.call("clip.open", json!({ "id": clip["id"] })).unwrap();

        let question = client.call("folder.change", json!({ "path": target })).unwrap();
        assert_eq!((&question["clips"], &question["missingSpace"]), (&json!(2), &json!(0)));
        assert_eq!(client.snapshot()["folder"]["path"], json!(desktop.folder.join("clips")));
        // Something else already has this name.
        fs::write(target.join("2026-12-28_20-01-00_cs2.mp4"), "mine").unwrap();
        client.call("folder.change", json!({ "path": target, "moveClips": true })).unwrap();

        client.wait("the first clip", |s| s["move"]["done"] == 1);
        // From another disk, it leaves just after the library says so.
        client.wait("its original leaves", |_| !old[0].exists());
        assert!(old[1].exists());
        assert!(desktop.services().is_busy());
        client.call("clip.close", Value::Null).unwrap();
        let snapshot = client.wait("the move", |s| s["move"]["over"] == true);
        assert_eq!((&snapshot["move"]["failed"], &snapshot["folder"]["path"]), (&json!(0), &json!(target)));
        client.wait("the originals leave", |_| old.iter().all(|path| !path.exists()));
        assert_eq!(fs::read(target.join("2026-12-28_20-01-00_cs2.mp4")).unwrap(), b"mine");
        assert!(probe(&target.join("2026-12-28_20-01-00_cs2_2.mp4")).is_ok());
        assert!(fs::read_dir(&target).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with('.')));

        // The disk leaves: its clips stay in the library.
        desktop.disk.store(0, Ordering::Relaxed);
        fs::rename(&target, target.with_extension("gone")).unwrap();
        client.call("refresh", Value::Null).unwrap();
        let snapshot =
            client.wait("the warning", |s| s["folder"]["missing"] == true && s["clips"][0]["missing"] == true);
        assert_eq!(count(&snapshot), 2);
        assert_eq!(snapshot["space"]["used"], 0);
        fs::rename(target.with_extension("gone"), &target).unwrap();
        desktop.disk.store(1, Ordering::Relaxed);
        client.call("refresh", Value::Null).unwrap();
        client.wait("the disk is back", |s| s["clips"][0]["missing"] == false && s["folder"]["missing"] == false);
    }
    fs::remove_dir_all(other).unwrap();
}

#[test]
fn what_is_deleted_from_windows_leaves_the_library() {
    let desktop = Desktop::new("explorer");
    let mut client = desktop.connect();
    let paths: Vec<_> = (1..=3).map(|minute| desktop.save(minute)).collect();
    let snapshot = client.wait("the clips", |s| count(s) == 3);
    client.call("clip.favorite", json!({ "id": snapshot["clips"][2]["id"], "favorite": true })).unwrap();
    let (clips, away) = (desktop.folder.join("clips"), desktop.folder.join("away"));
    let favorites = |s: &Value| s["clips"].as_array().unwrap().iter().filter(|clip| clip["favorite"] == true).count();
    client.wait("the star", |s| favorites(s) == 1);

    // One file, then the same one taken back from the recycle bin.
    let kept = desktop.folder.join("bin").join(paths[0].file_name().unwrap());
    fs::rename(&paths[0], &kept).unwrap();
    client.call("refresh", Value::Null).unwrap();
    client.wait("the file leaves", |s| count(s) == 2);
    fs::rename(&kept, &paths[0]).unwrap();
    let old = std::time::SystemTime::now() - Duration::from_secs(60);
    fs::File::options().write(true).open(&paths[0]).unwrap().set_modified(old).unwrap();
    client.call("refresh", Value::Null).unwrap();
    client.wait("the file is back, with its star", |s| count(s) == 3 && favorites(s) == 1);

    // Unplugged, then another disk with the same letter: nothing is forgotten.
    fs::rename(&clips, &away).unwrap();
    for disk in [0, 2] {
        desktop.disk.store(disk, Ordering::Relaxed);
        client.call("refresh", Value::Null).unwrap();
        client.wait("the missing clips", |s| s["clips"][0]["missing"] == true);
        thread::sleep(Duration::from_millis(200));
        let snapshot = client.snapshot();
        assert_eq!((count(&snapshot), favorites(&snapshot)), (3, 1));
    }

    // One of them can still be deleted by hand, and brought back. Its file leaves with its disk back.
    let id = snapshot["clips"][1]["id"].clone();
    client.call("clips.delete", json!({ "ids": [id] })).unwrap();
    assert_eq!(count(&client.snapshot()), 2);
    client.call("clips.restore", json!({ "ids": [id] })).unwrap();
    assert_eq!(count(&client.snapshot()), 3);
    client.call("clips.delete", json!({ "ids": [id] })).unwrap();
    client.call("clips.settle", json!({ "ids": [id] })).unwrap();
    thread::sleep(Duration::from_millis(200));
    fs::rename(&away, &clips).unwrap();
    desktop.disk.store(1, Ordering::Relaxed);
    client.call("refresh", Value::Null).unwrap();
    let start = Instant::now();
    while paths[1].exists() {
        assert!(start.elapsed() < Duration::from_secs(5), "the deleted clip stays");
        thread::sleep(Duration::from_millis(20));
    }
    client.wait("the disk is back", |s| count(s) == 2 && s["clips"][0]["missing"] == false);

    // The whole folder, without the window asking for anything: the next round sees it.
    fs::remove_dir_all(&clips).unwrap();
    client.wait("the folder leaves", |s| count(s) == 0);

    // The engine makes it again for the next clip, which is there at once.
    fs::create_dir(&clips).unwrap();
    desktop.save(4);
    let snapshot = client.wait("the next clip", |s| count(s) == 1);
    assert_eq!(snapshot["clips"][0]["missing"], false);
}

#[test]
fn a_folder_that_cannot_be_written_is_refused() {
    let desktop = Desktop::new("refused");
    fs::write(desktop.folder.join("file"), "").unwrap();
    let mut client = desktop.connect();
    let change = json!({ "path": desktop.folder.join("file") });
    assert_eq!(client.call("folder.change", change), Err("folderNotWritable".into()));
    let set = |key: &str, value: Value| json!({ "key": key, "value": value });
    assert_eq!(client.call("settings.set", set("shortcut", json!("F12"))), Err("settingRefused".into()));
    client.call("settings.set", set("clipSeconds", json!(60))).unwrap();
    client.call("settings.set", set("fps", json!(120))).unwrap();
    client.call("alert.preview", json!(35)).unwrap();
    client.call("settings.set", set("alertVolume", json!(35))).unwrap();
    assert_eq!(client.snapshot()["settings"]["alertVolume"], 35);
    assert_eq!(client.snapshot()["settings"]["clipSeconds"], 60);
    assert_eq!(client.call("startup.set", json!(false)).unwrap(), json!(false));
    assert_eq!(client.call("startup.get", Value::Null).unwrap(), json!(false));
    assert!(client.call("nothing", Value::Null).is_err());
}

#[test]
fn the_interface_leaves_when_a_game_starts() {
    let desktop = Desktop::new("leaves");
    assert!(!desktop.services().has_interface());
    let mut client = desktop.connect();
    desktop.save(0);
    let clip = client.wait("the clip", |s| count(s) == 1)["clips"][0]["id"].clone();
    assert!(desktop.services().has_interface());
    assert!(!desktop.services().is_interface_working());

    // Adjusting a clip is worth coming back to.
    client.call("clip.open", json!({ "id": clip })).unwrap();
    assert!(desktop.services().is_interface_working());

    desktop.services().close_interface();
    let mut line = String::new();
    while !line.contains("\"leave\"") {
        line.clear();
        assert!(client.reader.read_line(&mut line).unwrap() > 0, "disconnected");
    }
}

#[test]
fn a_message_cut_by_an_event_is_still_read() {
    let desktop = Desktop::new("cut-message");
    let mut client = desktop.connect();
    client.snapshot();
    let (start, end) = br#"{"id":1000,"method":"snapshot"}"#.split_at(12);
    client.reader.get_mut().write_all(start).unwrap();
    thread::sleep(Duration::from_millis(50));
    desktop.services().close_interface();
    let mut line = String::new();
    while !line.contains("\"leave\"") {
        line.clear();
        assert!(client.reader.read_line(&mut line).unwrap() > 0, "disconnected");
    }
    client.reader.get_mut().write_all(&[end, b"\n"].concat()).unwrap();
    while !line.contains("\"id\":1000") {
        line.clear();
        assert!(client.reader.read_line(&mut line).unwrap() > 0, "disconnected");
    }
}

#[test]
fn an_export_that_ends_without_the_interface_is_told_later() {
    let desktop = Desktop::new("unseen");
    let mut client = desktop.connect();
    desktop.save(1);
    let clip = client.wait("the clip", |s| count(s) == 1)["clips"][0]["id"].clone();
    client.call("export.start", json!({ "clipId": clip, "destination": "vertical", "stretch": true })).unwrap();
    // Worth coming back to, even from the gallery.
    assert!(desktop.services().is_interface_working());
    drop(client);

    let start = Instant::now();
    while desktop.services().has_interface() || desktop.services().is_busy() {
        assert!(start.elapsed() < Duration::from_secs(20), "the export goes on alone, then ends");
        thread::sleep(Duration::from_millis(20));
    }
    let mut client = desktop.connect();
    let export = client.snapshot()["export"].clone();
    assert_eq!((&export["state"], &export["unseen"]), (&json!("done"), &json!(true)));
    client.call("export.seen", Value::Null).unwrap();
    assert_eq!(client.snapshot()["export"]["unseen"], json!(false));
}
