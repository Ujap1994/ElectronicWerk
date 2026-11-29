//! Arc tracks: the corners of a route rounded with arcs.
//!
//! An arc replaces a corner and touches both segments (it is tangent to
//! them), so the track keeps its direction where the arc begins and ends.
//! The radius is limited by the segments: a corner may take up to half of
//! a segment it shares with another corner and the whole of the first and
//! the last segment. Every arc is checked against the rules: one that
//! comes too close to other copper gets a smaller radius (a half, then a
//! quarter), or the corner stays as it was.
//!
//! [`round_tracks`] rounds the corners of tracks already on the board: it
//! joins them into chains (two tracks of the same net, layer and width that
//! meet with nothing else at the joint) and rounds every chain.
//! [`sharpen_tracks`] turns arcs back into corners.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::f64::consts::PI;
use std::hash::BuildHasher;

use ew_model::id::Id;
use ew_model::layer::CopperLayer;
use ew_model::pcb::{Pcb, Track};
use ew_model::rules::Rules;
use ew_model::units::Point;
use serde::Serialize;

use crate::drc::EPSILON;
use crate::geom::{self, BBox, Shape, V};
use crate::items::{ItemRef, TOLERANCE};
use crate::route::{Corners, Request, Router};
use crate::rules::{NoZones, Props};

/// A straight piece or an arc of a track.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Piece {
    /// Start.
    pub start: V,
    /// End.
    pub end: V,
    /// The middle of the arc; `None` for a straight piece.
    pub mid: Option<V>,
}

impl Piece {
    /// Points along the piece, both ends included.
    #[must_use]
    pub fn points(&self) -> Vec<V> {
        match self.mid {
            Some(mid) => geom::arc_points(self.start, mid, self.end, TOLERANCE),
            None => vec![self.start, self.end],
        }
    }
}

/// A polyline with rounded corners.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rounded {
    /// The pieces from the start to the end.
    pub pieces: Vec<Piece>,
    /// Corners rounded with the radius asked for (or the largest the
    /// segments allow).
    pub rounded: usize,
    /// Corners rounded with a smaller radius: there was no room for more.
    pub reduced: usize,
    /// Corners left as they were: no arc keeps the rules.
    pub kept: usize,
}

impl Rounded {
    /// Points along every piece (for drawing a preview).
    #[must_use]
    pub fn points(&self) -> Vec<V> {
        let mut out: Vec<V> = Vec::new();
        for piece in &self.pieces {
            let points = piece.points();
            let skip = usize::from(!out.is_empty());
            out.extend(points.into_iter().skip(skip));
        }
        out
    }
}

/// A corner of a polyline: where it is, the directions before and after
/// it, the bend and how far an arc may reach along both segments.
#[derive(Debug, Clone, Copy)]
struct Corner {
    at: V,
    /// Unit direction of the segment that ends here.
    u: V,
    /// Unit direction of the segment that starts here.
    v: V,
    /// Half the bend (radians).
    half: f64,
    /// The longest tangent the segments leave for the arc.
    reach: f64,
}

impl Corner {
    /// The largest radius the segments allow.
    fn max_radius(&self) -> f64 {
        self.reach / self.half.tan()
    }

    /// The arc with radius `r`: where it begins, its middle and its end.
    fn arc(&self, r: f64) -> (V, V, V) {
        let t = r * self.half.tan();
        let start = self.at.sub(self.u.scale(t));
        let end = self.at.add(self.v.scale(t));
        let inside = self.v.sub(self.u).unit();
        let mid = self.at.add(inside.scale(r / self.half.cos() - r));
        (start, mid, end)
    }
}

/// The points without repeats and without points in the middle of a
/// straight run (also where the run was split before, a few nanometres
/// off the line).
fn simplify(points: &[V]) -> Vec<V> {
    let mut out: Vec<V> = Vec::new();
    for &p in points {
        if out.last().is_some_and(|q| q.dist(p) < 1.0) {
            continue;
        }
        if out.len() >= 2 {
            let (a, b) = (out[out.len() - 2], out[out.len() - 1]);
            // On the line from `a` to `p` (within the rounding of
            // nanometre coordinates) and between them.
            let (d1, d2) = (b.sub(a), p.sub(b));
            let span = p.sub(a);
            let off_line = d1.cross(span).abs() / span.len().max(1.0);
            let straight = off_line <= 10.0 && d1.dot(d2) > 0.0;
            if straight {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

/// The corners of a simplified polyline (`None` where the bend is too
/// small or the track turns back).
fn corners(points: &[V]) -> Vec<Option<Corner>> {
    let count = points.len();
    (1..count.saturating_sub(1))
        .map(|i| {
            let (before, at, after) = (points[i - 1], points[i], points[i + 1]);
            let (left, right) = (at.dist(before), after.dist(at));
            let into = at.sub(before).unit();
            let out = after.sub(at).unit();
            let bend = into.dot(out).clamp(-1.0, 1.0).acos();
            if !(1e-3..=PI - 1e-2).contains(&bend) {
                return None;
            }
            // A segment between two corners is shared between them.
            let share = |len: f64, end: bool| if end { len } else { len / 2.0 };
            let reach = share(left, i == 1).min(share(right, i + 2 == count));
            Some(Corner {
                at,
                u: into,
                v: out,
                half: bend / 2.0,
                reach,
            })
        })
        .collect()
}

/// Joins the corners (with their radius, or none) into pieces.
fn assemble(points: &[V], arcs: &[Option<(V, V, V)>]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut at = points[0];
    for (i, arc) in arcs.iter().enumerate() {
        let corner = points[i + 1];
        // A sharp corner is a straight piece up to the corner.
        let (until, arc_end) = arc.map_or((corner, None), |(start, mid, end)| {
            (start, Some((mid, end)))
        });
        if at.dist(until) >= 1.0 {
            pieces.push(Piece {
                start: at,
                end: until,
                mid: None,
            });
        }
        at = until;
        if let Some((mid, end)) = arc_end {
            pieces.push(Piece {
                start: at,
                end,
                mid: Some(mid),
            });
            at = end;
        }
    }
    if let Some(&last) = points.last()
        && at.dist(last) >= 1.0
    {
        pieces.push(Piece {
            start: at,
            end: last,
            mid: None,
        });
    }
    pieces
}

/// Rounds every corner of a polyline with `radius` (less where the
/// segments are short), without checking any rules.
#[must_use]
pub fn round(points: &[V], radius: f64) -> Rounded {
    let points = simplify(points);
    if points.len() < 2 {
        return Rounded::default();
    }
    let mut result = Rounded::default();
    let arcs: Vec<Option<(V, V, V)>> = corners(&points)
        .into_iter()
        .map(|corner| {
            let corner = corner?;
            let r = radius.min(corner.max_radius());
            if r < 1.0 {
                result.kept += 1;
                return None;
            }
            result.rounded += 1;
            Some(corner.arc(r))
        })
        .collect();
    result.pieces = assemble(&points, &arcs);
    result
}

/// The corner an arc rounds: where the lines that touch it at both ends
/// meet. `None` for a half circle or more (the lines do not meet ahead).
#[must_use]
pub fn corner_of(start: V, mid: V, end: V) -> Option<V> {
    let (_, _, _, sweep) = geom::arc_through(start, mid, end)?;
    if sweep.abs() >= PI - 1e-6 {
        return None;
    }
    // The tangents at both ends meet on the perpendicular through the
    // middle of the chord, beyond the arc: half the chord times the tangent
    // of half the sweep away from the chord.
    let chord = end.sub(start);
    let middle = start.add(chord.scale(0.5));
    let towards = mid.sub(middle);
    if towards.len() < 1e-9 {
        return None;
    }
    let distance = chord.len() / 2.0 * (sweep.abs() / 2.0).tan();
    Some(middle.add(towards.unit().scale(distance)))
}

impl Router<'_> {
    /// `true` if a track from `a` to `b` keeps the rules, also against
    /// `extra` tracks not yet on the board, without the copper `skip`
    /// names.
    pub(crate) fn clear_among(
        &self,
        request: &Request,
        a: V,
        b: V,
        skip: &dyn Fn(ItemRef) -> bool,
        extra: &[Track],
    ) -> bool {
        if !self.clear_skipping(request, a, b, skip) {
            return false;
        }
        if extra.is_empty() {
            return true;
        }
        let shape = Shape::stadium(a, b, request.width / 2.0);
        let mine = self.net(request.net);
        let me = Props {
            kind: "track",
            net: &mine.name,
            netclass: &mine.class,
            layer: Some(request.layer),
            width: Some(request.width),
            at: a,
            ..Props::default()
        };
        let area = shape.bbox().grow(self.rules.max_clearance());
        extra.iter().all(|track| {
            if track.layer != request.layer
                || (track.net.is_some()
                    && (track.net == request.net || track.net == request.partner))
            {
                return true;
            }
            let other_shape = Shape::stadium(
                V::of(track.start),
                V::of(track.end),
                track.width as f64 / 2.0,
            );
            if !area.intersects(other_shape.bbox()) {
                return true;
            }
            let theirs = self.net(track.net);
            let other = Props {
                kind: "track",
                net: &theirs.name,
                netclass: &theirs.class,
                layer: Some(track.layer),
                width: Some(track.width as f64),
                at: V::of(track.start),
                ..Props::default()
            };
            let limit = self.rules.clearance(&me, &other, &NoZones).value;
            shape.gap(&other_shape, limit - EPSILON).is_none()
        })
    }

    /// Rounds the corners of a route with `radius`, keeping the rules: an
    /// arc that comes too close to other copper gets a smaller radius, or
    /// the corner stays. `skip` and `extra` work as in
    /// [`Router::clear_among`]. Arcs smaller than half the track width are
    /// not made.
    #[must_use]
    pub fn round_route(
        &self,
        request: &Request,
        points: &[V],
        radius: f64,
        skip: &dyn Fn(ItemRef) -> bool,
        extra: &[Track],
    ) -> Rounded {
        let points = simplify(points);
        if points.len() < 2 {
            return Rounded::default();
        }
        let smallest = (request.width / 2.0).max(1_000.0);
        let mut result = Rounded::default();
        let arcs: Vec<Option<(V, V, V)>> = corners(&points)
            .into_iter()
            .map(|corner| {
                let corner = corner?;
                let first = radius.min(corner.max_radius());
                for (step, r) in [first, first / 2.0, first / 4.0].into_iter().enumerate() {
                    if r < smallest {
                        break;
                    }
                    let (start, mid, end) = corner.arc(r);
                    let samples = geom::arc_points(start, mid, end, TOLERANCE);
                    let clear = samples
                        .windows(2)
                        .all(|pair| self.clear_among(request, pair[0], pair[1], skip, extra));
                    if clear {
                        if step == 0 {
                            result.rounded += 1;
                        } else {
                            result.reduced += 1;
                        }
                        return Some((start, mid, end));
                    }
                }
                result.kept += 1;
                None
            })
            .collect();
        result.pieces = assemble(&points, &arcs);
        result
    }
}

/// The tracks of rounded pieces (net, layer and width of a template).
#[must_use]
pub fn tracks_of(pieces: &[Piece], template: &Track) -> Vec<Track> {
    pieces
        .iter()
        .map(|piece| Track {
            id: Id::random(),
            layer: template.layer,
            net: template.net,
            width: template.width,
            start: piece.start.point(),
            end: piece.end.point(),
            mid: piece.mid.map(V::point),
            locked: false,
        })
        .collect()
}

/// What rounding (or sharpening) the tracks of a board changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// Tracks removed.
    pub removed: Vec<Id>,
    /// Tracks added in their place.
    #[serde(skip)]
    pub added: Vec<Track>,
    /// Corners rounded with the full radius.
    pub rounded: usize,
    /// Corners rounded with a smaller radius.
    pub reduced: usize,
    /// Corners left as they were.
    pub kept: usize,
    /// Arcs turned into corners.
    pub sharpened: usize,
}

/// A chain of tracks that run into each other: its points and its tracks.
struct Chain {
    points: Vec<V>,
    tracks: Vec<Id>,
}

/// Joins straight, unlocked tracks into chains: two tracks of the same
/// net, layer and width are joined where they meet if no other track, via
/// or pad is there.
fn chains<S: BuildHasher>(
    pcb: &Pcb,
    router: &Router<'_>,
    ids: &HashSet<Id, S>,
) -> Vec<(Track, Chain)> {
    let mut ends: HashMap<(CopperLayer, Point), Vec<Id>> = HashMap::new();
    for track in &pcb.tracks {
        for p in [track.start, track.end] {
            ends.entry((track.layer, p)).or_default().push(track.id);
        }
    }
    let vias: HashSet<Point> = pcb.vias.iter().map(|v| v.at).collect();
    let selected: BTreeMap<Id, &Track> = pcb
        .tracks
        .iter()
        .filter(|t| ids.contains(&t.id) && t.mid.is_none() && !t.locked && t.start != t.end)
        .map(|t| (t.id, t))
        .collect();
    let pad_at = |layer: CopperLayer, p: Point| -> bool {
        let bit = router.board.layer_bit(layer).unwrap_or(0);
        let probe = Shape::disc(V::of(p), 0.0);
        router
            .board
            .copper_near(BBox::of(V::of(p)).grow(1.0))
            .any(|index| {
                let item = &router.board.copper[index];
                matches!(item.item, ItemRef::Pad { .. })
                    && item.layers & bit != 0
                    && item.shape.gap(&probe, 1.0).is_some()
            })
    };
    // The other track at a joint both tracks may round, if there is one.
    let partner = |track: &Track, p: Point| -> Option<Id> {
        let at = ends.get(&(track.layer, p))?;
        if at.len() != 2 || vias.contains(&p) || pad_at(track.layer, p) {
            return None;
        }
        let other = *at.iter().find(|id| **id != track.id)?;
        let other_track = selected.get(&other)?;
        (other_track.net == track.net && other_track.width == track.width).then_some(other)
    };
    let mut used: HashSet<Id> = HashSet::new();
    let mut out = Vec::new();
    for (&id, &track) in &selected {
        if used.contains(&id) {
            continue;
        }
        // Walk back to the start of the chain.
        let (mut first, mut from) = (track, track.start);
        let mut seen = HashSet::from([id]);
        while let Some(prev) = partner(first, from) {
            if !seen.insert(prev) {
                break;
            }
            let prev_track = selected[&prev];
            from = if prev_track.end == from {
                prev_track.start
            } else {
                prev_track.end
            };
            first = prev_track;
        }
        // The start is the end of `first` that is not joined.
        let mut at = from;
        let mut current = first;
        let mut chain = Chain {
            points: vec![V::of(at)],
            tracks: Vec::new(),
        };
        loop {
            used.insert(current.id);
            chain.tracks.push(current.id);
            at = if current.start == at {
                current.end
            } else {
                current.start
            };
            chain.points.push(V::of(at));
            match partner(current, at) {
                Some(next) if !used.contains(&next) => current = selected[&next],
                _ => break,
            }
        }
        out.push((first.clone(), chain));
    }
    out
}

/// Rounds the corners of the straight tracks `ids` with `radius` (see the
/// module docs).
#[must_use]
pub fn round_tracks<S: BuildHasher>(
    pcb: &Pcb,
    rules: Option<&Rules>,
    ids: &HashSet<Id, S>,
    radius: f64,
) -> Change {
    let router = Router::new(pcb, rules);
    let mut change = Change::default();
    for (template, chain) in chains(pcb, &router, ids) {
        if chain.points.len() < 3 {
            continue;
        }
        let request = Request {
            layer: template.layer,
            net: template.net,
            partner: None,
            width: template.width as f64,
            start: chain.points[0],
            target: chain.points[chain.points.len() - 1],
            diagonal_first: false,
            corners: Corners::Deg45,
            previous: None,
        };
        let rounded = router.round_route(&request, &chain.points, radius, &|_| false, &[]);
        change.rounded += rounded.rounded;
        change.reduced += rounded.reduced;
        change.kept += rounded.kept;
        if rounded.rounded + rounded.reduced == 0 {
            continue;
        }
        change.removed.extend(chain.tracks);
        change.added.extend(tracks_of(&rounded.pieces, &template));
    }
    change
}

/// Turns the arcs among `ids` back into corners: two straight tracks that
/// meet where the arc's tangents cross. Arcs of half a circle or more stay.
#[must_use]
pub fn sharpen_tracks<S: BuildHasher>(pcb: &Pcb, ids: &HashSet<Id, S>) -> Change {
    let mut change = Change::default();
    for track in pcb
        .tracks
        .iter()
        .filter(|t| ids.contains(&t.id) && !t.locked)
    {
        let Some(mid) = track.mid else {
            continue;
        };
        let (start, end) = (V::of(track.start), V::of(track.end));
        let Some(corner) = corner_of(start, V::of(mid), end) else {
            continue;
        };
        change.removed.push(track.id);
        change.sharpened += 1;
        for (a, b) in [(start, corner), (corner, end)] {
            change.added.push(Track {
                id: Id::random(),
                start: a.point(),
                end: b.point(),
                mid: None,
                locked: false,
                ..track.clone()
            });
        }
    }
    change
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::tests::{board_with, pad, track};

    fn path(points: &[(f64, f64)]) -> Vec<V> {
        points
            .iter()
            .map(|&(x, y)| V::new(x * 1e6, y * 1e6))
            .collect()
    }

    /// The direction where a piece begins and where it ends.
    fn directions(piece: &Piece) -> (V, V) {
        let points = piece.points();
        let n = points.len();
        (
            points[1].sub(points[0]).unit(),
            points[n - 1].sub(points[n - 2]).unit(),
        )
    }

    #[test]
    fn arcs_touch_both_segments() {
        // A 90° corner and a 45° corner.
        let points = path(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (20.0, 20.0)]);
        let rounded = round(&points, 2e6);
        assert_eq!((rounded.rounded, rounded.kept), (2, 0));
        let arcs: Vec<&Piece> = rounded.pieces.iter().filter(|p| p.mid.is_some()).collect();
        assert_eq!(arcs.len(), 2);
        // The first arc: radius 2 mm from (8, 0) to (10, 2).
        let first = arcs[0];
        assert!(first.start.dist(V::new(8e6, 0.0)) < 1.0, "{first:?}");
        assert!(first.end.dist(V::new(10e6, 2e6)) < 1.0, "{first:?}");
        let (_, radius, _, sweep) =
            geom::arc_through(first.start, first.mid.unwrap(), first.end).expect("an arc");
        assert!((radius - 2e6).abs() < 10.0, "{radius}");
        assert!((sweep.abs() - PI / 2.0).abs() < 1e-6);
        // The pieces join without gaps, and every arc is tangent to the
        // straight pieces next to it.
        for pair in rounded.pieces.windows(2) {
            assert!(pair[0].end.dist(pair[1].start) < 1.0);
            let (_, out) = directions(&pair[0]);
            let (into, _) = directions(&pair[1]);
            assert!(out.dot(into) > 0.999, "{pair:?}");
        }
        assert_eq!(rounded.pieces[0].start, points[0]);
        assert_eq!(rounded.pieces.last().unwrap().end, points[3]);
    }

    #[test]
    fn short_segments_limit_the_radius() {
        // A 90° turn made of two 45° bends with a 1 mm diagonal between.
        let d = 1e6 / 2_f64.sqrt();
        let points = vec![
            V::new(0.0, 0.0),
            V::new(10e6, 0.0),
            V::new(10e6 + d, d),
            V::new(10e6 + d, 10e6),
        ];
        let rounded = round(&points, 5e6);
        assert_eq!(rounded.rounded, 2);
        // Both arcs share the diagonal: it has no straight piece left.
        let straight: Vec<&Piece> = rounded.pieces.iter().filter(|p| p.mid.is_none()).collect();
        assert_eq!(straight.len(), 2, "{:?}", rounded.pieces);
        // A collinear point is no corner.
        let line = path(&[(0.0, 0.0), (5.0, 0.0), (10.0, 0.0)]);
        let flat = round(&line, 1e6);
        assert_eq!(flat.pieces.len(), 1);
        assert_eq!(flat.rounded + flat.kept, 0);
    }

    #[test]
    fn arcs_turn_back_into_corners() {
        let points = path(&[(0.0, 0.0), (10.0, 0.0), (20.0, 10.0)]);
        let rounded = round(&points, 3e6);
        let arc = rounded.pieces.iter().find(|p| p.mid.is_some()).unwrap();
        let corner = corner_of(arc.start, arc.mid.unwrap(), arc.end).unwrap();
        assert!(corner.dist(V::new(10e6, 0.0)) < 5.0, "{corner:?}");
    }

    #[test]
    fn arcs_keep_the_clearance_and_round_board_tracks() {
        let (gnd, vcc) = (Id::random(), Id::random());
        let mut pcb = board_with(Vec::new());
        for (id, name) in [(gnd, "GND"), (vcc, "VCC")] {
            pcb.nets.insert(ew_model::pcb::Net {
                id,
                name: name.into(),
                class: String::new(),
            });
        }
        // An L of GND tracks around a corner at (10, 0).
        let a = track(gnd, Point::mm(0, 0), Point::mm(10, 0), CopperLayer::Top);
        let b = track(gnd, Point::mm(10, 0), Point::mm(10, 10), CopperLayer::Top);
        pcb.tracks.insert(a.clone());
        pcb.tracks.insert(b.clone());
        let ids = HashSet::from([a.id, b.id]);
        let free = round_tracks(&pcb, None, &ids, 3e6);
        assert_eq!(
            (free.rounded, free.reduced, free.kept),
            (1, 0, 0),
            "{free:?}"
        );
        assert_eq!(free.removed.len(), 2);
        assert_eq!(free.added.len(), 3);
        assert_eq!(free.added.iter().filter(|t| t.mid.is_some()).count(), 1);
        // A VCC pad inside the bend: the full arc would come too close.
        let fp = pcb.footprints.iter().next().unwrap().id;
        let mut fp_obj = pcb.footprints.get(fp).unwrap().clone();
        fp_obj.pads = vec![pad("1", Point::mm(9, 1), Some(vcc))];
        pcb.footprints.insert(fp_obj);
        let blocked = round_tracks(&pcb, None, &ids, 3e6);
        assert_eq!(blocked.rounded, 0, "{blocked:?}");
        assert_eq!(blocked.reduced + blocked.kept, 1, "{blocked:?}");
        // The tracks pass the DRC either way.
        let mut done = pcb.clone();
        for id in &blocked.removed {
            done.tracks.remove(*id);
        }
        for t in blocked.added {
            done.tracks.insert(t);
        }
        let report = crate::drc::check(&done, None, &crate::drc::Options::default());
        let clearance: Vec<_> = report
            .findings
            .iter()
            .filter(|f| f.code == "clearance")
            .collect();
        assert!(clearance.is_empty(), "{clearance:#?}");
        // A pad at the joint stops the chain: nothing to round.
        let mut joint = pcb.clone();
        let mut fp_obj = joint.footprints.get(fp).unwrap().clone();
        fp_obj.pads = vec![pad("1", Point::mm(10, 0), Some(gnd))];
        joint.footprints.insert(fp_obj);
        let none = round_tracks(&joint, None, &ids, 3e6);
        assert_eq!(none.removed.len(), 0);
        // Sharpening turns the arc back into a corner.
        let mut arced = pcb.clone();
        for id in &free.removed {
            arced.tracks.remove(*id);
        }
        let arc_id = free.added.iter().find(|t| t.mid.is_some()).unwrap().id;
        for t in free.added.clone() {
            arced.tracks.insert(t);
        }
        let sharp = sharpen_tracks(&arced, &HashSet::from([arc_id]));
        assert_eq!(sharp.sharpened, 1);
        assert!(
            sharp
                .added
                .iter()
                .any(|t| V::of(t.end).dist(V::new(10e6, 0.0)) < 5.0)
        );
    }
}
