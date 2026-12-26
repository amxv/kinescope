//! Switches the microphone off and on while it is recorded, by lines such as `microphone off 8123.45`.
//! Nothing said while it is off may get into a file, so in doubt every rule here is for silence.
use crate::clip::Span;
use std::collections::VecDeque;
use std::io::BufRead;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How long sound waits before it is encoded, because a line arrives a little after its moment.
pub const HOLD: f64 = 0.1;

/// Less than this between two pieces of sound is only inexact.
const GAP: f64 = 0.002;

/// Seconds on the clock that sound and pictures have their times from: on a Mac the host clock.
pub fn clock() -> f64 {
    #[cfg(target_os = "macos")]
    const CLOCK: libc::clockid_t = libc::CLOCK_UPTIME_RAW;
    #[cfg(not(target_os = "macos"))]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
    let mut time: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(CLOCK, &mut time) };
    time.tv_sec as f64 + time.tv_nsec as f64 / 1e9
}

/// What the lines asked for so far. Read when sound is encoded, not in the order of arrival: a
/// recorder that fell behind has old sound in its queue, and a line must not wait behind that.
#[derive(Default)]
pub struct Switch(Mutex<Turns>);

#[derive(Default)]
struct Turns {
    /// Off, on, off and so on, in the order of time.
    list: Vec<Turn>,
    /// The sound up to here was given to the encoder and can't change any more.
    passed: f64,
}

struct Turn {
    at: f64,
    off: bool,
}

impl Turns {
    fn off(&self, from: f64, to: f64) -> Vec<Span> {
        let ends = self.list.iter().skip(1).map(|t| t.at).chain([to]);
        self.list
            .iter()
            .zip(ends)
            .filter(|(turn, _)| turn.off)
            .map(|(turn, end)| Span {
                start: turn.at.max(from),
                end: end.min(to),
            })
            .filter(|s| s.start < s.end)
            .collect()
    }
}

impl Switch {
    fn turns(&self) -> MutexGuard<'_, Turns> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Follows the lines on stdin until it ends, which means nothing for the recording.
    pub fn listen(self: &Arc<Self>) {
        let switch = self.clone();
        std::thread::spawn(move || switch.read(std::io::stdin().lock(), clock));
    }

    fn read(&self, mut input: impl BufRead, now: impl Fn() -> f64) {
        let mut line = vec![];
        while input.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
            let whole = line.ends_with(b"\n");
            if let Some(note) = self.take(String::from_utf8_lossy(&line).trim(), whole, now()) {
                eprintln!("kine: {note}");
            }
            line.clear();
        }
    }

    /// Does what a line says, and returns what is to be said about it.
    fn take(&self, line: &str, whole: bool, now: f64) -> Option<String> {
        let words: Vec<_> = line.split_whitespace().collect();
        let (off, asked) = match words[..] {
            ["microphone", "off", at] => (true, at),
            // The time in a line that was cut off can be too early.
            ["microphone", "on", at] if whole => (false, at),
            _ => return Some(format!("ignored the line {line:?}")),
        };
        let Some(asked) = asked.parse().ok().filter(|at: &f64| at.is_finite()) else {
            return Some(format!("ignored the line {line:?}, its time is no number"));
        };
        let mut turns = self.turns();
        let mut at = asked.max(turns.passed);
        if off {
            // Nobody switches it off in the future. A wrong clock must not leave it on.
            at = at.min(now.max(turns.passed));
            while turns.list.last().is_some_and(|t| t.at >= at) {
                turns.list.pop();
            }
        } else if let Some(last) = turns.list.last() {
            at = at.max(last.at);
        }
        if turns.list.last().is_some_and(|t| t.off) == off {
            return None;
        }
        turns.list.push(Turn { at, off });
        let word = if off { "off" } else { "on" };
        ((at - asked).abs() > 0.001).then(|| {
            format!("the microphone goes {word} at {at:.3} instead, after the line {line:?}")
        })
    }

    /// When it was off, in seconds since `start`.
    pub fn spans(&self, start: f64, end: f64) -> Vec<Span> {
        let mut spans = self.turns().off(start, end);
        for s in &mut spans {
            s.start -= start;
            s.end -= start;
        }
        spans
    }
}

/// Sound that waits to be encoded.
pub struct Held<T> {
    switch: Arc<Switch>,
    queue: VecDeque<(Span, T)>,
    /// Up to when there was sound.
    end: Option<f64>,
}

impl<T> Held<T> {
    pub fn new(switch: Arc<Switch>) -> Self {
        Self {
            switch,
            queue: VecDeque::new(),
            end: None,
        }
    }

    /// What is missing before sound that starts then. A busy system skips some, and the encoder
    /// closes the gap, so that all that follows would come too early.
    pub fn missing(&self, start: f64) -> Option<Span> {
        let end = self.end?;
        (start - end > GAP).then_some(Span {
            start: end,
            end: start,
        })
    }

    pub fn push(&mut self, time: Span, sound: T) {
        self.end = Some(time.end);
        self.queue.push_back((time, sound));
    }

    /// The next sound that has waited long enough, and where it must be silent. No later line
    /// changes that.
    pub fn next(&mut self, now: f64) -> Option<(T, Vec<Span>)> {
        self.queue.front().filter(|(t, _)| t.end + HOLD <= now)?;
        let (time, sound) = self.queue.pop_front()?;
        let mut turns = self.switch.turns();
        turns.passed = turns.passed.max(time.end);
        Some((sound, turns.off(time.start, time.end)))
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }
}

/// How the samples of a piece of sound lie in memory. All zeros are silence.
pub struct Layout {
    /// The time of the first frame.
    pub start: f64,
    pub rate: f64,
    pub frames: usize,
    pub frame_bytes: usize,
    /// More than one if the channels lie one after another.
    pub planes: usize,
}

impl Layout {
    pub fn time(&self) -> Span {
        Span {
            start: self.start,
            end: self.start + self.frames as f64 / self.rate,
        }
    }

    pub fn bytes(&self) -> usize {
        self.frames * self.frame_bytes * self.planes
    }

    /// The same for another stretch of time.
    pub fn between(&self, time: Span) -> Self {
        Self {
            start: time.start,
            frames: ((time.end - time.start) * self.rate).round() as usize,
            ..*self
        }
    }

    pub fn silence(&self, data: &mut [u8], off: &[Span]) {
        let plane = self.frames * self.frame_bytes;
        if plane == 0 || data.len() != self.bytes() {
            // It isn't known which bytes belong to which moment.
            data.fill(0);
            return;
        }
        // The first frame at or after a moment, as far as the clock is exact.
        let byte = |at: f64| {
            let frame = ((at - self.start) * self.rate - 0.001).ceil().max(0.0) as usize;
            frame.min(self.frames) * self.frame_bytes
        };
        for plane in data.chunks_exact_mut(plane) {
            for s in off {
                plane[byte(s.start)..byte(s.end)].fill(0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;
    const BUFFER: usize = 512;
    /// When the recording of the tone starts. Such times are usual on the host clock.
    const START: f64 = 812_345.25;

    fn at(frame: usize) -> f64 {
        START + frame as f64 / RATE
    }

    fn tone(frame: usize) -> f32 {
        // Never exactly 0, so that a silent frame is a silenced one.
        2.0 + (frame as f32 * 0.0576).sin()
    }

    /// Records the tone. Each line arrives when its frame does.
    fn record(frames: usize, lines: &[(usize, String)]) -> (Vec<f32>, Arc<Switch>) {
        record_with_gap(frames, lines, 0..0)
    }

    /// As `record`, but the system skips these buffers.
    fn record_with_gap(
        frames: usize,
        lines: &[(usize, String)],
        skipped: std::ops::Range<usize>,
    ) -> (Vec<f32>, Arc<Switch>) {
        let switch = Arc::new(Switch::default());
        let mut held = Held::new(switch.clone());
        let mut lines = lines.iter().peekable();
        let mut written = vec![];
        let mut write = |(mut data, off): ((Layout, Vec<u8>), Vec<Span>)| {
            data.0.silence(&mut data.1, &off);
            written.extend(data.1.as_chunks().0.iter().map(|b| f32::from_le_bytes(*b)));
        };
        for first in (0..frames).step_by(BUFFER) {
            let count = BUFFER.min(frames - first);
            let arrived = first + count;
            while let Some((_, line)) = lines.next_if(|(when, _)| *when <= arrived) {
                switch.take(line, true, at(arrived));
            }
            let data = (first..arrived)
                .flat_map(|f| tone(f).to_le_bytes())
                .collect();
            if skipped.contains(&(first / BUFFER)) {
                continue;
            }
            let layout = Layout {
                start: at(first),
                rate: RATE,
                frames: count,
                frame_bytes: 4,
                planes: 1,
            };
            if let Some(gap) = held.missing(layout.start) {
                let silence = layout.between(gap);
                let data = vec![0; silence.bytes()];
                held.push(silence.time(), (silence, data));
            }
            held.push(layout.time(), (layout, data));
            while let Some(next) = held.next(at(arrived)) {
                write(next);
            }
        }
        for (_, line) in lines {
            switch.take(line, true, at(frames));
        }
        while let Some(next) = held.next(f64::INFINITY) {
            write(next);
        }
        (written, switch)
    }

    fn line(word: &str, frame: usize) -> String {
        format!("microphone {word} {:.9}", at(frame))
    }

    /// Every frame is there, silent in the ranges and otherwise the tone as it was.
    fn check(written: &[f32], frames: usize, silent: &[(usize, usize)]) {
        assert_eq!(written.len(), frames);
        for (frame, value) in written.iter().enumerate() {
            let expected = if silent
                .iter()
                .any(|(from, to)| (*from..*to).contains(&frame))
            {
                0.0
            } else {
                tone(frame)
            };
            assert_eq!(*value, expected, "frame {frame}");
        }
    }

    #[test]
    fn cuts_inside_a_buffer_and_keeps_length_and_phase() {
        let (off, on) = (10 * BUFFER + 100, 40 * BUFFER + 333);
        // They arrive 50 ms after their moment.
        let lines = [(off + 2400, line("off", off)), (on + 2400, line("on", on))];
        let (written, switch) = record(48_000, &lines);
        check(&written, 48_000, &[(off, on)]);
        let spans = switch.spans(START, at(48_000));
        assert_eq!(spans.len(), 1);
        assert!((spans[0].start - off as f64 / RATE).abs() < 1e-6);
        assert!((spans[0].end - on as f64 / RATE).abs() < 1e-6);
    }

    #[test]
    fn switches_twice_within_one_buffer() {
        let b = 20 * BUFFER;
        let lines = [
            (b + 200, line("off", b + 10)),
            (b + 200, line("on", b + 50)),
            (b + 400, line("off", b + 300)),
            (b + 600, line("on", b + 301)),
        ];
        let (written, switch) = record(48_000, &lines);
        check(&written, 48_000, &[(b + 10, b + 50), (b + 300, b + 301)]);
        assert_eq!(switch.spans(START, at(48_000)).len(), 2);
    }

    #[test]
    fn what_the_system_skipped_is_silent_and_moves_nothing() {
        let (off, on) = (30 * BUFFER + 7, 50 * BUFFER + 9);
        let lines = [(off, line("off", off)), (on, line("on", on))];
        let (written, _) = record_with_gap(48_000, &lines, 10..20);
        check(&written, 48_000, &[(10 * BUFFER, 20 * BUFFER), (off, on)]);
    }

    #[test]
    fn stays_silent_when_it_ends_while_off() {
        let (written, switch) = record(30_000, &[(20_100, line("off", 20_000))]);
        check(&written, 30_000, &[(20_000, 30_000)]);
        let spans = switch.spans(START, at(30_000));
        assert!((spans[0].end - 30_000.0 / RATE).abs() < 1e-6);
        // Also if the line comes only after the last sound.
        let (written, _) = record(30_000, &[(30_100, line("off", 29_000))]);
        check(&written, 30_000, &[(29_000, 30_000)]);
    }

    #[test]
    fn is_off_from_the_beginning() {
        let lines = [(0, format!("microphone off {}", START - 5.0))];
        let (written, switch) = record(4_000, &lines);
        check(&written, 4_000, &[(0, 4_000)]);
        assert_eq!(switch.spans(START, at(4_000))[0].start, 0.0);
    }

    #[test]
    fn a_line_that_comes_too_late_counts_from_the_first_sound_that_still_waits() {
        // A whole second late.
        let (written, switch) = record(96_000, &[(58_000, line("off", 10_000))]);
        let silent = written.iter().position(|v| *v == 0.0).unwrap();
        check(&written, 96_000, &[(silent, 96_000)]);
        assert!(silent > 10_000 && silent <= 58_000 - 4_800);
        // The timeline tells what is in the file, not what was asked for.
        let start = switch.spans(START, at(96_000))[0].start;
        assert!((start - silent as f64 / RATE).abs() < 1e-6);
    }

    #[test]
    fn doubts_are_for_silence() {
        let off = |lines: &[&str]| {
            let switch = Switch::default();
            for line in lines {
                switch.take(line, true, 100.0);
            }
            let spans = switch.spans(0.0, 100.0);
            spans.iter().map(|s| (s.start, s.end)).collect::<Vec<_>>()
        };
        assert_eq!(off(&["microphone on 3"]), []);
        assert_eq!(
            off(&["microphone off 3", "microphone off 5"]),
            [(3.0, 100.0)]
        );
        // An earlier moment than that of the line before.
        assert_eq!(off(&["microphone off 9", "microphone on 8"]), []);
        assert_eq!(
            off(&["microphone off 5", "microphone on 9", "microphone off 7"]),
            [(5.0, 100.0)]
        );
        let switch = Switch::default();
        assert!(switch.take("microphone off 5000", true, 100.0).is_some());
        assert_eq!(switch.spans(0.0, 200.0)[0].start, 100.0);
    }

    #[test]
    fn reads_lines_and_ignores_what_it_does_not_know() {
        let switch = Switch::default();
        let input =
            b"\nmicrophone\nmicrophone off\nmicrophone off soon\nmicrophone off nan\n\xff\xfe\n\
            speaker off 1\nmicrophone off 1 2\nmicrophone off 7.5\r\nmicrophone on 9";
        switch.read(&input[..], || 100.0);
        // The last line was cut off, perhaps from 95.
        let spans = switch.spans(0.0, 100.0);
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].start, spans[0].end), (7.5, 100.0));
    }

    #[test]
    fn silences_every_channel() {
        let mut layout = Layout {
            start: 0.0,
            rate: 10.0,
            frames: 4,
            frame_bytes: 2,
            planes: 2,
        };
        let off = [Span {
            start: 0.1,
            end: 0.3,
        }];
        let mut data = [1u8; 16];
        layout.silence(&mut data, &off);
        assert_eq!(data, [1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1]);
        // Nothing of a layout that isn't understood is kept.
        layout.planes = 3;
        layout.silence(&mut data, &off);
        assert_eq!(data, [0; 16]);
    }
}
