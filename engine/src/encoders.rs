//! The video encoders Rollback knows, and the order in which it tries them.

use std::{fmt, str::FromStr};

/// From the smallest clips to the largest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Av1,
    Hevc,
    H264,
}

impl Codec {
    /// The name players and FFmpeg use.
    pub fn name(self) -> &'static str {
        match self {
            Self::Av1 => "AV1",
            Self::Hevc => "HEVC",
            Self::H264 => "H.264",
        }
    }

    /// HDR needs 10 bits per color. In H.264, few GPUs and players can.
    pub fn suits_hdr(self) -> bool {
        self != Self::H264
    }

    /// The constant quality of clips, on the scale of the codec, where a higher number is lighter. Measured
    /// on real games: the lightest that keeps 98 out of 100 (VMAF). `engine/README.md` has the figures.
    pub const fn quality(self) -> i64 {
        match self {
            Self::Av1 => 28,
            Self::Hevc | Self::H264 => 25,
        }
    }

    /// Four letters read by players from the MP4, when FFmpeg's own choice does not suit them all:
    /// Apple's only open HEVC under this one.
    pub fn mp4_tag(self) -> Option<[u8; 4]> {
        (self == Self::Hevc).then_some(*b"hvc1")
    }
}

impl fmt::Display for Codec {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Codec {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        match text {
            "av1" => Ok(Self::Av1),
            "hevc" => Ok(Self::Hevc),
            "h264" => Ok(Self::H264),
            _ => Err(format!("unknown codec: {text}, expected av1, hevc or h264")),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    Nvidia,
    Amd,
    Intel,
    /// Encodes on the CPU, which slows games down.
    Cpu,
}

/// An OBS 32.1.0 encoder and its constant quality settings.
#[derive(Debug, PartialEq, Eq)]
pub struct Encoder {
    pub id: &'static str,
    pub codec: Codec,
    pub maker: Maker,
    pub rate_control: &'static str,
    pub quality_key: &'static str,
    /// Where the encoder takes a limit, in kbit/s, next to its quality.
    pub limit_key: Option<&'static str>,
    pub preset: Option<&'static str>,
}

const fn gpu(id: &'static str, codec: Codec, maker: Maker) -> Encoder {
    Encoder { id, codec, maker, rate_control: "CQP", quality_key: "cqp", limit_key: None, preset: None }
}

/// With the same quality for every block, an NVIDIA encoder cannot use what makes it good: moving bits to
/// where the eye looks. This mode aims at a quality too, but leaves it free to do so.
const fn nvidia(id: &'static str, codec: Codec) -> Encoder {
    Encoder {
        rate_control: "CQVBR",
        quality_key: "target_quality",
        limit_key: Some("max_bitrate"),
        ..gpu(id, codec, Maker::Nvidia)
    }
}

/// The most that clips may weigh, in kbit/s: 100 Mbit/s in 1080p at 60 frames per second, which only
/// the busiest scenes reach. The highest value is the most that AV1 allows in its main tier.
pub fn max_kbps(width: u32, height: u32, fps: f64) -> i64 {
    let ratio = f64::from(width) * f64::from(height) * fps / (1920.0 * 1080.0 * 60.0);
    (100_000.0 * ratio).clamp(10_000.0, 160_000.0) as i64
}

static GPU_ENCODERS: [Encoder; 9] = [
    nvidia("obs_nvenc_av1_tex", Codec::Av1),
    nvidia("obs_nvenc_hevc_tex", Codec::Hevc),
    nvidia("obs_nvenc_h264_tex", Codec::H264),
    gpu("av1_texture_amf", Codec::Av1, Maker::Amd),
    gpu("h265_texture_amf", Codec::Hevc, Maker::Amd),
    gpu("h264_texture_amf", Codec::H264, Maker::Amd),
    gpu("obs_qsv11_av1", Codec::Av1, Maker::Intel),
    gpu("obs_qsv11_hevc", Codec::Hevc, Maker::Intel),
    gpu("obs_qsv11_v2", Codec::H264, Maker::Intel),
];

/// The last resort, light enough for a game to run next to it.
static X264: Encoder = Encoder {
    id: "obs_x264",
    codec: Codec::H264,
    maker: Maker::Cpu,
    rate_control: "CRF",
    quality_key: "crf",
    limit_key: None,
    preset: Some("veryfast"),
};

/// Far too heavy for real use. It lets a machine without a GPU test AV1 clips.
static SVT_AV1: Encoder = gpu("ffmpeg_svt_av1", Codec::Av1, Maker::Cpu);

/// Every encoder worth trying, best first: those of the GPU that drives the screen, which read
/// the picture without copying it, then those of another GPU, then the CPU.
pub fn candidates(gpu_name: &str, forced: Option<Codec>) -> Vec<&'static Encoder> {
    let maker = maker_of(gpu_name);
    let (own, others): (Vec<_>, Vec<_>) = GPU_ENCODERS.iter().partition(|encoder| Some(encoder.maker) == maker);
    let mut all: Vec<_> = own.into_iter().chain(others).chain([&X264]).collect();
    if let Some(codec) = forced {
        all.push(&SVT_AV1);
        all.retain(|encoder| encoder.codec == codec);
    }
    all
}

fn maker_of(gpu_name: &str) -> Option<Maker> {
    let name = gpu_name.to_ascii_uppercase();
    let is = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if is(&["NVIDIA", "GEFORCE"]) {
        Some(Maker::Nvidia)
    } else if is(&["AMD", "RADEON"]) {
        Some(Maker::Amd)
    } else if is(&["INTEL"]) {
        Some(Maker::Intel)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(gpu_name: &str, forced: Option<Codec>) -> Vec<&'static str> {
        candidates(gpu_name, forced).iter().map(|encoder| encoder.id).collect()
    }

    #[test]
    fn the_gpu_of_the_screen_comes_first_and_the_cpu_last() {
        let order = ids("AMD Radeon RX 7800 XT", None);
        assert_eq!(order[..3], ["av1_texture_amf", "h265_texture_amf", "h264_texture_amf"]);
        assert_eq!((order.len(), order[9]), (10, "obs_x264"));
        assert_eq!(ids("Intel(R) Arc(TM) A770 Graphics", None)[0], "obs_qsv11_av1");
        assert_eq!(ids("NVIDIA GeForce RTX 4080 SUPER", None)[0], "obs_nvenc_av1_tex");
    }

    #[test]
    fn the_limit_follows_the_picture() {
        assert_eq!(max_kbps(1920, 1080, 60.0), 100_000);
        assert_eq!(max_kbps(1280, 720, 30.0), 22_222);
        assert_eq!(max_kbps(3840, 2160, 120.0), 160_000);
    }

    #[test]
    fn a_test_can_force_the_codec() {
        assert_eq!(ids("Microsoft Basic Render Driver", Some(Codec::Av1)).last(), Some(&"ffmpeg_svt_av1"));
        assert_eq!(ids("", Some(Codec::H264)).last(), Some(&"obs_x264"));
        assert_eq!(ids("NVIDIA", Some(Codec::Hevc))[0], "obs_nvenc_hevc_tex");
    }
}
