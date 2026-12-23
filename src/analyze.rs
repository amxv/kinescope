//! Turns changed tiles into what an agent asks about: when things moved, where, and what flashed.
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const TILE: usize = 16;
/// Something that appears and is gone again within this time is a flicker.
const FLICKER_SECONDS: f64 = 0.15;
/// How many past states of a tile are remembered. More than a tile can have within
/// `FLICKER_SECONDS` at 120 frames per second, or the start of an event is forgotten.
const PAST: usize = 20;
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
        Rect {
            x,
            y,
            w: (self.x + self.w).max(o.x + o.w) - x,
            h: (self.y + self.h).max(o.y + o.h) - y,
        }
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
    /// The average difference of its bytes, from 0 to 255.
    pub amount: f32,
}

/// A state that a tile left.
#[derive(Clone, Copy)]
struct Left {
    hash: u64,
    at: f64,
    frame: u32,
    amount: f32,
}

/// How a tile that changed relates to its own past.
#[derive(Clone, Copy, PartialEq)]
enum Return {
    /// It shows something new.
    New,
    /// It is back to what it left at this time, in this frame.
    Quick(f64, u32),
    /// It is back to what it left longer ago.
    Late,
}

/// A flicker unless its neighbours in time show that something moved.
struct Candidate {
    flicker: Flicker,
    end: f64,
    /// How different the screen looked meanwhile.
    strength: f32,
}

pub struct Analyzer {
    columns: usize,
    width: usize,
    height: usize,
    current: Vec<u64>,
    past: Vec<VecDeque<Left>>,
    frame: u32,
    /// The tiles of the newest frame. Empty between frames.
    changed: Vec<Option<Return>>,
    candidates: Vec<Candidate>,
    activities: Vec<Activity>,
}

/// What happened in a recording.
pub struct Findings {
    pub activities: Vec<Activity>,
    pub flickers: Vec<Flicker>,
    /// Small flickers left out because they belong to a constant animation.
    pub animated: usize,
}

impl Analyzer {
    pub fn new(width: usize, height: usize, current: Vec<u64>) -> Self {
        let tiles = current.len();
        Self {
            columns: width.div_ceil(TILE),
            width,
            height,
            current,
            past: vec![VecDeque::new(); tiles],
            frame: 0,
            changed: vec![None; tiles],
            candidates: vec![],
            activities: vec![],
        }
    }

    pub fn hash(&self, tile: usize) -> u64 {
        self.current[tile]
    }

    pub fn tile_rect(&self, tile: usize) -> Rect {
        let (x, y) = (tile % self.columns * TILE, tile / self.columns * TILE);
        Rect {
            x,
            y,
            w: TILE.min(self.width - x),
            h: TILE.min(self.height - y),
        }
    }

    fn bounds(&self, tiles: impl Iterator<Item = usize>) -> Option<Rect> {
        tiles.map(|t| self.tile_rect(t)).reduce(Rect::union)
    }

    pub fn push(&mut self, at: f64, changes: &[Change]) {
        let Some(area) = self.bounds(changes.iter().map(|c| c.tile)) else {
            return;
        };
        match self.activities.last_mut() {
            Some(a) if at - a.end <= SETTLE_SECONDS => {
                a.end = at;
                a.frames += 1;
                a.area = a.area.union(area);
            }
            _ => self.activities.push(Activity {
                start: at,
                end: at,
                frames: 1,
                area,
            }),
        }
        self.frame += 1;
        for c in changes {
            self.current[c.tile] = c.after;
            let past = &mut self.past[c.tile];
            self.changed[c.tile] = Some(
                match past
                    .iter()
                    .rev()
                    .find(|l| l.hash == c.after && at - l.at <= FLICKER_SECONDS)
                {
                    Some(l) => Return::Quick(l.at, l.frame),
                    None if past.iter().any(|l| l.hash == c.after) => Return::Late,
                    None => Return::New,
                },
            );
            if past.len() == PAST {
                past.pop_front();
            }
            past.push_back(Left {
                hash: c.before,
                at,
                frame: self.frame,
                amount: c.amount,
            });
        }
        let mut seen = std::collections::HashSet::new();
        for c in changes {
            if matches!(self.changed[c.tile], Some(Return::Quick(..))) && !seen.contains(&c.tile) {
                let group = self.group(c.tile);
                seen.extend(group.iter().copied());
                self.judge(at, &group);
            }
        }
        for c in changes {
            self.changed[c.tile] = None;
        }
    }

    fn neighbours(&self, tile: usize) -> impl Iterator<Item = usize> + use<> {
        let (columns, rows) = (self.columns, self.current.len() / self.columns);
        let (col, row) = (tile % columns, tile / columns);
        (row.saturating_sub(1)..(row + 2).min(rows))
            .flat_map(move |r| {
                (col.saturating_sub(1)..(col + 2).min(columns)).map(move |c| r * columns + c)
            })
            .filter(move |&n| n != tile)
    }

    /// The tiles around this one that came back quickly and had left together.
    fn group(&self, tile: usize) -> Vec<usize> {
        let left = |t: usize| match self.changed[t] {
            Some(Return::Quick(_, frame)) => Some(frame),
            _ => None,
        };
        let start = left(tile).unwrap_or_default();
        let mut found = std::collections::HashSet::from([tile]);
        let mut open = vec![tile];
        while let Some(t) = open.pop() {
            for n in self.neighbours(t) {
                if left(n).is_some_and(|f| f.abs_diff(start) <= 1) && found.insert(n) {
                    open.push(n);
                }
            }
        }
        found.into_iter().collect()
    }

    /// The tiles of a wider area, without those inside.
    fn vicinity(&self, area: Rect, inside: &std::collections::HashSet<usize>) -> Vec<usize> {
        let (columns, rows) = (self.columns, self.current.len() / self.columns);
        let (x0, x1) = (area.x / TILE, (area.x + area.w).div_ceil(TILE));
        let (y0, y1) = (area.y / TILE, (area.y + area.h).div_ceil(TILE));
        (y0.saturating_sub(4)..(y1 + 4).min(rows))
            .flat_map(|r| {
                (x0.saturating_sub(4)..(x1 + 4).min(columns)).map(move |c| r * columns + c)
            })
            .filter(|t| !inside.contains(t))
            .collect()
    }

    /// Decides whether tiles that came back together flashed.
    fn judge(&mut self, at: f64, group: &[usize]) {
        let left = group.iter().filter_map(|&t| match self.changed[t] {
            Some(Return::Quick(at, frame)) => Some((frame, at)),
            _ => None,
        });
        let (first, last) = left.fold(((u32::MAX, 0.0), 0), |(first, last), l| {
            (if l.0 < first.0 { l } else { first }, last.max(l.0))
        });
        let inside: std::collections::HashSet<usize> = group.iter().copied().collect();
        let around: std::collections::HashSet<usize> = group
            .iter()
            .flat_map(|&t| self.neighbours(t))
            .filter(|n| !inside.contains(n))
            .collect();
        // The edge of something larger that moved here and is now gone as a whole.
        let also_back =
            |t: &&usize| matches!(self.changed[**t], Some(Return::Late | Return::Quick(..)));
        if around.iter().filter(also_back).count() * 2 > group.len() {
            return;
        }
        // Where things scroll, tiles return to blank all the time, and much around them changes too.
        let area = self.bounds(group.iter().copied()).unwrap();
        let vicinity = self.vicinity(area, &inside);
        let moving = |frames: std::ops::RangeInclusive<u32>| {
            let changed = vicinity
                .iter()
                .filter(|&&t| self.past[t].iter().any(|l| frames.contains(&l.frame)))
                .count();
            changed * 5 > vicinity.len()
        };
        if moving(first.0..=last) && moving(self.frame..=self.frame) {
            return;
        }
        let peak = |t: usize| {
            self.past[t]
                .iter()
                .filter(|l| l.frame >= first.0)
                .map(|l| l.amount)
                .fold(0.0, f32::max)
        };
        let strength = group.iter().map(|&t| peak(t)).sum::<f32>() / group.len() as f32;
        self.candidates.push(Candidate {
            flicker: Flicker {
                at: first.1,
                seconds: at - first.1,
                area,
            },
            end: at,
            strength,
        });
    }

    pub fn finish(self) -> Findings {
        let list = self.candidates;
        // Something that jumps along flashes at every place it visits. Three or more such places are a path.
        let same_size = |a: Rect, b: Rect| a.w.abs_diff(b.w) <= TILE && a.h.abs_diff(b.h) <= TILE;
        let near = |a: Rect, b: Rect| {
            let reach = 3 * a.w.max(a.h) + TILE;
            Rect {
                x: a.x.saturating_sub(reach),
                y: a.y.saturating_sub(reach),
                w: a.w + 2 * reach,
                h: a.h + 2 * reach,
            }
            .overlaps(b)
        };
        let within = |c: &Candidate, seconds: f64| {
            let from = list.partition_point(|o| o.end < c.end - seconds);
            let to = list.partition_point(|o| o.end <= c.end + seconds);
            &list[from..to]
        };
        let on_a_path = |c: &Candidate| {
            within(c, 0.1)
                .iter()
                .filter(|o| {
                    let (a, b) = (c.flicker.area, o.flicker.area);
                    o.end != c.end && a != b && same_size(a, b) && near(a, b)
                })
                .count()
                >= 2
        };
        // Things that come and go here and there all the time, such as drifting dots, are an
        // animation. What stands out from it is not, and neither are many that flash at the
        // same moment or one that keeps flashing in the same place.
        let local = |c: &Candidate| c.flicker.area.w <= 16 * TILE && c.flicker.area.h <= 16 * TILE;
        let ambient = |c: &Candidate| {
            local(c) && {
                let others: Vec<&Candidate> = within(c, 1.0)
                    .iter()
                    .filter(|o| local(o) && !o.flicker.area.overlaps(c.flicker.area))
                    .collect();
                let mut moments: Vec<f64> = others.iter().map(|o| o.flicker.at).collect();
                moments.dedup();
                let mut strengths: Vec<f32> = others.iter().map(|o| o.strength).collect();
                strengths.sort_by(f32::total_cmp);
                moments.len() >= 8 && c.strength <= 6.0 * strengths[strengths.len() / 2]
            }
        };
        let (mut flickers, mut animated) = (vec![], 0);
        for c in list.iter().filter(|c| !on_a_path(c)) {
            if ambient(c) {
                animated += 1
            } else {
                flickers.push(c.flicker.clone())
            }
        }
        flickers.sort_by(|a, b| a.at.total_cmp(&b.at));
        Findings {
            activities: self.activities,
            flickers,
            animated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 10 by 10 tile screen, painted with (tile, value) lists at given times.
    fn play(frames: &[(f64, &[(usize, u64)])]) -> Findings {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        for (at, paint) in frames {
            let changes: Vec<Change> = paint
                .iter()
                .filter(|(t, v)| a.hash(*t) != *v)
                .map(|&(tile, after)| Change {
                    tile,
                    before: a.hash(tile),
                    after,
                    amount: 9.0,
                })
                .collect();
            a.push(*at, &changes);
        }
        a.finish()
    }

    #[test]
    fn a_flash_is_a_flicker() {
        let a = play(&[(1.0, &[(5, 9), (6, 9)]), (1.016, &[(5, 0), (6, 0)])]);
        assert_eq!(a.flickers.len(), 1);
        assert_eq!(
            a.flickers[0].area,
            Rect {
                x: 80,
                y: 0,
                w: 32,
                h: 16
            }
        );
    }

    #[test]
    fn a_flash_during_other_activity_is_found() {
        let a = play(&[(1.0, &[(5, 9), (80, 1)]), (1.016, &[(5, 0), (80, 2)])]);
        assert_eq!(a.flickers.len(), 1);
    }

    #[test]
    fn a_fade_out_and_back_is_one_flicker() {
        let a = play(&[
            (1.0, &[(5, 1)]),
            (1.016, &[(5, 2)]),
            (1.032, &[(5, 1)]),
            (1.048, &[(5, 0)]),
        ]);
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
        let a = play(&[
            (1.0, &[(5, 9), (80, 1)]),
            (1.016, &[(80, 2)]),
            (1.032, &[(5, 0), (80, 3)]),
        ]);
        assert_eq!(a.flickers.len(), 1);
    }

    #[test]
    fn a_flash_that_touches_other_activity_is_found() {
        let a = play(&[
            (1.0, &[(55, 9), (56, 9), (57, 1)]),
            (1.016, &[(57, 2), (47, 1)]),
            (1.05, &[(55, 0), (56, 0), (57, 3)]),
        ]);
        assert_eq!(a.flickers.len(), 1);
        assert_eq!(
            a.flickers[0].area,
            Rect {
                x: 80,
                y: 80,
                w: 32,
                h: 16
            }
        );
    }

    /// Dots that come and go all over, and one stronger flash.
    #[test]
    fn only_what_stands_out_of_an_animation_is_a_flicker() {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        for i in 0..60usize {
            let at = 1.0 + i as f64 * 0.03;
            let mut show = |tile: usize, at: f64, look: u64, amount: f32| {
                a.push(
                    at,
                    &[Change {
                        tile,
                        before: 0,
                        after: look,
                        amount,
                    }],
                );
                a.push(
                    at + 0.012,
                    &[Change {
                        tile,
                        before: look,
                        after: 0,
                        amount,
                    }],
                );
            };
            show(i * 37 % 100, at, 9, 2.0);
            if i == 30 {
                show(99, at + 0.014, 7, 90.0);
            }
        }
        let found = a.finish();
        assert_eq!(found.flickers.len(), 1, "{:?}", found.flickers);
        assert_eq!(found.flickers[0].area.x, 144);
    }

    #[test]
    fn scrolling_past_blank_lines_is_not_a_flicker() {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        for step in 0..12u64 {
            let changes: Vec<Change> = (0..100)
                .map(|tile| {
                    let line = tile as u64 / 10 + step;
                    // Every third line is blank, the others are all different.
                    let after = if line.is_multiple_of(3) {
                        0
                    } else {
                        line * 100 + tile as u64 % 10 + 1
                    };
                    Change {
                        tile,
                        before: a.hash(tile),
                        after,
                        amount: 9.0,
                    }
                })
                .filter(|c| c.before != c.after)
                .collect();
            a.push(1.0 + step as f64 * 0.016, &changes);
        }
        let found = a.finish();
        assert!(found.flickers.is_empty(), "{:?}", found.flickers);
    }

    #[test]
    fn a_shape_that_jumps_is_not_a_flicker() {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        a.push(
            0.5,
            &[Change {
                tile: 0,
                before: 0,
                after: 9,
                amount: 9.0,
            }],
        );
        for i in 1..5 {
            let at = 1.0 + i as f64 * 0.016;
            a.push(
                at,
                &[
                    Change {
                        tile: i * 2 - 2,
                        before: 9,
                        after: 0,
                        amount: 9.0,
                    },
                    Change {
                        tile: i * 2,
                        before: 0,
                        after: 9,
                        amount: 9.0,
                    },
                ],
            );
        }
        let found = a.finish();
        assert!(found.flickers.is_empty(), "{:?}", found.flickers);
    }

    #[test]
    fn a_moving_shape_is_not_a_flicker() {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        a.push(
            0.5,
            &[Change {
                tile: 0,
                before: 0,
                after: 9,
                amount: 9.0,
            }],
        );
        for i in 1..9 {
            let at = 1.0 + i as f64 * 0.016;
            a.push(
                at,
                &[
                    Change {
                        tile: i - 1,
                        before: 9,
                        after: 0,
                        amount: 9.0,
                    },
                    Change {
                        tile: i,
                        before: 0,
                        after: 9,
                        amount: 9.0,
                    },
                ],
            );
        }
        let found = a.finish();
        assert!(found.flickers.is_empty(), "{:?}", found.flickers);
    }
}
