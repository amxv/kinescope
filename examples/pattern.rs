//! Draws known events on $DISPLAY and prints them, as the truth to test kine against.
//! pattern flash COUNT MS | busy COUNT MS | stars COUNT MS | scroll SECONDS STEP | text SECONDS STEP | move SECONDS STEP | slide SECONDS STEP | caret SECONDS | full SECONDS
#![cfg(not(target_os = "macos"))]
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::wrapper::ConnectionExt as _;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number =
        |i: usize, default: f64| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(default);
    let (conn, n) = x11rb::connect(None)?;
    let screen = &conn.setup().roots[n];
    let (w, h) = (screen.width_in_pixels, screen.height_in_pixels);
    let win = conn.generate_id()?;
    conn.create_window(
        0,
        win,
        screen.root,
        0,
        0,
        w,
        h,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new()
            .background_pixel(0x202830)
            .override_redirect(1),
    )?;
    conn.map_window(win)?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new())?;
    let fill =
        |color: u32, x: i16, y: i16, w: u16, h: u16| -> Result<(), Box<dyn std::error::Error>> {
            conn.change_gc(gc, &ChangeGCAux::new().foreground(color))?;
            conn.poly_fill_rectangle(
                win,
                gc,
                &[Rectangle {
                    x,
                    y,
                    width: w,
                    height: h,
                }],
            )?;
            Ok(conn.sync()?)
        };
    let unix = || {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs_f64()
    };
    conn.sync()?;
    std::thread::sleep(Duration::from_millis(500));
    let frame = Duration::from_nanos(16_666_667);
    match args.first().map(String::as_str) {
        Some("flash") => {
            for i in 0..number(1, 20.0) as i32 {
                let ms = number(2, 16.7);
                let (x, y) = (40 + (i * 137 % 1000) as i16, 40 + (i * 89 % 600) as i16);
                let at = unix();
                fill(0xffffff, x, y, 90, 30)?;
                std::thread::sleep(Duration::from_secs_f64(ms / 1000.0));
                fill(0x202830, x, y, 90, 30)?;
                println!("{at:.4} {:.1} {x} {y}", (unix() - at) * 1000.0);
                std::thread::sleep(Duration::from_millis(400));
            }
        }
        // Flashes that touch a column in which new text appears all the time.
        Some("busy") => {
            let ms = number(2, 50.0);
            let (mut left, mut n) = (number(1, 20.0) as i32, 0u32);
            let mut flash: Option<(f64, Instant)> = None;
            let mut next = Instant::now() + Duration::from_millis(300);
            while left > 0 {
                n += 1;
                let (row, word) = (n / 12 % 40, n % 12);
                fill(
                    0x202830,
                    90,
                    (row * 20) as i16 + 4,
                    if word == 0 { 400 } else { 0 }.max(1),
                    12,
                )?;
                fill(
                    0x808080 + n * 77 % 0x7f7f7f,
                    90 + (word * 33) as i16,
                    (row * 20) as i16 + 4,
                    5 + (n * 7 % 26) as u16,
                    12,
                )?;
                match flash {
                    None if Instant::now() >= next => {
                        flash = Some((unix(), Instant::now()));
                        fill(0xffffff, 490, (row * 20 % 600) as i16, 90, 30)?;
                    }
                    Some((at, since)) if since.elapsed().as_secs_f64() * 1000.0 >= ms => {
                        fill(0x202830, 490, 0, 90, h)?;
                        println!("{at:.4} {:.1} 500 -1", (unix() - at) * 1000.0);
                        (flash, left, next) =
                            (None, left - 1, Instant::now() + Duration::from_millis(400));
                    }
                    _ => {}
                }
                std::thread::sleep(frame);
            }
        }
        // Flashes over many small dots that drift.
        Some("stars") => {
            let ms = number(2, 50.0);
            let back = conn.generate_id()?;
            conn.create_pixmap(screen.root_depth, back, win, w, h)?;
            let (mut left, mut flash) = (number(1, 20.0) as i32, None::<(f64, Instant)>);
            let mut next = Instant::now() + Duration::from_millis(1200);
            let begin = Instant::now();
            while left > 0 || next.elapsed().as_secs_f64() < 0.6 && next < Instant::now() {
                let t = begin.elapsed().as_secs_f64();
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0x101418))?;
                conn.poly_fill_rectangle(
                    back,
                    gc,
                    &[Rectangle {
                        x: 0,
                        y: 0,
                        width: w,
                        height: h,
                    }],
                )?;
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0x90a0b0))?;
                let dots: Vec<Rectangle> = (0..90)
                    .map(|i| {
                        let f = f64::from(i);
                        let drift = |a: f64, b: f64, size: u16| {
                            ((f * a + t * (f * b % 90.0 - 45.0)).rem_euclid(f64::from(size))) as i16
                        };
                        Rectangle {
                            x: drift(137.5, 37.0, w),
                            y: drift(71.3, 53.0, h),
                            width: 2,
                            height: 2,
                        }
                    })
                    .collect();
                conn.poly_fill_rectangle(back, gc, &dots)?;
                match flash {
                    None if left > 0 && Instant::now() >= next => {
                        flash = Some((unix(), Instant::now()))
                    }
                    Some((at, since)) if since.elapsed().as_secs_f64() * 1000.0 >= ms => {
                        println!("{at:.4} {:.1} 600 400", (unix() - at) * 1000.0);
                        (flash, left, next) =
                            (None, left - 1, Instant::now() + Duration::from_millis(400));
                    }
                    _ => {}
                }
                if flash.is_some() {
                    conn.poly_fill_rectangle(
                        back,
                        gc,
                        &[Rectangle {
                            x: 580,
                            y: 390,
                            width: 90,
                            height: 40,
                        }],
                    )?;
                }
                conn.copy_area(back, win, gc, 0, 0, 0, 0, w, h)?;
                conn.sync()?;
                std::thread::sleep(frame);
            }
        }
        // Text-like lines with blank ones between them, moving up.
        Some("scroll") => {
            let (start, step) = (Instant::now(), number(2, 7.0) as i32);
            let back = conn.generate_id()?;
            conn.create_pixmap(screen.root_depth, back, win, w, h)?;
            let mut offset = 0;
            while start.elapsed().as_secs_f64() < number(1, 5.0) {
                offset += step;
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0x202830))?;
                conn.poly_fill_rectangle(
                    back,
                    gc,
                    &[Rectangle {
                        x: 0,
                        y: 0,
                        width: w,
                        height: h,
                    }],
                )?;
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0xd0d0d0))?;
                let words: Vec<Rectangle> = (offset / 22..offset / 22 + i32::from(h) / 22 + 2)
                    .filter(|l| l % 4 != 0)
                    .flat_map(|line| {
                        (0..14).map(move |i| Rectangle {
                            x: (60 + i * 60 + (line * 13 + i * 7) % 20) as i16,
                            y: (line * 22 - offset) as i16,
                            width: (12 + (line * 31 + i * 17) % 38) as u16,
                            height: 11,
                        })
                    })
                    .collect();
                conn.poly_fill_rectangle(back, gc, &words)?;
                conn.copy_area(back, win, gc, 0, 0, 0, 0, w, h)?;
                conn.sync()?;
                std::thread::sleep(frame);
            }
        }
        // Paragraphs that end anywhere, scrolled in one push after the other that slows down, as with a
        // trackpad. STEP is how far the first pictures of a push move.
        Some("text") => {
            let start = Instant::now();
            let back = conn.generate_id()?;
            conn.create_pixmap(screen.root_depth, back, win, w, h)?;
            let (mut offset, mut pictures) = (0.0, 0);
            while start.elapsed().as_secs_f64() < number(1, 5.0) {
                offset += number(2, 60.0) * 0.93f64.powi(pictures % 60);
                pictures += 1;
                let top = offset as i32;
                let all = Rectangle {
                    x: 0,
                    y: 0,
                    width: w,
                    height: h,
                };
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0xffffff))?;
                conn.poly_fill_rectangle(back, gc, &[all])?;
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0x303030))?;
                let letters: Vec<Rectangle> = (top / 32..top / 32 + i32::from(h) / 32 + 2)
                    .flat_map(|line| {
                        let length =
                            [150, 154, 80, 0, 152, 40, 0, 110, 0, 153, 149][line as usize % 11];
                        (0..length).map(move |i| (line, i))
                    })
                    .map(|(line, i)| {
                        (
                            line,
                            i,
                            (line as u32 * 977 + i as u32).wrapping_mul(0x9e37_79b1),
                        )
                    })
                    .filter(|(.., any)| any >> 29 > 0)
                    .map(|(line, i, any)| Rectangle {
                        x: (30 + i * 8) as i16,
                        y: (line * 32 - top + (any >> 24 & 7) as i32) as i16,
                        width: (2 + (any >> 20 & 3)) as u16,
                        height: (3 + (any >> 16 & 7)) as u16,
                    })
                    .collect();
                conn.poly_fill_rectangle(back, gc, &letters)?;
                conn.copy_area(back, win, gc, 0, 0, 0, 0, w, h)?;
                conn.sync()?;
                std::thread::sleep(frame);
            }
        }
        // Three lines of words slide along, 20 times a second, as when a sidebar opens slowly.
        Some("slide") => {
            let (start, step) = (Instant::now(), number(2, 30.0) as i32);
            let back = conn.generate_id()?;
            conn.create_pixmap(screen.root_depth, back, win, w, 200)?;
            let mut offset = 0;
            while start.elapsed().as_secs_f64() < number(1, 5.0) {
                offset += step;
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0x202830))?;
                let all = Rectangle {
                    x: 0,
                    y: 0,
                    width: w,
                    height: 200,
                };
                conn.poly_fill_rectangle(back, gc, &[all])?;
                conn.change_gc(gc, &ChangeGCAux::new().foreground(0xd0d0d0))?;
                let words: Vec<Rectangle> = (0..3)
                    .flat_map(|line| (offset / 60..offset / 60 + 24).map(move |i| (line, i)))
                    .map(|(line, i)| Rectangle {
                        x: (i * 60 - offset + (i * 7) % 20) as i16,
                        y: (20 + line * 70) as i16,
                        width: (12 + (line * 31 + i * 17) % 38) as u16,
                        height: 11,
                    })
                    .collect();
                conn.poly_fill_rectangle(back, gc, &words)?;
                conn.copy_area(back, win, gc, 0, 0, 0, 300, w, 200)?;
                conn.sync()?;
                std::thread::sleep(frame * 3);
            }
        }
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
                    conn.poly_fill_rectangle(
                        back,
                        gc,
                        &[Rectangle {
                            x,
                            y: 0,
                            width: w,
                            height: 80,
                        }],
                    )?;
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
                    conn.change_gc(
                        gc,
                        &ChangeGCAux::new()
                            .foreground(((i * 3 + u32::from(row) * 7) * 0x010203) & 0xffffff),
                    )?;
                    conn.poly_fill_rectangle(
                        win,
                        gc,
                        &[Rectangle {
                            x: 0,
                            y: (row * 20) as i16,
                            width: w,
                            height: 20,
                        }],
                    )?;
                }
                conn.sync()?;
                std::thread::sleep(frame.saturating_sub(begin.elapsed()));
            }
        }
        _ => return Err("pattern flash|busy|stars|scroll|text|move|caret|full".into()),
    }
    Ok(())
}
