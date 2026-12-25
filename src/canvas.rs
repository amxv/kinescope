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
        let mut analyzer = Analyzer::new(width, height, vec![0; tiles]);
        analyzer.begin(&changes);
        (canvas, analyzer)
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
                let mut rows = [0; TILE];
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
                    let (of_row, plain) = hash_row(row);
                    hash = mix(hash, of_row);
                    rows[i] = (of_row >> 32) as u32 & !1 | u32::from(plain);
                }
                let tile = y / TILE * columns + x / TILE;
                changes.push(Change {
                    tile,
                    before: analyzer.hash(tile),
                    after: hash,
                    amount: difference as f32 / (bytes * r.h) as f32,
                    most,
                    rows,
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

fn mix(hash: u64, word: u64) -> u64 {
    (hash.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95)
}

/// Also whether the row has a single colour.
fn hash_row(row: &[u8]) -> (u64, bool) {
    let (pairs, last) = row.as_chunks::<8>();
    let first = u64::from(u32::from_le_bytes([row[0], row[1], row[2], row[3]]));
    let plain = first << 32 | first;
    let (mut hash, mut other) = (0, 0);
    for pair in pairs {
        let word = u64::from_le_bytes(*pair);
        hash = mix(hash, word);
        other |= word ^ plain;
    }
    // A screen can end in the middle of a pair.
    if let Some(pixel) = last.first_chunk::<4>() {
        let word = u64::from(u32::from_le_bytes(*pixel));
        hash = mix(hash, word);
        other |= word ^ first;
    }
    (hash, other == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::Flicker;

    const WIDTH: usize = 1280;
    const HEIGHT: usize = 800;

    /// Films a window onto a long page of text lines, at these places on the page. `over` draws on
    /// each frame.
    fn film(places: &[usize], over: impl Fn(usize, &mut [u8])) -> Vec<Flicker> {
        // Paragraphs of a few lines, which end anywhere, with gaps between them.
        let text = |x: usize, y: usize| {
            let line = y / 50;
            let long = [780, 790, 400, 0, 770, 200, 0, 600, 0, 795, 740][line % 11];
            let letters = mix(mix(0, (x / 2) as u64), (y / 2) as u64) >> 62;
            y % 50 < 26 && x < long && !(x / 9 + line).is_multiple_of(7) && letters == 0
        };
        let frame = |i: usize| {
            let mut picture = vec![255; WIDTH * HEIGHT * 4];
            for y in 0..HEIGHT {
                let line = y + places[i];
                for x in 0..WIDTH {
                    if text(x, line) {
                        picture[(y * WIDTH + x) * 4..][..3].fill(0);
                    }
                }
            }
            over(i, &mut picture);
            picture
        };
        fn source(data: &[u8]) -> Pixels<'_> {
            Pixels {
                data,
                stride: WIDTH * 4,
                x: 0,
                y: 0,
            }
        }
        let (mut canvas, mut analyzer) = Canvas::start(WIDTH, HEIGHT, source(&frame(0)), |_, _| {});
        let whole = Rect {
            x: 0,
            y: 0,
            w: WIDTH,
            h: HEIGHT,
        };
        for i in 1..places.len() {
            let mut changes = vec![];
            canvas.absorb(whole, source(&frame(i)), &analyzer, &mut changes, |_, _| {});
            analyzer.push(1.0 + i as f64 / 60.0, &changes);
        }
        analyzer.finish().flickers
    }

    /// A menu beside the lines.
    fn menu(picture: &mut [u8]) {
        for y in 120..360 {
            picture[(y * WIDTH + 832) * 4..][..320 * 4].fill(90);
        }
    }

    #[test]
    fn lines_that_scroll_past_are_not_flickers() {
        for speed in [5, 17, 60, 97, 210, 330] {
            let down: Vec<usize> = (0..20).map(|i| i * speed).collect();
            let up: Vec<usize> = down.iter().rev().copied().collect();
            assert!(film(&down, |_, _| {}).is_empty(), "down {speed}");
            assert!(film(&up, |_, _| {}).is_empty(), "up {speed}");
        }
    }

    #[test]
    fn a_menu_that_flashes_beside_scrolling_lines_is_a_flicker() {
        for speed in [23, 60, 97] {
            let places: Vec<usize> = (0..20).map(|i| i * speed).collect();
            // It is there except in two frames.
            let found = film(&places, |i, picture| {
                if !(9..11).contains(&i) {
                    menu(picture)
                }
            });
            assert!(!found.is_empty(), "{speed}");
        }
    }

    #[test]
    fn a_page_that_jumps_and_jumps_back_is_a_flicker() {
        assert!(!film(&[300, 300, 324, 300, 300], |_, _| {}).is_empty());
    }
}
