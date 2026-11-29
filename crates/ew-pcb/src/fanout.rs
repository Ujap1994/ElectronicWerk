//! Fan-out of BGA and QFN parts: a short track and a via at every pad, so
//! the pads under and around a part reach the other layers.
//!
//! The pads of a part are recognised by their arrangement:
//!
//! - **A grid** (BGA, LGA): the pads fill at least half of a grid of three
//!   rows and columns or more. A _dog-bone_ puts the via in the middle of
//!   the four pads next to it, diagonally away from the centre of the part
//!   (so every quarter of the array points outwards).
//! - **Rows along the edges** (QFN, QFP, SOIC, …): every pad leads
//!   outwards, along its long side (a square pad: towards the nearest
//!   edge). Its via sits beyond the pad end; where the pads are too close
//!   for vias side by side, every other via moves out by one via (rows are
//!   staggered). A large pad in the middle (an exposed pad) can get a grid
//!   of thermal vias.
//!
//! _Via in pad_ puts the via into the pad itself (filled and capped,
//! IPC-4761 type VII, so solder cannot run into the hole); _auto_ uses a
//! dog-bone where it fits and the pad otherwise. Every track and via keeps
//! the clearances to the board, to the other new copper and the hole
//! distances; pads without a net, nets with one pad, pads that are already
//! connected and through-hole pads are left out.

use std::collections::HashMap;

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Side};
use ew_model::pcb::{FootprintInstance, Pad, PadKind, Pcb, Track, Via, ViaFill};
use ew_model::rules::Rules;
use serde::{Deserialize, Serialize};

use crate::geom::{BBox, Shape, V, point_segment};
use crate::items::{footprint_xform, pad_shape};
use crate::route::{Corners, Request, Router};
use crate::rules::{NoZones, Props};

/// Where the vias go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// A dog-bone where it fits, otherwise in the pad.
    #[default]
    Auto,
    /// Always next to the pad, with a short track.
    DogBone,
    /// Always in the pad.
    ViaInPad,
}

/// Which vias.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ViaKind {
    /// Through the board.
    #[default]
    Through,
    /// A microvia to the next layer.
    Micro,
}

/// How the pads of a part are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Package {
    /// A grid (BGA, LGA).
    Grid,
    /// Rows along the edges (QFN, QFP, SOIC, …).
    Perimeter,
}

/// Why a pad gets no via.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// The pad has no net.
    NoNet,
    /// No other pad has its net.
    Unused,
    /// A track or via already connects it.
    Connected,
    /// A through-hole pad reaches every layer already.
    ThroughHole,
    /// No via keeps the rules.
    NoRoom,
}

/// Settings of a fan-out.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Options {
    /// Where the vias go.
    pub style: Style,
    /// Which vias.
    pub via: ViaKind,
    /// Via diameter (default: from the design rules of the net).
    pub diameter: Option<f64>,
    /// Via drill (default: from the design rules).
    pub drill: Option<f64>,
    /// Track width (default: from the design rules).
    pub width: Option<f64>,
    /// A grid of vias in an exposed pad.
    pub thermal: bool,
}

/// A pad left out.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skip {
    /// Designator of its part.
    pub designator: String,
    /// Pad number.
    pub pad: String,
    /// Why.
    pub reason: Reason,
}

/// What a part got.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    /// The footprint.
    pub footprint: Id,
    /// Its designator.
    pub designator: String,
    /// How its pads are arranged.
    pub package: Package,
    /// Pads with a dog-bone.
    pub dog_bones: usize,
    /// Pads with a via in the pad.
    pub in_pad: usize,
    /// Thermal vias in an exposed pad.
    pub thermal: usize,
}

/// The result of a fan-out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fanout {
    /// New tracks.
    pub tracks: Vec<Track>,
    /// New vias.
    pub vias: Vec<Via>,
    /// What every part got.
    pub parts: Vec<Part>,
    /// Pads left out.
    pub skipped: Vec<Skip>,
}

/// A fan-out the design rules do not allow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Microvias are switched off in the design rules.
    MicroViasNotAllowed,
    /// A board with one copper layer has no other layer to reach.
    OneLayer,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MicroViasNotAllowed => {
                f.write_str("the design rules do not allow microvias (Board minimums)")
            }
            Self::OneLayer => f.write_str("the board has only one copper layer"),
        }
    }
}

impl std::error::Error for Error {}

/// Sorted values with the ones closer than `tolerance` merged.
fn cluster(mut values: Vec<f64>, tolerance: f64) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for v in values {
        if out.last().is_none_or(|last| v - last > tolerance) {
            out.push(v);
        }
    }
    out
}

/// The smallest step between sorted values.
fn pitch(values: &[f64]) -> f64 {
    values
        .windows(2)
        .map(|w| w[1] - w[0])
        .fold(f64::INFINITY, f64::min)
}

/// The signal pads of a part and its exposed pad (a pad in the middle much
/// larger than the others), both as indices into the footprint's pads.
fn split_pads(fp: &FootprintInstance, smd: &[usize]) -> (Vec<usize>, Option<usize>) {
    let area = |i: usize| {
        let pad = &fp.pads[i];
        pad.size.w as f64 * pad.size.h as f64
    };
    let mut areas: Vec<f64> = smd.iter().map(|&i| area(i)).collect();
    areas.sort_by(f64::total_cmp);
    let median = areas.get(areas.len() / 2).copied().unwrap_or(0.0);
    let exposed = (smd.len() >= 5)
        .then(|| {
            smd.iter()
                .copied()
                .filter(|&i| area(i) > 4.0 * median)
                .max_by(|&a, &b| area(a).total_cmp(&area(b)))
        })
        .flatten();
    let signals = smd
        .iter()
        .copied()
        .filter(|&i| Some(i) != exposed)
        .collect();
    (signals, exposed)
}

/// How the pads are arranged, with the grid pitch for a grid.
fn classify(fp: &FootprintInstance, signals: &[usize]) -> (Package, f64, f64) {
    let xs = cluster(
        signals.iter().map(|&i| fp.pads[i].at.x as f64).collect(),
        10_000.0,
    );
    let ys = cluster(
        signals.iter().map(|&i| fp.pads[i].at.y as f64).collect(),
        10_000.0,
    );
    if xs.len() >= 3 && ys.len() >= 3 && signals.len() * 2 >= xs.len() * ys.len() {
        (Package::Grid, pitch(&xs), pitch(&ys))
    } else {
        (Package::Perimeter, 0.0, 0.0)
    }
}

/// The outward direction of a pad of a perimeter package (local
/// coordinates of the footprint): along the pad's long side away from the
/// centre, or towards the nearest edge of the pad rows for a square pad.
fn outward(pad: &Pad, centre: V, bounds: BBox) -> V {
    let at = V::of(pad.at);
    let (w, h) = (pad.size.w as f64, pad.size.h as f64);
    let rotation = crate::geom::radians(pad.rotation);
    let long = if w >= h {
        V::new(1.0, 0.0)
    } else {
        V::new(0.0, 1.0)
    }
    .rotate(rotation);
    let away = at.sub(centre);
    if w.max(h) > 1.2 * w.min(h) && away.dot(long).abs() > 1.0 {
        return long.scale(away.dot(long).signum());
    }
    let edges = [
        (at.x - bounds.min.x, V::new(-1.0, 0.0)),
        (bounds.max.x - at.x, V::new(1.0, 0.0)),
        (at.y - bounds.min.y, V::new(0.0, -1.0)),
        (bounds.max.y - at.y, V::new(0.0, 1.0)),
    ];
    edges
        .into_iter()
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(V::new(1.0, 0.0), |(_, n)| n)
}

/// Half the extent of a pad along a unit direction (local coordinates).
fn half_extent(pad: &Pad, direction: V) -> f64 {
    let rotation = crate::geom::radians(pad.rotation);
    let along = direction.rotate(-rotation);
    f64::midpoint(
        pad.size.w as f64 * along.x.abs(),
        pad.size.h as f64 * along.y.abs(),
    )
}

/// The sizes a pad's net routes with.
#[derive(Debug, Clone, Copy)]
struct Sizes {
    width: f64,
    diameter: f64,
    drill: f64,
}

/// New copper placed so far.
#[derive(Default)]
struct Placed {
    tracks: Vec<Track>,
    vias: Vec<Via>,
}

struct Context<'a, 'b> {
    router: &'b Router<'a>,
    span: (CopperLayer, CopperLayer),
    side_layer: CopperLayer,
    options: Options,
    micro: bool,
}

impl Context<'_, '_> {
    /// The clearance between two kinds of copper of two nets.
    fn gap(&self, a: (&str, Option<Id>), b: (&str, Option<Id>)) -> f64 {
        let (na, nb) = (self.router.net(a.1), self.router.net(b.1));
        let pa = Props {
            kind: a.0,
            net: &na.name,
            netclass: &na.class,
            ..Props::default()
        };
        let pb = Props {
            kind: b.0,
            net: &nb.name,
            netclass: &nb.class,
            ..Props::default()
        };
        self.router.rules.clearance(&pa, &pb, &NoZones).value
    }

    /// `true` if a new via of `net` fits at `at`.
    #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
    fn via_fits(&self, net: Option<Id>, at: V, sizes: Sizes, placed: &Placed) -> bool {
        let router = self.router;
        if !router.via_fits(net, at, sizes.diameter, Some(self.span)) {
            return false;
        }
        let r = sizes.diameter / 2.0;
        let shape = Shape::disc(at, r);
        let constraints = &router.rules.constraints;
        let hole_gap = constraints.min_hole_to_hole as f64;
        let drill = Shape::disc(at, sizes.drill / 2.0);
        for index in router.board.holes_near(drill.bbox().grow(hole_gap)) {
            if drill
                .gap(&router.board.holes[index].shape, hole_gap)
                .is_some()
            {
                return false;
            }
        }
        for via in &placed.vias {
            let d = V::of(via.at).dist(at);
            if d < f64::midpoint(sizes.drill, via.drill as f64) + hole_gap {
                return false;
            }
            if via.net != net
                && d < r + via.diameter as f64 / 2.0 + self.gap(("via", net), ("via", via.net))
            {
                return false;
            }
        }
        let bits = |layer: CopperLayer| router.board.layer_bit(layer).unwrap_or(0);
        let span_bits = {
            let (a, b) = (bits(self.span.0), bits(self.span.1));
            let (low, high) = (a.min(b), a.max(b));
            (high - low) | high
        };
        for track in placed.tracks.iter().filter(|t| t.net != net) {
            if bits(track.layer) & span_bits == 0 {
                continue;
            }
            let d = point_segment(at, V::of(track.start), V::of(track.end));
            if d < r + track.width as f64 / 2.0 + self.gap(("via", net), ("track", track.net)) {
                return false;
            }
        }
        if router.board.keepouts.iter().any(|k| {
            k.rules.vias && k.layers & span_bits != 0 && shape.gap(&k.shape, 0.0).is_some()
        }) {
            return false;
        }
        let edge = constraints.min_copper_to_edge as f64;
        router.board.outline.edge_gap(&shape, edge).is_none()
    }

    /// `true` if a new track of `net` from `a` to `b` fits.
    fn track_fits(&self, net: Option<Id>, a: V, b: V, width: f64, placed: &Placed) -> bool {
        let request = Request {
            layer: self.side_layer,
            net,
            partner: None,
            bus: Vec::new(),
            width,
            start: a,
            target: b,
            diagonal_first: false,
            corners: Corners::Deg45,
            previous: None,
        };
        if !self
            .router
            .clear_among(&request, a, b, &|_| false, &placed.tracks)
        {
            return false;
        }
        placed.vias.iter().filter(|v| v.net != net).all(|via| {
            #[allow(clippy::cast_precision_loss, reason = "board lengths fit f64")]
            let r = via.diameter as f64 / 2.0;
            point_segment(V::of(via.at), a, b)
                >= r + width / 2.0 + self.gap(("track", net), ("via", via.net))
        })
    }

    fn via(&self, net: Option<Id>, at: V, sizes: Sizes, in_pad: bool) -> Via {
        let (from, to) = self.span;
        Via {
            id: Id::random(),
            at: at.point(),
            diameter: sizes.diameter.round() as i64,
            drill: sizes.drill.round() as i64,
            net,
            from,
            to,
            micro: self.micro,
            fill: in_pad.then_some(ViaFill::FilledCapped),
            locked: false,
        }
    }

    fn track(net: Option<Id>, layer: CopperLayer, a: V, b: V, width: f64) -> Track {
        Track {
            id: Id::random(),
            layer,
            net,
            width: width.round() as i64,
            start: a.point(),
            end: b.point(),
            mid: None,
            locked: false,
        }
    }

    /// The sizes for a pad of `net` at `at`.
    fn sizes(&self, at: V) -> Sizes {
        let start = self.router.start(at, self.side_layer);
        let (diameter, drill) = if self.micro {
            (start.micro_via_diameter, start.micro_via_drill)
        } else {
            (start.via_diameter, start.via_drill)
        };
        Sizes {
            width: self.options.width.unwrap_or(start.width),
            diameter: self.options.diameter.unwrap_or(diameter),
            drill: self.options.drill.unwrap_or(drill),
        }
    }
}

/// `true` if a track or via of the pad's net already touches the pad.
fn connected(pcb: &Pcb, pad: &Pad, shape: &Shape, layer: CopperLayer) -> bool {
    let inside = |p: ew_model::units::Point| shape.contains(V::of(p));
    pcb.tracks
        .iter()
        .any(|t| t.net == pad.net && t.layer == layer && (inside(t.start) || inside(t.end)))
        || pcb.vias.iter().any(|v| v.net == pad.net && inside(v.at))
}

/// Fans out the pads of the footprints `ids` (see the module docs).
///
/// # Errors
///
/// When the design rules do not allow the vias asked for, or the board
/// has one copper layer.
#[allow(clippy::too_many_lines, reason = "the steps read best in one piece")]
pub fn fanout(
    pcb: &Pcb,
    rules: Option<&Rules>,
    ids: &[Id],
    options: &Options,
) -> Result<Fanout, Error> {
    let router = Router::new(pcb, rules);
    let stack: Vec<CopperLayer> = pcb.stackup.copper_layers().collect();
    if stack.len() < 2 {
        return Err(Error::OneLayer);
    }
    let micro = options.via == ViaKind::Micro;
    if micro && !router.rules.constraints.allow_micro_vias {
        return Err(Error::MicroViasNotAllowed);
    }
    // How many pads every net has on the board.
    let mut pads_of: HashMap<Id, usize> = HashMap::new();
    for fp in &pcb.footprints {
        for pad in &fp.pads {
            if let Some(net) = pad.net {
                *pads_of.entry(net).or_default() += 1;
            }
        }
    }
    let mut result = Fanout::default();
    let mut placed = Placed::default();
    for &id in ids {
        let Some(fp) = pcb.footprints.get(id) else {
            continue;
        };
        let bottom = fp.side == Side::Bottom;
        let side_layer = if bottom {
            stack[stack.len() - 1]
        } else {
            stack[0]
        };
        let span = match (micro, bottom) {
            (false, _) => (stack[0], stack[stack.len() - 1]),
            (true, false) => (stack[0], stack[1]),
            (true, true) => (stack[stack.len() - 2], stack[stack.len() - 1]),
        };
        let context = Context {
            router: &router,
            span,
            side_layer,
            options: *options,
            micro,
        };
        let xf = footprint_xform(fp);
        let skip = |result: &mut Fanout, pad: &Pad, reason: Reason| {
            result.skipped.push(Skip {
                designator: fp.designator.clone(),
                pad: pad.number.clone(),
                reason,
            });
        };
        // The SMD pads that need a via.
        let mut smd = Vec::new();
        for (index, pad) in fp.pads.iter().enumerate() {
            if matches!(pad.kind, PadKind::NpThroughHole) {
                continue;
            }
            if matches!(pad.kind, PadKind::ThroughHole) {
                skip(&mut result, pad, Reason::ThroughHole);
                continue;
            }
            let Some(net) = pad.net else {
                skip(&mut result, pad, Reason::NoNet);
                continue;
            };
            if pads_of.get(&net).copied().unwrap_or(0) < 2 {
                skip(&mut result, pad, Reason::Unused);
                continue;
            }
            let shape = pad_shape(pad, &xf, 0.0);
            if connected(pcb, pad, &shape, side_layer) {
                skip(&mut result, pad, Reason::Connected);
                continue;
            }
            smd.push(index);
        }
        let all_smd: Vec<usize> = fp
            .pads
            .iter()
            .enumerate()
            .filter(|(_, p)| matches!(p.kind, PadKind::Smd | PadKind::Connector))
            .map(|(i, _)| i)
            .collect();
        let (signals, exposed) = split_pads(fp, &all_smd);
        let (package, px, py) = classify(fp, &signals);
        let mut part = Part {
            footprint: fp.id,
            designator: fp.designator.clone(),
            package,
            dog_bones: 0,
            in_pad: 0,
            thermal: 0,
        };
        let local: Vec<V> = signals.iter().map(|&i| V::of(fp.pads[i].at)).collect();
        let bounds = if local.is_empty() {
            BBox::of(V::new(0.0, 0.0))
        } else {
            BBox::of_points(&local)
        };
        let centre = bounds.center();
        // Pads in order around the part, so staggered vias alternate.
        let mut order: Vec<usize> = smd
            .iter()
            .copied()
            .filter(|&i| Some(i) != exposed || options.style == Style::ViaInPad)
            .collect();
        order.sort_by(|&a, &b| {
            let angle = |i: usize| {
                let d = V::of(fp.pads[i].at).sub(centre);
                d.y.atan2(d.x)
            };
            angle(a).total_cmp(&angle(b))
        });
        for index in order {
            let pad = &fp.pads[index];
            let net = pad.net;
            let at = xf.apply(V::of(pad.at));
            let sizes = context.sizes(at);
            // Candidate via places next to the pad (local), nearest first.
            let mut candidates: Vec<V> = Vec::new();
            if options.style != Style::ViaInPad && Some(index) != exposed {
                match package {
                    Package::Grid => {
                        let d = V::of(pad.at).sub(centre);
                        let sx = if d.x < 0.0 { -1.0 } else { 1.0 };
                        let sy = if d.y < 0.0 { -1.0 } else { 1.0 };
                        candidates.push(V::new(sx * px / 2.0, sy * py / 2.0));
                    }
                    Package::Perimeter => {
                        let n = outward(pad, centre, bounds);
                        let gap = context
                            .gap(("pad", net), ("via", net))
                            .max(router.rules.constraints.min_clearance as f64);
                        let first = half_extent(pad, n) + gap + sizes.diameter / 2.0;
                        let step = sizes.diameter + gap;
                        for row in 0..3 {
                            candidates.push(n.scale(first + step * f64::from(row)));
                        }
                    }
                }
            }
            let side_layer = context.side_layer;
            let mut done = false;
            for offset in candidates {
                let via_at = xf.apply(V::of(pad.at).add(offset));
                if context.track_fits(net, at, via_at, sizes.width, &placed)
                    && context.via_fits(net, via_at, sizes, &placed)
                {
                    placed
                        .tracks
                        .push(Context::track(net, side_layer, at, via_at, sizes.width));
                    placed.vias.push(context.via(net, via_at, sizes, false));
                    part.dog_bones += 1;
                    done = true;
                    break;
                }
            }
            if !done && options.style != Style::DogBone {
                let small = (pad.size.w.min(pad.size.h) as f64) * 1.1;
                if sizes.diameter <= small && context.via_fits(net, at, sizes, &placed) {
                    placed.vias.push(context.via(net, at, sizes, true));
                    part.in_pad += 1;
                    done = true;
                }
            }
            if !done {
                skip(&mut result, pad, Reason::NoRoom);
            }
        }
        // Thermal vias in the exposed pad.
        if let Some(index) = exposed.filter(|i| options.thermal && smd.contains(i))
            && options.style != Style::ViaInPad
        {
            let pad = &fp.pads[index];
            let sizes = context.sizes(xf.apply(V::of(pad.at)));
            let step = (sizes.diameter + router.rules.constraints.min_hole_to_hole as f64)
                .max(1_000_000.0);
            let rotation = crate::geom::radians(pad.rotation);
            let count =
                |size: i64| (((size as f64 - sizes.diameter) / step).floor().max(0.0) as usize) + 1;
            let (nx, ny) = (count(pad.size.w), count(pad.size.h));
            for ix in 0..nx {
                for iy in 0..ny {
                    let local = V::new(
                        (ix as f64 - (nx as f64 - 1.0) / 2.0) * step,
                        (iy as f64 - (ny as f64 - 1.0) / 2.0) * step,
                    )
                    .rotate(rotation);
                    let at = xf.apply(V::of(pad.at).add(local));
                    if context.via_fits(pad.net, at, sizes, &placed) {
                        placed.vias.push(context.via(pad.net, at, sizes, true));
                        part.thermal += 1;
                    }
                }
            }
        }
        result.parts.push(part);
    }
    result.tracks = placed.tracks;
    result.vias = placed.vias;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::tests::{board_with, pad};
    use ew_model::layer::Layer;
    use ew_model::pcb::{BoardShape, Net, PadShape};
    use ew_model::shape::Geometry;
    use ew_model::units::{Point, Size, um};

    /// A board with one part whose pads are `pads` (local positions in µm,
    /// size in µm), each on its own net that one more pad elsewhere has.
    fn board(pads: &[(i64, i64, i64, i64)]) -> (Pcb, Id) {
        let mut pcb = board_with(Vec::new());
        let fp_id = pcb.footprints.iter().next().unwrap().id;
        let mut fp = pcb.footprints.get(fp_id).unwrap().clone();
        fp.at = Point::mm(20, 20);
        fp.pads.clear();
        let mut far = Vec::new();
        for (n, &(x, y, w, h)) in pads.iter().enumerate() {
            let net = Id::random();
            pcb.nets.insert(Net {
                id: net,
                name: format!("N{n}"),
                class: String::new(),
            });
            let mut p = pad(&format!("{}", n + 1), Point::new(um(x), um(y)), Some(net));
            p.size = Size::new(um(w), um(h));
            p.shape = if w == h {
                PadShape::Circle
            } else {
                PadShape::Rect
            };
            fp.pads.push(p);
            let n = i64::try_from(n).unwrap();
            far.push(pad(
                "1",
                Point::mm(-18 + 2 * (n % 15), -18 + 2 * (n / 15)),
                Some(net),
            ));
        }
        pcb.footprints.insert(fp);
        // The other pads of every net, far away on another part.
        let mut other = pcb.footprints.get(fp_id).unwrap().clone();
        other.id = Id::random();
        other.designator = "J1".into();
        other.at = Point::mm(0, 0);
        other.pads = far;
        pcb.footprints.insert(other);
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::mm(-20, -20),
                end: Point::mm(50, 50),
            },
            width: um(100),
            filled: false,
        });
        (pcb, fp_id)
    }

    fn drc_clean(pcb: &Pcb, fanout: &Fanout) {
        let mut done = pcb.clone();
        for t in &fanout.tracks {
            done.tracks.insert(t.clone());
        }
        for v in &fanout.vias {
            done.vias.insert(v.clone());
        }
        let report = crate::drc::check(&done, None, &crate::drc::Options::default());
        let bad: Vec<_> = report
            .findings
            .iter()
            .filter(|f| {
                [
                    "clearance",
                    "short",
                    "hole-to-hole",
                    "via-in-pad",
                    "copper-to-edge",
                    "keepout",
                ]
                .contains(&f.code.as_str())
            })
            .collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn a_grid_gets_dog_bones_pointing_out_of_every_quarter() {
        // A 4 × 4 array with a 1.27 mm pitch and 0.6 mm balls.
        let mut pads = Vec::new();
        for row in 0..4 {
            for col in 0..4 {
                pads.push((col * 1270 - 1905, row * 1270 - 1905, 600, 600));
            }
        }
        let (pcb, fp) = board(&pads);
        let options = Options {
            diameter: Some(500_000.0),
            drill: Some(250_000.0),
            width: Some(150_000.0),
            ..Options::default()
        };
        let fanout = fanout(&pcb, None, &[fp], &options).unwrap();
        assert_eq!(fanout.parts[0].package, Package::Grid);
        assert_eq!(fanout.parts[0].dog_bones, 16, "{:?}", fanout.skipped);
        assert_eq!(fanout.vias.len(), 16);
        // Every via sits diagonally half a pitch away from its pad, away
        // from the centre at (20, 20) mm.
        for (track, via) in fanout.tracks.iter().zip(&fanout.vias) {
            let (pad, at) = (V::of(track.start), V::of(via.at));
            let d = at.sub(pad);
            assert!((d.x.abs() - 635_000.0).abs() < 2.0, "{d:?}");
            assert!((d.y.abs() - 635_000.0).abs() < 2.0, "{d:?}");
            let out = pad.sub(V::new(20e6, 20e6));
            assert!(d.x * out.x > 0.0 && d.y * out.y > 0.0, "{d:?} {out:?}");
            assert_eq!(via.fill, None);
        }
        drc_clean(&pcb, &fanout);
    }

    #[test]
    fn tight_grids_take_the_via_into_the_pad() {
        // 0.5 mm pitch: no 0.45 mm via fits between the balls.
        let mut pads = Vec::new();
        for row in 0..3 {
            for col in 0..3 {
                pads.push((col * 500 - 500, row * 500 - 500, 300, 300));
            }
        }
        let (pcb, fp) = board(&pads);
        let options = Options {
            diameter: Some(300_000.0),
            drill: Some(150_000.0),
            width: Some(100_000.0),
            ..Options::default()
        };
        let auto = fanout(&pcb, None, &[fp], &options).unwrap();
        let part = &auto.parts[0];
        // The corner balls still have room outside the array; the others
        // get their via in the pad, filled and capped.
        assert_eq!(part.dog_bones + part.in_pad, 9, "{auto:?}");
        assert!(part.in_pad >= 1, "{part:?}");
        let centre = auto
            .vias
            .iter()
            .find(|v| v.at == Point::mm(20, 20))
            .expect("a via in the middle ball");
        assert_eq!(centre.fill, Some(ViaFill::FilledCapped));
        drc_clean(&pcb, &auto);
        let bones = fanout(
            &pcb,
            None,
            &[fp],
            &Options {
                style: Style::DogBone,
                ..options
            },
        )
        .unwrap();
        assert!(bones.vias.iter().all(|v| v.fill.is_none()));
        assert_eq!(bones.vias.len() + bones.skipped.len(), 9);
        assert!(bones.skipped.iter().any(|s| s.reason == Reason::NoRoom));
    }

    #[test]
    fn perimeter_pads_lead_outwards_and_stagger() {
        // A QFN-like part: 4 pads per side at 0.65 mm pitch, 0.3 × 0.9 mm
        // pads, and a 2.5 mm exposed pad.
        let mut pads = Vec::new();
        for i in 0..4 {
            let t = i * 650 - 975;
            pads.push((-2500, t, 900, 300));
            pads.push((2500, t, 900, 300));
            pads.push((t, -2500, 300, 900));
            pads.push((t, 2500, 300, 900));
        }
        pads.push((0, 0, 2500, 2500));
        let (pcb, fp) = board(&pads);
        let options = Options {
            style: Style::DogBone,
            diameter: Some(600_000.0),
            drill: Some(300_000.0),
            width: Some(200_000.0),
            thermal: true,
            ..Options::default()
        };
        let fanout = fanout(&pcb, None, &[fp], &options).unwrap();
        let part = &fanout.parts[0];
        assert_eq!(part.package, Package::Perimeter);
        assert_eq!(part.dog_bones, 16, "{:?}", fanout.skipped);
        assert!(part.thermal >= 4, "{part:?}");
        // Every stub runs straight out of its pad, away from the centre.
        for track in &fanout.tracks {
            let (a, b) = (V::of(track.start), V::of(track.end));
            let d = b.sub(a);
            assert!(d.x.abs() < 1.0 || d.y.abs() < 1.0, "{d:?}");
            let out = a.sub(V::new(20e6, 20e6));
            assert!(d.dot(out) > 0.0, "{d:?} {out:?}");
        }
        // With 0.65 mm pitch the 0.6 mm vias cannot sit side by side: some
        // are a row further out.
        let mut distances: Vec<i64> = fanout
            .tracks
            .iter()
            .map(|t| V::of(t.start).dist(V::of(t.end)).round() as i64)
            .collect();
        distances.sort_unstable();
        distances.dedup();
        assert!(distances.len() >= 2, "{distances:?}");
        drc_clean(&pcb, &fanout);
        // Connected pads are left out the next time.
        let mut again = pcb.clone();
        for t in &fanout.tracks {
            again.tracks.insert(t.clone());
        }
        for v in &fanout.vias {
            again.vias.insert(v.clone());
        }
        let second = super::fanout(&again, None, &[fp], &options).unwrap();
        assert_eq!(second.vias.len(), 0);
        assert!(
            second
                .skipped
                .iter()
                .filter(|s| s.reason == Reason::Connected)
                .count()
                >= 16
        );
    }

    #[test]
    fn microvias_need_the_rules() {
        let (pcb, fp) = board(&[(0, 0, 600, 600), (2000, 0, 600, 600), (4000, 0, 600, 600)]);
        let options = Options {
            via: ViaKind::Micro,
            ..Options::default()
        };
        assert_eq!(
            fanout(&pcb, None, &[fp], &options),
            Err(Error::MicroViasNotAllowed)
        );
    }
}
