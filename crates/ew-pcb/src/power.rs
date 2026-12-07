//! Power distribution analysis (DC voltage drop, "IR drop") of a supply
//! net: how far the voltage falls from the source to each part, and how much
//! current the tracks, vias and copper areas carry.
//!
//! The copper of the net becomes a network of resistors:
//!
//! - every track (straight or arc) is one resistor, `ρ·length / (width ·
//!   thickness)`; tracks that end on the middle of another track split it;
//! - every pad and via is one node per copper layer; the plated barrel of a
//!   via or through-hole pad joins its layers (`ρ·height / (π·(drill −
//!   plating)·plating)` between neighbouring layers);
//! - the filled areas of zones are cut into square cells: neighbouring
//!   cells are joined by the sheet resistance of the copper (`ρ / thickness`
//!   per square), cells under pads, vias and track ends join those.
//!
//! The source pad keeps its voltage and the loads draw their currents; the
//! drops follow from Kirchhoff's current law, solved with preconditioned
//! conjugate gradients. Copper resistivity follows the temperature
//! (`1.724e-8 Ω·m` at 20 °C, `+0.393 %/K`).

use std::collections::HashMap;

use ew_model::id::Id;
use ew_model::layer::CopperLayer;
use ew_model::pcb::{PadKind, PadRef, Pcb, PowerNet, StackupLayer};
use serde::Serialize;

use crate::current;
use crate::geom::{BBox, Shape, V, arc_through};
use crate::items::{Board, ItemRef};

/// Resistivity of annealed copper at 20 °C (Ω·m).
const RHO_20: f64 = 1.724e-8;
/// Temperature coefficient of copper (1/K).
const ALPHA: f64 = 0.003_93;
/// The most cells of zone copper (all layers); larger pours get coarser
/// cells.
const MAX_CELLS: f64 = 30_000.0;
/// Finest and coarsest automatic cells (nm).
const MIN_CELL: f64 = 100_000.0;
const MAX_CELL: f64 = 1_000_000.0;

/// How the analysis runs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Copper temperature (°C).
    pub temperature: f64,
    /// Copper plating of via and hole walls (nm).
    pub plating: f64,
    /// Cell size of zone copper (nm); `None` chooses from the size of the
    /// pours.
    pub cell: Option<f64>,
    /// Temperature rise (K) for the current limits (IPC-2152).
    pub rise: f64,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            temperature: 25.0,
            plating: 25_000.0,
            cell: None,
            rise: 10.0,
        }
    }
}

/// Why the analysis cannot run.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PowerError {
    /// No net of that name.
    #[error("the board has no net \"{0}\"")]
    NoNet(String),
    /// The source pad is missing or not on the net.
    #[error("{0}.{1} is not a pad of the net")]
    NoSource(String, String),
}

/// The result at a load pad.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadResult {
    /// The pad.
    #[serde(flatten)]
    pub pad: PadRef,
    /// The current it draws (A).
    pub current: f64,
    /// Its voltage (V): the source voltage less the drop on a positive
    /// supply, plus the drop on ground and negative supplies (the current
    /// flows back to the source). `None` if no copper of the net joins it
    /// to the source.
    pub voltage: Option<f64>,
    /// The drop from the source (V).
    pub drop: Option<f64>,
}

/// The current through a track.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackResult {
    /// The track.
    pub id: Id,
    /// Its layer.
    pub layer: CopperLayer,
    /// Width (nm).
    pub width: f64,
    /// The current (A; the largest of its pieces).
    pub current: f64,
    /// The current it may carry at the temperature rise (A, IPC-2152).
    pub limit: f64,
    /// The midpoint.
    pub at: [f64; 2],
}

/// The current through a via or plated hole.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ViaResult {
    /// The via (or the footprint of a pad).
    pub id: Id,
    /// The pad, for a through-hole pad.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad: Option<PadRef>,
    /// The current through its barrel (A; the largest between two layers).
    pub current: f64,
    /// The current the barrel may carry at the temperature rise (A).
    pub limit: f64,
    /// The centre.
    pub at: [f64; 2],
}

/// The densest current in the zone copper of a layer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ZoneSpot {
    /// The layer.
    pub layer: CopperLayer,
    /// Where.
    pub at: [f64; 2],
    /// Current per width (A/mm).
    pub density: f64,
    /// What 1 mm of a track of this copper may carry (A).
    pub limit: f64,
}

/// The copper of the net on one layer with the drop everywhere, for a
/// picture.
#[derive(Debug, Clone, Default)]
pub struct LayerMap {
    /// The layer.
    pub layer: Option<CopperLayer>,
    /// Zone cells: lower-left corner of cell (0, 0) (nm), cell size, columns
    /// and rows, and the drop of each cell row by row from the bottom
    /// (`NaN`: no copper).
    pub origin: [f64; 2],
    /// Cell size (nm).
    pub cell: f64,
    /// Columns.
    pub columns: usize,
    /// Rows.
    pub rows: usize,
    /// Drops (V).
    pub cells: Vec<f32>,
    /// Track pieces: start, end, width (nm) and the drops at both ends.
    pub tracks: Vec<(V, V, f64, f64, f64)>,
    /// Pads and vias: the shape and the drop.
    pub pads: Vec<(Shape, f64)>,
}

/// The result of the analysis.
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// The loads.
    pub loads: Vec<LoadResult>,
    /// Current from the source (A).
    pub current: f64,
    /// The largest drop (V).
    pub max_drop: f64,
    /// Power lost in the copper (W).
    pub loss: f64,
    /// Tracks, the most loaded (current over limit) first.
    pub tracks: Vec<TrackResult>,
    /// Vias and through-hole pads, the most loaded first.
    pub vias: Vec<ViaResult>,
    /// The densest zone current per layer.
    pub spots: Vec<ZoneSpot>,
    /// Pictures of the layers with copper of the net.
    pub layers: Vec<LayerMap>,
    /// Load pads that are not on the net.
    pub missing: Vec<PadRef>,
    /// Cell size used for zones (nm).
    pub cell: f64,
    /// Number of nodes of the network.
    pub nodes: usize,
    /// Solver iterations.
    pub iterations: usize,
    /// The solver reached its accuracy.
    pub converged: bool,
}

/// Resistivity of copper at a temperature (Ω·m).
#[must_use]
pub fn resistivity(temperature: f64) -> f64 {
    RHO_20 * (1.0 + ALPHA * (temperature - 20.0))
}

/// The network under construction.
#[derive(Default)]
struct Network {
    /// Layer index of each node (for pictures; `usize::MAX`: none).
    layer: Vec<usize>,
    edges: Vec<(usize, usize, f64)>,
}

impl Network {
    fn node(&mut self, layer: usize) -> usize {
        self.layer.push(layer);
        self.layer.len() - 1
    }

    /// Joins two nodes; `usize::MAX` (a cell without copper) is no node.
    fn join(&mut self, a: usize, b: usize, conductance: f64) {
        if a != b
            && a != usize::MAX
            && b != usize::MAX
            && conductance.is_finite()
            && conductance > 0.0
        {
            self.edges.push((a, b, conductance));
        }
    }
}

/// One layer of zone cells.
struct Cells {
    origin: V,
    cell: f64,
    columns: usize,
    rows: usize,
    /// Node of each cell (`usize::MAX`: no copper).
    node: Vec<usize>,
}

impl Cells {
    fn center(&self, column: usize, row: usize) -> V {
        V::new(
            self.origin.x + (column as f64 + 0.5) * self.cell,
            self.origin.y + (row as f64 + 0.5) * self.cell,
        )
    }

    /// Cells whose centres lie in a box.
    fn range(&self, b: BBox) -> Option<(usize, usize, usize, usize)> {
        let c0 = ((b.min.x - self.origin.x) / self.cell - 0.5)
            .ceil()
            .max(0.0);
        let r0 = ((b.min.y - self.origin.y) / self.cell - 0.5)
            .ceil()
            .max(0.0);
        let c1 = ((b.max.x - self.origin.x) / self.cell - 0.5).floor();
        let r1 = ((b.max.y - self.origin.y) / self.cell - 0.5).floor();
        if c1 < c0 || r1 < r0 || c1 < 0.0 || r1 < 0.0 {
            return None;
        }
        let c1 = (c1 as usize).min(self.columns.checked_sub(1)?);
        let r1 = (r1 as usize).min(self.rows.checked_sub(1)?);
        let (c0, r0) = (c0 as usize, r0 as usize);
        (c0 <= c1 && r0 <= r1).then_some((c0, r0, c1, r1))
    }

    /// The copper cells whose centres lie in a shape.
    fn inside(&self, shape: &Shape) -> Vec<usize> {
        let mut out = Vec::new();
        if let Some((c0, r0, c1, r1)) = self.range(shape.bbox()) {
            for row in r0..=r1 {
                for column in c0..=c1 {
                    let index = row * self.columns + column;
                    if self.node[index] != usize::MAX && shape.contains(self.center(column, row)) {
                        out.push(index);
                    }
                }
            }
        }
        out
    }

    /// The copper cell at a point.
    fn at(&self, p: V) -> Option<usize> {
        let column = ((p.x - self.origin.x) / self.cell).floor();
        let row = ((p.y - self.origin.y) / self.cell).floor();
        if column < 0.0 || row < 0.0 {
            return None;
        }
        let (column, row) = (column as usize, row as usize);
        if column >= self.columns || row >= self.rows {
            return None;
        }
        let index = row * self.columns + column;
        (self.node[index] != usize::MAX).then_some(index)
    }
}

/// Fills the cells whose centres lie in the rings (even-odd: the holes of
/// a filled area cut it, whichever way they run).
#[allow(
    clippy::many_single_char_names,
    reason = "points and their coordinates"
)]
fn fill(set: &mut [bool], cells: &Cells, rings: &[Vec<V>]) {
    let mut lo = V::new(f64::MAX, f64::MAX);
    let mut hi = V::new(f64::MIN, f64::MIN);
    for p in rings.iter().flatten() {
        lo = V::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = V::new(hi.x.max(p.x), hi.y.max(p.y));
    }
    let Some((_, r0, _, r1)) = cells.range(BBox { min: lo, max: hi }) else {
        return;
    };
    let mut crossings: Vec<f64> = Vec::new();
    for row in r0..=r1 {
        let y = cells.center(0, row).y;
        crossings.clear();
        for ring in rings {
            let n = ring.len();
            for i in 0..n {
                let (a, b) = (ring[i], ring[(i + 1) % n]);
                if (a.y <= y) != (b.y <= y) {
                    let t = (y - a.y) / (b.y - a.y);
                    crossings.push(a.x + t * (b.x - a.x));
                }
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.chunks_exact(2) {
            let pair = [pair[0], pair[1]];
            let from = ((pair[0] - cells.origin.x) / cells.cell - 0.5)
                .ceil()
                .max(0.0);
            let to = ((pair[1] - cells.origin.x) / cells.cell - 0.5).floor();
            if to < from {
                continue;
            }
            let to = (to as usize).min(cells.columns - 1);
            for column in from as usize..=to {
                set[row * cells.columns + column] = true;
            }
        }
    }
}

/// A copper layer of the stack-up: its index, height of its middle (nm)
/// and thickness (nm).
#[derive(Clone, Copy)]
struct Level {
    z: f64,
    thickness: f64,
}

fn levels(pcb: &Pcb) -> Vec<(CopperLayer, Level)> {
    let mut z = 0.0;
    let mut out = Vec::new();
    for layer in &pcb.stackup.layers {
        let t = layer.thickness() as f64;
        if let StackupLayer::Copper { layer, .. } = layer {
            out.push((
                *layer,
                Level {
                    z: z + t / 2.0,
                    thickness: pcb.stackup.copper_thickness(*layer) as f64,
                },
            ));
        }
        z += t;
    }
    out
}

/// A pad of the net: its nodes per layer index and shapes.
struct PadNodes {
    pad: PadRef,
    footprint: Id,
    center: V,
    layers: Vec<(usize, usize, Shape)>,
    /// Plated hole diameter (nm).
    drill: Option<f64>,
}

/// A via: its id, centre, pad radius and its node on every layer it
/// reaches (layer index, node).
type ViaNodes = (Id, V, f64, Vec<(usize, usize)>);

/// A plated barrel: a through-hole pad or a via.
struct Barrel {
    pad: Option<usize>,
    via: Option<Id>,
    at: V,
    drill: f64,
    /// Neighbouring layer nodes and the conductance between them.
    pairs: Vec<(usize, usize, f64)>,
}

/// Conjugate gradients with a diagonal preconditioner on a symmetric
/// positive definite matrix in rows of (column, value).
#[allow(
    clippy::many_single_char_names,
    reason = "the names of the conjugate gradient method"
)]
fn solve(rows: &[Vec<(usize, f64)>], diagonal: &[f64], b: &[f64]) -> (Vec<f64>, usize, bool) {
    let n = b.len();
    let mut x = vec![0.0; n];
    let norm_b = b.iter().map(|v| v * v).sum::<f64>().sqrt();
    if norm_b == 0.0 {
        return (x, 0, true);
    }
    let multiply = |v: &[f64], out: &mut [f64]| {
        for (i, row) in rows.iter().enumerate() {
            let mut sum = diagonal[i] * v[i];
            for (j, g) in row {
                sum -= g * v[*j];
            }
            out[i] = sum;
        }
    };
    let mut r = b.to_vec();
    let mut z: Vec<f64> = r.iter().zip(diagonal).map(|(r, d)| r / d).collect();
    let mut p = z.clone();
    let mut q = vec![0.0; n];
    let mut rz: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
    let limit = (20 * n).clamp(1_000, 400_000);
    for iteration in 1..=limit {
        multiply(&p, &mut q);
        let pq: f64 = p.iter().zip(&q).map(|(a, b)| a * b).sum();
        if pq <= 0.0 {
            return (x, iteration, false);
        }
        let alpha = rz / pq;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * q[i];
        }
        let norm_r = r.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm_r <= 1e-10 * norm_b {
            return (x, iteration, true);
        }
        for i in 0..n {
            z[i] = r[i] / diagonal[i];
        }
        let next: f64 = r.iter().zip(&z).map(|(a, b)| a * b).sum();
        let beta = next / rz;
        rz = next;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
    }
    (x, limit, false)
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Square mils in a square nanometre.
const MIL2_PER_NM2: f64 = 1.0 / (25_400.0 * 25_400.0);

/// The power distribution of a supply net.
///
/// # Errors
///
/// Fails if the net or the source pad does not exist.
#[allow(clippy::too_many_lines, reason = "one network, built in steps")]
pub fn analyse(pcb: &Pcb, setup: &PowerNet, options: &Options) -> Result<Report, PowerError> {
    let net = pcb
        .nets
        .iter()
        .find(|n| n.name == setup.net)
        .map(|n| n.id)
        .ok_or_else(|| PowerError::NoNet(setup.net.clone()))?;
    let rho = resistivity(options.temperature);
    let levels = levels(pcb);
    let index_of: HashMap<CopperLayer, usize> = levels
        .iter()
        .enumerate()
        .map(|(i, (l, _))| (*l, i))
        .collect();
    let sheet = |layer: usize| levels[layer].1.thickness * 1e-9 / rho;
    let barrel = |a: usize, b: usize, drill: f64| {
        let height = (levels[a].1.z - levels[b].1.z).abs().max(1.0);
        let plating = options.plating.min(drill / 2.0);
        let area = std::f64::consts::PI * (drill - plating) * plating;
        area * 1e-9 / (rho * height)
    };
    let board = Board::new(pcb);
    let mut network = Network::default();

    // Pads of the net, one node per layer.
    let mut pads: Vec<PadNodes> = Vec::new();
    let mut pad_index: HashMap<(Id, usize), usize> = HashMap::new();
    for item in &board.copper {
        let ItemRef::Pad { footprint, index } = item.item else {
            continue;
        };
        if item.net != Some(net) {
            continue;
        }
        let Some(fp) = board.footprint(footprint) else {
            continue;
        };
        let pad = &fp.pads[index];
        let entry = *pad_index.entry((footprint, index)).or_insert_with(|| {
            pads.push(PadNodes {
                pad: PadRef {
                    designator: fp.designator.clone(),
                    pad: pad.number.clone(),
                },
                footprint,
                center: item.anchors.first().copied().unwrap_or(item.bbox.min),
                layers: Vec::new(),
                drill: (pad.kind == PadKind::ThroughHole)
                    .then(|| pad.drill.map(|d| d.diameter as f64))
                    .flatten(),
            });
            pads.len() - 1
        });
        for layer in board.layers_of(item.layers) {
            let Some(&l) = index_of.get(&layer) else {
                continue;
            };
            if pads[entry].layers.iter().any(|(own, _, _)| *own == l) {
                continue;
            }
            let node = network.node(l);
            pads[entry].layers.push((l, node, item.shape.clone()));
        }
    }
    for pad in &mut pads {
        pad.layers.sort_by_key(|(l, _, _)| *l);
    }
    // Plated barrels: the pad or via, centre, drill and the joined node
    // pairs with their conductance.
    let mut barrels: Vec<Barrel> = Vec::new();
    for (i, pad) in pads.iter().enumerate() {
        if let Some(drill) = pad.drill {
            let pairs: Vec<(usize, usize, f64)> = pad
                .layers
                .windows(2)
                .map(|w| (w[0].1, w[1].1, barrel(w[0].0, w[1].0, drill)))
                .collect();
            for (a, b, g) in &pairs {
                network.join(*a, *b, *g);
            }
            barrels.push(Barrel {
                pad: Some(i),
                via: None,
                at: pad.center,
                drill,
                pairs,
            });
        }
    }
    let source = pads
        .iter()
        .position(|p| p.pad == setup.source)
        .ok_or_else(|| {
            PowerError::NoSource(setup.source.designator.clone(), setup.source.pad.clone())
        })?;

    // Vias of the net, one node per layer they span.
    let mut vias: Vec<ViaNodes> = Vec::new();
    for via in pcb.vias.iter().filter(|v| v.net == Some(net)) {
        let (Some(&a), Some(&b)) = (index_of.get(&via.from), index_of.get(&via.to)) else {
            continue;
        };
        let (a, b) = (a.min(b), a.max(b));
        let nodes: Vec<(usize, usize)> = (a..=b).map(|l| (l, network.node(l))).collect();
        let pairs: Vec<(usize, usize, f64)> = nodes
            .windows(2)
            .map(|w| (w[0].1, w[1].1, barrel(w[0].0, w[1].0, via.drill as f64)))
            .collect();
        for (a, b, g) in &pairs {
            network.join(*a, *b, *g);
        }
        barrels.push(Barrel {
            pad: None,
            via: Some(via.id),
            at: V::of(via.at),
            drill: via.drill as f64,
            pairs,
        });
        vias.push((via.id, V::of(via.at), via.diameter as f64 / 2.0, nodes));
    }

    // Zone copper, cut into cells.
    let fills: Vec<(usize, Vec<Vec<V>>)> = pcb
        .zones
        .iter()
        .filter(|z| z.net == Some(net) && z.keepout.is_none())
        .flat_map(|z| z.filled.iter())
        .filter_map(|area| {
            let l = *index_of.get(&area.layer)?;
            let mut rings = vec![area.points.iter().map(|p| V::of(*p)).collect::<Vec<V>>()];
            rings.extend(
                area.holes
                    .iter()
                    .map(|h| h.iter().map(|p| V::of(*p)).collect()),
            );
            Some((l, rings))
        })
        .collect();
    let mut bounds: Option<BBox> = None;
    let mut area = 0.0;
    for (_, rings) in &fills {
        let b = BBox::of_points(&rings[0]);
        bounds = Some(bounds.map_or(b, |own| BBox {
            min: V::new(own.min.x.min(b.min.x), own.min.y.min(b.min.y)),
            max: V::new(own.max.x.max(b.max.x), own.max.y.max(b.max.y)),
        }));
        area += crate::geom::signed_area2(&rings[0]).abs() / 2.0;
    }
    let cell = options
        .cell
        .unwrap_or_else(|| (area / MAX_CELLS).sqrt().clamp(MIN_CELL, MAX_CELL));
    let mut layers: Vec<Option<Cells>> = (0..levels.len()).map(|_| None).collect();
    if let Some(bounds) = bounds {
        let columns = ((bounds.max.x - bounds.min.x) / cell).ceil().max(1.0) as usize;
        let rows = ((bounds.max.y - bounds.min.y) / cell).ceil().max(1.0) as usize;
        for (l, slot) in layers.iter_mut().enumerate() {
            let mine: Vec<&Vec<Vec<V>>> = fills
                .iter()
                .filter(|(own, _)| *own == l)
                .map(|(_, r)| r)
                .collect();
            if mine.is_empty() {
                continue;
            }
            let mut cells = Cells {
                origin: bounds.min,
                cell,
                columns,
                rows,
                node: vec![usize::MAX; columns * rows],
            };
            let mut set = vec![false; columns * rows];
            for rings in mine {
                fill(&mut set, &cells, rings);
            }
            for (i, on) in set.iter().enumerate() {
                if *on {
                    cells.node[i] = network.node(l);
                }
            }
            let g = sheet(l);
            for row in 0..rows {
                for column in 0..columns {
                    let here = cells.node[row * columns + column];
                    if here == usize::MAX {
                        continue;
                    }
                    if column + 1 < columns {
                        network.join(here, cells.node[row * columns + column + 1], g);
                    }
                    if row + 1 < rows {
                        network.join(here, cells.node[(row + 1) * columns + column], g);
                    }
                }
            }
            *slot = Some(cells);
        }
    }
    // Cells under pads and vias join them (half a cell away).
    let tie = |network: &mut Network, cells: &Cells, node: usize, shape: &Shape, l: usize| {
        let grown = Shape {
            core: shape.core.clone(),
            radius: shape.radius + 0.75 * cells.cell,
        };
        for index in cells.inside(&grown) {
            network.join(node, cells.node[index], 2.0 * sheet(l));
        }
    };
    for pad in &pads {
        for (l, node, shape) in &pad.layers {
            if let Some(cells) = &layers[*l] {
                tie(&mut network, cells, *node, shape, *l);
            }
        }
    }
    for (_, at, radius, nodes) in &vias {
        for (l, node) in nodes {
            if let Some(cells) = &layers[*l] {
                tie(&mut network, cells, *node, &Shape::disc(*at, *radius), *l);
            }
        }
    }

    // Tracks: ends on pads, vias or junctions; tracks ending on the middle
    // of another track split it.
    let tracks: Vec<&ew_model::pcb::Track> =
        pcb.tracks.iter().filter(|t| t.net == Some(net)).collect();
    let mut junctions: HashMap<(usize, i64, i64), usize> = HashMap::new();
    let mut resolve = |network: &mut Network, l: usize, p: V, half: f64| -> usize {
        for pad in &pads {
            for (own, node, shape) in &pad.layers {
                if *own == l
                    && shape.bbox().grow(1.0).intersects(BBox::of_points(&[p]))
                    && shape.contains(p)
                {
                    return *node;
                }
            }
        }
        for (_, at, radius, nodes) in &vias {
            if at.dist(p) <= *radius + 1.0 {
                if let Some((_, node)) = nodes.iter().find(|(own, _)| *own == l) {
                    return *node;
                }
            }
        }
        let key = (l, p.x.round() as i64, p.y.round() as i64);
        if let Some(node) = junctions.get(&key) {
            return *node;
        }
        let node = network.node(l);
        junctions.insert(key, node);
        if let Some(cells) = &layers[l] {
            let inside = cells.inside(&Shape::disc(p, half));
            if inside.is_empty() {
                if let Some(index) = cells.at(p) {
                    network.join(node, cells.node[index], 2.0 * sheet(l));
                }
            }
            for index in inside {
                network.join(node, cells.node[index], 2.0 * sheet(l));
            }
        }
        node
    };
    // Split points of every straight track: (fraction, point).
    let mut splits: Vec<Vec<(f64, V)>> = vec![Vec::new(); tracks.len()];
    for (i, track) in tracks.iter().enumerate() {
        if track.mid.is_some() {
            continue;
        }
        let (a, b) = (V::of(track.start), V::of(track.end));
        let d = b.sub(a);
        let length2 = d.dot(d);
        if length2 <= 0.0 {
            continue;
        }
        let half = track.width as f64 / 2.0;
        for other in &tracks {
            if other.layer != track.layer || std::ptr::eq(*other, *track) {
                continue;
            }
            for p in [V::of(other.start), V::of(other.end)] {
                let t = p.sub(a).dot(d) / length2;
                if t <= 0.0 || t >= 1.0 {
                    continue;
                }
                let foot = a.add(d.scale(t));
                if foot.dist(p) <= half && foot.dist(a) > 1_000.0 && foot.dist(b) > 1_000.0 {
                    splits[i].push((t, p));
                }
            }
        }
        splits[i].sort_by(|x, y| x.0.total_cmp(&y.0));
        splits[i].dedup_by(|x, y| x.1.dist(y.1) < 1.0);
    }
    // Pieces: (track index, node a, node b, start, end, conductance).
    let mut pieces: Vec<(usize, usize, usize, V, V, f64)> = Vec::new();
    for (i, track) in tracks.iter().enumerate() {
        let Some(&l) = index_of.get(&track.layer) else {
            continue;
        };
        let width = track.width as f64;
        let half = width / 2.0;
        let g_of = |length: f64| width * levels[l].1.thickness * 1e-9 / (rho * length.max(1.0));
        let (a, b) = (V::of(track.start), V::of(track.end));
        if let Some(mid) = track.mid {
            let length = arc_through(a, V::of(mid), b)
                .map_or_else(|| a.dist(b), |(_, r, _, sweep)| r * sweep.abs());
            let na = resolve(&mut network, l, a, half);
            let nb = resolve(&mut network, l, b, half);
            let g = g_of(length);
            network.join(na, nb, g);
            pieces.push((i, na, nb, a, b, g));
            continue;
        }
        let mut points = vec![(a, a)];
        points.extend(
            splits[i]
                .iter()
                .map(|(t, p)| (a.add(b.sub(a).scale(*t)), *p)),
        );
        points.push((b, b));
        let nodes: Vec<usize> = points
            .iter()
            .map(|(_, p)| resolve(&mut network, l, *p, half))
            .collect();
        for k in 0..points.len() - 1 {
            let length = points[k].0.dist(points[k + 1].0);
            let g = g_of(length);
            network.join(nodes[k], nodes[k + 1], g);
            pieces.push((i, nodes[k], nodes[k + 1], points[k].0, points[k + 1].0, g));
        }
    }

    // Which nodes the source reaches.
    let n = network.layer.len();
    let mut parent: Vec<usize> = (0..n).collect();
    for (a, b, _) in &network.edges {
        let (ra, rb) = (find(&mut parent, *a), find(&mut parent, *b));
        if ra != rb {
            parent[ra] = rb;
        }
    }
    let source_nodes: Vec<usize> = pads[source].layers.iter().map(|(_, n, _)| *n).collect();
    let roots: Vec<usize> = source_nodes.iter().map(|s| find(&mut parent, *s)).collect();
    let reached: Vec<bool> = (0..n)
        .map(|i| {
            let root = find(&mut parent, i);
            roots.contains(&root)
        })
        .collect();
    let fixed: Vec<bool> = (0..n).map(|i| source_nodes.contains(&i)).collect();

    // The loads draw their currents.
    let mut injection = vec![0.0; n];
    let mut missing = Vec::new();
    let mut load_nodes: Vec<Option<Vec<usize>>> = Vec::new();
    for load in &setup.loads {
        let Some(pad) = pads.iter().find(|p| p.pad == load.pad) else {
            missing.push(load.pad.clone());
            load_nodes.push(None);
            continue;
        };
        let nodes: Vec<usize> = pad.layers.iter().map(|(_, n, _)| *n).collect();
        if nodes.iter().any(|n| reached[*n]) {
            let share = load.current / nodes.len() as f64;
            for node in &nodes {
                injection[*node] += share;
            }
            load_nodes.push(Some(nodes));
        } else {
            load_nodes.push(None);
        }
    }

    // The equations of the free nodes the source reaches.
    let mut free = vec![usize::MAX; n];
    let mut count = 0;
    for i in 0..n {
        if reached[i] && !fixed[i] {
            free[i] = count;
            count += 1;
        }
    }
    let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    let mut diagonal = vec![0.0; count];
    for (a, b, g) in &network.edges {
        let (fa, fb) = (free[*a], free[*b]);
        if fa != usize::MAX {
            diagonal[fa] += g;
            if fb != usize::MAX {
                rows[fa].push((fb, *g));
            }
        }
        if fb != usize::MAX {
            diagonal[fb] += g;
            if fa != usize::MAX {
                rows[fb].push((fa, *g));
            }
        }
    }
    let rhs: Vec<f64> = (0..n)
        .filter(|i| free[*i] != usize::MAX)
        .map(|i| injection[i])
        .collect();
    let (solution, iterations, converged) = solve(&rows, &diagonal, &rhs);
    let drop: Vec<f64> = (0..n)
        .map(|i| {
            if fixed[i] {
                0.0
            } else if free[i] == usize::MAX {
                f64::NAN
            } else {
                solution[free[i]]
            }
        })
        .collect();

    // Results.
    // A positive supply feeds its loads; on ground and negative supplies
    // the current flows back to the source, so the pins lie above it.
    let sign = if setup.voltage > 0.0 { 1.0 } else { -1.0 };
    let mut report = Report {
        cell,
        nodes: n,
        iterations,
        converged,
        missing,
        ..Report::default()
    };
    for (load, nodes) in setup.loads.iter().zip(&load_nodes) {
        let d = nodes.as_ref().map(|nodes| {
            let values: Vec<f64> = nodes
                .iter()
                .map(|n| drop[*n])
                .filter(|v| v.is_finite())
                .collect();
            values.iter().sum::<f64>() / values.len().max(1) as f64
        });
        if let Some(d) = d {
            report.current += load.current;
            report.loss += load.current * d;
            report.max_drop = report.max_drop.max(d);
        }
        report.loads.push(LoadResult {
            pad: load.pad.clone(),
            current: load.current,
            voltage: d.map(|d| setup.voltage - sign * d),
            drop: d,
        });
    }
    let mut by_track: Vec<f64> = vec![0.0; tracks.len()];
    for (i, a, b, _, _, g) in &pieces {
        let current = (g * (drop[*a] - drop[*b])).abs();
        if current.is_finite() {
            by_track[*i] = by_track[*i].max(current);
        }
    }
    for (i, track) in tracks.iter().enumerate() {
        let Some(&l) = index_of.get(&track.layer) else {
            continue;
        };
        let width = track.width as f64;
        let limit =
            current::ipc2152_current(current::area(width, levels[l].1.thickness), options.rise);
        let mid = V::of(track.start).add(V::of(track.end)).scale(0.5);
        report.tracks.push(TrackResult {
            id: track.id,
            layer: track.layer,
            width,
            current: by_track[i],
            limit,
            at: [mid.x, mid.y],
        });
    }
    report
        .tracks
        .sort_by(|a, b| (b.current / b.limit).total_cmp(&(a.current / a.limit)));
    for barrel in &barrels {
        let plating = options.plating.min(barrel.drill / 2.0);
        let area = std::f64::consts::PI * (barrel.drill - plating) * plating * MIL2_PER_NM2;
        let worst = barrel
            .pairs
            .iter()
            .map(|(a, b, g)| (g * (drop[*a] - drop[*b])).abs())
            .filter(|c| c.is_finite())
            .fold(0.0, f64::max);
        let (id, pad) = match (barrel.via, barrel.pad) {
            (Some(via), _) => (via, None),
            (None, Some(p)) => (pads[p].footprint, Some(pads[p].pad.clone())),
            (None, None) => continue,
        };
        report.vias.push(ViaResult {
            id,
            pad,
            current: worst,
            limit: current::ipc2152_current(area, options.rise),
            at: [barrel.at.x, barrel.at.y],
        });
    }
    report
        .vias
        .sort_by(|a, b| (b.current / b.limit).total_cmp(&(a.current / a.limit)));

    // Pictures and the densest zone current.
    for (l, (layer, level)) in levels.iter().enumerate() {
        let mut map = LayerMap {
            layer: Some(*layer),
            cell,
            ..LayerMap::default()
        };
        if let Some(cells) = &layers[l] {
            map.origin = [cells.origin.x, cells.origin.y];
            map.columns = cells.columns;
            map.rows = cells.rows;
            map.cells = cells
                .node
                .iter()
                .map(|node| {
                    if *node == usize::MAX {
                        f32::NAN
                    } else {
                        drop[*node] as f32
                    }
                })
                .collect();
            // Current per width from the drops of the neighbours.
            let g = sheet(l);
            let mut best: Option<(f64, V)> = None;
            let value = |c: usize, r: usize| -> Option<f64> {
                let node = cells.node[r * cells.columns + c];
                (node != usize::MAX && drop[node].is_finite()).then(|| drop[node])
            };
            for row in 0..cells.rows {
                for column in 0..cells.columns {
                    let Some(here) = value(column, row) else {
                        continue;
                    };
                    let gradient = |a: Option<f64>, b: Option<f64>| match (a, b) {
                        (Some(a), Some(b)) => (a - b) / 2.0,
                        (Some(a), None) => a - here,
                        (None, Some(b)) => here - b,
                        (None, None) => 0.0,
                    };
                    let left = (column > 0).then(|| value(column - 1, row)).flatten();
                    let right = (column + 1 < cells.columns)
                        .then(|| value(column + 1, row))
                        .flatten();
                    let down = (row > 0).then(|| value(column, row - 1)).flatten();
                    let up = (row + 1 < cells.rows)
                        .then(|| value(column, row + 1))
                        .flatten();
                    let gx = gradient(left, right);
                    let gy = gradient(down, up);
                    // Amperes through one cell width, per millimetre.
                    let density = g * gx.hypot(gy) / (cells.cell / 1e6);
                    if best.is_none_or(|(d, _)| density > d) {
                        best = Some((density, cells.center(column, row)));
                    }
                }
            }
            if let Some((density, at)) = best {
                report.spots.push(ZoneSpot {
                    layer: *layer,
                    at: [at.x, at.y],
                    density,
                    limit: current::ipc2152_current(
                        current::area(1e6, level.thickness),
                        options.rise,
                    ),
                });
            }
        }
        for (i, a, b, start, end, _) in &pieces {
            if index_of.get(&tracks[*i].layer) == Some(&l) {
                map.tracks
                    .push((*start, *end, tracks[*i].width as f64, drop[*a], drop[*b]));
            }
        }
        for pad in &pads {
            for (own, node, shape) in &pad.layers {
                if *own == l {
                    map.pads.push((shape.clone(), drop[*node]));
                }
            }
        }
        for (_, at, radius, nodes) in &vias {
            if let Some((_, node)) = nodes.iter().find(|(own, _)| *own == l) {
                map.pads.push((Shape::disc(*at, *radius), drop[*node]));
            }
        }
        // Layers with tracks or zone copper (not only the barrels of
        // through-hole pads).
        if !map.cells.is_empty() || !map.tracks.is_empty() {
            report.layers.push(map);
        }
    }
    Ok(report)
}
