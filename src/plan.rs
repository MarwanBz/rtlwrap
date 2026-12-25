//! Decides, for one screen row, which column ranges to repaint and how.
use crate::shape::shape;
use unicode_bidi::{bidi_class, BidiClass, BidiInfo, Level};

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub col: u16,
    pub width: u16,
    pub text: String,
    pub bg: vt100::Color,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph {
    pub text: String,
    /// Column of the source cell, for colours, cursor and mouse.
    pub src: u16,
    pub width: u16,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub start: u16,
    pub rtl: bool,
    pub glyphs: Vec<Glyph>, // visual order
}

impl Segment {
    pub fn width(&self) -> u16 {
        self.glyphs.iter().map(|g| g.width).sum()
    }
}

/// Invisible characters that force a direction. Honouring them would let hidden
/// text disguise a command on screen, so they never affect the order.
fn is_direction_control(c: char) -> bool {
    matches!(c, '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}
fn is_rtl(c: char) -> bool {
    !is_direction_control(c) && matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
}
pub fn has_rtl(s: &str) -> bool {
    !s.is_ascii() && s.chars().any(is_rtl)
}
/// Borders, and the markers agents put in front of a line, never move.
fn is_wall(s: &str) -> bool {
    s.chars().next().is_some_and(|c| {
        matches!(
            c,
            '\u{2500}'..='\u{259F}' | '❯' | '›' | '⏺' | '●' | '•' | '⎿' | '✻'
        )
    })
}
fn mirror(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '(' => ')',
            ')' => '(',
            '[' => ']',
            ']' => '[',
            '{' => '}',
            '}' => '{',
            '<' => '>',
            '>' => '<',
            '«' => '»',
            '»' => '«',
            c => c,
        })
        .collect()
}

/// Plan a row. `inherit`: the row above was right-to-left, so this one may be
/// the rest of its paragraph. `align`: mirror right-to-left lines to the right.
pub fn plan_row(cells: &[Cell], inherit: bool, align: bool) -> Vec<Segment> {
    let blank = |i: usize| cells[i].text.trim().is_empty();
    let wall = |i: usize| is_wall(&cells[i].text);
    let mut out = Vec::new();
    let (mut i, mut field) = (0, 0); // field: first cell after the last wall
    while i < cells.len() {
        // Only borders start a new field; "⏺" and "❯" sit in the margin.
        if cells[i]
            .text
            .starts_with(|c| matches!(c, '\u{2500}'..='\u{259F}'))
        {
            field = i + 1;
        }
        if blank(i) || wall(i) {
            i += 1;
            continue;
        }
        // Extend to a wall or a gap of three blanks (columns, side panels).
        let (start, mut end, mut j) = (i, i + 1, i + 1);
        while j < cells.len() && !wall(j) && j - end < 3 {
            if !blank(j) {
                end = j + 1;
            }
            j += 1;
        }
        i = end;
        // "> text", "- text": a marker, not part of the sentence.
        let mut text = start;
        if matches!(cells[start].text.as_str(), ">" | "-" | "*" | "$" | "+")
            && start + 1 < end
            && blank(start + 1)
        {
            text = (start + 1..end).find(|&k| !blank(k)).unwrap_or(end);
        }
        if !cells[text..end].iter().any(|c| has_rtl(&c.text)) {
            continue;
        }
        let rtl = base_is_rtl(&cells[text..end], inherit);
        if !(rtl && align) {
            out.push(plan_segment(&cells[text..end], rtl));
            continue;
        }
        // Blank cells of one background, up to the next content. Compared with
        // each other, not with the text: selecting text changes its background.
        let mut room = end;
        while room < cells.len() && blank(room) && !wall(room) && cells[room].bg == cells[end].bg {
            room += 1;
        }
        if room < cells.len() && !blank(room) && !wall(room) {
            room = room.saturating_sub(2);
        }
        let right = room.saturating_sub(start - field).max(end);
        // Bullets travel with the sentence; a prompt sign stays put.
        let from = if matches!(cells[start].text.as_str(), ">" | "$") {
            text
        } else {
            start
        };
        out.push(plan_segment(&cells[from..right], true));
        i = right;
    }
    out
}

fn base_is_rtl(part: &[Cell], inherit: bool) -> bool {
    let line: String = part.iter().map(|c| c.text.as_str()).collect();
    if line.starts_with("//") || line.starts_with('#') || line.starts_with("/*") {
        return false; // code comments keep their place
    }
    inherit
        || line
            .chars()
            .filter(|c| !is_direction_control(*c))
            .find_map(|c| match bidi_class(c) {
                BidiClass::L => Some(false),
                BidiClass::R | BidiClass::AL => Some(true),
                _ => None,
            })
            == Some(true)
}

/// The Unicode rules flip "2026-12-15" to "15-12-2026" after an Arabic letter,
/// and move the sign in "50%", "+966" or "#113" to the other side. In a terminal
/// those must read as written, so the algorithm is shown a stand-in of the same
/// length that it treats as part of the number.
fn keep_numbers_whole(texts: &[String]) -> String {
    let one = |i: usize| texts.get(i).and_then(|t| t.chars().next()).unwrap_or(' ');
    let digit = |i: usize| one(i).is_numeric();
    (0..texts.len())
        .map(|i| {
            let after = i > 0 && digit(i - 1);
            let word_start = i == 0 || matches!(one(i - 1), ' ' | '(' | '[' | '"' | ':');
            match texts[i].as_str() {
                "-" if after && digit(i + 1) => ",",
                "%" if after => "0",
                "+" | "-" | "#" | "$" if word_start && digit(i + 1) => "0",
                t => t,
            }
        })
        .collect()
}

fn plan_segment(part: &[Cell], rtl: bool) -> Segment {
    let texts: Vec<String> = part
        .iter()
        .map(|c| {
            let t: String = c
                .text
                .chars()
                .filter(|c| !is_direction_control(*c))
                .collect();
            if t.is_empty() {
                " ".into()
            } else {
                t
            }
        })
        .collect();
    let line = keep_numbers_whole(&texts);
    let base = if rtl { Level::rtl() } else { Level::ltr() };
    let info = BidiInfo::new(&line, Some(base));
    let byte_levels = info.reordered_levels(&info.paragraphs[0], 0..line.len());
    let mut at = 0;
    let levels: Vec<Level> = texts
        .iter()
        .map(|t| {
            let l = byte_levels[at];
            at += t.len();
            l
        })
        .collect();
    let shaped = shape(&texts);
    let mut glyphs: Vec<Glyph> = BidiInfo::reorder_visual(&levels)
        .into_iter()
        .map(|k| Glyph {
            text: if levels[k].is_rtl() {
                mirror(&shaped[k])
            } else {
                shaped[k].clone()
            },
            src: part[k].col,
            width: if shaped[k].is_empty() {
                0
            } else {
                part[k].width
            },
        })
        .collect();
    // Each lam-alef freed a cell. Give it back as a blank after the text.
    for _ in shaped.iter().filter(|s| s.is_empty()) {
        let src = part[part.len() - 1].col;
        let pad = Glyph {
            text: " ".into(),
            src,
            width: 1,
        };
        glyphs.insert(if rtl { 0 } else { glyphs.len() }, pad);
    }
    Segment {
        start: part[0].col,
        rtl,
        glyphs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(s: &str) -> Vec<Cell> {
        s.chars()
            .enumerate()
            .map(|(i, c)| Cell {
                col: i as u16,
                width: 1,
                text: c.to_string(),
                bg: vt100::Color::Default,
            })
            .collect()
    }
    fn draw(s: &str, align: bool) -> String {
        let cells = row(s);
        let mut out: Vec<String> = cells.iter().map(|c| c.text.clone()).collect();
        for seg in plan_row(&cells, false, align) {
            let g: Vec<_> = seg.glyphs.iter().filter(|g| g.width > 0).collect();
            for (k, g) in g.iter().enumerate() {
                out[seg.start as usize + k] = g.text.clone();
            }
        }
        out.concat()
    }
    fn vis(s: &str) -> String {
        draw(s, false)
    }
    #[test]
    fn lam_alef_is_one_glyph_without_a_hole() {
        assert_eq!(vis("لا"), " \u{FEFB}");
        assert_eq!(vis("سلا"), " \u{FEFC}\u{FEB3}");
    }
    #[test]
    fn aligned_line_mirrors_its_margin() {
        assert_eq!(draw("  שלום      ", true), "      םולש  ");
        assert_eq!(draw("│ שלום     │", true), "│     םולש │");
    }
    #[test]
    fn bullets_move_right_and_prompts_stay() {
        assert_eq!(draw("  - שלום    ", true), "    םולש -  ");
        assert_eq!(draw("❯ שלום      ", true), "❯     םולש  ");
    }
    #[test]
    fn english_lines_and_comments_do_not_move() {
        assert_eq!(draw("run שלום      ", true), "run םולש      ");
        assert_eq!(draw("// שלום      ", true), "// םולש      ");
    }
    #[test]
    fn selecting_text_does_not_move_it() {
        let plain = row("  שלום      ");
        let mut selected = plain.clone();
        for c in &mut selected[2..6] {
            c.bg = vt100::Color::Idx(7);
        }
        assert_eq!(
            plan_row(&plain, false, true),
            plan_row(&selected, false, true)
        );
        // Half of the word selected, as during a drag.
        let mut part = plain.clone();
        for c in &mut part[4..6] {
            c.bg = vt100::Color::Idx(7);
        }
        assert_eq!(plan_row(&plain, false, true), plan_row(&part, false, true));
    }
    #[test]
    fn a_coloured_side_panel_ends_the_room() {
        let mut r = row("שלום            ");
        for c in &mut r[10..] {
            c.bg = vt100::Color::Idx(4);
        }
        assert_eq!(plan_row(&r, false, true)[0].width(), 10);
    }
    #[test]
    fn side_panel_is_not_overrun() {
        assert_eq!(draw("שלום          menu", true), "        םולש  menu");
    }
    #[test]
    fn hebrew_with_filename() {
        assert_eq!(vis("פתח config.json עכשיו"), "וישכע config.json חתפ");
    }
    #[test]
    fn hebrew_inside_english() {
        assert_eq!(vis("run שלום now"), "run םולש now");
    }
    #[test]
    fn arabic_joins() {
        assert_eq!(vis("سلام"), " \u{FEE1}\u{FEFC}\u{FEB3}");
    }
    #[test]
    fn borders_and_prompt_stay() {
        assert_eq!(vis("│ ❯ שלום │"), "│ ❯ םולש │");
    }
    #[test]
    fn numbers_read_as_written() {
        for n in [
            "2026-12-15",
            "050-123-4567",
            "+966501234567",
            "50%",
            "#113",
            "$20",
            "-5",
            "1.4.0",
            "10:30",
            "15/12/2026",
            "٢٠٢٦-١٢-١٥",
        ] {
            for word in ["رقم", "אב"] {
                let got = draw(&format!("{word} {n} {word}"), false);
                assert!(got.contains(n), "{n} became {got}");
            }
        }
    }
    #[test]
    fn a_dash_between_words_still_flips() {
        assert_eq!(vis("אב - גד"), "דג - בא");
    }
    #[test]
    fn hidden_direction_controls_cannot_reorder_a_command() {
        let word = [
            "ש",
            "\u{202E}r",
            "m",
            " ",
            "x\u{202C}",
            "\u{2067} ",
            "l",
            "s\u{2069}",
        ];
        let cells: Vec<Cell> = word
            .iter()
            .enumerate()
            .map(|(i, t)| Cell {
                col: i as u16,
                width: 1,
                text: t.to_string(),
                bg: vt100::Color::Default,
            })
            .collect();
        let text: String = plan_row(&cells, false, false)[0]
            .glyphs
            .iter()
            .map(|g| g.text.as_str())
            .collect();
        assert_eq!(text, "rm x lsש");
    }
    #[test]
    fn brackets_mirror() {
        assert_eq!(vis("אב (גד)"), "(דג) בא");
    }
    #[test]
    fn plain_text_has_no_plan() {
        assert!(plan_row(&row("ls -la │ héllo"), false, true).is_empty());
    }
}
