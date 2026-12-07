//! Checks of manufacturability (DFM): what a board house can etch, mask,
//! drill and print, beyond the clearances of the design rules.
//!
//! - `acid-trap`: tracks of a net that meet at an angle below 90°. The
//!   etchant stays in the narrow wedge and eats into the copper.
//! - `copper-sliver`: parts of a copper pour narrower than the minimum
//!   track width. They can come off the board and short other copper.
//! - `mask-web`: solder mask between the openings of two pads of different
//!   nets narrower than the board house can make. It is left out and the
//!   pads may bridge when soldered.
//! - `drill-aspect`: a plated hole too small for the board thickness to
//!   be plated reliably.
//! - `silk-text`: silkscreen text too small to be legible.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer};
use ew_model::pcb::{FilledArea, ViaType};
use ew_model::rules::ErcSeverity;
use rayon::prelude::*;

use super::{Context, Detail, EPSILON, Region, Target, meeting_point, mm};
use crate::geom::{self, BBox, V};
use crate::items::{ItemRef, footprint_xform};
use crate::poly;

/// Angles of copper below this are acid traps (with a little room for
/// rounding: 89.5°).
const ACID_ANGLE: f64 = 89.5;

pub(super) fn run(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    // A check set to Ignore costs nothing.
    let on = |ctx: &Context<'_>, code: &str| ctx.settings.severity(code) != ErcSeverity::Ignore;
    if on(ctx, "acid-trap") {
        acid_traps(ctx, in_region);
    }
    if on(ctx, "copper-sliver") {
        copper_slivers(ctx, in_region);
    }
    if on(ctx, "mask-web") {
        mask_webs(ctx, in_region);
    }
    if on(ctx, "drill-aspect") {
        drill_aspect(ctx, in_region);
    }
    if on(ctx, "silk-text") {
        silk_texts(ctx, in_region);
    }
}

/// A rounded point, the key of a junction.
fn key(p: V) -> (i64, i64) {
    (p.x.round() as i64, p.y.round() as i64)
}

/// The direction a track leaves a point in (along an arc: its first
/// piece).
fn leaving(points: &[V]) -> Option<V> {
    let (a, b) = (*points.first()?, *points.get(1)?);
    let length = a.dist(b);
    (length > 0.0).then(|| b.sub(a).scale(1.0 / length))
}

/// Junction: layer, net and point.
type Junction = (CopperLayer, Id, (i64, i64));

/// The tracks leaving a junction: track and direction.
type Leaving = Vec<(Id, V)>;

/// Slivers of a fill: where and how large.
type Pieces = Vec<(V, f64)>;

/// The sharpest angle between the tracks leaving a joint, below the acid
/// trap angle, and the two tracks that make it.
fn sharpest(list: &[(Id, V)]) -> Option<(f64, Vec<Id>)> {
    let mut angles: Vec<(f64, Id)> = list
        .iter()
        .map(|(id, d)| (d.y.atan2(d.x).to_degrees().rem_euclid(360.0), *id))
        .collect();
    angles.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut smallest: Option<(f64, Vec<Id>)> = None;
    for (index, &(angle, id)) in angles.iter().enumerate() {
        let (next, other) = angles[(index + 1) % angles.len()];
        let gap = (next - angle).rem_euclid(360.0);
        // Tracks on top of each other (no gap) are no wedge.
        if gap > 1.0 && gap < ACID_ANGLE && smallest.as_ref().is_none_or(|(s, _)| gap < *s) {
            let mut tracks = vec![id, other];
            tracks.dedup();
            smallest = Some((gap, tracks));
        }
    }
    smallest
}

fn acid_traps(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let pcb = ctx.board.pcb;
    let mut ends: HashMap<Junction, (V, Leaving)> = HashMap::new();
    for track in &pcb.tracks {
        let Some(net) = track.net else {
            continue;
        };
        let (start, end) = (V::of(track.start), V::of(track.end));
        let mut points = match track.mid {
            Some(mid) => geom::arc_points(start, V::of(mid), end, 1_000.0),
            None => vec![start, end],
        };
        for at_start in [true, false] {
            if !at_start {
                points.reverse();
            }
            let here = points[0];
            if !in_region(BBox::of(here)) {
                continue;
            }
            if let Some(direction) = leaving(&points) {
                ends.entry((track.layer, net, key(here)))
                    .or_insert((here, Vec::new()))
                    .1
                    .push((track.id, direction));
            }
        }
    }
    // Judged in parallel. Track ends may lie on the middle of another
    // track: that one leaves the point both ways. The pad or via test comes
    // last, only for sharp joints.
    let board = &ctx.board;
    let junctions: Vec<(Junction, (V, Leaving))> = ends.into_iter().collect();
    let mut found: Vec<(Junction, V, f64, Vec<Id>)> = junctions
        .into_par_iter()
        .filter_map(|(junction, (here, mut list))| {
            let (layer, net, _) = junction;
            for j in board.copper_near(BBox::of(here).grow(1_000.0)) {
                let ItemRef::Track { id } = board.copper[j].item else {
                    continue;
                };
                let Some(track) = pcb
                    .tracks
                    .get(id)
                    .filter(|t| t.mid.is_none() && t.layer == layer && t.net == Some(net))
                else {
                    continue;
                };
                let (a, b) = (V::of(track.start), V::of(track.end));
                if a.dist(here) < 1_000.0
                    || b.dist(here) < 1_000.0
                    || geom::point_segment(here, a, b) >= 1_000.0
                    || list.iter().any(|(other, _)| *other == id)
                {
                    continue;
                }
                let along = b.sub(a).scale(1.0 / a.dist(b));
                list.push((id, along));
                list.push((id, along.scale(-1.0)));
            }
            if list.len() < 2 {
                return None;
            }
            let (gap, tracks) = sharpest(&list)?;
            // A pad or via of the net covers the joint: no wedge is left.
            let covered = board.copper_near(BBox::of(here)).into_iter().any(|j| {
                let item = &board.copper[j];
                matches!(item.item, ItemRef::Pad { .. } | ItemRef::Via { .. })
                    && item.net == Some(net)
                    && item.shape.contains(here)
            });
            (!covered).then_some((junction, here, gap, tracks))
        })
        .collect();
    found.sort_by_key(|(junction, ..)| (junction.2, junction.0));
    for ((layer, net, _), here, gap, tracks) in found {
        let name = pcb
            .nets
            .get(net)
            .map_or_else(String::new, |n| n.name.clone());
        let degrees = format!("{gap:.0}°");
        ctx.report(
            "acid-trap",
            format!("Tracks of {name} meet at {degrees}: an acid trap (less than 90°)"),
            here,
            tracks.into_iter().map(Target::object).collect(),
            Detail {
                args: vec![("net", name), ("angle", degrees)],
                layer: Some(layer),
            },
        );
    }
}

/// The pieces of a filled area narrower than `2 · radius`: where and how
/// large. Cached by the area's points, since fills change only when they
/// are filled again and the online check looks at them after every edit.
fn slivers(area: &FilledArea, radius: f64) -> Pieces {
    static CACHE: OnceLock<Mutex<HashMap<u64, Pieces>>> = OnceLock::new();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ radius.to_bits();
    let mut mix = |v: i64| {
        hash = (hash ^ u64::from_ne_bytes(v.to_ne_bytes())).wrapping_mul(0x0100_0000_01b3);
    };
    for ring in std::iter::once(&area.points).chain(area.holes.iter()) {
        mix(i64::MAX);
        for p in ring {
            mix(p.x);
            mix(p.y);
        }
    }
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(&hash).cloned()) {
        return found;
    }
    let polygon: Vec<Vec<V>> = std::iter::once(&area.points)
        .chain(area.holes.iter())
        .map(|ring| ring.iter().map(|p| V::of(*p)).collect())
        .collect();
    let polygons = [polygon];
    let tolerance = 1_000.0;
    let opened = poly::offset(
        &poly::offset(&polygons, -radius, tolerance),
        radius,
        tolerance,
    );
    // Corners of the fill round off in the opening too; only pieces larger
    // than such a corner (a 30° corner leaves 2.4 r²) count.
    let least = 3.0 * radius * radius;
    let found: Pieces = poly::difference(&polygons, &opened)
        .into_iter()
        .filter_map(|piece| {
            let size = poly::area(std::slice::from_ref(&piece));
            let outline = piece.first()?;
            let bbox = outline
                .iter()
                .fold(BBox::EMPTY, |b, p| b.union(BBox::of(*p)));
            (size > least).then(|| (bbox.center(), size))
        })
        .collect();
    if let Ok(mut cache) = cache.lock() {
        if cache.len() > 50_000 {
            cache.clear();
        }
        cache.insert(hash, found.clone());
    }
    found
}

fn copper_slivers(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let radius = ctx.rules.constraints.min_track_width as f64 / 2.0;
    if radius <= 0.0 {
        return;
    }
    let mut found: Vec<(Id, CopperLayer, V, f64, String)> = Vec::new();
    for zone in ctx.board.pcb.zones.iter().filter(|z| z.is_pour()) {
        for area in &zone.filled {
            let bbox = area
                .points
                .iter()
                .fold(BBox::EMPTY, |b, p| b.union(BBox::of(V::of(*p))));
            if !in_region(bbox) {
                continue;
            }
            for (at, size) in slivers(area, radius) {
                if in_region(BBox::of(at)) {
                    found.push((zone.id, area.layer, at, size, zone.name.clone()));
                }
            }
        }
    }
    let limit = mm(radius * 2.0);
    for (zone, layer, at, size, name) in found {
        let what = if name.is_empty() {
            "A copper pour".to_owned()
        } else {
            format!("Copper pour {name}")
        };
        ctx.report(
            "copper-sliver",
            format!(
                "{what} has a sliver narrower than {limit} ({:.3} mm²)",
                size / 1e12
            ),
            at,
            vec![Target::object(zone)],
            Detail {
                args: vec![
                    ("zone", what),
                    ("required", limit.clone()),
                    ("area", format!("{:.3} mm²", size / 1e12)),
                ],
                layer: Some(layer),
            },
        );
    }
}

/// The solder mask margin of an exposed copper item (its pad's own).
fn mask_margin(ctx: &Context<'_>, item: ItemRef) -> f64 {
    match item {
        ItemRef::Pad { footprint, index } => ctx
            .board
            .footprint(footprint)
            .and_then(|fp| fp.pads.get(index))
            .and_then(|pad| pad.mask_margin)
            .unwrap_or(0) as f64,
        _ => 0.0,
    }
}

fn mask_webs(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let least = ctx.rules.constraints.min_mask_web as f64;
    if least <= 0.0 {
        return;
    }
    let exposed = ctx.board.exposed.clone();
    let open: std::collections::HashSet<(ew_model::layer::Side, usize)> =
        exposed.iter().copied().collect();
    let mut found = Vec::new();
    for &(side, i) in &exposed {
        let a = &ctx.board.copper[i];
        if !in_region(a.bbox) {
            continue;
        }
        let margin_a = mask_margin(ctx, a.item);
        let reach = least + margin_a.max(0.0) * 2.0 + 1_000_000.0;
        for j in ctx.board.copper_near(a.bbox.grow(reach)) {
            if j <= i || !open.contains(&(side, j)) {
                continue;
            }
            let b = &ctx.board.copper[j];
            // Bridged copper of one net does no harm.
            if a.item == b.item || (a.net.is_some() && a.net == b.net) {
                continue;
            }
            let margins = margin_a + mask_margin(ctx, b.item);
            let Some(gap) = a.shape.gap(&b.shape, least + margins - EPSILON) else {
                continue;
            };
            // Touching copper is a short, found by the clearance check.
            if gap <= 0.0 {
                continue;
            }
            let web = (gap - margins).max(0.0);
            found.push((i, j, web, meeting_point(a.bbox, b.bbox)));
        }
    }
    for (i, j, web, at) in found {
        let (la, lb) = (ctx.label(i), ctx.label(j));
        let targets = vec![
            Target::of(ctx.board.copper[i].item),
            Target::of(ctx.board.copper[j].item),
        ];
        let layer = ctx.first_layer(ctx.board.copper[i].layers);
        ctx.report(
            "mask-web",
            format!(
                "The solder mask between {la} and {lb} is {} wide, less than {}: it may be left out, and the pads can bridge",
                mm(web),
                mm(least)
            ),
            at,
            targets,
            Detail {
                args: vec![
                    ("a", la),
                    ("b", lb),
                    ("actual", mm(web)),
                    ("required", mm(least)),
                ],
                layer,
            },
        );
    }
}

fn drill_aspect(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let ratio = f64::from(ctx.rules.constraints.max_aspect_ratio);
    let thickness = ctx.board.pcb.stackup.thickness() as f64;
    if ratio <= 0.0 || thickness <= 0.0 {
        return;
    }
    let least = thickness / ratio;
    let mut found: Vec<(Target, V, f64)> = Vec::new();
    for via in &ctx.board.pcb.vias {
        // Blind, buried and microvias are not as deep as the board.
        if via.via_type() != ViaType::Through {
            continue;
        }
        let at = V::of(via.at);
        let drill = via.drill as f64;
        if drill > 0.0 && drill < least - EPSILON && in_region(BBox::of(at)) {
            found.push((Target::object(via.id), at, drill));
        }
    }
    for hole in &ctx.board.holes {
        let ItemRef::Pad { .. } = hole.item else {
            continue;
        };
        let at = hole.shape.anchor();
        if hole.plated
            && hole.diameter > 0.0
            && hole.diameter < least - EPSILON
            && in_region(BBox::of(at))
        {
            found.push((Target::of(hole.item), at, hole.diameter));
        }
    }
    let board = mm(thickness);
    let limit = format!("{ratio:.0}:1");
    for (target, at, drill) in found {
        let actual = format!("{:.1}:1", thickness / drill);
        ctx.report(
            "drill-aspect",
            format!(
                "A plated hole of {} in a {board} board has an aspect ratio of {actual}, more than {limit}",
                mm(drill)
            ),
            at,
            vec![target],
            Detail {
                args: vec![
                    ("drill", mm(drill)),
                    ("board", board.clone()),
                    ("actual", actual),
                    ("required", limit.clone()),
                ],
                layer: None,
            },
        );
    }
}

fn silk_texts(ctx: &mut Context<'_>, in_region: &Region<'_>) {
    let least = ctx.rules.constraints.min_silk_text_height as f64;
    if least <= 0.0 {
        return;
    }
    let pcb = ctx.board.pcb;
    let mut found: Vec<(Id, V, f64)> = Vec::new();
    for text in &pcb.texts {
        let at = V::of(text.at);
        if matches!(text.layer, Layer::Silkscreen(_))
            && !text.text.trim().is_empty()
            && (text.style.size as f64) < least - EPSILON
            && in_region(BBox::of(at))
        {
            found.push((text.id, at, text.style.size as f64));
        }
    }
    for fp in &pcb.footprints {
        let xf = footprint_xform(fp);
        for text in &fp.texts {
            let at = xf.apply(V::of(text.at));
            if text.visible
                && matches!(text.layer, Layer::Silkscreen(_))
                && (text.style.size as f64) < least - EPSILON
                && in_region(BBox::of(at))
            {
                found.push((fp.id, at, text.style.size as f64));
                break;
            }
        }
    }
    for (id, at, size) in found {
        ctx.report(
            "silk-text",
            format!(
                "Silkscreen text {} high is smaller than {} (board constraints)",
                mm(size),
                mm(least)
            ),
            at,
            vec![Target::object(id)],
            Detail {
                args: vec![("actual", mm(size)), ("required", mm(least))],
                layer: None,
            },
        );
    }
}
