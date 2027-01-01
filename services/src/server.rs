//! Answers the interface through a local named pipe, never through a network port.
//!
//! One JSON message per line. `{"id":1,"method":"…","params":…}` gets `{"id":1,"result":…}` or
//! `{"id":1,"error":{"code":"…","message":"…"}}`. Events have no id: `{"event":"…","data":…}`.

use std::{
    path::PathBuf,
    sync::{Arc, mpsc::Sender},
};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader},
    sync::broadcast::error::RecvError,
};

use crate::{
    core::{Core, Refusal},
    db::Clip,
    exports,
    library::{self, Task},
    moments, moving,
    preview::{CURVE, STRIP_PICTURES, WAVES_PER_SECOND},
    probe::probe,
    settings::Change,
};

/// Raised with each change that an older interface would not understand.
pub const PROTOCOL: u32 = 1;

/// No message of the interface comes close.
const MAX_LINE: u64 = 1024 * 1024;

pub struct Server {
    pub core: Arc<Core>,
    pub tasks: Sender<Task>,
}

#[derive(Deserialize)]
struct Message {
    id: u64,
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Deserialize)]
struct ClipId {
    id: i64,
}

#[derive(Deserialize)]
struct ClipIds {
    ids: Vec<i64>,
}

fn params<T: DeserializeOwned>(params: Value) -> Result<T> {
    serde_json::from_value(params).context("unexpected parameters")
}

impl Server {
    /// Accepts one interface after the other, and several at once.
    #[cfg(windows)]
    pub async fn listen(self: Arc<Self>, name: &str) -> Result<()> {
        let access = crate::pipe::Access::current_user()?;
        // Fails when another program already holds the name, instead of sharing it.
        let mut pipe = access.create(name, true)?;
        loop {
            // A program that came and left at once must not close the door to the next ones.
            if let Err(error) = pipe.connect().await {
                log::debug!("Nobody came through the pipe: {error}");
                std::thread::sleep(std::time::Duration::from_millis(50));
                pipe = access.create(name, false)?;
                continue;
            }
            let next = access.create(name, false)?;
            let client = std::mem::replace(&mut pipe, next);
            if let Err(error) = crate::pipe::let_client_see_the_end(&client) {
                log::warn!("The interface will not know how this program ends: {error}");
            }
            tokio::spawn(Arc::clone(&self).serve(client));
        }
    }

    #[cfg(unix)]
    pub async fn listen(self: Arc<Self>, name: &str) -> Result<()> {
        let _ = std::fs::remove_file(name);
        let listener = tokio::net::UnixListener::bind(name)?;
        loop {
            let (client, _) = listener.accept().await?;
            tokio::spawn(Arc::clone(&self).serve(client));
        }
    }

    async fn serve(self: Arc<Self>, client: impl AsyncRead + AsyncWrite) {
        log::debug!("The interface is connected");
        if let Err(error) = self.talk(client).await {
            log::debug!("The interface left: {error:#}");
        }
        // Whatever it was showing is free again.
        self.core.view(None);
        // And nobody can bring back what was deleted.
        library::settle(&self.core, None);
    }

    async fn talk(self: &Arc<Self>, client: impl AsyncRead + AsyncWrite) -> Result<()> {
        let mut events = self.core.subscribe();
        let _ = self.tasks.send(Task::Refresh);
        self.core.library_signal.notify();

        let (reader, mut writer) = tokio::io::split(client);
        let mut reader = BufReader::new(reader.take(MAX_LINE));
        let mut line = Vec::new();
        let (finished, mut answers) = tokio::sync::mpsc::unbounded_channel();
        loop {
            let mut answer = tokio::select! {
                // The bytes already read stay in `line` when an event comes first.
                read = reader.read_until(b'\n', &mut line) => {
                    if read? == 0 {
                        return Ok(());
                    }
                    reader.get_mut().set_limit(MAX_LINE);
                    let message: Message = serde_json::from_slice(&line).context("not a message")?;
                    line.clear();
                    // Reads and writes a whole clip: the other calls do not wait for it.
                    if message.method.starts_with("moment.") {
                        let (server, finished) = (Arc::clone(self), finished.clone());
                        tokio::task::spawn_blocking(move || finished.send(server.answer(message).to_string()));
                        continue;
                    }
                    self.answer(message).to_string()
                }
                Some(answer) = answers.recv() => answer,
                event = events.recv() => match event {
                    Ok(event) => event,
                    Err(RecvError::Lagged(_)) => json!({ "event": "changed", "data": null }).to_string(),
                    Err(RecvError::Closed) => return Ok(()),
                },
            };
            answer.push('\n');
            writer.write_all(answer.as_bytes()).await?;
        }
    }

    fn answer(&self, message: Message) -> Value {
        match self.call(&message.method, message.params) {
            Ok(result) => json!({ "id": message.id, "result": result }),
            Err(error) => {
                let code = error.downcast_ref::<Refusal>().map_or("internal", |refusal| refusal.0);
                log::debug!("{} refused: {error:#}", message.method);
                json!({ "id": message.id, "error": { "code": code, "message": format!("{error:#}") } })
            }
        }
    }

    fn call(&self, method: &str, input: Value) -> Result<Value> {
        let core = &self.core;
        let find = |id| -> Result<Clip> { core.db().clip(id)?.ok_or_else(|| Refusal("clipMissing").into()) };
        Ok(match method {
            "hello" => json!({
                "protocol": PROTOCOL,
                "version": env!("CARGO_PKG_VERSION"),
                "process": std::process::id(),
                "previews": core.cache,
            }),
            "snapshot" => core.snapshot()?,
            // Whatever the interface wants to find again.
            "remember" => {
                core.db().remember("interface", &input)?;
                Value::Null
            }
            "refresh" => {
                let _ = self.tasks.send(Task::Refresh);
                core.library_signal.notify();
                Value::Null
            }

            "clip.path" => json!(find(params::<ClipId>(input)?.id)?.path()),
            "clip.open" => {
                let clip = find(params::<ClipId>(input)?.id)?;
                if !core.is_reachable(&clip.folder) {
                    bail!(Refusal("clipMissing"));
                }
                let media = probe(&clip.path())?;
                core.view(Some(clip.id));
                json!({
                    "duration": media.duration,
                    "width": media.width,
                    "height": media.height,
                    "fps": media.fps,
                    "audioTracks": media.audio_tracks,
                    "keyFrames": media.key_frames,
                    "ready": core.preview(&clip, &clip.media).is_complete(),
                    "curve": CURVE,
                    "stripPictures": STRIP_PICTURES,
                    "wavesPerSecond": WAVES_PER_SECOND,
                })
            }
            "clip.close" => {
                core.view(None);
                Value::Null
            }
            "clip.favorite" => {
                #[derive(Deserialize)]
                struct Favorite {
                    id: i64,
                    favorite: bool,
                }
                let Favorite { id, favorite } = params(input)?;
                if !core.db().set_favorite(id, favorite)? {
                    bail!(Refusal("clipMissing"));
                }
                core.changed();
                Value::Null
            }

            "clips.delete" => {
                library::delete(core, &params::<ClipIds>(input)?.ids)?;
                Value::Null
            }
            "clips.restore" => {
                library::restore(core, &params::<ClipIds>(input)?.ids)?;
                Value::Null
            }
            // The offer to bring them back is over.
            "clips.settle" => {
                library::settle(core, Some(&params::<ClipIds>(input)?.ids));
                Value::Null
            }

            "moment.keep" => json!(moments::keep(core, &params(input)?)?),

            // Returns at once: the event "export" tells the rest.
            "export.start" => {
                exports::start(core, params(input)?)?;
                Value::Null
            }
            "export.cancel" => {
                core.exports.cancel();
                Value::Null
            }
            "export.seen" => {
                core.exports.seen();
                Value::Null
            }
            "export.path" => json!(core.exports.path()),

            "settings.set" => {
                let change: Change = params(input)?;
                core.settings.write(&change, |text| core.host.check_settings(text)).map_err(|error| {
                    log::warn!("Setting refused: {error:#}");
                    Refusal("settingRefused")
                })?;
                core.changed();
                Value::Null
            }
            "sound.devices" => json!(core.host.sound_devices()?),
            "alert.preview" => {
                core.host.preview_alert(params(input)?);
                Value::Null
            }
            "startup.get" => json!(core.host.starts_with_windows()),
            "startup.set" => {
                core.host.start_with_windows(params(input)?)?;
                json!(core.host.starts_with_windows())
            }
            "folder.change" => {
                #[derive(Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Folder {
                    path: PathBuf,
                    move_clips: Option<bool>,
                }
                let Folder { path, move_clips } = params(input)?;
                let question = library::change_folder(core, &path, move_clips)?;
                if question.is_none() {
                    let _ = self.tasks.send(Task::Import);
                    core.library_signal.notify();
                }
                json!(question)
            }
            "move.stop" => {
                moving::stop(core)?;
                Value::Null
            }
            "move.acknowledge" => {
                core.moving.acknowledge();
                Value::Null
            }
            "cleanup.run" => {
                library::clean(core, None)?;
                Value::Null
            }
            other => bail!("unknown method: {other}"),
        })
    }
}
