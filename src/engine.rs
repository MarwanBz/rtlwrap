//! Passes app output through unchanged, tracks it in a shadow screen, and
//! appends repaints for the column ranges that hold right-to-left text.
use crate::plan::{plan_row, Cell, Segment};
use std::fmt::Write;
use std::num::NonZeroU16;

const SYNC_ON: &[u8] = b"\x1b[?2026h";
const SYNC_OFF: &[u8] = b"\x1b[?2026l";

/// Longest unfinished sequence to hold back before passing it on as it is.
const HOLD: usize = 64 * 1024;

pub struct Engine {
    shadow: vt100::Parser,
    pending: Vec<u8>,
    state: S,                // of the output so far, where `pending` starts
    rows: Vec<Vec<Segment>>, // what is currently repainted, per row
    align: bool,
    displaced: bool, // real cursor is at its visual, not logical, place
}

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n).unwrap_or(NonZeroU16::MIN)
}

#[derive(Clone, Copy)]
enum S {
    Ground,
    Esc,
    Csi,
    Str,
    StrEsc,
    Utf8(u8),
}

fn step(s: S, c: u8) -> S {
    let ground = |c| match c {
        0xC0..=0xDF => S::Utf8(1),
        0xE0..=0xEF => S::Utf8(2),
        0xF0..=0xF7 => S::Utf8(3),
        _ => S::Ground,
    };
    match (s, c) {
        (_, 0x18 | 0x1a) => S::Ground, // cancel
        (S::Str, 0x1b) => S::StrEsc,
        (S::StrEsc, b'\\') => S::Ground,
        (_, 0x1b) => S::Esc,
        (S::Esc | S::StrEsc, b'[') => S::Csi,
        (S::Esc | S::StrEsc, b']' | b'P' | b'_' | b'^' | b'X') => S::Str,
        (S::Esc | S::StrEsc, 0x20..=0x2f) => S::Esc,
        (S::Csi, 0x40..=0x7e) => S::Ground,
        (S::Csi, _) => S::Csi,
        (S::Str, 7) => S::Ground,
        (S::Str, _) => S::Str,
        (S::Utf8(n), 0x80..=0xBF) if n > 1 => S::Utf8(n - 1),
        (S::Utf8(_), 0x80..=0xBF) | (S::Esc | S::StrEsc, _) => S::Ground,
        (S::Ground | S::Utf8(_), c) => ground(c),
    }
}
/// Length of the prefix that does not end inside an escape or a character,
/// and the state after the last byte.
fn safe_len(mut s: S, b: &[u8]) -> (usize, S) {
    let mut safe = 0;
    for (i, &c) in b.iter().enumerate() {
        s = step(s, c);
        if matches!(s, S::Ground) {
            safe = i + 1;
        }
    }
    (safe, s)
}
fn rfind(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).rposition(|w| w == n)
}
fn strip_sync(b: &[u8]) -> Vec<u8> {
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        if b[i..].starts_with(SYNC_ON) || b[i..].starts_with(SYNC_OFF) {
            i += SYNC_ON.len();
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

impl Engine {
    pub fn new(rows: u16, cols: u16, cursor: (u16, u16), align: bool) -> Self {
        let mut shadow = vt100::Parser::new(nz(rows), nz(cols), 0);
        shadow.process(format!("\x1b[{};{}H", cursor.0 + 1, cursor.1 + 1).as_bytes());
        Self {
            shadow,
            pending: vec![],
            state: S::Ground,
            rows: vec![vec![]; rows as usize],
            align,
            displaced: false,
        }
    }
    pub fn resize(&mut self, rows: u16, cols: u16) {
        self.shadow.screen_mut().set_size(nz(rows), nz(cols));
        self.rows = vec![vec![]; rows as usize];
    }
    pub fn full_screen(&self) -> bool {
        self.shadow.screen().alternate_screen()
    }
    /// Column move that puts the real cursor back where the app expects it.
    pub fn undisplace(&mut self) -> String {
        if !std::mem::take(&mut self.displaced) {
            return String::new();
        }
        format!("\x1b[{}G", self.shadow.screen().cursor_position().1 + 1)
    }
    /// The terminal re-wrapped its lines, so what we knew is out of date.
    /// Forget the text and go on from where the cursor really is.
    pub fn forget(&mut self, cursor: (u16, u16)) {
        let at = format!("\x1b[2J\x1b[{};{}H", cursor.0 + 1, cursor.1 + 1);
        self.shadow.process(at.as_bytes());
        self.rows.iter_mut().for_each(Vec::clear);
    }
    pub fn push(&mut self, b: &[u8]) {
        self.pending.extend_from_slice(b);
    }
    /// The app is in the middle of drawing a frame.
    pub fn mid_frame(&self) -> bool {
        match (
            rfind(&self.pending, SYNC_ON),
            rfind(&self.pending, SYNC_OFF),
        ) {
            (Some(on), Some(off)) => on > off,
            (on, _) => on.is_some(),
        }
    }

    pub fn flush(&mut self) -> Vec<u8> {
        let (n, end) = safe_len(self.state, &self.pending);
        if n == 0 {
            if self.pending.len() < HOLD {
                return vec![];
            }
            // A huge or never-ending sequence: let the terminal deal with it.
            let mut out = if self.displaced {
                self.cursor_restore().into_bytes()
            } else {
                vec![]
            };
            self.displaced = false;
            self.state = end;
            self.shadow.process(&self.pending);
            out.append(&mut self.pending);
            return out;
        }
        self.state = S::Ground;
        let chunk: Vec<u8> = self.pending.drain(..n).collect();
        let mut body = Vec::with_capacity(chunk.len());
        if self.displaced {
            body.extend(self.cursor_restore().bytes());
        }
        let resumed = body.len();
        let mut patched = false;
        for part in chunk.split_inclusive(|&c| c == b'\n') {
            // This newline may scroll row 0 into the terminal's history, so
            // fix that row before it leaves the screen.
            let (text, nl) = match part.split_last() {
                Some((b'\n', t)) => (t, true),
                _ => (part, false),
            };
            self.shadow.process(text);
            body.extend_from_slice(text);
            if nl {
                let screen = self.shadow.screen();
                if screen.cursor_position().0 + 1 == screen.size().0.get()
                    && !screen.alternate_screen()
                {
                    let segs = self.plan(0, false);
                    if !segs.is_empty() {
                        body.extend(self.paint(0, &segs).bytes());
                        body.extend(self.cursor_restore().bytes());
                        patched = true;
                    }
                }
                self.shadow.process(b"\n");
                body.push(b'\n');
            }
        }

        let total = self.shadow.screen().size().0.get();
        let mut patch = String::new();
        let mut next: Vec<Vec<Segment>> = Vec::with_capacity(total as usize);
        for r in 0..total {
            let above = r > 0 && next[r as usize - 1].iter().any(|s| s.rtl);
            let segs = self.plan(r, above);
            // Put back ranges we had reordered that no longer need it.
            for old in &self.rows[r as usize] {
                if !segs
                    .iter()
                    .any(|s| s.start == old.start && s.width() >= old.width())
                {
                    patch += &self.paint_plain(r, old);
                }
            }
            patch += &self.paint(r, &segs);
            next.push(segs);
        }
        self.rows = next;

        if patch.is_empty() && !patched {
            // Nothing right-to-left on screen: the app's bytes, untouched.
            self.displaced = false;
            let mut out = body[..resumed].to_vec();
            out.extend(chunk);
            return out;
        }
        patch += &self.cursor_restore();
        let (r, c) = self.shadow.screen().cursor_position();
        let v = self.to_visual(r, c);
        self.displaced = v != c;
        if self.displaced {
            let _ = write!(patch, "\x1b[{};{}H", r + 1, v + 1);
        }
        let mut out = SYNC_ON.to_vec();
        out.extend(strip_sync(&body));
        out.extend(patch.bytes());
        out.extend(SYNC_OFF);
        out
    }

    fn plan(&self, r: u16, inherit: bool) -> Vec<Segment> {
        let screen = self.shadow.screen();
        let cols = screen.size().1.get();
        let mut any = false;
        let cells: Vec<_> = (0..cols)
            .filter_map(|c| {
                let cell = screen.cell(r, c)?;
                if cell.is_wide_continuation() {
                    return None;
                }
                any |= crate::plan::has_rtl(cell.contents());
                Some(Cell {
                    col: c,
                    width: if cell.is_wide() { 2 } else { 1 },
                    text: cell.contents().to_string(),
                    bg: cell.bgcolor(),
                })
            })
            .collect();
        if any {
            plan_row(&cells, inherit, self.align)
        } else {
            vec![]
        }
    }

    fn sgr(&self, r: u16, c: u16) -> String {
        let mut s = String::from("\x1b[0");
        if let Some(cell) = self.shadow.screen().cell(r, c) {
            for (on, code) in [
                (cell.bold(), 1),
                (cell.dim(), 2),
                (cell.italic(), 3),
                (cell.underline(), 4),
                (cell.inverse(), 7),
            ] {
                if on {
                    let _ = write!(s, ";{code}");
                }
            }
            for (color, base) in [(cell.fgcolor(), 38), (cell.bgcolor(), 48)] {
                match color {
                    vt100::Color::Default => {}
                    vt100::Color::Idx(i) => {
                        let _ = write!(s, ";{base};5;{i}");
                    }
                    vt100::Color::Rgb(a, b, c) => {
                        let _ = write!(s, ";{base};2;{a};{b};{c}");
                    }
                }
            }
        }
        s.push('m');
        s
    }
    fn paint(&self, r: u16, segs: &[Segment]) -> String {
        let mut out = String::new();
        for seg in segs {
            let _ = write!(out, "\x1b[{};{}H", r + 1, seg.start + 1);
            let mut style = String::new();
            for g in &seg.glyphs {
                let s = self.sgr(r, g.src);
                if s != style {
                    out += &s;
                    style = s;
                }
                out += &g.text;
            }
        }
        out
    }
    fn paint_plain(&self, r: u16, old: &Segment) -> String {
        let width = old.width();
        let mut out = format!("\x1b[{};{}H", r + 1, old.start + 1);
        for c in old.start..old.start + width {
            if let Some(cell) = self.shadow.screen().cell(r, c) {
                if !cell.is_wide_continuation() {
                    out += &self.sgr(r, c);
                    out += if cell.has_contents() {
                        cell.contents()
                    } else {
                        " "
                    };
                }
            }
        }
        out
    }
    /// Cursor and pen exactly where the app believes they are.
    fn cursor_restore(&self) -> String {
        let screen = self.shadow.screen();
        let (r, c) = screen.cursor_position();
        let cols = screen.size().1.get();
        let mut out = String::new();
        if c >= cols {
            // Pending wrap: only printing the last cell again restores it.
            let text = screen.cell(r, cols - 1).map_or("", |x| x.contents());
            let _ = write!(out, "\x1b[{};{}H{}", r + 1, cols, self.sgr(r, cols - 1));
            out += if text.is_empty() { " " } else { text };
        } else {
            let _ = write!(out, "\x1b[{};{}H", r + 1, c + 1);
        }
        out += &screen.attributes_formatted();
        out
    }

    pub fn to_visual(&self, r: u16, c: u16) -> u16 {
        for seg in self.rows.get(r as usize).into_iter().flatten() {
            let mut v = seg.start;
            for g in &seg.glyphs {
                if g.src == c {
                    return v;
                }
                v += g.width;
            }
            // Typing at the end of an RTL line happens at its left edge.
            if c == v && seg.rtl {
                return seg.start.saturating_sub(1);
            }
        }
        c
    }
    pub fn to_logical(&self, r: u16, c: u16) -> u16 {
        for seg in self.rows.get(r as usize).into_iter().flatten() {
            let mut v = seg.start;
            for g in &seg.glyphs {
                if (v..v + g.width).contains(&c) {
                    return g.src;
                }
                v += g.width;
            }
        }
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(chunks: &[&str]) -> (Vec<u8>, vt100::Parser) {
        let mut e = Engine::new(5, 40, (0, 0), false);
        let mut real = vt100::Parser::new(nz(5), nz(40), 100);
        let mut all = vec![];
        for c in chunks {
            e.push(c.as_bytes());
            let o = e.flush();
            real.process(&o);
            all.extend(o);
        }
        (all, real)
    }
    fn line(p: &vt100::Parser, r: u16) -> String {
        p.screen().rows(0, 40).nth(r as usize).unwrap()
    }
    #[test]
    fn no_rtl_is_byte_identical() {
        let s = "\x1b[?2026h\x1b[31mhi\x1b[0m\r\n│ é 😀\x1b[?2026l";
        assert_eq!(run(&[s]).0, s.as_bytes());
    }
    #[test]
    fn typing_one_letter_at_a_time() {
        let (_, p) = run(&["> ", "ש", "ל", "ו", "ם"]);
        assert_eq!(line(&p, 0), "> םולש");
    }
    #[test]
    fn split_utf8_and_escape() {
        let b = "\x1b[31mשלום".as_bytes();
        let mut e = Engine::new(5, 40, (0, 0), false);
        let mut real = vt100::Parser::new(nz(5), nz(40), 0);
        for x in b {
            e.push(&[*x]);
            real.process(&e.flush());
        }
        assert_eq!(line(&real, 0), "םולש");
        assert_eq!(
            real.screen().cell(0, 1).unwrap().fgcolor(),
            vt100::Color::Idx(1)
        );
    }
    #[test]
    fn unfinished_sequences_do_not_freeze_the_screen() {
        // A cancel, or a new escape, ends the title like it does in a terminal.
        for end in ["\x18", "\x1b[1m"] {
            let (out, _) = run(&["\x1b]0;title", end, "שלום"]);
            assert!(out.len() > 20, "{out:?}");
        }
        // One that never ends is passed on, and nothing is painted inside it.
        let long = format!("\x1b]0;{}", "a".repeat(HOLD));
        let (out, p) = run(&[&long, "שלום", "\x07", "שלום"]);
        assert!(out.starts_with(long.as_bytes()));
        assert!(!out[long.len()..].starts_with(SYNC_ON));
        assert_eq!(line(&p, 0), "םולש");
    }
    #[test]
    fn replaced_by_english_leaves_nothing_behind() {
        let (_, p) = run(&["אבגדה xyz", "\x1b[1;1Habcde"]);
        assert_eq!(line(&p, 0), "abcde xyz");
    }
    #[test]
    fn rows_scrolled_into_history_are_fixed() {
        let mut s = String::from("שלום\r\n");
        for i in 0..8 {
            s += &format!("l{i}\r\n");
        }
        let (_, mut p) = run(&[&s]);
        p.screen_mut().set_scrollback(100);
        assert_eq!(line(&p, 0), "םולש");
    }
    #[test]
    fn old_text_is_not_painted_after_a_resize() {
        let mut e = Engine::new(5, 40, (0, 0), false);
        e.push("שלום".as_bytes());
        e.flush();
        assert!(!e.undisplace().is_empty());
        e.resize(5, 30);
        e.forget((2, 0));
        e.push(b"ok");
        assert_eq!(e.flush(), b"ok");
    }
    #[test]
    fn relative_moves_after_a_patch() {
        let (_, p) = run(&["שלום", "\r\nab", "\x1b[1Acd"]);
        assert_eq!(line(&p, 1), "ab");
        assert!(line(&p, 0).contains("cd"));
    }
}
