//! The two sounds of Rollback, made by `sounds/make.py`. Windows's own depend on the user's sound
//! scheme, which may be silent.

use std::{
    sync::{
        OnceLock,
        mpsc::{Sender, channel},
    },
    thread,
};

use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC},
    core::PCWSTR,
};

use crate::capture::keep_out_of_clips;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    Success,
    Failure,
}

/// Whole WAV files.
const SAVED: &[u8] = include_bytes!("../sounds/saved.wav");
const FAILED: &[u8] = include_bytes!("../sounds/failed.wav");

/// Returns at once. The sound never ends up in a clip.
pub fn play(sound: Sound) {
    static QUEUE: OnceLock<Sender<Sound>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (queue, sounds) = channel();
        thread::spawn(move || {
            for sound in sounds {
                keep_out_of_clips(|| play_whole(sound));
            }
        });
        queue
    });
    let _ = queue.send(sound);
}

fn play_whole(sound: Sound) {
    let file = match sound {
        Sound::Success => SAVED,
        Sound::Failure => FAILED,
    };
    // SAFETY: with SND_MEMORY, the pointer is that of a whole WAV file, which is part of the program.
    let played = unsafe { PlaySoundW(PCWSTR(file.as_ptr().cast()), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT) };
    if !played.as_bool() {
        log::warn!("Could not play a sound");
    }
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
}
