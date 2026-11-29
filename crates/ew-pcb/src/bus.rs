//! Bus routing: several tracks routed at once, side by side at a fixed
//! spacing (data and address lines, the pins of a connector).
//!
//! A bus is routed like a differential pair with more lanes: the walkaround
//! router finds a path for a track as wide as all tracks and their gaps,
//! with the copper of every net of the bus as its own, and each track is
//! that centre line moved sideways to its lane (mitred bends keep the
//! spacing around them). The tracks take the lanes in the order of their
//! starts across the bus, so they never cross, and join their lanes at 45°.
//! The new part is shortened until every track keeps the rules, also
//! against the other new tracks; a target on a pad of one of the nets ends
//! every track on the nearest pad of its net there.

use ew_model::id::Id;
use ew_model::layer::CopperLayer;
use ew_model::pcb::Track;
use serde::Serialize;

use crate::geom::{BBox, V};
use crate::items::ItemRef;
use crate::pairs::{dedupe, junction, offset, snap45, straight_runs};
use crate::route::{Corners, Request, Router};

/// How far from the target the other pads of a landing may be.
const LANDING_REACH: f64 = 20_000_000.0;

/// A bus route from the cursor's point of view.
#[derive(Debug, Clone, PartialEq)]
pub struct BusRequest {
    /// Copper layer.
    pub layer: CopperLayer,
    /// The net of every track.
    pub nets: Vec<Option<Id>>,
    /// Where every track begins (a pad centre, for example).
    pub starts: Vec<V>,
    /// Width of each track.
    pub width: f64,
    /// Gap between neighbouring tracks (edge to edge).
    pub spacing: f64,
    /// The centre line fixed so far (empty: none yet).
    pub centre: Vec<V>,
    /// Where the cursor is.
    pub target: V,
    /// Start with the diagonal.
    pub diagonal_first: bool,
    /// Which bends are allowed.
    pub corners: Corners,
}

/// A routed bus.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BusRoute {
    /// The centre line.
    pub centre: Vec<[f64; 2]>,
    /// Every track from its start, in the order of the request.
    pub tracks: Vec<Vec<[f64; 2]>>,
    /// `true` if the centre line ends at the target.
    pub reached: bool,
    /// `true` if every track ends on a pad of its net at the target.
    pub landed: bool,
}

impl BusRequest {
    fn pitch(&self) -> f64 {
        self.width + self.spacing
    }

    /// The width of all tracks with their gaps.
    #[allow(clippy::cast_precision_loss, reason = "a bus has few tracks")]
    fn envelope(&self) -> f64 {
        let n = self.nets.len() as f64;
        n * self.width + (n - 1.0) * self.spacing
    }
}

/// The lane offsets for points across a line through `origin` in the
/// direction `dir` (left of it positive): the points in the order of their
/// position across get the lanes in the same order, centred on the line.
#[allow(clippy::cast_precision_loss, reason = "a bus has few tracks")]
fn lanes(points: &[V], origin: V, dir: V, pitch: f64) -> Vec<f64> {
    let normal = V::new(-dir.y, dir.x);
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&a, &b| {
        let across = |i: usize| points[i].sub(origin).dot(normal);
        across(a).total_cmp(&across(b))
    });
    let middle = (points.len() as f64 - 1.0) / 2.0;
    let mut out = vec![0.0; points.len()];
    for (rank, index) in order.into_iter().enumerate() {
        out[index] = (rank as f64 - middle) * pitch;
    }
    out
}

/// The frame of an end of a bus: the middle of the points where its
/// tracks begin (or end) and the direction across their row, towards
/// `towards` (snapped to a routing direction).
#[allow(clippy::cast_precision_loss, reason = "a bus has few tracks")]
fn end_frame(points: &[V], towards: V) -> Option<(V, V)> {
    if points.len() < 2 {
        return None;
    }
    let middle = points
        .iter()
        .fold(V::new(0.0, 0.0), |sum, p| sum.add(*p))
        .scale(1.0 / points.len() as f64);
    // The row: between the two points farthest apart.
    let mut row = (points[0], points[1]);
    for (i, a) in points.iter().enumerate() {
        for b in &points[i + 1..] {
            if a.dist(*b) > row.0.dist(row.1) {
                row = (*a, *b);
            }
        }
    }
    let between = row.1.sub(row.0);
    if between.len() < 1.0 {
        return None;
    }
    let across = V::new(-between.y, between.x);
    let dir = snap45(if across.dot(towards.sub(middle)) >= 0.0 {
        across
    } else {
        across.scale(-1.0)
    });
    Some((middle, dir))
}

/// The ways from the points of an end onto their lanes: straight on in
/// `dir` for `exit` (out of a row of pads), then at 45° onto the lane.
fn gathers(points: &[V], middle: V, dir: V, pitch: f64, exit: f64) -> Vec<Vec<V>> {
    let normal = V::new(-dir.y, dir.x);
    let offsets = lanes(points, middle, dir, pitch);
    points
        .iter()
        .zip(&offsets)
        .map(|(&p, lane)| {
            let out = p.add(dir.scale(exit));
            let lateral = p.sub(middle).dot(normal) - lane;
            let onto = out.add(dir.scale(lateral.abs())).sub(normal.scale(lateral));
            dedupe(vec![p, out, onto])
        })
        .collect()
}

/// The straight piece of centre line at an end of a bus, from `middle` in
/// `dir`: long enough for every track to run straight on for `exit` and
/// reach its lane at 45° before the piece ends.
fn end_piece(points: &[V], middle: V, dir: V, pitch: f64, exit: f64) -> [V; 2] {
    let normal = V::new(-dir.y, dir.x);
    let offsets = lanes(points, middle, dir, pitch);
    let reach = points
        .iter()
        .zip(&offsets)
        .map(|(q, lane)| {
            let rel = q.sub(middle);
            rel.dot(dir) + (rel.dot(normal) - lane).abs()
        })
        .fold(0.0_f64, f64::max);
    // The outer lanes lose up to their offset at the bend after the piece
    // (a mitre), so the piece is longer by the widest lane.
    let widest = offsets.iter().fold(0.0_f64, |m, o| m.max(o.abs()));
    let length = (exit + reach + widest + pitch / 2.0).max(pitch);
    [middle, middle.add(dir.scale(length))]
}

/// How far the tracks may run straight out of a row of pads before they
/// turn onto their lanes (nm), the shortest first.
const EXITS: [f64; 8] = [
    0.0,
    250_000.0,
    500_000.0,
    1_000_000.0,
    1_500_000.0,
    2_000_000.0,
    3_000_000.0,
    4_000_000.0,
];

/// The end of a bus at the far side: where the tracks end, how far they
/// run straight into them and the straight piece of centre line before.
struct Landing {
    ends: Vec<V>,
    exit: f64,
    piece: [V; 2],
}

/// The tracks of a centre line: each starts at its own start, runs
/// straight on for `exit` and joins its lane at 45°; with a landing each
/// leaves its lane at 45° for its end too.
fn tracks(request: &BusRequest, centre: &[V], exit: f64, landing: Option<&Landing>) -> Vec<Vec<V>> {
    let (Some(&a), Some(&b)) = (centre.first(), centre.get(1)) else {
        return request.starts.iter().map(|s| vec![*s]).collect();
    };
    let dir = b.sub(a).unit();
    let offsets = lanes(&request.starts, a, dir, request.pitch());
    let back = match centre {
        [.., before, last] => before.sub(*last).unit(),
        _ => dir.scale(-1.0),
    };
    request
        .starts
        .iter()
        .zip(offsets)
        .enumerate()
        .map(|(i, (&start, lane))| {
            let line = offset(centre, lane);
            let (Some(&first), Some(&second)) = (line.first(), line.get(1)) else {
                return vec![start];
            };
            let out_of_row = start.add(dir.scale(exit));
            let mut out = vec![start, out_of_row, junction(out_of_row, first, second)];
            out.extend(line.iter().skip(1));
            if let (Some(landing), [.., before, last]) = (landing, &line[..]) {
                let end = landing.ends[i];
                let into_row = end.add(back.scale(landing.exit));
                out.pop();
                out.push(junction(into_row, *last, *before));
                out.push(into_row);
                out.push(end);
            }
            straight_runs(dedupe(out))
        })
        .collect()
}

impl Router<'_> {
    /// The spacing a bus of these nets needs on a layer: the largest
    /// clearance between tracks of two of its nets.
    #[must_use]
    pub fn bus_spacing(&self, nets: &[Option<Id>], layer: CopperLayer, width: f64) -> f64 {
        let infos: Vec<&crate::drc::NetInfo> = nets.iter().map(|n| self.net(*n)).collect();
        let track = |info: &'_ crate::drc::NetInfo| -> (String, String) {
            (info.name.clone(), info.class.clone())
        };
        let names: Vec<(String, String)> = infos.into_iter().map(track).collect();
        let mut spacing = self.rules.constraints.min_clearance as f64;
        for (i, (name_a, class_a)) in names.iter().enumerate() {
            for (name_b, class_b) in &names[i + 1..] {
                let pa = crate::rules::Props {
                    kind: "track",
                    net: name_a,
                    netclass: class_a,
                    layer: Some(layer),
                    width: Some(width),
                    ..crate::rules::Props::default()
                };
                let pb = crate::rules::Props {
                    kind: "track",
                    net: name_b,
                    netclass: class_b,
                    layer: Some(layer),
                    width: Some(width),
                    ..crate::rules::Props::default()
                };
                let value = self.rules.clearance(&pa, &pb, &crate::rules::NoZones).value;
                spacing = spacing.max(value);
            }
        }
        spacing
    }

    /// The anchor (pad or via centre, track end) of `net` nearest to `at`
    /// on the layer, within `reach`.
    fn nearest_anchor(&self, net: Id, at: V, layer: CopperLayer, reach: f64) -> Option<V> {
        let bit = self.board.layer_bit(layer)?;
        let mut best: Option<(f64, V)> = None;
        for index in self.board.copper_near(BBox::of(at).grow(reach)) {
            let item = &self.board.copper[index];
            if item.net != Some(net)
                || item.layers & bit == 0
                || matches!(item.item, ItemRef::Zone { .. })
            {
                continue;
            }
            for anchor in &item.anchors {
                let d = anchor.dist(at);
                if d <= reach && best.is_none_or(|(b, _)| d < b) {
                    best = Some((d, *anchor));
                }
            }
        }
        best.map(|(_, p)| p)
    }

    /// Where every track of a bus ends when the target is on a pad of one
    /// of its nets: the nearest pad of each net there.
    fn bus_landing(&self, request: &BusRequest) -> Option<Vec<V>> {
        let hit = request.nets.iter().find_map(|net| {
            let net = (*net)?;
            self.nearest_anchor(net, request.target, request.layer, 1_000.0)
        })?;
        let ends: Option<Vec<V>> = request
            .nets
            .iter()
            .map(|net| self.nearest_anchor((*net)?, hit, request.layer, LANDING_REACH))
            .collect();
        let ends = ends?;
        let distinct = ends
            .iter()
            .enumerate()
            .all(|(i, a)| ends[i + 1..].iter().all(|b| a.dist(*b) >= 1.0));
        let away = ends
            .iter()
            .all(|e| request.starts.iter().all(|s| s.dist(*e) >= 1.0));
        (distinct && away).then_some(ends)
    }

    /// `true` if every track of a bus keeps the rules, against the board
    /// and against the other new tracks.
    fn bus_clear(&self, request: &BusRequest, tracks: &[Vec<V>]) -> bool {
        let as_tracks = |i: usize| -> Vec<Track> {
            tracks[i]
                .windows(2)
                .filter(|w| w[0].dist(w[1]) >= 1.0)
                .map(|w| Track {
                    id: Id::random(),
                    layer: request.layer,
                    net: request.nets[i],
                    width: request.width.round() as i64,
                    start: w[0].point(),
                    end: w[1].point(),
                    mid: None,
                    locked: false,
                })
                .collect()
        };
        let all: Vec<Vec<Track>> = (0..tracks.len()).map(as_tracks).collect();
        tracks.iter().enumerate().all(|(i, points)| {
            let single = Request {
                layer: request.layer,
                net: request.nets[i],
                partner: None,
                bus: Vec::new(),
                width: request.width,
                start: points[0],
                target: request.target,
                diagonal_first: request.diagonal_first,
                corners: Corners::Deg90,
                previous: None,
            };
            let others: Vec<Track> = all
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != i)
                .flat_map(|(_, t)| t.iter().cloned())
                .collect();
            points.windows(2).all(|w| {
                w[0].dist(w[1]) < 1.0 || self.clear_among(&single, w[0], w[1], &|_| false, &others)
            })
        })
    }

    /// The shortest straight run out of a row of points after which every
    /// track can turn onto its lane at 45° and keep the rules.
    fn exit_for(&self, request: &BusRequest, points: &[V], middle: V, dir: V) -> f64 {
        EXITS
            .into_iter()
            .find(|&exit| {
                let ways = gathers(points, middle, dir, request.pitch(), exit);
                self.bus_clear(request, &ways)
            })
            .unwrap_or(0.0)
    }

    /// Routes a bus from the fixed centre line (or the straight launch from
    /// all starts) towards the target (see the module docs).
    #[must_use]
    pub fn route_bus(&self, request: &BusRequest) -> BusRoute {
        let done = |centre: &[V], tracks: &[Vec<V>], reached: bool, landed: bool| BusRoute {
            centre: centre.iter().map(|p| p.pair()).collect(),
            tracks: tracks
                .iter()
                .map(|t| t.iter().map(|p| p.pair()).collect())
                .collect(),
            reached,
            landed,
        };
        let only_starts: Vec<Vec<V>> = request.starts.iter().map(|s| vec![*s]).collect();
        if request.starts.len() < 2 || request.nets.len() != request.starts.len() {
            return done(&[], &only_starts, false, false);
        }
        let first = request.centre.is_empty();
        let frame = match &request.centre[..] {
            [a, b, ..] => Some((*a, b.sub(*a).unit())),
            _ => end_frame(&request.starts, request.target),
        };
        let Some((middle, dir)) = frame else {
            return done(&[], &only_starts, false, false);
        };
        let exit = self.exit_for(request, &request.starts, middle, dir);
        let fixed: Vec<V> = if first {
            end_piece(&request.starts, middle, dir, request.pitch(), exit).to_vec()
        } else {
            request.centre.clone()
        };
        let Some(&from) = fixed.last() else {
            return done(&[], &only_starts, false, false);
        };
        let landing = self.bus_landing(request).and_then(|ends| {
            let (end_middle, end_dir) = end_frame(&ends, from)?;
            let exit = self.exit_for(request, &ends, end_middle, end_dir);
            let piece = end_piece(&ends, end_middle, end_dir, request.pitch(), exit);
            Some(Landing { ends, exit, piece })
        });
        let previous = (fixed.len() >= 2).then(|| from.sub(fixed[fixed.len() - 2]));
        let mut nets = request.nets.iter().filter_map(|n| *n);
        let envelope = Request {
            layer: request.layer,
            net: nets.next(),
            partner: None,
            bus: nets.collect(),
            width: request.envelope(),
            start: from,
            target: landing.as_ref().map_or(request.target, |l| l.piece[1]),
            diagonal_first: request.diagonal_first,
            corners: request.corners,
            previous,
        };
        let routed = self.route(&envelope);
        let new: Vec<V> = routed.points.iter().map(|p| V::new(p[0], p[1])).collect();
        let fits = |centre: &[V], landing: Option<&Landing>| -> Option<Vec<Vec<V>>> {
            let all = tracks(request, centre, exit, landing);
            // Every track bends only as the corner mode allows (a join that
            // does not fit at 45° is no way).
            let bends = all
                .iter()
                .all(|t| crate::route::bends_ok(t, None, request.corners));
            (bends && self.bus_clear(request, &all)).then_some(all)
        };
        // The whole way onto the pads.
        if routed.reached
            && let Some(landing) = &landing
        {
            let mut centre = fixed.clone();
            centre.extend(new.iter().skip(1));
            centre.push(landing.piece[0]);
            let centre = dedupe(centre);
            if let Some(all) = fits(&centre, Some(landing)) {
                return done(&centre, &all, true, true);
            }
        }
        // The longest part of the new path whose tracks keep the rules.
        for keep in (1..=new.len()).rev() {
            let mut centre = fixed.clone();
            centre.extend(new.iter().take(keep).skip(1));
            let centre = dedupe(centre);
            if centre.len() < 2 {
                break;
            }
            if let Some(all) = fits(&centre, None) {
                let reached = routed.reached && keep == new.len() && landing.is_none();
                return done(&centre, &all, reached, false);
            }
        }
        if fixed.len() >= 2
            && let Some(all) = fits(&fixed, None)
        {
            return done(&fixed, &all, false, false);
        }
        let centre = if first { Vec::new() } else { fixed };
        done(&centre, &only_starts, false, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::tests::{board_with, pad};
    use crate::geom::point_segment;
    use ew_model::layer::Layer;
    use ew_model::pcb::{BoardShape, Net, Pcb};
    use ew_model::shape::Geometry;
    use ew_model::units::{Point, Size, um};

    /// Four nets with a pad each on the left (a connector at x = 0, 2 mm
    /// pitch) and on the right (x = 30 mm, 1 mm pitch, 10 mm lower).
    fn setup() -> (Pcb, Vec<Id>, Vec<V>, Vec<V>) {
        let mut pcb = board_with(Vec::new());
        let fp_id = pcb.footprints.iter().next().unwrap().id;
        let mut fp = pcb.footprints.get(fp_id).unwrap().clone();
        fp.pads.clear();
        let (mut nets, mut left, mut right) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..4_i64 {
            let id = Id::random();
            pcb.nets.insert(Net {
                id,
                name: format!("D{i}"),
                class: String::new(),
            });
            let mut a = pad("1", Point::mm(0, 2 * i), Some(id));
            a.size = Size::new(um(800), um(800));
            let mut b = pad(
                "2",
                Point::new(um(30_000), um(10_000 + 1_000 * i)),
                Some(id),
            );
            b.size = Size::new(um(500), um(500));
            fp.pads.push(a);
            fp.pads.push(b);
            nets.push(id);
            left.push(V::new(0.0, 2e6 * i as f64));
            right.push(V::new(30e6, 10e6 + 1e6 * i as f64));
        }
        pcb.footprints.insert(fp);
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::mm(-10, -20),
                end: Point::mm(50, 40),
            },
            width: um(100),
            filled: false,
        });
        (pcb, nets, left, right)
    }

    fn request(nets: &[Id], starts: &[V], target: V) -> BusRequest {
        BusRequest {
            layer: CopperLayer::Top,
            nets: nets.iter().map(|n| Some(*n)).collect(),
            starts: starts.to_vec(),
            width: 200_000.0,
            spacing: 200_000.0,
            centre: Vec::new(),
            target,
            diagonal_first: false,
            corners: Corners::Deg45,
        }
    }

    fn path(points: &[[f64; 2]]) -> Vec<V> {
        points.iter().map(|p| V::new(p[0], p[1])).collect()
    }

    #[test]
    fn lanes_follow_the_order_across() {
        let points = [V::new(0.0, 3.0), V::new(0.0, -1.0), V::new(0.0, 1.0)];
        // Heading +x: left is +y.
        let lanes = lanes(&points, V::new(0.0, 1.0), V::new(1.0, 0.0), 2.0);
        assert_eq!(lanes, vec![2.0, -2.0, 0.0]);
    }

    #[test]
    fn a_bus_runs_side_by_side_and_lands_on_the_pads() {
        let (pcb, nets, left, right) = setup();
        let router = Router::new(&pcb, None);
        // Towards free space: four parallel tracks at 0.4 mm pitch.
        let free = router.route_bus(&request(&nets, &left, V::new(15e6, 3e6)));
        assert_eq!(free.tracks.len(), 4);
        assert!(!free.landed);
        let ends: Vec<V> = free.tracks.iter().map(|t| path(t)[t.len() - 1]).collect();
        for pair in ends.windows(2) {
            let d = pair[0].dist(pair[1]);
            assert!((d - 400_000.0).abs() < 2_000.0, "{d} {ends:?}");
        }
        // Every track starts on its own pad.
        for (track, start) in free.tracks.iter().zip(&left) {
            assert_eq!(path(track)[0], *start);
        }
        // Onto the pads on the right: every track ends on its own pad.
        let mut onto = request(&nets, &left, right[0]);
        onto.centre = path(&free.centre);
        let landed = router.route_bus(&onto);
        assert!(landed.landed, "{landed:?}");
        for (track, end) in landed.tracks.iter().zip(&right) {
            let points = path(track);
            assert!(points.last().unwrap().dist(*end) < 1.0, "{points:?}");
        }
        // The tracks keep their spacing: no two come closer than width +
        // spacing between centre lines (0.4 mm), except at their ends.
        let all: Vec<Vec<V>> = landed.tracks.iter().map(|t| path(t)).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                for sa in a.windows(2) {
                    for p in b {
                        let d = point_segment(*p, sa[0], sa[1]);
                        assert!(d >= 400_000.0 - 2_000.0, "{d}");
                    }
                }
            }
        }
        // Only 45° bends, every segment in one of the eight directions.
        for t in &all {
            let dirs: Vec<V> = t
                .windows(2)
                .filter(|w| w[0].dist(w[1]) >= 1.0)
                .map(|w| w[1].sub(w[0]).unit())
                .collect();
            for d in &dirs {
                let octilinear =
                    d.x.abs() < 1e-6 || d.y.abs() < 1e-6 || (d.x.abs() - d.y.abs()).abs() < 1e-6;
                assert!(
                    octilinear,
                    "{d:?} in {:?}",
                    t.iter().map(|p| (p.x / 1e3, p.y / 1e3)).collect::<Vec<_>>()
                );
            }
            for w in dirs.windows(2) {
                assert!(w[0].dot(w[1]) > 0.7, "a bend over 45°: {t:?}");
            }
        }
        // And the DRC finds no clearance problems.
        let mut done = pcb.clone();
        for (i, t) in all.iter().enumerate() {
            for w in t.windows(2) {
                if w[0].dist(w[1]) < 1.0 {
                    continue;
                }
                let mut track = crate::connectivity::tests::track(
                    nets[i],
                    w[0].point(),
                    w[1].point(),
                    CopperLayer::Top,
                );
                track.width = 200_000;
                done.tracks.insert(track);
            }
        }
        let report = crate::drc::check(&done, None, &crate::drc::Options::default());
        let bad: Vec<_> = report
            .findings
            .iter()
            .filter(|f| ["clearance", "short"].contains(&f.code.as_str()))
            .collect();
        assert!(bad.is_empty(), "{bad:#?}");
        let unrouted = report
            .findings
            .iter()
            .filter(|f| f.code == "unrouted")
            .count();
        assert_eq!(unrouted, 0, "{:#?}", report.findings);
    }

    #[test]
    fn a_bus_needs_two_tracks() {
        let (pcb, nets, left, _) = setup();
        let router = Router::new(&pcb, None);
        let one = router.route_bus(&request(&nets[..1], &left[..1], V::new(15e6, 3e6)));
        assert_eq!(one.tracks.len(), 1);
        assert_eq!(one.centre, Vec::<[f64; 2]>::new());
    }
}
