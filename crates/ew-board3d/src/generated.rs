//! Bodies for parts without a 3D model, made from the footprint: the kind
//! of package from its pads (two pads of a chip, leads around a body, pads
//! under it, a ball grid, two rows or one row of through-hole pins) and the
//! body from its fabrication outline (else the courtyard, else the pads).
//! The pieces are the prisms of the parametric package models
//! ([`crate::package`]), triangulated for the 3D view.
//!
//! Coordinates are millimetres in the footprint, z up from the board.

use ew_model::layer::{Layer, Side};
use ew_model::pcb::{FootprintInstance, PadKind, PadShape};
use ew_model::shape::Geometry;

use crate::mesh::Mesh;
use crate::mm;
use crate::package::{PackageSpec, PadPlace, Terminals, prisms};
use crate::step::solids::Prism;

const BODY: [f32; 3] = [0.12, 0.12, 0.13];
const METAL: [f32; 3] = [0.78, 0.78, 0.8];

/// A generated body: prisms and where they go in the footprint.
struct Body {
    prisms: Vec<Prism>,
    /// Added after the turn (mm).
    offset: [f64; 2],
    /// The prisms are drawn along x and turned by 90° into place.
    turned: bool,
}

/// The box of the points of the graphics on a layer (mm).
fn layer_box(fp: &FootprintInstance, layer: Layer) -> Option<[f64; 4]> {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for graphic in fp.graphics.iter().filter(|g| g.layer == layer) {
        let points = match &graphic.geometry {
            Geometry::Circle { center, radius } => vec![
                [
                    mm(center.x as f64 - *radius as f64),
                    mm(center.y as f64 - *radius as f64),
                ],
                [
                    mm(center.x as f64 + *radius as f64),
                    mm(center.y as f64 + *radius as f64),
                ],
            ],
            geometry => geometry
                .points()
                .iter()
                .map(|p| [mm(p.x as f64), mm(p.y as f64)])
                .collect(),
        };
        for [x, y] in points {
            b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
        }
    }
    (b[0] < b[2] && b[1] < b[3]).then_some(b)
}

fn pads_of(fp: &FootprintInstance) -> Vec<(PadPlace, PadKind, PadShape)> {
    fp.pads
        .iter()
        .filter(|pad| !pad.number.is_empty() && pad.kind != PadKind::NpThroughHole)
        .map(|pad| {
            let turned = (pad.rotation.millidegrees() / 90_000) % 2 != 0;
            let (w, h) = (mm(pad.size.w as f64), mm(pad.size.h as f64));
            (
                PadPlace {
                    number: pad.number.clone(),
                    at: [mm(pad.at.x as f64), mm(pad.at.y as f64)],
                    size: if turned { [h, w] } else { [w, h] },
                },
                pad.kind,
                pad.shape.clone(),
            )
        })
        .collect()
}

fn pad_box(pads: &[(PadPlace, PadKind, PadShape)]) -> [f64; 4] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for (pad, _, _) in pads {
        b = [
            b[0].min(pad.at[0] - pad.size[0] / 2.0),
            b[1].min(pad.at[1] - pad.size[1] / 2.0),
            b[2].max(pad.at[0] + pad.size[0] / 2.0),
            b[3].max(pad.at[1] + pad.size[1] / 2.0),
        ];
    }
    b
}

/// The pads moved to a frame around `center` (and turned by -90°).
fn framed(pads: &[(PadPlace, PadKind, PadShape)], center: [f64; 2], turned: bool) -> Vec<PadPlace> {
    pads.iter()
        .map(|(pad, _, _)| {
            let (x, y) = (pad.at[0] - center[0], pad.at[1] - center[1]);
            let (at, size) = if turned {
                ([y, -x], [pad.size[1], pad.size[0]])
            } else {
                ([x, y], pad.size)
            };
            PadPlace {
                number: pad.number.clone(),
                at,
                size,
            }
        })
        .collect()
}

fn cuboid(min: [f64; 3], max: [f64; 3], color: [f32; 3]) -> Prism {
    Prism {
        outline: vec![
            [min[0], min[1], min[2]],
            [max[0], min[1], min[2]],
            [max[0], max[1], min[2]],
            [min[0], max[1], min[2]],
        ],
        holes: Vec::new(),
        extrude: [0.0, 0.0, max[2] - min[2]],
        color,
    }
}

fn distinct(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for v in values {
        if !out.iter().any(|o| (o - v).abs() < 0.05) {
            out.push(v);
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

/// A plain block over an area with pins through the board (connectors and
/// whatever else has no better guess).
fn block(
    area: [f64; 4],
    height: f64,
    pins: &[(PadPlace, PadKind, PadShape)],
    tall_pins: bool,
) -> Body {
    let mut prisms = vec![cuboid(
        [area[0], area[1], 0.0],
        [area[2], area[3], height],
        BODY,
    )];
    for (pad, kind, _) in pins {
        if *kind == PadKind::ThroughHole {
            let w = (pad.size[0].min(pad.size[1]) * 0.4).clamp(0.3, 1.0);
            let top = if tall_pins { height + 6.0 } else { 0.4 };
            prisms.push(cuboid(
                [pad.at[0] - w / 2.0, pad.at[1] - w / 2.0, -3.0],
                [pad.at[0] + w / 2.0, pad.at[1] + w / 2.0, top],
                METAL,
            ));
        }
    }
    Body {
        prisms,
        offset: [0.0, 0.0],
        turned: false,
    }
}

#[allow(clippy::too_many_lines, reason = "one guess per kind of package")]
fn guess(fp: &FootprintInstance) -> Option<Body> {
    let pads = pads_of(fp);
    if pads.len() < 2 {
        // Mounting holes, fiducials, test points: no body.
        return None;
    }
    let name = fp.footprint.to_lowercase();
    let pads_area = pad_box(&pads);
    let fab = layer_box(fp, Layer::Fabrication(Side::Top));
    let court = layer_box(fp, Layer::Courtyard(Side::Top))
        .map(|b| [b[0] + 0.25, b[1] + 0.25, b[2] - 0.25, b[3] - 0.25]);
    let area = fab.or(court).unwrap_or(pads_area);
    let smd = pads.iter().all(|(_, kind, _)| *kind == PadKind::Smd);
    let connector = [
        "conn",
        "pinheader",
        "pinsocket",
        "header",
        "jst",
        "molex",
        "terminal",
        "usb",
        "socket",
        "jack",
        "switch",
        "button",
    ]
    .iter()
    .any(|word| name.contains(word));
    if connector {
        let tall = name.contains("pinheader") && !smd;
        let height = if name.contains("pinheader") || name.contains("pinsocket") {
            2.5
        } else if smd {
            3.0
        } else {
            6.0
        };
        return Some(block(area, height, &pads, tall));
    }

    // Two pads: a chip (resistor, capacitor, diode, inductor).
    if smd && pads.len() == 2 {
        let (a, b) = (&pads[0].0, &pads[1].0);
        let turned = (a.at[1] - b.at[1]).abs() > (a.at[0] - b.at[0]).abs();
        let center = [
            f64::midpoint(a.at[0], b.at[0]),
            f64::midpoint(a.at[1], b.at[1]),
        ];
        let local = framed(&pads, center, turned);
        let reach = local
            .iter()
            .map(|p| p.at[0].abs() + p.size[0] / 2.0)
            .fold(0.0, f64::max);
        let across = local.iter().map(|p| p.size[1]).fold(0.0, f64::max);
        let (fab_l, fab_w) = match fab {
            Some(f) if turned => (f[3] - f[1], f[2] - f[0]),
            Some(f) => (f[2] - f[0], f[3] - f[1]),
            None => (reach * 2.0 * 0.85, across * 0.9),
        };
        let length = fab_l.min(reach * 2.0).max(0.4);
        let width = fab_w.min(across * 1.2).max(0.2);
        let cap = local
            .iter()
            .map(|p| p.size[0])
            .fold(f64::INFINITY, f64::min)
            * 0.45;
        let spec = PackageSpec {
            name: fp.footprint.clone(),
            terminals: Terminals::Chip,
            body: [length, width],
            height: (width * 0.55).clamp(0.3, 2.5),
            standoff: 0.0,
            span: [length, width],
            lead_width: width,
            lead_thickness: 0.05,
            foot: cap.min(length * 0.3),
            pads: local,
            exposed: None,
        };
        return Some(Body {
            prisms: prisms(&spec),
            offset: center,
            turned,
        });
    }

    // Through-hole: two rows (DIP), one row (TO-92, TO-220), else a block.
    if !smd {
        let xs = distinct(pads.iter().map(|(p, _, _)| p.at[0]));
        let ys = distinct(pads.iter().map(|(p, _, _)| p.at[1]));
        let two_rows = |values: &[f64]| values.len() == 2 && pads.len() >= 4;
        if two_rows(&xs) || two_rows(&ys) {
            let turned = !two_rows(&xs);
            let center = [
                f64::midpoint(pads_area[0], pads_area[2]),
                f64::midpoint(pads_area[1], pads_area[3]),
            ];
            let local = framed(&pads, center, turned);
            let row = local.iter().map(|p| p.at[0].abs()).fold(0.0, f64::max);
            let length = local.iter().map(|p| p.at[1].abs()).fold(0.0, f64::max) * 2.0 + 1.5;
            let spec = PackageSpec {
                name: fp.footprint.clone(),
                terminals: Terminals::Dip,
                body: [(row * 2.0 - 1.2).max(1.0), length],
                height: 3.3,
                standoff: 0.5,
                span: [row * 2.0, length],
                lead_width: 0.5,
                lead_thickness: 0.25,
                foot: 0.5,
                pads: local,
                exposed: None,
            };
            return Some(Body {
                prisms: prisms(&spec),
                offset: center,
                turned,
            });
        }
        let one_row = (ys.len() == 1 || xs.len() == 1) && pads.len() <= 5;
        if one_row
            && ["to-92", "to92", "to-220", "to220", "inline"]
                .iter()
                .any(|word| name.contains(word))
        {
            let turned = xs.len() == 1;
            let center = [
                f64::midpoint(pads_area[0], pads_area[2]),
                f64::midpoint(pads_area[1], pads_area[3]),
            ];
            let local = framed(&pads, center, turned);
            let tab = name.contains("220");
            let span = local.iter().map(|p| p.at[0].abs()).fold(0.0, f64::max) * 2.0;
            let spec = PackageSpec {
                name: fp.footprint.clone(),
                terminals: Terminals::Inline { tab },
                body: if tab {
                    [10.0, 4.5]
                } else {
                    [(span + 1.6).max(4.5), 3.6]
                },
                height: if tab { 9.0 } else { 4.5 },
                standoff: if tab { 3.0 } else { 2.0 },
                span: [span, 0.0],
                lead_width: 0.5,
                lead_thickness: 0.4,
                foot: 0.5,
                pads: local,
                exposed: None,
            };
            return Some(Body {
                prisms: prisms(&spec),
                offset: center,
                turned,
            });
        }
        return Some(block(area, 3.0, &pads, false));
    }

    // Surface-mount packages with a body: centred on its outline.
    let center = [
        f64::midpoint(area[0], area[2]),
        f64::midpoint(area[1], area[3]),
    ];
    let body = [area[2] - area[0], area[3] - area[1]];
    let local = framed(&pads, center, false);
    let round = pads
        .iter()
        .filter(|(_, _, shape)| *shape == PadShape::Circle)
        .count();
    if round == pads.len() && pads.len() >= 9 {
        let ball = local
            .iter()
            .map(|p| p.size[0])
            .fold(f64::INFINITY, f64::min);
        let spec = PackageSpec {
            name: fp.footprint.clone(),
            terminals: Terminals::Balls,
            body,
            height: 1.2,
            standoff: 0.3,
            span: body,
            lead_width: ball,
            lead_thickness: ball,
            foot: ball,
            pads: local,
            exposed: None,
        };
        return Some(Body {
            prisms: prisms(&spec),
            offset: center,
            turned: false,
        });
    }
    // The largest pad near the middle is an exposed pad.
    let exposed = local
        .iter()
        .filter(|p| p.at[0].abs() < body[0] * 0.25 && p.at[1].abs() < body[1] * 0.25)
        .max_by(|a, b| (a.size[0] * a.size[1]).total_cmp(&(b.size[0] * b.size[1])))
        .map(|p| (p.number.clone(), p.size));
    let (bx, by) = (body[0] / 2.0, body[1] / 2.0);
    let outside = local
        .iter()
        .filter(|p| exposed.as_ref().is_none_or(|(n, _)| *n != p.number))
        .filter(|p| p.at[0].abs() > bx || p.at[1].abs() > by)
        .count();
    let leads = local.len() - usize::from(exposed.is_some());
    let gull = outside * 2 > leads;
    let span = [
        local
            .iter()
            .map(|p| p.at[0].abs() + p.size[0] / 2.0)
            .fold(0.0, f64::max)
            * 2.0,
        local
            .iter()
            .map(|p| p.at[1].abs() + p.size[1] / 2.0)
            .fold(0.0, f64::max)
            * 2.0,
    ];
    let narrow = local
        .iter()
        .map(|p| p.size[0].min(p.size[1]))
        .fold(f64::INFINITY, f64::min);
    let long = local
        .iter()
        .map(|p| p.size[0].max(p.size[1]))
        .fold(0.0, f64::max);
    let small = body[0].min(body[1]) < 2.0;
    let spec = PackageSpec {
        name: fp.footprint.clone(),
        terminals: if gull {
            Terminals::GullWing
        } else {
            Terminals::NoLead
        },
        body,
        height: if gull {
            if small { 1.1 } else { 1.6 }
        } else {
            0.85
        },
        standoff: if gull { 0.1 } else { 0.0 },
        span,
        lead_width: (narrow * 0.65).max(0.15),
        lead_thickness: 0.15,
        foot: (long * 0.55).max(0.2),
        pads: local,
        exposed,
    };
    Some(Body {
        prisms: prisms(&spec),
        offset: center,
        turned: false,
    })
}

// --- Triangles -------------------------------------------------------------------

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: [f64; 3]) -> [f64; 3] {
    let length = dot(a, a).sqrt();
    if length < 1e-12 {
        [0.0, 0.0, 1.0]
    } else {
        [a[0] / length, a[1] / length, a[2] / length]
    }
}

/// Ear clipping of a simple polygon given in 2D, counter-clockwise: the
/// triangles as index triples.
fn ears(points: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let mut left: Vec<usize> = (0..points.len()).collect();
    let mut out = Vec::new();
    let area2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut guard = 0;
    while left.len() > 3 && guard < 10_000 {
        guard += 1;
        let n = left.len();
        let mut clipped = false;
        for i in 0..n {
            let (ia, ib, ic) = (left[(i + n - 1) % n], left[i], left[(i + 1) % n]);
            let (a, b, c) = (points[ia], points[ib], points[ic]);
            if area2(a, b, c) <= 1e-12 {
                continue;
            }
            let inside = left.iter().any(|&j| {
                j != ia
                    && j != ib
                    && j != ic
                    && area2(a, b, points[j]) >= 0.0
                    && area2(b, c, points[j]) >= 0.0
                    && area2(c, a, points[j]) >= 0.0
            });
            if !inside {
                out.push([ia, ib, ic]);
                left.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Degenerate rest: a fan.
            break;
        }
    }
    for i in 1..left.len().saturating_sub(1) {
        out.push([left[0], left[i], left[i + 1]]);
    }
    out
}

/// The triangles of a prism (its holes are left out: the generated bodies
/// have none).
fn prism_mesh(prism: &Prism) -> Mesh {
    let mut mesh = Mesh::default();
    let points = &prism.outline;
    if points.len() < 3 {
        return mesh;
    }
    // The plane of the outline (Newell's normal) and 2D axes in it.
    let mut normal = [0.0; 3];
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
        normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
        normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    let n = unit(normal);
    let u = unit(sub(points[1], points[0]));
    let v = cross(n, u);
    let flat: Vec<[f64; 2]> = points
        .iter()
        .map(|p| {
            let d = sub(*p, points[0]);
            [dot(d, u), dot(d, v)]
        })
        .collect();
    let triangles = ears(&flat);
    let e = prism.extrude;
    let along = dot(e, n).signum();
    let top: Vec<[f64; 3]> = points
        .iter()
        .map(|p| [p[0] + e[0], p[1] + e[1], p[2] + e[2]])
        .collect();
    let mut push = |a: [f64; 3], b: [f64; 3], c: [f64; 3], normal: [f64; 3]| {
        let base = u32::try_from(mesh.positions.len()).unwrap_or(u32::MAX);
        for p in [a, b, c] {
            mesh.positions.push([p[0] as f32, p[1] as f32, p[2] as f32]);
            mesh.normals
                .push([normal[0] as f32, normal[1] as f32, normal[2] as f32]);
        }
        mesh.indices.extend([base, base + 1, base + 2]);
    };
    let outward = [n[0] * along, n[1] * along, n[2] * along];
    let inward = [-outward[0], -outward[1], -outward[2]];
    for [a, b, c] in &triangles {
        if along > 0.0 {
            push(top[*a], top[*b], top[*c], outward);
            push(points[*a], points[*c], points[*b], inward);
        } else {
            push(top[*a], top[*c], top[*b], outward);
            push(points[*a], points[*b], points[*c], inward);
        }
    }
    for i in 0..points.len() {
        let j = (i + 1) % points.len();
        let d = sub(points[j], points[i]);
        let side = unit(cross(d, e));
        let side = [side[0] * along, side[1] * along, side[2] * along];
        if along > 0.0 {
            push(points[i], points[j], top[j], side);
            push(points[i], top[j], top[i], side);
        } else {
            push(points[i], top[j], points[j], side);
            push(points[i], top[i], top[j], side);
        }
    }
    mesh
}

/// The generated body of a footprint without a model: one mesh per colour
/// (mm, footprint coordinates, z up); `None` when there is no body to guess
/// (mounting holes, fiducials, single test points).
#[must_use]
pub fn package_meshes(fp: &FootprintInstance) -> Option<Vec<([f32; 3], Mesh)>> {
    let body = guess(fp)?;
    let mut by_color: Vec<([f32; 3], Mesh)> = Vec::new();
    for prism in &body.prisms {
        let mut placed = prism.clone();
        let place = |p: [f64; 3]| -> [f64; 3] {
            let [x, y] = if body.turned {
                [-p[1], p[0]]
            } else {
                [p[0], p[1]]
            };
            [x + body.offset[0], y + body.offset[1], p[2]]
        };
        placed.outline = placed.outline.iter().map(|p| place(*p)).collect();
        let e = placed.extrude;
        placed.extrude = if body.turned { [-e[1], e[0], e[2]] } else { e };
        let mesh = prism_mesh(&placed);
        // Colours are constants of the generator: equal bits, equal colour.
        let same = |color: &[f32; 3]| color.map(f32::to_bits) == prism.color.map(f32::to_bits);
        match by_color.iter_mut().find(|(color, _)| same(color)) {
            Some((_, all)) => all.append(&mesh),
            None => by_color.push((prism.color, mesh)),
        }
    }
    (!by_color.is_empty()).then_some(by_color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_prism_is_closed_and_faces_outwards() {
        let mesh = prism_mesh(&cuboid([0.0, 0.0, 0.0], [2.0, 1.0, 0.5], BODY));
        // 2 caps × 2 triangles + 4 walls × 2 triangles.
        assert_eq!(mesh.triangles(), 12);
        // Every triangle's winding agrees with its normal.
        for t in mesh.indices.chunks(3) {
            let p = |i: u32| {
                let v = mesh.positions[i as usize];
                [f64::from(v[0]), f64::from(v[1]), f64::from(v[2])]
            };
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let n = mesh.normals[t[0] as usize];
            let face = cross(sub(b, a), sub(c, a));
            let agree = dot(face, [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])]);
            assert!(agree > 0.0, "triangle {t:?}");
        }
    }

    #[test]
    fn ear_clipping_handles_a_concave_outline() {
        // An L shape: 6 corners, 4 triangles.
        let l = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        assert_eq!(ears(&l).len(), 4);
    }
}
