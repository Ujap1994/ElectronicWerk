//! The board as meshes: the body (outline minus holes, extruded through the
//! dielectric stack), the copper, mask, silkscreen and paste of each side,
//! optionally the inner copper layers, and the plated barrels.
//!
//! Every layer is built from the same features as the Gerber files
//! ([`ew_output::art::BoardArt`]), so the 3D view shows exactly what is
//! manufactured: copper is the union of its features minus the holes, the
//! mask covers the board except its openings, the silkscreen is cut at the
//! mask openings and the board edge.

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};
use std::sync::{Arc, Mutex, OnceLock};

use ew_model::layer::{CopperLayer, Layer, Side};
use ew_model::pcb::Pcb;
use ew_output::art::{ArtOptions, BoardArt, Feature, Resolver};
use ew_output::drill::{self, Hole};
use ew_pcb::geom::{self, BBox, Poly, V, arc_segments, circle_polygon, stadium_polygon};
use ew_pcb::items;
use ew_pcb::poly;
use rayon::prelude::*;
use rstar::{AABB, RTree, RTreeObject};
use serde::Serialize;

use crate::mesh::{Mesh, Polygons, circle_segments};
use crate::mm;
use crate::stack::{Colors, Levels, colors};

/// Options of the board model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoardOptions {
    /// Largest chord error of curves (nanometres).
    pub tolerance: f64,
    /// Also build the inner copper layers (for section views).
    pub inner: bool,
    /// What the layers show (as for the Gerber files).
    pub art: ArtOptions,
    /// Only the body (for the enclosure check): no copper, mask,
    /// silkscreen or paste.
    pub body_only: bool,
    /// For the live 3D view: the layers without normals (the view shades
    /// their flat faces itself), and each layer cut into square tiles, so
    /// that an edit changes only a few of them (see [`LayerMesh::tile`]).
    pub live: bool,
}

impl Default for BoardOptions {
    fn default() -> Self {
        Self {
            tolerance: 5_000.0,
            inner: false,
            art: ArtOptions::default(),
            body_only: false,
            live: false,
        }
    }
}

/// What a layer mesh shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LayerKind {
    /// Copper (outer layers carry the surface finish).
    Copper,
    /// Solder mask.
    Mask,
    /// Silkscreen.
    Silk,
    /// Solder paste.
    Paste,
    /// The laminate: tiles of its faces and hole walls in the live view
    /// (otherwise the whole body is [`Board3d::body`]).
    Body,
    /// Plated hole walls: tiles in the live view (otherwise
    /// [`Board3d::barrels`]).
    Barrels,
}

/// The mesh of one board layer.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerMesh {
    /// What it shows.
    pub kind: LayerKind,
    /// The side of outer layers; `None` for inner copper.
    pub side: Option<Side>,
    /// The copper layer of copper meshes.
    pub copper: Option<CopperLayer>,
    /// The tile of the board this piece of the layer covers (live view
    /// only; `None`: the whole layer).
    pub tile: Option<u32>,
    /// Triangles.
    pub mesh: Mesh,
}

impl LayerMesh {
    /// A stable key such as `copper:top`, `mask:bottom` or `copper:in1`.
    #[must_use]
    pub fn key(&self) -> String {
        let kind = match self.kind {
            LayerKind::Copper => "copper",
            LayerKind::Mask => "mask",
            LayerKind::Silk => "silk",
            LayerKind::Paste => "paste",
            LayerKind::Body => "body",
            LayerKind::Barrels => "barrels",
        };
        let key = match (self.side, self.copper) {
            (_, Some(CopperLayer::Inner(n))) => format!("{kind}:in{n}"),
            (Some(side), _) => format!("{kind}:{}", side.as_str()),
            (None, _) => kind.to_owned(),
        };
        match self.tile {
            Some(tile) => format!("{key}#{tile}"),
            None => key,
        }
    }
}

/// The 3D board.
#[derive(Debug, Clone)]
pub struct Board3d {
    /// Heights.
    pub levels: Levels,
    /// Material colours.
    pub colors: Colors,
    /// The board area (nm): outline with its cut-outs, before drilling.
    pub area: Polygons,
    /// Every drilled hole.
    pub holes: Vec<Hole>,
    /// The body (the rigid part on a rigid-flex board).
    pub body: Mesh,
    /// The flexible parts of a rigid-flex board: thin, in the middle of the
    /// board, with the copper of their layers on their faces (in `layers`).
    pub flex: Mesh,
    /// Copper, mask, silkscreen and paste.
    pub layers: Vec<LayerMesh>,
    /// Plated barrels of vias and through-hole pads.
    pub barrels: Mesh,
    /// Bounds of the board in millimetres `[x0, y0, z0, x1, y1, z1]`.
    pub bounds: [f64; 6],
    /// Problems found while building (no outline, open outline, …).
    pub warnings: Vec<String>,
}

impl Board3d {
    /// The holes through the whole board; blind and buried vias end inside
    /// it and leave the body closed.
    #[must_use]
    pub fn through_holes(&self) -> Vec<Hole> {
        let last = usize::from(self.levels.copper_layers.saturating_sub(1));
        self.holes
            .iter()
            .filter(|hole| hole.span == (0, last))
            .cloned()
            .collect()
    }
}

/// Polygons of one plotted feature.
pub fn feature_polygons(feature: &Feature, tolerance: f64, out: &mut Polygons) {
    match feature {
        Feature::Flash { shape, .. } => out.extend(shape.outlines(0.0, tolerance)),
        Feature::Line { a, b, width, .. } => {
            if *width > 0.0 {
                out.push(vec![stadium_polygon(*a, *b, width / 2.0, tolerance)]);
            }
        }
        Feature::Arc {
            start,
            end,
            center,
            ccw,
            width,
            ..
        } => {
            if *width > 0.0 {
                arc_polygons(*start, *end, *center, *ccw, *width / 2.0, tolerance, out);
            }
        }
        Feature::Region { outline, holes, .. } => {
            if outline.len() >= 3 {
                let mut polygon = vec![outline.clone()];
                polygon.extend(holes.iter().filter(|h| h.len() >= 3).cloned());
                out.push(polygon);
            }
        }
    }
}

fn direction(angle: f64) -> V {
    V::new(angle.cos(), angle.sin())
}

/// A thick arc as one ring with round ends (a ring with a hole for full
/// circles).
fn arc_polygons(
    start: V,
    end: V,
    center: V,
    ccw: bool,
    hw: f64,
    tolerance: f64,
    out: &mut Polygons,
) {
    let r = center.dist(start);
    let a0 = (start.y - center.y).atan2(start.x - center.x);
    let a1 = (end.y - center.y).atan2(end.x - center.x);
    let full = start.dist(end) < 1.0;
    if full {
        let mut polygon = vec![circle_polygon(center, r + hw, tolerance)];
        if r - hw > tolerance {
            polygon.push(circle_polygon(center, r - hw, tolerance));
        }
        out.push(polygon);
        return;
    }
    let sweep = if ccw {
        (a1 - a0).rem_euclid(TAU)
    } else {
        -(a0 - a1).rem_euclid(TAU)
    };
    if r - hw <= tolerance {
        // The pen is wider than the radius: segments with round ends.
        let n = arc_segments(r.max(tolerance), sweep, tolerance);
        let points: Vec<V> = (0..=n)
            .map(|i| center.add(direction(a0 + sweep * i as f64 / n as f64).scale(r)))
            .collect();
        for pair in points.windows(2) {
            out.push(vec![stadium_polygon(pair[0], pair[1], hw, tolerance)]);
        }
        return;
    }
    let s = sweep.signum();
    let n = arc_segments(r + hw, sweep, tolerance);
    let caps = arc_segments(hw, PI, tolerance);
    let mut ring = Vec::with_capacity(2 * n + 2 * caps + 4);
    for i in 0..=n {
        ring.push(center.add(direction(a0 + sweep * i as f64 / n as f64).scale(r + hw)));
    }
    let a_end = a0 + sweep;
    for i in 1..caps {
        ring.push(end.add(direction(a_end + PI * s * i as f64 / caps as f64).scale(hw)));
    }
    for i in (0..=n).rev() {
        ring.push(center.add(direction(a0 + sweep * i as f64 / n as f64).scale(r - hw)));
    }
    for i in 1..caps {
        ring.push(start.add(direction(a0 + PI * s + PI * s * i as f64 / caps as f64).scale(hw)));
    }
    out.push(vec![ring]);
}

/// Polygons of every feature of a layer.
fn layer_polygons(art: &BoardArt<'_>, layer: Layer, tolerance: f64) -> Polygons {
    let mut out = Vec::new();
    for feature in art.features(layer) {
        feature_polygons(&feature, tolerance, &mut out);
    }
    out
}

/// The polygon of a hole.
#[must_use]
pub fn hole_polygon(hole: &Hole, tolerance: f64) -> Vec<V> {
    let r = hole.diameter / 2.0;
    match hole.end {
        Some(end) => stadium_polygon(hole.start, end, r, tolerance),
        None => circle_polygon(hole.start, r, tolerance),
    }
}

/// The board area: the outline with its cut-outs, or a rectangle around
/// the content if the board has no closed outline.
fn board_area(pcb: &Pcb, art: &BoardArt<'_>, warnings: &mut Vec<String>) -> Polygons {
    let outline = items::outline(pcb);
    if !outline.open_ends.is_empty() {
        warnings.push(format!(
            "the board outline has {} open ends; only closed outlines shape the board",
            outline.open_ends.len()
        ));
    }
    if let Some((first, rest)) = outline.rings.split_first() {
        // Rings inside cut-outs would be islands; they are cut-outs too.
        let mut polygon = vec![first.clone()];
        polygon.extend(rest.iter().cloned());
        return poly::union(&[polygon]);
    }
    warnings.push("the board has no outline; the 3D board is a rectangle around the parts".into());
    let mut bbox = BBox::EMPTY;
    let mut polygons = Vec::new();
    for layer in [
        Layer::TOP_COPPER,
        Layer::BOTTOM_COPPER,
        Layer::Silkscreen(Side::Top),
        Layer::Silkscreen(Side::Bottom),
    ] {
        polygons.extend(layer_polygons(art, layer, 50_000.0));
    }
    for polygon in &polygons {
        if let Some(ring) = polygon.first() {
            bbox = bbox.union(BBox::of_points(ring));
        }
    }
    if bbox.is_empty() {
        bbox = BBox::of(V::new(0.0, 0.0)).with(V::new(50e6, 50e6));
    }
    let b = bbox.grow(2e6);
    vec![vec![vec![
        V::new(b.min.x, b.min.y),
        V::new(b.max.x, b.min.y),
        V::new(b.max.x, b.max.y),
        V::new(b.min.x, b.max.y),
    ]]]
}

/// Polygons that cut other layers (holes, mask openings), found by their
/// boxes.
struct Clip {
    polygons: Polygons,
    tree: RTree<Boxed>,
}

struct Boxed {
    index: usize,
    bbox: BBox,
}

impl RTreeObject for Boxed {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        self.bbox.aabb()
    }
}

fn polygon_bbox(polygon: &[Vec<V>]) -> BBox {
    polygon
        .first()
        .map_or(BBox::EMPTY, |ring| BBox::of_points(ring))
}

impl Clip {
    fn new(polygons: Polygons) -> Self {
        let boxes = polygons
            .iter()
            .enumerate()
            .map(|(index, polygon)| Boxed {
                index,
                bbox: polygon_bbox(polygon),
            })
            .collect();
        Self {
            polygons,
            tree: RTree::bulk_load(boxes),
        }
    }

    fn near(&self, bbox: BBox) -> Polygons {
        self.tree
            .locate_in_envelope_intersecting(bbox.aabb())
            .filter(|boxed| boxed.bbox.intersects(bbox))
            .map(|boxed| self.polygons[boxed.index].clone())
            .collect()
    }
}

/// The board area for "is this completely on the board" tests.
struct Area {
    polygons: Polygons,
    parts: Vec<Poly>,
}

impl Area {
    fn new(polygons: &Polygons) -> Self {
        Self {
            polygons: polygons.clone(),
            parts: polygons
                .iter()
                .filter(|p| p.first().is_some_and(|o| o.len() >= 3))
                .map(|p| Poly::new(p[0].clone(), p[1..].to_vec()))
                .collect(),
        }
    }

    /// `true` if the box lies inside one polygon of the area without
    /// touching its edges.
    fn holds(&self, bbox: BBox) -> bool {
        let corners = [
            bbox.min,
            V::new(bbox.max.x, bbox.min.y),
            bbox.max,
            V::new(bbox.min.x, bbox.max.y),
        ];
        self.parts.iter().any(|part| {
            if !corners.iter().all(|c| part.contains(*c)) {
                return false;
            }
            let mut crossed = false;
            part.edges_near(bbox, &mut |a, b| {
                if BBox::of(a).with(b).intersects(bbox) {
                    crossed = true;
                }
            });
            !crossed
        })
    }
}

/// Tiles along the longer side of the board in the live view.
const TILES_ALONG: f64 = 8.0;

/// The pieces of the flexible parts' copper in the live view.
const FLEX_TILE: u32 = u32::MAX;

/// Square tiles over the board (live view): a polygon belongs to the tile
/// of its box's centre, so an edit changes only the tiles around it.
#[derive(Debug, Clone, Copy)]
struct Grid {
    origin: V,
    size: f64,
    columns: u32,
    rows: u32,
}

impl Grid {
    fn of(area: &Polygons) -> Self {
        let bbox = area_bbox(area);
        if bbox.is_empty() {
            return Self {
                origin: V::new(0.0, 0.0),
                size: 1e9,
                columns: 1,
                rows: 1,
            };
        }
        let (w, h) = (bbox.max.x - bbox.min.x, bbox.max.y - bbox.min.y);
        let size = (w.max(h) / TILES_ALONG).max(1e6);
        let count = |length: f64| ((length / size).ceil() as u32).max(1);
        Self {
            origin: bbox.min,
            size,
            columns: count(w),
            rows: count(h),
        }
    }

    const fn count(&self) -> u32 {
        self.columns * self.rows
    }

    fn tile_of(&self, bbox: BBox) -> u32 {
        let index = |at: f64, from: f64, last: u32| -> u32 {
            (((at - from) / self.size).floor().max(0.0) as u32).min(last - 1)
        };
        let x = index(
            f64::midpoint(bbox.min.x, bbox.max.x),
            self.origin.x,
            self.columns,
        );
        let y = index(
            f64::midpoint(bbox.min.y, bbox.max.y),
            self.origin.y,
            self.rows,
        );
        y * self.columns + x
    }

    fn bbox(&self, tile: u32) -> BBox {
        let (x, y) = (
            f64::from(tile % self.columns),
            f64::from(tile / self.columns),
        );
        let min = V::new(self.origin.x + x * self.size, self.origin.y + y * self.size);
        BBox {
            min,
            max: V::new(min.x + self.size, min.y + self.size),
        }
    }

    /// The polygons by tile, in their order. Polygons larger than a tile
    /// (pours) get tiles of their own, numbered after the regular ones: an
    /// edit next to a pour does not send the pour again.
    fn split(&self, polygons: Polygons) -> Vec<(u32, Polygons)> {
        let mut tiles: std::collections::BTreeMap<u32, Polygons> =
            std::collections::BTreeMap::new();
        for polygon in polygons {
            let bbox = polygon_bbox(&polygon);
            let large = bbox.max.x - bbox.min.x > self.size || bbox.max.y - bbox.min.y > self.size;
            let tile = self.tile_of(bbox) + if large { self.count() } else { 0 };
            tiles.entry(tile).or_default().push(polygon);
        }
        tiles.into_iter().collect()
    }
}

/// Live-view meshes of tiles by a hash of what they are built from: after
/// an edit most tiles are the same, and only the changed ones are built.
static TILE_MESHES: OnceLock<Mutex<TileCache>> = OnceLock::new();

/// The cache holds about this many bytes of meshes, then starts afresh.
const TILE_CACHE_BYTES: usize = 384 << 20;

#[derive(Default)]
struct TileCache {
    meshes: HashMap<u64, Arc<Mesh>>,
    bytes: usize,
}

/// A hash of polygons, on top of `seed`.
fn polygons_hash(seed: u64, polygons: &[Vec<Vec<V>>]) -> u64 {
    const K: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut h = seed ^ (polygons.len() as u64).wrapping_mul(K);
    let mut eat = |word: u64| {
        h = (h ^ word).wrapping_mul(K).rotate_left(29);
    };
    for polygon in polygons {
        eat(polygon.len() as u64);
        for ring in polygon {
            eat(ring.len() as u64);
            for p in ring {
                eat(p.x.to_bits());
                eat(p.y.to_bits());
            }
        }
    }
    h
}

/// The mesh for `key` from the cache, or made and remembered.
fn cached(key: u64, make: impl FnOnce() -> Mesh) -> Mesh {
    let cache = TILE_MESHES.get_or_init(|| Mutex::new(TileCache::default()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.meshes.get(&key).cloned()) {
        return (*found).clone();
    }
    let mesh = make();
    if let Ok(mut cache) = cache.lock() {
        let bytes = mesh.positions.len() * 24 + mesh.indices.len() * 4;
        if cache.bytes + bytes > TILE_CACHE_BYTES {
            *cache = TileCache::default();
        }
        cache.bytes += bytes;
        cache.meshes.insert(key, Arc::new(mesh.clone()));
    }
    mesh
}

/// A mesh of a tile (`None`: not cut into tiles).
type Tile = (Option<u32>, Mesh);

/// Meshes of the tiles of a layer, built in parallel: `make` fills one
/// tile's mesh from its polygons. `tag` names the layer and its heights.
fn tiled(
    tag: u64,
    pieces: Vec<(u32, Polygons)>,
    make: impl Fn(&mut Mesh, &Polygons) + Sync,
) -> Vec<Tile> {
    pieces
        .into_par_iter()
        .map(|(tile, polygons)| {
            let mesh = cached(polygons_hash(tag, &polygons), || {
                let mut mesh = Mesh::default();
                make(&mut mesh, &polygons);
                mesh
            });
            (Some(tile), mesh)
        })
        .collect()
}

/// A hash of a job and the heights of the board (the seed of its tiles).
fn job_tag(job: Job, levels: &Levels) -> u64 {
    let text = format!("{job:?} {levels:?}");
    let ring: Vec<V> = text.bytes().map(|b| V::new(f64::from(b), 0.0)).collect();
    polygons_hash(0, &[vec![ring]])
}

/// The rectangle of a tile as a polygon.
fn tile_rect(bbox: BBox) -> Polygons {
    vec![vec![vec![
        bbox.min,
        V::new(bbox.max.x, bbox.min.y),
        bbox.max,
        V::new(bbox.min.x, bbox.max.y),
    ]]]
}

/// An opaque layer: every polygon as it is (overlaps do not show on
/// opaque material), except those near a cut or the board edge, which are
/// cut one by one. Much faster than one union of the whole layer.
fn opaque(polygons: Polygons, clip: &Clip, area: Option<&Area>) -> Polygons {
    polygons
        .into_par_iter()
        .flat_map_iter(|polygon| {
            let bbox = polygon_bbox(&polygon);
            let near = clip.near(bbox);
            let inside = area.is_none_or(|a| a.holds(bbox));
            if near.is_empty() && inside {
                return vec![polygon];
            }
            let mut cut = if near.is_empty() {
                vec![polygon]
            } else {
                poly::difference(&[polygon], &near)
            };
            if let Some(area) = area.filter(|_| !inside) {
                cut = poly::intersection(&cut, &area.polygons);
            }
            cut
        })
        .collect()
}

/// Polygons as a mesh, built in parallel chunks.
fn caps(polygons: &Polygons, z: f64, up: bool, walls_from: Option<f64>) -> Mesh {
    let parts: Vec<Mesh> = polygons
        .par_chunks(512)
        .map(|chunk| {
            let mut mesh = Mesh::default();
            mesh.cap(chunk, z, up);
            if let Some(base) = walls_from {
                mesh.walls(chunk, z.min(base), z.max(base));
            }
            mesh
        })
        .collect();
    let mut out = Mesh::default();
    for part in &parts {
        out.append(part);
    }
    out
}

/// One layer to build.
#[derive(Debug, Clone, Copy)]
enum Job {
    Body,
    Copper(Side),
    Mask(Side),
    Silk(Side),
    Paste(Side),
    Inner(usize, CopperLayer),
}

/// Everything the layer jobs need, prepared once.
struct Inputs {
    levels: Levels,
    area: Polygons,
    board: Area,
    /// Holes through the whole board (they cut the body).
    holes: Polygons,
    /// The holes that reach each copper layer (by its index in the stack;
    /// blind and buried vias reach only some).
    hole_clips: HashMap<usize, Clip>,
    /// A clip without holes.
    empty: Clip,
    polygons: Vec<(Layer, Polygons)>,
    openings: Vec<(Side, Clip)>,
    /// The flexible parts (all of them): the rigid layers leave them out.
    flex: Polygons,
}

/// A flexible part of a rigid-flex board in 3D.
struct FlexPart {
    /// Its area on the board.
    area: Polygons,
    /// Its copper layers, from the top.
    layers: Vec<CopperLayer>,
    /// Thickness (mm).
    thickness: f64,
}

impl FlexPart {
    /// The faces of the flexible part: bottom and top (mm).
    fn faces(&self, levels: &Levels) -> (f64, f64) {
        let middle = levels.body_top / 2.0;
        (middle - self.thickness / 2.0, middle + self.thickness / 2.0)
    }
}

/// The flexible parts of a board, cut to the board area, and all their
/// area together.
fn flex_parts(pcb: &Pcb, area: &Polygons) -> (Vec<FlexPart>, Polygons) {
    let order: Vec<CopperLayer> = pcb.stackup.copper_layers().collect();
    let parts: Vec<FlexPart> = pcb
        .zones
        .iter()
        .filter_map(|zone| {
            let flex = zone.flex?;
            if zone.outline.len() < 3 {
                return None;
            }
            let mut ring = vec![zone.outline.iter().map(|p| V::of(*p)).collect::<Vec<V>>()];
            ring.extend(
                zone.holes
                    .iter()
                    .map(|h| h.iter().map(|p| V::of(*p)).collect()),
            );
            let part = poly::intersection(area, &[ring]);
            if part.is_empty() {
                return None;
            }
            Some(FlexPart {
                area: part,
                layers: order
                    .iter()
                    .copied()
                    .filter(|l| zone.layers.contains(l))
                    .collect(),
                // The heights of the board are in millimetres.
                thickness: mm(flex.thickness as f64).max(0.01),
            })
        })
        .collect();
    let all = if parts.is_empty() {
        Vec::new()
    } else {
        poly::union(
            &parts
                .iter()
                .flat_map(|p| p.area.clone())
                .collect::<Vec<_>>(),
        )
    };
    (parts, all)
}

/// Leaves the flexible parts out of a rigid layer.
fn rigid(polygons: Polygons, flex: &Polygons) -> Polygons {
    if flex.is_empty() || polygons.is_empty() {
        polygons
    } else {
        poly::difference(&polygons, flex)
    }
}

impl Inputs {
    fn of_layer(&self, layer: Layer) -> Polygons {
        self.polygons
            .iter()
            .find(|(own, _)| *own == layer)
            .map_or_else(Vec::new, |(_, p)| p.clone())
    }

    /// The copper index of a side.
    fn side_index(&self, side: Side) -> usize {
        match side {
            Side::Top => 0,
            Side::Bottom => usize::from(self.levels.copper_layers.saturating_sub(1)),
        }
    }

    /// The holes that reach the copper layer `index`.
    fn hole_clip(&self, index: usize) -> &Clip {
        self.hole_clips
            .get(&index)
            .or_else(|| self.hole_clips.values().next())
            .unwrap_or(&self.empty)
    }

    fn opening(&self, side: Side) -> &Clip {
        self.openings
            .iter()
            .find(|(own, _)| *own == side)
            .map_or_else(|| self.hole_clip(self.side_index(side)), |(_, clip)| clip)
    }

    /// The mesh of one job.
    fn mesh(&self, job: Job) -> Mesh {
        let levels = &self.levels;
        match job {
            Job::Body => {
                let drilled = rigid(poly::difference(&self.area, &self.holes), &self.flex);
                let mut mesh = Mesh::default();
                mesh.cap(&drilled, 0.0, false);
                mesh.cap(&drilled, levels.body_top, true);
                mesh.walls(&drilled, 0.0, levels.body_top);
                mesh
            }
            Job::Copper(side) => {
                let copper = rigid(
                    opaque(
                        self.of_layer(Layer::Copper(copper_of(side))),
                        self.hole_clip(self.side_index(side)),
                        None,
                    ),
                    &self.flex,
                );
                let base = match side {
                    Side::Top => levels.body_top,
                    Side::Bottom => 0.0,
                };
                caps(&copper, levels.copper(side), side == Side::Top, Some(base))
            }
            Job::Mask(side) => {
                let mask = rigid(
                    poly::difference(&self.area, &self.opening(side).polygons),
                    &self.flex,
                );
                caps(&mask, levels.mask(side), side == Side::Top, None)
            }
            Job::Silk(side) => {
                let silk = opaque(
                    self.of_layer(Layer::Silkscreen(side)),
                    self.opening(side),
                    Some(&self.board),
                );
                caps(
                    &rigid(silk, &self.flex),
                    levels.silk(side),
                    side == Side::Top,
                    None,
                )
            }
            Job::Paste(side) => caps(
                &rigid(self.of_layer(Layer::Paste(side)), &self.flex),
                levels.paste(side),
                side == Side::Top,
                None,
            ),
            Job::Inner(index, layer) => {
                let copper = rigid(
                    opaque(
                        self.of_layer(Layer::Copper(layer)),
                        self.hole_clip(index),
                        None,
                    ),
                    &self.flex,
                );
                let z = levels.inner(index);
                let mut mesh = caps(&copper, z, true, None);
                mesh.append(&caps(&copper, z, false, None));
                mesh
            }
        }
    }
}

impl Inputs {
    /// The meshes of one job for the live view: the layers in tiles and
    /// without normals, the body as one mesh.
    fn live_meshes(&self, job: Job, grid: &Grid) -> Vec<Tile> {
        let levels = &self.levels;
        let tag = job_tag(job, levels);
        let up = |side: Side| side == Side::Top;
        match job {
            Job::Body => self.live_body(grid, tag),
            Job::Copper(side) => {
                let copper = rigid(
                    opaque(
                        self.of_layer(Layer::Copper(copper_of(side))),
                        self.hole_clip(self.side_index(side)),
                        None,
                    ),
                    &self.flex,
                );
                let base = match side {
                    Side::Top => levels.body_top,
                    Side::Bottom => 0.0,
                };
                let z = levels.copper(side);
                tiled(tag, grid.split(copper), |mesh, polygons| {
                    mesh.prism(polygons, z, Some(base), up(side));
                })
            }
            Job::Mask(side) => {
                // Cut tile by tile: the openings near each tile only.
                let z = levels.mask(side);
                let seed = polygons_hash(polygons_hash(tag, &self.area), &self.flex);
                (0..grid.count())
                    .into_par_iter()
                    .filter_map(|tile| {
                        let bbox = grid.bbox(tile);
                        let near = self.opening(side).near(bbox);
                        let key = polygons_hash(seed ^ u64::from(tile), &near);
                        let mesh = cached(key, || {
                            let area = poly::intersection(&self.area, &tile_rect(bbox));
                            let mask = if near.is_empty() || area.is_empty() {
                                area
                            } else {
                                poly::difference(&area, &near)
                            };
                            let mut mesh = Mesh::default();
                            mesh.prism(&rigid(mask, &self.flex), z, None, up(side));
                            mesh
                        });
                        (!mesh.is_empty()).then_some((Some(tile), mesh))
                    })
                    .collect()
            }
            Job::Silk(side) => {
                let silk = opaque(
                    self.of_layer(Layer::Silkscreen(side)),
                    self.opening(side),
                    Some(&self.board),
                );
                let z = levels.silk(side);
                tiled(
                    tag,
                    grid.split(rigid(silk, &self.flex)),
                    |mesh, polygons| {
                        mesh.prism(polygons, z, None, up(side));
                    },
                )
            }
            Job::Paste(side) => {
                let z = levels.paste(side);
                tiled(
                    tag,
                    grid.split(rigid(self.of_layer(Layer::Paste(side)), &self.flex)),
                    |mesh, polygons| mesh.prism(polygons, z, None, up(side)),
                )
            }
            Job::Inner(index, layer) => {
                let copper = rigid(
                    opaque(
                        self.of_layer(Layer::Copper(layer)),
                        self.hole_clip(index),
                        None,
                    ),
                    &self.flex,
                );
                let z = levels.inner(index);
                tiled(tag, grid.split(copper), |mesh, polygons| {
                    mesh.prism(polygons, z, None, true);
                    mesh.prism(polygons, z, None, false);
                })
            }
        }
    }

    /// The body in the live view: the walls of the board edge as one mesh
    /// (`None`, with normals), its faces and the walls of its holes in
    /// tiles. A rigid-flex board's body stays one mesh.
    fn live_body(&self, grid: &Grid, tag: u64) -> Vec<Tile> {
        if !self.flex.is_empty() {
            return vec![(None, self.mesh(Job::Body))];
        }
        let top = self.levels.body_top;
        let mut edge = Mesh::default();
        edge.walls(&self.area, 0.0, top);
        let holes = Clip::new(self.holes.clone());
        let mut own: Vec<Vec<usize>> = vec![Vec::new(); grid.count() as usize];
        for (index, hole) in self.holes.iter().enumerate() {
            own[grid.tile_of(polygon_bbox(hole)) as usize].push(index);
        }
        let seed = polygons_hash(tag, &self.area);
        let mut out: Vec<Tile> = (0..grid.count())
            .into_par_iter()
            .filter_map(|tile| {
                let bbox = grid.bbox(tile);
                let near = holes.near(bbox);
                let walls: Polygons = own[tile as usize]
                    .iter()
                    .map(|&i| self.holes[i].clone())
                    .collect();
                let key = polygons_hash(polygons_hash(seed ^ u64::from(tile), &near), &walls);
                let mesh = cached(key, || {
                    let piece = poly::intersection(&self.area, &tile_rect(bbox));
                    let drilled = if near.is_empty() || piece.is_empty() {
                        piece
                    } else {
                        poly::difference(&piece, &near)
                    };
                    let mut mesh = Mesh::default();
                    mesh.prism(&drilled, 0.0, None, false);
                    mesh.prism(&drilled, top, None, true);
                    for hole in &walls {
                        if let Some(ring) = hole.first() {
                            mesh.hole_wall(ring, 0.0, top);
                        }
                    }
                    mesh
                });
                (!mesh.is_empty()).then_some((Some(tile), mesh))
            })
            .collect();
        out.push((None, edge));
        out
    }
}

/// The jobs of a board and the layers whose features they need (with their
/// curve tolerance).
fn plan(
    levels: &Levels,
    stack: &[CopperLayer],
    options: &BoardOptions,
) -> (Vec<Job>, Vec<(Layer, f64)>) {
    let tolerance = options.tolerance.max(100.0);
    // Printing is coarser than etching: silkscreen and paste curves need
    // less detail.
    let coarse = tolerance * 4.0;
    let mut sides = vec![Side::Top];
    if levels.copper_layers >= 2 {
        sides.push(Side::Bottom);
    }
    let mut jobs = vec![Job::Body];
    let mut layers = Vec::new();
    if options.body_only {
        return (jobs, layers);
    }
    for &side in &sides {
        let mask = match side {
            Side::Top => levels.top_mask > 0.0,
            Side::Bottom => levels.bottom_mask > 0.0,
        };
        jobs.push(Job::Copper(side));
        if mask {
            jobs.push(Job::Mask(side));
        }
        jobs.extend([Job::Silk(side), Job::Paste(side)]);
        layers.extend([
            (Layer::Copper(copper_of(side)), tolerance),
            (Layer::SolderMask(side), tolerance),
            (Layer::Silkscreen(side), coarse),
            (Layer::Paste(side), coarse),
        ]);
    }
    if options.inner {
        for (index, layer) in stack.iter().enumerate() {
            if matches!(layer, CopperLayer::Inner(_)) {
                jobs.push(Job::Inner(index, *layer));
                layers.push((Layer::Copper(*layer), tolerance));
            }
        }
    }
    (jobs, layers)
}

/// The holes by the copper layers they reach.
struct HoleSets<'h> {
    holes: &'h [Hole],
    polygons: &'h Polygons,
    /// Index of the last copper layer.
    last: usize,
    /// The holes reaching each copper layer a job draws.
    clips: HashMap<usize, Clip>,
}

impl<'h> HoleSets<'h> {
    fn new(holes: &'h [Hole], polygons: &'h Polygons, jobs: &[Job], levels: &Levels) -> Self {
        let last = usize::from(levels.copper_layers.saturating_sub(1));
        let mut sets = Self {
            holes,
            polygons,
            last,
            clips: HashMap::new(),
        };
        let mut needed: Vec<usize> = vec![0, last];
        needed.extend(jobs.iter().filter_map(|job| match job {
            Job::Inner(index, _) => Some(*index),
            _ => None,
        }));
        needed.sort_unstable();
        needed.dedup();
        sets.clips = needed
            .par_iter()
            .map(|&index| (index, Clip::new(sets.reaching(index))))
            .collect();
        sets
    }

    /// The holes that reach the copper layer `index`.
    fn reaching(&self, index: usize) -> Polygons {
        self.holes
            .iter()
            .zip(self.polygons)
            .filter(|(hole, _)| hole.span.0 <= index && index <= hole.span.1)
            .map(|(_, polygon)| polygon.clone())
            .collect()
    }

    /// The holes through the whole board.
    fn through(&self) -> Polygons {
        self.holes
            .iter()
            .zip(self.polygons)
            .filter(|(hole, _)| hole.span == (0, self.last))
            .map(|(_, polygon)| polygon.clone())
            .collect()
    }
}

/// Builds the 3D board.
#[must_use]
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the layers of the board"
)]
pub fn build(pcb: &Pcb, resolve: Resolver<'_>, options: &BoardOptions) -> Board3d {
    let tolerance = options.tolerance.max(100.0);
    let art = BoardArt::new(pcb, options.art, resolve);
    let levels = Levels::of(&pcb.stackup);
    let mut warnings = Vec::new();
    let area = board_area(pcb, &art, &mut warnings);
    let mut holes = drill::holes(pcb);
    if options.body_only {
        // Vias and small holes do not matter for the enclosure check.
        holes.retain(|hole| hole.diameter >= 0.9e6);
    }
    let hole_polygons: Polygons = holes
        .iter()
        .map(|hole| vec![hole_polygon(hole, tolerance)])
        .collect();
    let (jobs, wanted) = plan(&levels, art.stack(), options);
    let sets = HoleSets::new(&holes, &hole_polygons, &jobs, &levels);
    // The features of every layer (the text resolver is not thread-safe,
    // so they are collected first), then their polygons in parallel.
    let features: Vec<(Layer, f64, Vec<Feature>)> = wanted
        .into_iter()
        .map(|(layer, tol)| (layer, tol, art.features(layer)))
        .collect();
    drop(art);
    let polygons: Vec<(Layer, Polygons)> = features
        .par_iter()
        .map(|(layer, tol, features)| {
            let mut out = Vec::new();
            for feature in features {
                feature_polygons(feature, *tol, &mut out);
            }
            (*layer, out)
        })
        .collect();
    // Mask openings plus holes cut the mask and the silkscreen.
    let openings: Vec<(Side, Clip)> = [Side::Top, Side::Bottom]
        .par_iter()
        .map(|&side| {
            let mut cut = polygons
                .iter()
                .find(|(layer, _)| *layer == Layer::SolderMask(side))
                .map_or_else(Vec::new, |(_, p)| p.clone());
            cut.extend(sets.reaching(match side {
                Side::Top => 0,
                Side::Bottom => sets.last,
            }));
            (side, Clip::new(cut))
        })
        .collect();
    let (parts, flex_area) = flex_parts(pcb, &area);
    let inputs = Inputs {
        levels,
        board: Area::new(&area),
        area,
        holes: sets.through(),
        hole_clips: sets.clips,
        empty: Clip::new(Vec::new()),
        polygons,
        openings,
        flex: flex_area,
    };
    let grid = options.live.then(|| Grid::of(&inputs.area));
    let built: Vec<(Job, Vec<Tile>)> = jobs
        .par_iter()
        .map(|&job| {
            let meshes = match &grid {
                Some(grid) => inputs.live_meshes(job, grid),
                None => vec![(None, inputs.mesh(job))],
            };
            (job, meshes)
        })
        .collect();

    let mut body = Mesh::default();
    let mut layers = Vec::new();
    for (job, meshes) in built {
        let (kind, side, copper) = match job {
            Job::Body => {
                for (tile, mesh) in meshes {
                    match tile {
                        None => body = mesh,
                        Some(_) => layers.push(LayerMesh {
                            kind: LayerKind::Body,
                            side: None,
                            copper: None,
                            tile,
                            mesh,
                        }),
                    }
                }
                continue;
            }
            Job::Copper(side) => (LayerKind::Copper, Some(side), Some(copper_of(side))),
            Job::Mask(side) => (LayerKind::Mask, Some(side), None),
            Job::Silk(side) => (LayerKind::Silk, Some(side), None),
            Job::Paste(side) => (LayerKind::Paste, Some(side), None),
            Job::Inner(_, layer) => (LayerKind::Copper, None, Some(layer)),
        };
        for (tile, mesh) in meshes {
            // An empty copper layer stays (the view knows the layer); empty
            // tiles do not.
            if mesh.is_empty() && (kind != LayerKind::Copper || tile.is_some()) {
                continue;
            }
            layers.push(LayerMesh {
                kind,
                side,
                copper,
                tile,
                mesh,
            });
        }
    }

    let flex = flex_meshes(&parts, &inputs, &levels, &mut layers, options.live);

    let barrels = match &grid {
        // In the live view the plated walls come in tiles too.
        Some(grid) => {
            let mut own: std::collections::BTreeMap<u32, Vec<Hole>> =
                std::collections::BTreeMap::new();
            for hole in holes.iter().filter(|h| h.plated) {
                let tile = grid.tile_of(BBox::of(hole.start));
                own.entry(tile).or_default().push(hole.clone());
            }
            let tiles: Vec<(u32, Mesh)> = own
                .into_par_iter()
                .map(|(tile, holes)| (tile, barrels(&holes, &levels, tolerance)))
                .collect();
            for (tile, mesh) in tiles {
                layers.push(LayerMesh {
                    kind: LayerKind::Barrels,
                    side: None,
                    copper: None,
                    tile: Some(tile),
                    mesh,
                });
            }
            Mesh::default()
        }
        None => barrels(&holes, &levels, tolerance),
    };
    let mut bounds = body.bounds().unwrap_or([0.0; 6]);
    bounds[2] = levels.mask(Side::Bottom);
    bounds[5] = levels.mask(Side::Top);
    Board3d {
        levels,
        colors: colors(&pcb.stackup),
        area: inputs.area,
        holes,
        body,
        flex,
        layers,
        barrels,
        bounds,
        warnings,
    }
}

/// The flexible parts: a thin body in the middle of the board, and the
/// copper of their layers on its faces (the first layer on top, the last
/// below, others between), added to the meshes of their layers.
fn flex_meshes(
    parts: &[FlexPart],
    inputs: &Inputs,
    levels: &Levels,
    layers: &mut Vec<LayerMesh>,
    live: bool,
) -> Mesh {
    // In the live view the flexible copper is a tile of its own, without
    // normals like the rest of the layer.
    let tile = live.then_some(FLEX_TILE);
    let mut flex = Mesh::default();
    for part in parts {
        let drilled = poly::difference(&part.area, &inputs.holes);
        let (bottom, top) = part.faces(levels);
        flex.cap(&drilled, bottom, false);
        flex.cap(&drilled, top, true);
        flex.walls(&drilled, bottom, top);
        let count = part.layers.len();
        for (k, layer) in part.layers.iter().enumerate() {
            let copper = poly::intersection(&inputs.of_layer(Layer::Copper(*layer)), &part.area);
            if copper.is_empty() {
                continue;
            }
            let thickness = levels.top_copper.max(0.009);
            let mut mesh = if k + 1 == count && count > 1 {
                caps(&copper, bottom - thickness, false, Some(bottom))
            } else if k == 0 {
                caps(&copper, top + thickness, true, Some(top))
            } else {
                let z = top - (top - bottom) * k as f64 / (count - 1) as f64;
                let mut mesh = caps(&copper, z, true, None);
                mesh.append(&caps(&copper, z, false, None));
                mesh
            };
            if live {
                mesh.normals.clear();
            }
            // With the rest of the layer's copper (one mesh per layer).
            match layers
                .iter_mut()
                .find(|l| l.kind == LayerKind::Copper && l.copper == Some(*layer) && l.tile == tile)
            {
                Some(existing) => existing.mesh.append(&mesh),
                None => layers.push(LayerMesh {
                    kind: LayerKind::Copper,
                    side: match layer {
                        CopperLayer::Top => Some(Side::Top),
                        CopperLayer::Bottom => Some(Side::Bottom),
                        CopperLayer::Inner(_) => None,
                    },
                    copper: Some(*layer),
                    tile,
                    mesh,
                }),
            }
        }
    }
    flex
}

const fn copper_of(side: Side) -> CopperLayer {
    match side {
        Side::Top => CopperLayer::Top,
        Side::Bottom => CopperLayer::Bottom,
    }
}

/// Plated hole walls from the copper of the first to the copper of the last
/// layer the hole connects.
fn barrels(holes: &[Hole], levels: &Levels, tolerance: f64) -> Mesh {
    let mut mesh = Mesh::default();
    let last = usize::from(levels.copper_layers.saturating_sub(1));
    let height = |index: usize| -> f64 {
        if index == 0 {
            levels.copper(Side::Top)
        } else if index >= last {
            levels.copper(Side::Bottom)
        } else {
            levels.inner(index)
        }
    };
    for hole in holes.iter().filter(|h| h.plated) {
        // Slightly inside the drilled wall, so the laminate never shows
        // through.
        let r = mm(hole.diameter / 2.0) - 0.001;
        if r <= 0.0 {
            continue;
        }
        let a = [mm(hole.start.x), mm(hole.start.y)];
        let b = hole.end.map_or(a, |end| [mm(end.x), mm(end.y)]);
        let (z0, z1) = (height(hole.span.1), height(hole.span.0));
        let segments = circle_segments(r, mm(tolerance));
        mesh.tube(a, b, r, z0.min(z1), z0.max(z1), segments);
    }
    mesh
}

/// The bounding box of the board area in nanometres.
#[must_use]
pub fn area_bbox(area: &Polygons) -> BBox {
    area.iter()
        .filter_map(|polygon| polygon.first())
        .fold(BBox::EMPTY, |b, ring| b.union(BBox::of_points(ring)))
}

/// Area of polygons in mm².
#[must_use]
pub fn area_mm2(polygons: &Polygons) -> f64 {
    poly::area(polygons) / 1e12
}

/// `true` if `p` (nm) lies on the board area.
#[must_use]
pub fn on_board(area: &Polygons, p: V) -> bool {
    area.iter().any(|polygon| {
        let inside = |ring: &Vec<V>| point_in_ring(ring, p);
        polygon.first().is_some_and(inside) && !polygon.iter().skip(1).any(inside)
    })
}

fn point_in_ring(ring: &[V], p: V) -> bool {
    let mut inside = false;
    let n = ring.len();
    for i in 0..n {
        let (a, b) = (ring[i], ring[(i + n - 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
    }
    inside
}

/// Signed area of a ring (positive counter-clockwise), in nm².
#[must_use]
pub fn ring_area(ring: &[V]) -> f64 {
    geom::signed_area2(ring) / 2.0
}

#[cfg(test)]
mod flex_tests {
    use super::*;
    use ew_model::document::Document;

    #[test]
    fn the_flexible_strip_is_thin_and_in_the_middle() {
        let project = ew_synth::rigidflex::generate(7);
        let pcb = project
            .documents
            .values()
            .find_map(|d| match d {
                Document::Pcb(pcb) => Some(pcb),
                _ => None,
            })
            .unwrap();
        let built = build(pcb, &|text: &str| text.to_owned(), &BoardOptions::default());
        let [_, _, z0, _, _, z1] = built.flex.bounds().unwrap();
        let middle = built.levels.body_top / 2.0;
        assert!((z1 - z0 - 0.12).abs() < 1e-6, "{z0} {z1}");
        assert!((f64::midpoint(z0, z1) - middle).abs() < 1e-6);
        // The rigid body leaves the strip out: its x range has a gap.
        let [x0, _, _, x1, _, _] = built.flex.bounds().unwrap();
        assert!(
            (x0 - 25.0).abs() < 1e-6 && (x1 - 55.0).abs() < 1e-6,
            "{x0} {x1}"
        );
    }
}
