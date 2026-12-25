//! Recognizes what scrolled: the same rows of pixels, further up or down.
use crate::analyze::{Change, Rect, TILE};
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A hash of each row of a tile. It is odd if the row has a single colour, which says nothing
/// about where it came from.
pub type Rows = [u32; TILE];

/// Fewer tiles than this are not worth the search.
const LEAST_TILES: usize = 24;
/// One row of a letter looks like many others, but so many together are nearly unique.
const RUN: usize = 4;
/// So many runs, each as wide as a tile, must agree on how far they moved. A few words are enough.
const LEAST_RUNS: usize = 100;
/// How many columns of tiles are looked at to find how far things moved.
const COLUMNS: usize = 24;
/// Parts of a screen that scroll by different amounts in one frame.
const PARTS: usize = 3;

const SPREAD: u64 = 0x9e37_79b9_7f4a_7c15;

/// Runs are hashes already.
#[derive(Default)]
struct Same(u64);

impl Hasher for Same {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|b| self.write_u64((*b).into()));
    }
    fn write_u64(&mut self, run: u64) {
        self.0 ^= run;
    }
}

/// A part of the screen that scrolled.
pub struct Scroll {
    /// How many pixels further down its content was before.
    pub by: isize,
    pub area: Rect,
    /// The changed tiles that show nothing but what moved there.
    pub moved: Vec<usize>,
}

/// `before` holds the rows of every tile of the last picture.
pub fn scrolls(before: &[Rows], columns: usize, height: usize, changes: &[Change]) -> Vec<Scroll> {
    let old = |column: usize, y: usize| before[y / TILE * columns + column][y % TILE];
    let mut left: Vec<&Change> = changes.iter().collect();
    let mut changed: Vec<Option<&Change>> = vec![];
    let mut found = vec![];
    while found.len() < PARTS && left.len() >= LEAST_TILES {
        let Some(by) = distance(&left, columns, height, old) else {
            break;
        };
        if changed.is_empty() {
            changed.resize(before.len(), None);
            changes.iter().for_each(|c| changed[c.tile] = Some(c));
        }
        let new = |column: usize, y: usize| {
            changed[y / TILE * columns + column].map_or(old(column, y), |c| c.rows[y % TILE])
        };
        let on_screen = |y: usize, by: isize| y.checked_add_signed(by).filter(|y| *y < height);
        let rows = |c: &Change| {
            let top = c.tile / columns * TILE;
            top..(top + TILE).min(height)
        };
        // Each row came from where the scrolling says. Or it is blank, and what was there went on
        // to where the scrolling says. That is how lines pass at the edge where they come in.
        let explained = |c: &&Change| {
            let column = c.tile % columns;
            let first = old(column, rows(c).start);
            // An area of a single colour looks the same everywhere, so nobody can say that it went on.
            let blank = first & 1 == 1 && rows(c).all(|y| old(column, y) == first);
            rows(c).all(|y| {
                let (was, now) = (old(column, y), c.rows[y % TILE]);
                was == now
                    || on_screen(y, by).is_some_and(|from| old(column, from) == now)
                    || !blank
                        && now & 1 == 1
                        && on_screen(y, -by).is_some_and(|to| new(column, to) == was)
            })
        };
        let (moved, rest): (Vec<&Change>, _) = left.into_iter().partition(explained);
        left = rest;
        let area = moved
            .iter()
            .map(|c| {
                // Where it is and where it was.
                let y = rows(c);
                let top = y.start.saturating_add_signed(by.min(0));
                Rect {
                    x: c.tile % columns * TILE,
                    y: top,
                    w: TILE,
                    h: y.end.saturating_add_signed(by.max(0)).min(height) - top,
                }
            })
            .reduce(Rect::union);
        let Some(area) = area else { break };
        found.push(Scroll {
            by,
            area,
            moved: moved.iter().map(|c| c.tile).collect(),
        });
    }
    found
}

/// How far most of it moved.
fn distance(
    changes: &[&Change],
    columns: usize,
    height: usize,
    old: impl Fn(usize, usize) -> u32,
) -> Option<isize> {
    let mut by_column: HashMap<usize, Vec<&Change>> = HashMap::new();
    for c in changes {
        by_column.entry(c.tile % columns).or_default().push(c);
    }
    let mut chosen: Vec<_> = by_column.into_iter().collect();
    chosen.sort_by_key(|(column, _)| *column);
    let step = chosen.len().div_ceil(COLUMNS);
    let mut votes: HashMap<isize, usize> = HashMap::new();
    // Four rows as one number, unless all of them are blank.
    let run = |rows: [u32; RUN]| {
        let mix =
            |all: u64, row: &u32| (all.rotate_left(23) ^ u64::from(*row)).wrapping_mul(SPREAD);
        rows.iter()
            .any(|r| r & 1 == 0)
            .then(|| rows.iter().fold(0, mix))
    };
    // What occurs twice could have come from either place.
    let mut places: HashMap<u64, Option<usize>, BuildHasherDefault<Same>> = HashMap::default();
    for (column, tiles) in chosen.into_iter().step_by(step) {
        places.clear();
        for y in 0..height.saturating_sub(RUN - 1) {
            if let Some(key) = run(std::array::from_fn(|i| old(column, y + i))) {
                places
                    .entry(key)
                    .and_modify(|p| *p = None)
                    .or_insert(Some(y));
            }
        }
        for c in tiles {
            let top = c.tile / columns * TILE;
            for y in top..(top + TILE).min(height).saturating_sub(RUN - 1) {
                if let Some(key) = run(std::array::from_fn(|i| c.rows[y % TILE + i]))
                    && let Some(Some(was)) = places.get(&key)
                    && *was != y
                {
                    *votes.entry(*was as isize - y as isize).or_default() += 1;
                }
            }
        }
    }
    let (by, count) = votes.into_iter().max_by_key(|(by, n)| (*n, -by.abs()))?;
    (count >= LEAST_RUNS).then_some(by)
}
