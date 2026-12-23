//! Turns changed tiles into what an agent asks about: when things moved, where, and what flashed.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const TILE: usize = 16;
/// Something that appears and is gone again within this time is a flicker.
const FLICKER_SECONDS: f64 = 0.12;
/// Quiet this long separates two activities.
pub const SETTLE_SECONDS: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    fn overlaps(self, o: Rect) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    pub fn union(self, o: Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }
}

/// A stretch in which the screen kept changing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Activity {
    pub start: f64,
    pub end: f64,
    pub frames: usize,
    pub area: Rect,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Flicker {
    pub at: f64,
    pub seconds: f64,
    pub area: Rect,
}

pub struct Change {
    pub tile: usize,
    pub before: u64,
    pub after: u64,
}

/// A connected group of tiles that left a state at `at`.
struct Departure {
    at: f64,
    tiles: Vec<(usize, u64)>,
    area: Rect,
    /// The other groups of the same frame.
    beside: Vec<Group>,
}

#[derive(Clone, Copy)]
struct Group {
    tiles: usize,
    area: Rect,
}

impl Group {
    fn like(&self, tiles: usize) -> bool {
        self.tiles * 2 >= tiles && self.tiles <= tiles * 2
    }
}

pub struct Analyzer {
    columns: usize,
    width: usize,
    height: usize,
    current: Vec<u64>,
    group: Vec<bool>,
    recent: VecDeque<Departure>,
    pub activities: Vec<Activity>,
    pub flickers: Vec<Flicker>,
}

impl Analyzer {
    pub fn new(width: usize, height: usize, current: Vec<u64>) -> Self {
        let group = vec![false; current.len()];
        Self {
            columns: width.div_ceil(TILE), width, height, current, group,
            recent: VecDeque::new(), activities: vec![], flickers: vec![],
        }
    }

    pub fn hash(&self, tile: usize) -> u64 {
        self.current[tile]
    }

    pub fn tile_rect(&self, tile: usize) -> Rect {
        let (x, y) = (tile % self.columns * TILE, tile / self.columns * TILE);
        Rect { x, y, w: TILE.min(self.width - x), h: TILE.min(self.height - y) }
    }

    fn bounds(&self, tiles: impl Iterator<Item = usize>) -> Option<Rect> {
        tiles.map(|t| self.tile_rect(t)).reduce(Rect::union)
    }

    pub fn push(&mut self, at: f64, changes: &[Change]) {
        let Some(area) = self.bounds(changes.iter().map(|c| c.tile)) else { return };
        for c in changes {
            self.current[c.tile] = c.after;
        }
        match self.activities.last_mut() {
            Some(a) if at - a.end <= SETTLE_SECONDS => {
                a.end = at;
                a.frames += 1;
                a.area = a.area.union(area);
            }
            _ => self.activities.push(Activity { start: at, end: at, frames: 1, area }),
        }
        let groups = self.groups(changes);
        let shapes: Vec<Group> = groups.iter()
            .map(|g| Group { tiles: g.len(), area: self.bounds(g.iter().map(|t| t.0)).unwrap() }).collect();
        self.find_flickers(at, changes, &shapes);
        for (i, tiles) in groups.into_iter().enumerate() {
            let mut beside = shapes.clone();
            let area = beside.swap_remove(i).area;
            self.recent.push_back(Departure { at, tiles, area, beside });
        }
    }

    /// A flash changes a region and then puts all of it back. Something that moves
    /// also restores tiles behind it, but either not all of them at once, or, when it
    /// jumps further than its own size, something like it shows up elsewhere each time.
    fn find_flickers(&mut self, at: f64, changes: &[Change], shapes: &[Group]) {
        while self.recent.front().is_some_and(|d| at - d.at > FLICKER_SECONDS) {
            self.recent.pop_front();
        }
        for c in changes {
            self.group[c.tile] = true;
        }
        let mut found: Vec<Flicker> = vec![];
        let mut kept = VecDeque::with_capacity(self.recent.len());
        while let Some(d) = self.recent.pop_front() {
            let back = d.tiles.iter().filter(|(t, before)| self.current[*t] == *before).count();
            // Behind something that moves, tiles come back one after another.
            let now = d.tiles.iter().filter(|(t, _)| self.group[*t]).count();
            if now * 10 < d.tiles.len() * 8 || back * 10 < d.tiles.len() * 9 {
                kept.push_back(d);
                continue;
            }
            let area = d.area;
            let elsewhere = |g: &&Group| g.like(d.tiles.len()) && !g.area.overlaps(area);
            // The edge of something that moved and was then removed as a whole.
            let removed = !shapes.iter().any(|g| g.area.overlaps(area) && g.tiles <= d.tiles.len() * 3);
            let moved = removed || d.beside.iter().filter(elsewhere)
                .any(|from| shapes.iter().filter(elsewhere).any(|to| !to.area.overlaps(from.area)));
            if moved {
                continue;
            }
            // Steps of one fade out and back belong to the flash that began first.
            let inside = |f: &Flicker| f.area.union(area) == f.area;
            if !found.iter().any(inside) {
                found.push(Flicker { at: d.at, seconds: at - d.at, area });
            }
        }
        self.recent = kept;
        for c in changes {
            self.group[c.tile] = false;
        }
        self.flickers.extend(found);
    }

    fn groups(&mut self, changes: &[Change]) -> Vec<Vec<(usize, u64)>> {
        for c in changes {
            self.group[c.tile] = true;
        }
        let before: std::collections::HashMap<usize, u64> = changes.iter().map(|c| (c.tile, c.before)).collect();
        let mut out = vec![];
        for c in changes {
            if !std::mem::take(&mut self.group[c.tile]) {
                continue;
            }
            let mut tiles = vec![];
            let mut open = vec![c.tile];
            while let Some(t) = open.pop() {
                tiles.push((t, before[&t]));
                let (col, row) = (t % self.columns, t / self.columns);
                for r in row.saturating_sub(1)..=row + 1 {
                    for q in col.saturating_sub(1)..=(col + 1).min(self.columns - 1) {
                        let n = r * self.columns + q;
                        if self.group.get(n) == Some(&true) {
                            self.group[n] = false;
                            open.push(n);
                        }
                    }
                }
            }
            out.push(tiles);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 10 by 10 tile screen, painted with (tile, value) lists at given times.
    fn play(frames: &[(f64, &[(usize, u64)])]) -> Analyzer {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        for (at, paint) in frames {
            let changes: Vec<Change> = paint.iter().filter(|(t, v)| a.hash(*t) != *v)
                .map(|&(tile, after)| Change { tile, before: a.hash(tile), after }).collect();
            a.push(*at, &changes);
        }
        a
    }

    #[test]
    fn a_flash_is_a_flicker() {
        let a = play(&[(1.0, &[(5, 9), (6, 9)]), (1.016, &[(5, 0), (6, 0)])]);
        assert_eq!(a.flickers.len(), 1);
        assert_eq!(a.flickers[0].area, Rect { x: 80, y: 0, w: 32, h: 16 });
    }

    #[test]
    fn a_flash_during_other_activity_is_found() {
        let a = play(&[(1.0, &[(5, 9), (80, 1)]), (1.016, &[(5, 0), (80, 2)])]);
        assert_eq!(a.flickers.len(), 1);
    }

    #[test]
    fn a_fade_out_and_back_is_one_flicker() {
        let a = play(&[(1.0, &[(5, 1)]), (1.016, &[(5, 2)]), (1.032, &[(5, 1)]), (1.048, &[(5, 0)])]);
        assert_eq!(a.flickers.iter().filter(|f| f.at == 1.0).count(), 1);
    }

    #[test]
    fn a_blink_that_stays_is_not_a_flicker() {
        let a = play(&[(1.0, &[(5, 9)]), (1.5, &[(5, 0)]), (2.0, &[(5, 9)])]);
        assert!(a.flickers.is_empty());
        assert_eq!(a.activities.len(), 3);
    }

    #[test]
    fn a_flash_beside_a_spinner_is_found() {
        let a = play(&[(1.0, &[(5, 9), (80, 1)]), (1.016, &[(80, 2)]), (1.032, &[(5, 0), (80, 3)])]);
        assert_eq!(a.flickers.len(), 1);
    }

    #[test]
    fn a_shape_that_jumps_is_not_a_flicker() {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        a.push(0.5, &[Change { tile: 0, before: 0, after: 9 }]);
        for i in 1..5 {
            let at = 1.0 + i as f64 * 0.016;
            a.push(at, &[Change { tile: i * 2 - 2, before: 9, after: 0 }, Change { tile: i * 2, before: 0, after: 9 }]);
        }
        assert!(a.flickers.is_empty(), "{:?}", a.flickers);
    }

    #[test]
    fn a_moving_shape_is_not_a_flicker() {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        a.push(0.5, &[Change { tile: 0, before: 0, after: 9 }]);
        for i in 1..9 {
            let at = 1.0 + i as f64 * 0.016;
            a.push(at, &[Change { tile: i - 1, before: 9, after: 0 }, Change { tile: i, before: 0, after: 9 }]);
        }
        assert!(a.flickers.is_empty(), "{:?}", a.flickers);
    }
}
