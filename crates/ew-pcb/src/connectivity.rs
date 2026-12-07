//! Board connectivity: which copper touches, clusters of connected copper
//! per net, shorts and the unrouted connections (ratsnest).

use std::collections::HashMap;

use ew_model::id::Id;
use rayon::prelude::*;
use serde::Serialize;

use crate::geom::V;
use crate::items::{Board, ItemRef};

/// A union-find over item indices.
struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.parent[a.max(b)] = a.min(b);
        }
    }
}

/// An unrouted connection between two pieces of copper of one net.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Airwire {
    /// The net.
    pub net: Id,
    /// Start (on the first item).
    pub from: [f64; 2],
    /// End (on the second item).
    pub to: [f64; 2],
    /// The item at the start.
    pub from_item: ItemRef,
    /// The item at the end.
    pub to_item: ItemRef,
}

/// Two touching items of different nets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Short {
    /// First copper item (index).
    pub a: usize,
    /// Second copper item (index).
    pub b: usize,
    /// A shared copper layer bit.
    pub layer: u64,
}

/// For every copper item, the items it touches (compressed rows).
#[derive(Debug, Clone, Default)]
pub struct Touching {
    starts: Vec<u32>,
    items: Vec<u32>,
}

impl std::ops::Index<usize> for Touching {
    type Output = [u32];

    fn index(&self, item: usize) -> &[u32] {
        let (a, b) = (self.starts[item] as usize, self.starts[item + 1] as usize);
        &self.items[a..b]
    }
}

/// The connectivity of a board.
#[derive(Debug, Clone, Default)]
pub struct Connectivity {
    /// Cluster of every copper item.
    pub cluster: Vec<usize>,
    /// For every copper item: the other items it touches.
    pub touching: Touching,
    /// Touching items of different nets.
    pub shorts: Vec<Short>,
    /// Unrouted connections.
    pub airwires: Vec<Airwire>,
}

impl Connectivity {
    /// Number of unrouted connections of a net.
    #[must_use]
    pub fn unrouted(&self, net: Id) -> usize {
        self.airwires.iter().filter(|a| a.net == net).count()
    }
}

/// A touching pair: two items (`a < b`), a layer they share, and whether
/// they are different board objects (pieces of one arc track are not).
/// Two touching items and the copper layers they share; the top bit of the
/// layers marks two distinct items (not two pieces of one arc track). 16
/// bytes: a large board has millions of pairs.
type Pair = (u32, u32, u64);

/// The bit of a pair that marks distinct items (no board has 64 copper
/// layers).
const DISTINCT: u64 = 1 << 63;

/// What an analysis keeps for the next one of the same board: every item
/// with a fingerprint of its copper, and the touching pairs. Items whose
/// copper is unchanged keep their pairs; only the others are tested again.
#[derive(Debug, Clone, Default)]
pub struct Memory {
    keys: Vec<(ItemRef, u32)>,
    prints: Vec<u64>,
    pairs: Vec<Pair>,
}

/// The place of an item in the order the board builds its copper.
fn rank(key: &(ItemRef, u32)) -> (u8, u128, usize, u32) {
    let (item, piece) = key;
    match *item {
        ItemRef::Pad { footprint, index } => (0, footprint.as_u128(), index, *piece),
        ItemRef::Track { id } => (1, id.as_u128(), 0, *piece),
        ItemRef::Via { id } => (2, id.as_u128(), 0, *piece),
        ItemRef::Shape { id } => (3, id.as_u128(), 0, *piece),
        ItemRef::Zone { id, area } => (4, id.as_u128(), area, *piece),
    }
}

/// FNV-1a over 64-bit words.
struct Print(u64);

impl Print {
    const fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn word(&mut self, value: u64) {
        self.0 ^= value;
        self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
    }

    fn point(&mut self, p: V) {
        self.word(p.x.to_bits());
        self.word(p.y.to_bits());
    }
}

/// A fingerprint of the copper of an item: net, layers and shape.
fn fingerprint(item: &crate::items::CopperItem) -> u64 {
    use crate::geom::Core;
    let mut print = Print::new();
    print.word(item.net.map_or(0, |id| {
        let v = id.as_u128();
        (v as u64) ^ ((v >> 64) as u64)
    }));
    print.word(item.layers);
    print.word(item.shape.radius.to_bits());
    match &item.shape.core {
        Core::Point(p) => {
            print.word(1);
            print.point(*p);
        }
        Core::Segment(a, b) => {
            print.word(2);
            print.point(*a);
            print.point(*b);
        }
        Core::Poly(poly) => {
            print.word(3);
            for ring in poly.rings() {
                print.word(ring.len() as u64);
                for p in ring {
                    print.point(*p);
                }
            }
        }
    }
    for p in &item.anchors {
        print.point(*p);
    }
    print.0
}

/// The pairs of item `i` with the items near it (`j > i`, or every `j` that
/// `skip` does not exclude).
fn pairs_of(board: &Board<'_>, i: usize, skip: &dyn Fn(usize) -> bool) -> Vec<Pair> {
    let item = &board.copper[i];
    board
        .copper_near(item.bbox.grow(1.0))
        .filter_map(|j| {
            if j == i || skip(j) {
                return None;
            }
            let other = &board.copper[j];
            let shared = item.layers & other.layers;
            if shared == 0 {
                return None;
            }
            let (a, b) = (i.min(j) as u32, i.max(j) as u32);
            if item.item == other.item {
                // Pieces of one arc track.
                return Some((a, b, shared));
            }
            item.shape
                .touches(&other.shape)
                .then_some((a, b, shared | DISTINCT))
        })
        .collect()
}

/// Analyses the connectivity of a board.
#[must_use]
pub fn analyze(board: &Board<'_>) -> Connectivity {
    analyze_with(board, None).0
}

/// Analyses the connectivity of a board, reusing what an earlier analysis
/// of it found for the copper that did not change.
#[must_use]
#[allow(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "the steps of one analysis; indices of items and pairs"
)]
pub fn analyze_with(board: &Board<'_>, previous: Option<&Memory>) -> (Connectivity, Memory) {
    let n = board.copper.len();
    // Keys: the object and the number of the piece of it (the pieces of an
    // arc track follow each other).
    let mut keys: Vec<(ItemRef, u32)> = Vec::with_capacity(n);
    for (i, item) in board.copper.iter().enumerate() {
        let piece = match keys.last() {
            Some((last, k)) if i > 0 && *last == item.item => k + 1,
            _ => 0,
        };
        keys.push((item.item, piece));
    }
    let prints: Vec<u64> = board.copper.par_iter().map(fingerprint).collect();
    // Items unchanged since the earlier analysis: their old index. Both
    // lists are in the order the board builds its copper (by kind, then by
    // id), so one pass matches them; an item out of that order is only
    // tested again.
    let mut old: Vec<Option<u32>> = vec![None; n];
    if let Some(memory) = previous {
        let (mut i, mut j) = (0, 0);
        while i < n && j < memory.keys.len() {
            match rank(&keys[i]).cmp(&rank(&memory.keys[j])) {
                std::cmp::Ordering::Less => i += 1,
                std::cmp::Ordering::Greater => j += 1,
                std::cmp::Ordering::Equal => {
                    if keys[i] == memory.keys[j] && prints[i] == memory.prints[j] {
                        old[i] = Some(j as u32);
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
    }
    let mut pairs: Vec<Pair> = Vec::new();
    if let Some(memory) = previous {
        let mut new_of_old = vec![u32::MAX; memory.prints.len()];
        for (i, o) in old.iter().enumerate() {
            if let Some(o) = o {
                new_of_old[*o as usize] = i as u32;
            }
        }
        for &(a, b, shared) in &memory.pairs {
            let (na, nb) = (new_of_old[a as usize], new_of_old[b as usize]);
            if na != u32::MAX && nb != u32::MAX {
                pairs.push((na.min(nb), na.max(nb), shared));
            }
        }
    }
    // Changed and new items: tested against everything near them. A pair of
    // two changed items is found from the lower one.
    let changed: Vec<usize> = (0..n).filter(|i| old[*i].is_none()).collect();
    let is_changed = |j: usize| old[j].is_none();
    let fresh: Vec<Pair> = changed
        .par_iter()
        .flat_map_iter(|&i| pairs_of(board, i, &|j| is_changed(j) && j < i))
        .collect();
    if pairs.is_empty() {
        pairs = fresh;
    } else {
        pairs.extend(fresh);
    }

    let mut sets = Sets::new(n);
    let mut degree = vec![0_u32; n + 1];
    let mut shorts = Vec::new();
    for &(i, j, bits) in &pairs {
        let (i, j) = (i as usize, j as usize);
        let shared = bits & !DISTINCT;
        if bits & DISTINCT == 0 {
            sets.join(i, j);
            continue;
        }
        degree[i] += 1;
        degree[j] += 1;
        match (board.copper[i].net, board.copper[j].net) {
            (Some(a), Some(b)) if a == b => sets.join(i, j),
            (Some(_), Some(_)) => shorts.push(Short {
                a: i,
                b: j,
                layer: shared & shared.wrapping_neg(),
            }),
            _ => {}
        }
    }
    // Compressed rows of touching items.
    let mut starts = vec![0_u32; n + 1];
    for i in 0..n {
        starts[i + 1] = starts[i] + degree[i];
    }
    let mut fill = starts.clone();
    let mut items = vec![0_u32; starts[n] as usize];
    for &(i, j, bits) in &pairs {
        if bits & DISTINCT == 0 {
            continue;
        }
        items[fill[i as usize] as usize] = j;
        fill[i as usize] += 1;
        items[fill[j as usize] as usize] = i;
        fill[j as usize] += 1;
    }
    let cluster: Vec<usize> = (0..n).map(|i| sets.find(i)).collect();
    let airwires = ratsnest(board, &cluster);
    let memory = Memory {
        keys,
        prints,
        pairs,
    };
    (
        Connectivity {
            cluster,
            touching: Touching { starts, items },
            shorts,
            airwires,
        },
        memory,
    )
}

/// The minimum spanning tree between the clusters of every net that
/// contain pads.
fn ratsnest(board: &Board<'_>, cluster: &[usize]) -> Vec<Airwire> {
    let n = board.copper.len();
    // Clusters with pads, then the nets with more than one of them: only
    // those need anchors.
    let mut has_pad = vec![false; n];
    for (index, item) in board.copper.iter().enumerate() {
        if item.net.is_some() && matches!(item.item, ItemRef::Pad { .. }) {
            has_pad[cluster[index]] = true;
        }
    }
    let mut first: HashMap<Id, usize> = HashMap::new();
    let mut split: std::collections::HashSet<Id> = std::collections::HashSet::new();
    for (index, item) in board.copper.iter().enumerate() {
        let Some(net) = item.net else {
            continue;
        };
        let root = cluster[index];
        if !has_pad[root] {
            continue;
        }
        let seen = *first.entry(net).or_insert(root);
        if seen != root {
            split.insert(net);
        }
    }
    if split.is_empty() {
        return Vec::new();
    }
    // net → cluster → anchors (point, item)
    let mut nets: HashMap<Id, HashMap<usize, Vec<(V, ItemRef)>>> = HashMap::new();
    for (index, item) in board.copper.iter().enumerate() {
        let Some(net) = item.net.filter(|net| split.contains(net)) else {
            continue;
        };
        let anchors = nets
            .entry(net)
            .or_default()
            .entry(cluster[index])
            .or_default();
        anchors.extend(item.anchors.iter().map(|p| (*p, item.item)));
    }
    let mut airwires = Vec::new();
    let mut order: Vec<Id> = nets.keys().copied().collect();
    order.sort();
    for net in order {
        let clusters = &nets[&net];
        let mut groups: Vec<&Vec<(V, ItemRef)>> = clusters
            .iter()
            .filter(|(root, anchors)| has_pad[**root] && !anchors.is_empty())
            .map(|(_, anchors)| anchors)
            .collect();
        if groups.len() < 2 {
            continue;
        }
        groups.sort_by(|a, b| {
            let (pa, pb) = (a[0].0, b[0].0);
            pa.x.total_cmp(&pb.x).then(pa.y.total_cmp(&pb.y))
        });
        airwires.extend(spanning_tree(net, &groups));
    }
    airwires
}

/// Prim's algorithm over clusters: the anchors of the tree keep, for every
/// other anchor, the nearest tree anchor.
fn spanning_tree(net: Id, groups: &[&Vec<(V, ItemRef)>]) -> Vec<Airwire> {
    struct Anchor {
        group: usize,
        at: V,
        item: ItemRef,
        best: f64,
        from: usize,
    }
    let mut anchors: Vec<Anchor> = groups
        .iter()
        .enumerate()
        .flat_map(|(group, list)| {
            list.iter().map(move |(at, item)| Anchor {
                group,
                at: *at,
                item: *item,
                best: f64::INFINITY,
                from: usize::MAX,
            })
        })
        .collect();
    let mut in_tree = vec![false; groups.len()];
    let mut wires = Vec::new();
    in_tree[0] = true;
    let mut fresh: Vec<usize> = (0..anchors.len())
        .filter(|i| anchors[*i].group == 0)
        .collect();
    for _ in 1..groups.len() {
        // Update the distances to the anchors that just joined the tree.
        for &t in &fresh {
            let at = anchors[t].at;
            for (index, anchor) in anchors.iter_mut().enumerate() {
                if in_tree[anchor.group] || index == t {
                    continue;
                }
                let d = anchor.at.dist(at);
                if d < anchor.best {
                    anchor.best = d;
                    anchor.from = t;
                }
            }
        }
        let closest = anchors
            .iter()
            .enumerate()
            .filter(|(_, a)| !in_tree[a.group])
            .min_by(|(_, a), (_, b)| a.best.total_cmp(&b.best))
            .map(|(index, _)| index);
        let Some(chosen) = closest else {
            break;
        };
        let group = anchors[chosen].group;
        let from = &anchors[anchors[chosen].from];
        wires.push(Airwire {
            net,
            from: from.at.pair(),
            to: anchors[chosen].at.pair(),
            from_item: from.item,
            to_item: anchors[chosen].item,
        });
        in_tree[group] = true;
        fresh = (0..anchors.len())
            .filter(|i| anchors[*i].group == group)
            .collect();
    }
    wires
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::items::Board;
    use ew_model::layer::{CopperLayer, Layer, LayerSpec};
    use ew_model::pcb::{
        FootprintInstance, Net, Pad, PadKind, PadShape, Pcb, STANDARD_THICKNESS, Stackup, Track,
        Via,
    };
    use ew_model::units::{Angle, Point, Size, mm, um};

    pub(crate) fn pad(number: &str, at: Point, net: Option<Id>) -> Pad {
        Pad {
            id: Id::random(),
            number: number.into(),
            net,
            kind: PadKind::Smd,
            shape: PadShape::Rect,
            at,
            rotation: Angle::ZERO,
            size: Size::new(mm(1), mm(1)),
            drill: None,
            layers: vec![
                LayerSpec::Layer(Layer::TOP_COPPER),
                LayerSpec::Layer(Layer::SolderMask(ew_model::layer::Side::Top)),
            ],
            clearance: None,
            mask_margin: None,
            paste_margin: None,
            stack: Vec::new(),
        }
    }

    pub(crate) fn board_with(pads: Vec<(Point, Option<Id>)>) -> Pcb {
        let mut pcb = Pcb::new(Id::random(), "B", Stackup::standard(2, STANDARD_THICKNESS));
        let fp = FootprintInstance {
            id: Id::random(),
            component: None,
            footprint: "X".into(),
            designator: "U1".into(),
            value: String::new(),
            at: Point::ORIGIN,
            rotation: Angle::ZERO,
            side: ew_model::layer::Side::Top,
            locked: false,
            pads: pads
                .into_iter()
                .enumerate()
                .map(|(i, (at, net))| pad(&(i + 1).to_string(), at, net))
                .collect(),
            graphics: Vec::new(),
            texts: Vec::new(),
            models: Vec::new(),
            properties: std::collections::BTreeMap::default(),
            attributes: ew_model::pcb::FootprintAttributes::default(),
            keepouts: Vec::new(),
            net_ties: Vec::new(),
        };
        pcb.footprints.insert(fp);
        pcb
    }

    pub(crate) fn track(net: Id, a: Point, b: Point, layer: CopperLayer) -> Track {
        Track {
            id: Id::random(),
            layer,
            net: Some(net),
            width: um(250),
            start: a,
            end: b,
            mid: None,
            locked: false,
        }
    }

    #[test]
    fn unrouted_pads_get_a_spanning_tree() {
        let gnd = Id::random();
        let pcb = board_with(vec![
            (Point::mm(0, 0), Some(gnd)),
            (Point::mm(10, 0), Some(gnd)),
            (Point::mm(20, 0), Some(gnd)),
            (Point::mm(0, 10), None),
        ]);
        let board = Board::new(&pcb);
        let c = analyze(&board);
        assert_eq!(c.airwires.len(), 2);
        let total: f64 = c
            .airwires
            .iter()
            .map(|a| V::new(a.from[0], a.from[1]).dist(V::new(a.to[0], a.to[1])))
            .sum();
        assert!((total - 20e6).abs() < 1.0, "{total}");
    }

    #[test]
    fn tracks_and_vias_connect_pads() {
        let gnd = Id::random();
        let vcc = Id::random();
        let mut pcb = board_with(vec![
            (Point::mm(0, 0), Some(gnd)),
            (Point::mm(10, 0), Some(gnd)),
            (Point::mm(20, 0), Some(gnd)),
            (Point::mm(0, 5), Some(vcc)),
        ]);
        pcb.nets.insert(Net {
            id: gnd,
            name: "GND".into(),
            class: String::new(),
        });
        // Pad 1 → pad 2 on top.
        pcb.tracks.insert(track(
            gnd,
            Point::mm(0, 0),
            Point::mm(10, 0),
            CopperLayer::Top,
        ));
        // Pad 2 → via → bottom → via → pad 3 can't connect: pad 3 is SMD on
        // top, so the track on the bottom ends at a via next to it.
        pcb.tracks.insert(track(
            gnd,
            Point::mm(10, 0),
            Point::mm(15, 0),
            CopperLayer::Top,
        ));
        pcb.vias.insert(Via {
            id: Id::random(),
            at: Point::mm(15, 0),
            diameter: um(600),
            drill: um(300),
            net: Some(gnd),
            from: CopperLayer::Top,
            to: CopperLayer::Bottom,
            micro: false,
            fill: None,
            locked: false,
        });
        pcb.tracks.insert(track(
            gnd,
            Point::mm(15, 0),
            Point::mm(20, 0),
            CopperLayer::Bottom,
        ));
        let board = Board::new(&pcb);
        let c = analyze(&board);
        // Pad 3 is still unrouted: the airwire runs from the nearest anchor
        // of the routed cluster (the bottom track's end) to the pad.
        assert_eq!(c.airwires.len(), 1);
        let wire = &c.airwires[0];
        assert!(V::new(wire.from[0], wire.from[1]).dist(V::new(20e6, 0.0)) < 1.0);
        assert_eq!(c.shorts.len(), 0);
        // A track of another net across pad 2 is a short.
        pcb.tracks.insert(track(
            vcc,
            Point::mm(10, -2),
            Point::mm(10, 5),
            CopperLayer::Top,
        ));
        let board = Board::new(&pcb);
        assert_eq!(analyze(&board).shorts.len(), 3, "pad 2 and both GND tracks");
    }
}
