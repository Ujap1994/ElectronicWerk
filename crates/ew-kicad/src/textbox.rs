//! KiCad text boxes and tables (`text_box`, `gr_text_box`, `fp_text_box`,
//! `table`): ElectronicWerk has no such items, so they become a text, laid
//! out and wrapped in the box as KiCad does, and the lines of the frame.
//!
//! Everything here is in KiCad's millimetres (y down); the callers convert.

use ew_model::text::{HAlign, TextStyle, VAlign};

use crate::common;
use crate::sexpr::Sexp;

/// The advance of a character of ElectronicWerk's text, in text heights
/// (the scene draws every character this wide).
const ADVANCE: f64 = 0.6 / 0.73;

/// A point in millimetres.
pub type Mm = (f64, f64);

/// A text placed in a box.
#[derive(Debug, Clone)]
pub struct BoxText {
    /// The text, wrapped to the width of the box.
    pub text: String,
    /// Where the text is anchored (its alignment says how).
    pub at: Mm,
    /// Angle in degrees.
    pub angle: f64,
    /// Style (size, alignment).
    pub style: TextStyle,
    /// The box: two opposite corners.
    pub rect: (Mm, Mm),
    /// Mirrored (on the bottom of a board).
    pub mirrored: bool,
}

/// A line of a frame.
pub type Line = (Mm, Mm);

/// Margins: left, top, right, bottom.
fn margins(node: &Sexp<'_>, size: f64) -> [f64; 4] {
    let default = size * 0.75;
    node.get("margins").map_or([default; 4], |m| {
        [0, 1, 2, 3].map(|i| m.num(i).unwrap_or(default))
    })
}

/// The box of a text box or cell: `(start …) (end …)`, `(pts …)` (four
/// corners) or `(at …) (size …)`. `y_up`: the file's y points up (symbol
/// libraries); the box is returned with y down all the same.
fn rect(node: &Sexp<'_>, y_up: bool) -> Option<(Mm, Mm)> {
    let sign = if y_up { -1.0 } else { 1.0 };
    let xy = |n: Option<&Sexp<'_>>| -> Option<Mm> { Some((n?.num(0)?, sign * n?.num(1)?)) };
    if let (Some(a), Some(b)) = (xy(node.get("start")), xy(node.get("end"))) {
        return Some((a, b));
    }
    if let Some(pts) = node.get("pts") {
        let points: Vec<Mm> = pts
            .args()
            .iter()
            .filter_map(|p| Some((p.num(0)?, sign * p.num(1)?)))
            .collect();
        let min = points
            .iter()
            .fold((f64::MAX, f64::MAX), |m, p| (m.0.min(p.0), m.1.min(p.1)));
        let max = points
            .iter()
            .fold((f64::MIN, f64::MIN), |m, p| (m.0.max(p.0), m.1.max(p.1)));
        return (points.len() >= 2).then_some((min, max));
    }
    let at = xy(node.get("at"))?;
    let size = node.get("size")?;
    let (w, h) = (size.num(0)?, size.num(1)?);
    // In a symbol library KiCad's box runs up from `at` (checked against
    // KiCad's own plot); on sheets and boards it runs down.
    if y_up {
        return Some(((at.0, at.1 - h), (at.0 + w, at.1)));
    }
    Some((at, (at.0 + w, at.1 + h)))
}

/// Wraps a text at spaces so that no line is wider than `width`.
#[must_use]
pub fn wrap(text: &str, width: f64, size: f64) -> String {
    let per_char = ADVANCE * size;
    if per_char <= 0.0 || width <= 0.0 {
        return text.to_owned();
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small positive count"
    )]
    let room = ((width / per_char).floor() as usize).max(1);
    let mut out: Vec<String> = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split(' ') {
            let needed =
                line.chars().count() + usize::from(!line.is_empty()) + word.chars().count();
            if !line.is_empty() && needed > room {
                out.push(std::mem::take(&mut line));
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    out.join("\n")
}

/// A text box or table cell: its text, wrapped and placed in the box.
#[must_use]
pub fn text_box(node: &Sexp<'_>) -> Option<BoxText> {
    placed(node, false)
}

/// A text box of a symbol library (y up in the file; the result has y
/// down like the others).
#[must_use]
pub fn symbol_text_box(node: &Sexp<'_>) -> Option<BoxText> {
    placed(node, true)
}

fn placed(node: &Sexp<'_>, y_up: bool) -> Option<BoxText> {
    let ((x0, y0), (x1, y1)) = rect(node, y_up)?;
    let (left, right) = (x0.min(x1), x0.max(x1));
    let (top, bottom) = (y0.min(y1), y0.max(y1));
    let mut style = common::text_style(node.get("effects"));
    let size = style.size as f64 / 1e6;
    let [ml, mt, mr, mb] = margins(node, size);
    let angle = node
        .get("angle")
        .and_then(|a| a.num(0))
        .or_else(|| node.get("at").and_then(|a| a.num(2)))
        .unwrap_or(0.0);
    // A vertical text runs along the height of the box.
    let vertical = (angle.rem_euclid(180.0) - 90.0).abs() < 1.0;
    let room = if vertical {
        (bottom - top) - mt - mb
    } else {
        (right - left) - ml - mr
    };
    let text = wrap(node.arg(0).unwrap_or_default(), room, size);
    // KiCad aligns a text box's text in the box; centre when not given.
    let x = match style.h_align {
        HAlign::Left => left + ml,
        HAlign::Center => f64::midpoint(left, right),
        HAlign::Right => right - mr,
    };
    let y = match style.v_align {
        VAlign::Top => top + mt,
        VAlign::Center => f64::midpoint(top, bottom),
        VAlign::Bottom => bottom - mb,
    };
    if style.thickness == 0 {
        style.thickness = style.size / 8;
    }
    Some(BoxText {
        text,
        at: (x, y),
        angle,
        style,
        rect: ((left, top), (right, bottom)),
        mirrored: node
            .get("effects")
            .and_then(|e| e.get("justify"))
            .is_some_and(|j| j.has_word("mirror")),
    })
}

/// The four sides of a box.
#[must_use]
pub fn sides(((x0, y0), (x1, y1)): (Mm, Mm)) -> [Line; 4] {
    [
        ((x0, y0), (x1, y0)),
        ((x1, y0), (x1, y1)),
        ((x1, y1), (x0, y1)),
        ((x0, y1), (x0, y0)),
    ]
}

/// Whether a text box has a border: `(border yes)` on boards; in a
/// schematic, a stroke that is not negative.
#[must_use]
pub fn has_border(node: &Sexp<'_>) -> bool {
    match node.value("border") {
        Some(value) => value == "yes",
        None => node
            .get("stroke")
            .and_then(|s| s.number("width"))
            .is_none_or(|w| w >= 0.0),
    }
}

/// The width of a stroke in millimetres (0: the default).
#[must_use]
pub fn stroke_width(node: Option<&Sexp<'_>>) -> f64 {
    node.and_then(|n| n.get("stroke"))
        .and_then(|s| s.number("width"))
        .unwrap_or(0.0)
        .max(0.0)
}

/// A table: the text of every cell and the lines of its frame (outer
/// border, the line under the header, row and column separators).
#[derive(Debug, Clone, Default)]
pub struct Table {
    /// The cells' texts.
    pub cells: Vec<BoxText>,
    /// The outer border and the line under the header.
    pub border: Vec<Line>,
    /// Width of the border (mm, 0: default).
    pub border_width: f64,
    /// Lines between rows and columns.
    pub separators: Vec<Line>,
    /// Width of the separators (mm, 0: default).
    pub separator_width: f64,
}

/// Reads a `(table …)`.
#[must_use]
pub fn table(node: &Sexp<'_>) -> Table {
    let mut out = Table::default();
    let cells: Vec<&Sexp<'_>> = node
        .get("cells")
        .map(|c| {
            c.args()
                .iter()
                .filter(|cell| cell.is("table_cell"))
                .collect()
        })
        .unwrap_or_default();
    let mut boxes: Vec<(Mm, Mm)> = Vec::new();
    for cell in cells {
        // Cells covered by a merged neighbour have no span of their own.
        let span = cell.get("span");
        if span.is_some_and(|s| s.num(0) == Some(0.0) || s.num(1) == Some(0.0)) {
            continue;
        }
        if let Some(text) = text_box(cell) {
            boxes.push(text.rect);
            if !text.text.trim().is_empty() {
                out.cells.push(text);
            }
        }
    }
    if boxes.is_empty() {
        return out;
    }
    let left = boxes.iter().map(|b| b.0.0).fold(f64::MAX, f64::min);
    let top = boxes.iter().map(|b| b.0.1).fold(f64::MAX, f64::min);
    let right = boxes.iter().map(|b| b.1.0).fold(f64::MIN, f64::max);
    let bottom = boxes.iter().map(|b| b.1.1).fold(f64::MIN, f64::max);
    let yes = |parent: Option<&Sexp<'_>>, name: &str| {
        parent
            .and_then(|p| p.value(name))
            .is_none_or(|v| v == "yes")
    };
    let border = node.get("border");
    let separators = node.get("separators");
    out.border_width = stroke_width(border);
    out.separator_width = stroke_width(separators);
    if yes(border, "external") {
        out.border.extend(sides(((left, top), (right, bottom))));
    }
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let mut header_line = None;
    for &((x0, y0), (x1, y1)) in &boxes {
        if near(y0, top) && !near(y1, bottom) {
            header_line = Some(y1);
        }
        if yes(separators, "rows") && !near(y1, bottom) {
            out.separators.push(((x0, y1), (x1, y1)));
        }
        if yes(separators, "cols") && !near(x1, right) {
            out.separators.push(((x1, y0), (x1, y1)));
        }
    }
    if yes(border, "header")
        && !yes(separators, "rows")
        && let Some(y) = header_line
    {
        out.border.push(((left, y), (right, y)));
    }
    // Neighbouring cells share their sides: draw each line once.
    let key = |line: &Line| {
        let round = |v: f64| (v * 1e4).round() as i64;
        let (a, b) = *line;
        let (a, b) = if (a.0, a.1) <= (b.0, b.1) {
            (a, b)
        } else {
            (b, a)
        };
        (round(a.0), round(a.1), round(b.0), round(b.1))
    };
    let mut seen = std::collections::HashSet::new();
    out.separators.retain(|line| seen.insert(key(line)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sexpr::parse;

    #[test]
    fn long_lines_are_wrapped_at_spaces() {
        // 10 characters of 1 mm text need 8.2 mm.
        let text = wrap("one two three four", 8.3, 1.0);
        assert_eq!(text, "one two\nthree four");
        assert_eq!(wrap("short", 100.0, 1.0), "short");
        assert_eq!(wrap("a\nb c", 100.0, 1.0), "a\nb c");
    }

    #[test]
    fn the_text_of_a_box_sits_inside_its_margins() {
        let node = parse(
            r#"(text_box "Note" (at 10 20 0) (size 30 10) (margins 1 2 1 2)
                (effects (font (size 1.27 1.27)) (justify left top)))"#,
        )
        .unwrap();
        let text = text_box(&node).unwrap();
        assert_eq!(text.at, (11.0, 22.0));
        assert_eq!(text.rect, ((10.0, 20.0), (40.0, 30.0)));
    }

    #[test]
    fn a_symbol_text_box_runs_up_from_its_corner() {
        // As KiCad 10 plots it: the box spans y 4 to 7 of the file (y up).
        let node = parse(
            r#"(text_box "Hi" (at -8 4 0) (size 6 3) (margins 0.5 0.5 0.5 0.5)
                (effects (font (size 1 1)) (justify left top)))"#,
        )
        .unwrap();
        let text = symbol_text_box(&node).unwrap();
        // Returned with y down.
        assert_eq!(text.rect, ((-8.0, -7.0), (-2.0, -4.0)));
        assert_eq!(text.at, (-7.5, -6.5));
    }

    #[test]
    fn a_table_has_its_border_and_separators_once() {
        let node = parse(
            r#"(table (column_count 2)
                (border (external yes) (header yes) (stroke (width 0.1)))
                (separators (rows yes) (cols yes) (stroke (width 0.05)))
                (cells
                  (table_cell "A" (start 0 0) (end 10 4) (span 1 1))
                  (table_cell "B" (start 10 0) (end 30 4) (span 1 1))
                  (table_cell "1" (start 0 4) (end 10 8) (span 1 1))
                  (table_cell "2" (start 10 4) (end 30 8) (span 1 1))))"#,
        )
        .unwrap();
        let table = table(&node);
        assert_eq!(table.cells.len(), 4);
        assert_eq!(table.border.len(), 4);
        // One row line (two cells), one column line (two cells).
        assert_eq!(table.separators.len(), 4);
        assert!((table.border_width - 0.1).abs() < 1e-9);
    }
}
