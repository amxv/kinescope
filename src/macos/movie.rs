//! Writes the MP4 with the Mac's hardware encoder, and reads single frames back.
use super::host_now;
use super::stream::Sample;
use crate::clip::Audio;
use crate::picture::Picture;
use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_av_foundation::*;
use objc2_avf_audio::{AVEncoderBitRateKey, AVFormatIDKey, AVNumberOfChannelsKey, AVSampleRateKey};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext, CGImage};
use objc2_core_media::CMTime;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use std::path::Path;
use std::sync::mpsc::channel;

pub struct Movie {
    writer: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    audio: Vec<(Audio, Retained<AVAssetWriterInput>)>,
    /// The newest frame that the encoder had no room for.
    pending: Option<Sample>,
    frames: usize,
    merged: usize,
}

// It is used by one thread at a time.
unsafe impl Send for Movie {}

type Settings = NSDictionary<NSString, AnyObject>;

fn settings(pairs: &[(&NSString, &AnyObject)]) -> Retained<Settings> {
    let (keys, values): (Vec<_>, Vec<_>) = pairs.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

fn key(name: Option<&NSString>) -> Result<&NSString> {
    name.context("this version of macOS lacks a video setting")
}

impl Movie {
    /// Ready to write. This takes a few tenths of a second, in which the encoders are set up.
    pub fn create(path: &Path, width: usize, height: usize, audio: &[Audio]) -> Result<Self> {
        let number = |v: f64| NSNumber::new_f64(v);
        let whole = |v: usize| NSNumber::new_usize(v);
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(
                path.to_str().context("the path is not valid text")?,
            ));
            let kind = AVFileTypeMPEG4.context("no MP4 support")?;
            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, kind)
                .map_err(|e| anyhow!("cannot create the video: {}", e.localizedDescription()))?;
            // A recording that is cut off stays readable up to the last few seconds.
            writer.setMovieFragmentInterval(CMTime::with_seconds(5.0, 600));
            let compression = settings(&[
                (key(AVVideoQualityKey)?, &number(0.65)),
                (key(AVVideoMaxKeyFrameIntervalDurationKey)?, &number(10.0)),
                (
                    key(AVVideoAllowFrameReorderingKey)?,
                    &NSNumber::new_bool(false),
                ),
            ]);
            let video = settings(&[
                (key(AVVideoCodecKey)?, key(AVVideoCodecTypeH264)?),
                (key(AVVideoWidthKey)?, &whole(width)),
                (key(AVVideoHeightKey)?, &whole(height)),
                (key(AVVideoCompressionPropertiesKey)?, &compression),
            ]);
            let add = |media, settings: &Settings| -> Result<Retained<AVAssetWriterInput>> {
                let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(
                    media,
                    Some(settings),
                );
                input.setExpectsMediaDataInRealTime(true);
                if !writer.canAddInput(&input) {
                    bail!("the video cannot hold this kind of track");
                }
                writer.addInput(&input);
                Ok(input)
            };
            let video = add(AVMediaTypeVideo.context("no video support")?, &video)?;
            let audio = audio
                .iter()
                .map(|&kind| {
                    let channels = if kind == Audio::System { 2 } else { 1 };
                    let sound = settings(&[
                        (
                            key(AVFormatIDKey)?,
                            &whole(u32::from_be_bytes(*b"aac ") as usize),
                        ),
                        (key(AVSampleRateKey)?, &number(48_000.0)),
                        (key(AVNumberOfChannelsKey)?, &whole(channels)),
                        (key(AVEncoderBitRateKey)?, &whole(channels * 64_000)),
                    ]);
                    Ok((
                        kind,
                        add(AVMediaTypeAudio.context("no audio support")?, &sound)?,
                    ))
                })
                .collect::<Result<_>>()?;
            let movie = Self {
                writer,
                video,
                audio,
                pending: None,
                frames: 0,
                merged: 0,
            };
            if !movie.writer.startWriting() {
                bail!("cannot write the video: {}", movie.why());
            }
            Ok(movie)
        }
    }

    /// Second 0 of the video is `at` on the host clock, which may be after the first frame came.
    pub fn start(&mut self, first: Sample, at: f64) {
        unsafe {
            self.writer
                .startSessionAtSourceTime(CMTime::with_seconds(at, 1_000_000_000))
        };
        self.push(first);
    }

    pub fn push(&mut self, sample: Sample) {
        if self.pending.replace(sample).is_some() {
            self.merged += 1;
        }
        self.retry();
    }

    pub fn retry(&mut self) {
        if self.pending.is_some()
            && unsafe { self.video.isReadyForMoreMediaData() }
            && let Some(sample) = self.pending.take()
            && unsafe { self.video.appendSampleBuffer(&sample.0) }
        {
            self.frames += 1;
        }
    }

    pub fn behind(&self) -> bool {
        self.pending.is_some()
    }

    fn ready(&self, kind: Audio) -> Option<&AVAssetWriterInput> {
        let (_, input) = self.audio.iter().find(|(k, _)| *k == kind)?;
        unsafe { input.isReadyForMoreMediaData() }.then_some(input)
    }

    /// Whether the encoder has room for this kind of sound.
    pub fn takes(&self, kind: Audio) -> bool {
        self.ready(kind).is_some()
    }

    pub fn push_audio(&self, kind: Audio, sample: &Sample) {
        if let Some(input) = self.ready(kind) {
            unsafe { input.appendSampleBuffer(&sample.0) };
        }
    }

    fn why(&self) -> String {
        unsafe { self.writer.error() }.map_or_else(
            || "unknown error".into(),
            |e| e.localizedDescription().to_string(),
        )
    }

    pub fn finish(mut self, end: f64) -> Result<(usize, usize)> {
        let limit = host_now() + 2.0;
        while self.behind() && host_now() < limit {
            std::thread::sleep(std::time::Duration::from_millis(5));
            self.retry();
        }
        let (sender, done) = channel();
        let finished = RcBlock::new(move || {
            let _ = sender.send(());
        });
        unsafe {
            self.video.markAsFinished();
            self.audio
                .iter()
                .for_each(|(_, input)| input.markAsFinished());
            self.writer
                .endSessionAtSourceTime(CMTime::with_seconds(end, 1_000_000_000));
            self.writer.finishWritingWithCompletionHandler(&finished);
        }
        done.recv()?;
        if unsafe { self.writer.status() } != AVAssetWriterStatus::Completed {
            bail!("the video could not be finished: {}", self.why());
        }
        Ok((self.frames, self.merged))
    }
}

pub fn frame(video: &Path, at: f64) -> Result<Picture> {
    let image = unsafe {
        let url = NSURL::fileURLWithPath(&NSString::from_str(
            video.to_str().context("the path is not valid text")?,
        ));
        let asset = AVURLAsset::URLAssetWithURL_options(&url, None);
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        generator.setRequestedTimeToleranceBefore(CMTime::new(0, 1));
        generator.setRequestedTimeToleranceAfter(CMTime::new(0, 1));
        #[allow(deprecated)]
        generator
            .copyCGImageAtTime_actualTime_error(
                CMTime::with_seconds(at, 600_000),
                std::ptr::null_mut(),
            )
            .map_err(|e| {
                anyhow!(
                    "the clip has no frame at that time: {}",
                    e.localizedDescription()
                )
            })?
    };
    let (width, height) = (CGImage::width(Some(&image)), CGImage::height(Some(&image)));
    let mut pixels = vec![0u8; width * height * 4];
    let space = CGColorSpace::new_device_rgb().context("no colour space")?;
    // Premultiplied first, 32-bit little endian: BGRA in memory.
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            width * 4,
            Some(&space),
            2 | (2 << 12),
        )
    }
    .context("cannot draw the frame")?;
    let all = CGRect::new(
        CGPoint::new(0.0, 0.0),
        CGSize::new(width as f64, height as f64),
    );
    CGContext::draw_image(Some(&context), all, Some(&image));
    drop(context);
    Ok(Picture::from_bgrx(width, height, &pixels))
}
