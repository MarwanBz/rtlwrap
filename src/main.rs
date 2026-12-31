mod engine;
mod plan;
mod setup;
mod shape;

use engine::Engine;
use portable_pty::{native_pty_system, CommandBuilder, PtySize};
use std::io::{IsTerminal, Read, Write};
use std::os::unix::process::CommandExt;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

enum Msg {
    Out(Vec<u8>),
    Resize,
    Cursor(u16, u16),
    Eof,
}

fn size() -> (u16, u16) {
    let mut w: libc::winsize = unsafe { std::mem::zeroed() };
    unsafe { libc::ioctl(1, libc::TIOCGWINSZ as _, &mut w) };
    if w.ws_row == 0 || w.ws_col == 0 {
        (24, 80)
    } else {
        (w.ws_row, w.ws_col)
    }
}
fn emit(b: &[u8]) {
    let mut o = std::io::stdout().lock();
    let _ = o.write_all(b).and_then(|_| o.flush());
}

/// Ask the terminal where the cursor is. Returns it plus any typed-ahead keys.
fn cursor() -> ((u16, u16), Vec<u8>) {
    emit(b"\x1b[6n");
    let (mut got, until) = (Vec::new(), Instant::now() + Duration::from_millis(500));
    while Instant::now() < until {
        let mut p = libc::pollfd {
            fd: 0,
            events: libc::POLLIN,
            revents: 0,
        };
        if unsafe { libc::poll(&mut p, 1, 50) } <= 0 {
            continue;
        }
        let mut b = [0u8; 256];
        let n = unsafe { libc::read(0, b.as_mut_ptr().cast(), b.len()) };
        if n <= 0 {
            break;
        }
        got.extend_from_slice(&b[..n as usize]);
        if let Some(at) = take_report(&mut got) {
            return (at, got);
        }
    }
    ((0, 0), got)
}

/// Remove the first cursor report from the input and return its position.
fn take_report(got: &mut Vec<u8>) -> Option<(u16, u16)> {
    for s in 0..got.len() {
        if !got[s..].starts_with(b"\x1b[") {
            continue;
        }
        let Some(e) = got[s..].iter().position(|&c| c == b'R') else {
            continue;
        };
        let Ok(t) = std::str::from_utf8(&got[s + 2..s + e]) else {
            continue;
        };
        if let Some((r, c)) = t.split_once(';') {
            if let (Ok(r), Ok(c)) = (r.parse::<u16>(), c.parse::<u16>()) {
                got.drain(s..=s + e);
                return Some((r.max(1) - 1, c.max(1) - 1));
            }
        }
    }
    None
}

/// Point SGR mouse reports at the character the user sees.
fn fix_mouse(b: &[u8], eng: &Mutex<Engine>) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i..].starts_with(b"\x1b[<") {
            if let Some(e) = b[i..].iter().position(|c| matches!(c, b'M' | b'm')) {
                let f: Vec<u16> = std::str::from_utf8(&b[i + 3..i + e])
                    .unwrap_or("")
                    .split(';')
                    .filter_map(|x| x.parse().ok())
                    .collect();
                if let [k, x, y] = f[..] {
                    let x = eng.lock().unwrap().to_logical(y.max(1) - 1, x.max(1) - 1) + 1;
                    out.extend(format!("\x1b[<{k};{x};{y}{}", b[i + e] as char).bytes());
                    i += e + 1;
                    continue;
                }
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    let called = args[0].rsplit('/').next().unwrap_or("term-rtl").to_string();
    if called == "term-rtl" {
        args.remove(0);
        let done = match args.first().map(String::as_str) {
            Some("install") => setup::install(&args[1..]),
            Some("uninstall") => setup::uninstall(),
            None | Some("--help") => {
                eprintln!(
                    "usage: term-rtl install [command...] | term-rtl uninstall | term-rtl <command> [args...]"
                );
                std::process::exit(2);
            }
            _ => Ok(()),
        };
        if let Err(e) = &done {
            eprintln!("term-rtl: {e}");
            std::process::exit(1);
        }
        if matches!(args[0].as_str(), "install" | "uninstall") {
            return;
        }
    } else {
        args[0] = called.clone(); // installed under the agent's own name
    }
    let Some(program) = setup::find(&args[0]) else {
        eprintln!("term-rtl: {}: command not found", args[0]);
        std::process::exit(127);
    };
    let tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    // These reorder right-to-left text themselves; doing it twice undoes it.
    let host = std::env::var("TERM_PROGRAM").unwrap_or_default();
    let own_bidi =
        called != "term-rtl" && matches!(host.as_str(), "vscode" | "Apple_Terminal" | "iTerm.app");
    if !tty || own_bidi || std::env::var_os("TERM_RTL_ACTIVE").is_some() {
        let e = std::process::Command::new(&program).args(&args[1..]).exec();
        eprintln!("term-rtl: {}: {e}", args[0]);
        std::process::exit(127);
    }
    let (rows, cols) = size();
    let pair = native_pty_system()
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("term-rtl: cannot open a pty");
    let mut cmd = CommandBuilder::new(&program);
    cmd.args(&args[1..]);
    cmd.cwd(std::env::current_dir().unwrap());
    cmd.env("TERM_RTL_ACTIVE", "1");
    let mut child = pair.slave.spawn_command(cmd).unwrap_or_else(|e| {
        eprintln!("term-rtl: {e}");
        std::process::exit(127)
    });
    drop(pair.slave);

    let mut saved: libc::termios = unsafe { std::mem::zeroed() };
    unsafe {
        libc::tcgetattr(0, &mut saved);
        let mut raw = saved;
        libc::cfmakeraw(&mut raw);
        libc::tcsetattr(0, libc::TCSANOW, &raw);
    }
    // Leave a usable terminal behind even if we crash or are killed.
    let restore = move || unsafe {
        libc::tcsetattr(0, libc::TCSANOW, &saved);
    };
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        report(info);
        std::process::exit(1);
    }));
    let align = std::env::var("TERM_RTL_ALIGN").map_or(true, |v| v != "left");
    let (at, early) = cursor();
    let eng = Arc::new(Mutex::new(Engine::new(rows, cols, at, align)));
    let (tx, rx) = mpsc::channel();

    let mut reader = pair.master.try_clone_reader().unwrap();
    let t = tx.clone();
    std::thread::spawn(move || {
        let mut b = [0u8; 65536];
        while let Ok(n @ 1..) = reader.read(&mut b) {
            if t.send(Msg::Out(b[..n].to_vec())).is_err() {
                return;
            }
        }
        let _ = t.send(Msg::Eof);
    });
    let mut writer = pair.master.take_writer().unwrap();
    let e = eng.clone();
    let asked = Arc::new(AtomicBool::new(false)); // a cursor report is for us
    let (ask, t) = (asked.clone(), tx.clone());
    std::thread::spawn(move || {
        let _ = writer.write_all(&early);
        let mut b = [0u8; 65536];
        while let Ok(n @ 1..) = std::io::stdin().read(&mut b) {
            let mut keys = b[..n].to_vec();
            if ask.load(Relaxed) {
                if let Some((r, c)) = take_report(&mut keys) {
                    ask.store(false, Relaxed);
                    let _ = t.send(Msg::Cursor(r, c));
                }
            }
            if writer.write_all(&fix_mouse(&keys, &e)).is_err() {
                return;
            }
        }
    });
    let mut signals =
        signal_hook::iterator::Signals::new([libc::SIGWINCH, libc::SIGTERM, libc::SIGHUP]).unwrap();
    std::thread::spawn(move || {
        for signal in signals.forever() {
            if signal != libc::SIGWINCH {
                restore();
                std::process::exit(128 + signal);
            }
            if tx.send(Msg::Resize).is_err() {
                return;
            }
        }
    });

    let mut frame: Option<Instant> = None;
    let (mut again, mut ended) = (false, false);
    loop {
        // Wait at most 150 ms for an app to finish a frame it started.
        let msg = match frame {
            _ if ended => Some(Msg::Eof),
            _ if std::mem::take(&mut again) => Some(Msg::Resize),
            None => rx.recv().ok(),
            Some(t0) => {
                match rx.recv_timeout(Duration::from_millis(150).saturating_sub(t0.elapsed())) {
                    Ok(m) => Some(m),
                    Err(_) => {
                        frame = None;
                        emit(&eng.lock().unwrap().flush());
                        continue;
                    }
                }
            }
        };
        let mut g = eng.lock().unwrap();
        match msg {
            Some(Msg::Out(b)) => {
                g.push(&b);
                if g.mid_frame() {
                    frame.get_or_insert_with(Instant::now);
                } else {
                    frame = None;
                    emit(&g.flush());
                }
            }
            Some(Msg::Resize) => {
                let (rows, cols) = size();
                emit(&g.flush());
                if !g.full_screen() {
                    asked.store(true, Relaxed);
                    emit((g.undisplace() + "\x1b[6n").as_bytes());
                }
                g.resize(rows, cols);
                drop(g); // the input thread needs it to deliver the answer
                let until = Instant::now() + Duration::from_millis(200);
                while asked.load(Relaxed) || !eng.lock().unwrap().full_screen() {
                    match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                        Ok(Msg::Cursor(r, c)) => {
                            eng.lock().unwrap().forget((r, c));
                            break;
                        }
                        Ok(Msg::Out(b)) => eng.lock().unwrap().push(&b),
                        Ok(Msg::Resize) => again = true,
                        Ok(Msg::Eof) => {
                            ended = true;
                            break;
                        }
                        Err(_) => break,
                    }
                }
                asked.store(false, Relaxed);
                emit(&eng.lock().unwrap().flush());
                let _ = pair.master.resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                });
            }
            Some(Msg::Cursor(..)) => {}
            Some(Msg::Eof) | None => {
                emit(&g.flush());
                break;
            }
        }
    }
    let code = child.wait().map_or(1, |s| s.exit_code() as i32);
    restore();
    std::process::exit(code);
}
