//! Follows the pointer while a recording runs. Asking where it is needs no permission, which
//! listening to it does. macOS also tells how long ago it moved, but only seconds late.
use super::host_now;
use super::stream::{Message, pointer};
use objc2_core_graphics::{CGEventSource, CGEventSourceStateID, CGMouseButton};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::Duration;

/// Screens show at most 120 pictures in a second.
const LOOK: Duration = Duration::from_millis(8);

pub struct Follow(Arc<AtomicBool>);

pub fn follow(sender: Sender<Message>) -> Follow {
    let done = Arc::new(AtomicBool::new(false));
    std::thread::spawn({
        let done = done.clone();
        move || {
            let (mut last, mut held) = (pointer(), true);
            while !done.load(Ordering::Relaxed) {
                std::thread::sleep(LOOK);
                let down = CGEventSource::button_state(
                    CGEventSourceStateID::CombinedSessionState,
                    CGMouseButton::Left,
                );
                let (now, pressed) = (pointer(), down && !held);
                if let Some(at) = now
                    && (now != last || pressed)
                {
                    let host = host_now();
                    let _ = sender.send(Message::Pointer { host, at, pressed });
                }
                (last, held) = (now, down);
            }
        }
    });
    Follow(done)
}

impl Follow {
    pub fn stop(self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
