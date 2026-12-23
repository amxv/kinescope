//! macOS lends an app's screen recording permission to every program inside its bundle, also
//! when something else starts that program. A kine inside an app therefore records only when
//! that app itself started it.
use anyhow::{Result, bail};
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

pub fn check() -> Result<()> {
    let own = std::env::current_exe()?.canonicalize()?;
    let Some(bundle) = bundle(&own) else {
        return Ok(());
    };
    let parent = path_of(unsafe { libc::getppid() });
    if parent
        .as_deref()
        .is_some_and(|p| p.starts_with(bundle.join("Contents/MacOS")))
    {
        return Ok(());
    }
    bail!(
        "this kine belongs to {}, and only that app can record with it. Install kine on its own to record from \
           a terminal",
        bundle.file_stem().unwrap_or_default().to_string_lossy()
    );
}

/// Writes to `stop` when the program that started kine ends, also by a crash.
pub fn stop_with_parent(mut stop: UnixStream) {
    let parent = unsafe { libc::getppid() };
    std::thread::spawn(move || {
        let queue = unsafe { libc::kqueue() };
        let ends = libc::kevent {
            ident: parent as usize,
            filter: libc::EVFILT_PROC,
            flags: libc::EV_ADD | libc::EV_ONESHOT,
            fflags: libc::NOTE_EXIT,
            data: 0,
            udata: std::ptr::null_mut(),
        };
        let mut event = ends;
        // Fails at once if the parent is gone already.
        while unsafe { libc::kevent(queue, &ends, 1, &mut event, 1, std::ptr::null()) } < 0
            && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted
        {}
        let _ = stop.write_all(&[0]);
    });
}

/// The outermost app that contains a program.
fn bundle(program: &Path) -> Option<&Path> {
    program
        .ancestors()
        .skip(1)
        .filter(|p| p.extension().is_some_and(|e| e == "app"))
        .last()
}

fn path_of(process: i32) -> Option<PathBuf> {
    let mut buffer = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length =
        unsafe { libc::proc_pidpath(process, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
    let path = std::str::from_utf8(buffer.get(..usize::try_from(length).ok()?)?).ok()?;
    PathBuf::from(path).canonicalize().ok()
}
