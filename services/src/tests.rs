//! Runs the real services, and talks to them as the interface does.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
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
}

struct Desktop {
    folder: Folder,
    free: Arc<AtomicU64>,
    services: Option<Services>,
}

impl Desktop {
    fn new(name: &str) -> Self {
        let folder = Folder::new(name);
        for part in ["data", "clips", "bin"] {
            fs::create_dir(folder.join(part)).unwrap();
        }
        let mut desktop = Self { folder, free: Arc::new(AtomicU64::new(500 * GB)), services: None };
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
        let host = Desk { bin: self.folder.join("bin"), free: Arc::clone(&self.free) };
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
    for name in ["2026-12-27_20-00-00_osu!.mp4", "holidays.mp4", ".rollback-export-1.mp4"] {
        let path = desktop.folder.join("clips").join(name);
        make_clip(&path, 1, "320x180", 30);
        assert!(Command::new("touch").args(["-d", "1 hour ago"]).arg(&path).status().unwrap().success());
    }
    desktop.start();
    let snapshot = desktop.connect().wait("the clip", |s| count(s) == 1);
    assert_eq!(snapshot["clips"][0]["app"], "osu!");
    assert!(!desktop.folder.join("clips/.rollback-export-1.mp4").exists());
    assert!(desktop.folder.join("clips/holidays.mp4").exists());
}

fn order(clip: &Value, destination: &str) -> Value {
    json!({
        "clipId": clip["id"], "destination": destination, "start": 1.0, "end": 2.5,
        "pcVolume": 0.8, "micVolume": 1.0, "stretch": true,
    })
}

#[test]
fn every_destination_gets_its_file() {
    let desktop = Desktop::new("export");
    desktop.save(1);
    let mut client = desktop.connect();
    let clip = client.wait("the clip", |s| count(s) == 1)["clips"][0].clone();
    let expected =
        [("discord", 320, 180, 1), ("youtube", 320, 180, 1), ("x", 320, 180, 1), ("vertical", 1080, 1920, 1)];
    for (destination, width, height, tracks) in expected {
        client.call("export.start", order(&clip, destination)).unwrap();
        let snapshot = client.wait(destination, |s| {
            let last = s["exports"].as_array().unwrap().last().unwrap();
            assert_ne!(last["state"], "failed", "{destination}");
            last["state"] == "done"
        });
        let export = snapshot["exports"].as_array().unwrap().last().unwrap().clone();
        let path = PathBuf::from(export["path"].as_str().unwrap());
        assert_eq!(path.parent().unwrap(), desktop.folder.join("clips/Exports"));
        let media = probe(&path).unwrap();
        assert_eq!((media.width, media.height, media.audio_tracks), (width, height, tracks), "{destination}");
        assert!((media.duration - 1.5).abs() < 0.15, "{destination}: {}", media.duration);
    }
    // More of the game than fits in the frame.
    let mut wide = order(&clip, "vertical");
    wide["frame"] = json!({ "x": 0.0, "y": 0.0, "width": 1.0, "height": 1.0 });
    client.call("export.start", wide).unwrap();
    let snapshot =
        client.wait("the wide frame", |s| !desktop.services().is_busy() && s["exports"][4]["state"] == "done");
    let path = PathBuf::from(snapshot["exports"][4]["path"].as_str().unwrap());
    assert!(path.ends_with("2026-12-28_20-01-00_cs2_vertical_2.mp4"));

    let mut long = order(&clip, "x");
    long["end"] = json!(200.0);
    assert!(client.call("export.start", long).is_err());
    let plan = client.call("export.plan", order(&clip, "discord")).unwrap();
    assert_eq!((plan["width"].as_u64(), plan["tooLong"].as_bool()), (Some(320), Some(false)));
    desktop.free.store(4 * GB, Ordering::Relaxed);
    client.call("export.start", order(&clip, "discord")).unwrap();
    client.wait("the refusal", |s| s["exports"].as_array().unwrap().last().unwrap()["code"] == "diskFull");
    let parts = fs::read_dir(desktop.folder.join("clips/Exports")).unwrap();
    assert!(parts.flatten().all(|entry| !entry.file_name().to_string_lossy().starts_with('.')));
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
    client.call("export.start", order(&clip, "moment")).unwrap();
    client.wait("the refusal", |s| s["exports"][0]["code"] == "recycleFailed");
    assert_eq!(fs::read(&path).unwrap(), recording);
    fs::rename(bin.with_extension("away"), &bin).unwrap();

    client.call("export.start", order(&clip, "moment")).unwrap();
    let snapshot = client.wait("the moment", |s| s["clips"][0]["adjusted"] == true);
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
    let mut again = order(&clip, "moment");
    (again["start"], again["end"]) = (json!(0.0), json!(0.5));
    client.call("export.start", again).unwrap();
    client.wait("a shorter one", |s| s["clips"][0]["duration"].as_f64().unwrap() < 0.7);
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
fn clips_follow_the_folder_when_asked() {
    // Usually another disk than the temporary folder, so that the copy is tested too.
    let other = PathBuf::from(format!("/dev/shm/rollback-move-{}", std::process::id()));
    for (name, target) in [("same", None), ("other", Some(other.clone()))] {
        let desktop = Desktop::new(name);
        let target = target.unwrap_or_else(|| desktop.folder.join("new"));
        let mut client = desktop.connect();
        let old = [desktop.save(1), desktop.save(2)];
        let clip = client.wait("the clips", |s| count(s) == 2)["clips"][0].clone();
        client.call("export.start", order(&clip, "discord")).unwrap();
        client.wait("the export", |s| s["exports"][0]["state"] == "done");
        // A clip being watched waits for its turn.
        client.call("clip.open", json!({ "id": clip["id"] })).unwrap();

        let question = client.call("folder.change", json!({ "path": target })).unwrap();
        assert_eq!((&question["clips"], &question["missingSpace"]), (&json!(2), &json!(0)));
        assert_eq!(client.snapshot()["folder"]["path"], json!(desktop.folder.join("clips")));
        // Something else already has this name.
        fs::write(target.join("2026-12-28_20-01-00_cs2.mp4"), "mine").unwrap();
        client.call("folder.change", json!({ "path": target, "moveClips": true })).unwrap();

        client.wait("the first clip", |s| s["move"]["done"] == 1);
        assert!(old[1].exists() && !old[0].exists());
        assert!(desktop.services().is_busy());
        client.call("clip.close", Value::Null).unwrap();
        let snapshot = client.wait("the move", |s| s["move"]["over"] == true);
        assert_eq!((&snapshot["move"]["failed"], &snapshot["folder"]["path"]), (&json!(0), &json!(target)));
        client.wait("the originals leave", |_| old.iter().all(|path| !path.exists()));
        assert_eq!(fs::read(target.join("2026-12-28_20-01-00_cs2.mp4")).unwrap(), b"mine");
        assert!(probe(&target.join("2026-12-28_20-01-00_cs2_2.mp4")).is_ok());
        assert!(probe(&target.join("Exports/2026-12-28_20-02-00_cs2_discord.mp4")).is_ok());
        assert!(fs::read_dir(&target).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().starts_with('.')));

        // The disk leaves: its clips stay in the library.
        fs::rename(&target, target.with_extension("gone")).unwrap();
        client.call("refresh", Value::Null).unwrap();
        let snapshot =
            client.wait("the warning", |s| s["folder"]["missing"] == true && s["clips"][0]["missing"] == true);
        assert_eq!(count(&snapshot), 2);
        assert_eq!(snapshot["space"]["used"], 0);
        fs::rename(target.with_extension("gone"), &target).unwrap();
        client.call("refresh", Value::Null).unwrap();
        client.wait("the disk is back", |s| s["clips"][0]["missing"] == false && s["folder"]["missing"] == false);
    }
    fs::remove_dir_all(other).unwrap();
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
    client.call("settings.set", set("fps", Value::Null)).unwrap();
    assert_eq!(client.snapshot()["settings"]["clipSeconds"], 60);
    assert!(client.call("nothing", Value::Null).is_err());
}
