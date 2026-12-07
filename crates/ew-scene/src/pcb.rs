//! Board scenes.

use std::collections::{BTreeSet, HashMap};

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer, LayerSpec, Side};
use ew_model::pcb::{FootprintInstance, FootprintTextKind, Pad, PadShape, Pcb, StackupLayer};
use ew_model::project::Units;
use ew_model::units::{Point, Rect};

use crate::Options;
use crate::builder::{Header, LayerDef, MESH_HATCH, NONE, ObjType, Scene, SceneBuilder};
use crate::draw::{self, Paint};
use crate::geom::{self, BBox, P, Xform};
use crate::text::{self, TextItem};

/// Key of the drill-hole layer.
pub const HOLES: &str = "holes";

/// Panel order of a board layer.
fn panel_rank(layer: Layer, stack: &[CopperLayer]) -> (u8, u32) {
    let side = |side: Side| u32::from(side == Side::Bottom);
    match layer {
        Layer::Copper(copper) => (
            0,
            stack
                .iter()
                .position(|own| *own == copper)
                .and_then(|i| u32::try_from(i).ok())
                .unwrap_or(u32::MAX),
        ),
        Layer::Silkscreen(s) => (1, side(s)),
        Layer::SolderMask(s) => (2, side(s)),
        Layer::Paste(s) => (3, side(s)),
        Layer::Adhesive(s) => (4, side(s)),
        Layer::Fabrication(s) => (5, side(s)),
        Layer::Courtyard(s) => (6, side(s)),
        Layer::Outline => (7, 0),
        Layer::Mechanical(n) => (8, u32::from(n)),
        Layer::User(n) => (9, u32::from(n)),
    }
}

/// Group name, draw order in the top view and default visibility.
fn layer_style(layer: Layer) -> (&'static str, i32, bool) {
    let sided = |side: Side, top: i32, bottom: i32| if side == Side::Top { top } else { bottom };
    match layer {
        Layer::Copper(copper) => {
            let z = match copper {
                CopperLayer::Top => 300,
                CopperLayer::Bottom => 100,
                CopperLayer::Inner(n) => 200 - i32::from(n),
            };
            ("copper", z, true)
        }
        Layer::Silkscreen(s) => ("silkscreen", sided(s, 404, 6), true),
        Layer::SolderMask(s) => ("solderMask", sided(s, 401, 3), false),
        Layer::Paste(s) => ("paste", sided(s, 402, 2), false),
        Layer::Adhesive(s) => ("adhesive", sided(s, 403, 1), false),
        Layer::Fabrication(s) => ("fabrication", sided(s, 405, 5), true),
        Layer::Courtyard(s) => ("courtyard", sided(s, 406, 4), true),
        Layer::Outline => ("outline", 500, true),
        Layer::Mechanical(n) => ("mechanical", 600 + i32::from(n), true),
        Layer::User(n) => ("user", 700 + i32::from(n), true),
    }
}

struct BoardLayers {
    map: HashMap<Layer, usize>,
    stack: Vec<CopperLayer>,
    holes: usize,
}

impl BoardLayers {
    fn new(b: &mut SceneBuilder, pcb: &Pcb) -> Self {
        let stack: Vec<CopperLayer> = pcb.stackup.copper_layers().collect();
        let names: HashMap<CopperLayer, String> = pcb
            .stackup
            .layers
            .iter()
            .filter_map(|layer| match layer {
                StackupLayer::Copper { layer, name, .. } if !name.is_empty() => {
                    Some((*layer, name.clone()))
                }
                _ => None,
            })
            .collect();
        let mut used: BTreeSet<Layer> = BTreeSet::new();
        used.extend(stack.iter().map(|copper| Layer::Copper(*copper)));
        for side in [Side::Top, Side::Bottom] {
            used.extend([
                Layer::Silkscreen(side),
                Layer::SolderMask(side),
                Layer::Paste(side),
                Layer::Fabrication(side),
                Layer::Courtyard(side),
            ]);
        }
        used.insert(Layer::Outline);
        let copper_count = pcb.stackup.copper_count();
        let mut note = |layer: Layer| {
            if !layer.is_copper() {
                used.insert(layer);
            }
        };
        for shape in &pcb.shapes {
            note(shape.layer);
        }
        for text in &pcb.texts {
            note(text.layer);
        }
        for fp in &pcb.footprints {
            let flip = |layer: Layer| {
                if fp.side == Side::Bottom {
                    layer.flipped(copper_count)
                } else {
                    layer
                }
            };
            for graphic in &fp.graphics {
                note(flip(graphic.layer));
            }
            for text in &fp.texts {
                note(flip(text.layer));
            }
        }
        let mut ordered: Vec<Layer> = used.into_iter().collect();
        ordered.sort_by_key(|layer| panel_rank(*layer, &stack));
        let mut map = HashMap::new();
        for layer in ordered {
            let (group, z, visible) = layer_style(layer);
            let name = match layer {
                Layer::Copper(copper) => names.get(&copper).cloned(),
                _ => None,
            };
            let index = b.layer(LayerDef {
                key: layer.to_string(),
                group,
                side: layer.side().map(Side::as_str),
                name,
                z,
                visible,
            });
            map.insert(layer, index);
        }
        let holes = b.layer(LayerDef {
            key: HOLES.to_owned(),
            group: "holes",
            side: None,
            name: None,
            z: 1000,
            visible: true,
        });
        Self { map, stack, holes }
    }

    fn get(&self, layer: Layer) -> Option<usize> {
        self.map.get(&layer).copied()
    }

    fn copper(&self, copper: CopperLayer) -> Option<usize> {
        self.get(Layer::Copper(copper))
    }

    /// Copper layers from `from` to `to` (inclusive, in stack order).
    fn copper_span(&self, from: CopperLayer, to: CopperLayer) -> Vec<usize> {
        let index = |layer: CopperLayer| self.stack.iter().position(|own| *own == layer);
        let (Some(a), Some(b)) = (index(from), index(to)) else {
            return Vec::new();
        };
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        self.stack[a..=b]
            .iter()
            .filter_map(|copper| self.copper(*copper))
            .collect()
    }

    /// Scene layers selected by a pad layer spec.
    fn pad_layers(&self, spec: LayerSpec, flip: &dyn Fn(Layer) -> Layer) -> Vec<(usize, Layer)> {
        let pick = |layers: Vec<Layer>| -> Vec<(usize, Layer)> {
            layers
                .into_iter()
                .filter_map(|layer| self.get(layer).map(|index| (index, layer)))
                .collect()
        };
        match spec {
            LayerSpec::Layer(layer) => pick(vec![flip(layer)]),
            LayerSpec::AllCopper => pick(self.stack.iter().map(|c| Layer::Copper(*c)).collect()),
            LayerSpec::AllMask => pick(vec![
                Layer::SolderMask(Side::Top),
                Layer::SolderMask(Side::Bottom),
            ]),
            LayerSpec::AllPaste => pick(vec![Layer::Paste(Side::Top), Layer::Paste(Side::Bottom)]),
        }
    }
}

fn rect_bounds(rect: Rect) -> [i64; 4] {
    [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
}

/// The home view: the board outline and the parts (local coordinates
/// around `origin`), so parts placed beside the board are in sight.
fn home_view(outline: Rect, parts: BBox, origin: P) -> [i64; 4] {
    let [x0, y0, x1, y1] = rect_bounds(outline);
    if parts.is_empty() {
        return [x0, y0, x1, y1];
    }
    #[allow(clippy::cast_possible_truncation, reason = "board coordinates")]
    let abs = |v: f64, o: f64| (v + o).round() as i64;
    [
        x0.min(abs(parts.min_x, origin.x)),
        y0.min(abs(parts.min_y, origin.y)),
        x1.max(abs(parts.max_x, origin.x)),
        y1.max(abs(parts.max_y, origin.y)),
    ]
}

fn resolve(options: &Options<'_>, text: &str) -> String {
    if text.contains("${") {
        (options.resolve)(text)
    } else {
        text.to_owned()
    }
}

/// Builds the scene of a board.
pub fn build(pcb: &Pcb, grid: i64, units: Units, options: &Options<'_>) -> Scene {
    let (b, header) = draw_board(pcb, grid, units, options, false);
    b.finish(header)
}

/// The vector drawing of a board as the viewer shows it.
pub fn plot(pcb: &Pcb, units: Units, options: &Options<'_>) -> crate::plot::Plot {
    let (b, header) = draw_board(pcb, 0, units, options, true);
    b.plot(header)
}

/// The copper of a zone (its fill, or a hatch while unfilled) and its
/// outline (none for a filled teardrop).
fn draw_zone(
    b: &mut SceneBuilder,
    layers: &BoardLayers,
    zone: &ew_model::pcb::Zone,
    obj: u32,
    local: &dyn Fn(Point) -> P,
) {
    let outline: Vec<P> = zone.outline.iter().map(|p| local(*p)).collect();
    let holes: Vec<Vec<P>> = zone
        .holes
        .iter()
        .map(|hole| hole.iter().map(|p| local(*p)).collect())
        .collect();
    for copper in &zone.layers {
        let Some(layer) = layers.copper(*copper) else {
            continue;
        };
        // A filled zone shows its copper; an unfilled one is hatched.
        let mut filled = false;
        for area in zone.filled.iter().filter(|area| area.layer == *copper) {
            let points: Vec<P> = area.points.iter().map(|p| local(*p)).collect();
            let holes: Vec<Vec<P>> = area
                .holes
                .iter()
                .map(|hole| hole.iter().map(|p| local(*p)).collect())
                .collect();
            b.polygon(layer, obj, &points, &holes, 0);
            filled = true;
        }
        if !filled {
            b.polygon(layer, obj, &outline, &holes, MESH_HATCH);
        }
        // Teardrops are part of their track: no outline of their own.
        if zone.teardrop && filled {
            continue;
        }
        b.polyline(layer, obj, &outline, true, 0.0);
        for hole in &holes {
            b.polyline(layer, obj, hole, true, 0.0);
        }
    }
}

/// The flexible part of a rigid-flex board: hatched, on a layer of its own
/// (it is no copper).
fn draw_flex(
    b: &mut SceneBuilder,
    zone: &ew_model::pcb::Zone,
    obj: u32,
    local: &dyn Fn(Point) -> P,
) {
    let layer = b.layer(LayerDef {
        key: "flex".to_owned(),
        group: "flex",
        side: None,
        name: None,
        z: 1040,
        visible: true,
    });
    let outline: Vec<P> = zone.outline.iter().map(|p| local(*p)).collect();
    let holes: Vec<Vec<P>> = zone
        .holes
        .iter()
        .map(|hole| hole.iter().map(|p| local(*p)).collect())
        .collect();
    b.polygon(layer, obj, &outline, &holes, MESH_HATCH);
    b.polyline(layer, obj, &outline, true, 0.0);
    for hole in &holes {
        b.polyline(layer, obj, hole, true, 0.0);
    }
}

/// The groups of the board with the members that still exist (two or more).
fn groups_of(pcb: &Pcb) -> Vec<Vec<Id>> {
    let exists = |id: &Id| {
        pcb.footprints.contains(*id)
            || pcb.tracks.contains(*id)
            || pcb.vias.contains(*id)
            || pcb.zones.contains(*id)
            || pcb.texts.contains(*id)
            || pcb.shapes.contains(*id)
            || pcb.dimensions.contains(*id)
            || pcb.rooms.contains(*id)
    };
    pcb.groups
        .iter()
        .map(|group| {
            group
                .members
                .iter()
                .copied()
                .filter(exists)
                .collect::<Vec<_>>()
        })
        .filter(|members| members.len() > 1)
        .collect()
}

fn draw_board(
    pcb: &Pcb,
    grid: i64,
    units: Units,
    options: &Options<'_>,
    record: bool,
) -> (SceneBuilder, Header) {
    let outline = pcb.outline_bounds();
    let origin = outline.map_or(Point::ORIGIN, |r| {
        Point::new(r.min.x / 2 + r.max.x / 2, r.min.y / 2 + r.max.y / 2)
    });
    let origin_p = P::of(origin);
    let local = |p: Point| P::of(p).sub(origin_p);
    let mut b = SceneBuilder::new(origin_p).recording(record);
    let layers = BoardLayers::new(&mut b, pcb);

    let mut net_index: HashMap<Id, u32> = HashMap::new();
    let mut names = Vec::with_capacity(pcb.nets.len());
    for (index, net) in pcb.nets.iter().enumerate() {
        net_index.insert(net.id, u32::try_from(index).unwrap_or(NONE));
        names.push(net.name.clone());
    }
    b.set_nets(names);
    b.set_groups(groups_of(pcb));
    let net_of = |net: Option<Id>| net.and_then(|id| net_index.get(&id).copied());
    // Pad numbers and net names, shown on top of the copper when zoomed in
    // (not in prints).
    let name_layers = (!record).then(|| NameLayers::new(&mut b));
    let net_names: HashMap<Id, &str> = pcb
        .nets
        .iter()
        .map(|net| (net.id, short_net(&net.name)))
        .collect();
    let net_name = |net: Option<Id>| -> String {
        net.and_then(|id| net_names.get(&id).copied())
            .unwrap_or_default()
            .to_owned()
    };

    // Zones first: they are the largest objects and sit below everything
    // else on their layer.
    for zone in &pcb.zones {
        let obj = b.object(ObjType::Zone, zone.id, None, None);
        b.set_net(obj, net_of(zone.net));
        if zone.flex.is_some() {
            draw_flex(&mut b, zone, obj, &local);
        } else {
            draw_zone(&mut b, &layers, zone, obj, &local);
        }
    }

    graphics(&mut b, &layers, pcb, origin_p, options);
    dimensions(&mut b, &layers, pcb, origin_p, units);
    // Rooms are a help for placing, never printed.
    if !record {
        rooms(&mut b, pcb, origin_p);
    }

    // The parts, for the home view: parts placed beside the board (after
    // an update from the schematic) must be in sight.
    let mut parts = BBox::EMPTY;
    for fp in &pcb.footprints {
        let obj = b.next_object();
        let pads = footprint(
            &mut b,
            &layers,
            fp,
            origin_p,
            &net_of,
            options,
            pcb.stackup.copper_count(),
        );
        parts = parts.union(b.bbox(obj));
        if let Some(names) = &name_layers {
            names.pads(&mut b, fp, &pads, origin_p, &net_name);
        }
    }

    for track in &pcb.tracks {
        let Some(layer) = layers.copper(track.layer) else {
            continue;
        };
        let obj = b.object(ObjType::Track, track.id, None, None);
        b.set_net(obj, net_of(track.net));
        let (start, end) = (local(track.start), local(track.end));
        let width = track.width as f64;
        if let Some((center, radius, from, sweep)) = track
            .mid
            .and_then(|mid| geom::arc_through(start, local(mid), end))
        {
            b.arc(layer, obj, center, radius, from, sweep, width);
        } else {
            b.segment(layer, obj, start, end, width);
            if let Some(names) = &name_layers {
                let net = net_name(track.net);
                names.track(&mut b, track.layer, obj, start, end, width, &net);
            }
        }
    }

    for via in &pcb.vias {
        let obj = b.object(ObjType::Via, via.id, None, None);
        b.set_net(obj, net_of(via.net));
        let at = local(via.at);
        for layer in layers.copper_span(via.from, via.to) {
            b.circle(layer, obj, at, via.diameter as f64 / 2.0, 0.0);
        }
        b.circle(layers.holes, obj, at, via.drill as f64 / 2.0, 0.0);
    }

    let home = outline.map(|rect| home_view(rect, parts, origin_p));
    let header = Header {
        doc: pcb.id,
        kind: "pcb",
        name: pcb.name.clone(),
        page: None,
        home,
        grid,
    };
    (b, header)
}

/// A net name without its sheet path (`/Sensors/SDA` → `SDA`).
fn short_net(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

/// The layers with pad numbers and net names of each board side.
struct NameLayers {
    top: usize,
    bottom: usize,
}

impl NameLayers {
    fn new(b: &mut SceneBuilder) -> Self {
        let mut layer = |side: &'static str, z: i32| {
            b.layer(LayerDef {
                key: format!("names.{side}"),
                group: "names",
                side: Some(side),
                name: None,
                z,
                visible: true,
            })
        };
        Self {
            top: layer("top", 1100),
            bottom: layer("bottom", 1090),
        }
    }

    /// Number and net of each pad, as large as the pad allows, along its
    /// longer side; two lines when the pad has a net.
    fn pads(
        &self,
        b: &mut SceneBuilder,
        fp: &FootprintInstance,
        objects: &[u32],
        origin: P,
        net_name: &dyn Fn(Option<Id>) -> String,
    ) {
        let bottom = fp.side == Side::Bottom;
        let xf = Xform {
            offset: P::of(fp.at).sub(origin),
            angle: geom::radians(fp.rotation),
            mirror: bottom,
        };
        for (index, pad) in fp.pads.iter().enumerate() {
            let (on_top, on_bottom) = pad_sides(pad, bottom);
            let Some(obj) = objects.get(index).copied() else {
                continue;
            };
            if !on_top && !on_bottom {
                continue;
            }
            let rotation = geom::radians(pad.rotation);
            let center = xf.apply(P::of(pad.at));
            let (w, h) = (pad.size.w as f64, pad.size.h as f64);
            let (long, short) = (w.max(h), w.min(h));
            // Along the longer side of the pad.
            let turn = if h > w {
                std::f64::consts::FRAC_PI_2
            } else {
                0.0
            };
            // Readable (not upside down), so the number stays the upper line.
            let angle = geom::readable(xf.shape_angle(rotation + turn).to_degrees());
            let across = P::new(0.0, 1.0)
                .rotate(angle.to_radians())
                .scale(short * 0.22);
            let net = net_name(pad.net);
            let lines: Vec<(&str, P, f64)> = if net.is_empty() {
                vec![(pad.number.as_str(), center, short * 0.6)]
            } else {
                // The scene's y axis points up: the number is the upper line.
                vec![
                    (pad.number.as_str(), center.add(across), short * 0.36),
                    (net.as_str(), center.sub(across), short * 0.36),
                ]
            };
            for (text, at, height) in lines {
                let chars = text.chars().count().max(1) as f64;
                let size = height.min(long * 0.86 / (chars * text::ADVANCE));
                if text.is_empty() || size < 20_000.0 {
                    continue;
                }
                for (side, layer) in [(on_top, self.top), (on_bottom, self.bottom)] {
                    if !side {
                        continue;
                    }
                    let item = TextItem {
                        text: text.to_owned(),
                        at,
                        size,
                        rotation: angle,
                        h: 0,
                        v: 0,
                        flags: if layer == self.bottom {
                            text::MIRROR
                        } else {
                            0
                        },
                        obj,
                    };
                    b.text(layer, obj, text::upright(item));
                }
            }
        }
    }

    /// The net name in the middle of a straight track, if it fits.
    #[allow(clippy::too_many_arguments, reason = "one track")]
    fn track(
        &self,
        b: &mut SceneBuilder,
        layer: CopperLayer,
        obj: u32,
        start: P,
        end: P,
        width: f64,
        net: &str,
    ) {
        let target = match layer {
            CopperLayer::Top => self.top,
            CopperLayer::Bottom => self.bottom,
            CopperLayer::Inner(_) => return,
        };
        if net.is_empty() {
            return;
        }
        let length = end.sub(start).len();
        let size = width * 0.55;
        let span = net.chars().count() as f64 * text::ADVANCE * size;
        if size < 20_000.0 || span * 1.6 > length {
            return;
        }
        let d = end.sub(start);
        let item = TextItem {
            text: net.to_owned(),
            at: start.add(d.scale(0.5)),
            size,
            rotation: d.y.atan2(d.x).to_degrees(),
            h: 0,
            v: 0,
            flags: if target == self.bottom {
                text::MIRROR
            } else {
                0
            },
            obj,
        };
        b.text(target, obj, text::upright(item));
    }
}

/// Whether a pad has copper on the top and on the bottom of the board.
fn pad_sides(pad: &Pad, flipped: bool) -> (bool, bool) {
    let mut top = false;
    let mut bottom = false;
    for spec in &pad.layers {
        let (t, b) = match spec {
            LayerSpec::AllCopper => (true, true),
            LayerSpec::Layer(Layer::Copper(CopperLayer::Top)) => (true, false),
            LayerSpec::Layer(Layer::Copper(CopperLayer::Bottom)) => (false, true),
            _ => (false, false),
        };
        top |= t;
        bottom |= b;
    }
    if flipped {
        (bottom, top)
    } else {
        (top, bottom)
    }
}

/// Free shapes and texts of the board.
fn graphics(
    b: &mut SceneBuilder,
    layers: &BoardLayers,
    pcb: &Pcb,
    origin: P,
    options: &Options<'_>,
) {
    for shape in &pcb.shapes {
        let Some(layer) = layers.get(shape.layer) else {
            continue;
        };
        let obj = b.object(ObjType::BoardShape, shape.id, None, None);
        draw::geometry(
            b,
            obj,
            &shape.geometry,
            Paint::board(layer, shape.width as f64, shape.filled),
            &Xform::translate(origin.scale(-1.0)),
        );
    }
    for text in &pcb.texts {
        let Some(layer) = layers.get(text.layer) else {
            continue;
        };
        let obj = b.object(ObjType::BoardText, text.id, None, None);
        let mut item = TextItem::styled(
            resolve(options, &text.text),
            P::of(text.at).sub(origin),
            text.rotation.degrees(),
            &text.style,
            obj,
        );
        if text.mirrored {
            item.flags |= text::MIRROR;
        }
        b.text(layer, obj, item);
    }
}

/// Rooms: their outline and name on a layer of their own.
fn rooms(builder: &mut SceneBuilder, pcb: &Pcb, origin: P) {
    if pcb.rooms.is_empty() {
        return;
    }
    let layer = builder.layer(LayerDef {
        key: "rooms".to_owned(),
        group: "rooms",
        side: None,
        name: None,
        z: 1050,
        visible: true,
    });
    for room in &pcb.rooms {
        if room.outline.len() < 2 {
            continue;
        }
        let obj = builder.object(ObjType::Room, room.id, None, None);
        let corners = room.outline.len();
        for index in 0..corners {
            let from = P::of(room.outline[index]).sub(origin);
            let to = P::of(room.outline[(index + 1) % corners]).sub(origin);
            builder.segment(layer, obj, from, to, 150_000.0);
        }
        // The name inside the top left corner, as large as the room allows.
        let Some(area) = Rect::from_points(room.outline.iter().copied()) else {
            continue;
        };
        let size = room.label_size();
        let style = ew_model::text::TextStyle {
            size: size.round() as i64,
            thickness: (size / 8.0).round() as i64,
            ..ew_model::text::TextStyle::board()
        }
        .aligned(ew_model::text::HAlign::Left, ew_model::text::VAlign::Top);
        let at = P::of(Point::new(area.min.x, area.max.y))
            .sub(origin)
            .add(P::new(size * 0.5, -size * 0.5));
        builder.text(
            layer,
            obj,
            TextItem::styled(room.name.clone(), at, 0.0, &style, obj),
        );
    }
}

/// Dimensions and leaders: their lines and text, as one object each.
fn dimensions(b: &mut SceneBuilder, layers: &BoardLayers, pcb: &Pcb, origin: P, units: Units) {
    for dim in &pcb.dimensions {
        let Some(layer) = layers.get(dim.layer) else {
            continue;
        };
        let obj = b.object(ObjType::Dimension, dim.id, None, None);
        let drawing = ew_model::dimension::draw(dim, units);
        #[allow(clippy::cast_precision_loss, reason = "line widths fit f64")]
        let width = dim.width as f64;
        for (from, to) in &drawing.lines {
            b.segment(
                layer,
                obj,
                P::of(*from).sub(origin),
                P::of(*to).sub(origin),
                width,
            );
        }
        let item = TextItem::styled(
            drawing.text,
            P::of(drawing.at).sub(origin),
            drawing.rotation,
            &drawing.style,
            obj,
        );
        b.text(layer, obj, item);
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "internal helper with plain inputs"
)]
fn footprint(
    b: &mut SceneBuilder,
    layers: &BoardLayers,
    fp: &FootprintInstance,
    origin: P,
    net_of: &dyn Fn(Option<Id>) -> Option<u32>,
    options: &Options<'_>,
    copper_count: u8,
) -> Vec<u32> {
    let bottom = fp.side == Side::Bottom;
    let xf = Xform {
        offset: P::of(fp.at).sub(origin),
        angle: geom::radians(fp.rotation),
        mirror: bottom,
    };
    let flip = move |layer: Layer| {
        if bottom {
            layer.flipped(copper_count)
        } else {
            layer
        }
    };
    let obj = b.object(ObjType::Footprint, fp.id, None, None);
    for graphic in &fp.graphics {
        let Some(layer) = layers.get(flip(graphic.layer)) else {
            continue;
        };
        draw::geometry(
            b,
            obj,
            &graphic.geometry,
            Paint::board(layer, graphic.width as f64, graphic.filled),
            &xf,
        );
    }
    // Keep-out areas of the part: hatched on their copper layers, as the
    // keep-out areas of the board are.
    for keepout in &fp.keepouts {
        let outline: Vec<P> = keepout
            .outline
            .iter()
            .map(|p| xf.apply(P::of(*p)))
            .collect();
        if outline.len() < 3 {
            continue;
        }
        for own in &keepout.layers {
            let Some(layer) = layers.get(flip(Layer::Copper(*own))) else {
                continue;
            };
            b.polygon(layer, obj, &outline, &[], MESH_HATCH);
            b.polyline(layer, obj, &outline, true, 0.0);
        }
    }
    let mut pads = Vec::with_capacity(fp.pads.len());
    for (index, pad) in fp.pads.iter().enumerate() {
        let pad_obj = b.object(ObjType::Pad, fp.id, Some(obj), Some(index));
        b.set_net(pad_obj, net_of(pad.net));
        draw_pad(b, layers, pad_obj, pad, &xf, &flip);
        let bbox = b.bbox(pad_obj);
        b.extend(obj, bbox);
        pads.push(pad_obj);
    }
    if b.bbox(obj).is_empty() {
        b.extend(obj, BBox::of(xf.offset).grow(250_000.0));
    }
    for (index, text) in fp.texts.iter().enumerate() {
        if !text.visible {
            continue;
        }
        let Some(layer) = layers.get(flip(text.layer)) else {
            continue;
        };
        let content = fp.shown_text(text);
        let text_obj = b.object(ObjType::FootprintText, fp.id, Some(obj), Some(index));
        let rotation = xf.shape_angle(geom::radians(text.rotation)).to_degrees();
        let mut item = TextItem::styled(
            resolve(options, &content),
            xf.point(text.at),
            rotation,
            &text.style,
            text_obj,
        );
        if bottom {
            item.flags |= text::MIRROR;
        }
        b.text(layer, text_obj, text::upright(item));
    }
    pads
}

/// The scene of the footprint editor: a footprint at the origin with every
/// pad, graphic and text as an object of its own (ids from
/// [`crate::editor`]).
pub fn editor(def: &ew_model::library::FootprintDef, options: &Options<'_>) -> Scene {
    use crate::editor::{GRAPHIC, PAD, TEXT, item_id};
    let pcb = Pcb::new(
        def.id,
        def.name.clone(),
        ew_model::pcb::Stackup::standard(2, 1_600_000),
    );
    let mut b = SceneBuilder::new(P::default());
    let layers = BoardLayers::new(&mut b, &pcb);
    let xf = Xform {
        offset: P::default(),
        angle: 0.0,
        mirror: false,
    };
    let same = |layer: Layer| layer;
    for (index, graphic) in def.graphics.iter().enumerate() {
        let Some(layer) = layers.get(graphic.layer) else {
            continue;
        };
        let obj = b.object(ObjType::BoardShape, item_id(GRAPHIC, index), None, None);
        draw::geometry(
            &mut b,
            obj,
            &graphic.geometry,
            Paint::board(layer, graphic.width as f64, graphic.filled),
            &xf,
        );
    }
    // Keep-out areas: shown hatched, not picked (they come from imports).
    for keepout in &def.keepouts {
        let outline: Vec<P> = keepout.outline.iter().map(|p| xf.point(*p)).collect();
        if outline.len() < 3 {
            continue;
        }
        for copper in &keepout.layers {
            if let Some(layer) = layers.get(Layer::Copper(*copper)) {
                b.polygon(layer, NONE, &outline, &[], MESH_HATCH);
                b.polyline(layer, NONE, &outline, true, 0.0);
            }
        }
    }
    for (index, pad) in def.pads.iter().enumerate() {
        let obj = b.object(ObjType::Pad, item_id(PAD, index), None, None);
        draw_pad(&mut b, &layers, obj, pad, &xf, &same);
    }
    let value = def.name.rsplit(':').next().unwrap_or(&def.name).to_owned();
    for (index, text) in def.texts.iter().enumerate() {
        let Some(layer) = layers.get(text.layer) else {
            continue;
        };
        let content = match text.kind {
            FootprintTextKind::Designator if text.text.is_empty() => "REF**".to_owned(),
            FootprintTextKind::Value if text.text.is_empty() => value.clone(),
            _ => text
                .text
                .replace("${REFERENCE}", "REF**")
                .replace("${VALUE}", &value),
        };
        let obj = b.object(ObjType::FootprintText, item_id(TEXT, index), None, None);
        let item = TextItem::styled(
            resolve(options, &content),
            xf.point(text.at),
            text.rotation.degrees(),
            &text.style,
            obj,
        );
        b.text(layer, obj, text::upright(item));
    }
    b.finish(Header {
        doc: def.id,
        kind: "pcb",
        name: def.name.clone(),
        page: None,
        home: None,
        grid: 50_000,
    })
}

fn draw_pad(
    b: &mut SceneBuilder,
    layers: &BoardLayers,
    obj: u32,
    pad: &Pad,
    xf: &Xform,
    flip: &dyn Fn(Layer) -> Layer,
) {
    let rotation = geom::radians(pad.rotation);
    let at = P::of(pad.at);
    // Pad-local point → scene.
    let place = |q: P| xf.apply(at.add(q.rotate(rotation)));
    let center = place(P::default());
    let angle = xf.shape_angle(rotation);
    let mut targets: Vec<(usize, Layer)> = Vec::new();
    for spec in &pad.layers {
        for target in layers.pad_layers(*spec, flip) {
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
    }
    for (layer, kind) in targets {
        // A padstack: the shape of this layer (mask and paste follow the
        // copper of their side).
        // The board layer seen from the pad's own side (flipping twice
        // gives the layer back).
        let own_copper = |copper: CopperLayer| match flip(Layer::Copper(copper)) {
            Layer::Copper(own) => own,
            _ => copper,
        };
        let own = match kind {
            Layer::Copper(copper) => pad.on_own_copper(own_copper(copper)),
            Layer::SolderMask(side) | Layer::Paste(side) => {
                pad.on_own_copper(own_copper(if side == Side::Top {
                    CopperLayer::Top
                } else {
                    CopperLayer::Bottom
                }))
            }
            _ => std::borrow::Cow::Borrowed(pad),
        };
        let half_w = own.size.w as f64 / 2.0;
        let half_h = own.size.h as f64 / 2.0;
        let margin = match kind {
            Layer::SolderMask(_) => pad.mask_margin.unwrap_or(0) as f64,
            Layer::Paste(_) => pad.paste_margin.unwrap_or(0) as f64,
            _ => 0.0,
        };
        let (w, h) = ((half_w + margin).max(0.0), (half_h + margin).max(0.0));
        match &own.shape {
            PadShape::Circle => b.circle(layer, obj, center, w, 0.0),
            PadShape::Rect => b.rect(layer, obj, center, w, h, angle, 0.0),
            PadShape::Oval => b.rect(layer, obj, center, w, h, angle, w.min(h)),
            PadShape::RoundRect { ratio } => {
                let corner = (half_w.min(half_h) * 2.0) * f64::from(*ratio) / 1000.0 + margin;
                b.rect(layer, obj, center, w, h, angle, corner);
            }
            PadShape::Trapezoid { delta } => {
                let (dw, dh) = (delta.w as f64 / 2.0, delta.h as f64 / 2.0);
                let corners = [
                    P::new(-(w + dw), -(h + dh)),
                    P::new(w + dw, -(h - dh)),
                    P::new(w - dw, h - dh),
                    P::new(-(w - dw), h + dh),
                ]
                .map(place);
                b.polygon(layer, obj, &corners, &[], 0);
            }
            PadShape::Custom { points } => {
                let points: Vec<P> = points.iter().map(|p| place(P::of(*p))).collect();
                b.polygon(layer, obj, &points, &[], 0);
            }
        }
    }
    if let Some(drill) = pad.drill {
        let radius = drill.diameter as f64 / 2.0;
        let offset = P::of(drill.offset);
        match drill.slot_length {
            Some(length) if length as f64 > drill.diameter as f64 => {
                let reach = (length as f64 - drill.diameter as f64) / 2.0;
                let a = place(offset.add(P::new(-reach, 0.0)));
                let c = place(offset.add(P::new(reach, 0.0)));
                b.segment(layers.holes, obj, a, c, drill.diameter as f64);
            }
            _ => b.circle(layers.holes, obj, place(offset), radius, 0.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{options, synthetic};

    #[test]
    fn synthetic_board_has_copper_holes_and_texts() {
        let project = synthetic(ew_synth::DesignSize::S);
        let pcb = project
            .documents
            .values()
            .find_map(|doc| match doc {
                ew_model::document::Document::Pcb(pcb) => Some(pcb),
                _ => None,
            })
            .unwrap();
        let scene = build(pcb, 1_270_000, Units::Mm, &options());
        let meta = &scene.meta;
        assert_eq!(meta.kind, "pcb");
        let keys: Vec<&str> = meta.layers.iter().map(|l| l.key.as_str()).collect();
        assert_eq!(keys[0], "cu.top");
        assert_eq!(keys[1], "cu.bottom");
        assert!(keys.contains(&"outline") && keys.contains(&HOLES));
        let top = &meta.layers[0];
        assert!(top.segments.count > 0, "tracks on top copper");
        assert!(
            top.rects.count + top.circles.count > 0,
            "pads on top copper"
        );
        let silk = meta.layers.iter().find(|l| l.key == "silk.top").unwrap();
        assert!(!silk.texts.is_empty(), "designators");
        // Pad numbers and net names, on their own layers.
        let names = meta.layers.iter().find(|l| l.key == "names.top").unwrap();
        assert_eq!(names.group, "names");
        assert!(names.texts.iter().any(|t| t.text == "1"), "pad numbers");
        let net = short_net(&pcb.nets.iter().find(|n| !n.name.is_empty()).unwrap().name);
        assert!(names.texts.iter().any(|t| t.text == net), "net names");
        // Not in prints.
        let plotted = plot(pcb, Units::Mm, &options());
        assert!(plotted.layers.iter().all(|l| !l.key.starts_with("names.")));
        assert_eq!(meta.nets.len(), pcb.nets.len());
        let objects = pcb.tracks.len() + pcb.vias.len() + pcb.footprints.len();
        assert!(
            meta.objects.count as usize > objects,
            "pads and texts are objects too"
        );
        // The board outline decides the home view.
        let home = meta.home.unwrap();
        assert_eq!(home[2] - home[0], 80_000_000);

        // A part placed below the board (as after an update from the
        // schematic) is in the home view too.
        let mut moved = pcb.clone();
        let outline = moved.outline_bounds().unwrap();
        let first = moved.footprints.iter().next().unwrap().id;
        let below = Point::new(outline.min.x, outline.max.y + 20_000_000);
        if let Some(fp) = moved.footprints.get_mut(first) {
            fp.at = below;
        }
        let home = build(&moved, 1_270_000, Units::Mm, &options())
            .meta
            .home
            .unwrap();
        assert!(
            home[3] > below.y && home[1] <= outline.min.y,
            "{home:?} {outline:?} {below:?}"
        );
    }
}
