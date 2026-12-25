//! The ScreenCaptureKit stream and what it sends.
use crate::clip::{Audio, Options};
use anyhow::{Context, Result, anyhow, bail};
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_core_foundation::{CFDictionary, CFRetained, CGPoint, CGRect, Type};
use objc2_core_graphics::{
    CGDisplayCopyDisplayMode, CGDisplayMode, CGEvent, CGEventSource, CGEventSourceStateID,
    CGEventType, CGPreflightScreenCaptureAccess, CGRectMakeWithDictionaryRepresentation,
    CGRequestScreenCaptureAccess,
};
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSNumber, NSObject, NSObjectProtocol, NSString,
};
use objc2_screen_capture_kit::{
    SCContentFilter, SCDisplay, SCFrameStatus, SCRunningApplication, SCShareableContent, SCStream,
    SCStreamConfiguration, SCStreamDelegate, SCStreamFrameInfoDirtyRects, SCStreamFrameInfoStatus,
    SCStreamOutput, SCStreamOutputType,
};
use std::sync::mpsc::{Sender, channel};

pub struct Sample(pub CFRetained<CMSampleBuffer>);
// Sample buffers may be used from any thread. The bindings do not say so.
unsafe impl Send for Sample {}

pub enum Message {
    /// Without `dirty`, all of the frame may be new.
    Frame {
        sample: Sample,
        dirty: Option<Vec<CGRect>>,
    },
    Audio(Audio, Sample),
    Click {
        host: f64,
        x: f64,
        y: f64,
        right: bool,
    },
    Failed(String),
    Stop,
}

pub struct Display {
    pub id: u32,
    pub width: usize,
    pub height: usize,
    pub scale: f64,
    pub frame: CGRect,
    pub has_pointer: bool,
    inner: Retained<SCDisplay>,
    apps: Retained<NSArray<SCRunningApplication>>,
}

impl Display {
    pub fn contains(&self, p: CGPoint) -> bool {
        let f = self.frame;
        (f.origin.x..f.origin.x + f.size.width).contains(&p.x)
            && (f.origin.y..f.origin.y + f.size.height).contains(&p.y)
    }

    /// Whether this process is among the apps that can be left out.
    pub fn knows(&self, process: i32) -> bool {
        self.apps
            .iter()
            .any(|a| unsafe { a.processID() } == process)
    }

    fn filter(&self, exclude: Option<i32>) -> Retained<SCContentFilter> {
        let left_out: Vec<_> = self
            .apps
            .iter()
            .filter(|a| Some(unsafe { a.processID() }) == exclude)
            .collect();
        unsafe {
            SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
                SCContentFilter::alloc(),
                &self.inner,
                &NSArray::from_retained_slice(&left_out),
                &NSArray::new(),
            )
        }
    }
}

/// Where the pointer is, from the top left of the first display.
pub fn pointer() -> Option<CGPoint> {
    CGEvent::new(None).map(|e| CGEvent::location(Some(&e)))
}

/// How long ago this last happened. Unlike listening to it, that needs no permission.
pub fn seconds_since(event: CGEventType) -> f64 {
    CGEventSource::seconds_since_last_event_type(CGEventSourceStateID::CombinedSessionState, event)
}

pub fn displays() -> Result<Vec<Display>> {
    if !CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess() {
        bail!(
            "the app that runs kine may not record the screen. Allow it in System Settings, Privacy & Security, \
               Screen & System Audio Recording, and start it again"
        );
    }
    struct Found(
        Retained<NSArray<SCDisplay>>,
        Retained<NSArray<SCRunningApplication>>,
    );
    unsafe impl Send for Found {}
    let (sender, receiver) = channel();
    let done = RcBlock::new(
        move |content: *mut SCShareableContent, error: *mut NSError| {
            let result = match unsafe { content.as_ref() } {
                Some(content) => Ok(unsafe { Found(content.displays(), content.applications()) }),
                None => Err(text(error)),
            };
            let _ = sender.send(result);
        },
    );
    unsafe { SCShareableContent::getShareableContentWithCompletionHandler(&done) };
    let found = receiver
        .recv()?
        .map_err(|e| anyhow!("cannot list the displays: {e}"))?;
    let pointer = pointer();
    Ok(found
        .0
        .iter()
        .map(|d| {
            let (id, frame) = unsafe { (d.displayID(), d.frame()) };
            let points = frame.size.width.max(1.0);
            let mode = CGDisplayCopyDisplayMode(id);
            let pixels = mode.map_or(points, |m| CGDisplayMode::pixel_width(Some(&m)) as f64);
            // Hardware H.264 ends at 4096 pixels.
            let scale = pixels.min(4096.0) / points;
            let even = |v: f64| (v * scale).round() as usize & !1;
            let mut display = Display {
                id,
                width: even(frame.size.width),
                height: even(frame.size.height),
                scale,
                frame,
                has_pointer: false,
                inner: d,
                apps: found.1.clone(),
            };
            display.has_pointer = pointer.is_some_and(|p| display.contains(p));
            display
        })
        .collect())
}

pub fn text(error: *mut NSError) -> String {
    unsafe { error.as_ref() }.map_or_else(
        || "unknown error".into(),
        |e| e.localizedDescription().to_string(),
    )
}

define_class!(
    #[unsafe(super(NSObject))]
    #[ivars = Sender<Message>]
    struct Receiver;

    unsafe impl NSObjectProtocol for Receiver {}

    unsafe impl SCStreamOutput for Receiver {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn receive(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            let keep = || Sample(Type::retain(sample));
            let message = match kind {
                SCStreamOutputType::Screen => match inspect(sample) {
                    Some(dirty) => Message::Frame { sample: keep(), dirty },
                    None => return,
                },
                SCStreamOutputType::Audio => Message::Audio(Audio::System, keep()),
                _ => Message::Audio(Audio::Microphone, keep()),
            };
            let _ = self.ivars().send(message);
        }
    }

    unsafe impl SCStreamDelegate for Receiver {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: &SCStream, error: &NSError) {
            let _ = self.ivars().send(Message::Failed(error.localizedDescription().to_string()));
        }
    }
);

/// None for a frame without a new picture, otherwise the changed areas if they are known.
fn inspect(sample: &CMSampleBuffer) -> Option<Option<Vec<CGRect>>> {
    let list = unsafe { sample.sample_attachments_array(false) }?;
    // Core Foundation and Foundation collections are the same objects.
    let list: &NSArray<NSDictionary<NSString, AnyObject>> =
        unsafe { &*CFRetained::as_ptr(&list).as_ptr().cast() };
    let info = list.firstObject()?;
    let status = info
        .objectForKey(unsafe { SCStreamFrameInfoStatus })?
        .downcast::<NSNumber>()
        .ok()?;
    if status.integerValue() != SCFrameStatus::Complete.0 {
        return None;
    }
    let areas = info
        .objectForKey(unsafe { SCStreamFrameInfoDirtyRects })
        .and_then(|a| a.downcast::<NSArray>().ok());
    Some(areas.and_then(|areas| {
        areas
            .iter()
            .map(|a| {
                let entry = a.downcast::<NSDictionary>().ok()?;
                let entry: &CFDictionary = unsafe { &*Retained::as_ptr(&entry).cast() };
                let mut r = CGRect::default();
                unsafe { CGRectMakeWithDictionaryRepresentation(Some(entry), &mut r) }.then_some(r)
            })
            .collect()
    }))
}

pub struct Stream {
    stream: Retained<SCStream>,
    _receiver: Retained<Receiver>,
    /// When macOS let the recording begin, on the host clock.
    pub started_at: f64,
}

impl Stream {
    pub fn start(display: &Display, options: &Options, sender: Sender<Message>) -> Result<Self> {
        let receiver = Receiver::alloc().set_ivars(sender);
        let receiver: Retained<Receiver> = unsafe { msg_send![super(receiver), init] };
        let queue = DispatchQueue::new("kinescope.capture", None);
        let stream = unsafe {
            let filter = display.filter(options.exclude);
            let c = SCStreamConfiguration::new();
            c.setWidth(display.width);
            c.setHeight(display.height);
            // Another display is fitted into the size of the first.
            c.setScalesToFit(options.follow);
            // A cap near the display's own rate would skip every other frame, so there is none by default.
            c.setMinimumFrameInterval(CMTime::with_seconds(
                options.max_fps.map_or(0.0, |f| 1.0 / f),
                1_000_000,
            ));
            c.setPixelFormat(u32::from_be_bytes(*b"BGRA"));
            c.setQueueDepth(8);
            // The pointer would look like a change everywhere it goes.
            c.setShowsCursor(false);
            c.setCapturesAudio(options.audio.contains(&Audio::System));
            c.setCaptureMicrophone(options.audio.contains(&Audio::Microphone));
            c.setSampleRate(48_000);
            c.setChannelCount(2);
            let delegate = ProtocolObject::from_ref(&*receiver);
            SCStream::initWithFilter_configuration_delegate(
                SCStream::alloc(),
                &filter,
                &c,
                Some(delegate),
            )
        };
        let mut kinds = vec![SCStreamOutputType::Screen];
        kinds.extend(options.audio.iter().map(|a| match a {
            Audio::System => SCStreamOutputType::Audio,
            Audio::Microphone => SCStreamOutputType::Microphone,
        }));
        for kind in kinds {
            unsafe {
                stream.addStreamOutput_type_sampleHandlerQueue_error(
                    ProtocolObject::from_ref(&*receiver),
                    kind,
                    Some(&queue),
                )
            }
            .map_err(|e| anyhow!("{}", e.localizedDescription()))?;
        }
        let (sender, started) = channel();
        let done = RcBlock::new(move |error: *mut NSError| {
            let _ = sender.send(if error.is_null() {
                Ok(())
            } else {
                Err(text(error))
            });
        });
        unsafe { stream.startCaptureWithCompletionHandler(Some(&done)) };
        started
            .recv()?
            .map_err(|e| anyhow!(e))
            .context("cannot start recording")?;
        Ok(Self {
            stream,
            _receiver: receiver,
            started_at: super::host_now(),
        })
    }

    /// Goes on with another display, in the same size.
    pub fn show(&self, display: &Display, exclude: Option<i32>) -> Result<()> {
        let (sender, done) = channel();
        let answer = RcBlock::new(move |error: *mut NSError| {
            let _ = sender.send(if error.is_null() {
                Ok(())
            } else {
                Err(text(error))
            });
        });
        unsafe {
            self.stream
                .updateContentFilter_completionHandler(&display.filter(exclude), Some(&answer))
        };
        done.recv_timeout(std::time::Duration::from_secs(5))?
            .map_err(|e| anyhow!(e))
    }

    pub fn stop(self) {
        let (sender, stopped) = channel();
        let done = RcBlock::new(move |_: *mut NSError| {
            let _ = sender.send(());
        });
        unsafe { self.stream.stopCaptureWithCompletionHandler(Some(&done)) };
        let _ = stopped.recv_timeout(std::time::Duration::from_secs(5));
    }
}
