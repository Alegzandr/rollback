//! Writes a clip from the buffer on the disk, with the program that OBS writes its own with. Both
//! kinds of buffer give the same files.

use std::{
    collections::HashMap,
    io::{BufWriter, Write},
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::{
    spool::{Group, Packet, Waiting},
    system,
};

const PROGRAM: &str = "obs-ffmpeg-mux.exe";

/// What the program is told before the packets.
pub struct Description {
    /// After the path of the clip.
    pub arguments: Vec<String>,
    /// What decoders need first, for the pictures, then for each track of sound.
    pub headers: Vec<Vec<u8>>,
}

pub fn write(path: &Path, description: &Description, groups: &[Group]) -> Result<()> {
    let mut program = Command::new(system::program_dir()?.join(PROGRAM))
        .arg(path)
        .args(&description.arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()
        .with_context(|| format!("starting {PROGRAM}"))?;
    let input = program.stdin.take().context("no way to talk to the program")?;
    // The end of the packets ends the program.
    let sent = send(input, &description.headers, groups);
    let status = program.wait()?;
    sent.with_context(|| format!("giving the clip to {PROGRAM}"))?;
    ensure!(status.success(), "{PROGRAM} failed: {status}");
    Ok(())
}

fn send(output: impl Write, headers: &[Vec<u8>], groups: &[Group]) -> Result<()> {
    let mut output = BufWriter::with_capacity(1024 * 1024, output);
    for (index, header) in headers.iter().enumerate() {
        let track = index.checked_sub(1).map(|track| track as u32);
        let packet = Packet { track, pts: 0, dts: 0, dts_us: 0, timebase: 1, size: header.len(), key_frame: false };
        output.write_all(&announce(&packet))?;
        output.write_all(header)?;
    }
    let mut open: HashMap<usize, Arc<Waiting>> = HashMap::new();
    for Place { group, offset, packet } in arrange(groups.iter().map(|group| &group.packets[..])) {
        if !open.contains_key(&group) {
            // The sound of a group may come after the pictures of the next one, no later.
            open.retain(|other, _| other + 2 > group);
            open.insert(group, groups[group].read()?);
        }
        output.write_all(&announce(&packet))?;
        output.write_all(&open[&group].bytes[offset..offset + packet.size])?;
    }
    output.flush()?;
    Ok(())
}

/// `ffm_packet_info`, in `ffmpeg-mux.h` of OBS.
fn announce(packet: &Packet) -> [u8; 32] {
    let mut info = [0; 32];
    info[..8].copy_from_slice(&packet.pts.to_le_bytes());
    info[8..16].copy_from_slice(&packet.dts.to_le_bytes());
    info[16..20].copy_from_slice(&(packet.size as u32).to_le_bytes());
    info[20..24].copy_from_slice(&packet.track.unwrap_or(0).to_le_bytes());
    info[24..28].copy_from_slice(&i32::from(packet.track.is_some()).to_le_bytes());
    info[28] = packet.key_frame.into();
    info
}

#[derive(Debug, PartialEq, Eq)]
struct Place {
    group: usize,
    /// In the bytes of the group.
    offset: usize,
    packet: Packet,
}

/// As OBS does it: each track starts at zero, and packets follow each other in time.
fn arrange<'a>(groups: impl Iterator<Item = &'a [Packet]>) -> Vec<Place> {
    let mut starts: HashMap<Option<u32>, (i64, i64)> = HashMap::new();
    let mut places = Vec::new();
    for (group, packets) in groups.enumerate() {
        let mut offset = 0;
        for packet in packets {
            let (start, start_us) = *starts.entry(packet.track).or_insert(match packet.track {
                None => (packet.pts, packet.pts * 1_000_000 / packet.timebase),
                Some(_) => (packet.dts, packet.dts_us),
            });
            let moved = Packet {
                pts: packet.pts - start,
                dts: packet.dts - start,
                dts_us: packet.dts_us - start_us,
                ..*packet
            };
            places.push(Place { group, offset, packet: moved });
            offset += packet.size;
        }
    }
    places.sort_by_key(|place| place.packet.dts_us);
    places
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets_are_put_back_in_order() {
        let picture = |dts, key_frame| Packet {
            track: None,
            pts: dts + 2,
            dts,
            dts_us: dts * 20_000,
            timebase: 50,
            size: 10,
            key_frame,
        };
        let sound = |dts: i64| Packet {
            track: Some(1),
            pts: dts,
            dts,
            dts_us: dts * 1000,
            timebase: 1000,
            size: 4,
            key_frame: false,
        };
        let groups =
            [vec![picture(100, true), sound(2010), picture(101, false)], vec![picture(102, true), sound(2011)]];
        let places = arrange(groups.iter().map(|group| &group[..]));
        let found: Vec<_> = places
            .iter()
            .map(|place| (place.group, place.offset, place.packet.track, place.packet.pts, place.packet.dts))
            .collect();
        // The first picture shows at zero, which puts its decoding before.
        let expected = [
            (0, 0, None, 0, -2),
            (0, 14, None, 1, -1),
            (0, 10, Some(1), 0, 0),
            (1, 0, None, 2, 0),
            (1, 10, Some(1), 1, 1),
        ];
        assert_eq!(found, expected);
    }

    #[test]
    fn packets_are_announced_as_obs_does() {
        let packet = Packet { track: Some(1), pts: -1, dts: 2, dts_us: 9, timebase: 1, size: 5, key_frame: true };
        let info = announce(&packet);
        assert_eq!(info[..8], [255; 8]);
        assert_eq!((info[8], info[16], info[20], info[24], info[28]), (2, 5, 1, 1, 1));
        assert_eq!(announce(&Packet { track: None, ..packet })[20..28], [0; 8]);
    }
}
