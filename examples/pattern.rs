//! Draws known events on $DISPLAY and prints them, as the truth to test kine against.
//! pattern flash COUNT MS | move SECONDS STEP | caret SECONDS | full SECONDS
#![cfg(not(target_os = "macos"))]
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, default: f64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
    let (conn, n) = x11rb::connect(None)?;
    let screen = &conn.setup().roots[n];
    let (w, h) = (screen.width_in_pixels, screen.height_in_pixels);
    let win = conn.generate_id()?;
    conn.create_window(0, win, screen.root, 0, 0, w, h, 0, WindowClass::INPUT_OUTPUT, 0,
        &CreateWindowAux::new().background_pixel(0x202830).override_redirect(1))?;
    conn.map_window(win)?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    let fill = |color: u32, x: i16, y: i16, w: u16, h: u16| -> Result<(), Box<dyn std::error::Error>> {
        conn.change_gc(gc, &ChangeGCAux::new().foreground(color))?;
        conn.poly_fill_rectangle(win, gc, &[Rectangle { x, y, width: w, height: h }])?;
        Ok(conn.sync()?)
    };
    let unix = || SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64();
    conn.sync()?;
    std::thread::sleep(Duration::from_millis(500));
    let frame = Duration::from_nanos(16_666_667);
    match args.first().map(String::as_str) {
        Some("flash") => for i in 0..number(1, 20.0) as i32 {
            let ms = number(2, 16.7);
            let (x, y) = (40 + (i * 137 % 1000) as i16, 40 + (i * 89 % 600) as i16);
            let at = unix();
            fill(0xffffff, x, y, 90, 30)?;
            std::thread::sleep(Duration::from_secs_f64(ms / 1000.0));
            fill(0x202830, x, y, 90, 30)?;
            println!("{at:.4} {:.1} {x} {y}", (unix() - at) * 1000.0);
            std::thread::sleep(Duration::from_millis(400));
        },
        Some("move") => {
            let (start, step) = (Instant::now(), number(2, 6.0) as i32);
            // Drawn off screen and copied at once, as toolkits and browsers do.
            let back = conn.generate_id()?;
            conn.create_pixmap(screen.root_depth, back, win, w, 80)?;
            let mut x = 0i32;
            while start.elapsed().as_secs_f64() < number(1, 5.0) {
                x = (x + step) % (i32::from(w) - 80);
                for (color, x, w) in [(0x202830, 0, w), (0x40c0ff, x as i16, 80)] {
                    conn.change_gc(gc, &ChangeGCAux::new().foreground(color))?;
                    conn.poly_fill_rectangle(back, gc, &[Rectangle { x, y: 0, width: w, height: 80 }])?;
                }
                conn.copy_area(back, win, gc, 0, 0, 0, 300, w, 80)?;
                conn.sync()?;
                std::thread::sleep(frame);
            }
        }
        Some("caret") => {
            let start = Instant::now();
            let mut on = false;
            while start.elapsed().as_secs_f64() < number(1, 5.0) {
                on = !on;
                fill(if on { 0xffffff } else { 0x202830 }, 200, 200, 2, 20)?;
                std::thread::sleep(Duration::from_millis(500));
            }
        }
        // Every pixel changes on every frame, with some texture.
        Some("full") => {
            let start = Instant::now();
            let mut i = 0u32;
            while start.elapsed().as_secs_f64() < number(1, 5.0) {
                i += 1;
                let begin = Instant::now();
                for row in 0..h / 20 {
                    conn.change_gc(gc, &ChangeGCAux::new().foreground(((i * 3 + u32::from(row) * 7) * 0x010203) & 0xffffff))?;
                    conn.poly_fill_rectangle(win, gc, &[Rectangle { x: 0, y: (row * 20) as i16, width: w, height: 20 }])?;
                }
                conn.sync()?;
                std::thread::sleep(frame.saturating_sub(begin.elapsed()));
            }
        }
        _ => return Err("pattern flash|move|caret|full".into()),
    }
    Ok(())
}
