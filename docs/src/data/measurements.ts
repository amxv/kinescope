/** What bench/compare.py and bench/accuracy.py measured. The page draws its charts from this. */

export interface Load {
  screen: string;
  kine: { cpu: number; frames: number };
  ffmpeg60: { cpu: number; frames: number };
  ffmpeg30: { cpu: number; frames: number };
}

/** Percent of one core and stored frames, for 10 seconds. */
export const loads: Load[] = [
  { screen: "Nothing happens", kine: { cpu: 0.3, frames: 1 }, ffmpeg60: { cpu: 63.3, frames: 600 }, ffmpeg30: { cpu: 31.7, frames: 300 } },
  { screen: "A caret blinks", kine: { cpu: 1.6, frames: 21 }, ffmpeg60: { cpu: 63.6, frames: 600 }, ffmpeg30: { cpu: 31.9, frames: 300 } },
  { screen: "A small square moves", kine: { cpu: 19.0, frames: 588 }, ffmpeg60: { cpu: 63.6, frames: 600 }, ffmpeg30: { cpu: 32.0, frames: 300 } },
  { screen: "Every pixel changes", kine: { cpu: 115.5, frames: 570 }, ffmpeg60: { cpu: 78.1, frames: 600 }, ffmpeg30: { cpu: 40.4, frames: 300 } }
];

/** When kine stored a frame of the blinking caret, in seconds. */
export const caret = [
  0, 0.291, 0.792, 1.292, 1.792, 2.293, 2.793, 3.293, 3.794, 4.294, 4.794, 5.295, 5.795, 6.295, 6.795, 7.296, 7.796, 8.296,
  8.796, 9.297, 9.797
];
