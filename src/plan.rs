//! Decides, for one screen row, which column ranges to repaint and how.
use crate::shape::shape;
use unicode_bidi::{bidi_class, BidiClass, BidiInfo, Level};

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub col: u16,
    pub width: u16,
    pub text: String,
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

fn is_rtl(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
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
/// the rest of its paragraph.
pub fn plan_row(cells: &[Cell], inherit: bool) -> Vec<Segment> {
    let blank = |i: usize| cells[i].text.trim().is_empty();
    let wall = |i: usize| is_wall(&cells[i].text);
    let mut out = Vec::new();
    let mut i = 0;
    while i < cells.len() {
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
        out.push(plan_segment(&cells[text..end], rtl));
    }
    out
}

fn base_is_rtl(part: &[Cell], inherit: bool) -> bool {
    let line: String = part.iter().map(|c| c.text.as_str()).collect();
    if line.starts_with("//") || line.starts_with('#') || line.starts_with("/*") {
        return false; // code comments keep their place
    }
    inherit
        || line.chars().find_map(|c| match bidi_class(c) {
            BidiClass::L => Some(false),
            BidiClass::R | BidiClass::AL => Some(true),
            _ => None,
        }) == Some(true)
}

fn plan_segment(part: &[Cell], rtl: bool) -> Segment {
    let texts: Vec<String> = part
        .iter()
        .map(|c| {
            if c.text.is_empty() {
                " ".into()
            } else {
                c.text.clone()
            }
        })
        .collect();
    let line = texts.concat();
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
            })
            .collect()
    }
    fn vis(s: &str) -> String {
        let cells = row(s);
        let mut out: Vec<String> = cells.iter().map(|c| c.text.clone()).collect();
        for seg in plan_row(&cells, false) {
            let g: Vec<_> = seg.glyphs.iter().filter(|g| g.width > 0).collect();
            for (k, g) in g.iter().enumerate() {
                out[seg.start as usize + k] = g.text.clone();
            }
        }
        out.concat()
    }
    #[test]
    fn lam_alef_is_one_glyph_without_a_hole() {
        assert_eq!(vis("لا"), " \u{FEFB}");
        assert_eq!(vis("سلا"), " \u{FEFC}\u{FEB3}");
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
    fn brackets_mirror() {
        assert_eq!(vis("אב (גד)"), "(דג) בא");
    }
    #[test]
    fn plain_text_has_no_plan() {
        assert!(plan_row(&row("ls -la │ héllo"), false).is_empty());
    }
}
