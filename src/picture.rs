//! Saves pictures as PNG.
use anyhow::{Context, Result, ensure};
use std::path::Path;

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl Picture {
    pub fn from_bgrx(width: usize, height: usize, pixels: &[u8]) -> Self {
        Self {
            width,
            height,
            rgb: pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|p| [p[2], p[1], p[0]])
                .collect(),
        }
    }

    pub fn open(path: &Path) -> Result<Self> {
        let mut reader =
            png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path)?)).read_info()?;
        let mut rgb = vec![
            0;
            reader
                .output_buffer_size()
                .context("the picture is too large")?
        ];
        let info = reader.next_frame(&mut rgb)?;
        ensure!(
            info.color_type == png::ColorType::Rgb && info.bit_depth == png::BitDepth::Eight,
            "not a still made by kine"
        );
        Ok(Self {
            width: info.width as usize,
            height: info.height as usize,
            rgb,
        })
    }

    /// Shrinks to a width by averaging.
    fn shrink(&self, width: usize) -> Self {
        let width = width.min(self.width);
        let height = (self.height * width / self.width).max(1);
        let mut rgb = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            let rows = y * self.height / height..((y + 1) * self.height).div_ceil(height);
            for x in 0..width {
                let columns = x * self.width / width..((x + 1) * self.width).div_ceil(width);
                let count = (rows.len() * columns.len()) as u32;
                let mut sum = [0u32; 3];
                for r in rows.clone() {
                    for p in self.rgb[(r * self.width + columns.start) * 3..][..columns.len() * 3]
                        .as_chunks::<3>()
                        .0
                    {
                        (0..3).for_each(|i| sum[i] += u32::from(p[i]));
                    }
                }
                rgb.extend(sum.map(|s| (s / count) as u8));
            }
        }
        Self { width, height, rgb }
    }

    /// Puts pictures on one sheet, row by row from the top left.
    pub fn sheet(pictures: &[Picture], columns: usize, width: usize) -> Self {
        const GAP: usize = 8;
        let small: Vec<Self> = pictures.iter().map(|p| p.shrink(width)).collect();
        let (w, h) = small
            .iter()
            .fold((1, 1), |(w, h), p| (w.max(p.width), h.max(p.height)));
        let (across, down) = (
            columns.min(small.len()).max(1),
            small.len().div_ceil(columns).max(1),
        );
        let (sheet_width, sheet_height) = (across * (w + GAP) + GAP, down * (h + GAP) + GAP);
        let mut rgb = vec![128; sheet_width * sheet_height * 3];
        for (i, p) in small.iter().enumerate() {
            let (left, top) = (GAP + i % columns * (w + GAP), GAP + i / columns * (h + GAP));
            for (y, row) in p.rgb.chunks_exact(p.width * 3).enumerate() {
                rgb[((top + y) * sheet_width + left) * 3..][..row.len()].copy_from_slice(row);
            }
        }
        Self {
            width: sheet_width,
            height: sheet_height,
            rgb,
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_compression(png::Compression::Fast);
        encoder.write_header()?.write_image_data(&self.rgb)?;
        Ok(())
    }
}

/// Saves the screen as it was once it settled, and names the file after the time.
pub fn still(
    folder: &Path,
    at: f64,
    width: usize,
    height: usize,
    bgrx: &[u8],
) -> Result<crate::clip::Still> {
    let path = format!("stills/{at:07.3}.png");
    Picture::from_bgrx(width, height, bgrx).save(&folder.join(&path))?;
    Ok(crate::clip::Still { at, path })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_keeps_pictures_in_order() {
        let plain = |v: u8| Picture {
            width: 40,
            height: 20,
            rgb: vec![v; 40 * 20 * 3],
        };
        let sheet = Picture::sheet(&[plain(10), plain(20), plain(30)], 2, 20);
        assert_eq!((sheet.width, sheet.height), (8 + 2 * 28, 8 + 2 * 18));
        let at = |x: usize, y: usize| sheet.rgb[(y * sheet.width + x) * 3];
        assert_eq!(
            [at(10, 10), at(38, 10), at(10, 28), at(38, 28)],
            [10, 20, 30, 128]
        );
    }
}
