//! When the pointer moved. The pictures leave it out, but much on a screen reacts to it.
use crate::analyze::Flicker;

/// Something under the pointer reacts to it within this time.
const REACTION: f64 = 0.1;
/// How much later than a picture its movements can be noticed.
const LATE: f64 = 0.03;
/// The same movement can be noticed twice, with times that differ by rounding.
const SAME: f64 = 0.002;

#[derive(Default)]
pub struct Pointer {
    moves: Vec<f64>,
    downs: Vec<f64>,
}

impl Pointer {
    pub fn moved(&mut self, at: f64) {
        add(&mut self.moves, at);
    }

    pub fn pressed(&mut self, at: f64) {
        add(&mut self.downs, at);
    }

    /// Whether this can be something that lit up as the pointer came and went out as it moved on.
    /// It takes two movements. After only one, as when a tool goes to a button and clicks it, or
    /// after a click, it is a flicker.
    pub fn passed(&self, f: &Flicker) -> bool {
        let end = f.at + f.seconds;
        let next =
            |times: &[f64], from: f64| times.get(times.partition_point(|t| *t < from)).copied();
        next(&self.moves, f.at - REACTION).is_some_and(|came| {
            came <= f.at + LATE
                && next(&self.moves, f.at.max(came + SAME)).is_some_and(|left| left <= end + LATE)
        }) && next(&self.downs, f.at - REACTION).is_none_or(|down| down > end)
    }
}

fn add(times: &mut Vec<f64>, at: f64) {
    if times.last().is_none_or(|last| at > last + SAME) {
        times.push(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analyze::Rect;

    #[test]
    fn only_what_shows_while_the_pointer_passes_is_hovered() {
        let pointer = |moves: &[f64], downs: &[f64]| {
            let mut p = Pointer::default();
            moves.iter().for_each(|at| p.moved(*at));
            downs.iter().for_each(|at| p.pressed(*at));
            p
        };
        let f = Flicker {
            at: 1.0,
            seconds: 0.05,
            area: Rect {
                x: 0,
                y: 0,
                w: 64,
                h: 32,
            },
            on: None,
        };
        assert!(pointer(&[0.95, 1.0, 1.04], &[]).passed(&f));
        // Noticed only with the pictures that show it.
        assert!(pointer(&[0.2, 1.01, 1.06], &[]).passed(&f));
        // It rested, came only once, or stopped before.
        assert!(!pointer(&[], &[]).passed(&f));
        assert!(!pointer(&[0.99, 0.9905], &[]).passed(&f));
        assert!(!pointer(&[0.92, 0.95, 0.98], &[]).passed(&f));
        // It began to move only afterwards.
        assert!(!pointer(&[1.04, 1.06], &[]).passed(&f));
        // A click did it.
        assert!(!pointer(&[0.95, 1.0, 1.04], &[0.97]).passed(&f));
    }
}
