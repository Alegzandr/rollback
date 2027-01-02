//! What the engine is doing, for the interface.

use std::time::Duration;

use crate::{
    capture::{Format, Limits},
    encoders::Encoder,
    estimate::Estimates,
    system::Screen,
};

/// Why clips have this frame rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RateReason {
    Settings,
    /// The settings ask for more than the screen shows.
    ScreenLimit,
    /// The encoder could not follow.
    EncoderLimit,
}

impl RateReason {
    pub fn text(self) -> &'static str {
        match self {
            Self::Settings => "from the settings",
            Self::ScreenLimit => "the most this screen allows",
            Self::EncoderLimit => "the most this PC can encode",
        }
    }
}

/// Only logged until the interface exists.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Status {
    pub recording: bool,
    /// While the session is locked or the PC sleeps.
    pub paused: bool,
    pub encoder: &'static Encoder,
    /// Whether clips are in HDR. They keep the white level found in `screen.hdr`, which a
    /// conversion to SDR needs.
    pub hdr: bool,
    pub screen: Screen,
    pub format: Format,
    pub rate_reason: RateReason,
    /// For the settings as they are now.
    pub limits: Limits,
    /// Frames per second that the screen and the encoder allow.
    pub max_rate: f64,
    /// What a buffer in memory, then on the disk, may take.
    pub memory_room: u64,
    pub disk_room: u64,
    /// The settings ask for the disk, which is too full or too slow.
    pub disk_refused: bool,
    pub buffered: Duration,
    pub buffered_bytes: u64,
    pub estimates: Estimates,
    /// False while another program uses the shortcut.
    pub shortcut_works: bool,
    pub fullscreen_program: bool,
    /// It hides from captures: clips show what is behind it instead.
    pub hidden_program: bool,
}
