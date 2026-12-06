//! The built-in autorouter.
//!
//! It routes the unrouted connections of a board (the ratsnest) one after
//! another, with 45° bends (or right angles when they are allowed), on the
//! copper layers it may use and with through vias between them.
//!
//! **Search.** The board is laid out as a grid of cells for every net class
//! and copper layer. A cell is _free_ for a net when a track of the class's
//! width centred there keeps the clearance (from the design rules, between
//! both net classes) to the copper of every other net, to holes, keep-out
//! areas and the board edge; a second grid says the same for a via of the
//! class. A* searches these grids in eight directions and through vias,
//! with costs for length, bends, vias and directions against a layer's
//! preferred direction (alternately horizontal and vertical), so routes
//! run straight and tidy.
//!
//! **Shapes.** The cells of a path become octilinear segments, which are
//! checked against the real copper shapes and every rule (also custom
//! rules), and against the tracks and vias placed so far; the ends join the
//! pads at their exact centres. A connection whose geometry breaks a rule
//! counts as unrouted.
//!
//! **Rip-up and reroute.** A connection that finds no way is searched again
//! with the copper of the other routed connections as a costly but passable
//! obstacle; the connections it would cross are taken out and routed again
//! after it, in the next pass. The best result over all passes is kept.
//!
//! Locked tracks and the routing on the board stay (unless `ripup` takes
//! the unlocked routing of the nets out first); zone fills are no obstacle,
//! as with interactive routing: fill the zones again afterwards.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};

use ew_model::id::Id;
use ew_model::layer::CopperLayer;
use ew_model::pcb::{Pcb, Track, Via};
use ew_model::rules::Rules;
use rayon::prelude::*;
use rstar::{AABB, RTree, RTreeObject};
use serde::Serialize;

use crate::connectivity::{self, Airwire};
use crate::drc::{EPSILON, item_props};
use crate::geom::{BBox, Shape, V};
use crate::items::{Board, ItemRef};
use crate::route::{Corners, Request, Router, bends_ok, dir_index};
use crate::rules::{NoZones, Props};

/// Settings of a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Only these nets (default: every net with unrouted connections).
    pub nets: Option<Vec<Id>>,
    /// The copper layers to route on (default: all).
    pub layers: Option<Vec<CopperLayer>>,
    /// Vias between the layers.
    pub vias: bool,
    /// Which bends are allowed.
    pub corners: Corners,
    /// Rip-up passes after the first one.
    pub passes: usize,
    /// Take the unlocked tracks and vias of the nets out first (route them
    /// from scratch).
    pub ripup: bool,
    /// Grid pitch (default: from the track widths and clearances).
    pub grid: Option<f64>,
    /// Track width for every net (default: the design rules of each net).
    pub width: Option<f64>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            nets: None,
            layers: None,
            vias: true,
            corners: Corners::Deg45,
            passes: 6,
            ripup: false,
            grid: None,
            width: None,
        }
    }
}

/// How far a run is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// The pass (1 = the first).
    pub pass: usize,
    /// Passes at most.
    pub passes: usize,
    /// Connections routed.
    pub routed: usize,
    /// Connections to route.
    pub total: usize,
}

/// A connection the run could not route.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Failed {
    /// Its net.
    pub net: String,
    /// One end.
    pub from: [f64; 2],
    /// The other end.
    pub to: [f64; 2],
}

/// The result of a run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    /// New tracks.
    pub tracks: Vec<Track>,
    /// New vias.
    pub vias: Vec<Via>,
    /// Tracks and vias taken out first (`ripup`).
    pub removed: Vec<Id>,
    /// Connections routed.
    pub routed: usize,
    /// Connections to route.
    pub total: usize,
    /// Connections left unrouted.
    pub failed: Vec<Failed>,
    /// Connections routed per net (by name).
    pub per_net: BTreeMap<String, usize>,
    /// Passes run.
    pub passes: usize,
    /// The run was stopped before it finished.
    pub cancelled: bool,
    /// Grid pitch used (nm).
    pub grid: f64,
}

/// Is told how a run goes; returns `false` to stop it.
pub trait Observer {
    /// Called after every connection.
    fn progress(&self, progress: Progress) -> bool;
}

impl<F: Fn(Progress) -> bool> Observer for F {
    fn progress(&self, progress: Progress) -> bool {
        self(progress)
    }
}

/// A path of (cell, layer) and, in probe mode, the connections it crosses.
type Found = (Vec<(usize, usize)>, BTreeSet<usize>);

/// No net: blocked for everyone.
const HARD: u32 = u32::MAX;
const FREE: u32 = 0;
const MAX_EXPANSIONS: usize = 400_000;
const NO_DIR: u8 = 8;
const DIRS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];
/// Cost of a cell crossed in probe mode (rip-up search).
const CROSSING: u64 = 6_000;
const VIA_COST: u64 = 9_000;
const BEND_COST: u64 = 400;

fn mark(cell: &mut u32, owner: u32) {
    *cell = match *cell {
        FREE => owner,
        same if same == owner => same,
        _ => HARD,
    };
}

fn free_for(cell: u32, net: u32) -> bool {
    cell == FREE || cell == net
}

/// The bend between two directions in 45° steps (0 to 4).
const fn turn(a: u8, b: u8) -> u8 {
    let d = (a + 8 - b) % 8;
    if d > 4 { 8 - d } else { d }
}

/// The cells of a board.
#[derive(Debug, Clone, Copy)]
struct Grid {
    origin: V,
    pitch: f64,
    nx: usize,
    ny: usize,
}

impl Grid {
    fn cells(&self) -> usize {
        self.nx * self.ny
    }

    fn index(&self, i: usize, j: usize) -> usize {
        j * self.nx + i
    }

    fn ij(&self, index: usize) -> (usize, usize) {
        (index % self.nx, index / self.nx)
    }

    fn center(&self, i: usize, j: usize) -> V {
        V::new(
            self.origin.x + i as f64 * self.pitch,
            self.origin.y + j as f64 * self.pitch,
        )
    }

    fn cell_of(&self, p: V) -> Option<(usize, usize)> {
        let i = ((p.x - self.origin.x) / self.pitch).round();
        let j = ((p.y - self.origin.y) / self.pitch).round();
        (i >= 0.0 && j >= 0.0 && (i as usize) < self.nx && (j as usize) < self.ny)
            .then_some((i as usize, j as usize))
    }

    /// The cell range covering a box, clamped to the grid.
    fn range(&self, area: BBox) -> Option<(usize, usize, usize, usize)> {
        let lo = |v: f64, o: f64| ((v - o) / self.pitch).floor().max(0.0);
        let hi = |v: f64, o: f64, n: usize| ((v - o) / self.pitch).ceil().min(n as f64 - 1.0);
        let (i0, j0) = (lo(area.min.x, self.origin.x), lo(area.min.y, self.origin.y));
        let (i1, j1) = (
            hi(area.max.x, self.origin.x, self.nx),
            hi(area.max.y, self.origin.y, self.ny),
        );
        (i0 <= i1 && j0 <= j1).then_some((i0 as usize, j0 as usize, i1 as usize, j1 as usize))
    }
}

/// The sizes a net class routes with.
#[derive(Debug, Clone)]
struct Class {
    name: String,
    width: f64,
    via_diameter: f64,
    via_drill: f64,
}

/// Occupancy of one class on one layer: for tracks and for vias, by the
/// board (`hard`) and by this run's routing (`soft`).
#[derive(Debug, Clone)]
struct Occupancy {
    track: Vec<u32>,
    via: Vec<u32>,
    soft_track: Vec<u32>,
    soft_via: Vec<u32>,
    /// Cells close to copper (within the clearance plus most of a cell):
    /// a step from or to such a cell is checked exactly.
    near: Vec<u32>,
    soft_near: Vec<u32>,
}

/// One connection to route.
#[derive(Debug, Clone)]
struct Connection {
    net: Id,
    net_index: u32,
    class: usize,
    from: V,
    to: V,
    from_layers: Vec<usize>,
    to_layers: Vec<usize>,
}

/// New copper of a routed connection.
#[derive(Debug, Clone, Default)]
struct Routed {
    tracks: Vec<Track>,
    vias: Vec<Via>,
}

#[derive(Debug, Clone)]
struct PlacedEntry {
    conn: usize,
    index: usize,
    envelope: AABB<[f64; 2]>,
}

impl RTreeObject for PlacedEntry {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.envelope
    }
}

impl PartialEq for PlacedEntry {
    fn eq(&self, other: &Self) -> bool {
        self.conn == other.conn && self.index == other.index
    }
}

/// A placed track or via (by connection and index; tracks first).
fn placed_shape(routed: &Routed, index: usize) -> (Shape, Option<CopperLayer>, f64) {
    if index < routed.tracks.len() {
        let t = &routed.tracks[index];
        (
            Shape::stadium(V::of(t.start), V::of(t.end), t.width as f64 / 2.0),
            Some(t.layer),
            t.width as f64,
        )
    } else {
        let v = &routed.vias[index - routed.tracks.len()];
        (
            Shape::disc(V::of(v.at), v.diameter as f64 / 2.0),
            None,
            v.diameter as f64,
        )
    }
}

struct Autorouter<'a> {
    router: Router<'a>,
    stack: Vec<CopperLayer>,
    layers: Vec<usize>,
    grid: Grid,
    classes: Vec<Class>,
    occupancy: Vec<Vec<Occupancy>>,
    net_index: HashMap<Id, u32>,
    connections: Vec<Connection>,
    routes: Vec<Option<Routed>>,
    placed: RTree<PlacedEntry>,
    options: Options,
}

impl<'a> Autorouter<'a> {
    #[allow(clippy::too_many_lines, reason = "setting up reads best in one piece")]
    fn new(pcb: &'a Pcb, rules: Option<&Rules>, options: &Options, airwires: &[Airwire]) -> Self {
        let router = Router::new(pcb, rules);
        let stack: Vec<CopperLayer> = pcb.stackup.copper_layers().collect();
        let layers: Vec<usize> = stack
            .iter()
            .enumerate()
            .filter(|(_, l)| options.layers.as_ref().is_none_or(|w| w.contains(l)))
            .map(|(i, _)| i)
            .collect();
        let mut net_index: HashMap<Id, u32> = HashMap::new();
        for (index, net) in pcb.nets.iter().enumerate() {
            net_index.insert(net.id, index as u32 + 1);
        }
        // The classes of the nets to route, with their sizes.
        let mut classes: Vec<Class> = Vec::new();
        let mut class_of: HashMap<String, usize> = HashMap::new();
        let mut connections = Vec::new();
        for wire in airwires {
            let info = router.net(Some(wire.net));
            let class = *class_of.entry(info.class.clone()).or_insert_with(|| {
                let start = router.start_with(
                    V::new(wire.from[0], wire.from[1]),
                    Some(wire.net),
                    None,
                    stack[0],
                );
                classes.push(Class {
                    name: info.class.clone(),
                    width: options.width.unwrap_or(start.width),
                    via_diameter: start.via_diameter,
                    via_drill: start.via_drill,
                });
                classes.len() - 1
            });
            let layers_of = |item: ItemRef| -> Vec<usize> {
                let bits = router
                    .board
                    .copper
                    .iter()
                    .filter(|c| c.item == item)
                    .fold(0_u64, |b, c| b | c.layers);
                (0..stack.len())
                    .filter(|i| {
                        router
                            .board
                            .layer_bit(stack[*i])
                            .is_some_and(|bit| bits & bit != 0)
                    })
                    .filter(|i| layers.contains(i))
                    .collect()
            };
            connections.push(Connection {
                net: wire.net,
                net_index: net_index.get(&wire.net).copied().unwrap_or(HARD),
                class,
                from: V::new(wire.from[0], wire.from[1]),
                to: V::new(wire.to[0], wire.to[1]),
                from_layers: layers_of(wire.from_item),
                to_layers: layers_of(wire.to_item),
            });
        }
        // Grid: half of the smallest width plus clearance, at least 50 µm,
        // and at most 4 million cells per layer.
        let area = if router.board.outline.area.is_some() {
            router.board.outline.area.as_ref().map(Shape::bbox)
        } else {
            None
        }
        .unwrap_or_else(|| {
            let points: Vec<V> = connections.iter().flat_map(|c| [c.from, c.to]).collect();
            if points.is_empty() {
                BBox::of(V::new(0.0, 0.0))
            } else {
                BBox::of_points(&points).grow(5e6)
            }
        });
        let clearance = router.rules.constraints.min_clearance.max(
            classes
                .iter()
                .map(|c| router.rules.class(&c.name).clearance)
                .min()
                .unwrap_or(0),
        ) as f64;
        let smallest = classes
            .iter()
            .map(|c| c.width)
            .fold(f64::INFINITY, f64::min);
        let mut pitch = options.grid.unwrap_or_else(|| {
            if smallest.is_finite() {
                (f64::midpoint(smallest, clearance) / 1_000.0).round() * 1_000.0
            } else {
                250_000.0
            }
        });
        pitch = pitch.max(50_000.0);
        let span = |w: f64, pitch: f64| (w / pitch).ceil() as usize + 1;
        let (width, height) = (area.max.x - area.min.x, area.max.y - area.min.y);
        while span(width, pitch) * span(height, pitch) > 4_000_000 {
            pitch *= 1.25;
        }
        let grid = Grid {
            origin: area.min,
            pitch,
            nx: span(width, pitch),
            ny: span(height, pitch),
        };
        let mut this = Self {
            router,
            stack,
            layers,
            grid,
            classes,
            occupancy: Vec::new(),
            net_index,
            routes: vec![None; connections.len()],
            connections,
            placed: RTree::new(),
            options: options.clone(),
        };
        this.occupancy = (0..this.classes.len())
            .map(|class| {
                (0..this.stack.len())
                    .into_par_iter()
                    .map(|layer| this.rasterize_board(class, layer))
                    .collect()
            })
            .collect();
        this
    }

    fn owner(&self, net: Option<Id>) -> u32 {
        net.and_then(|n| self.net_index.get(&n).copied())
            .unwrap_or(HARD)
    }

    /// The clearance between a track (or via) of a class and a copper item.
    fn clearance_to(
        &self,
        class: &Class,
        kind: &str,
        layer: CopperLayer,
        other: &Props<'_>,
    ) -> f64 {
        let me = Props {
            kind,
            net: "",
            netclass: &class.name,
            layer: Some(layer),
            width: (kind == "track").then_some(class.width),
            diameter: (kind == "via").then_some(class.via_diameter),
            ..Props::default()
        };
        self.router.rules.clearance(&me, other, &NoZones).value
    }

    /// The board's occupancy of one class on one layer.
    #[allow(clippy::too_many_lines, reason = "one pass over the board's objects")]
    fn rasterize_board(&self, class: usize, layer: usize) -> Occupancy {
        let cells = self.grid.cells();
        let mut occupancy = Occupancy {
            track: vec![FREE; cells],
            via: vec![FREE; cells],
            soft_track: vec![FREE; cells],
            soft_via: vec![FREE; cells],
            near: vec![FREE; cells],
            soft_near: vec![FREE; cells],
        };
        let c = &self.classes[class];
        let copper_layer = self.stack[layer];
        let Some(bit) = self.router.board.layer_bit(copper_layer) else {
            return occupancy;
        };
        let board = &self.router.board;
        let reach = self.router.rules.max_clearance();
        for item in &board.copper {
            if item.layers & bit == 0 || matches!(item.item, ItemRef::Zone { .. }) {
                continue;
            }
            let owner = self.owner(item.net);
            let props = item_props(board, self.router.net(item.net), item, Some(copper_layer));
            // No via in a pad without a hole, not even of its own net
            // (solder would run into it).
            let smd = match item.item {
                ItemRef::Pad { footprint, index } => board
                    .footprint(footprint)
                    .and_then(|fp| fp.pads.get(index))
                    .is_some_and(|pad| pad.drill.is_none()),
                _ => false,
            };
            let margin = 0.71 * self.grid.pitch;
            for (grid, radius, kind) in [
                (&mut occupancy.track, c.width / 2.0, "track"),
                (&mut occupancy.via, c.via_diameter / 2.0, "via"),
            ] {
                let limit = self.clearance_to(c, kind, copper_layer, &props);
                let Some((i0, j0, i1, j1)) = self
                    .grid
                    .range(item.bbox.grow(radius + limit.max(reach) + margin))
                else {
                    continue;
                };
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        let probe = Shape::disc(self.grid.center(i, j), radius);
                        let index = self.grid.index(i, j);
                        let Some(gap) = probe.gap(&item.shape, limit + margin) else {
                            continue;
                        };
                        if kind == "track" {
                            mark(&mut occupancy.near[index], owner);
                        }
                        if kind == "via" && smd && gap < 1.0 {
                            grid[index] = HARD;
                        } else if gap < limit - EPSILON {
                            mark(&mut grid[index], owner);
                        }
                    }
                }
            }
        }
        // Holes without copper keep tracks away; every hole keeps vias at
        // the hole-to-hole distance.
        let hole_gap = self.router.rules.constraints.min_hole_to_hole as f64;
        for hole in &board.holes {
            for (grid, radius, limit, all) in [
                (&mut occupancy.track, c.width / 2.0, reach, false),
                (&mut occupancy.via, c.via_drill / 2.0, hole_gap, true),
            ] {
                if !all && hole.plated {
                    continue;
                }
                let Some((i0, j0, i1, j1)) =
                    self.grid.range(hole.shape.bbox().grow(radius + limit))
                else {
                    continue;
                };
                for j in j0..=j1 {
                    for i in i0..=i1 {
                        let probe = Shape::disc(self.grid.center(i, j), radius);
                        if probe.gap(&hole.shape, limit - EPSILON).is_some() {
                            grid[self.grid.index(i, j)] = HARD;
                        }
                    }
                }
                if !all {
                    let margin = 0.71 * self.grid.pitch;
                    if let Some((i0, j0, i1, j1)) = self
                        .grid
                        .range(hole.shape.bbox().grow(radius + limit + margin))
                    {
                        for j in j0..=j1 {
                            for i in i0..=i1 {
                                let probe = Shape::disc(self.grid.center(i, j), radius);
                                if probe.gap(&hole.shape, limit + margin).is_some() {
                                    occupancy.near[self.grid.index(i, j)] = HARD;
                                }
                            }
                        }
                    }
                }
            }
        }
        // Keep-outs and the board edge.
        let edge = self.router.rules.constraints.min_copper_to_edge as f64;
        for j in 0..self.grid.ny {
            for i in 0..self.grid.nx {
                let at = self.grid.center(i, j);
                let index = self.grid.index(i, j);
                for (grid, radius, tracks) in [
                    (&mut occupancy.track, c.width / 2.0, true),
                    (&mut occupancy.via, c.via_diameter / 2.0, false),
                ] {
                    if grid[index] == HARD {
                        continue;
                    }
                    let probe = Shape::disc(at, radius);
                    if tracks {
                        let margin = 0.71 * self.grid.pitch;
                        let close = board.outline.edge_gap(&probe, edge + margin).is_some()
                            || board.keepouts.iter().any(|k| {
                                k.rules.tracks
                                    && k.layers & bit != 0
                                    && probe.gap(&k.shape, margin).is_some()
                            });
                        if close {
                            occupancy.near[index] = HARD;
                        }
                    }
                    let outside = !board.outline.contains(at)
                        || board.outline.edge_gap(&probe, edge - EPSILON).is_some();
                    let kept_out = board.keepouts.iter().any(|k| {
                        (if tracks { k.rules.tracks } else { k.rules.vias })
                            && k.layers & bit != 0
                            && probe.gap(&k.shape, 0.0).is_some()
                    });
                    if outside || kept_out {
                        grid[index] = HARD;
                    }
                }
            }
        }
        occupancy
    }

    /// Marks (or, rebuilding, re-marks) the copper of a routed connection in
    /// the soft grids of every class.
    fn mark_routed(&mut self, routed: &Routed) {
        let reach = self.router.rules.max_clearance();
        let count = routed.tracks.len() + routed.vias.len();
        for index in 0..count {
            let (shape, layer, _) = placed_shape(routed, index);
            let net = if index < routed.tracks.len() {
                routed.tracks[index].net
            } else {
                routed.vias[index - routed.tracks.len()].net
            };
            let owner = self.owner(net);
            let on: Vec<usize> = match layer {
                Some(l) => self
                    .stack
                    .iter()
                    .position(|s| *s == l)
                    .into_iter()
                    .collect(),
                None => (0..self.stack.len()).collect(),
            };
            // The hole of a via keeps other vias at the hole-to-hole
            // distance, whatever their net.
            if layer.is_none() {
                let via = &routed.vias[index - routed.tracks.len()];
                let hole = Shape::disc(V::of(via.at), via.drill as f64 / 2.0);
                let hole_gap = self.router.rules.constraints.min_hole_to_hole as f64;
                let grid = self.grid;
                for class in 0..self.classes.len() {
                    let radius = self.classes[class].via_drill / 2.0;
                    let Some((i0, j0, i1, j1)) = grid.range(hole.bbox().grow(radius + hole_gap))
                    else {
                        continue;
                    };
                    for occupancy in &mut self.occupancy[class] {
                        for j in j0..=j1 {
                            for i in i0..=i1 {
                                let probe = Shape::disc(grid.center(i, j), radius);
                                if probe.gap(&hole, hole_gap).is_some() {
                                    occupancy.soft_via[grid.index(i, j)] = HARD;
                                }
                            }
                        }
                    }
                }
            }
            let info = self.router.net(net);
            let props = Props {
                kind: if layer.is_some() { "track" } else { "via" },
                net: &info.name,
                netclass: &info.class,
                at: shape.anchor(),
                ..Props::default()
            };
            for class in 0..self.classes.len() {
                let c = self.classes[class].clone();
                for &l in &on {
                    let copper_layer = self.stack[l];
                    let limit_track = self.clearance_to(&c, "track", copper_layer, &props);
                    let limit_via = self.clearance_to(&c, "via", copper_layer, &props);
                    let grid = self.grid;
                    let margin = 0.71 * grid.pitch;
                    let occupancy = &mut self.occupancy[class][l];
                    for (track, radius, limit) in [
                        (true, c.width / 2.0, limit_track),
                        (false, c.via_diameter / 2.0, limit_via),
                    ] {
                        let Some((i0, j0, i1, j1)) =
                            grid.range(shape.bbox().grow(radius + limit.max(reach) + margin))
                        else {
                            continue;
                        };
                        for j in j0..=j1 {
                            for i in i0..=i1 {
                                let probe = Shape::disc(grid.center(i, j), radius);
                                let Some(gap) = probe.gap(&shape, limit + margin) else {
                                    continue;
                                };
                                let index = grid.index(i, j);
                                if track {
                                    mark(&mut occupancy.soft_near[index], owner);
                                }
                                if gap < limit - EPSILON {
                                    let cells = if track {
                                        &mut occupancy.soft_track
                                    } else {
                                        &mut occupancy.soft_via
                                    };
                                    mark(&mut cells[index], owner);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Clears the soft grids and marks every routed connection again.
    fn rebuild_soft(&mut self) {
        for class in &mut self.occupancy {
            for layer in class {
                layer.soft_track.fill(FREE);
                layer.soft_via.fill(FREE);
                layer.soft_near.fill(FREE);
            }
        }
        let routes: Vec<Routed> = self.routes.iter().flatten().cloned().collect();
        for routed in &routes {
            self.mark_routed(routed);
        }
    }

    fn place(&mut self, conn: usize, routed: Routed) {
        self.mark_routed(&routed);
        let count = routed.tracks.len() + routed.vias.len();
        for index in 0..count {
            let (shape, _, _) = placed_shape(&routed, index);
            self.placed.insert(PlacedEntry {
                conn,
                index,
                envelope: shape.bbox().aabb(),
            });
        }
        self.routes[conn] = Some(routed);
    }

    fn rip_up(&mut self, conn: usize) {
        let Some(routed) = self.routes[conn].take() else {
            return;
        };
        let count = routed.tracks.len() + routed.vias.len();
        for index in 0..count {
            let (shape, _, _) = placed_shape(&routed, index);
            self.placed.remove(&PlacedEntry {
                conn,
                index,
                envelope: shape.bbox().aabb(),
            });
        }
    }

    /// `true` if new copper of `net` (a track on `layer`, or a via on every
    /// layer) keeps the rules against the copper placed by this run.
    fn clear_of_placed(
        &self,
        net: Option<Id>,
        shape: &Shape,
        layer: Option<CopperLayer>,
        me: &Props<'_>,
    ) -> bool {
        let reach = self.router.rules.max_clearance();
        for entry in self
            .placed
            .locate_in_envelope_intersecting(shape.bbox().grow(reach).aabb())
        {
            let Some(routed) = &self.routes[entry.conn] else {
                continue;
            };
            let (other, other_layer, size) = placed_shape(routed, entry.index);
            let other_net = if entry.index < routed.tracks.len() {
                routed.tracks[entry.index].net
            } else {
                routed.vias[entry.index - routed.tracks.len()].net
            };
            if other_net.is_some() && other_net == net {
                continue;
            }
            if let (Some(a), Some(b)) = (layer, other_layer)
                && a != b
            {
                continue;
            }
            let info = self.router.net(other_net);
            let props = Props {
                kind: if other_layer.is_some() {
                    "track"
                } else {
                    "via"
                },
                net: &info.name,
                netclass: &info.class,
                layer: layer.or(other_layer),
                width: other_layer.is_some().then_some(size),
                diameter: other_layer.is_none().then_some(size),
                at: other.anchor(),
                ..Props::default()
            };
            let limit = self.router.rules.clearance(me, &props, &NoZones).value;
            if shape.gap(&other, limit - EPSILON).is_some() {
                return false;
            }
        }
        true
    }

    /// `true` if a track from `a` to `b` keeps every rule.
    fn segment_clear(&self, conn: &Connection, layer: CopperLayer, a: V, b: V) -> bool {
        self.segment_clear_of(conn, layer, a, b, true)
    }

    /// [`Self::segment_clear`], against the copper of this run only when
    /// `placed`.
    fn segment_clear_of(
        &self,
        conn: &Connection,
        layer: CopperLayer,
        a: V,
        b: V,
        placed: bool,
    ) -> bool {
        let width = self.classes[conn.class].width;
        let request = Request {
            layer,
            net: Some(conn.net),
            partner: None,
            bus: Vec::new(),
            width,
            start: a,
            target: b,
            diagonal_first: false,
            corners: self.options.corners,
            previous: None,
        };
        if !self.router.clear(&request, a, b) {
            return false;
        }
        if !placed {
            return true;
        }
        let info = self.router.net(Some(conn.net));
        let me = Props {
            kind: "track",
            net: &info.name,
            netclass: &info.class,
            layer: Some(layer),
            width: Some(width),
            at: a,
            ..Props::default()
        };
        self.clear_of_placed(
            Some(conn.net),
            &Shape::stadium(a, b, width / 2.0),
            Some(layer),
            &me,
        )
    }

    /// `true` if a via of the connection's class fits at `at`.
    fn via_clear(&self, conn: &Connection, at: V) -> bool {
        let c = &self.classes[conn.class];
        if !self
            .router
            .via_fits(Some(conn.net), at, c.via_diameter, None)
        {
            return false;
        }
        let hole_gap = self.router.rules.constraints.min_hole_to_hole as f64;
        let drill = Shape::disc(at, c.via_drill / 2.0);
        for index in self.router.board.holes_near(drill.bbox().grow(hole_gap)) {
            if drill
                .gap(&self.router.board.holes[index].shape, hole_gap)
                .is_some()
            {
                return false;
            }
        }
        for routed in self.routes.iter().flatten() {
            for via in &routed.vias {
                if V::of(via.at).dist(at) < f64::midpoint(c.via_drill, via.drill as f64) + hole_gap
                {
                    return false;
                }
            }
        }
        let info = self.router.net(Some(conn.net));
        let me = Props {
            kind: "via",
            net: &info.name,
            netclass: &info.class,
            diameter: Some(c.via_diameter),
            at,
            ..Props::default()
        };
        self.clear_of_placed(
            Some(conn.net),
            &Shape::disc(at, c.via_diameter / 2.0),
            None,
            &me,
        )
    }

    /// The direct two-segment path between both ends on a common layer.
    fn direct(&self, conn: &Connection) -> Option<Routed> {
        for &layer in conn
            .from_layers
            .iter()
            .filter(|l| conn.to_layers.contains(l))
        {
            for diagonal_first in [false, true] {
                let request = Request {
                    layer: self.stack[layer],
                    net: Some(conn.net),
                    partner: None,
                    bus: Vec::new(),
                    width: self.classes[conn.class].width,
                    start: conn.from,
                    target: conn.to,
                    diagonal_first,
                    corners: self.options.corners,
                    previous: None,
                };
                for points in Router::direct_paths(&request) {
                    let clear = points
                        .windows(2)
                        .all(|w| self.segment_clear(conn, self.stack[layer], w[0], w[1]));
                    if clear {
                        return Some(self.copper(conn, &[(layer, points)], &[]));
                    }
                }
            }
        }
        None
    }

    /// The tracks and vias of a path: runs of points per layer and vias.
    fn copper(&self, conn: &Connection, runs: &[(usize, Vec<V>)], vias: &[V]) -> Routed {
        let c = &self.classes[conn.class];
        let mut routed = Routed::default();
        for (layer, points) in runs {
            let points = trim_stubs(points, c.width / 2.0);
            for w in points.windows(2) {
                if w[0].dist(w[1]) < 1.0 {
                    continue;
                }
                routed.tracks.push(Track {
                    id: Id::random(),
                    layer: self.stack[*layer],
                    net: Some(conn.net),
                    width: c.width.round() as i64,
                    start: w[0].point(),
                    end: w[1].point(),
                    mid: None,
                    locked: false,
                });
            }
        }
        for at in vias {
            routed.vias.push(Via {
                id: Id::random(),
                at: at.point(),
                diameter: c.via_diameter.round() as i64,
                drill: c.via_drill.round() as i64,
                net: Some(conn.net),
                from: self.stack[0],
                to: self.stack[self.stack.len() - 1],
                micro: false,
                fill: None,
                locked: false,
            });
        }
        routed
    }

    /// `true` if a cell of a class on a layer is free for a net (soft: the
    /// copper of this run counts too).
    fn track_free(&self, class: usize, layer: usize, index: usize, net: u32, soft: bool) -> bool {
        let o = &self.occupancy[class][layer];
        free_for(o.track[index], net) && (!soft || free_for(o.soft_track[index], net))
    }

    fn via_free(&self, class: usize, index: usize, net: u32, soft: bool) -> bool {
        self.occupancy[class]
            .iter()
            .all(|o| free_for(o.via[index], net) && (!soft || free_for(o.soft_via[index], net)))
    }

    /// A* through the grids. `probe`: the copper of this run is passable at
    /// a cost; returns the nets it crosses too.
    #[allow(
        clippy::too_many_lines,
        clippy::many_single_char_names,
        clippy::cast_possible_wrap,
        reason = "the search reads best in one piece; grid indices are small"
    )]
    fn search(&self, conn: &Connection, probe: bool) -> Option<Found> {
        let grid = self.grid;
        let (start, goal) = (grid.cell_of(conn.from)?, grid.cell_of(conn.to)?);
        let start_index = grid.index(start.0, start.1);
        let goal_index = grid.index(goal.0, goal.1);
        let net = conn.net_index;
        let class = conn.class;
        let max_turn: u8 = match self.options.corners {
            Corners::Deg45 => 1,
            Corners::Deg90 => 2,
        };
        let margin = (conn.from.dist(conn.to) / 2.0).max(5e6);
        let window = grid.range(BBox::of(conn.from).with(conn.to).grow(margin))?;
        let layer_count = self.stack.len() as u64;
        let key = |index: usize, layer: usize, dir: u8| -> u64 {
            ((index as u64 * layer_count) + layer as u64) * 9 + u64::from(dir)
        };
        let unkey = |k: u64| -> (usize, usize, u8) {
            let dir = (k % 9) as u8;
            let rest = k / 9;
            (
                (rest / layer_count) as usize,
                (rest % layer_count) as usize,
                dir,
            )
        };
        let heuristic = |index: usize, layer: usize| -> u64 {
            let (i, j) = grid.ij(index);
            let dx = i.abs_diff(goal.0) as u64;
            let dy = j.abs_diff(goal.1) as u64;
            let (lo, hi) = (dx.min(dy), dx.max(dy));
            let via = if conn.to_layers.contains(&layer) {
                0
            } else {
                VIA_COST
            };
            lo * 1414 + (hi - lo) * 1000 + via
        };
        let mut best: HashMap<u64, (u64, u64)> = HashMap::new();
        let mut heap = BinaryHeap::new();
        for &layer in &conn.from_layers {
            let k = key(start_index, layer, NO_DIR);
            best.insert(k, (0, u64::MAX));
            heap.push(Reverse((heuristic(start_index, layer), 0_u64, k)));
        }
        let mut found = None;
        let mut expansions = 0;
        // Exact checks of steps near copper, by (cell, layer, direction).
        let mut exact: HashMap<(usize, usize, u8), bool> = HashMap::new();
        let near = |index: usize, layer: usize| {
            let o = &self.occupancy[class][layer];
            !free_for(o.near[index], net) || (!probe && !free_for(o.soft_near[index], net))
        };
        while let Some(Reverse((_, cost, k))) = heap.pop() {
            if best.get(&k).is_some_and(|(b, _)| *b < cost) {
                continue;
            }
            let (index, layer, dir) = unkey(k);
            if index == goal_index && conn.to_layers.contains(&layer) {
                found = Some(k);
                break;
            }
            expansions += 1;
            if expansions > MAX_EXPANSIONS {
                break;
            }
            let (i, j) = grid.ij(index);
            let mut push =
                |next_key: u64, step: u64, heap: &mut BinaryHeap<Reverse<(u64, u64, u64)>>| {
                    let total = cost + step;
                    if best.get(&next_key).is_none_or(|(b, _)| total < *b) {
                        best.insert(next_key, (total, k));
                        let (ni, nl, _) = unkey(next_key);
                        heap.push(Reverse((total + heuristic(ni, nl), total, next_key)));
                    }
                };
            // Same layer, eight directions.
            let horizontal = layer % 2 == 0;
            for (d, (dx, dy)) in DIRS.iter().enumerate() {
                let d = d as u8;
                let bend = if dir == NO_DIR { 0 } else { turn(dir, d) };
                if bend > max_turn {
                    continue;
                }
                let (ni, nj) = (i as i64 + i64::from(*dx), j as i64 + i64::from(*dy));
                if ni < window.0 as i64
                    || nj < window.1 as i64
                    || ni > window.2 as i64
                    || nj > window.3 as i64
                {
                    continue;
                }
                let (ni, nj) = (ni as usize, nj as usize);
                let neighbour = grid.index(ni, nj);
                let target = neighbour == goal_index && conn.to_layers.contains(&layer);
                let mut extra = 0;
                if !target && !self.track_free(class, layer, neighbour, net, !probe) {
                    continue;
                }
                if probe && !target {
                    let soft = self.occupancy[class][layer].soft_track[neighbour];
                    if !free_for(soft, net) {
                        extra += CROSSING;
                    }
                }
                // A diagonal step passes between two cells: one of them
                // must be free.
                if *dx != 0 && *dy != 0 {
                    let a = grid.index(ni, j);
                    let b = grid.index(i, nj);
                    if !self.track_free(class, layer, a, net, !probe)
                        && !self.track_free(class, layer, b, net, !probe)
                    {
                        continue;
                    }
                }
                // Close to copper the step itself must keep the rules (a
                // cell centre may be clear while the way between two is
                // not).
                if !target && (near(index, layer) || near(neighbour, layer)) {
                    let ok = *exact.entry((index, layer, d)).or_insert_with(|| {
                        self.segment_clear_of(
                            conn,
                            self.stack[layer],
                            grid.center(i, j),
                            grid.center(ni, nj),
                            !probe,
                        )
                    });
                    if !ok {
                        continue;
                    }
                }
                let base = match (*dx != 0, *dy != 0) {
                    (true, true) => 1_500,
                    (true, false) => {
                        if horizontal {
                            1_000
                        } else {
                            1_600
                        }
                    }
                    _ => {
                        if horizontal {
                            1_600
                        } else {
                            1_000
                        }
                    }
                };
                push(
                    key(neighbour, layer, d),
                    base + BEND_COST * u64::from(bend) + extra,
                    &mut heap,
                );
            }
            // A via to another layer.
            if self.options.vias && self.via_free(class, index, net, !probe) {
                for &other in &self.layers {
                    if other != layer {
                        push(key(index, other, NO_DIR), VIA_COST, &mut heap);
                    }
                }
            }
        }
        let mut k = found?;
        let mut cells = Vec::new();
        let mut crossed = BTreeSet::new();
        let reach = self.classes[class].width / 2.0 + self.router.rules.max_clearance();
        loop {
            let (index, layer, _) = unkey(k);
            cells.push((index, layer));
            // The connections whose copper the probe path crosses.
            if probe && !free_for(self.occupancy[class][layer].soft_track[index], net) {
                let (i, j) = grid.ij(index);
                let area = BBox::of(grid.center(i, j)).grow(reach).aabb();
                for entry in self.placed.locate_in_envelope_intersecting(area) {
                    if self.connections[entry.conn].net_index != net {
                        crossed.insert(entry.conn);
                    }
                }
            }
            let parent = best.get(&k).map_or(u64::MAX, |(_, p)| *p);
            if parent == u64::MAX {
                break;
            }
            k = parent;
        }
        cells.reverse();
        Some((cells, crossed))
    }

    fn max_turn(&self) -> u8 {
        match self.options.corners {
            Corners::Deg45 => 1,
            Corners::Deg90 => 2,
        }
    }

    /// Joins grid steps of one layer into long octilinear segments that
    /// keep every rule (also bends towards the step after, and from
    /// `previous`, the direction into the first point).
    fn straighten(
        &self,
        conn: &Connection,
        layer: CopperLayer,
        path: &[V],
        previous: Option<u8>,
    ) -> Option<Vec<V>> {
        let max_turn = self.max_turn();
        let mut out = vec![path[0]];
        let mut last = previous;
        let mut i = 0;
        while i + 1 < path.len() {
            let far = (i + 400).min(path.len() - 1);
            let mut chosen = None;
            for k in (i + 1..=far).rev() {
                let Some(dir) = dir_index(path[k].sub(path[i])) else {
                    continue;
                };
                if last.is_some_and(|l| turn(l, dir) > max_turn) {
                    continue;
                }
                if k + 1 < path.len()
                    && let Some(next) = dir_index(path[k + 1].sub(path[k]))
                    && turn(dir, next) > max_turn
                {
                    continue;
                }
                if !self.segment_clear(conn, layer, path[i], path[k]) {
                    continue;
                }
                chosen = Some((k, dir));
                break;
            }
            let (k, dir) = chosen?;
            out.push(path[k]);
            last = Some(dir);
            i = k;
        }
        Some(out)
    }

    /// Clear two-segment ways from `end` (a pad centre) to the first cells
    /// of a run, nearest cell first: the way (from `end` to the cell) and
    /// the cell's index. Each way bends only as the corner mode allows, also
    /// into the run's next step.
    fn joins(
        &self,
        conn: &Connection,
        layer: CopperLayer,
        cells: &[V],
        end: V,
    ) -> Vec<(Vec<V>, usize)> {
        let mut out = Vec::new();
        for k in 0..cells.len().min(24) {
            if cells[k].dist(end) < 1.0 {
                out.push((vec![end], k));
                break;
            }
            for diagonal_first in [false, true] {
                let request = Request {
                    layer,
                    net: Some(conn.net),
                    partner: None,
                    bus: Vec::new(),
                    width: self.classes[conn.class].width,
                    start: end,
                    target: cells[k],
                    diagonal_first,
                    corners: self.options.corners,
                    previous: None,
                };
                for way in Router::direct_paths(&request) {
                    let mut line = way.clone();
                    if let Some(next) = cells.get(k + 1) {
                        line.push(*next);
                    }
                    if !bends_ok(&line, None, self.options.corners) {
                        continue;
                    }
                    if way
                        .windows(2)
                        .all(|w| self.segment_clear(conn, layer, w[0], w[1]))
                        && !out.iter().any(|(_, at)| *at == k)
                    {
                        out.push((way, k));
                    }
                }
            }
            if out.len() >= 4 {
                break;
            }
        }
        out
    }

    /// The points of one run of cells on a layer: straightened, joined to
    /// the pad centre `from` at its start and `to` at its end (when they
    /// are given).
    fn run_points(
        &self,
        conn: &Connection,
        layer: CopperLayer,
        cells: &[V],
        from: Option<V>,
        to: Option<V>,
    ) -> Option<Vec<V>> {
        let heads = match from {
            Some(a) => self.joins(conn, layer, cells, a),
            None => vec![(vec![cells[0]], 0)],
        };
        let reversed: Vec<V> = cells.iter().rev().copied().collect();
        let tails: Vec<(Vec<V>, usize)> = match to {
            Some(b) => self
                .joins(conn, layer, &reversed, b)
                .into_iter()
                .map(|(mut way, k)| {
                    way.reverse();
                    (way, cells.len() - 1 - k)
                })
                .collect(),
            None => vec![(vec![cells[cells.len() - 1]], cells.len() - 1)],
        };
        let dir_of = |points: &[V]| -> Option<u8> {
            points
                .windows(2)
                .rev()
                .find(|w| w[0].dist(w[1]) >= 1.0)
                .and_then(|w| dir_index(w[1].sub(w[0])))
        };
        for (head, first) in &heads {
            for (tail, last) in &tails {
                if last < first {
                    continue;
                }
                let Some(middle) =
                    self.straighten(conn, layer, &cells[*first..=*last], dir_of(head))
                else {
                    continue;
                };
                let mut points = head.clone();
                points.extend(middle.iter().skip(1));
                points.extend(tail.iter().skip(1));
                let points = crate::pairs::dedupe(points);
                if bends_ok(&points, None, self.options.corners) {
                    return Some(points);
                }
            }
        }
        None
    }

    /// Turns a path of cells into tracks and vias that keep every rule.
    fn geometry(&self, conn: &Connection, cells: &[(usize, usize)]) -> Option<Routed> {
        let mut runs: Vec<(usize, Vec<V>)> = Vec::new();
        let mut vias = Vec::new();
        // The cells at both ends lie in the pads; those that are not free
        // themselves (close to other copper) are left to the joins. A run
        // that ends in a via keeps the via's cell.
        let free = |&(index, layer): &(usize, usize)| {
            self.track_free(conn.class, layer, index, conn.net_index, true)
        };
        let head_run = cells.iter().take_while(|c| c.1 == cells[0].1).count();
        let tail_run = cells
            .iter()
            .rev()
            .take_while(|c| c.1 == cells[cells.len() - 1].1)
            .count();
        let start = cells[..head_run]
            .iter()
            .position(free)
            .unwrap_or(head_run.saturating_sub(1));
        let end = cells.len()
            - 1
            - cells[cells.len() - tail_run..]
                .iter()
                .rev()
                .position(free)
                .unwrap_or(tail_run.saturating_sub(1));
        let cells: &[(usize, usize)] = if start <= end {
            &cells[start..=end]
        } else {
            cells
        };
        for &(index, layer) in cells {
            let (i, j) = self.grid.ij(index);
            let at = self.grid.center(i, j);
            match runs.last_mut() {
                Some((l, points)) if *l == layer => points.push(at),
                Some(_) => {
                    vias.push(at);
                    runs.push((layer, vec![at]));
                }
                None => runs.push((layer, vec![at])),
            }
        }
        let count = runs.len();
        let mut out = Vec::with_capacity(count);
        for (n, (layer, cells)) in runs.into_iter().enumerate() {
            let from = (n == 0).then_some(conn.from);
            let to = (n + 1 == count).then_some(conn.to);
            let points = self.run_points(conn, self.stack[layer], &cells, from, to)?;
            out.push((layer, points));
        }
        if !vias.iter().all(|at| self.via_clear(conn, *at)) {
            return None;
        }
        Some(self.copper(conn, &out, &vias))
    }

    /// Routes one connection (direct, then through the grids).
    fn route_one(&self, conn: &Connection) -> Option<Routed> {
        if conn.from_layers.is_empty() || conn.to_layers.is_empty() {
            return None;
        }
        if let Some(direct) = self.direct(conn) {
            return Some(direct);
        }
        let (cells, _) = self.search(conn, false)?;
        self.geometry(conn, &cells)
    }

    fn routed_count(&self) -> usize {
        self.routes.iter().filter(|r| r.is_some()).count()
    }
}

/// Leaves out a first or last segment shorter than `reach` (half the track
/// width): the round end of the next segment still covers the pad or via
/// centre the short one ran to, so the track stays connected without a
/// stub of a few micrometres.
fn trim_stubs(points: &[V], reach: f64) -> Vec<V> {
    let mut out: Vec<V> = points.to_vec();
    if out.len() > 2 && out[0].dist(out[1]) < reach {
        out.remove(0);
    }
    let n = out.len();
    if n > 2 && out[n - 2].dist(out[n - 1]) < reach {
        out.pop();
    }
    out
}

/// Routes the unrouted connections of a board (see the module docs).
#[must_use]
#[allow(clippy::too_many_lines, reason = "the passes read best in one piece")]
pub fn autoroute(
    pcb: &Pcb,
    rules: Option<&Rules>,
    options: &Options,
    observer: &dyn Observer,
) -> Outcome {
    // The board to route on: without the unlocked routing of the nets when
    // they are routed from scratch.
    let mut work = pcb.clone();
    let mut removed = Vec::new();
    let wanted =
        |net: Option<Id>| net.is_some_and(|n| options.nets.as_ref().is_none_or(|w| w.contains(&n)));
    if options.ripup {
        for track in &pcb.tracks {
            if !track.locked && wanted(track.net) {
                removed.push(track.id);
                work.tracks.remove(track.id);
            }
        }
        for via in &pcb.vias {
            // Free vias (stitching) stay.
            let used = pcb
                .tracks
                .iter()
                .any(|t| t.net == via.net && (t.start == via.at || t.end == via.at));
            if !via.locked && wanted(via.net) && used {
                removed.push(via.id);
                work.vias.remove(via.id);
            }
        }
    }
    let board = Board::new(&work);
    let mut airwires = connectivity::analyze(&board).airwires;
    drop(board);
    airwires.retain(|w| wanted(Some(w.net)));
    // Short connections first.
    airwires.sort_by(|a, b| {
        let length = |w: &Airwire| (w.from[0] - w.to[0]).abs() + (w.from[1] - w.to[1]).abs();
        length(a).total_cmp(&length(b))
    });
    let mut router = Autorouter::new(&work, rules, options, &airwires);
    let total = router.connections.len();
    let passes = options.passes + 1;
    let mut outcome = Outcome {
        removed,
        total,
        grid: router.grid.pitch,
        ..Outcome::default()
    };
    let mut order: Vec<usize> = (0..total).collect();
    let mut best: (usize, Vec<Option<Routed>>) = (0, vec![None; total]);
    let mut stale = 0;
    'passes: for pass in 1..=passes {
        outcome.passes = pass;
        for &conn in &order {
            if router.routes[conn].is_some() {
                continue;
            }
            let connection = router.connections[conn].clone();
            if let Some(routed) = router.route_one(&connection) {
                router.place(conn, routed);
            }
            let progress = Progress {
                pass,
                passes,
                routed: router.routed_count(),
                total,
            };
            if !observer.progress(progress) {
                outcome.cancelled = true;
                break 'passes;
            }
        }
        let count = router.routed_count();
        if count > best.0 {
            best = (count, router.routes.clone());
            stale = 0;
        } else {
            stale += 1;
        }
        // Two passes without a better result: more will not help.
        if stale >= 2 {
            break;
        }
        let failed: Vec<usize> = (0..total).filter(|c| router.routes[*c].is_none()).collect();
        if failed.is_empty() || pass == passes {
            break;
        }
        // Rip up what is in the way of the failed connections.
        let mut victims: BTreeSet<usize> = BTreeSet::new();
        for &conn in &failed {
            let connection = router.connections[conn].clone();
            let Some((_, crossed)) = router.search(&connection, true) else {
                continue;
            };
            victims.extend(crossed.into_iter().filter(|c| router.routes[*c].is_some()));
        }
        if victims.is_empty() {
            break;
        }
        for &victim in &victims {
            router.rip_up(victim);
        }
        router.rebuild_soft();
        order = failed.into_iter().chain(victims).collect();
    }
    // Keep the best pass.
    if router.routed_count() < best.0 {
        router.routes = best.1;
    }
    let mut net_names: BTreeMap<Id, String> = BTreeMap::new();
    for net in &pcb.nets {
        net_names.insert(net.id, net.name.clone());
    }
    for (conn, routed) in router.routes.iter().enumerate() {
        if let Some(r) = routed {
            outcome.routed += 1;
            let name = net_names
                .get(&router.connections[conn].net)
                .cloned()
                .unwrap_or_default();
            *outcome.per_net.entry(name).or_default() += 1;
            outcome.tracks.extend(r.tracks.iter().cloned());
            outcome.vias.extend(r.vias.iter().cloned());
        } else {
            let c = &router.connections[conn];
            outcome.failed.push(Failed {
                net: net_names.get(&c.net).cloned().unwrap_or_default(),
                from: c.from.pair(),
                to: c.to.pair(),
            });
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectivity::tests::{board_with, pad};
    use ew_model::layer::Layer;
    use ew_model::pcb::{BoardShape, Net};
    use ew_model::shape::Geometry;
    use ew_model::units::{Point, Size, um};

    fn never_stop(_: Progress) -> bool {
        true
    }

    /// Two GND pads left and right of a wall of VCC pads on the top layer
    /// across the whole board: the only way is through the bottom layer.
    fn walled() -> (Pcb, Id) {
        let (gnd, vcc) = (Id::random(), Id::random());
        let mut pcb = board_with(Vec::new());
        for (id, name) in [(gnd, "GND"), (vcc, "VCC")] {
            pcb.nets.insert(Net {
                id,
                name: name.into(),
                class: String::new(),
            });
        }
        let fp = pcb.footprints.iter().next().unwrap().id;
        let mut fp_obj = pcb.footprints.get(fp).unwrap().clone();
        fp_obj.pads = vec![
            pad("1", Point::mm(0, 0), Some(gnd)),
            pad("2", Point::mm(20, 0), Some(gnd)),
        ];
        for y in -5..=5 {
            let mut wall = pad("W", Point::mm(10, y), Some(vcc));
            wall.size = Size::new(um(1_000), um(1_100));
            fp_obj.pads.push(wall);
        }
        pcb.footprints.insert(fp_obj);
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::mm(-5, -6),
                end: Point::mm(25, 6),
            },
            width: um(100),
            filled: false,
        });
        (pcb, gnd)
    }

    fn apply(pcb: &Pcb, outcome: &Outcome) -> Pcb {
        let mut done = pcb.clone();
        for id in &outcome.removed {
            done.tracks.remove(*id);
            done.vias.remove(*id);
        }
        for t in &outcome.tracks {
            done.tracks.insert(t.clone());
        }
        for v in &outcome.vias {
            done.vias.insert(v.clone());
        }
        done
    }

    fn problems(pcb: &Pcb) -> Vec<String> {
        let report = crate::drc::check(pcb, None, &crate::drc::Options::default());
        report
            .findings
            .iter()
            .filter(|f| {
                [
                    "clearance",
                    "short",
                    "unrouted",
                    "hole-to-hole",
                    "copper-to-edge",
                ]
                .contains(&f.code.as_str())
            })
            .map(|f| format!("{} {}", f.code, f.message))
            .collect()
    }

    #[test]
    fn a_wall_is_passed_on_the_other_layer() {
        let (pcb, _) = walled();
        let outcome = autoroute(&pcb, None, &Options::default(), &never_stop);
        assert_eq!((outcome.routed, outcome.total), (1, 1), "{outcome:?}");
        assert_eq!(outcome.vias.len(), 2, "{outcome:?}");
        assert!(
            outcome
                .tracks
                .iter()
                .any(|t| t.layer == CopperLayer::Bottom)
        );
        // Every bend is 45°.
        for layer in [CopperLayer::Top, CopperLayer::Bottom] {
            let tracks: Vec<&Track> = outcome.tracks.iter().filter(|t| t.layer == layer).collect();
            for t in &tracks {
                let d = V::of(t.end).sub(V::of(t.start));
                assert!(dir_index(d).is_some(), "{t:?}");
            }
        }
        assert_eq!(problems(&apply(&pcb, &outcome)), Vec::<String>::new());
        // Without vias there is no way.
        let flat = autoroute(
            &pcb,
            None,
            &Options {
                vias: false,
                ..Options::default()
            },
            &never_stop,
        );
        assert_eq!(flat.routed, 0);
        assert_eq!(flat.failed.len(), 1);
        assert_eq!(flat.failed[0].net, "GND");
    }

    #[test]
    fn goes_around_an_obstacle_on_one_layer() {
        let (mut pcb, _) = walled();
        // A taller board: room above and below the wall.
        for shape in pcb.shapes.iter().map(|s| s.id).collect::<Vec<_>>() {
            pcb.shapes.remove(shape);
        }
        pcb.shapes.insert(BoardShape {
            id: Id::random(),
            layer: Layer::Outline,
            geometry: Geometry::Rect {
                start: Point::mm(-5, -15),
                end: Point::mm(25, 15),
            },
            width: um(100),
            filled: false,
        });
        let pcb_ref = &pcb;
        let board = Board::new(pcb_ref);
        let airwires = connectivity::analyze(&board).airwires;
        drop(board);
        let options = Options {
            vias: false,
            ..Options::default()
        };
        let router = Autorouter::new(pcb_ref, None, &options, &airwires);
        let conn = router.connections[0].clone();
        let (cells, _) = router.search(&conn, false).expect("a way around");
        assert!(router.geometry(&conn, &cells).is_some());
        let outcome = autoroute(pcb_ref, None, &options, &never_stop);
        assert_eq!(outcome.routed, 1, "{outcome:?}");
        assert_eq!(problems(&apply(pcb_ref, &outcome)), Vec::<String>::new());
    }

    #[test]
    fn short_end_segments_are_left_out() {
        let v = |x: f64, y: f64| V::new(x, y);
        let points = [
            v(0.0, 0.0),
            v(30_000.0, 0.0),
            v(2_000_000.0, 0.0),
            v(2_000_000.0, 20_000.0),
        ];
        let trimmed = trim_stubs(&points, 100_000.0);
        assert_eq!(trimmed, vec![v(30_000.0, 0.0), v(2_000_000.0, 0.0)]);
        // One segment stays, however short.
        let single = [v(0.0, 0.0), v(10_000.0, 0.0)];
        assert_eq!(trim_stubs(&single, 100_000.0).len(), 2);
    }

    #[test]
    fn a_run_can_be_stopped() {
        let (pcb, _) = walled();
        let outcome = autoroute(&pcb, None, &Options::default(), &|_: Progress| false);
        assert!(outcome.cancelled);
    }
}
