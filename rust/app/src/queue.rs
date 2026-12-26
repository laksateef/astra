//! The play queue: tracks in the order they will be heard, by position in the library.

use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Default)]
pub struct Queue {
    pub tracks: Vec<u32>,
    pub at: usize,
    pub repeat: Repeat,
    /// The order before shuffling, to go back to.
    unshuffled: Option<Vec<u32>>,
}

/// Fisher-Yates with a small xorshift generator: playback order does not need better.
fn shuffle(tracks: &mut [u32]) {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let mut state = now.map_or(1, |d| d.as_nanos() as u64) | 1;
    for i in (1..tracks.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        tracks.swap(i, (state % (i as u64 + 1)) as usize);
    }
}

impl Queue {
    pub fn current(&self) -> Option<u32> {
        self.tracks.get(self.at).copied()
    }

    pub fn shuffled(&self) -> bool {
        self.unshuffled.is_some()
    }

    /// Replaces the queue and starts at `at`; without it, anywhere when shuffled.
    pub fn set(&mut self, tracks: Vec<u32>, at: Option<usize>) {
        let shuffled = self.unshuffled.take().is_some();
        self.tracks = tracks;
        self.at = at.unwrap_or(0).min(self.tracks.len().saturating_sub(1));
        if shuffled {
            self.unshuffled = Some(self.tracks.clone());
            match at {
                Some(at) if at < self.tracks.len() => self.tracks.swap(0, at),
                _ => shuffle(&mut self.tracks),
            }
            self.at = 0;
            if self.tracks.len() > 1 {
                shuffle(&mut self.tracks[1..]);
            }
        }
    }

    pub fn set_shuffled(&mut self, on: bool) {
        if on == self.shuffled() {
            return;
        }
        if on {
            self.unshuffled = Some(self.tracks.clone());
            let next = (self.at + 1).min(self.tracks.len());
            shuffle(&mut self.tracks[next..]);
        } else if let Some(original) = self.unshuffled.take() {
            let current = self.current();
            self.tracks = original;
            self.at = self.tracks.iter().position(|t| Some(*t) == current).unwrap_or(0);
        }
    }

    pub fn insert_next(&mut self, track: u32) {
        let place = (self.at + 1).min(self.tracks.len());
        self.tracks.insert(place, track);
        if let Some(original) = &mut self.unshuffled {
            original.push(track);
        }
    }

    pub fn push(&mut self, track: u32) {
        self.tracks.push(track);
        if let Some(original) = &mut self.unshuffled {
            original.push(track);
        }
    }

    pub fn move_track(&mut self, from: usize, to: usize) {
        let to = to.min(self.tracks.len().saturating_sub(1));
        if from >= self.tracks.len() || from == to {
            return;
        }
        let track = self.tracks.remove(from);
        self.tracks.insert(to, track);
        self.at = if self.at == from {
            to
        } else {
            self.at - usize::from(from < self.at) + usize::from(to <= self.at - usize::from(from < self.at))
        };
    }

    /// Returns whether the current track was the one removed.
    pub fn remove(&mut self, place: usize) -> bool {
        if place >= self.tracks.len() {
            return false;
        }
        let track = self.tracks.remove(place);
        if let Some(original) = &mut self.unshuffled {
            if let Some(found) = original.iter().position(|t| *t == track) {
                original.remove(found);
            }
        }
        let was_current = place == self.at;
        if place < self.at {
            self.at -= 1;
        }
        self.at = self.at.min(self.tracks.len().saturating_sub(1));
        was_current
    }

    /// What follows when the track ends by itself (`skip` false) or is skipped.
    pub fn following(&self, skip: bool) -> Option<usize> {
        if self.tracks.is_empty() {
            None
        } else if self.repeat == Repeat::One && !skip {
            Some(self.at)
        } else if self.at + 1 < self.tracks.len() {
            Some(self.at + 1)
        } else {
            (self.repeat != Repeat::Off).then_some(0)
        }
    }

    /// Follows the tracks to their new positions after a scan; `moved` lacks deleted ones.
    pub fn remap(&mut self, moved: &HashMap<u32, u32>) {
        let before = self.tracks[..self.at.min(self.tracks.len())].iter().filter(|t| moved.contains_key(t)).count();
        let remap = |tracks: &mut Vec<u32>| *tracks = tracks.iter().filter_map(|t| moved.get(t).copied()).collect();
        remap(&mut self.tracks);
        self.unshuffled.iter_mut().for_each(remap);
        self.at = before.min(self.tracks.len().saturating_sub(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_repeat_mode() {
        let mut queue = Queue::default();
        assert_eq!(queue.following(false), None);
        queue.set(vec![5, 6], Some(1));
        assert_eq!((queue.current(), queue.following(false)), (Some(6), None));
        queue.repeat = Repeat::All;
        assert_eq!(queue.following(false), Some(0));
        queue.repeat = Repeat::One;
        assert_eq!((queue.following(false), queue.following(true)), (Some(1), Some(0)));
    }

    #[test]
    fn shuffling_keeps_the_current_track_and_can_be_undone() {
        let mut queue = Queue::default();
        queue.set((0..50).collect(), Some(20));
        queue.set_shuffled(true);
        assert_eq!(queue.current(), Some(20));
        let mut sorted = queue.tracks.clone();
        sorted.sort();
        assert_eq!(sorted, (0..50).collect::<Vec<_>>());
        queue.set_shuffled(false);
        assert_eq!((queue.at, queue.tracks[21]), (20, 21));
        queue.set_shuffled(true);
        queue.set((0..50).collect(), Some(7));
        assert_eq!((queue.at, queue.current()), (0, Some(7)));
    }

    #[test]
    fn moving_tracks_keeps_the_current_one() {
        for at in 0..5 {
            for from in 0..5 {
                for to in 0..5 {
                    let mut queue = Queue::default();
                    queue.set((0..5).collect(), Some(at));
                    queue.move_track(from, to);
                    assert_eq!((queue.current(), queue.tracks[to]), (Some(at as u32), from as u32), "{at} {from} {to}");
                }
            }
        }
    }

    #[test]
    fn removing_and_remapping_keep_the_place() {
        let mut queue = Queue::default();
        queue.set(vec![1, 2, 3, 4], Some(2));
        assert!(!queue.remove(0));
        assert_eq!(queue.current(), Some(3));
        queue.remap(&HashMap::from([(3, 30), (4, 40)]));
        assert_eq!((queue.tracks.clone(), queue.current()), (vec![30, 40], Some(30)));
        assert!(queue.remove(0));
    }
}
