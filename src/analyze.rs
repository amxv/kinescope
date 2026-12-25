//! Turns changed tiles into what an agent asks about: when things moved, where, and what flashed.
use crate::scroll::{Rows, scrolls};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

pub const TILE: usize = 16;
/// Something that appears and is gone again within this time is a flicker.
const FLICKER_SECONDS: f64 = 0.15;
/// How many past states of a tile are remembered. More than a tile can have within
/// `FLICKER_SECONDS` at 120 frames per second, or the start of an event is forgotten.
const PAST: usize = 20;
/// Nobody sees a tile change whose bytes all differ by at most this much. Browsers round colours
/// differently from one frame to the next, and a soft glow around a window never stands still.
const FAINT: u8 = 4;
/// The most tiles of something small, such as a caret or a word.
const SMALL: usize = 4;
/// Something small that flashes is a gap between things that slide past if so many other tiles in
/// line with it show new things,
const SLIDING: usize = 6;
/// or one in so many of the whole screen, as when a sidebar opens and everything makes room.
const SLIDING_SHARE: usize = 20;
/// Quiet this long separates two activities.
pub const SETTLE_SECONDS: f64 = 0.3;
/// Movement of a part of the screen can hide a flicker in it. It is reported when it lasts at
/// least this long, because nearly every page has shorter transitions,
const UNCLEAR_SECONDS: f64 = 0.5;
/// and when it affects one in so many tiles, because a spinner hides next to nothing.
const UNCLEAR_SHARE: usize = 10;
/// Movement goes on if its next frame comes within this time. Browsers draw a page that moves
/// as a whole about 20 times a second.
const MOVING_SECONDS: f64 = 0.1;
/// How many tiles around a flicker are looked at to see whether it only moved.
const VICINITY: usize = 4;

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

    /// The part that both cover.
    pub fn common(self, o: Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        self.overlaps(o).then(|| Rect {
            x,
            y,
            w: (self.x + self.w).min(o.x + o.w) - x,
            h: (self.y + self.h).min(o.y + o.h) - y,
        })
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

fn grown(r: Rect, by: usize) -> Rect {
    let (x, y) = (r.x.saturating_sub(by), r.y.saturating_sub(by));
    Rect {
        x,
        y,
        w: r.x + r.w + by - x,
        h: r.y + r.h + by - y,
    }
}

/// A stretch in which the screen kept changing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Activity {
    pub start: f64,
    pub end: f64,
    pub frames: usize,
    pub area: Rect,
    /// What is there, on a page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Flicker {
    pub at: f64,
    pub seconds: f64,
    pub area: Rect,
    /// What is there, on a page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
}

/// A stretch in which a part of the screen moved so much that a flicker in it can't be told from it.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Unclear {
    pub start: f64,
    pub end: f64,
    pub area: Rect,
    /// What is there, on a page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<String>,
}

pub struct Change {
    pub tile: usize,
    pub before: u64,
    pub after: u64,
    /// The average difference of its bytes, from 0 to 255.
    pub amount: f32,
    /// The largest difference of one of its bytes.
    pub most: u8,
    pub rows: Rows,
}

/// A state that a tile left.
#[derive(Clone, Copy)]
struct Left {
    hash: u64,
    at: f64,
    frame: u32,
    amount: f32,
    most: u8,
    /// How far what is here had scrolled by then.
    scrolled: isize,
}

/// How a tile that changed relates to its own past.
#[derive(Clone, Copy, PartialEq)]
enum Return {
    /// It shows something new.
    New,
    /// It is back to what it left at this time, in this frame.
    Quick(f64, u32),
    /// It is back to what it left longer ago, or looks the same although other things scrolled there.
    Late,
}

/// A flicker unless its neighbours in time show that something moved.
struct Candidate {
    flicker: Flicker,
    end: f64,
    /// How different the screen looked meanwhile.
    strength: f32,
    /// It is a gap between things that slid along its row or column, or it went on itself.
    slid: bool,
}

pub struct Analyzer {
    columns: usize,
    width: usize,
    height: usize,
    current: Vec<u64>,
    rows: Vec<Rows>,
    /// How far what is at each tile has scrolled since the beginning.
    scrolled: Vec<isize>,
    past: Vec<VecDeque<Left>>,
    frame: u32,
    /// The tiles of the newest frame. Empty between frames.
    changed: Vec<Option<Return>>,
    candidates: Vec<Candidate>,
    activities: Vec<Activity>,
    /// Since when and until when there was movement around each tile.
    moving: Vec<(f64, f64)>,
    unclear: Vec<Unclear>,
}

/// What happened in a recording.
pub struct Findings {
    pub activities: Vec<Activity>,
    pub flickers: Vec<Flicker>,
    /// Small flickers left out because they belong to a constant animation.
    pub animated: usize,
    pub unclear: Vec<Unclear>,
}

impl Analyzer {
    pub fn new(width: usize, height: usize, current: Vec<u64>) -> Self {
        let tiles = current.len();
        Self {
            columns: width.div_ceil(TILE),
            width,
            height,
            current,
            rows: vec![[0; TILE]; tiles],
            scrolled: vec![0; tiles],
            past: vec![VecDeque::new(); tiles],
            frame: 0,
            changed: vec![None; tiles],
            candidates: vec![],
            activities: vec![],
            moving: vec![(f64::NEG_INFINITY, f64::NEG_INFINITY); tiles],
            unclear: vec![],
        }
    }

    /// Takes the first picture.
    pub fn begin(&mut self, picture: &[Change]) {
        for c in picture {
            self.current[c.tile] = c.after;
            self.rows[c.tile] = c.rows;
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

    /// Takes the changes of a frame. Returns whether they show anything new. A caret that blinks
    /// doesn't: something small that looks as it did before.
    pub fn push(&mut self, at: f64, changes: &[Change]) -> bool {
        let Some(area) = self.bounds(changes.iter().map(|c| c.tile)) else {
            return false;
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
                on: None,
            }),
        }
        self.frame += 1;
        let (moved, before) = self.scroll(changes);
        for c in changes {
            self.current[c.tile] = c.after;
            self.rows[c.tile] = c.rows;
            let scrolled = self.scrolled[c.tile];
            let was = before.get(c.tile).copied().unwrap_or(scrolled);
            let moved = moved.get(c.tile).is_some_and(|m| *m);
            let past = &mut self.past[c.tile];
            self.changed[c.tile] = Some(
                match past
                    .iter()
                    .rev()
                    .find(|l| l.hash == c.after && at - l.at <= FLICKER_SECONDS)
                {
                    // Another gap between lines. After a jump there and back it is the same one.
                    Some(l) if moved && l.scrolled != scrolled => Return::Late,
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
                most: c.most,
                scrolled: was,
            });
        }
        let new = changes.len() > SMALL
            || changes
                .iter()
                .any(|c| self.changed[c.tile] == Some(Return::New));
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
        self.watch_movement(at, changes);
        new
    }

    /// Notes how far things scrolled. Returns which tiles show nothing but what moved there, and
    /// how far each had scrolled before. Empty if nothing scrolled.
    fn scroll(&mut self, changes: &[Change]) -> (Vec<bool>, Vec<isize>) {
        let found = scrolls(&self.rows, self.columns, self.height, changes);
        if found.is_empty() {
            return (vec![], vec![]);
        }
        let mut moved = vec![false; self.current.len()];
        let before = self.scrolled.clone();
        for s in found {
            s.moved.iter().for_each(|t| moved[*t] = true);
            for row in s.area.y / TILE..(s.area.y + s.area.h).div_ceil(TILE) {
                let first = row * self.columns;
                let tiles = first + s.area.x / TILE..first + (s.area.x + s.area.w).div_ceil(TILE);
                self.scrolled[tiles].iter_mut().for_each(|by| *by += s.by);
            }
        }
        (moved, before)
    }

    /// Whether something else shows beside it in the same line now that it is gone, where nothing
    /// changed since this frame, when it came. So the caret goes on while someone types.
    fn went_on(&self, area: Rect, came: u32) -> bool {
        let from = (area.x / TILE).saturating_sub(VICINITY);
        let to = ((area.x + area.w).div_ceil(TILE) + VICINITY).min(self.columns);
        let new = |t: usize| {
            matches!(self.changed[t], Some(Return::New | Return::Late))
                && self.past[t].back().is_some_and(|l| l.most > FAINT)
                && self.past[t]
                    .iter()
                    .rev()
                    .nth(1)
                    .is_none_or(|l| l.frame < came)
        };
        (area.y / TILE..(area.y + area.h).div_ceil(TILE))
            .any(|row| (from..to).any(|column| new(row * self.columns + column)))
    }

    /// Whether many other tiles in the same rows or columns, or on the whole screen, changed in
    /// these frames and show something new in this one.
    fn slides(&self, area: Rect, left: std::ops::RangeInclusive<u32>) -> bool {
        let (columns, rows) = (self.columns, self.current.len() / self.columns);
        let (x0, x1) = (area.x / TILE, (area.x + area.w).div_ceil(TILE));
        let (y0, y1) = (area.y / TILE, (area.y + area.h).div_ceil(TILE));
        let changed = |t: usize, frames: &std::ops::RangeInclusive<u32>| {
            let seen = |l: &&Left| l.most > FAINT;
            self.past[t]
                .iter()
                .filter(seen)
                .any(|l| frames.contains(&l.frame))
        };
        let now = self.frame..=self.frame;
        let many = |least: usize, tiles: &mut dyn Iterator<Item = usize>| {
            let (mut before, mut after) = (0, 0);
            for t in tiles {
                before += usize::from(changed(t, &left));
                after += usize::from(self.changed[t] == Some(Return::New) && changed(t, &now));
            }
            before >= least && after >= least
        };
        many(
            SLIDING,
            &mut (y0..y1).flat_map(|r| (0..columns).map(move |c| r * columns + c)),
        ) || many(
            SLIDING,
            &mut (x0..x1).flat_map(|c| (0..rows).map(move |r| r * columns + c)),
        ) || many(
            self.current.len() / SLIDING_SHARE,
            &mut (0..self.current.len()),
        )
    }

    /// Notes where `judge` would take a flicker for a part of the movement around it.
    fn watch_movement(&mut self, at: f64, changes: &[Change]) {
        let tiles = self.current.len();
        // Too few to matter anywhere.
        if changes.len() * 5 * UNCLEAR_SHARE < tiles {
            return;
        }
        let (columns, rows) = (self.columns, tiles / self.columns);
        // How many tiles changed above and to the left of each corner.
        let wide = columns + 1;
        let mut sums = vec![0usize; wide * (rows + 1)];
        for c in changes {
            sums[(c.tile / columns + 1) * wide + c.tile % columns + 1] = 1;
        }
        for row in 1..=rows {
            for col in 1..=columns {
                let i = row * wide + col;
                sums[i] = sums[i] + sums[i - 1] + sums[i - wide] - sums[i - wide - 1];
            }
        }
        let mut long = vec![];
        for (tile, (since, until)) in self.moving.iter_mut().enumerate() {
            let (col, row) = (tile % columns, tile / columns);
            let (x0, x1) = (
                col.saturating_sub(VICINITY),
                (col + VICINITY + 1).min(columns),
            );
            let (y0, y1) = (row.saturating_sub(VICINITY), (row + VICINITY + 1).min(rows));
            let count = sums[y1 * wide + x1] + sums[y0 * wide + x0]
                - sums[y0 * wide + x1]
                - sums[y1 * wide + x0];
            if count * 5 <= (x1 - x0) * (y1 - y0) {
                continue;
            }
            if at - *until > MOVING_SECONDS {
                *since = at;
            }
            *until = at;
            if at - *since >= UNCLEAR_SECONDS {
                long.push(tile);
            }
        }
        if long.len() * UNCLEAR_SHARE < tiles {
            return;
        }
        let since = long.iter().map(|&t| self.moving[t].0);
        let start = since.fold(at, f64::min);
        let Some(area) = self.bounds(long.into_iter()) else {
            return;
        };
        match self.unclear.last_mut() {
            Some(u) if start <= u.end + MOVING_SECONDS => {
                u.start = u.start.min(start);
                u.end = at;
                u.area = u.area.union(area);
            }
            _ => self.unclear.push(Unclear {
                start,
                end: at,
                area,
                on: None,
            }),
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
        (y0.saturating_sub(VICINITY)..(y1 + VICINITY).min(rows))
            .flat_map(|r| {
                (x0.saturating_sub(VICINITY)..(x1 + VICINITY).min(columns))
                    .map(move |c| r * columns + c)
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
        let most = |t: usize| {
            self.past[t]
                .iter()
                .filter(|l| l.frame >= first.0)
                .map(|l| l.most)
        };
        if group.iter().all(|&t| most(t).all(|m| m <= FAINT)) {
            return;
        }
        let slid = group.len() <= SMALL
            && (self.went_on(area, first.0) || self.slides(area, first.0..=last));
        self.candidates.push(Candidate {
            flicker: Flicker {
                at: first.1,
                seconds: at - first.1,
                area,
                on: None,
            },
            end: at,
            strength,
            slid,
        });
    }

    pub fn finish(self) -> Findings {
        let list = self.candidates;
        // Something that jumps along flashes at every place it visits. Three or more such places are a path.
        let same_size = |a: Rect, b: Rect| a.w.abs_diff(b.w) <= TILE && a.h.abs_diff(b.h) <= TILE;
        let near = |a: Rect, b: Rect| grown(a, 3 * a.w.max(a.h) + TILE).overlaps(b);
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
        // Things that come and go here and there all the time, such as drifting dots or the tips of
        // a spinner, are an animation. It explains only what is about as large and in the same part
        // of the screen. What stands out from it is not a part of it, and neither are many that
        // flash at the same moment or one that keeps flashing in the same place.
        let local = |c: &Candidate| c.flicker.area.w <= 16 * TILE && c.flicker.area.h <= 16 * TILE;
        let size = |c: &Candidate| c.flicker.area.w * c.flicker.area.h;
        let explained = |c: &Candidate, from: f64, to: f64| {
            let from = list.partition_point(|o| o.end < c.end - from);
            let to = list.partition_point(|o| o.end <= c.end + to);
            let others: Vec<&Candidate> = list[from..to]
                .iter()
                .filter(|o| local(o) && !o.flicker.area.overlaps(c.flicker.area))
                .filter(|o| size(o) * 8 >= size(c))
                .collect();
            let mut moments: Vec<f64> = others.iter().map(|o| o.flicker.at).collect();
            moments.sort_by(f64::total_cmp);
            moments.dedup();
            let mut strengths: Vec<f32> = others.iter().map(|o| o.strength).collect();
            strengths.sort_by(f32::total_cmp);
            let part = others.iter().map(|o| o.flicker.area).reduce(Rect::union);
            moments.len() >= 8
                && c.strength <= 6.0 * strengths[strengths.len() / 2]
                && part.is_some_and(|p| grown(p, 2 * TILE).overlaps(c.flicker.area))
        };
        // Also as it begins or ends, when only one side of a moment has others.
        let ambient = |c: &Candidate| {
            local(c)
                && [(1.0, 1.0), (0.0, 2.0), (2.0, 0.0)]
                    .iter()
                    .any(|(from, to)| explained(c, *from, *to))
        };
        let (mut flickers, mut animated) = (vec![], 0);
        for c in list.iter().filter(|c| !on_a_path(c)) {
            if c.slid || ambient(c) {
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
            unclear: self.unclear,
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
                    most: 9,
                    rows: [0; TILE],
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
                        most: amount as u8,
                        rows: [0; TILE],
                    }],
                );
                a.push(
                    at + 0.012,
                    &[Change {
                        tile,
                        before: look,
                        after: 0,
                        amount,
                        most: amount as u8,
                        rows: [0; TILE],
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

    /// The tips of a strong little spinner come and go beside each other, and a pale menu flashes.
    fn spinner(menu: &[usize]) -> Findings {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        let mut show = |tiles: &[usize], at: f64, on: bool, amount: f32| {
            let look = |on: bool| if on { 9 } else { 0 };
            let changes: Vec<Change> = tiles
                .iter()
                .map(|&tile| Change {
                    tile,
                    before: look(!on),
                    after: look(on),
                    amount,
                    most: amount as u8,
                    rows: [0; TILE],
                })
                .collect();
            a.push(at, &changes);
        };
        for i in 0..60usize {
            let (tip, at) = ([0, 2, 22, 20][i % 4], 1.0 + i as f64 * 0.06);
            show(&[tip], at, true, 60.0);
            if i == 30 {
                show(menu, at + 0.01, true, 5.0);
                show(menu, at + 0.043, false, 5.0);
            }
            show(&[tip], at + 0.05, false, 60.0);
        }
        a.finish()
    }

    #[test]
    fn a_spinner_does_not_hide_a_larger_flash() {
        let menu: Vec<usize> = (5..9)
            .flat_map(|row| (4..9).map(move |c| row * 10 + c))
            .collect();
        let found = spinner(&menu);
        assert_eq!(found.flickers.len(), 1, "{:?}", found.flickers);
        assert_eq!(
            (found.flickers[0].area.x, found.flickers[0].area.y),
            (64, 80)
        );
        // Nor a small one somewhere else.
        assert_eq!(spinner(&[88]).flickers.len(), 1);
    }

    #[test]
    fn a_spinner_that_starts_or_stops_is_not_a_flicker() {
        let found = spinner(&[]);
        assert!(found.flickers.is_empty(), "{:?}", found.flickers);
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
                        most: 9,
                        rows: [0; TILE],
                    }
                })
                .filter(|c| c.before != c.after)
                .collect();
            a.push(1.0 + step as f64 * 0.016, &changes);
        }
        let found = a.finish();
        assert!(found.flickers.is_empty(), "{:?}", found.flickers);
    }

    /// These tiles look new in every frame, 20 times a second.
    fn movement(tiles: std::ops::Range<usize>, seconds: f64) -> Findings {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        for i in 0..=(seconds * 20.0) as u64 {
            let changes: Vec<Change> = tiles
                .clone()
                .map(|tile| Change {
                    tile,
                    before: a.hash(tile),
                    after: i + 1,
                    amount: 9.0,
                    most: 9,
                    rows: [0; TILE],
                })
                .collect();
            a.push(1.0 + i as f64 * 0.05, &changes);
        }
        a.finish()
    }

    #[test]
    fn long_movement_of_a_large_part_is_unclear() {
        let found = movement(0..100, 2.0).unclear;
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].start - 1.0).abs() < 0.001 && (found[0].end - 3.0).abs() < 0.001);
        assert_eq!((found[0].area.w, found[0].area.h), (160, 160));
    }

    #[test]
    fn short_or_small_movement_is_not_unclear() {
        assert!(movement(0..100, 0.4).unclear.is_empty());
        assert!(movement(0..2, 2.0).unclear.is_empty());
        // Two changes of the whole screen with a pause between them.
        let all = |look: u64| (0..100).map(|t| (t, look)).collect::<Vec<_>>();
        assert!(play(&[(1.0, &all(1)), (1.8, &all(2))]).unclear.is_empty());
    }

    /// Words slide along a row, and where there was a gap there is one again.
    #[test]
    fn a_gap_between_sliding_words_is_not_a_flicker() {
        let mut a = Analyzer::new(640, 640, vec![0; 1600]);
        for step in 0..3 {
            let changes: Vec<Change> = (800..830)
                .map(|tile| (tile, (tile + step) % 3 == 0))
                .map(|(tile, gap)| (tile, if gap { 0 } else { tile * 10 + step }))
                .map(|(tile, after)| Change {
                    tile,
                    before: a.hash(tile),
                    after: after as u64,
                    amount: 9.0,
                    most: 90,
                    rows: [0; TILE],
                })
                .filter(|c| c.before != c.after)
                .collect();
            a.push(1.0 + step as f64 * 0.05, &changes);
        }
        let found = a.finish();
        assert!(found.flickers.is_empty(), "{:?}", found.flickers);
        assert!(found.animated > 0);
    }

    #[test]
    fn icons_that_flash_together_are_flickers() {
        let icons = |look: u64| [50, 52, 54, 56, 58].map(|t| (t, look));
        let a = play(&[(1.0, &icons(9)), (1.016, &icons(0))]);
        assert_eq!(a.flickers.len(), 5);
    }

    #[test]
    fn what_nobody_can_see_is_not_a_flicker() {
        let flash = |amount: f32, most: u8| {
            let mut a = Analyzer::new(160, 160, vec![0; 100]);
            for (at, before, after) in [(1.0, 0, 9), (1.05, 9, 0)] {
                let change = Change {
                    tile: 5,
                    before,
                    after,
                    amount,
                    most,
                    rows: [0; TILE],
                };
                a.push(at, &[change]);
            }
            a.finish().flickers.len()
        };
        // A few rounded colours, and the glow around a window.
        assert_eq!(flash(0.005, 3), 0);
        assert_eq!(flash(2.0, 4), 0);
        // A pale area, and a small dot.
        assert_eq!(flash(2.0, 5), 1);
        assert_eq!(flash(0.05, 60), 1);
    }

    #[test]
    fn a_caret_that_goes_on_is_not_a_flicker() {
        // The tips of a caret above and below the letters 51 and 53, which appear one by one.
        let a = play(&[
            (1.0, &[(41, 7), (61, 7)]),
            (1.1, &[(41, 0), (51, 1), (61, 0), (43, 7), (63, 7)]),
            (1.2, &[(43, 0), (53, 1), (63, 0), (45, 7), (65, 7)]),
        ]);
        assert!(a.flickers.is_empty(), "{:?}", a.flickers);
        // The same marks without anything beside them.
        let a = play(&[(1.0, &[(41, 7), (61, 7)]), (1.1, &[(41, 0), (61, 0)])]);
        assert_eq!(a.flickers.len(), 2);
    }

    #[test]
    fn a_caret_shows_nothing_new_after_its_first_blink() {
        let mut a = Analyzer::new(160, 160, vec![0; 100]);
        let new: Vec<bool> = (0..6)
            .map(|i| {
                let (before, after) = if i % 2 == 0 { (0, 9) } else { (9, 0) };
                let change = Change {
                    tile: 5,
                    before,
                    after,
                    amount: 9.0,
                    most: 90,
                    rows: [0; TILE],
                };
                a.push(1.0 + i as f64 * 0.6, &[change])
            })
            .collect();
        assert_eq!(new, [true, false, false, false, false, false]);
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
                most: 9,
                rows: [0; TILE],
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
                        most: 9,
                        rows: [0; TILE],
                    },
                    Change {
                        tile: i * 2,
                        before: 0,
                        after: 9,
                        amount: 9.0,
                        most: 9,
                        rows: [0; TILE],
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
                most: 9,
                rows: [0; TILE],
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
                        most: 9,
                        rows: [0; TILE],
                    },
                    Change {
                        tile: i,
                        before: 0,
                        after: 9,
                        amount: 9.0,
                        most: 9,
                        rows: [0; TILE],
                    },
                ],
            );
        }
        let found = a.finish();
        assert!(found.flickers.is_empty(), "{:?}", found.flickers);
    }
}
