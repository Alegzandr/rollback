//! Knows what the replay buffer holds, which OBS does not tell.

use std::{collections::VecDeque, time::Duration};

/// A picture that takes less than this share of a whole one says that next to nothing moves.
const STILL_SHARE: u64 = 16;
/// Or than this many bytes, when the whole picture is nearly empty.
const STILL_BYTES: u64 = 1000;

struct Group {
    start_us: i64,
    bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packet {
    Sound,
    /// A whole picture, which needs no other.
    KeyFrame,
    /// What changed since the pictures before.
    Change,
}

/// Follows OBS's own rules: the buffer drops its oldest pictures by whole groups, each starting
/// with a key frame, once it is too long or too big, but always keeps two groups.
pub struct Gauge {
    max_us: i64,
    max_bytes: u64,
    groups: VecDeque<Group>,
    bytes: u64,
    last_us: i64,
    has_picture: bool,
    key_bytes: u64,
    /// The last picture where something moved.
    moved_us: Option<i64>,
}

impl Gauge {
    pub const fn new() -> Self {
        Self {
            max_us: 0,
            max_bytes: 0,
            groups: VecDeque::new(),
            bytes: 0,
            last_us: 0,
            has_picture: false,
            key_bytes: 0,
            moved_us: None,
        }
    }

    pub fn reset(&mut self, length: Duration, max_bytes: u64) {
        *self = Self { max_us: length.as_micros() as i64, max_bytes, ..Self::new() };
    }

    /// Called for every encoded packet, sound included.
    pub fn add(&mut self, time_us: i64, bytes: u64, packet: Packet) {
        let key_frame = packet == Packet::KeyFrame;
        if key_frame {
            self.key_bytes = bytes;
        } else if packet == Packet::Change && bytes > STILL_BYTES.max(self.key_bytes / STILL_SHARE) {
            self.moved_us = Some(time_us);
        }
        while self.groups.len() > 2
            && (self.bytes + bytes > self.max_bytes || time_us - self.groups[0].start_us > self.max_us)
        {
            self.bytes -= self.groups.pop_front().map_or(0, |group| group.bytes);
        }
        match self.groups.back_mut() {
            Some(group) if !key_frame => group.bytes += bytes,
            _ => self.groups.push_back(Group { start_us: time_us, bytes }),
        }
        self.bytes += bytes;
        self.last_us = time_us;
        self.has_picture |= key_frame;
    }

    /// Whether the encoder gave anything.
    pub fn has_picture(&self) -> bool {
        self.has_picture
    }

    /// For how long the encoder has seen nothing move, which costs nothing to know. A guess: slow or
    /// small movements do not count.
    pub fn still_for(&self) -> Duration {
        // Before the first move, since the start.
        let since = self.moved_us.unwrap_or_else(|| self.last_us - self.length().as_micros() as i64);
        Duration::from_micros((self.last_us - since).max(0) as u64)
    }

    pub fn groups(&self) -> usize {
        self.groups.len()
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn length(&self) -> Duration {
        let start = self.groups.front().map_or(self.last_us, |group| group.start_us);
        Duration::from_micros((self.last_us - start).max(0) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two packets of 500 bytes per second, with a key frame every second.
    fn fill(length: u64, max_bytes: u64, seconds: i64) -> Gauge {
        let mut gauge = Gauge::new();
        gauge.reset(Duration::from_secs(length), max_bytes);
        for half in 0..seconds * 2 {
            gauge.add(half * 500_000, 500, if half % 2 == 0 { Packet::KeyFrame } else { Packet::Change });
        }
        gauge
    }

    #[test]
    fn a_young_buffer_holds_everything() {
        let gauge = fill(30, 1_000_000, 10);
        assert_eq!((gauge.bytes(), gauge.length()), (10_000, Duration::from_millis(9_500)));
    }

    #[test]
    fn the_oldest_seconds_go_first() {
        let gauge = fill(30, 1_000_000, 100);
        assert_eq!((gauge.bytes(), gauge.length()), (30_000, Duration::from_millis(29_500)));
    }

    #[test]
    fn memory_wins_over_length() {
        let gauge = fill(30, 5_000, 100);
        assert_eq!((gauge.bytes(), gauge.length()), (5_000, Duration::from_millis(4_500)));
    }

    #[test]
    fn a_picture_that_stops_moving_is_noticed() {
        let mut gauge = Gauge::new();
        gauge.reset(Duration::from_secs(300), 1_000_000_000);
        let mut add = |from: i64, to: i64, change: u64| {
            for tenth in from * 10..to * 10 {
                let time = tenth * 100_000;
                match tenth % 10 {
                    0 => gauge.add(time, 200_000, Packet::KeyFrame),
                    _ => gauge.add(time, change, Packet::Change),
                }
                // As heavy as it may be, it is not a picture.
                gauge.add(time, 50_000, Packet::Sound);
            }
            gauge.still_for()
        };
        assert_eq!(add(0, 10, 30_000), Duration::ZERO);
        assert_eq!(add(10, 20, 300), Duration::from_secs(10));
        assert_eq!(add(20, 21, 30_000), Duration::ZERO);
    }
}
