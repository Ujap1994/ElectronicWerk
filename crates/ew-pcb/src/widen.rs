//! Widening tracks where there is room: every track narrower than the width
//! its net class or a custom rule asks for becomes as wide as the clearance
//! to the copper of other nets, the board edge, non-plated holes and
//! keep-out areas allows — up to that width, never beyond a custom maximum.
//!
//! Copper pours of other nets do not count: they are filled again
//! afterwards and keep their clearance to the wider track. Tracks are
//! widened one after the other, each against the widths already given to
//! its neighbours, so two neighbours never take the same room twice.

use std::collections::HashMap;

use ew_model::id::Id;
use ew_model::pcb::Pcb;
use ew_model::rules::{Rules, matches_pattern};
use ew_model::units::Nm;
use serde::Serialize;

use crate::drc::{EPSILON, NetInfo, Zones, item_props, net_table};
use crate::geom::Shape;
use crate::items::{Board, ItemRef};
use crate::rules::RuleSet;

/// What to widen.
#[derive(Debug, Clone)]
pub struct Options {
    /// Only nets whose names match one of these patterns (`*`, `?`; empty:
    /// every net).
    pub nets: Vec<String>,
    /// Widths are multiples of this (nm).
    pub step: Nm,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            nets: Vec::new(),
            step: 10_000,
        }
    }
}

/// A track that gets wider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Widened {
    /// The track.
    pub track: Id,
    /// Its width before.
    pub from: Nm,
    /// Its new width.
    pub to: Nm,
}

/// The tracks of a board that can get wider, and their new widths.
#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    reason = "board widths fit both; one pass over the obstacles of each track"
)]
pub fn widen(pcb: &Pcb, rules: Option<&Rules>, options: &Options) -> Vec<Widened> {
    let board = Board::new(pcb);
    let mut set = RuleSet::new(rules);
    set.cache_classes(pcb.nets.iter().map(|n| (n.name.clone(), n.class.clone())));
    let nets = net_table(pcb, &set);
    let zones = Zones::new(pcb, &board);
    let no_net = NetInfo {
        name: String::new(),
        class: ew_model::rules::DEFAULT_NET_CLASS.to_owned(),
    };
    let net = |id: Option<Id>| id.and_then(|id| nets.get(&id)).unwrap_or(&no_net);
    let step = options.step.max(1) as f64;
    let reach = set.max_clearance();
    // New radii of the copper items widened so far.
    let mut radius: HashMap<usize, f64> = HashMap::new();
    let mut out = Vec::new();
    for (index, item) in board.copper.iter().enumerate() {
        let ItemRef::Track { id } = item.item else {
            continue;
        };
        let Some(track) = pcb.tracks.get(id) else {
            continue;
        };
        if track.mid.is_some() || track.locked {
            continue;
        }
        let info = net(item.net);
        if !options.nets.is_empty()
            && !options
                .nets
                .iter()
                .any(|pattern| matches_pattern(pattern, &info.name))
        {
            continue;
        }
        let layer = board.layers_of(item.layers).next();
        let props = item_props(&board, info, item, layer);
        let limits = set.track_width(&props, &zones);
        let mut target = limits.preferred;
        if let Some(max) = &limits.max {
            target = target.min(max.value);
        }
        let width = track.width as f64;
        if target < width + step {
            continue;
        }
        let center = Shape {
            core: item.shape.core.clone(),
            radius: 0.0,
        };
        let mut room = target / 2.0;
        // Copper of other nets (pours excepted).
        for other_index in board.copper_near(item.bbox.grow(target / 2.0 + reach)) {
            if other_index == index {
                continue;
            }
            let other = &board.copper[other_index];
            if other.layers & item.layers == 0
                || (item.net.is_some() && other.net == item.net)
                || matches!(other.item, ItemRef::Zone { .. })
            {
                continue;
            }
            let other_props = item_props(&board, net(other.net), other, layer);
            let limit = set.clearance(&props, &other_props, &zones).value + EPSILON;
            let shape = radius.get(&other_index).map_or_else(
                || other.shape.clone(),
                |r| Shape {
                    core: other.shape.core.clone(),
                    radius: *r,
                },
            );
            if let Some(gap) = shape.gap(&center, room + limit) {
                room = room.min(gap - limit);
            }
        }
        // Non-plated holes keep the board's clearance.
        let hole_limit = set.constraints.min_clearance as f64 + EPSILON;
        for hole_index in board.holes_near(item.bbox.grow(target / 2.0 + hole_limit)) {
            let hole = &board.holes[hole_index];
            if hole.plated {
                continue;
            }
            if let Some(gap) = hole.shape.gap(&center, room + hole_limit) {
                room = room.min(gap - hole_limit);
            }
        }
        // The board edge.
        let edge = set.edge_clearance(&props, &zones).value + EPSILON;
        if let Some(gap) = board.outline.edge_gap(&center, room + edge) {
            room = room.min(gap - edge);
        }
        // Keep-out areas without tracks.
        for keepout in &board.keepouts {
            if keepout.rules.tracks && keepout.layers & item.layers != 0 {
                if let Some(gap) = keepout.shape.gap(&center, room) {
                    room = room.min(gap);
                }
            }
        }
        let new_width = ((2.0 * room) / step).floor() * step;
        if new_width < width + step / 2.0 {
            continue;
        }
        radius.insert(index, new_width / 2.0);
        out.push(Widened {
            track: id,
            from: track.width,
            to: new_width as Nm,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::tests::{board_with, track};
    use crate::drc::{Options as DrcOptions, check};
    use ew_model::layer::{CopperLayer, Layer};
    use ew_model::pcb::{BoardShape, Net};
    use ew_model::shape::Geometry;
    use ew_model::units::{Point, um};

    #[test]
    fn tracks_get_as_wide_as_their_class_and_the_clearance_allow() {
        let mut pcb = board_with(Vec::new());
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::mm(-5, -5),
                end: Point::mm(40, 20),
            },
            width: um(100),
            filled: false,
        });
        let (a, b) = (Id::random(), Id::random());
        for (id, name) in [(a, "A"), (b, "B")] {
            pcb.nets.insert(Net {
                id,
                name: name.into(),
                class: String::new(),
            });
        }
        // Two narrow tracks 0.8 mm apart (centre to centre), and one alone.
        let narrow = |net: Id, y: i64| {
            let mut t = track(net, Point::new(0, y), Point::mm(20, 0), CopperLayer::Top);
            t.end = Point::new(20_000_000, y);
            t.width = um(150);
            t
        };
        let near_a = narrow(a, 0);
        let near_b = narrow(b, 800_000);
        let alone = narrow(a, 10_000_000);
        for t in [near_a.clone(), near_b.clone(), alone.clone()] {
            pcb.tracks.insert(t);
        }
        let widened = widen(&pcb, None, &Options::default());
        let width = |id: Id| widened.iter().find(|w| w.track == id).map(|w| w.to);
        // The lone track gets the class width (0.25 mm).
        assert_eq!(width(alone.id), Some(um(250)));
        // The pair shares the room: 0.8 mm minus 0.2 mm clearance.
        let pair = width(near_a.id).unwrap_or(um(150)) + width(near_b.id).unwrap_or(um(150));
        assert!(pair <= um(1_200), "{widened:?}");
        assert!(pair > um(300), "{widened:?}");
        // Applied, the board stays clean.
        for w in &widened {
            let mut t = pcb.tracks.get(w.track).unwrap().clone();
            t.width = w.to;
            pcb.tracks.insert(t);
        }
        let report = check(&pcb, None, &DrcOptions::default());
        assert!(
            !report
                .findings
                .iter()
                .any(|f| f.code == "clearance" || f.code == "copper-to-edge"),
            "{:#?}",
            report.findings
        );
        // Only the nets asked for.
        let only_b = widen(
            &pcb,
            None,
            &Options {
                nets: vec!["B".into()],
                ..Options::default()
            },
        );
        assert!(only_b.iter().all(|w| w.track == near_b.id));
    }
}
