//! A minimal MP4 writer and reader for one H.264 track with variable frame times.
use anyhow::{Context, Result, bail};
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

pub const TIMESCALE: u32 = 90_000;

struct Sample {
    size: u32,
    at: u64,
    key: bool,
}

pub struct Writer {
    out: BufWriter<File>,
    width: u16,
    height: u16,
    sps: Vec<u8>,
    pps: Vec<u8>,
    samples: Vec<Sample>,
    bytes: u64,
}

/// ftyp (24) + the 16-byte mdat header.
const DATA_START: u64 = 40;

impl Writer {
    pub fn create(path: &Path, width: u16, height: u16) -> Result<Self> {
        let mut out = BufWriter::with_capacity(1 << 18, File::create_new(path)?);
        out.write_all(&24u32.to_be_bytes())?;
        out.write_all(b"ftypisom\0\0\x02\0isomavc1")?;
        out.write_all(&1u32.to_be_bytes())?;
        out.write_all(b"mdat")?;
        out.write_all(&0u64.to_be_bytes())?;
        Ok(Self {
            out,
            width,
            height,
            sps: vec![],
            pps: vec![],
            samples: vec![],
            bytes: 0,
        })
    }

    /// Adds one Annex B access unit that appears at `seconds`.
    pub fn push(&mut self, annex_b: &[u8], seconds: f64, key: bool) -> Result<()> {
        let mut size = 0u32;
        for nal in nals(annex_b) {
            match nal[0] & 31 {
                7 => self.sps = nal.to_vec(),
                8 => self.pps = nal.to_vec(),
                _ => {
                    self.out.write_all(&(nal.len() as u32).to_be_bytes())?;
                    self.out.write_all(nal)?;
                    size += 4 + nal.len() as u32;
                }
            }
        }
        if size > 0 {
            self.samples.push(Sample {
                size,
                at: (seconds * f64::from(TIMESCALE)) as u64,
                key,
            });
            self.bytes += u64::from(size);
        }
        Ok(())
    }

    pub fn finish(mut self, seconds: f64) -> Result<()> {
        if self.samples.is_empty() || self.sps.len() < 4 {
            bail!("no frame was encoded");
        }
        let end = (seconds * f64::from(TIMESCALE)) as u64;
        let last = self.samples.last().unwrap().at;
        let duration = end.max(last + 1) as u32;
        let moov = self.moov(duration);
        self.out.write_all(&moov)?;
        self.out.seek(SeekFrom::Start(32))?;
        self.out.write_all(&(self.bytes + 16).to_be_bytes())?;
        self.out.flush()?;
        Ok(())
    }

    fn moov(&self, duration: u32) -> Vec<u8> {
        const MATRIX: [u32; 9] = [0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000];
        let (w, h) = (u32::from(self.width), u32::from(self.height));
        let mut mvhd = words(&[0, 0, 0, TIMESCALE, duration, 0x10000, 0x0100_0000, 0, 0]);
        mvhd.extend(words(&MATRIX));
        mvhd.extend(words(&[0, 0, 0, 0, 0, 0, 2]));
        let mut tkhd = words(&[3, 0, 0, 1, 0, duration, 0, 0, 0, 0]);
        tkhd.extend(words(&MATRIX));
        tkhd.extend(words(&[w << 16, h << 16]));
        let mdhd = words(&[0, 0, 0, TIMESCALE, duration, 0x55c4_0000]);
        let hdlr = [
            words(&[0, 0]),
            b"vide".to_vec(),
            words(&[0, 0, 0]),
            b"kine\0".to_vec(),
        ]
        .concat();

        let mut avcc = vec![1, self.sps[1], self.sps[2], self.sps[3], 0xff, 0xe1];
        avcc.extend((self.sps.len() as u16).to_be_bytes());
        avcc.extend(&self.sps);
        avcc.push(1);
        avcc.extend((self.pps.len() as u16).to_be_bytes());
        avcc.extend(&self.pps);
        let mut avc1 = words(&[
            0,
            1,
            0,
            0,
            0,
            0,
            (w << 16) | h,
            0x48_0000,
            0x48_0000,
            0,
            1 << 16,
        ]);
        avc1.extend([0; 30]);
        avc1.extend([0, 0x18, 0xff, 0xff]);
        avc1.extend(boxed(b"avcC", &[avcc]));

        let mut runs: Vec<(u32, u32)> = vec![];
        for (i, s) in self.samples.iter().enumerate() {
            let next = self
                .samples
                .get(i + 1)
                .map_or(u64::from(duration), |n| n.at);
            let delta = (next - s.at) as u32;
            match runs.last_mut() {
                Some(run) if run.1 == delta => run.0 += 1,
                _ => runs.push((1, delta)),
            }
        }
        let mut stts = words(&[0, runs.len() as u32]);
        runs.iter().for_each(|&(n, d)| stts.extend(words(&[n, d])));
        let keys: Vec<u32> = (1..)
            .zip(&self.samples)
            .filter(|(_, s)| s.key)
            .map(|(i, _)| i)
            .collect();
        let mut stss = words(&[0, keys.len() as u32]);
        stss.extend(words(&keys));
        let count = self.samples.len() as u32;
        let mut stsz = words(&[0, 0, count]);
        self.samples
            .iter()
            .for_each(|s| stsz.extend(s.size.to_be_bytes()));
        let stbl = boxed(
            b"stbl",
            &[
                boxed(b"stsd", &[words(&[0, 1]), boxed(b"avc1", &[avc1])]),
                boxed(b"stts", &[stts]),
                boxed(b"stss", &[stss]),
                boxed(b"stsc", &[words(&[0, 1, 1, count, 1])]),
                boxed(b"stsz", &[stsz]),
                boxed(b"stco", &[words(&[0, 1, DATA_START as u32])]),
            ],
        );
        let dinf = boxed(
            b"dinf",
            &[boxed(
                b"dref",
                &[words(&[0, 1]), boxed(b"url ", &[words(&[1])])],
            )],
        );
        let minf = boxed(b"minf", &[boxed(b"vmhd", &[words(&[1, 0, 0])]), dinf, stbl]);
        let mdia = boxed(
            b"mdia",
            &[boxed(b"mdhd", &[mdhd]), boxed(b"hdlr", &[hdlr]), minf],
        );
        boxed(
            b"moov",
            &[
                boxed(b"mvhd", &[mvhd]),
                boxed(b"trak", &[boxed(b"tkhd", &[tkhd]), mdia]),
            ],
        )
    }
}

fn words(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_be_bytes()).collect()
}

fn boxed(kind: &[u8; 4], parts: &[Vec<u8>]) -> Vec<u8> {
    let size = 8 + parts.iter().map(Vec::len).sum::<usize>();
    let mut out = Vec::with_capacity(size);
    out.extend((size as u32).to_be_bytes());
    out.extend(kind);
    parts.iter().for_each(|p| out.extend(p));
    out
}

fn nals(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push((i, i + 3));
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut out = vec![];
    for (n, &(_, begin)) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(data.len(), |s| s.0);
        while end > begin && data[end - 1] == 0 {
            end -= 1;
        }
        if end > begin {
            out.push(&data[begin..end]);
        }
    }
    out
}

/// One decodable unit in Annex B form with its start time.
pub struct Unit {
    pub seconds: f64,
    pub annex_b: Vec<u8>,
}

/// Reads back files that `Writer` made.
pub fn read(path: &Path) -> Result<Vec<Unit>> {
    let mut data = vec![];
    File::open(path)?.read_to_end(&mut data)?;
    let word = |at: usize| -> Result<u32> {
        Ok(u32::from_be_bytes(
            data.get(at..at + 4).context("truncated MP4")?.try_into()?,
        ))
    };
    let moov =
        u64::from_be_bytes(data.get(32..40).context("truncated MP4")?.try_into()?) as usize + 24;
    let find = |kind: &[u8; 4]| -> Result<usize> {
        let tail = data.get(moov..).context("the recording was not finished")?;
        let at = tail
            .windows(4)
            .position(|w| w == kind)
            .context("not a clip made by kine")?;
        Ok(moov + at + 4)
    };
    let avcc = find(b"avcC")? + 6;
    let sps_len = (word(avcc)? >> 16) as usize;
    let sps = &data[avcc + 2..avcc + 2 + sps_len];
    let pps_at = avcc + 3 + sps_len;
    let pps_len = (word(pps_at)? >> 16) as usize;
    let pps = &data[pps_at + 2..pps_at + 2 + pps_len];
    let stts = find(b"stts")? + 4;
    let mut times = vec![];
    let mut now = 0u64;
    for run in 0..word(stts)? as usize {
        let (count, delta) = (word(stts + 4 + run * 8)?, word(stts + 8 + run * 8)?);
        for _ in 0..count {
            times.push(now as f64 / f64::from(TIMESCALE));
            now += u64::from(delta);
        }
    }
    let stsz = find(b"stsz")? + 8;
    let mut at = DATA_START as usize;
    let mut units = vec![];
    for (i, &seconds) in times.iter().enumerate() {
        let end = at + word(stsz + 4 + i * 4)? as usize;
        let mut annex_b = vec![];
        if i == 0 {
            for nal in [sps, pps] {
                annex_b.extend([0, 0, 0, 1]);
                annex_b.extend(nal);
            }
        }
        while at < end {
            let size = word(at)? as usize;
            annex_b.extend([0, 0, 0, 1]);
            annex_b.extend(data.get(at + 4..at + 4 + size).context("truncated MP4")?);
            at += 4 + size;
        }
        units.push(Unit { seconds, annex_b });
    }
    Ok(units)
}
