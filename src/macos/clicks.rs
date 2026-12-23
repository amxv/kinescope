//! Notes where the user clicks. It only listens, and only while a recording runs.
use super::host_now;
use super::stream::Message;
use objc2_core_foundation::{CFMachPort, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGEvent, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventTapProxy,
    CGEventType, CGPreflightListenEventAccess,
};
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc::{Sender, channel};

pub struct Watch(Option<Loop>);

struct Loop(objc2_core_foundation::CFRetained<CFRunLoop>);
// CFRunLoopStop may be called from any thread.
unsafe impl Send for Loop {}

unsafe extern "C-unwind" fn heard(
    _: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    to: *mut c_void,
) -> *mut CGEvent {
    let sender = unsafe { &*to.cast::<Sender<Message>>() };
    if kind == CGEventType::LeftMouseDown || kind == CGEventType::RightMouseDown {
        let at = CGEvent::location(Some(unsafe { event.as_ref() }));
        let _ = sender.send(Message::Click {
            host: host_now(),
            x: at.x,
            y: at.y,
            right: kind == CGEventType::RightMouseDown,
        });
    }
    event.as_ptr()
}

/// Without permission to listen, a clip simply has no clicks. kine never asks for it, because
/// macOS would interrupt the user with a warning about controlling the computer.
pub fn watch(sender: Sender<Message>) -> Watch {
    if !CGPreflightListenEventAccess() {
        return Watch(None);
    }
    let (started, wait) = channel();
    std::thread::spawn(move || {
        let sender = Box::new(sender);
        let mask = (1u64 << CGEventType::LeftMouseDown.0) | (1u64 << CGEventType::RightMouseDown.0);
        let tap = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::TailAppendEventTap,
                CGEventTapOptions::ListenOnly,
                mask,
                Some(heard),
                std::ptr::from_ref(&*sender).cast_mut().cast(),
            )
        };
        let source = tap
            .as_ref()
            .and_then(|t| CFMachPort::new_run_loop_source(None, Some(t), 0));
        let (Some(tap), Some(source), Some(run_loop)) = (tap, source, CFRunLoop::current()) else {
            let _ = started.send(None);
            return;
        };
        run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
        CGEvent::tap_enable(&tap, true);
        let _ = started.send(Some(Loop(run_loop)));
        CFRunLoop::run();
        tap.invalidate();
    });
    Watch(wait.recv().ok().flatten())
}

impl Watch {
    pub fn stop(self) {
        if let Some(run_loop) = self.0 {
            run_loop.0.stop();
        }
    }
}
