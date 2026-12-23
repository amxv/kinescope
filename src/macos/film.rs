//! Writes pictures that did not come from a display: a page's frames and all stills.
use super::host_now;
use super::movie::Movie;
use super::stream::Sample;
use crate::analyze::Rect;
use crate::canvas::Canvas;
use crate::clip::{Filmed, Still};
use crate::picture::still;
use anyhow::{Context, Result, anyhow, ensure};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    CMSampleBuffer, CMSampleTimingInfo, CMTime, CMVideoFormatDescriptionCreateForImageBuffer,
    kCMTimeInvalid,
};
use objc2_core_video::{
    CVPixelBufferCreate, CVPixelBufferGetBaseAddress, CVPixelBufferGetBytesPerRow,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelFormatType_32BGRA,
};
use std::path::Path;
use std::ptr::NonNull;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

/// Compresses stills beside the recording, which must keep up with the screen.
pub struct Stills {
    sender: Sender<(f64, Vec<u8>)>,
    worker: JoinHandle<Result<Vec<Still>>>,
}

impl Stills {
    pub fn start(folder: &Path, width: usize, height: usize) -> Self {
        let (sender, jobs) = channel::<(f64, Vec<u8>)>();
        let folder = folder.to_owned();
        let worker = std::thread::spawn(move || {
            jobs.iter()
                .map(|(at, pixels)| still(&folder, at, width, height, &pixels))
                .collect()
        });
        Self { sender, worker }
    }

    pub fn save(&self, at: f64, canvas: &Canvas) {
        let _ = self.sender.send((at, canvas.pixels.clone()));
    }

    pub fn finish(self) -> Result<Vec<Still>> {
        drop(self.sender);
        self.worker
            .join()
            .map_err(|_| anyhow!("saving stills crashed"))?
    }
}

pub struct Film {
    movie: Movie,
    stills: Stills,
    /// Second 0 on the clock that the encoder goes by.
    start: f64,
    begun: bool,
}

impl Film {
    pub fn create(folder: &Path, width: usize, height: usize, _: f64) -> Result<Self> {
        Ok(Self {
            movie: Movie::create(&folder.join("video.mp4"), width, height, &[])?,
            stills: Stills::start(folder, width, height),
            start: host_now(),
            begun: false,
        })
    }

    pub fn frame(&mut self, at: f64, canvas: &Canvas, _: &[Rect]) -> Result<()> {
        let sample = sample(self.start + at, canvas)?;
        if self.begun {
            self.movie.push(sample);
        } else {
            self.begun = true;
            self.movie.start(sample, self.start);
        }
        Ok(())
    }

    pub fn still(&mut self, at: f64, canvas: &Canvas) {
        self.stills.save(at, canvas);
    }

    /// Offers a frame again that the encoder had no room for. True if it still waits.
    pub fn behind(&mut self) -> bool {
        self.movie.retry();
        self.movie.behind()
    }

    pub fn finish(self, seconds: f64) -> Result<Filmed> {
        let stills = self.stills.finish()?;
        let (frames, merged) = self.movie.finish(self.start + seconds)?;
        Ok(Filmed {
            frames,
            merged,
            stills,
        })
    }
}

/// Copies the picture into a frame that the encoder takes.
fn sample(at: f64, canvas: &Canvas) -> Result<Sample> {
    unsafe {
        let mut buffer = std::ptr::null_mut();
        CVPixelBufferCreate(
            None,
            canvas.width,
            canvas.height,
            kCVPixelFormatType_32BGRA,
            None,
            NonNull::from(&mut buffer),
        );
        let buffer = CFRetained::from_raw(NonNull::new(buffer).context("no memory for a frame")?);
        let none = CVPixelBufferLockFlags(0);
        ensure!(
            CVPixelBufferLockBaseAddress(&buffer, none) == 0,
            "cannot write a frame"
        );
        let stride = CVPixelBufferGetBytesPerRow(&buffer);
        let base = CVPixelBufferGetBaseAddress(&buffer).cast::<u8>();
        for (y, row) in canvas.pixels.chunks_exact(canvas.width * 4).enumerate() {
            std::ptr::copy_nonoverlapping(row.as_ptr(), base.add(y * stride), row.len());
        }
        CVPixelBufferUnlockBaseAddress(&buffer, none);
        let mut format = std::ptr::null();
        CMVideoFormatDescriptionCreateForImageBuffer(None, &buffer, NonNull::from(&mut format));
        let format = NonNull::new(format.cast_mut()).context("no format for a frame")?;
        let format = CFRetained::from_raw(format);
        let mut timing = CMSampleTimingInfo {
            duration: kCMTimeInvalid,
            presentationTimeStamp: CMTime::with_seconds(at, 1_000_000_000),
            decodeTimeStamp: kCMTimeInvalid,
        };
        let mut sample = std::ptr::null_mut();
        CMSampleBuffer::create_ready_with_image_buffer(
            None,
            &buffer,
            &format,
            NonNull::from(&mut timing),
            NonNull::from(&mut sample),
        );
        let sample = NonNull::new(sample).context("cannot make a frame")?;
        Ok(Sample(CFRetained::from_raw(sample)))
    }
}
