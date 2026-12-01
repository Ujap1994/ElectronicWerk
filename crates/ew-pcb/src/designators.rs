//! Placing the designators of parts on the silkscreen where they can be
//! read: beside the part (or inside a large one), never on a pad, a hole,
//! another silkscreen line or text, or the board edge.
//!
//! For each part the places are tried in a fixed order — inside the body
//! when it is large enough, then above, below, left and right of it, at the
//! corners, upright and turned by 90°, a little farther out each round —
//! and the first free one wins. Designators already shown stay where they
//! are and count as obstacles; each new one becomes an obstacle for the
//! next. The text keeps its size; texts are measured by the caller (the
//! stroke font lives with the outputs).

use std::collections::HashSet;

use ew_model::id::Id;
use ew_model::layer::{Layer, Side};
use ew_model::pcb::{FootprintInstance, FootprintTextKind, Pcb};
use ew_model::text::{HAlign, VAlign};
use ew_model::units::{Angle, Nm, Point};
use rstar::{AABB, RTree, RTreeObject};
use serde::Serialize;

use crate::geom::{self, BBox, Shape, V};
use crate::items::{Board, footprint_xform};

/// How designators are placed.
#[derive(Debug, Clone)]
pub struct Options {
    /// Only these parts (empty: every part whose designator is hidden).
    pub footprints: Vec<Id>,
    /// Distance to pads, holes and the board edge (nm).
    pub clearance: Nm,
    /// Distance from the body of the part (nm).
    pub gap: Nm,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            footprints: Vec::new(),
            clearance: 150_000,
            gap: 200_000,
        }
    }
}

/// A designator in its new place, in the coordinates of its footprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    /// The footprint.
    pub footprint: Id,
    /// Index of the text in the footprint.
    pub text: usize,
    /// Position (footprint coordinates, centre of the text).
    pub at: Point,
    /// Rotation (footprint coordinates).
    pub rotation: Angle,
}

/// The result: the new places and the parts without room.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    /// Designators with a place.
    pub placed: Vec<Placed>,
    /// Designators of the parts that found no free place.
    pub no_room: Vec<String>,
}

struct Obstacle {
    shape: Shape,
    bbox: BBox,
}

impl RTreeObject for Obstacle {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(
            [self.bbox.min.x, self.bbox.min.y],
            [self.bbox.max.x, self.bbox.max.y],
        )
    }
}

fn obstacle(shape: Shape) -> Obstacle {
    Obstacle {
        bbox: shape.bbox(),
        shape,
    }
}

fn side_of(fp: &FootprintInstance, layer: Layer) -> Option<Side> {
    let Layer::Silkscreen(side) = layer else {
        return None;
    };
    Some(if fp.side == Side::Bottom {
        side.flipped()
    } else {
        side
    })
}

/// An upright box of a text: centre, width and height.
fn text_box(center: V, w: f64, h: f64) -> Shape {
    let (hw, hh) = (w / 2.0, h / 2.0);
    Shape::polygon(
        vec![
            V::new(center.x - hw, center.y - hh),
            V::new(center.x + hw, center.y - hh),
            V::new(center.x + hw, center.y + hh),
            V::new(center.x - hw, center.y + hh),
        ],
        Vec::new(),
        0.0,
    )
}

/// The box of a shown text on the board, from its centre and angle.
fn rotated_box(center: V, w: f64, h: f64, radians: f64) -> Shape {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let corner = |x: f64, y: f64| V::new(x, y).rotate(radians).add(center);
    Shape::polygon(
        vec![
            corner(-hw, -hh),
            corner(hw, -hh),
            corner(hw, hh),
            corner(-hw, hh),
        ],
        Vec::new(),
        0.0,
    )
}

/// Places the designators of a board. `measure` gives the width and height
/// of a text of a size (nm).
#[must_use]
#[allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "one pass: obstacles, then every part in turn; board lengths fit"
)]
pub fn place(pcb: &Pcb, options: &Options, measure: &dyn Fn(&str, f64) -> (f64, f64)) -> Outcome {
    let board = Board::new(pcb);
    let clearance = options.clearance as f64;
    let gap = options.gap as f64;
    let wanted: HashSet<Id> = options.footprints.iter().copied().collect();
    // Which designators move: those asked for, else the hidden ones.
    let moves = |fp: &FootprintInstance, index: usize| -> bool {
        let Some(text) = fp.texts.get(index) else {
            return false;
        };
        if text.kind != FootprintTextKind::Designator || side_of(fp, text.layer).is_none() {
            return false;
        }
        if wanted.is_empty() {
            !text.visible
        } else {
            wanted.contains(&fp.id)
        }
    };
    let mut obstacles: [Vec<Obstacle>; 2] = [Vec::new(), Vec::new()];
    let slot = |side: Side| usize::from(side == Side::Bottom);
    // Exposed copper (pad openings in the mask) and holes.
    for (side, index) in &board.exposed {
        let item = &board.copper[*index];
        obstacles[slot(*side)].push(obstacle(Shape {
            core: item.shape.core.clone(),
            radius: item.shape.radius + clearance,
        }));
    }
    for hole in &board.holes {
        for side in [Side::Top, Side::Bottom] {
            obstacles[slot(side)].push(obstacle(Shape {
                core: hole.shape.core.clone(),
                radius: hole.shape.radius + clearance,
            }));
        }
    }
    // Silkscreen lines.
    for silk in &board.silk {
        obstacles[slot(silk.side)].push(obstacle(Shape {
            core: silk.shape.core.clone(),
            radius: silk.shape.radius + clearance / 2.0,
        }));
    }
    // Texts that stay.
    for fp in &pcb.footprints {
        let xf = footprint_xform(fp);
        for (index, text) in fp.texts.iter().enumerate() {
            let Some(side) = side_of(fp, text.layer) else {
                continue;
            };
            if !text.visible || moves(fp, index) {
                continue;
            }
            let (w, h) = measure(&fp.shown_text(text), text.style.size as f64);
            let thick = text.style.thickness as f64;
            let local = geom::radians(text.rotation);
            let angle = if xf.mirror { -local } else { local } + xf.angle;
            obstacles[slot(side)].push(obstacle(rotated_box(
                xf.apply(V::of(text.at)),
                w + thick,
                h + thick,
                angle,
            )));
        }
    }
    for text in &pcb.texts {
        let Layer::Silkscreen(side) = text.layer else {
            continue;
        };
        let (w, h) = measure(&text.text, text.style.size as f64);
        let thick = text.style.thickness as f64;
        obstacles[slot(side)].push(obstacle(rotated_box(
            V::of(text.at),
            w + thick,
            h + thick,
            geom::radians(text.rotation),
        )));
    }
    let mut trees: [RTree<Obstacle>; 2] = obstacles.map(RTree::bulk_load);
    let free = |tree: &RTree<Obstacle>, shape: &Shape| -> bool {
        let bbox = shape.bbox();
        let area = AABB::from_corners([bbox.min.x, bbox.min.y], [bbox.max.x, bbox.max.y]);
        !tree
            .locate_in_envelope_intersecting(area)
            .any(|o| o.shape.touches(shape))
    };
    // The parts: small ones first (they have the fewest places).
    let mut parts: Vec<(&FootprintInstance, usize, BBox)> = Vec::new();
    for fp in &pcb.footprints {
        let Some(index) = (0..fp.texts.len()).find(|&i| moves(fp, i)) else {
            continue;
        };
        let body = board
            .courtyards
            .iter()
            .filter(|c| c.footprint == fp.id)
            .flat_map(|c| c.shapes.iter())
            .fold(BBox::EMPTY, |b, s| b.union(s.bbox()));
        let body = if body.is_empty() {
            let xf = footprint_xform(fp);
            fp.pads.iter().fold(BBox::of(V::of(fp.at)), |b, pad| {
                b.union(crate::items::pad_shape(pad, &xf, 0.0).bbox())
            })
        } else {
            body
        };
        parts.push((fp, index, body));
    }
    parts.sort_by(|a, b| {
        let area = |bbox: &BBox| (bbox.max.x - bbox.min.x) * (bbox.max.y - bbox.min.y);
        area(&a.2)
            .total_cmp(&area(&b.2))
            .then_with(|| a.0.designator.cmp(&b.0.designator))
    });
    let mut out = Outcome::default();
    for (fp, index, body) in parts {
        let text = &fp.texts[index];
        let Some(side) = side_of(fp, text.layer) else {
            continue;
        };
        let (w, h) = measure(&fp.shown_text(text), text.style.size as f64);
        let thick = text.style.thickness as f64;
        let (w, h) = (w + thick, h + thick);
        let center = V::new(
            f64::midpoint(body.min.x, body.max.x),
            f64::midpoint(body.min.y, body.max.y),
        );
        let mut candidates: Vec<(V, bool)> = Vec::new();
        // Inside a large body (a socket, a module).
        for upright in [false, true] {
            let (bw, bh) = if upright { (h, w) } else { (w, h) };
            if bw + 2.0 * gap < body.max.x - body.min.x && bh + 2.0 * gap < body.max.y - body.min.y
            {
                candidates.push((center, upright));
            }
        }
        for round in 0..3 {
            let d = gap + f64::from(round) * 400_000.0;
            for upright in [false, true] {
                let (bw, bh) = if upright { (h, w) } else { (w, h) };
                let above = body.max.y + d + bh / 2.0;
                let below = body.min.y - d - bh / 2.0;
                let left = body.min.x - d - bw / 2.0;
                let right = body.max.x + d + bw / 2.0;
                for at in [
                    V::new(center.x, above),
                    V::new(center.x, below),
                    V::new(left, center.y),
                    V::new(right, center.y),
                    V::new(body.min.x + bw / 2.0, above),
                    V::new(body.max.x - bw / 2.0, above),
                    V::new(body.min.x + bw / 2.0, below),
                    V::new(body.max.x - bw / 2.0, below),
                    V::new(left, body.max.y - bh / 2.0),
                    V::new(left, body.min.y + bh / 2.0),
                    V::new(right, body.max.y - bh / 2.0),
                    V::new(right, body.min.y + bh / 2.0),
                ] {
                    candidates.push((at, upright));
                }
            }
        }
        let tree = &mut trees[slot(side)];
        let found = candidates.into_iter().find(|&(at, upright)| {
            let (bw, bh) = if upright { (h, w) } else { (w, h) };
            let shape = text_box(at, bw, bh);
            board.outline.contains(at)
                && board.outline.edge_gap(&shape, clearance).is_none()
                && free(tree, &shape)
        });
        let Some((at, upright)) = found else {
            out.no_room.push(fp.designator.clone());
            continue;
        };
        let (bw, bh) = if upright { (h, w) } else { (w, h) };
        tree.insert(obstacle(text_box(at, bw + clearance, bh + clearance)));
        // Back into the footprint's coordinates.
        let xf = footprint_xform(fp);
        let local = at.sub(xf.offset).rotate(-xf.angle);
        let local = if xf.mirror {
            V::new(-local.x, local.y)
        } else {
            local
        };
        let absolute = if upright {
            std::f64::consts::FRAC_PI_2
        } else {
            0.0
        };
        let rotation = absolute - xf.angle;
        let rotation = if xf.mirror { -rotation } else { rotation };
        out.placed.push(Placed {
            footprint: fp.id,
            text: index,
            at: local.point(),
            rotation: Angle::from_degrees_f64(rotation.to_degrees().round().rem_euclid(360.0))
                .unwrap_or(Angle::ZERO),
        });
    }
    out.no_room.sort();
    out
}

/// Applies the places to a footprint: the designator is shown, centred, at
/// its new place.
pub fn apply(fp: &mut FootprintInstance, placed: &Placed) {
    if let Some(text) = fp.texts.get_mut(placed.text) {
        text.at = placed.at;
        text.rotation = placed.rotation;
        text.visible = true;
        text.style.h_align = HAlign::Center;
        text.style.v_align = VAlign::Center;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::tests::board_with;
    use ew_model::pcb::{BoardShape, FootprintText};
    use ew_model::shape::Geometry;
    use ew_model::units::um;

    /// Monospace: 0.6 of the size per character, one size high.
    #[allow(clippy::cast_precision_loss, reason = "short texts")]
    fn measure(text: &str, size: f64) -> (f64, f64) {
        (text.chars().count() as f64 * 0.6 * size, size)
    }

    fn hidden_designator() -> FootprintText {
        serde_json::from_value(serde_json::json!({
            "layer": "silk.top", "at": [0, 0],
            "style": {"size": 800_000, "thickness": 120_000},
            "visible": false
        }))
        .unwrap()
    }

    #[test]
    fn hidden_designators_get_a_free_place_beside_their_part() {
        let mut pcb = board_with(vec![(Point::mm(-1, 0), None), (Point::mm(1, 0), None)]);
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::mm(-10, -10),
                end: Point::mm(10, 10),
            },
            width: um(100),
            filled: false,
        });
        let id = pcb.footprints.iter().next().unwrap().id;
        let mut fp = pcb.footprints.get(id).unwrap().clone();
        fp.texts.push(hidden_designator());
        pcb.footprints.insert(fp.clone());
        let outcome = place(&pcb, &Options::default(), &measure);
        assert_eq!(outcome.no_room, Vec::<String>::new());
        assert_eq!(outcome.placed.len(), 1);
        apply(&mut fp, &outcome.placed[0]);
        let text = &fp.texts[0];
        assert!(text.visible);
        // Clear of both pads (1 mm squares at ±1 mm) by the clearance.
        let (w, h) = measure("U1", 800_000.0);
        let (w, h) = (w + 120_000.0, h + 120_000.0);
        let at = V::of(text.at);
        let upright = text.rotation.degrees().rem_euclid(180.0) > 45.0;
        let (bw, bh) = if upright { (h, w) } else { (w, h) };
        let text_shape = text_box(at, bw, bh);
        for pad in &fp.pads {
            let pad_shape = crate::items::pad_shape(pad, &footprint_xform(&fp), 0.0);
            let gap = pad_shape.gap(&text_shape, 1e6).unwrap_or(1e6);
            assert!(gap >= 149_000.0, "{gap} at {at:?}");
        }
        // Shown designators stay where they are and are not placed again.
        pcb.footprints.insert(fp);
        assert_eq!(place(&pcb, &Options::default(), &measure).placed.len(), 0);
    }

    #[test]
    fn a_part_without_room_is_named() {
        let mut pcb = board_with(vec![(Point::mm(0, 0), None)]);
        // A board just larger than the pad: no room for any text.
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::new(-700_000, -700_000),
                end: Point::new(700_000, 700_000),
            },
            width: um(100),
            filled: false,
        });
        let id = pcb.footprints.iter().next().unwrap().id;
        let mut fp = pcb.footprints.get(id).unwrap().clone();
        fp.texts.push(hidden_designator());
        pcb.footprints.insert(fp);
        let outcome = place(&pcb, &Options::default(), &measure);
        assert_eq!(outcome.no_room, ["U1"]);
        assert_eq!(outcome.placed.len(), 0);
    }
}
