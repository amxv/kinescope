//! The microphone's sound on its way into the video, silent where it was switched off.
use super::host_now;
use super::movie::Movie;
use super::stream::Sample;
use crate::clip::{Audio, Span};
use crate::microphone::{HOLD, Held, Layout, Switch};
use anyhow::{Context, Result, ensure};
use objc2_core_foundation::CFRetained;
use objc2_core_media::{
    CMAudioFormatDescriptionGetStreamBasicDescription,
    CMAudioSampleBufferCreateReadyWithPacketDescriptions, CMBlockBuffer, CMFormatDescription,
    CMTime, kCMBlockBufferAssureMemoryNowFlag,
};
use std::ptr::{NonNull, null, null_mut};
use std::sync::Arc;
use std::time::Duration;

pub struct Voice(Held<Sample>);

impl Voice {
    pub fn new(switch: Arc<Switch>) -> Self {
        Self(Held::new(switch))
    }

    pub fn push(&mut self, sample: Sample) -> Result<()> {
        let layout = layout(&sample)?;
        if let Some(gap) = self.0.missing(layout.start) {
            let silence = layout.between(gap);
            let format = unsafe { sample.0.format_description() };
            let format = format.context("sound without a format")?;
            let start = unsafe { CMTime::with_seconds(gap.start, 1_000_000_000) };
            let data = vec![0; silence.bytes()];
            let filling = make(&data, &format, silence.frames.try_into()?, start)?;
            self.0.push(gap, filling);
        }
        self.0.push(layout.time(), sample);
        Ok(())
    }

    /// Writes what has waited long enough.
    pub fn pass(&mut self, now: f64, movie: &Movie) -> Result<()> {
        while movie.takes(Audio::Microphone)
            && let Some((sample, off)) = self.0.next(now)
        {
            let sample = if off.is_empty() {
                sample
            } else {
                silenced(&sample, &off)?
            };
            movie.push_audio(Audio::Microphone, &sample);
        }
        Ok(())
    }

    /// Writes the rest, once every line about it had the time to arrive.
    pub fn finish(mut self, end: f64, movie: &Movie) -> Result<()> {
        std::thread::sleep(Duration::from_secs_f64((end + HOLD - host_now()).max(0.0)));
        let limit = host_now() + 2.0;
        loop {
            self.pass(f64::INFINITY, movie)?;
            if self.0.is_empty() || host_now() > limit {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

fn layout(sample: &Sample) -> Result<Layout> {
    const FLOAT: u32 = 1;
    const SIGNED: u32 = 4;
    const PLANAR: u32 = 32;
    let format = unsafe { sample.0.format_description() }.context("sound without a format")?;
    let about = unsafe { CMAudioFormatDescriptionGetStreamBasicDescription(&format).as_ref() }
        .context("sound without a format")?;
    ensure!(
        about.mFormatID == u32::from_be_bytes(*b"lpcm")
            && about.mFormatFlags & (FLOAT | SIGNED) != 0
            && about.mSampleRate > 0.0,
        "the microphone's sound has a format that kine can't silence"
    );
    Ok(Layout {
        start: super::seconds(sample),
        rate: about.mSampleRate,
        frames: unsafe { sample.0.num_samples() }.try_into()?,
        frame_bytes: about.mBytesPerFrame as usize,
        planes: if about.mFormatFlags & PLANAR == 0 {
            1
        } else {
            about.mChannelsPerFrame as usize
        },
    })
}

/// A copy, because the system may use the memory of the original elsewhere.
fn silenced(sample: &Sample, off: &[Span]) -> Result<Sample> {
    let layout = layout(sample)?;
    let mut data = bytes(sample)?;
    layout.silence(&mut data, off);
    let (format, frames, time) = unsafe {
        (
            sample.0.format_description(),
            sample.0.num_samples(),
            sample.0.presentation_time_stamp(),
        )
    };
    make(
        &data,
        &*format.context("sound without a format")?,
        frames,
        time,
    )
}

fn make(data: &[u8], format: &CMFormatDescription, frames: isize, time: CMTime) -> Result<Sample> {
    unsafe {
        let mut block = null_mut();
        let status = CMBlockBuffer::create_with_memory_block(
            None,
            null_mut(),
            data.len(),
            None,
            null(),
            0,
            data.len(),
            kCMBlockBufferAssureMemoryNowFlag,
            NonNull::from(&mut block),
        );
        let block = NonNull::new(block)
            .filter(|_| status == 0)
            .context("no memory for sound")?;
        let block = CFRetained::from_raw(block);
        let source = NonNull::from(data).cast();
        ensure!(
            CMBlockBuffer::replace_data_bytes(source, &block, 0, data.len()) == 0,
            "cannot write sound"
        );
        let mut copy = null_mut();
        CMAudioSampleBufferCreateReadyWithPacketDescriptions(
            None,
            &block,
            format,
            frames,
            time,
            null(),
            NonNull::from(&mut copy),
        );
        let copy = NonNull::new(copy).context("cannot make sound")?;
        Ok(Sample(CFRetained::from_raw(copy)))
    }
}

fn bytes(sample: &Sample) -> Result<Vec<u8>> {
    unsafe {
        let block = sample.0.data_buffer().context("sound without data")?;
        let mut data = vec![0u8; block.data_length()];
        ensure!(!data.is_empty(), "sound without data");
        let target = NonNull::from(data.as_mut_slice()).cast();
        ensure!(
            block.copy_data_bytes(0, data.len(), target) == 0,
            "cannot read sound"
        );
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_audio_types::AudioStreamBasicDescription;
    use objc2_core_media::CMAudioFormatDescriptionCreate;

    const FRAMES: usize = 480;

    /// 10 ms of a loud tone, as the system delivers them.
    fn sound(time: CMTime, channels: u32) -> Sample {
        let data: Vec<u8> = (0..FRAMES * channels as usize)
            .flat_map(|i| (2.0 + (i as f32 * 0.0576).sin()).to_le_bytes())
            .collect();
        let mut about = AudioStreamBasicDescription {
            mSampleRate: 48_000.0,
            mFormatID: u32::from_be_bytes(*b"lpcm"),
            // Packed floats, one channel after another.
            mFormatFlags: 1 | 8 | 32,
            mBytesPerPacket: 4,
            mFramesPerPacket: 1,
            mBytesPerFrame: 4,
            mChannelsPerFrame: channels,
            mBitsPerChannel: 32,
            mReserved: 0,
        };
        unsafe {
            let mut format = null();
            CMAudioFormatDescriptionCreate(
                None,
                NonNull::from(&mut about),
                0,
                null(),
                0,
                null(),
                None,
                NonNull::from(&mut format),
            );
            let format = CFRetained::from_raw(NonNull::new(format.cast_mut()).unwrap());
            make(&data, &format, FRAMES as isize, time).unwrap()
        }
    }

    #[test]
    fn silences_a_copy_with_the_same_time_and_length() {
        let time = unsafe { CMTime::with_seconds(812_345.25, 1_000_000_000) };
        for channels in [1, 2] {
            let original = sound(time, channels);
            let before = bytes(&original).unwrap();
            let start = layout(&original).unwrap().start;
            let off = [Span {
                start: start + 100.0 / 48_000.0,
                end: start + 300.0 / 48_000.0,
            }];
            let copy = silenced(&original, &off).unwrap();
            assert_eq!(bytes(&original).unwrap(), before);
            let (a, b) = (layout(&original).unwrap(), layout(&copy).unwrap());
            assert_eq!((a.start, a.frames), (b.start, b.frames));
            let after = bytes(&copy).unwrap();
            assert_eq!(after.len(), before.len());
            for (i, (a, b)) in after.chunks(4).zip(before.chunks(4)).enumerate() {
                let silent = (100..300).contains(&(i % FRAMES));
                assert_eq!(a, if silent { &[0; 4] } else { b }, "value {i}");
            }
        }
    }
}
