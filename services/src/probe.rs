//! Reads what Rollback needs from an MP4 file: its length, its picture and its key frames.
//!
//! Only the `moov` box is loaded, so that a clip of several GB opens in a few milliseconds.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use anyhow::{Context, Result, bail, ensure};

/// Larger than any clip needs: a corrupt size must not fill the memory.
const MAX_MOOV: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    /// Seconds.
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// `av1`, `hevc` or `h264`.
    pub codec: String,
    pub hdr: bool,
    pub audio_tracks: usize,
    /// Seconds, in order.
    pub key_frames: Vec<f64>,
}

/// Seconds. Far more than any buffer holds: what is made of a clip grows with the length it announces.
const MAX_DURATION: f64 = 7.0 * 24.0 * 3600.0;

/// Under this difference, a picture counts as 16:9: 1360 x 768 is one in practice.
const TOLERANCE: f64 = 0.02;

impl Media {
    /// Shown stretched to 16:9, unless the user prefers otherwise.
    pub fn is_narrow(&self) -> bool {
        f64::from(self.width) / f64::from(self.height) < 16.0 / 9.0 * (1.0 - TOLERANCE)
    }
}

pub fn probe(path: &Path) -> Result<Media> {
    let mut file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let end = file.metadata()?.len();
    read(&mut file, end).with_context(|| format!("reading {}", path.display()))
}

fn read(file: &mut (impl Read + Seek), end: u64) -> Result<Media> {
    let mut position = 0;
    while position < end {
        let mut header = [0; 16];
        file.seek(SeekFrom::Start(position))?;
        file.read_exact(&mut header[..8])?;
        let mut start = 8;
        let size = match u32::from_be_bytes(header[..4].try_into()?) {
            0 => end - position,
            1 => {
                file.read_exact(&mut header[8..])?;
                start = 16;
                u64::from_be_bytes(header[8..].try_into()?)
            }
            size => size.into(),
        };
        ensure!(size >= start && size <= end - position, "the file is cut");
        if &header[4..8] == b"moov" {
            ensure!(size <= MAX_MOOV, "the description of the video is too large");
            let mut moov = vec![0; (size - start) as usize];
            file.read_exact(&mut moov)?;
            return parse_moov(&moov);
        }
        position += size;
    }
    bail!("not an MP4 file")
}

/// The boxes inside another one: name and content.
fn boxes(mut data: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let size = u32_at(data, 0)? as usize;
        let (start, size) = match size {
            0 => (8, data.len()),
            1 => (16, usize::try_from(u64_at(data, 8)?).ok()?),
            size => (8, size),
        };
        let found = (data.get(4..8)?, data.get(start..size)?);
        data = &data[size..];
        Some(found)
    })
}

fn find<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(data, |data, name| boxes(data).find(|(found, _)| found == *name).map(|(_, content)| content))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

/// The entries of a table of `N` numbers per line, after its version and its count.
fn table<const N: usize>(data: Option<&[u8]>) -> impl Iterator<Item = [u32; N]> {
    let data = data.unwrap_or_default();
    let count = u32_at(data, 4).unwrap_or(0) as usize;
    let rows = data.get(8..).unwrap_or_default().chunks_exact(N * 4).take(count);
    rows.map(|row| std::array::from_fn(|i| u32_at(row, i * 4).unwrap_or(0)))
}

/// Time scale and duration, from an `mvhd` or an `mdhd` box.
fn scale_and_duration(data: &[u8]) -> Option<(f64, f64)> {
    let (scale, duration) = if data.first()? == &1 {
        (u32_at(data, 20)?, u64_at(data, 24)?)
    } else {
        (u32_at(data, 12)?, u32_at(data, 16)?.into())
    };
    (scale > 0).then_some((scale.into(), duration as f64))
}

fn parse_moov(moov: &[u8]) -> Result<Media> {
    let mut media = Media::default();
    let mut has_video = false;
    for (name, track) in boxes(moov) {
        if name != b"trak" {
            continue;
        }
        let kind = find(track, &[b"mdia", b"hdlr"]).and_then(|handler| handler.get(8..12));
        match kind {
            Some(b"soun") => media.audio_tracks += 1,
            Some(b"vide") if !has_video => {
                parse_video(track, &mut media).context("the video track is not readable")?;
                has_video = true;
            }
            _ => {}
        }
    }
    ensure!(has_video, "no video track");
    let (scale, duration) = find(moov, &[b"mvhd"]).and_then(scale_and_duration).context("no duration")?;
    media.duration = duration / scale;
    ensure!(media.duration <= MAX_DURATION, "the announced length is not one of a clip");
    Ok(media)
}

fn parse_video(track: &[u8], media: &mut Media) -> Option<()> {
    let (scale, _) = scale_and_duration(find(track, &[b"mdia", b"mdhd"])?)?;
    let samples = find(track, &[b"mdia", b"minf", b"stbl"])?;

    let (format, entry) = boxes(find(samples, &[b"stsd"])?.get(8..)?).next()?;
    media.codec = match format {
        b"av01" => "av1".into(),
        b"hvc1" | b"hev1" => "hevc".into(),
        b"avc1" | b"avc3" => "h264".into(),
        // Rollback writes no other, and FFmpeg must not open what comes from elsewhere.
        _ => return None,
    };
    media.width = u16::from_be_bytes(entry.get(24..26)?.try_into().ok()?).into();
    media.height = u16::from_be_bytes(entry.get(26..28)?.try_into().ok()?).into();
    // A visual sample entry takes 78 bytes before its own boxes.
    let color = find(entry.get(78..)?, &[b"colr"]);
    // Transfer functions 16 (PQ) and 18 (HLG) are the two HDR ones.
    media.hdr = color.is_some_and(|c| c.starts_with(b"nclx") && matches!(c.get(6..8), Some([0, 16 | 18])));

    // The first pictures may be shifted, which an edit list makes up for.
    let shift = find(track, &[b"edts", b"elst"]).and_then(|edits| {
        let wide = edits.first()? == &1;
        (0..u32_at(edits, 4)? as usize).find_map(|i| {
            let start =
                if wide { u64_at(edits, 16 + i * 20)? as i64 } else { (u32_at(edits, 12 + i * 12)? as i32).into() };
            (start >= 0).then_some(start)
        })
    });
    let shift = shift.unwrap_or(0);

    let mut keys = table::<1>(find(samples, &[b"stss"])).map(|[number]| number).peekable();
    let mut offsets = table::<2>(find(samples, &[b"ctts"]));
    let (mut offset, mut offset_left) = (0i64, 0);
    let (mut sample, mut time) = (1u32, 0i64);
    for [count, delta] in table::<2>(find(samples, &[b"stts"])) {
        for _ in 0..count {
            if offset_left == 0
                && let Some([count, value]) = offsets.next()
            {
                (offset_left, offset) = (count, (value as i32).into());
            }
            offset_left = offset_left.saturating_sub(1);
            if keys.next_if_eq(&sample).is_some() {
                media.key_frames.push(((time + offset - shift) as f64 / scale).max(0.0));
            }
            sample = sample.checked_add(1)?;
            time = time.checked_add(delta.into())?;
        }
    }
    media.fps = if time > 0 { f64::from(sample - 1) * scale / time as f64 } else { 0.0 };
    (media.width > 0 && media.height > 0).then_some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing;

    #[test]
    fn a_clip_is_described() {
        let folder = testing::Folder::new("probe");
        let path = folder.join("clip.mp4");
        testing::make_clip(&path, 4, "320x240", 30);
        let media = probe(&path).unwrap();
        assert!((media.duration - 4.0).abs() < 0.1, "{media:?}");
        assert_eq!((media.width, media.height, media.audio_tracks), (320, 240, 2));
        assert!((media.fps - 30.0).abs() < 0.1);
        assert_eq!((media.codec.as_str(), media.hdr), ("h264", false));
        let expected = [0.0, 1.0, 2.0, 3.0];
        assert_eq!(media.key_frames.len(), 4);
        assert!(media.key_frames.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.001), "{:?}", media.key_frames);
    }

    #[test]
    fn only_old_shapes_are_narrow() {
        let narrow = |width, height| Media { width, height, ..Media::default() }.is_narrow();
        assert!(narrow(1920, 1200) && narrow(1280, 960));
        assert!(!narrow(1920, 1080) && !narrow(1360, 768) && !narrow(3440, 1440));
    }

    #[test]
    fn other_files_are_refused() {
        let read = |data: &[u8]| read(&mut std::io::Cursor::new(data), data.len() as u64);
        assert!(read(b"").is_err());
        assert!(read(b"not a video at all").is_err());
        assert!(read(&[0, 0, 0, 8, b'm', b'o', b'o', b'v']).is_err());
        assert!(read(&[0, 0, 0, 200, b'm', b'o', b'o', b'v', 1, 2]).is_err());
    }

    #[test]
    fn only_what_rollback_writes_is_read() {
        let folder = testing::Folder::new("probe");
        let path = folder.join("clip.mp4");
        testing::make_clip(&path, 1, "320x240", 30);
        let clip = std::fs::read(&path).unwrap();
        let read = |data: &[u8]| read(&mut std::io::Cursor::new(data), data.len() as u64);
        // The last one: the start of the file names the codec too.
        let at = |name: &[u8]| clip.windows(4).rposition(|found| found == name).unwrap();
        assert!(read(&clip).is_ok());

        let mut codec = clip.clone();
        codec[at(b"avc1")..][..4].copy_from_slice(b"M8RG");
        assert!(read(&codec).is_err());

        // Version 0: its duration comes 20 bytes after its name.
        let mut endless = clip.clone();
        endless[at(b"mvhd") + 20..][..4].copy_from_slice(&[0xFF; 4]);
        assert!(read(&endless).is_err());
    }
}
