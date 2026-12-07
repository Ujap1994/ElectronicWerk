//! Pad shapes that ElectronicWerk keeps as polygons: KiCad's chamfered
//! rectangles and its custom pads of several shapes.
//!
//! Everything here works in KiCad's pad coordinates (millimetres, y down,
//! not turned); the caller converts the points.

use i_overlay::core::fill_rule::FillRule;
use i_overlay::float::simplify::SimplifyShape;

use crate::sexpr::Sexp;

/// A point in millimetres.
pub type Mm = [f64; 2];

/// How far a polygon may stay inside a true circle or arc (millimetres).
const TOLERANCE: f64 = 0.002;

/// The number of segments for a full circle of this radius.
fn segments(radius: f64) -> usize {
    if radius <= TOLERANCE {
        return 8;
    }
    let step = 2.0 * (1.0 - TOLERANCE / radius).clamp(-1.0, 1.0).acos();
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small positive count"
    )]
    let n = (std::f64::consts::TAU / step).ceil() as usize;
    n.clamp(8, 256)
}

/// A circle as a polygon.
fn circle(center: Mm, radius: f64) -> Vec<Mm> {
    let n = segments(radius);
    (0..n)
        .map(|i| {
            #[allow(clippy::cast_precision_loss, reason = "small counts")]
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect()
}

/// A line of some width with round ends.
fn stadium(a: Mm, b: Mm, width: f64) -> Vec<Mm> {
    let radius = width / 2.0;
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx.hypot(dy);
    if length < 1e-9 {
        return circle(a, radius);
    }
    let base = dy.atan2(dx);
    let half = segments(radius) / 2;
    let mut ring = Vec::with_capacity(2 * half + 2);
    // Half a circle around each end.
    for (center, start) in [
        (b, base - std::f64::consts::FRAC_PI_2),
        (a, base + std::f64::consts::FRAC_PI_2),
    ] {
        for i in 0..=half {
            #[allow(clippy::cast_precision_loss, reason = "small counts")]
            let t = start + std::f64::consts::PI * i as f64 / half as f64;
            ring.push([center[0] + radius * t.cos(), center[1] + radius * t.sin()]);
        }
    }
    ring
}

/// The chord points of an arc through three points (start, mid, end).
fn arc(start: Mm, mid: Mm, end: Mm) -> Vec<Mm> {
    let (ax, ay) = (start[0], start[1]);
    let (bx, by) = (mid[0], mid[1]);
    let (cx, cy) = (end[0], end[1]);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return vec![start, end];
    }
    let ux = ((ax * ax + ay * ay) * (by - cy)
        + (bx * bx + by * by) * (cy - ay)
        + (cx * cx + cy * cy) * (ay - by))
        / d;
    let uy = ((ax * ax + ay * ay) * (cx - bx)
        + (bx * bx + by * by) * (ax - cx)
        + (cx * cx + cy * cy) * (bx - ax))
        / d;
    let radius = (ax - ux).hypot(ay - uy);
    let angle = |p: Mm| (p[1] - uy).atan2(p[0] - ux);
    let (a0, am, a1) = (angle(start), angle(mid), angle(end));
    // Sweep from start to end through mid.
    let tau = std::f64::consts::TAU;
    let ccw = |from: f64, to: f64| (to - from).rem_euclid(tau);
    let sweep = if ccw(a0, am) <= ccw(a0, a1) {
        ccw(a0, a1)
    } else {
        -ccw(a1, a0)
    };
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "small counts"
    )]
    let n = ((segments(radius) as f64 * sweep.abs() / tau).ceil() as usize).max(2);
    (0..=n)
        .map(|i| {
            #[allow(clippy::cast_precision_loss, reason = "small counts")]
            let t = a0 + sweep * i as f64 / n as f64;
            [ux + radius * t.cos(), uy + radius * t.sin()]
        })
        .collect()
}

/// A path drawn with a width: one stadium per segment.
fn stroked(path: &[Mm], width: f64, out: &mut Vec<Vec<Mm>>) {
    if width <= 0.0 {
        return;
    }
    for pair in path.windows(2) {
        out.push(stadium(pair[0], pair[1], width));
    }
}

/// Which corners of a rectangle KiCad cuts (`(chamfer top_left …)`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools, reason = "one switch per corner")]
pub struct Corners {
    /// Top left (KiCad's y points down).
    pub top_left: bool,
    /// Top right.
    pub top_right: bool,
    /// Bottom right.
    pub bottom_right: bool,
    /// Bottom left.
    pub bottom_left: bool,
}

impl Corners {
    /// Reads `(chamfer top_left bottom_right …)`.
    #[must_use]
    pub fn of(node: Option<&Sexp<'_>>) -> Self {
        let has = |word: &str| node.is_some_and(|n| n.has_word(word));
        Self {
            top_left: has("top_left"),
            top_right: has("top_right"),
            bottom_right: has("bottom_right"),
            bottom_left: has("bottom_left"),
        }
    }

    /// `true` if any corner is cut.
    #[must_use]
    pub const fn any(self) -> bool {
        self.top_left || self.top_right || self.bottom_right || self.bottom_left
    }
}

/// A rectangle of `w` × `h` around the origin with the given corners cut
/// by `chamfer` and the others rounded with `radius` (as KiCad draws its
/// chamfered rectangles).
#[must_use]
pub fn chamfered_rect(w: f64, h: f64, radius: f64, chamfer: f64, corners: Corners) -> Vec<Mm> {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let short = w.min(h);
    let chamfer = chamfer.clamp(0.0, short / 2.0);
    let radius = radius.clamp(0.0, short / 2.0);
    let mut ring = Vec::new();
    // Clockwise on the screen (y down): top left, top right, bottom right,
    // bottom left; each corner with the angle its rounding starts at.
    let quarter = std::f64::consts::FRAC_PI_2;
    // `true`: the edge before the corner is a side edge (left or right).
    let list = [
        (
            corners.top_left,
            [-hw, -hh],
            [1.0, 1.0],
            2.0 * quarter,
            true,
        ),
        (
            corners.top_right,
            [hw, -hh],
            [-1.0, 1.0],
            3.0 * quarter,
            false,
        ),
        (corners.bottom_right, [hw, hh], [-1.0, -1.0], 0.0, true),
        (corners.bottom_left, [-hw, hh], [1.0, -1.0], quarter, false),
    ];
    for (cut, corner, inward, start, side_first) in list {
        let on_side = [corner[0], corner[1] + inward[1] * chamfer];
        let on_end = [corner[0] + inward[0] * chamfer, corner[1]];
        if cut && chamfer > 0.0 {
            if side_first {
                ring.extend([on_side, on_end]);
            } else {
                ring.extend([on_end, on_side]);
            }
        } else if radius > 0.0 {
            let center = [
                corner[0] + inward[0] * radius,
                corner[1] + inward[1] * radius,
            ];
            let n = (segments(radius) / 4).max(2);
            for i in 0..=n {
                #[allow(clippy::cast_precision_loss, reason = "small counts")]
                let t = start + quarter * i as f64 / n as f64;
                ring.push([center[0] + radius * t.cos(), center[1] + radius * t.sin()]);
            }
        } else {
            ring.push(corner);
        }
    }
    ring
}

fn xy(n: Option<&Sexp<'_>>) -> Option<Mm> {
    Some([n?.num(0)?, n?.num(1)?])
}

fn points(item: &Sexp<'_>) -> Vec<Mm> {
    item.get("pts")
        .map(|p| p.args().iter().filter_map(|node| xy(Some(node))).collect())
        .unwrap_or_default()
}

/// The copper of one primitive of a custom pad, added to `rings`; `false`
/// for a kind of primitive that is not known.
fn primitive(item: &Sexp<'_>, rings: &mut Vec<Vec<Mm>>) -> bool {
    let width = item.number("width").unwrap_or_else(|| {
        item.get("stroke")
            .and_then(|s| s.number("width"))
            .unwrap_or(0.0)
    });
    // Without `(fill …)` (KiCad 6 and 7) polygons are filled, and circles
    // and rectangles when drawn without a width.
    let fill = item.get("fill").map_or_else(
        || item.is("gr_poly") || width <= 0.0,
        |f| {
            matches!(f.arg(0), Some("yes" | "solid"))
                || f.value("type").is_some_and(|t| t != "none")
        },
    );
    let at = |name: &str| xy(item.get(name));
    match item.head() {
        Some("gr_poly") => {
            let pts = points(item);
            if pts.len() >= 3 {
                let mut closed = pts.clone();
                closed.push(pts[0]);
                stroked(&closed, width, rings);
                if fill || width <= 0.0 {
                    rings.push(pts);
                }
            }
        }
        Some("gr_circle") => {
            if let (Some(center), Some(end)) = (at("center"), at("end")) {
                let radius = (end[0] - center[0]).hypot(end[1] - center[1]);
                if fill || width <= 0.0 {
                    rings.push(circle(center, radius + width / 2.0));
                } else {
                    let mut ring = circle(center, radius);
                    ring.push(ring[0]);
                    stroked(&ring, width, rings);
                }
            }
        }
        Some("gr_rect") => {
            if let (Some(a), Some(b)) = (at("start"), at("end")) {
                let ring = vec![a, [b[0], a[1]], b, [a[0], b[1]]];
                let mut closed = ring.clone();
                closed.push(a);
                stroked(&closed, width, rings);
                if fill {
                    rings.push(ring);
                }
            }
        }
        Some("gr_line") => {
            if let (Some(a), Some(b)) = (at("start"), at("end")) {
                rings.push(stadium(a, b, width));
            }
        }
        Some("gr_arc") => {
            if let (Some(a), Some(m), Some(b)) = (at("start"), at("mid"), at("end")) {
                stroked(&arc(a, m, b), width, rings);
            }
        }
        Some("gr_curve") => {
            let pts = points(item);
            if pts.len() == 4 {
                let path: Vec<Mm> = (0..=16)
                    .map(|i| bezier(&pts, f64::from(i) / 16.0))
                    .collect();
                stroked(&path, width, rings);
            }
        }
        // Annotations of the pad editor: no copper.
        Some("gr_bbox" | "gr_vector") | None => {}
        Some(_) => return false,
    }
    true
}

/// The outline of a custom pad: the anchor (`rect` or `circle` of the pad
/// size) united with every primitive. Returns the outline and whether
/// something was left out (a second separate piece, a hole).
#[must_use]
pub fn custom(node: &Sexp<'_>, size: Mm, circle_anchor: bool) -> (Vec<Mm>, bool) {
    let mut rings: Vec<Vec<Mm>> = Vec::new();
    let (hw, hh) = (size[0] / 2.0, size[1] / 2.0);
    if size[0] > 0.0 && size[1] > 0.0 {
        rings.push(if circle_anchor {
            circle([0.0, 0.0], hw)
        } else {
            vec![[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]]
        });
    }
    let mut dropped = false;
    if let Some(primitives) = node.get("primitives") {
        for item in primitives.args() {
            dropped |= !primitive(item, &mut rings);
        }
    }
    let (outline, more) = union(rings);
    (outline, dropped || more)
}

#[allow(clippy::many_single_char_names, reason = "the terms of the formula")]
fn bezier(p: &[Mm], t: f64) -> Mm {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [
        a * p[0][0] + b * p[1][0] + c * p[2][0] + d * p[3][0],
        a * p[0][1] + b * p[1][1] + c * p[2][1] + d * p[3][1],
    ]
}

fn signed_area(ring: &[Mm]) -> f64 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// The union of the rings: the outline of the largest piece, and whether
/// other pieces or holes were left out.
fn union(rings: Vec<Vec<Mm>>) -> (Vec<Mm>, bool) {
    let shapes: Vec<Vec<Vec<Mm>>> = rings
        .into_iter()
        .filter(|ring| ring.len() >= 3)
        .map(|mut ring| {
            if signed_area(&ring) < 0.0 {
                ring.reverse();
            }
            vec![ring]
        })
        .collect();
    if shapes.is_empty() {
        return (Vec::new(), false);
    }
    let united = shapes.simplify_shape(FillRule::NonZero);
    let more = united.len() > 1 || united.iter().any(|shape| shape.len() > 1);
    let outline = united
        .into_iter()
        .filter_map(|shape| shape.into_iter().next())
        .max_by(|a, b| signed_area(a).abs().total_cmp(&signed_area(b).abs()))
        .unwrap_or_default();
    (outline, more)
}
