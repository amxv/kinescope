//! Saves pictures as PNG.
use anyhow::Result;
use std::path::Path;

pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

impl Picture {
    pub fn from_bgrx(width: usize, height: usize, pixels: &[u8]) -> Self {
        Self { width, height, rgb: pixels.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect() }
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
pub fn still(folder: &Path, at: f64, width: usize, height: usize, bgrx: &[u8]) -> Result<crate::clip::Still> {
    let path = format!("stills/{at:07.3}.png");
    Picture::from_bgrx(width, height, bgrx).save(&folder.join(&path))?;
    Ok(crate::clip::Still { at, path })
}
