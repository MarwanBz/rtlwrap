//! Arabic joining with Unicode presentation forms, one glyph per cell.

/// (letter, isolated form, number of forms). Forms are laid out in Unicode as
/// isolated, final, initial, medial. Two forms means it never joins forward.
const FORMS: &[(char, u32, u8)] = &[
    ('ء', 0xFE80, 1),
    ('آ', 0xFE81, 2),
    ('أ', 0xFE83, 2),
    ('ؤ', 0xFE85, 2),
    ('إ', 0xFE87, 2),
    ('ئ', 0xFE89, 4),
    ('ا', 0xFE8D, 2),
    ('ب', 0xFE8F, 4),
    ('ة', 0xFE93, 2),
    ('ت', 0xFE95, 4),
    ('ث', 0xFE99, 4),
    ('ج', 0xFE9D, 4),
    ('ح', 0xFEA1, 4),
    ('خ', 0xFEA5, 4),
    ('د', 0xFEA9, 2),
    ('ذ', 0xFEAB, 2),
    ('ر', 0xFEAD, 2),
    ('ز', 0xFEAF, 2),
    ('س', 0xFEB1, 4),
    ('ش', 0xFEB5, 4),
    ('ص', 0xFEB9, 4),
    ('ض', 0xFEBD, 4),
    ('ط', 0xFEC1, 4),
    ('ظ', 0xFEC5, 4),
    ('ع', 0xFEC9, 4),
    ('غ', 0xFECD, 4),
    ('ف', 0xFED1, 4),
    ('ق', 0xFED5, 4),
    ('ك', 0xFED9, 4),
    ('ل', 0xFEDD, 4),
    ('م', 0xFEE1, 4),
    ('ن', 0xFEE5, 4),
    ('ه', 0xFEE9, 4),
    ('و', 0xFEED, 2),
    ('ى', 0xFEEF, 2),
    ('ي', 0xFEF1, 4),
    // Persian, Urdu, Sindhi
    ('ٱ', 0xFB50, 2),
    ('پ', 0xFB56, 4),
    ('ٹ', 0xFB66, 4),
    ('چ', 0xFB7A, 4),
    ('ڈ', 0xFB88, 2),
    ('ژ', 0xFB8A, 2),
    ('ڑ', 0xFB8C, 2),
    ('ک', 0xFB8E, 4),
    ('گ', 0xFB92, 4),
    ('ں', 0xFB9E, 2),
    ('ہ', 0xFBA6, 4),
    ('ھ', 0xFBAA, 4),
    ('ے', 0xFBAE, 2),
    ('ۓ', 0xFBB0, 2),
    ('ی', 0xFBFC, 4),
];
const TATWEEL: char = '\u{640}';

fn forms(c: char) -> Option<(u32, u8)> {
    FORMS.iter().find(|f| f.0 == c).map(|f| (f.1, f.2))
}
fn joins_next(cell: &str) -> bool {
    let c = cell.chars().next().unwrap_or(' ');
    !cell.contains('\u{200C}') && (c == TATWEEL || forms(c).is_some_and(|f| f.1 == 4))
}
fn joins_prev(cell: &str) -> bool {
    let c = cell.chars().next().unwrap_or(' ');
    c == TATWEEL || forms(c).is_some_and(|f| f.1 >= 2)
}

fn lam_alef(alef: char) -> Option<u32> {
    Some(match alef {
        'آ' => 0xFEF5,
        'أ' => 0xFEF7,
        'إ' => 0xFEF9,
        'ا' => 0xFEFB,
        _ => return None,
    })
}
fn starts(cell: &str, c: char) -> bool {
    cell.starts_with(c)
}

/// Shape cells given in logical order. Marks stay in their letter's cell. A
/// lam-alef pair becomes one glyph in the lam's cell and leaves the alef empty.
pub fn shape(cells: &[String]) -> Vec<String> {
    let mut out = letters(cells);
    for i in 1..cells.len() {
        let (lam, alef) = (&cells[i - 1], &cells[i]);
        let Some(lig) = alef.chars().next().and_then(lam_alef) else {
            continue;
        };
        if !starts(lam, 'ل') || lam.contains('\u{200C}') {
            continue;
        }
        let joined = i >= 2 && joins_next(&cells[i - 2]);
        let mut s = String::from(char::from_u32(lig + joined as u32).unwrap());
        s.extend(lam.chars().skip(1).chain(alef.chars().skip(1)));
        out[i - 1] = s;
        out[i].clear();
    }
    // Some fonts replace these whole words with one narrow sign, which leaves
    // a hole in the grid. An invisible character between two letters stops it.
    for (word, at) in [("ريال", 1), ("الله", 1)] {
        let n = word.chars().count();
        for i in 0..(cells.len() + 1).saturating_sub(n) {
            if word
                .chars()
                .zip(&cells[i..])
                .all(|(c, cell)| starts(cell, c))
            {
                out[i + at].push('\u{200C}');
            }
        }
    }
    out
}
fn letters(cells: &[String]) -> Vec<String> {
    (0..cells.len())
        .map(|i| {
            let mut chars = cells[i].chars();
            let Some((base, n)) = chars.next().and_then(forms) else {
                return cells[i].clone();
            };
            let prev = n >= 2 && i > 0 && joins_next(&cells[i - 1]);
            let next = joins_next(&cells[i]) && cells.get(i + 1).is_some_and(|c| joins_prev(c));
            let form = match (prev, next) {
                (false, false) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (true, true) => 3,
            };
            let mut s = String::from(char::from_u32(base + form).unwrap());
            s.extend(chars.filter(|c| *c != '\u{200C}' && *c != '\u{200D}'));
            s
        })
        .collect()
}
