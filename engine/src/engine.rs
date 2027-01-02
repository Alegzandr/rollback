//! The main loop: the settings, the shortcut, the screen and the buffer.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use rollback_services::Services;

use crate::{
    args::{Args, BACKGROUND},
    audio::{self, Kind},
    capture::{Format, FrameCounts, Limits, Options, Recorder, Started, buffered, has_disk_failed},
    config::{Config, ConfigFile},
    encoders::Maker,
    estimate::Estimator,
    library,
    rate::{CPU_MAX, Rate, nominal},
    save::{RESERVE, Request, Worker},
    shortcut::{self, Registration},
    sound::{self, Sound, play},
    spool,
    status::{RateReason, Status},
    system::{self, App, Hdr, Screen},
    tray::{Event, Tray},
    update::{Moment, Updater},
    window::{self, Action, Window},
};

/// Between two looks at what is in front: nothing in particular, a fullscreen program, or a game whose
/// capture is starting. The shortcut and the events of Windows do not wait for it.
const CALM_TICK: Duration = Duration::from_millis(500);
const GAME_TICK: Duration = Duration::from_millis(250);
const ENTERING_TICK: Duration = Duration::from_millis(100);

/// Between two looks at the settings and the screen.
const SLOW_TICK: Duration = Duration::from_secs(1);

/// Screens may change several times in a row, when one is plugged in for example.
const SETTLE: Duration = Duration::from_secs(2);

/// Before trying again when the buffer stops. Grows with each failure in a row.
const RETRY: Duration = Duration::from_secs(5);
const MAX_RETRY: Duration = Duration::from_secs(60);

/// A buffer that lasts this long works.
const STABLE: Duration = Duration::from_secs(60);

/// A driver takes a moment to come back. Until then, a worse encoder must not take over.
const SAME_ENCODER_TRIES: u32 = 3;

/// OBS cannot always recover from within, for example without the GPU it started on.
const RELAUNCH_TRIES: u32 = 6;

/// The loop never waits this long, unless the PC slept.
const SLEPT: Duration = Duration::from_secs(60);

/// Between two looks at the frames that were lost.
const LOSS_TICK: Duration = Duration::from_secs(10);

/// An encoder that loses more than this for two looks in a row cannot follow.
const MAX_REFUSED: f64 = 0.05;

/// For the window to remember where it is, then end. Less than what Windows leaves when the session ends.
const WINDOW_END: Duration = Duration::from_secs(2);

/// How the engine ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    Quit,
    /// A new process has to take over.
    Relaunch,
}

/// What the buffer may use.
struct Room {
    folder: PathBuf,
    /// A quarter of the PC's.
    memory: u64,
    /// What the disk offered when the settings last asked for it. It would change all the time, as the
    /// buffer itself fills it.
    disk: Option<u64>,
    /// It is too full or too slow. Asking for it again in the settings tries again.
    disk_refused: bool,
}

impl Room {
    fn new(folder: PathBuf, memory: u64) -> Self {
        spool::clean(&folder);
        Self { folder, memory: memory / 4, disk: None, disk_refused: false }
    }

    fn follow(&mut self, config: &Config) {
        if !config.buffer_on_disk {
            (self.disk, self.disk_refused) = (None, false);
        } else if self.disk.is_none() {
            let offered = self.offered();
            self.disk = Some(offered);
            if offered <= self.memory {
                self.refuse_disk("the disk has less room than the memory");
            }
        }
    }

    /// A clip takes as much room again when it is saved.
    fn offered(&self) -> u64 {
        // The folder itself may not be there yet.
        let free = self.folder.parent().and_then(|parent| system::free_space(parent).ok());
        free.unwrap_or(0).saturating_sub(RESERVE) / 2
    }

    /// What it offers now, or offered when the buffer went there.
    fn disk(&self) -> u64 {
        self.disk.unwrap_or_else(|| self.offered())
    }

    fn refuse_disk(&mut self, why: &str) {
        log::warn!("Keeping the buffer in memory: {why}");
        self.disk_refused = true;
    }

    fn limits(&self, config: &Config) -> Limits {
        let disk = self.disk.filter(|_| config.buffer_on_disk && !self.disk_refused);
        Limits { length: config.clip_length(), bytes: disk.unwrap_or(self.memory), on_disk: disk.is_some() }
    }
}

/// Everything that needs a new buffer when it changes.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Setup {
    screen: Screen,
    format: Format,
    limits: Limits,
    rate_reason: RateReason,
}

impl Setup {
    /// `lowered`: by how many steps the encoder needs a lower rate.
    fn read(config: &Config, room: &Room, lowered: u32, assume_hdr: bool) -> Result<Self> {
        let mut screen = system::primary_screen()?;
        if assume_hdr && screen.hdr.is_none() {
            screen.hdr = Some(Hdr { sdr_white_nits: 200 });
        }
        let rate_reason = match config.fps {
            _ if lowered > 0 => RateReason::EncoderLimit,
            asked if asked > nominal(screen.refresh_hz) => RateReason::ScreenLimit,
            _ => RateReason::Settings,
        };
        Ok(Self { format: format_for(config, &screen, lowered), rate_reason, limits: room.limits(config), screen })
    }

    fn log(&self) {
        let (screen, format) = (&self.screen, &self.format);
        log::info!(
            "Primary screen: {}, desktop at {}x{}, {} Hz, driven by {} (adapter {})",
            screen.device,
            screen.width,
            screen.height,
            screen.refresh_hz,
            screen.adapter_name,
            screen.adapter_index
        );
        if let Some(hdr) = screen.hdr {
            log::info!("Windows shows it in HDR, with ordinary white at {} nits", hdr.sdr_white_nits);
        }
        log::info!(
            "Keeping the last {} s in {}x{} at {} frames per second ({}), in {} MB {} at most",
            self.limits.length.as_secs(),
            format.width,
            format.height,
            format.rate,
            self.rate_reason.text(),
            self.limits.bytes / (1024 * 1024),
            if self.limits.on_disk { "on the disk" } else { "of memory" }
        );
    }
}

/// Keeps the shape of the screen. OBS wants a width in multiples of 4 and an even height.
fn format_for(config: &Config, screen: &Screen, lowered: u32) -> Format {
    let height = config.resolution.unwrap_or(screen.height).clamp(2, screen.height);
    let width = (u64::from(screen.width) * u64::from(height) + u64::from(screen.height) / 2) / u64::from(screen.height);
    let rate = Rate::choose(config.fps, screen.refresh_hz, lowered);
    Format { width: (width as u32 & !3).max(4), height: height & !1, rate }
}

/// The name of a clip's application, from its executable.
fn application_name(app: Option<&App>) -> String {
    match app {
        Some(app) if !app.is_shell() => {
            let name = &app.executable;
            let has_extension = name.to_ascii_lowercase().ends_with(".exe");
            if has_extension { name[..name.len() - 4].to_owned() } else { name.clone() }
        }
        _ => "Desktop".into(),
    }
}

/// Returns once the clips asked for are written. The icon goes last. When the user quits, the window goes with it.
pub fn run(args: &Args, updater: &Arc<Updater>, data_dir: &Path, log_dir: &Path) -> Result<Exit> {
    let clips = system::videos_dir()?.join("Rollback");
    let tray = Tray::start(clips.clone(), updater.clone())?;
    if !args.background {
        system::open_interface(None);
    }
    let Some(mut engine) = Engine::start(args, &tray, &clips, data_dir, log_dir)? else {
        // Opened above, and told nothing: there are no services yet.
        system::end_interface(Duration::ZERO);
        return Ok(Exit::Quit);
    };
    match engine.run(&tray, updater) {
        Ok(exit) => {
            engine.finish(exit)?;
            Ok(exit)
        }
        Err(error) if engine.worked => {
            log::error!("Starting again after an unexpected error: {error:#}");
            Ok(Exit::Relaunch)
        }
        Err(error) => Err(error),
    }
}

struct Engine<'a> {
    // Order matters: clips are finished before the recorder stops.
    worker: Worker,
    /// What the interface talks to.
    services: Option<Arc<Services>>,
    recorder: Recorder,
    args: &'a Args,
    room: Room,
    file: ConfigFile,
    config: Config,
    /// `None` while another program has it.
    shortcut: Option<Registration>,
    setup: Setup,
    /// A new setup, and since when.
    wanted: Option<(Setup, Instant)>,
    /// By how many steps the encoder needs a lower rate.
    lowered: u32,
    /// What the buffer runs with, or last ran with.
    started: Option<Started>,
    last_start: Instant,
    /// Starts since the buffer last worked for a while.
    tries: u32,
    /// Whether the buffer ever worked for a while.
    worked: bool,
    locked: bool,
    asleep: bool,
    estimator: Option<Estimator>,
    losses: Losses,
    /// For the log.
    shown_size: Option<(u32, u32)>,
    window: window::Follower,
}

impl<'a> Engine<'a> {
    /// `None` when the user quits before the capture starts.
    fn start(args: &'a Args, tray: &Tray, clips: &Path, data_dir: &Path, log_dir: &Path) -> Result<Option<Self>> {
        let mut room = Room::new(data_dir.join("buffer"), system::total_memory()?);
        let mut file = ConfigFile::open(data_dir.join("config.toml"))?;
        log::info!("Settings in {}", file.path().display());
        let config = match file.changed() {
            Some(Ok(config)) => config,
            Some(Err(error)) => {
                report_bad_settings(&error, "the default ones");
                Config::default()
            }
            None => Config::default(),
        };
        sound::set_volume(config.alert_volume);
        room.follow(&config);

        let Some(setup) = wait_for_screen(args, tray, &config, &room) else { return Ok(None) };
        let options = Options {
            watch_picture: args.watch_picture,
            assume_exclusive: args.assume_exclusive,
            doubt_screen: args.doubt_screen,
            codec: args.codec,
        };
        let obs_dir = data_dir.join("obs");
        let recorder = Recorder::new(setup.screen.clone(), setup.format, options, log_dir, &obs_dir, &room.folder)?;
        let services = library::start(data_dir, clips).map(Arc::new);
        if let Some(services) = &services {
            Tray::watch(services);
        }
        let mut engine = Self {
            worker: Worker::start(recorder.saver(), clips.to_owned(), services.clone()),
            services,
            recorder,
            args,
            room,
            file,
            shortcut: None,
            config,
            setup,
            wanted: None,
            lowered: 0,
            started: None,
            last_start: Instant::now(),
            tries: 0,
            worked: false,
            locked: false,
            asleep: false,
            estimator: None,
            losses: Losses::new(),
            shown_size: None,
            window: window::Follower::default(),
        };
        log_devices();
        engine.follow_devices()?;
        engine.start_buffer();
        engine.shortcut = register(&engine.config, true);
        Ok(Some(engine))
    }

    fn run(&mut self, tray: &Tray, updater: &Updater) -> Result<Exit> {
        let start = Instant::now();
        let (mut last_tick, mut last_slow_tick) = (start, start);
        let mut tick = CALM_TICK;
        loop {
            if self.args.run_for.is_some_and(|limit| start.elapsed().as_secs() >= limit) {
                return Ok(Exit::Quit);
            }
            if shortcut::wait(tick) {
                self.save()?;
            }
            while let Some(event) = tray.next_event() {
                match event {
                    Event::Quit => return Ok(Exit::Quit),
                    Event::Lock => self.locked = true,
                    Event::Unlock => self.locked = false,
                    Event::Suspend => self.asleep = true,
                    Event::Resume => self.asleep = false,
                }
            }
            if last_tick.elapsed() > SLEPT {
                // The buffer would hold a hole as long as the sleep.
                log::info!("The PC slept without a notice");
                self.asleep = false;
                self.pause()?;
            }
            last_tick = Instant::now();

            if self.locked || self.asleep {
                if self.recorder.is_buffering()? && !self.worker.is_busy() {
                    log::info!(
                        "Paused: {}",
                        if self.locked { "the session is locked" } else { "the PC goes to sleep" }
                    );
                    self.pause()?;
                    self.tell_interface()?;
                }
                continue;
            }
            let in_game = self.recorder.follow_game()?;
            tick = match in_game {
                _ if self.recorder.is_entering_game() => ENTERING_TICK,
                true => GAME_TICK,
                false => CALM_TICK,
            };

            if last_slow_tick.elapsed() >= SLOW_TICK {
                last_slow_tick = Instant::now();
                let moment = Moment { running: start.elapsed(), buffer: self.setup.limits.length };
                // In this order: nearly always, no update waits and nothing else has to be asked.
                if updater.should_apply(&moment)
                    && !self.worker.is_busy()
                    && !self.services.as_ref().is_some_and(|services| services.is_busy())
                    && updater.apply(&[BACKGROUND.into()])
                {
                    return Ok(Exit::Quit);
                }
                self.follow_settings();
                if !self.room.disk_refused && has_disk_failed() {
                    self.room.refuse_disk("the disk cannot follow");
                }
                self.follow_devices()?;
                self.follow_losses()?;
                self.tell_interface()?;
                self.follow_window();
                if let Some(exit) = self.follow_screen()? {
                    return Ok(exit);
                }
            }
        }
    }

    fn save(&mut self) -> Result<()> {
        let app = system::foreground_app();
        self.worker.save(Request {
            pressed: Instant::now(),
            time: chrono::Local::now(),
            application: application_name(app.as_ref()),
            hidden: app.is_some_and(|app| app.covers_screen && app.hidden),
            folder: self.config.folder.clone(),
        });
        log_quality(&self.recorder)?;
        if let Some(status) = self.status()? {
            log_status(&status);
        }
        Ok(())
    }

    fn tell_interface(&self) -> Result<()> {
        if let (Some(services), Some(status)) = (&self.services, self.status()?) {
            services.set_status(library::status_for_interface(&status));
        }
        Ok(())
    }

    /// The window leaves its memory to a game, and comes back after it if the user was in the middle of
    /// something.
    fn follow_window(&mut self) {
        let Some(services) = &self.services else { return };
        let window = match services.has_interface() {
            false => Window::Closed,
            true if services.is_interface_working() => Window::Working,
            true => Window::Open,
        };
        let game = system::fullscreen_app().filter(App::is_game);
        match self.window.follow(game.as_ref().map(|game| game.process_id), window, system::is_alive) {
            Some(Action::Close) => {
                let name = game.map_or_else(String::new, |game| game.executable);
                log::info!("{name} is in front, closing the window");
                services.close_interface();
            }
            Some(Action::Open) => {
                log::info!("The game has ended, back to what was going on");
                system::open_interface(None);
            }
            None => {}
        }
    }

    /// `None` until an encoder works.
    fn status(&self) -> Result<Option<Status>> {
        let (Some(started), Some(estimator)) = (self.started, &self.estimator) else { return Ok(None) };
        let (buffered, buffered_bytes) = buffered();
        let app = system::fullscreen_app();
        let limits = self.room.limits(&self.config);
        Ok(Some(Status {
            recording: self.recorder.is_buffering()?,
            paused: self.locked || self.asleep,
            encoder: started.encoder,
            hdr: started.hdr,
            screen: self.setup.screen.clone(),
            format: self.setup.format,
            rate_reason: self.setup.rate_reason,
            buffered,
            buffered_bytes,
            // For the settings as they are now: the new buffer takes a few seconds to come.
            estimates: estimator.estimates(format_for(&self.config, &self.setup.screen, self.lowered), limits),
            limits,
            max_rate: self.max_rate(started),
            memory_room: self.room.memory,
            disk_room: self.room.disk(),
            disk_refused: self.room.disk_refused,
            shortcut_works: self.shortcut.is_some(),
            fullscreen_program: app.is_some(),
            hidden_program: app.is_some_and(|app| app.hidden),
        }))
    }

    /// The highest frame rate that makes sense to ask for.
    fn max_rate(&self, started: Started) -> f64 {
        if self.setup.rate_reason == RateReason::EncoderLimit {
            return self.setup.format.rate.per_second();
        }
        let screen = f64::from(nominal(self.setup.screen.refresh_hz));
        if started.encoder.maker == Maker::Cpu { screen.min(CPU_MAX) } else { screen }
    }

    /// Empties the buffer. `follow_screen` starts it again.
    fn pause(&mut self) -> Result<()> {
        self.recorder.stop_buffer()?;
        self.started_over();
        Ok(())
    }

    /// The next start is not a failure's.
    fn started_over(&mut self) {
        self.tries = 0;
        self.wanted = None;
    }

    fn follow_devices(&mut self) -> Result<()> {
        self.recorder.follow_devices(self.config.sound_device.as_deref(), self.config.microphone_device.as_deref())
    }

    fn follow_settings(&mut self) {
        match self.file.changed() {
            Some(Ok(new)) => {
                log::info!("Settings changed");
                if (new.fps, new.resolution) != (self.config.fps, self.config.resolution) {
                    self.lowered = 0;
                }
                if new.shortcut != self.config.shortcut {
                    self.shortcut = None;
                }
                sound::set_volume(new.alert_volume);
                self.room.follow(&new);
                self.config = new;
                if self.shortcut.is_none() {
                    self.shortcut = register(&self.config, true);
                }
            }
            Some(Err(error)) => report_bad_settings(&error, "the previous ones"),
            // The program that has the shortcut may leave.
            None if self.shortcut.is_none() => self.shortcut = register(&self.config, false),
            None => {}
        }
    }

    fn follow_losses(&mut self) -> Result<()> {
        if !self.recorder.is_buffering()? {
            return Ok(());
        }
        if self.last_start.elapsed() >= STABLE {
            self.worked = true;
            self.tries = 0;
        }
        if let Some(estimator) = &mut self.estimator {
            estimator.measure(buffered(), self.setup.limits);
        }
        if self.losses.look(self.recorder.frame_counts()?) && self.setup.format.rate.can_be_lowered() {
            log::warn!("The encoder cannot follow, lowering the frame rate");
            self.lowered += 1;
        }
        Ok(())
    }

    /// Starts the buffer again when the screen or the settings changed, or when it stopped.
    fn follow_screen(&mut self) -> Result<Option<Exit>> {
        // Fails while no screen is plugged, or while a driver restarts.
        let current = match Setup::read(&self.config, &self.room, self.lowered, self.args.assume_hdr) {
            Ok(current) => current,
            Err(error) => {
                log::debug!("Screen not readable: {error:#}");
                return Ok(None);
            }
        };
        if current.screen != self.setup.screen && self.lowered > 0 {
            // Another GPU may drive the new screen.
            self.lowered = 0;
            return Ok(None);
        }
        let size = system::current_size(&self.setup.screen);
        if size != self.shown_size {
            self.shown_size = size;
            if let Some((width, height)) = size {
                log::info!("The screen shows {width}x{height}, clips keep the shape of the desktop");
            }
        }

        if current == self.setup {
            self.wanted = None;
        } else if self.wanted.as_ref().is_none_or(|(waiting, _)| *waiting != current) {
            self.wanted = Some((current, Instant::now()));
        }
        let settled = self.wanted.as_ref().is_some_and(|(_, since)| since.elapsed() >= SETTLE);
        let stopped = !self.recorder.is_buffering()?
            && (self.tries == 0 || self.last_start.elapsed() >= (RETRY * self.tries).min(MAX_RETRY));
        // Clips already asked for come from the old buffer.
        if !(settled || stopped) || self.worker.is_busy() {
            return Ok(None);
        }

        if let Some((new, _)) = self.wanted.take_if(|_| settled) {
            let same_gpu = new.screen.adapter_index == self.setup.screen.adapter_index;
            if !same_gpu {
                log::info!("Another GPU drives the screen now, and OBS cannot change GPU: starting again");
                return Ok(Some(Exit::Relaunch));
            }
            log::info!("The screen or the settings changed, starting a new buffer");
            self.setup = new;
            self.tries = 0;
            // What worked in the old format may not in the new one.
            self.started = None;
        } else if self.tries >= RELAUNCH_TRIES && self.worked {
            log::error!("The buffer does not come back, starting Rollback again");
            return Ok(Some(Exit::Relaunch));
        } else {
            log::warn!("The buffer is stopped, starting it again");
        }
        self.start_buffer();
        Ok(None)
    }

    /// `follow_screen` tries again after a failure.
    fn start_buffer(&mut self) {
        self.tries += 1;
        self.last_start = Instant::now();
        self.losses = Losses::new();
        if let Err(error) = self.try_start_buffer() {
            log::error!("The buffer does not start: {error:#}");
            if self.tries == SAME_ENCODER_TRIES + 1 {
                play(Sound::Failure);
            }
        }
    }

    fn try_start_buffer(&mut self) -> Result<()> {
        self.setup.log();
        let same = self.started.filter(|_| self.tries <= SAME_ENCODER_TRIES);
        let mut started = self.recorder.start_buffer(&self.setup.screen, self.setup.format, self.setup.limits, same)?;
        // Before anything is recorded.
        if started.encoder.maker == Maker::Cpu && self.is_too_fast_for_cpu() {
            log::warn!("No GPU encoder works, using the CPU at a lower frame rate");
            while self.is_too_fast_for_cpu() {
                self.lowered += 1;
                self.setup.format = format_for(&self.config, &self.setup.screen, self.lowered);
            }
            self.setup.rate_reason = RateReason::EncoderLimit;
            self.setup.log();
            let (screen, format) = (&self.setup.screen, self.setup.format);
            started = self.recorder.start_buffer(screen, format, self.setup.limits, Some(started))?;
        }
        match &mut self.estimator {
            Some(estimator) => estimator.follow(self.setup.format),
            None => self.estimator = Some(Estimator::new(self.setup.format)),
        }
        self.started = Some(started);
        Ok(())
    }

    fn is_too_fast_for_cpu(&self) -> bool {
        self.setup.format.rate.per_second() > CPU_MAX
    }

    fn finish(self, exit: Exit) -> Result<()> {
        log::info!("Quitting");
        let Self { worker, services, mut recorder, shortcut, .. } = self;
        let asked = Instant::now();
        // Otherwise the next engine finds the window where it was.
        let closes_window = exit == Exit::Quit;
        if closes_window && let Some(services) = &services {
            services.quit_interface();
        }
        drop(shortcut);
        drop(worker);
        if let Some(picture) = recorder.stop_buffer()? {
            log::info!("Picture changed in {} of {} frames, {} black", picture.changed, picture.frames, picture.black);
            if let Some(problem) = picture.problem() {
                log::warn!("{problem}");
            }
        }
        if closes_window {
            system::end_interface(WINDOW_END.saturating_sub(asked.elapsed()));
        }
        // The window no longer needs answers.
        drop(services);
        Ok(())
    }
}

/// When Windows starts, the screen may still be off. `None` when the user quits first.
fn wait_for_screen(args: &Args, tray: &Tray, config: &Config, room: &Room) -> Option<Setup> {
    let mut logged = false;
    loop {
        match Setup::read(config, room, 0, args.assume_hdr) {
            Ok(setup) => return Some(setup),
            Err(error) if !logged => log::warn!("Waiting for a screen: {error:#}"),
            Err(_) => {}
        }
        logged = true;
        while let Some(event) = tray.next_event() {
            if event == Event::Quit {
                return None;
            }
        }
        thread::sleep(SLOW_TICK);
    }
}

/// Watches the frames that never reach the clips.
struct Losses {
    since: Instant,
    counts: FrameCounts,
    /// How many looks in a row found an encoder that cannot follow.
    overloaded: u32,
}

impl Losses {
    fn new() -> Self {
        Self { since: Instant::now(), counts: FrameCounts::default(), overloaded: 0 }
    }

    /// True when the encoder cannot follow. Takes what `frame_counts` gives, at any time.
    fn look(&mut self, counts: FrameCounts) -> bool {
        if self.since.elapsed() < LOSS_TICK {
            return false;
        }
        let rendered = counts.rendered.saturating_sub(self.counts.rendered);
        let late = counts.late.saturating_sub(self.counts.late);
        let refused = counts.refused.saturating_sub(self.counts.refused);
        if late + refused > 0 {
            log::info!("In the last 10 s: {late} frames late, {refused} refused by the encoder, of {rendered}");
        }
        self.since = Instant::now();
        self.counts = counts;
        self.overloaded = if exceeds(refused, rendered) { self.overloaded + 1 } else { 0 };
        if self.overloaded < 2 {
            return false;
        }
        self.overloaded = 0;
        true
    }
}

fn exceeds(refused: u32, rendered: u32) -> bool {
    f64::from(refused) > f64::from(rendered) * MAX_REFUSED
}

fn log_devices() {
    for (kind, name) in [(Kind::Output, "Sound output"), (Kind::Microphone, "Microphone")] {
        match audio::devices(kind) {
            Ok(devices) => {
                for device in devices {
                    let default = if device.is_default { ", used by Windows" } else { "" };
                    log::info!("{name}: {} '{}'{default}", device.name, device.id);
                }
            }
            Err(error) => log::warn!("{error:#}"),
        }
    }
}

fn log_status(status: &Status) {
    let estimates = status.estimates;
    log::info!(
        "Estimates ({}): {:.1} MB per clip, up to {:.1} MB in the buffer, {} s at most",
        if estimates.measured { "measured" } else { "cautious guess" },
        estimates.clip_bytes as f64 / 1e6,
        estimates.memory_bytes as f64 / 1e6,
        estimates.longest_clip.as_secs()
    );
    log::debug!("{status:?}");
}

/// Repeated failures stay silent.
fn register(config: &Config, first_try: bool) -> Option<Registration> {
    match Registration::new(&config.shortcut).context("the shortcut does not work") {
        Ok(registration) => {
            log::info!("Press {} to save a clip", config.shortcut);
            Some(registration)
        }
        Err(error) => {
            if first_try {
                log::error!("{error:#}");
                play(Sound::Failure);
            }
            None
        }
    }
}

fn report_bad_settings(error: &anyhow::Error, kept: &str) {
    log::error!("Settings not understood, using {kept}: {error:#}");
    play(Sound::Failure);
}

fn log_quality(recorder: &Recorder) -> Result<()> {
    let frames = recorder.frame_counts()?;
    log::info!(
        "Since the buffer started: {} frames, {} of them late, {} refused by the encoder",
        frames.rendered,
        frames.late,
        frames.refused
    );
    for (track, peak_db) in recorder.take_peaks() {
        if peak_db.is_finite() {
            log::info!("{track} peaks at {peak_db:.0} dB");
        } else {
            log::info!("{track} is silent");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(width: u32, height: u32, refresh_hz: u32) -> Screen {
        Screen {
            device: String::new(),
            width,
            height,
            refresh_hz,
            adapter_index: 0,
            adapter_name: String::new(),
            hdr: None,
        }
    }

    #[test]
    fn clips_keep_the_shape_of_the_screen() {
        let format = |resolution, width, height| {
            let config = Config { resolution, ..Config::default() };
            let format = format_for(&config, &screen(width, height, 144), 0);
            (format.width, format.height)
        };
        assert_eq!(format(None, 2560, 1440), (2560, 1440));
        assert_eq!(format(Some(1080), 2560, 1440), (1920, 1080));
        assert_eq!(format(Some(1080), 1280, 960), (1280, 960));
        assert_eq!(format(Some(1080), 3440, 1440), (2580, 1080));
        assert_eq!(Config::default().resolution, Some(1080));
    }

    #[test]
    fn the_disk_serves_only_when_it_can() {
        const GB: u64 = 1024 * 1024 * 1024;
        let folder = std::env::temp_dir().join("rollback-no-buffer");
        let mut room = Room { folder, memory: GB, disk: None, disk_refused: false };
        let on = Config { buffer_on_disk: true, ..Config::default() };
        let off = Config::default();
        assert_eq!(room.limits(&off), Limits { length: off.clip_length(), bytes: GB, on_disk: false });

        room.disk = Some(50 * GB);
        room.follow(&on);
        assert_eq!(room.limits(&on), Limits { length: on.clip_length(), bytes: 50 * GB, on_disk: true });
        room.refuse_disk("a test");
        room.follow(&on);
        assert!(!room.limits(&on).on_disk);
        // Asked again.
        room.follow(&off);
        room.memory = u64::MAX;
        room.follow(&on);
        assert!(room.disk_refused);
        assert!(!room.limits(&on).on_disk);
    }

    #[test]
    fn clips_are_named_after_the_program() {
        let app = |executable: &str| App {
            process_id: 1,
            title: String::new(),
            class: String::new(),
            executable: executable.into(),
            covers_screen: true,
            title_bar: false,
            hidden: false,
        };
        assert_eq!(application_name(Some(&app("osu!.exe"))), "osu!");
        assert_eq!(application_name(Some(&app("Explorer.EXE"))), "Desktop");
        assert_eq!(application_name(None), "Desktop");
    }
}
