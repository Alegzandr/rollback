//! Notices a black or frozen picture. OBS's own counters cannot: when Windows stops sending
//! images, OBS keeps rendering the last one, on time.

/// Points compared on each frame, spread over the whole picture.
const COLUMNS: usize = 128;
const ROWS: usize = 72;

/// Two pictures differ when this share of their points do, by more than a cursor, a clock or an
/// animated icon could explain.
const OTHER_SHARE: usize = 4;
/// Out of 255.
const OTHER_POINT: u8 = 8;

/// Black is 16 in video range.
const BLACK: u8 = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub frames: u32,
    /// Frames that differ from the one before.
    pub changed: u32,
    pub black: u32,
}

impl Picture {
    /// What looks wrong, if anything. A still screen is indistinguishable from a frozen capture.
    pub fn problem(&self) -> Option<&'static str> {
        if self.frames == 0 {
            Some("no frame received")
        } else if self.black * 2 > self.frames {
            Some("black picture")
        } else if self.changed * 20 < self.frames {
            Some("frozen picture, unless nothing moved on screen")
        } else {
            None
        }
    }
}

#[derive(Default)]
pub struct Watcher {
    last: Vec<u8>,
    current: Vec<u8>,
    picture: Picture,
}

impl Watcher {
    pub const fn new() -> Self {
        Self { last: Vec::new(), current: Vec::new(), picture: Picture { frames: 0, changed: 0, black: 0 } }
    }

    /// `luma` holds `height` rows of `stride` bytes, of which the first `width` points are visible.
    /// With `wide`, a point takes two bytes, the second of which matters most.
    pub fn see(&mut self, luma: &[u8], stride: usize, width: usize, height: usize, wide: bool) {
        self.current.clear();
        let point = |x: usize| if wide { 2 * x + 1 } else { x };
        for row in 0..ROWS {
            let start = row * height / ROWS * stride;
            self.current.extend((0..COLUMNS).map(|column| luma[start + point(column * width / COLUMNS)]));
        }
        self.picture.frames += 1;
        self.picture.black += u32::from(self.current.iter().all(|&y| y <= BLACK));
        self.picture.changed += u32::from(!self.last.is_empty() && self.last != self.current);
        std::mem::swap(&mut self.last, &mut self.current);
    }

    /// Returns what was seen and starts over.
    pub fn take(&mut self) -> Picture {
        self.take_last().0
    }

    /// The same, with the points of the last picture.
    pub fn take_last(&mut self) -> (Picture, Vec<u8>) {
        let Self { last, picture, .. } = std::mem::take(self);
        (picture, last)
    }
}

/// Whether the points of two pictures come from different scenes.
pub fn is_other(one: &[u8], two: &[u8]) -> bool {
    let moved = one.iter().zip(two).filter(|(a, b)| a.abs_diff(**b) > OTHER_POINT).count();
    moved * OTHER_SHARE > one.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 256;
    const HEIGHT: usize = 144;
    const STRIDE: usize = 320;

    fn watch(frames: impl Iterator<Item = u8>) -> Picture {
        let mut watcher = Watcher::new();
        for luma in frames {
            watcher.see(&vec![luma; STRIDE * HEIGHT], STRIDE, WIDTH, HEIGHT, false);
        }
        watcher.take()
    }

    #[test]
    fn moving_picture_is_fine() {
        let picture = watch((0..60).map(|i| 100 + i));
        assert_eq!(picture, Picture { frames: 60, changed: 59, black: 0 });
        assert_eq!(picture.problem(), None);
    }

    #[test]
    fn black_and_frozen_pictures_are_reported() {
        assert_eq!(watch((0..60).map(|_| 16)).problem(), Some("black picture"));
        assert!(watch((0..60).map(|_| 100)).problem().unwrap().starts_with("frozen"));
        assert_eq!(watch(std::iter::empty()).problem(), Some("no frame received"));
    }
}
