//! Destinations: what each one accepts, and the FFmpeg command that makes the file.

use std::path::Path;

use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};

use crate::{ffmpeg::Encoder, probe::Media};

/// Under this difference, a picture counts as 16:9: 1360 x 768 is one in practice.
const TOLERANCE: f64 = 0.02;
const WIDE: f64 = 16.0 / 9.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    /// What the user keeps of the recording: cut without a new encoding, as good and instant.
    Moment,
    Discord,
    YouTube,
    X,
    /// TikTok, Reels and Shorts.
    Vertical,
}

/// Limits read on the official pages on 2026-12-28, for free accounts.
struct Limits {
    /// Seconds.
    length: Option<f64>,
    /// Bytes, a little under what the site says.
    size: Option<u64>,
    max_height: u32,
}

impl Destination {
    const fn limits(self) -> Limits {
        match self {
            Self::Moment => Limits { length: None, size: None, max_height: u32::MAX },
            Self::Discord => Limits { length: None, size: Some(19_500_000), max_height: 1080 },
            Self::YouTube => Limits { length: None, size: None, max_height: u32::MAX },
            Self::X => Limits { length: Some(140.0), size: None, max_height: 720 },
            Self::Vertical => Limits { length: Some(180.0), size: Some(290_000_000), max_height: 1920 },
        }
    }

    /// As in the name of the file and in the library.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Moment => "moment",
            Self::Discord => "discord",
            Self::YouTube => "youtube",
            Self::X => "x",
            Self::Vertical => "vertical",
        }
    }
}

/// Part of the displayed picture that a vertical clip keeps, from 0 to 1 on each axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub clip_id: i64,
    pub destination: Destination,
    /// Seconds from the start of the clip.
    pub start: f64,
    pub end: f64,
    /// From 0 to 1.
    pub pc_volume: f64,
    pub mic_volume: f64,
    /// Show a picture narrower than 16:9 as 16:9.
    pub stretch: bool,
    /// For a vertical clip. `None`: centered, at full height.
    pub frame: Option<Frame>,
}

impl Request {
    pub fn check(&self, media: &Media) -> Result<()> {
        ensure!(self.start >= 0.0 && self.end <= media.duration + 1.0, "the selection is outside the clip");
        ensure!(self.end - self.start >= 0.1, "the selection is too short");
        ensure!([self.pc_volume, self.mic_volume].iter().all(|v| (0.0..=1.0).contains(v)), "impossible volume");
        if let Some(Frame { x, y, width, height }) = self.frame {
            let fits = |start: f64, length: f64| start >= -0.001 && length > 0.05 && start + length <= 1.001;
            ensure!(fits(x, width) && fits(y, height), "the frame is outside the picture");
        }
        Ok(())
    }

    fn length(&self) -> f64 {
        self.end - self.start
    }
}

/// What the file will be.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Bytes, estimated.
    pub size: u64,
    /// Seconds, when the destination has a limit.
    pub max_length: Option<f64>,
    pub too_long: bool,
    /// Kilobits per second.
    #[serde(skip)]
    video_kbps: u32,
    #[serde(skip)]
    audio_kbps: u32,
}

/// Shape of the picture as shown: width over height.
fn shape(media: &Media, stretch: bool) -> f64 {
    let own = f64::from(media.width) / f64::from(media.height);
    if stretch && is_narrow(media) { WIDE } else { own }
}

pub fn is_narrow(media: &Media) -> bool {
    f64::from(media.width) / f64::from(media.height) < WIDE * (1.0 - TOLERANCE)
}

fn even(value: f64) -> u32 {
    ((value / 2.0).round() as u32 * 2).max(2)
}

/// YouTube's recommended bitrates for H.264 in SDR, by height, at 30 and 60 frames per second.
fn youtube_kbps(height: u32, fps: f64) -> u32 {
    let (at_30, at_60) = match height {
        0..=480 => (2_500, 4_000),
        481..=720 => (5_000, 7_500),
        721..=1080 => (8_000, 12_000),
        1081..=1440 => (16_000, 24_000),
        _ => (45_000, 68_000),
    };
    if fps > 31.0 { at_60 } else { at_30 }
}

/// `own_size`: bytes of the whole clip.
pub fn plan(request: &Request, media: &Media, own_size: u64) -> Plan {
    let destination = request.destination;
    let limits = destination.limits();
    let length = request.length().max(0.1);
    let shape = shape(media, request.stretch);
    let own_fps = media.fps.max(1.0);
    let max_kbps = |size: u64, audio: u32| ((size as f64 * 8.0 / 1000.0 / length) as u32).saturating_sub(audio);

    let (max_height, fps, video_kbps, audio_kbps) = match destination {
        Destination::Moment => {
            let part = (length / media.duration.max(length)).min(1.0);
            return Plan {
                width: if request.stretch && is_narrow(media) {
                    even(f64::from(media.height) * shape)
                } else {
                    media.width
                },
                height: media.height,
                fps: media.fps,
                size: (own_size as f64 * part) as u64,
                max_length: None,
                too_long: false,
                video_kbps: 0,
                audio_kbps: 0,
            };
        }
        // What fits decides of the size of the picture: fewer, better pixels.
        Destination::Discord => {
            let size = limits.size.unwrap_or(u64::MAX);
            let audio = if max_kbps(size, 128) < 1_000 { 64 } else { 128 };
            let kbps = max_kbps(size, audio);
            let (height, fps, enough) = match kbps {
                8_000.. => (1080, 60.0, 14_000),
                2_500.. => (720, 60.0, 8_000),
                1_200.. => (720, 30.0, 8_000),
                500.. => (480, 30.0, 8_000),
                _ => (360, 30.0, 8_000),
            };
            (height, fps, kbps.clamp(40, enough), audio)
        }
        Destination::YouTube => {
            let fps = own_fps.min(60.0);
            (media.height, fps, youtube_kbps(media.height, fps), 384)
        }
        Destination::X => (720, 60.0, 8_000, 128),
        Destination::Vertical => (1920, 60.0, 12_000, 192),
    };
    let fps = own_fps.min(fps);
    let (width, height) = if destination == Destination::Vertical {
        (1080, 1920)
    } else {
        // Never larger than the clip.
        let height = media.height.min(max_height).min(limits.max_height);
        (even(f64::from(height) * shape), even(height.into()))
    };
    let size = (f64::from(video_kbps + audio_kbps) * 1000.0 / 8.0 * length) as u64;
    Plan {
        width,
        height,
        fps,
        size: limits.size.map_or(size, |max| size.min(max)),
        max_length: limits.length,
        too_long: limits.length.is_some_and(|max| length > max + 0.05),
        video_kbps,
        audio_kbps,
    }
}

impl Plan {
    /// The same file, lighter: the encoder went over the limit of the destination.
    pub fn lighter(&self, destination: Destination, size: u64) -> Option<Self> {
        let max = destination.limits().size.filter(|max| size > *max)?;
        let ratio = max as f64 / size as f64 * 0.95;
        Some(Self { video_kbps: ((f64::from(self.video_kbps) * ratio) as u32).max(20), ..self.clone() })
    }
}

/// To the microsecond: a hair before a key frame would mean the one before.
fn seconds(value: f64) -> String {
    format!("{value:.6}")
}

/// HDR to SDR, in a picture that already has its final size.
const TO_SDR: &str = "zscale=t=linear:npl=203,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=mobius:desat=0,\
                      zscale=t=bt709:m=bt709:r=tv";

/// The filters that every picture goes through, whatever it is for.
pub fn finish(media: &Media) -> String {
    if media.hdr { format!("{TO_SDR},format=yuv420p") } else { "format=yuv420p".into() }
}

fn video_filter(request: &Request, media: &Media, plan: &Plan) -> String {
    let finish = finish(media);
    let mut start = String::from("[0:v:0]");
    if media.fps > plan.fps + 0.1 {
        start += &format!("fps={},", plan.fps);
    }
    if request.destination != Destination::Vertical {
        return format!("{start}scale={}:{}:flags=bicubic,setsar=1,{finish}[v]", plan.width, plan.height);
    }

    let shape = shape(media, request.stretch);
    let target = f64::from(plan.width) / f64::from(plan.height);
    let frame = request.frame.unwrap_or_else(|| {
        let width = (target / shape).min(1.0);
        Frame { x: (1.0 - width) / 2.0, y: 0.0, width, height: 1.0 }
    });
    let (width, height) = (f64::from(media.width), f64::from(media.height));
    let crop_width = even(width * frame.width).min(media.width & !1);
    let crop_height = even(height * frame.height).min(media.height & !1);
    let crop = format!(
        "crop={crop_width}:{crop_height}:{}:{}",
        ((width * frame.x) as u32).min(media.width - crop_width),
        ((height * frame.y) as u32).min(media.height - crop_height)
    );
    let kept_shape = frame.width * shape / frame.height;
    if kept_shape <= target * 1.01 {
        return format!("{start}{crop},scale={}:{}:flags=bicubic,setsar=1,{finish}[v]", plan.width, plan.height);
    }
    // More than fits: the picture keeps its width, over a blurred copy of the whole game. The
    // copy is blurred small, which looks the same and costs little.
    let inner = even(f64::from(plan.width) / kept_shape);
    let back_width = even(320.0 * shape).max(180);
    format!(
        "{start}split[a][b];\
         [a]{crop},scale={w}:{inner}:flags=bicubic,setsar=1,{finish}[front];\
         [b]scale={back_width}:320:flags=bilinear,crop=180:320,{finish},gblur=sigma=5,\
         colorchannelmixer=rr=0.5:gg=0.5:bb=0.5,format=yuv420p,scale={w}:{h}:flags=bicubic,setsar=1[back];\
         [back][front]overlay=0:(H-h)/2:format=yuv420[v]",
        w = plan.width,
        h = plan.height
    )
}

fn audio_filter(request: &Request, media: &Media) -> Option<String> {
    let (pc, mic) = (request.pc_volume, request.mic_volume);
    match media.audio_tracks {
        0 => None,
        1 => Some(format!("[0:a:0]volume={pc:.3}[a]")),
        // The microphone is in mono: at full volume on both sides. The limiter only acts when the
        // sum of the two would clip.
        _ => Some(format!(
            "[0:a:0]volume={pc:.3},aformat=channel_layouts=stereo[pc];\
             [0:a:1]volume={mic:.3},pan=stereo|c0=c0|c1=c0[mic];\
             [pc][mic]amix=inputs=2:normalize=0:duration=longest,alimiter=limit=0.97:level=0[a]"
        )),
    }
}

/// The arguments that turn `input` into `output`.
pub fn arguments(
    request: &Request,
    media: &Media,
    plan: &Plan,
    encoder: Encoder,
    input: &Path,
    output: &Path,
) -> Result<Vec<String>> {
    let text = |path: &Path| path.to_str().map(str::to_owned);
    let (Some(input), Some(output)) = (text(input), text(output)) else { bail!("path that FFmpeg cannot read") };
    let mut args: Vec<String> = Vec::new();
    let mut add = |list: &[&str]| args.extend(list.iter().map(|arg| (*arg).to_owned()));

    let (start, length) = (seconds(request.start), seconds(request.length()));
    if request.destination == Destination::Moment {
        // A copy can only begin at a key frame: the interface only offers those.
        add(&["-seek_timestamp", "1", "-ss", &start, "-t", &length, "-i", &input]);
        add(&["-map", "0:v:0", "-map", "0:a?", "-c", "copy", "-map_metadata", "0"]);
        if request.stretch && is_narrow(media) {
            add(&["-aspect:v", "16:9"]);
        }
        if media.codec == "hevc" {
            // The name Apple's players expect.
            add(&["-tag:v", "hvc1"]);
        }
    } else {
        add(encoder.decoding());
        add(&["-seek_timestamp", "1", "-ss", &start, "-t", &length, "-i", &input]);
        let video = video_filter(request, media, plan);
        let audio = audio_filter(request, media);
        let filter = [Some(video), audio.clone()].into_iter().flatten().collect::<Vec<_>>().join(";");
        add(&["-filter_complex", &filter, "-map", "[v]"]);
        if audio.is_some() {
            add(&["-map", "[a]", "-c:a", "aac", "-b:a", &format!("{}k", plan.audio_kbps), "-ar", "48000"]);
        }
        add(encoder.arguments());
        let (rate, max) = (plan.video_kbps, plan.video_kbps * 3 / 2);
        add(&["-b:v", &format!("{rate}k"), "-maxrate", &format!("{max}k"), "-bufsize", &format!("{}k", rate * 2)]);
        add(&["-g", &(plan.fps * 2.0).round().to_string(), "-profile:v", "high"]);
        add(&["-color_primaries", "bt709", "-color_trc", "bt709", "-colorspace", "bt709", "-color_range", "tv"]);
        add(&["-map_metadata", "-1"]);
    }
    add(&["-movflags", "+faststart", "-f", "mp4", "-y", &output]);
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(width: u32, height: u32, fps: f64) -> Media {
        Media { duration: 300.0, width, height, fps, audio_tracks: 2, ..Media::default() }
    }

    fn request(destination: Destination, length: f64) -> Request {
        Request {
            clip_id: 1,
            destination,
            start: 300.0 - length,
            end: 300.0,
            pc_volume: 1.0,
            mic_volume: 1.0,
            stretch: true,
            frame: None,
        }
    }

    fn picture(destination: Destination, length: f64, media: &Media) -> (u32, u32, f64) {
        let plan = plan(&request(destination, length), media, 1_100_000_000);
        (plan.width, plan.height, plan.fps)
    }

    #[test]
    fn discord_lowers_the_picture_until_it_fits() {
        let media = clip(2560, 1440, 120.0);
        assert_eq!(picture(Destination::Discord, 10.0, &media), (1920, 1080, 60.0));
        assert_eq!(picture(Destination::Discord, 30.0, &media), (1280, 720, 60.0));
        assert_eq!(picture(Destination::Discord, 90.0, &media), (1280, 720, 30.0));
        assert_eq!(picture(Destination::Discord, 200.0, &media), (854, 480, 30.0));
        assert_eq!(picture(Destination::Discord, 300.0, &media), (640, 360, 30.0));
        for length in [1.0, 30.0, 300.0, 1800.0] {
            assert!(plan(&request(Destination::Discord, length), &media, 0).size < 20_000_000);
        }
    }

    #[test]
    fn a_picture_is_never_enlarged() {
        let media = clip(1280, 720, 30.0);
        assert_eq!(picture(Destination::Discord, 10.0, &media), (1280, 720, 30.0));
        assert_eq!(picture(Destination::YouTube, 10.0, &media), (1280, 720, 30.0));
        assert_eq!(picture(Destination::X, 10.0, &clip(1920, 1080, 82.5)), (1280, 720, 60.0));
    }

    #[test]
    fn narrow_clips_are_stretched_and_wide_ones_never() {
        let narrow = clip(1920, 1200, 60.0);
        assert_eq!(picture(Destination::YouTube, 10.0, &narrow), (2134, 1200, 60.0));
        let own = Request { stretch: false, ..request(Destination::YouTube, 10.0) };
        assert_eq!(plan(&own, &narrow, 0).width, 1920);
        assert_eq!(picture(Destination::YouTube, 10.0, &clip(3440, 1440, 60.0)), (3440, 1440, 60.0));
        assert!(!is_narrow(&clip(1360, 768, 60.0)));
    }

    #[test]
    fn long_selections_are_refused_where_there_is_a_limit() {
        let too_long = |destination, length| plan(&request(destination, length), &clip(1920, 1080, 60.0), 0).too_long;
        assert!(!too_long(Destination::X, 140.0));
        assert!(too_long(Destination::X, 141.0));
        assert!(too_long(Destination::Vertical, 181.0));
        assert!(!too_long(Destination::YouTube, 300.0));
        assert!(plan(&request(Destination::Vertical, 180.0), &clip(1920, 1080, 60.0), 0).size < 300_000_000);
    }

    #[test]
    fn impossible_requests_are_refused() {
        let media = clip(1920, 1080, 60.0);
        let good = request(Destination::Vertical, 10.0);
        assert!(good.check(&media).is_ok());
        assert!(Request { end: 400.0, ..good.clone() }.check(&media).is_err());
        assert!(Request { end: good.start, ..good.clone() }.check(&media).is_err());
        assert!(Request { pc_volume: 2.0, ..good.clone() }.check(&media).is_err());
        assert!(Request { mic_volume: f64::NAN, ..good.clone() }.check(&media).is_err());
        let frame = Some(Frame { x: 0.8, y: 0.0, width: 0.5, height: 1.0 });
        assert!(Request { frame, ..good }.check(&media).is_err());
    }
}
