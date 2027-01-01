//! What the interface shows of a clip besides the video: its thumbnail, the pictures of the
//! timeline, its waveforms and its microphone alone.
//!
//! All of it lives in a folder per clip, can be deleted at any time, and is made again.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};

use crate::{
    ffmpeg::{CLIP, Ffmpeg, text},
    probe::Media,
};

pub const THUMBNAIL: &str = "thumbnail.jpg";
/// The same picture, for the clips that the interface shows large.
pub const POSTER: &str = "poster.jpg";
pub const STRIP: &str = "strip.jpg";
/// One byte per track and per step, from 0 to 255. The tracks follow each other.
pub const WAVES: &str = "waves.bin";
/// A regular video player only plays one track: the interface plays this one next to it.
pub const MICROPHONE: &str = "microphone.m4a";

/// The timeline gives more room to what is close to the end. Same formula as in the interface.
pub const CURVE: f64 = 8.0;
pub const STRIP_PICTURES: usize = 12;
pub const WAVES_PER_SECOND: usize = 20;
const WAVE_RATE: usize = 8_000;

/// Seconds shown at a position of the timeline, from 0 to 1.
fn time_at(position: f64, duration: f64) -> f64 {
    let curve = (1.0 + duration / CURVE).ln();
    duration - CURVE * (((1.0 - position) * curve).exp() - 1.0)
}

/// Before `-ss`: the key frame before is close enough, and the only picture to decode. FFmpeg goes on for
/// hundreds of others otherwise, even once it has the one it needs: seconds in AV1.
const KEY_FRAME_ONLY: [&str; 5] = ["-noaccurate_seek", "-discard:v", "nokey", "-t", "0.5"];

/// HDR to SDR, in a picture that already has its final size.
const TO_SDR: &str = "zscale=t=linear:npl=203,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=mobius:desat=0,\
                      zscale=t=bt709:m=bt709:r=tv";

/// The filters that every picture goes through.
pub fn finish(media: &Media) -> String {
    if media.hdr { format!("{TO_SDR},format=yuv420p") } else { "format=yuv420p".into() }
}

fn seconds(value: f64) -> String {
    format!("{:.3}", value.max(0.0))
}

/// Writes under another name first: a half-written file is never shown.
fn produce(folder: &Path, name: &str, make: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let part = folder.join(format!("part-{name}"));
    make(&part).with_context(|| format!("making {name}"))?;
    fs::rename(&part, folder.join(name))?;
    Ok(())
}

pub struct Preview<'a> {
    pub ffmpeg: &'a Ffmpeg,
    pub clip: PathBuf,
    pub media: &'a Media,
    /// Where the files go.
    pub folder: PathBuf,
}

impl Preview<'_> {
    pub fn has_thumbnail(&self) -> bool {
        self.folder.join(THUMBNAIL).exists()
    }

    pub fn is_complete(&self) -> bool {
        // Made last.
        self.folder.join(WAVES).exists() && self.has_thumbnail()
    }

    /// Fast enough to be made right after the save: a single picture is decoded.
    pub fn make_thumbnail(&self) -> Result<()> {
        fs::create_dir_all(&self.folder)?;
        // What made the player press the shortcut happened a few seconds before.
        let time = seconds((self.media.duration - 8.0).max(self.media.duration / 2.0));
        let [poster, small] = if self.media.is_narrow() { ["1280:720", "480:270"] } else { ["-2:720", "-2:270"] };
        let filter = format!(
            "[0:v:0]trim=end_frame=1,setpts=PTS-STARTPTS,scale={poster}:flags=bicubic,setsar=1,{},split[poster][copy];[copy]scale={small}:flags=area[small]",
            finish(self.media)
        );
        let end = ["-frames:v", "1", "-q:v", "4", "-update", "1", "-y"];
        // The thumbnail comes last: once it is there, both are.
        produce(&self.folder, THUMBNAIL, |thumbnail| {
            produce(&self.folder, POSTER, |poster| {
                let input = [text(&self.clip)?, "-filter_complex", &filter];
                let args = [&KEY_FRAME_ONLY[..], &["-ss", &time], &CLIP, &input].concat();
                let outputs =
                    [&["-map", "[poster]"][..], &end, &[text(poster)?, "-map", "[small]"], &end, &[text(thumbnail)?]];
                self.ffmpeg.read(&[&args[..], &outputs.concat()].concat())?;
                Ok(())
            })
        })
    }

    pub fn make_rest(&self) -> Result<()> {
        fs::create_dir_all(&self.folder)?;
        if self.media.audio_tracks > 1 && !self.folder.join(MICROPHONE).exists() {
            self.make_microphone()?;
        }
        if !self.folder.join(STRIP).exists() {
            self.make_strip()?;
        }
        self.make_waves()
    }

    fn make_microphone(&self) -> Result<()> {
        produce(&self.folder, MICROPHONE, |part| {
            let args = [text(&self.clip)?, "-map", "0:a:1", "-c", "copy", "-movflags", "+faststart"];
            self.ffmpeg.read(&[&CLIP[..], &args, &["-f", "mp4", "-y", text(part)?]].concat())?;
            Ok(())
        })
    }

    /// Opens the file once per picture: reading it from end to end would take a GB.
    fn make_strip(&self) -> Result<()> {
        let clip = text(&self.clip)?;
        let times: Vec<_> = (0..STRIP_PICTURES)
            .map(|i| seconds(time_at((i as f64 + 0.5) / STRIP_PICTURES as f64, self.media.duration)))
            .collect();
        let mut args = Vec::new();
        let mut filter = String::new();
        let mut row = String::new();
        for (i, time) in times.iter().enumerate() {
            args.extend(KEY_FRAME_ONLY);
            args.extend(["-ss", time, "-threads", "1"]);
            args.extend(CLIP);
            args.push(clip);
            // On a wide picture, only the center is kept.
            let shape = if self.media.is_narrow() { "scale=228:128" } else { "scale=-2:128,crop='min(iw,228)':128" };
            filter += &format!(
                "[{i}:v:0]trim=end_frame=1,setpts=PTS-STARTPTS,{shape},scale=228:128,setsar=1,{}[p{i}];",
                finish(self.media)
            );
            row += &format!("[p{i}]");
        }
        filter += &format!("{row}hstack=inputs={STRIP_PICTURES}[strip]");
        produce(&self.folder, STRIP, |part| {
            let end = ["-filter_complex", &filter, "-map", "[strip]", "-frames:v", "1", "-q:v", "5", "-update", "1"];
            self.ffmpeg.read(&[&args[..], &end, &["-y", text(part)?]].concat())?;
            Ok(())
        })
    }

    fn make_waves(&self) -> Result<()> {
        let mut waves = Vec::new();
        let steps = (self.media.duration * WAVES_PER_SECOND as f64).ceil() as usize;
        for track in 0..self.media.audio_tracks.min(2) {
            let (map, rate) = (format!("0:a:{track}"), WAVE_RATE.to_string());
            let args = [text(&self.clip)?, "-map", &map, "-ac", "1", "-ar", &rate, "-f", "s16le", "-"];
            let mut wave = peaks(&self.ffmpeg.read(&[&CLIP[..], &args].concat())?);
            wave.resize(steps, 0);
            waves.extend(wave);
        }
        produce(&self.folder, WAVES, |part| Ok(fs::write(part, &waves)?))
    }
}

/// The loudest sample of each step. The square root keeps quiet sounds visible.
fn peaks(samples: &[u8]) -> Vec<u8> {
    let step = WAVE_RATE / WAVES_PER_SECOND * 2;
    let peak = |chunk: &[u8]| {
        let loudest = chunk.as_chunks::<2>().0.iter().map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs()).max();
        ((f64::from(loudest.unwrap_or(0)) / 32768.0).sqrt() * 255.0) as u8
    };
    samples.chunks(step).map(peak).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{probe::probe, testing};

    #[test]
    fn everything_is_made_from_a_clip() {
        let folder = testing::Folder::new("preview");
        let clip = folder.join("clip.mp4");
        testing::make_clip(&clip, 3, "640x480", 30);
        let media = probe(&clip).unwrap();
        let ffmpeg = testing::ffmpeg();
        let preview = Preview { ffmpeg: &ffmpeg, clip, media: &media, folder: folder.join("cache") };
        assert!(!preview.is_complete());
        preview.make_thumbnail().unwrap();
        preview.make_rest().unwrap();
        assert!(preview.is_complete());

        let waves = fs::read(preview.folder.join(WAVES)).unwrap();
        assert_eq!(waves.len() % 2, 0);
        // The PC plays a tone in the test clips, and the microphone is silent.
        let (pc, microphone) = waves.split_at(waves.len() / 2);
        assert!(pc[10] > 50 && microphone.iter().all(|&level| level < 5), "{pc:?} {microphone:?}");
        // JPEG files say their size after the marker FF C0.
        let strip = fs::read(preview.folder.join(STRIP)).unwrap();
        let at = strip.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        let size = |at: usize| u16::from_be_bytes([strip[at], strip[at + 1]]) as usize;
        assert_eq!((size(at + 7), size(at + 5)), (228 * STRIP_PICTURES, 128));
    }

    #[test]
    fn the_timeline_opens_up_towards_the_end() {
        assert!((time_at(0.0, 300.0)).abs() < 1e-9);
        assert!((time_at(1.0, 300.0) - 300.0).abs() < 1e-9);
        assert!(time_at(0.5, 300.0) > 250.0);
    }
}
