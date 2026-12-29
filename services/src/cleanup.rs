//! Decides which clips leave when the space runs out. Only decides: nothing is deleted here.

use serde::Serialize;

use crate::db::Clip;

pub const GB: u64 = 1024 * 1024 * 1024;

/// Always left on the disk.
pub const RESERVE: u64 = 5 * GB;

/// Below, the gallery suggests to empty the recycle bin.
pub const LOW_SPACE: u64 = 20 * GB;

/// The limit when the user never chose one: 10% of the disk, between 25 and 200 GB, less when it
/// would not leave 20 GB free. Never below the space already used.
pub fn default_limit(disk: u64, free: u64, used: u64) -> u64 {
    let limit = (disk / 10).clamp(25 * GB, 200 * GB);
    // The clips already there are part of what the limit covers.
    let possible = (free + used).saturating_sub(LOW_SPACE);
    // Whole GB: this is a number that people read.
    (limit.min(possible).max(used).div_ceil(GB) * GB).max(GB)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub used: u64,
    pub favorites: u64,
    pub limit: u64,
}

impl Usage {
    /// Clips that cannot be reached must be left out by the caller.
    pub fn of<'a>(clips: impl IntoIterator<Item = &'a Clip>, limit: u64) -> Self {
        clips.into_iter().fold(Self { limit, ..Self::default() }, |usage, clip| Self {
            used: usage.used + clip.size,
            favorites: usage.favorites + if clip.favorite { clip.size } else { 0 },
            limit,
        })
    }

    /// Favorites leave no room to the others: cleaning would remove each clip as soon as saved.
    pub fn is_paused(&self) -> bool {
        self.favorites > self.limit / 10 * 9
    }

    pub fn excess(&self) -> u64 {
        self.used.saturating_sub(self.limit)
    }
}

/// The clips to remove, first to leave first. `clips` go from the most recent to the oldest.
///
/// `budget`: how much may leave, so that clips saved during a pause do not vanish all at once.
/// One clip always leaves when needed, whatever its size. `None`: all the excess.
pub fn choose(clips: &[Clip], limit: u64, budget: Option<u64>) -> Vec<&Clip> {
    let usage = Usage::of(clips, limit);
    if usage.is_paused() || usage.excess() == 0 {
        return Vec::new();
    }
    // The most recent ones are left alone, otherwise a clip could leave as soon as it is saved.
    let mut recent = 0;
    let mut candidates: Vec<_> = clips
        .iter()
        .filter(|clip| !clip.favorite)
        .enumerate()
        .filter(|(index, clip)| {
            recent += clip.size;
            *index > 0 && recent > limit / 10
        })
        .map(|(_, clip)| clip)
        .collect();
    candidates.sort_by_key(|clip| (clip.edited, clip.taken_at, clip.id));

    let mut freed = 0;
    let mut chosen = Vec::new();
    for clip in candidates {
        let over_budget = budget.is_some_and(|budget| freed + clip.size > budget);
        if freed >= usage.excess() || (over_budget && !chosen.is_empty()) {
            break;
        }
        freed += clip.size;
        chosen.push(clip);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::probe::Media;

    /// `kind`: "" for a plain clip, "e" for an edited one, "f" for a favorite.
    fn clips(list: &[(u64, &str)]) -> Vec<Clip> {
        let count = list.len() as i64;
        let make = |(index, (size, kind)): (usize, &(u64, &str))| Clip {
            id: count - index as i64,
            app: String::new(),
            taken_at: count - index as i64,
            media: Media::default(),
            favorite: *kind == "f",
            folder: PathBuf::new(),
            name: String::new(),
            adjusted: false,
            edited: *kind == "e",
            size: *size,
            own_size: *size,
        };
        list.iter().enumerate().map(make).collect()
    }

    fn ids(clips: &[Clip], limit: u64, budget: Option<u64>) -> Vec<i64> {
        choose(clips, limit, budget).iter().map(|clip| clip.id).collect()
    }

    #[test]
    fn nothing_leaves_under_the_limit() {
        assert!(ids(&clips(&[(50, ""), (50, "")]), 100, None).is_empty());
    }

    #[test]
    fn plain_clips_leave_first_then_edited_ones() {
        // From the most recent, 5, to the oldest, 1.
        let clips = clips(&[(10, ""), (30, ""), (30, "e"), (30, "f"), (30, "")]);
        assert_eq!(ids(&clips, 100, None), [1]);
        assert_eq!(ids(&clips, 80, None), [1, 4]);
        assert_eq!(ids(&clips, 60, None), [1, 4, 3]);
    }

    #[test]
    fn recent_clips_and_favorites_stay() {
        let clips = clips(&[(5, ""), (5, ""), (5, ""), (80, "f"), (20, "e")]);
        // The first two make 10% of the limit. The edited clip is the only other one left.
        assert_eq!(ids(&clips, 100, None), [3, 1]);
        // The last clip stays, even when it is larger than that.
        assert_eq!(ids(&self::clips(&[(60, ""), (60, "f")]), 100, None), [0; 0]);
    }

    #[test]
    fn favorites_pause_the_cleanup() {
        let full = clips(&[(10, ""), (10, ""), (10, ""), (91, "f")]);
        assert!(Usage::of(&full, 100).is_paused());
        assert!(ids(&full, 100, None).is_empty());
        let better = clips(&[(10, ""), (10, ""), (10, ""), (90, "f")]);
        assert_eq!(ids(&better, 100, None), [2, 3]);
    }

    #[test]
    fn the_excess_shrinks_little_by_little() {
        let clips = clips(&[(10, ""), (10, ""), (10, ""), (10, ""), (50, ""), (10, "f")]);
        // One clip leaves even when it is over the budget.
        assert_eq!(ids(&clips, 40, Some(20)), [2]);
        let small = self::clips(&[(10, ""), (10, ""), (10, ""), (10, ""), (10, ""), (10, "f")]);
        assert_eq!(ids(&small, 20, Some(20)), [2, 3]);
    }

    #[test]
    fn the_default_limit_suits_the_disk() {
        let limit = |disk, free, used| default_limit(disk * GB, free * GB, used * GB) / GB;
        assert_eq!(limit(1000, 800, 0), 100);
        assert_eq!(limit(120, 100, 0), 25);
        assert_eq!(limit(8000, 5000, 0), 200);
        assert_eq!(limit(1000, 50, 0), 30);
        assert_eq!(limit(1000, 800, 150), 150);
        assert_eq!(limit(1000, 10, 0), 1);
    }
}
