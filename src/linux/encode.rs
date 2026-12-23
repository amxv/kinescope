//! Paints changed tiles onto a YUV picture and encodes it.
use super::capture::{Message, Update};
use super::mp4::Writer;
use crate::clip::Still;
use crate::picture::still;
use anyhow::{Context, Result};
use openh264::OpenH264API;
use openh264::encoder::{
    BitRate, Complexity, Encoder, EncoderConfig, FrameRate, FrameType, IntraFramePeriod,
    RateControlMode, UsageType, VuiConfig,
};
use openh264::formats::YUVSource;
use std::path::Path;
use std::sync::mpsc::Receiver;

struct Yuv {
    width: usize,
    height: usize,
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

impl YUVSource for Yuv {
    fn dimensions(&self) -> (usize, usize) {
        (self.width, self.height)
    }
    fn strides(&self) -> (usize, usize, usize) {
        (self.width, self.width / 2, self.width / 2)
    }
    fn y(&self) -> &[u8] {
        &self.y
    }
    fn u(&self) -> &[u8] {
        &self.u
    }
    fn v(&self) -> &[u8] {
        &self.v
    }
}

impl Yuv {
    /// BT.709, limited range. Tiles start on even pixels and have even sizes.
    fn paint(&mut self, update: &Update) {
        let mut at = 0;
        for t in &update.tiles {
            let pixels = &update.pixels[at..at + t.w * t.h * 4];
            at += pixels.len();
            for (r, row) in pixels.chunks_exact(t.w * 4).enumerate() {
                let line = (t.y + r) * self.width + t.x;
                for (out, p) in self.y[line..line + t.w]
                    .iter_mut()
                    .zip(row.as_chunks::<4>().0)
                {
                    let (b, g, r) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
                    *out = (((47 * r + 157 * g + 16 * b + 128) >> 8) + 16) as u8;
                }
            }
            for (r, rows) in pixels.chunks_exact(t.w * 8).enumerate() {
                let (top, bottom) = rows.split_at(t.w * 4);
                let line = (t.y / 2 + r) * (self.width / 2) + t.x / 2;
                for (c, (a, b)) in top
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .zip(bottom.as_chunks::<8>().0)
                    .enumerate()
                {
                    let sum = |i: usize| {
                        i32::from(a[i])
                            + i32::from(a[i + 4])
                            + i32::from(b[i])
                            + i32::from(b[i + 4])
                    };
                    let (b, g, r) = (sum(0), sum(1), sum(2));
                    self.u[line + c] = (((-26 * r - 86 * g + 112 * b + 512) >> 10) + 128) as u8;
                    self.v[line + c] = (((112 * r - 102 * g - 10 * b + 512) >> 10) + 128) as u8;
                }
            }
        }
    }
}

#[derive(Default)]
pub struct Encoded {
    pub frames: usize,
    /// Changes that were painted together with the next one because encoding fell behind.
    pub merged: usize,
    pub stills: Vec<Still>,
}

pub struct Video {
    encoder: Encoder,
    picture: Yuv,
    writer: Writer,
    out: Encoded,
}

impl Video {
    pub fn create(folder: &Path, width: usize, height: usize, max_fps: f64) -> Result<Self> {
        let config = EncoderConfig::new()
            // The screen content mode took twice the time per frame for the same size.
            .usage_type(UsageType::CameraVideoRealTime)
            .rate_control_mode(RateControlMode::Off)
            .bitrate(BitRate::from_bps(20_000_000))
            .max_frame_rate(FrameRate::from_hz(max_fps as f32))
            .complexity(Complexity::Low)
            .skip_frames(false)
            .scene_change_detect(false)
            .background_detection(false)
            .adaptive_quantization(false)
            .intra_frame_period(IntraFramePeriod::from_num_frames(600))
            .num_threads(2)
            .vui(VuiConfig::bt709());
        Ok(Self {
            encoder: Encoder::with_api_config(OpenH264API::from_source(), config)?,
            picture: Yuv {
                width,
                height,
                y: vec![16; width * height],
                u: vec![128; width * height / 4],
                v: vec![128; width * height / 4],
            },
            writer: Writer::create(&folder.join("video.mp4"), width as u16, height as u16)?,
            out: Encoded::default(),
        })
    }

    /// Encodes until the sender is gone. `behind` tells whether more frames wait than should.
    pub fn run(
        mut self,
        folder: &Path,
        messages: Receiver<Message>,
        behind: impl Fn() -> bool,
    ) -> Result<(Encoded, Writer)> {
        let mut pending = None;
        let mut data = vec![];
        for message in &messages {
            match message {
                Message::Update(update) => {
                    self.picture.paint(&update);
                    if behind() {
                        self.out.merged += 1;
                        pending = Some(update.at);
                        continue;
                    }
                    pending = None;
                    self.encode(update.at, &mut data)?;
                }
                Message::Still { at, pixels } => {
                    self.out.stills.push(still(
                        folder,
                        at,
                        self.picture.width,
                        self.picture.height,
                        &pixels,
                    )?);
                }
            }
        }
        if let Some(at) = pending {
            self.encode(at, &mut data)?;
        }
        Ok((self.out, self.writer))
    }

    fn encode(&mut self, at: f64, data: &mut Vec<u8>) -> Result<()> {
        let stream = self
            .encoder
            .encode(&self.picture)
            .context("the encoder failed")?;
        data.clear();
        stream.write_vec(data);
        self.writer
            .push(data, at, matches!(stream.frame_type(), FrameType::IDR))?;
        self.out.frames += 1;
        Ok(())
    }
}
