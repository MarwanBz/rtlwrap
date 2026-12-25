//! Runs a command in a fake terminal, types text into it one letter at a time,
//! and prints the final screen: cargo run --example drive -- "<text>" <cmd>...
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (rows, cols) = (32, 100);
    let pair = native_pty_system()
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut cmd = CommandBuilder::new(&a[1]);
    cmd.args(&a[2..]);
    cmd.cwd(std::env::current_dir().unwrap());
    cmd.env("TERM", "xterm-256color");
    let mut child = pair.slave.spawn_command(cmd).unwrap();
    let mut rd = pair.master.try_clone_reader().unwrap();
    let mut wr = pair.master.take_writer().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut b = [0u8; 65536];
        while let Ok(n @ 1..) = rd.read(&mut b) {
            let _ = tx.send(b[..n].to_vec());
        }
    });
    let mut p = vt100::Parser::new(
        NonZeroU16::new(rows).unwrap(),
        NonZeroU16::new(cols).unwrap(),
        0,
    );
    let pump = |p: &mut vt100::Parser, wr: &mut Box<dyn Write + Send>, ms: u64| {
        let end = Instant::now() + Duration::from_millis(ms);
        while let Ok(b) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
            // Answer the queries a real terminal would.
            let has = |n: &[u8]| b.windows(n.len()).any(|w| w == n);
            if has(b"\x1b[6n") {
                p.process(&b);
                let (r, c) = p.screen().cursor_position();
                let _ = write!(wr, "\x1b[{};{}R", r + 1, c + 1);
            } else {
                p.process(&b);
            }
            if has(b"\x1b[c") || has(b"\x1b[0c") {
                let _ = write!(wr, "\x1b[?62;22c");
            }
        }
    };
    pump(&mut p, &mut wr, 8000);
    for c in a[0].chars() {
        let _ = write!(wr, "{c}");
        pump(&mut p, &mut wr, if c.is_control() { 3000 } else { 40 });
    }
    pump(
        &mut p,
        &mut wr,
        std::env::var("WAIT")
            .ok()
            .and_then(|w| w.parse().ok())
            .unwrap_or(1500),
    );
    for (i, l) in p.screen().rows(0, cols).enumerate() {
        if !l.trim().is_empty() {
            println!("{i:2}|{l}");
        }
    }
    let (r, c) = p.screen().cursor_position();
    print!(
        "cursor row {r} col {c} hidden={} alt={}; inverse cells:",
        p.screen().hide_cursor(),
        p.screen().alternate_screen()
    );
    for r in 0..rows {
        for c in 0..cols {
            let x = p.screen().cell(r, c).unwrap();
            if x.inverse() {
                print!(" ({r},{c} {:?})", x.contents());
            }
        }
    }
    println!();
    let _ = child.kill();
}
