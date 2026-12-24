//! The last seen picture, and which tiles of a new one differ from it.
use crate::analyze::{Analyzer, Change, Rect, TILE};

/// Rows of BGRX pixels in memory that someone else owns, starting at (x, y) of the screen.
#[derive(Clone, Copy)]
pub struct Pixels<'a> {
    pub data: &'a [u8],
    pub stride: usize,
    pub x: usize,
    pub y: usize,
}

pub struct Canvas {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl Canvas {
    /// Takes the first picture whole and returns an analyzer that knows it.
    pub fn start(
        width: usize,
        height: usize,
        source: Pixels,
        keep: impl FnMut(Rect, &[u8]),
    ) -> (Self, Analyzer) {
        let full = Rect {
            x: 0,
            y: 0,
            w: width,
            h: height,
        };
        // The opposite of the first picture, so that every tile counts as new.
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            pixels.extend(
                source.data[y * source.stride..][..width * 4]
                    .iter()
                    .map(|b| !b),
            );
        }
        let mut canvas = Self {
            width,
            height,
            pixels,
        };
        let tiles = width.div_ceil(TILE) * height.div_ceil(TILE);
        let mut changes = vec![];
        canvas.absorb(
            full,
            source,
            &Analyzer::new(width, height, vec![0; tiles]),
            &mut changes,
            keep,
        );
        let mut hashes = vec![0; tiles];
        changes.iter().for_each(|c| hashes[c.tile] = c.after);
        (canvas, Analyzer::new(width, height, hashes))
    }

    /// Rounds out to whole tiles inside the screen. None if nothing is left.
    pub fn tiles(&self, x: isize, y: isize, w: isize, h: isize) -> Option<Rect> {
        let clamp = |v: isize, max: usize| v.clamp(0, max as isize) as usize;
        let (x0, y0) = (
            clamp(x, self.width) / TILE * TILE,
            clamp(y, self.height) / TILE * TILE,
        );
        let (x1, y1) = (clamp(x + w, self.width), clamp(y + h, self.height));
        (x1 > x0 && y1 > y0).then(|| Rect {
            x: x0,
            y: y0,
            w: x1.next_multiple_of(TILE).min(self.width) - x0,
            h: y1.next_multiple_of(TILE).min(self.height) - y0,
        })
    }

    /// Compares `area`, which starts on a tile, and takes over what is different.
    /// `keep` gets each changed tile and then its rows, one call per row.
    pub fn absorb(
        &mut self,
        area: Rect,
        source: Pixels,
        analyzer: &Analyzer,
        changes: &mut Vec<Change>,
        mut keep: impl FnMut(Rect, &[u8]),
    ) {
        let stride = self.width * 4;
        let columns = self.width.div_ceil(TILE);
        for y in (area.y..area.y + area.h).step_by(TILE) {
            for x in (area.x..area.x + area.w).step_by(TILE) {
                let r = Rect {
                    x,
                    y,
                    w: TILE.min(area.x + area.w - x),
                    h: TILE.min(area.y + area.h - y),
                };
                let from = |row: usize| (y + row - source.y) * source.stride + (x - source.x) * 4;
                let to = |row: usize| (y + row) * stride + x * 4;
                let bytes = r.w * 4;
                if (0..r.h)
                    .all(|i| source.data[from(i)..][..bytes] == self.pixels[to(i)..][..bytes])
                {
                    continue;
                }
                let (mut hash, mut difference, mut most) = (0u64, 0u32, 0u8);
                for i in 0..r.h {
                    let row = &source.data[from(i)..][..bytes];
                    let old = &mut self.pixels[to(i)..][..bytes];
                    for (a, b) in old.iter().zip(row) {
                        let by = a.abs_diff(*b);
                        difference += u32::from(by);
                        most = most.max(by);
                    }
                    old.copy_from_slice(row);
                    keep(r, row);
                    hash = hash_row(hash, row);
                }
                let tile = y / TILE * columns + x / TILE;
                changes.push(Change {
                    tile,
                    before: analyzer.hash(tile),
                    after: hash,
                    amount: difference as f32 / (bytes * r.h) as f32,
                    most,
                });
            }
        }
    }
}

/// Rounding to tiles makes neighbours overlap. Merges while that does not add much area.
pub fn merge(rects: &mut Vec<Rect>) {
    let mut i = 0;
    while i < rects.len() {
        let mut j = i + 1;
        while j < rects.len() {
            let (a, b) = (rects[i], rects[j]);
            let u = a.union(b);
            if u.w * u.h <= (a.w * a.h + b.w * b.h) * 5 / 4 || rects.len() > 16 {
                rects[i] = u;
                rects.swap_remove(j);
                j = i + 1;
            } else {
                j += 1;
            }
        }
        i += 1;
    }
}

fn hash_row(mut hash: u64, row: &[u8]) -> u64 {
    for part in row.chunks(8) {
        let mut word = [0; 8];
        word[..part.len()].copy_from_slice(part);
        hash = (hash.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    hash
}
