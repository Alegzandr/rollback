//! Knows what the replay buffer holds, which OBS does not tell.

use std::{collections::VecDeque, time::Duration};

struct Group {
    start_us: i64,
    bytes: u64,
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
}

impl Gauge {
    pub const fn new() -> Self {
        Self { max_us: 0, max_bytes: 0, groups: VecDeque::new(), bytes: 0, last_us: 0, has_picture: false }
    }

    pub fn reset(&mut self, length: Duration, max_bytes: u64) {
        *self = Self { max_us: length.as_micros() as i64, max_bytes, ..Self::new() };
    }

    /// Called for every encoded packet, sound included.
    pub fn add(&mut self, time_us: i64, bytes: u64, key_frame: bool) {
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
            gauge.add(half * 500_000, 500, half % 2 == 0);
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
}
