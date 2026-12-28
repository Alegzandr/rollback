//! The two sounds of Rollback, computed rather than shipped as files. Windows's own depend on the
//! user's sound scheme, which may be silent.

use std::{
    f32::consts::TAU,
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

const SAMPLE_RATE: u32 = 48_000;

/// Loud enough over a game, without startling anyone.
const VOLUME: f32 = 0.25;

/// Hertz and seconds. Going up means success, going down means failure.
const SUCCESS: [(f32, f32); 2] = [(659.3, 0.09), (987.8, 0.22)];
const FAILURE: [(f32, f32); 2] = [(311.1, 0.16), (207.7, 0.34)];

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
    static SOUNDS: [OnceLock<Vec<u8>>; 2] = [OnceLock::new(), OnceLock::new()];
    let (index, notes) = match sound {
        Sound::Success => (0, &SUCCESS),
        Sound::Failure => (1, &FAILURE),
    };
    let file = SOUNDS[index].get_or_init(|| wav(notes));
    // SAFETY: with SND_MEMORY, the pointer is that of a whole WAV file, which is never freed.
    let played = unsafe { PlaySoundW(PCWSTR(file.as_ptr().cast()), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT) };
    if !played.as_bool() {
        log::warn!("Could not play a sound");
    }
}

fn wav(notes: &[(f32, f32)]) -> Vec<u8> {
    let samples: Vec<u8> = notes.iter().flat_map(|note| tone(*note)).flat_map(i16::to_le_bytes).collect();
    let size = samples.len() as u32;
    let mut file = Vec::with_capacity(44 + samples.len());
    file.extend(b"RIFF");
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    // Uncompressed, one channel.
    file.extend(1u16.to_le_bytes());
    file.extend(1u16.to_le_bytes());
    file.extend(SAMPLE_RATE.to_le_bytes());
    file.extend((SAMPLE_RATE * 2).to_le_bytes());
    file.extend(2u16.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(samples);
    file
}

/// Fades in and out, as a cut wave clicks.
fn tone((frequency, seconds): (f32, f32)) -> impl Iterator<Item = i16> {
    let count = (seconds * SAMPLE_RATE as f32) as u32;
    (0..count).map(move |index| {
        let time = index as f32 / SAMPLE_RATE as f32;
        let fade_in = (time / 0.005).min(1.0);
        let fade_out = ((seconds - time) / seconds).powi(2);
        ((TAU * frequency * time).sin() * fade_in * fade_out * VOLUME * f32::from(i16::MAX)) as i16
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sounds_are_valid_and_never_click() {
        for notes in [SUCCESS, FAILURE] {
            let file = wav(&notes);
            assert_eq!(file.len() - 8, u32::from_le_bytes(file[4..8].try_into().unwrap()) as usize);
            let samples: Vec<_> = file[44..].chunks(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]])).collect();
            let highest_step = samples.windows(2).map(|pair| (i32::from(pair[1]) - i32::from(pair[0])).abs()).max();
            assert!(highest_step < Some(1500), "{highest_step:?}");
            assert_eq!(samples[0], 0);
        }
    }
}
