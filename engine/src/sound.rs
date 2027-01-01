//! The two sounds of Rollback, made by `sounds/make.py`. Windows's own depend on the user's sound
//! scheme, which may be silent.

use std::{
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::Duration,
};

use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FLAGS, SND_MEMORY, SND_NODEFAULT, SND_SYNC},
    core::PCWSTR,
};

use crate::{capture::keep_out_of_clips, config::DEFAULT_ALERT_VOLUME};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Success,
    Failure,
}

/// Whole WAV files.
const SAVED: &[u8] = include_bytes!("../sounds/saved.wav");
const FAILED: &[u8] = include_bytes!("../sounds/failed.wav");

/// Of the samples in these files, which are 16-bit.
const HEADER: usize = 44;
const BYTES_PER_SECOND: usize = 48_000 * 2 * 2;

/// From 0 to 100, as in the settings.
static VOLUME: AtomicU32 = AtomicU32::new(DEFAULT_ALERT_VOLUME);

struct Order {
    sound: Sound,
    volume: u32,
    /// Gives way to the next one.
    preview: bool,
}

/// For the next sounds.
pub fn set_volume(volume: u32) {
    VOLUME.store(volume, Ordering::Relaxed);
}

/// Returns at once. The sound never ends up in a clip.
pub fn play(sound: Sound) {
    order(Order { sound, volume: VOLUME.load(Ordering::Relaxed), preview: false });
}

/// What a saved clip would sound like at this volume. Replaces the preview that still rings.
pub fn preview(volume: u32) {
    order(Order { sound: Sound::Success, volume: volume.min(100), preview: true });
}

fn order(order: Order) {
    static QUEUE: OnceLock<Sender<Order>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (queue, orders) = channel::<Order>();
        thread::spawn(move || {
            while let Ok(order) = orders.recv() {
                if order.volume > 0 {
                    keep_out_of_clips(|| play_whole(order, &orders));
                }
            }
        });
        queue
    });
    let _ = queue.send(order);
}

/// Plays a sound to its end, and the ones that replace it meanwhile.
fn play_whole(mut order: Order, orders: &Receiver<Order>) {
    while order.preview {
        let file = at_volume(order.sound, order.volume);
        start(&file, SND_ASYNC);
        let length = Duration::from_secs_f64((file.len() - HEADER) as f64 / BYTES_PER_SECOND as f64);
        let next = orders.recv_timeout(length);
        // Windows reads the file until then.
        // SAFETY: no sound is given, which only stops the current one.
        let _ = unsafe { PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0)) };
        match next {
            Ok(next) => order = next,
            Err(_) => return,
        }
    }
    if order.volume > 0 {
        start(&at_volume(order.sound, order.volume), SND_SYNC);
    }
}

/// With `SND_ASYNC`, `file` must outlive the sound.
fn start(file: &[u8], how: SND_FLAGS) {
    // SAFETY: with SND_MEMORY, the pointer is that of a whole WAV file, which the callers keep until
    // the sound is over or stopped.
    let played = unsafe { PlaySoundW(PCWSTR(file.as_ptr().cast()), None, SND_MEMORY | SND_NODEFAULT | how) };
    if !played.as_bool() {
        log::warn!("Could not play a sound");
    }
}

/// A whole WAV file. The ear hears ratios: with the square, 50 sounds about half as loud as 100.
fn at_volume(sound: Sound, volume: u32) -> Vec<u8> {
    let mut file = match sound {
        Sound::Success => SAVED,
        Sound::Failure => FAILED,
    }
    .to_vec();
    let gain = (volume as f32 / 100.0).powi(2);
    for sample in file[HEADER..].as_chunks_mut::<2>().0 {
        *sample = ((f32::from(i16::from_le_bytes(*sample)) * gain).round() as i16).to_le_bytes();
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_whole_and_never_click() {
        for file in [SAVED, FAILED] {
            assert_eq!(&file[..4], b"RIFF");
            assert_eq!(file.len() - 8, u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize);
            assert_eq!(&file[36..40], b"data");
            let samples: Vec<_> = file[44..].chunks(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
            // Two channels, which start and end in silence.
            for edge in [&samples[..2], &samples[samples.len() - 2..]] {
                assert!(edge.iter().all(|sample| sample.abs() < 50), "{edge:?}");
            }
        }
    }
    #[test]
    fn the_volume_changes_the_samples_only() {
        let loudest = |file: &[u8]| {
            let samples = file[HEADER..].as_chunks::<2>().0.iter();
            samples.map(|sample| i16::from_le_bytes(*sample).unsigned_abs()).max().unwrap()
        };
        assert_eq!(at_volume(Sound::Success, 100), SAVED);
        let half = at_volume(Sound::Failure, 50);
        assert_eq!((half.len(), &half[..HEADER]), (FAILED.len(), &FAILED[..HEADER]));
        assert_eq!(loudest(&half), (f32::from(loudest(FAILED)) / 4.0).round() as u16);
        assert_eq!(loudest(&at_volume(Sound::Success, 0)), 0);
    }
}
