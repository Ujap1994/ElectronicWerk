//! Converts model geometry into scene primitives.

use ew_model::shape::{Geometry, LineStyle};

use crate::builder::SceneBuilder;
use crate::geom::{self, P, Xform};

/// Where and how to draw a geometry: an optional stroke (layer, width) and
/// an optional fill layer.
#[derive(Debug, Clone, Copy)]
pub struct Paint {
    /// Stroke layer and width (0 = hairline).
    pub stroke: Option<(usize, f64)>,
    /// Fill layer.
    pub fill: Option<usize>,
}

impl Paint {
    /// Stroke, plus a fill on the same layer if `filled`.
    pub const fn board(layer: usize, width: f64, filled: bool) -> Self {
        Self {
            stroke: Some((layer, width)),
            fill: if filled { Some(layer) } else { None },
        }
    }
}

/// Segments used for full circles drawn as polygons.
const BEZIER_STEPS: usize = 24;

/// Segments of a circle or arc drawn dashed.
const CIRCLE_STEPS: u32 = 64;

/// Draws a geometry placed with `xf`.
pub fn geometry(b: &mut SceneBuilder, obj: u32, g: &Geometry, paint: Paint, xf: &Xform) {
    match g {
        Geometry::Line { start, end } => {
            if let Some((layer, width)) = paint.stroke {
                b.segment(layer, obj, xf.point(*start), xf.point(*end), width);
            }
        }
        Geometry::Rect { start, end } => {
            let corners = [
                P::new(start.x as f64, start.y as f64),
                P::new(end.x as f64, start.y as f64),
                P::new(end.x as f64, end.y as f64),
                P::new(start.x as f64, end.y as f64),
            ]
            .map(|p| xf.apply(p));
            polygon(b, obj, &corners, paint);
        }
        Geometry::Circle { center, radius } => {
            let center = xf.point(*center);
            let radius = *radius as f64;
            let same_layer =
                matches!((paint.stroke, paint.fill), (Some((s, _)), Some(f)) if s == f);
            if let Some(fill) = paint.fill {
                let extra = if same_layer {
                    paint.stroke.map_or(0.0, |(_, w)| w / 2.0)
                } else {
                    0.0
                };
                b.circle(fill, obj, center, radius + extra, 0.0);
            }
            if let Some((layer, width)) = paint.stroke {
                if !same_layer {
                    let half = (width / 2.0).max(0.0);
                    b.arc(
                        layer,
                        obj,
                        center,
                        radius,
                        0.0,
                        std::f64::consts::TAU,
                        half * 2.0,
                    );
                }
            }
        }
        Geometry::Arc { start, mid, end } => {
            let (first, middle, last) = (xf.point(*start), xf.point(*mid), xf.point(*end));
            if let Some((layer, width)) = paint.stroke {
                match geom::arc_through(first, middle, last) {
                    Some((center, radius, from, sweep)) => {
                        b.arc(layer, obj, center, radius, from, sweep, width);
                    }
                    None => b.segment(layer, obj, first, last, width),
                }
            }
        }
        Geometry::Polyline { points } => {
            let points: Vec<P> = points.iter().map(|p| xf.point(*p)).collect();
            if let Some(fill) = paint.fill {
                b.polygon(fill, obj, &points, &[], 0);
            }
            if let Some((layer, width)) = paint.stroke {
                b.polyline(layer, obj, &points, false, width);
            }
        }
        Geometry::Polygon { points } => {
            let points: Vec<P> = points.iter().map(|p| xf.point(*p)).collect();
            polygon(b, obj, &points, paint);
        }
        Geometry::Bezier {
            start,
            control1,
            control2,
            end,
        } => {
            let points = geom::bezier(
                xf.point(*start),
                xf.point(*control1),
                xf.point(*control2),
                xf.point(*end),
                BEZIER_STEPS,
            );
            if let Some((layer, width)) = paint.stroke {
                b.polyline(layer, obj, &points, false, width);
            }
        }
    }
}

/// A closed polygon with optional fill and stroke.
pub fn polygon(b: &mut SceneBuilder, obj: u32, points: &[P], paint: Paint) {
    if let Some(fill) = paint.fill {
        b.polygon(fill, obj, points, &[], 0);
    }
    if let Some((layer, width)) = paint.stroke {
        if paint.fill != Some(layer) || width > 0.0 {
            b.polyline(layer, obj, points, true, width);
        }
    }
}

/// The path of a geometry's outline, and whether it is closed.
fn outline_path(g: &Geometry, xf: &Xform) -> (Vec<P>, bool) {
    match g {
        Geometry::Line { start, end } => (vec![xf.point(*start), xf.point(*end)], false),
        Geometry::Rect { start, end } => (
            [
                P::new(start.x as f64, start.y as f64),
                P::new(end.x as f64, start.y as f64),
                P::new(end.x as f64, end.y as f64),
                P::new(start.x as f64, end.y as f64),
            ]
            .map(|p| xf.apply(p))
            .to_vec(),
            true,
        ),
        Geometry::Circle { center, radius } => {
            let center = xf.point(*center);
            let radius = *radius as f64;
            (
                (0..CIRCLE_STEPS)
                    .map(|i| {
                        let a = std::f64::consts::TAU * f64::from(i) / f64::from(CIRCLE_STEPS);
                        P::new(center.x + radius * a.cos(), center.y + radius * a.sin())
                    })
                    .collect(),
                true,
            )
        }
        Geometry::Arc { start, mid, end } => {
            let (first, middle, last) = (xf.point(*start), xf.point(*mid), xf.point(*end));
            match geom::arc_through(first, middle, last) {
                Some((center, radius, from, sweep)) => (
                    (0..=CIRCLE_STEPS)
                        .map(|i| {
                            let a = from + sweep * f64::from(i) / f64::from(CIRCLE_STEPS);
                            P::new(center.x + radius * a.cos(), center.y + radius * a.sin())
                        })
                        .collect(),
                    false,
                ),
                None => (vec![first, last], false),
            }
        }
        Geometry::Polyline { points } => (points.iter().map(|p| xf.point(*p)).collect(), false),
        Geometry::Polygon { points } => (points.iter().map(|p| xf.point(*p)).collect(), true),
        Geometry::Bezier {
            start,
            control1,
            control2,
            end,
        } => (
            geom::bezier(
                xf.point(*start),
                xf.point(*control1),
                xf.point(*control2),
                xf.point(*end),
                BEZIER_STEPS,
            ),
            false,
        ),
    }
}

/// The dash pattern of a line style, as lengths of marks and gaps (KiCad's
/// proportions: a dash 11 widths long, a dot a fifth of a width, gaps of
/// two widths plus three dots).
fn pattern(style: LineStyle, width: f64) -> Vec<f64> {
    let dash = 11.0 * width;
    let dot = 0.2 * width;
    let gap = 3.0 * dot + 2.0 * width;
    match style {
        LineStyle::Solid => Vec::new(),
        LineStyle::Dash => vec![dash, gap],
        LineStyle::Dot => vec![dot, gap],
        LineStyle::DashDot => vec![dash, gap, dot, gap],
    }
}

/// The outline of a geometry drawn in a line style: dashes and dots along
/// the path, the pattern running on over corners.
fn dashed(
    b: &mut SceneBuilder,
    obj: u32,
    g: &Geometry,
    (layer, width): (usize, f64),
    style: LineStyle,
    xf: &Xform,
) {
    let marks = pattern(style, width);
    let (mut path, closed) = outline_path(g, xf);
    if marks.is_empty() || marks.iter().sum::<f64>() <= 0.0 {
        b.polyline(layer, obj, &path, closed, width);
        return;
    }
    if closed && let Some(first) = path.first().copied() {
        path.push(first);
    }
    // Where in the pattern the walk is: the mark index and what is left
    // of it.
    let mut index = 0;
    let mut left = marks[0];
    for pair in path.windows(2) {
        let (a, c) = (pair[0], pair[1]);
        let length = c.sub(a).len();
        let mut done = 0.0;
        while done < length {
            let step = left.min(length - done);
            if index % 2 == 0 {
                let from = a.add(c.sub(a).scale(done / length));
                let to = a.add(c.sub(a).scale((done + step) / length));
                b.segment(layer, obj, from, to, width);
            }
            done += step;
            left -= step;
            if left <= 1e-9 {
                index = (index + 1) % marks.len();
                left = marks[index];
            }
        }
    }
}

/// Draws a geometry with a line style: solid as [`geometry`] does, else
/// its fill and a dashed or dotted outline.
pub fn styled(
    b: &mut SceneBuilder,
    obj: u32,
    g: &Geometry,
    paint: Paint,
    style: LineStyle,
    xf: &Xform,
) {
    let Some(stroke) = paint.stroke.filter(|_| style != LineStyle::Solid) else {
        geometry(b, obj, g, paint, xf);
        return;
    };
    if paint.fill.is_some() {
        geometry(
            b,
            obj,
            g,
            Paint {
                stroke: None,
                fill: paint.fill,
            },
            xf,
        );
    }
    dashed(b, obj, g, stroke, style, xf);
}
