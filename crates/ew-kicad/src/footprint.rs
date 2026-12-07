//! KiCad footprints (`.kicad_mod` files and footprints placed on boards).
//!
//! KiCad stores a footprint on the bottom side already flipped; the
//! ElectronicWerk model stores footprints as seen from the top and mirrors
//! them when they are placed on the bottom. So every local coordinate of a
//! bottom footprint is mirrored in x and every layer is flipped here.

use std::collections::BTreeMap;

use ew_model::layer::{CopperLayer, Layer, LayerSpec};
use ew_model::pcb::{
    Drill, FootprintAttributes, FootprintKeepout, FootprintText, FootprintTextKind, Graphic,
    Keepout, Model3d, Mounting, Pad, PadKind, PadLayerShape, PadShape, PadStackLayers, Scale3,
};
use ew_model::shape::Geometry;
use ew_model::text::TextStyle;
use ew_model::units::{Angle, Point, Size, Vec3};

use crate::common::{self, Ids, angle, layer_specs, nm};
use crate::padshape::{self, Corners};
use crate::report::ImportReport;
use crate::sexpr::Sexp;
use crate::textbox;

/// A net reference: KiCad 10 uses names, older versions net codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetRef {
    /// `(net "GND")` or `(net 3 "GND")`.
    Name(String),
    /// `(net 3)`.
    Code(u32),
}

/// Reads `(net …)` of an item.
#[must_use]
pub fn net_ref(node: &Sexp<'_>) -> Option<NetRef> {
    let net = node.get("net")?;
    match (net.args().first(), net.arg(1)) {
        (_, Some(name)) => Some(NetRef::Name(name.to_owned())),
        (Some(Sexp::Str(name)), None) => Some(NetRef::Name(name.to_string())),
        (Some(Sexp::Atom(code)), None) => code.parse().ok().map(NetRef::Code),
        _ => None,
    }
}

/// A parsed footprint.
#[derive(Debug, Clone)]
pub struct Footprint {
    /// Library link (`Resistor_SMD:R_0603_1608Metric`).
    pub name: String,
    /// Description.
    pub description: String,
    /// Keywords.
    pub keywords: String,
    /// On the bottom side.
    pub bottom: bool,
    /// Position (raw KiCad millimetres, y down) and rotation (degrees).
    pub at: (f64, f64, f64),
    /// `Reference`.
    pub designator: String,
    /// `Value`.
    pub value: String,
    /// Locked.
    pub locked: bool,
    /// Link to the schematic symbol (`/sheet-uuid/…/symbol-uuid`).
    pub path: Option<String>,
    /// Pads as seen from the top.
    pub pads: Vec<Pad>,
    /// The net of each pad.
    pub pad_nets: Vec<Option<NetRef>>,
    /// Graphics as seen from the top.
    pub graphics: Vec<Graphic>,
    /// Texts as seen from the top.
    pub texts: Vec<FootprintText>,
    /// 3D models.
    pub models: Vec<Model3d>,
    /// Further properties.
    pub properties: BTreeMap<String, String>,
    /// Attributes.
    pub attributes: FootprintAttributes,
    /// Keep-out areas (rule areas) as seen from the top.
    pub keepouts: Vec<FootprintKeepout>,
    /// Net tie pad groups.
    pub net_ties: Vec<Vec<String>>,
    /// Copper zones inside the footprint (read by the board import as
    /// zones of the board).
    pub copper_zones: usize,
}

/// Converts footprint-local coordinates: y up, mirrored in x on the bottom.
#[derive(Debug, Clone, Copy)]
struct Local {
    bottom: bool,
    copper_count: u8,
}

impl Local {
    fn xy(self, x: f64, y: f64) -> Point {
        let p = common::local(x, y);
        if self.bottom {
            Point::new(-p.x, p.y)
        } else {
            p
        }
    }

    fn at(self, node: Option<&Sexp<'_>>) -> Point {
        node.map_or(Point::ORIGIN, |n| {
            self.xy(n.num(0).unwrap_or(0.0), n.num(1).unwrap_or(0.0))
        })
    }

    fn layer(self, layer: Layer) -> Layer {
        if self.bottom {
            layer.flipped(self.copper_count)
        } else {
            layer
        }
    }

    /// An absolute KiCad angle as an angle relative to the footprint.
    fn rotation(self, absolute: f64, footprint: f64) -> Angle {
        if self.bottom {
            angle(footprint - absolute)
        } else {
            angle(absolute - footprint)
        }
    }
}

fn width(node: &Sexp<'_>) -> i64 {
    node.get("stroke")
        .and_then(|s| s.number("width"))
        .or_else(|| node.number("width"))
        .map_or(0, nm)
}

fn filled(node: &Sexp<'_>) -> bool {
    match node.get("fill") {
        Some(fill) => match fill.arg(0) {
            Some("yes" | "solid") => true,
            Some(_) => false,
            None => fill.value("type").is_some_and(|t| t != "none"),
        },
        None => false,
    }
}

/// A graphic item (`fp_line`, `gr_rect`, …) as a geometry in the given
/// coordinates.
pub fn graphic_geometry(node: &Sexp<'_>, xy: &dyn Fn(f64, f64) -> Point) -> Option<Geometry> {
    let at = |name: &str| -> Option<Point> {
        node.get(name)
            .map(|c| xy(c.num(0).unwrap_or(0.0), c.num(1).unwrap_or(0.0)))
    };
    let head = node.head()?;
    let kind = head.split_once('_').map_or(head, |(_, kind)| kind);
    Some(match kind {
        "line" => Geometry::Line {
            start: at("start")?,
            end: at("end")?,
        },
        "rect" => Geometry::Rect {
            start: at("start")?,
            end: at("end")?,
        },
        "circle" => {
            let center = at("center")?;
            let end = at("end")?;
            let radius = ((end.x - center.x) as f64)
                .hypot((end.y - center.y) as f64)
                .round() as i64;
            Geometry::Circle { center, radius }
        }
        "arc" => Geometry::Arc {
            start: at("start")?,
            mid: at("mid")?,
            end: at("end")?,
        },
        "poly" => Geometry::Polygon {
            points: common::points(node.get("pts"), xy),
        },
        "curve" => {
            let pts = common::points(node.get("pts"), xy);
            if pts.len() < 4 {
                return None;
            }
            Geometry::Bezier {
                start: pts[0],
                control1: pts[1],
                control2: pts[2],
                end: pts[3],
            }
        }
        _ => return None,
    })
}

fn rratio(node: &Sexp<'_>) -> f64 {
    node.number("roundrect_rratio")
        .unwrap_or(0.25)
        .clamp(0.0, 0.5)
}

/// A rectangle with cut corners (`(chamfer_ratio …) (chamfer top_left …)`)
/// as a polygon; the other corners are rounded for `roundrect`.
fn chamfered(node: &Sexp<'_>, shape: &str, size: [f64; 2], local: Local) -> Option<PadShape> {
    let corners = Corners::of(node.get("chamfer"));
    let ratio = node.number("chamfer_ratio").unwrap_or(0.0).clamp(0.0, 0.5);
    if !corners.any() || ratio <= 0.0 || !matches!(shape, "rect" | "roundrect") {
        return None;
    }
    let short = size[0].min(size[1]);
    let radius = if shape == "roundrect" {
        rratio(node) * short
    } else {
        0.0
    };
    let ring = padshape::chamfered_rect(size[0], size[1], radius, ratio * short, corners);
    Some(PadShape::Custom {
        points: ring.iter().map(|p| local_pad(local, p[0], p[1])).collect(),
    })
}

/// The size of a pad or padstack entry in millimetres.
fn size_mm(node: &Sexp<'_>) -> [f64; 2] {
    let size = node.get("size");
    let w = size.and_then(|s| s.num(0)).unwrap_or(0.0);
    [w, size.and_then(|s| s.num(1)).unwrap_or(w)]
}

/// A custom pad: its anchor united with every shape of its `primitives`.
fn custom_shape(
    node: &Sexp<'_>,
    size: [f64; 2],
    local: Local,
    report: &mut ImportReport,
    file: &str,
) -> PadShape {
    let circle = node
        .get("options")
        .and_then(|o| o.value("anchor"))
        .is_some_and(|a| a == "circle");
    let (ring, left_out) = padshape::custom(node, size, circle);
    if left_out {
        report.warn(
            "custom-pad",
            Some(file),
            "a custom pad of separate pieces or with a hole is imported as its largest piece",
        );
    }
    if ring.len() < 3 {
        return PadShape::Rect;
    }
    PadShape::Custom {
        points: ring.iter().map(|p| local_pad(local, p[0], p[1])).collect(),
    }
}

fn pad_shape(node: &Sexp<'_>, local: Local, report: &mut ImportReport, file: &str) -> PadShape {
    let shape = node.arg(2).unwrap_or("rect");
    let size = size_mm(node);
    if let Some(chamfered) = chamfered(node, shape, size, local) {
        return chamfered;
    }
    match shape {
        "circle" => PadShape::Circle,
        "oval" => PadShape::Oval,
        "roundrect" => PadShape::RoundRect {
            ratio: (rratio(node) * 1000.0).round() as u16,
        },
        "trapezoid" => {
            let delta = node.get("rect_delta");
            PadShape::Trapezoid {
                delta: Size::new(
                    delta.and_then(|d| d.num(0)).map_or(0, nm),
                    delta.and_then(|d| d.num(1)).map_or(0, nm),
                ),
            }
        }
        "custom" => custom_shape(node, size, local, report, file),
        _ => PadShape::Rect,
    }
}

/// Pad-local coordinates (custom shapes, drill offsets).
fn local_pad(local: Local, x: f64, y: f64) -> Point {
    let p = common::local(x, y);
    if local.bottom {
        Point::new(-p.x, p.y)
    } else {
        p
    }
}

#[allow(clippy::too_many_lines, reason = "one field after the other")]
fn pad(
    node: &Sexp<'_>,
    local: Local,
    footprint_angle: f64,
    ids: &mut Ids,
    owner: &str,
    report: &mut ImportReport,
    file: &str,
) -> Pad {
    let number = node.arg(0).unwrap_or_default().to_owned();
    let kind = match node.arg(1) {
        Some("thru_hole") => PadKind::ThroughHole,
        Some("np_thru_hole") => PadKind::NpThroughHole,
        Some("connect") => PadKind::Connector,
        _ => PadKind::Smd,
    };
    let at = node.get("at");
    let size = node.get("size");
    let drill = node.get("drill").and_then(|drill| {
        let oval = drill.has_word("oval");
        let numbers: Vec<f64> = drill
            .args()
            .iter()
            .filter_map(|a| a.text()?.parse().ok())
            .collect();
        let first = *numbers.first()?;
        let offset = drill.get("offset").map_or(Point::ORIGIN, |o| {
            local_pad(local, o.num(0).unwrap_or(0.0), o.num(1).unwrap_or(0.0))
        });
        if oval {
            let second = numbers.get(1).copied().unwrap_or(first);
            if second > first {
                report.info(
                    "vertical-slot",
                    Some(file),
                    "vertical slots are imported along the pad width",
                );
            }
            Some(Drill {
                diameter: nm(first.min(second)),
                slot_length: (first - second)
                    .abs()
                    .gt(&1e-6)
                    .then(|| nm(first.max(second))),
                offset,
            })
        } else {
            (first > 0.0).then(|| Drill {
                diameter: nm(first),
                slot_length: None,
                offset,
            })
        }
    });
    let mut layers: Vec<LayerSpec> = Vec::new();
    if let Some(list) = node.get("layers") {
        for name in list.args().iter().filter_map(Sexp::text) {
            for spec in layer_specs(name) {
                let spec = match spec {
                    LayerSpec::Layer(layer) => LayerSpec::Layer(local.layer(layer)),
                    other => other,
                };
                if !layers.contains(&spec) {
                    layers.push(spec);
                }
            }
        }
    }
    let margin = |name: &str| node.number(name).filter(|v| *v != 0.0).map(nm);
    let mut pad = Pad {
        id: ids.of(node, &[owner, "pad", &number]),
        number,
        net: None,
        kind,
        shape: pad_shape(node, local, report, file),
        at: local.at(at),
        rotation: local.rotation(at.and_then(|a| a.num(2)).unwrap_or(0.0), footprint_angle),
        size: Size::new(
            size.and_then(|s| s.num(0)).map_or(0, nm),
            size.and_then(|s| s.num(1)).map_or(0, nm),
        ),
        drill,
        layers,
        clearance: margin("clearance"),
        mask_margin: margin("solder_mask_margin"),
        paste_margin: margin("solder_paste_margin"),
        stack: Vec::new(),
    };
    padstack(node, local, &mut pad, report, file);
    pad
}

/// The shape of a padstack entry: `(layer "Inner" (shape circle) (size 1 1))`.
fn stack_entry(
    entry: &Sexp<'_>,
    local: Local,
    report: &mut ImportReport,
    file: &str,
) -> (PadShape, Size) {
    let mm = size_mm(entry);
    let size = Size::new(nm(mm[0]), nm(mm[1]));
    let kind = entry.value("shape").unwrap_or("rect");
    if let Some(chamfered) = chamfered(entry, kind, mm, local) {
        return (chamfered, size);
    }
    let shape = match kind {
        "circle" => PadShape::Circle,
        "oval" => PadShape::Oval,
        "roundrect" => PadShape::RoundRect {
            ratio: (rratio(entry) * 1000.0).round() as u16,
        },
        "trapezoid" => {
            let delta = entry.get("rect_delta");
            PadShape::Trapezoid {
                delta: Size::new(
                    delta.and_then(|d| d.num(0)).map_or(0, nm),
                    delta.and_then(|d| d.num(1)).map_or(0, nm),
                ),
            }
        }
        "custom" => custom_shape(entry, mm, local, report, file),
        _ => PadShape::Rect,
    };
    (shape, size)
}

/// A padstack (KiCad 9): other copper on the inner layers and the back,
/// one shape for all inner layers or (`(mode custom)`) one per layer. In a
/// board file, a footprint on the bottom keeps the shape of the board's
/// top in the pad itself, so its own front is the `B.Cu` entry, and its
/// inner layers count from the other side.
fn padstack(node: &Sexp<'_>, local: Local, pad: &mut Pad, report: &mut ImportReport, file: &str) {
    let Some(stack) = node.get("padstack") else {
        return;
    };
    let mut inner = None;
    let mut layers: Vec<(u8, (PadShape, Size))> = Vec::new();
    let mut back = None;
    for entry in stack.args().iter().filter(|e| e.is("layer")) {
        match entry.arg(0) {
            Some("B.Cu") => back = Some(stack_entry(entry, local, report, file)),
            Some("Inner") => inner = Some(stack_entry(entry, local, report, file)),
            Some(name) => {
                if let Some(CopperLayer::Inner(n)) = common::copper(name) {
                    let own = if local.bottom {
                        CopperLayer::Inner(n).flipped(local.copper_count)
                    } else {
                        CopperLayer::Inner(n)
                    };
                    if let CopperLayer::Inner(own) = own {
                        layers.push((own, stack_entry(entry, local, report, file)));
                    }
                }
            }
            None => {}
        }
    }
    if local.bottom
        && let Some((shape, size)) = back.take()
    {
        back = Some((std::mem::replace(&mut pad.shape, shape), pad.size));
        pad.size = size;
    }
    if let Some((shape, size)) = inner {
        pad.stack.push(PadLayerShape {
            layers: PadStackLayers::Inner,
            shape,
            size,
        });
    }
    layers.sort_by_key(|(n, _)| *n);
    for (n, (shape, size)) in layers {
        pad.stack.push(PadLayerShape {
            layers: PadStackLayers::Layer(n),
            shape,
            size,
        });
    }
    if let Some((shape, size)) = back {
        pad.stack.push(PadLayerShape {
            layers: PadStackLayers::Back,
            shape,
            size,
        });
    }
}

/// A keep-out area (rule area) of a footprint. KiCad stores its outline in
/// board coordinates (in a library footprint the footprint sits at the
/// origin), so it is turned back into the footprint's own coordinates.
fn keepout(
    node: &Sexp<'_>,
    local: Local,
    at: (f64, f64, f64),
    report: &mut ImportReport,
    file: &str,
) -> Option<FootprintKeepout> {
    let rules = node.get("keepout")?;
    let not = |name: &str| rules.value(name) == Some("not_allowed");
    let (sin, cos) = at.2.to_radians().sin_cos();
    let own = |x: f64, y: f64| {
        let (dx, dy) = (x - at.0, y - at.1);
        local.xy(dx * cos - dy * sin, dx * sin + dy * cos)
    };
    let outline = common::points(node.get("polygon").and_then(|p| p.get("pts")), &own);
    if outline.len() < 3 {
        return None;
    }
    let mut names: Vec<&str> = node.value("layer").into_iter().collect();
    if let Some(list) = node.get("layers") {
        names.extend(list.args().iter().filter_map(Sexp::text));
    }
    let mut layers: Vec<CopperLayer> = Vec::new();
    for name in names {
        let list: Vec<CopperLayer> = match name {
            "*.Cu" => all_copper(local.copper_count),
            "F&B.Cu" => vec![CopperLayer::Top, CopperLayer::Bottom],
            _ => common::copper(name).into_iter().collect(),
        };
        for layer in list {
            let layer = if local.bottom {
                layer.flipped(local.copper_count)
            } else {
                layer
            };
            if !layers.contains(&layer) {
                layers.push(layer);
            }
        }
    }
    if layers.is_empty() {
        report.info(
            "zone-layer",
            Some(file),
            "a rule area of a footprint has no copper layer and was left out",
        );
        return None;
    }
    layers.sort();
    Some(FootprintKeepout {
        name: node.value("name").unwrap_or_default().to_owned(),
        layers,
        outline,
        keepout: Keepout {
            tracks: not("tracks"),
            vias: not("vias"),
            pads: not("pads"),
            pours: not("copperpour"),
            footprints: not("footprints"),
            max_height: None,
        },
    })
}

/// Every copper layer of a board (all 32 of KiCad when the count is not
/// known, as in a library footprint).
#[must_use]
pub fn all_copper(copper_count: u8) -> Vec<CopperLayer> {
    let count = if copper_count < 2 { 32 } else { copper_count };
    let mut layers = vec![CopperLayer::Top];
    layers.extend((1..count - 1).map(CopperLayer::Inner));
    layers.push(CopperLayer::Bottom);
    layers
}

/// The net tie groups: `(net_tie_pad_groups "1, 2" "3,4")`. KiCad 6 knew
/// only footprints whose name starts with `NetTie`: all their pads are one
/// group.
fn net_ties(node: &Sexp<'_>, name: &str, pads: &[Pad]) -> Vec<Vec<String>> {
    let groups: Vec<Vec<String>> = node
        .get("net_tie_pad_groups")
        .map(|list| {
            list.args()
                .iter()
                .filter_map(Sexp::text)
                .map(|group| {
                    group
                        .split(',')
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(str::to_owned)
                        .collect::<Vec<_>>()
                })
                .filter(|group| group.len() > 1)
                .collect()
        })
        .unwrap_or_default();
    if !groups.is_empty() {
        return groups;
    }
    let base = name.rsplit(':').next().unwrap_or(name);
    if base.starts_with("NetTie") {
        let mut numbers: Vec<String> = Vec::new();
        for pad in pads {
            if !pad.number.is_empty() && !numbers.contains(&pad.number) {
                numbers.push(pad.number.clone());
            }
        }
        if numbers.len() > 1 {
            return vec![numbers];
        }
    }
    Vec::new()
}

/// A 3D model. On the bottom side, KiCad's flipped local coordinates are
/// the library's mirrored in y; ElectronicWerk mirrors them in x (see
/// [`Local`]), which turns the footprint by a half turn. The model gets the
/// same half turn (offset negated in x and y, 180° more about z), so it
/// still sits on its pads.
fn model(node: &Sexp<'_>, bottom: bool) -> Model3d {
    let xyz = |name: &str, scale: f64| -> [f64; 3] {
        let xyz = node.get(name).and_then(|n| n.get("xyz"));
        [0, 1, 2].map(|i| xyz.and_then(|x| x.num(i)).unwrap_or(0.0) * scale)
    };
    // KiCad 5 stored the offset as `(at (xyz …))` in inches.
    let offset = if node.get("offset").is_some() {
        xyz("offset", 1.0)
    } else {
        xyz("at", 25.4)
    };
    let scale = node
        .get("scale")
        .and_then(|s| s.get("xyz"))
        .map_or([1.0; 3], |x| [0, 1, 2].map(|i| x.num(i).unwrap_or(1.0)));
    let mut rotate = xyz("rotate", 1.0);
    let mut offset = offset;
    if bottom {
        offset = [-offset[0], -offset[1], offset[2]];
        // z − 180°, kept within [−180°, 180°).
        rotate[2] = rotate[2].rem_euclid(360.0) - 180.0;
    }
    Model3d {
        path: node.arg(0).unwrap_or_default().to_owned(),
        offset: Vec3 {
            x: nm(offset[0]),
            y: nm(offset[1]),
            z: nm(offset[2]),
        },
        rotation: rotate.map(angle),
        scale: Scale3(scale),
        hidden: node.flag("hide"),
    }
}

fn text(
    node: &Sexp<'_>,
    kind: FootprintTextKind,
    content: &str,
    local: Local,
    footprint_angle: f64,
) -> Option<FootprintText> {
    let layer = common::layer(node.value("layer")?)?;
    let at = node.get("at");
    let mut style: TextStyle = common::text_style(node.get("effects"));
    if style.thickness == 0 {
        style.thickness = style.size / 8;
    }
    Some(FootprintText {
        kind,
        text: match kind {
            FootprintTextKind::User => content.to_owned(),
            _ => String::new(),
        },
        layer: local.layer(layer),
        at: local.at(at),
        rotation: local.rotation(at.and_then(|a| a.num(2)).unwrap_or(0.0), footprint_angle),
        style,
        visible: !common::hidden(node),
    })
}

/// Reads a footprint (`(footprint …)` or the KiCad 5 `(module …)`).
/// `copper_count` is needed to flip inner layers of bottom footprints.
#[allow(clippy::too_many_lines, reason = "one item kind after the other")]
pub fn footprint(
    node: &Sexp<'_>,
    copper_count: u8,
    ids: &mut Ids,
    report: &mut ImportReport,
    file: &str,
) -> Footprint {
    let name = node.arg(0).unwrap_or_default().to_owned();
    let bottom = node.value("layer") == Some("B.Cu");
    let local = Local {
        bottom,
        copper_count,
    };
    let at = node.get("at");
    let at = (
        at.and_then(|a| a.num(0)).unwrap_or(0.0),
        at.and_then(|a| a.num(1)).unwrap_or(0.0),
        at.and_then(|a| a.num(2)).unwrap_or(0.0),
    );
    let mut out = Footprint {
        name: name.clone(),
        description: node.value("descr").unwrap_or_default().to_owned(),
        keywords: node.value("tags").unwrap_or_default().to_owned(),
        bottom,
        at,
        designator: String::new(),
        value: String::new(),
        locked: node.flag("locked"),
        path: node.value("path").map(str::to_owned),
        pads: Vec::new(),
        pad_nets: Vec::new(),
        graphics: Vec::new(),
        texts: Vec::new(),
        models: Vec::new(),
        properties: BTreeMap::new(),
        attributes: FootprintAttributes::default(),
        keepouts: Vec::new(),
        net_ties: Vec::new(),
        copper_zones: 0,
    };
    let xy = |x: f64, y: f64| local.xy(x, y);
    for item in node.args() {
        let Some(head) = item.head() else {
            continue;
        };
        match head {
            "pad" => {
                out.pad_nets.push(net_ref(item));
                out.pads
                    .push(pad(item, local, at.2, ids, &name, report, file));
            }
            "property" => {
                let key = item.arg(0).unwrap_or_default();
                let value = item.arg(1).unwrap_or_default();
                let kind = match key {
                    "Reference" => {
                        value.clone_into(&mut out.designator);
                        Some(FootprintTextKind::Designator)
                    }
                    "Value" => {
                        value.clone_into(&mut out.value);
                        Some(FootprintTextKind::Value)
                    }
                    _ => {
                        if !value.is_empty() && key != "Footprint" {
                            out.properties.insert(key.to_owned(), value.to_owned());
                        }
                        (!common::hidden(item) && item.get("layer").is_some())
                            .then_some(FootprintTextKind::User)
                    }
                };
                if let Some(kind) = kind {
                    if item.get("layer").is_some() {
                        out.texts.extend(text(item, kind, value, local, at.2));
                    }
                }
            }
            "fp_text" => {
                let kind = match item.arg(0) {
                    Some("reference") => FootprintTextKind::Designator,
                    Some("value") => FootprintTextKind::Value,
                    _ => FootprintTextKind::User,
                };
                let content = item.arg(1).unwrap_or_default();
                match kind {
                    FootprintTextKind::Designator => content.clone_into(&mut out.designator),
                    FootprintTextKind::Value => content.clone_into(&mut out.value),
                    FootprintTextKind::User => {}
                }
                out.texts.extend(text(item, kind, content, local, at.2));
            }
            "fp_line" | "fp_rect" | "fp_circle" | "fp_arc" | "fp_poly" | "fp_curve" => {
                let Some(layer) = item.value("layer").and_then(common::layer) else {
                    report.warn(
                        "unknown-layer",
                        Some(file),
                        format!(
                            "graphic on an unknown layer `{}`",
                            item.value("layer").unwrap_or("?")
                        ),
                    );
                    continue;
                };
                if let Some(geometry) = graphic_geometry(item, &xy) {
                    out.graphics.push(Graphic {
                        layer: local.layer(layer),
                        geometry,
                        width: width(item),
                        filled: filled(item),
                    });
                }
            }
            "fp_text_box" => {
                if let (Some(layer), Some(text)) = (
                    item.value("layer").and_then(common::layer),
                    textbox::text_box(item),
                ) {
                    let layer = local.layer(layer);
                    out.texts.push(FootprintText {
                        kind: FootprintTextKind::User,
                        text: text.text.clone(),
                        layer,
                        at: local.xy(text.at.0, text.at.1),
                        rotation: local.rotation(text.angle, at.2),
                        style: text.style,
                        visible: true,
                    });
                    if textbox::has_border(item) {
                        let width = textbox::stroke_width(Some(item));
                        for (a, b) in textbox::sides(text.rect) {
                            out.graphics.push(Graphic {
                                layer,
                                geometry: Geometry::Line {
                                    start: local.xy(a.0, a.1),
                                    end: local.xy(b.0, b.1),
                                },
                                width: nm(if width > 0.0 { width } else { 0.1 }),
                                filled: false,
                            });
                        }
                    }
                }
            }
            "model" => out.models.push(model(item, bottom)),
            "attr" => {
                out.attributes = FootprintAttributes {
                    mounting: if item.has_word("smd") {
                        Mounting::Smd
                    } else if item.has_word("through_hole") {
                        Mounting::ThroughHole
                    } else {
                        Mounting::Other
                    },
                    exclude_from_bom: item.has_word("exclude_from_bom"),
                    exclude_from_placement: item.has_word("exclude_from_pos_files"),
                    dnp: item.has_word("dnp"),
                };
            }
            "zone" => {
                if item.get("keepout").is_some() {
                    out.keepouts.extend(keepout(item, local, at, report, file));
                } else {
                    out.copper_zones += 1;
                }
            }
            "dimension" => report.info(
                "unsupported-item",
                Some(file),
                "dimensions are not imported",
            ),
            _ => {}
        }
    }
    if node.flag("dnp") {
        out.attributes.dnp = true;
    }
    out.net_ties = net_ties(node, &name, &out.pads);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sexpr::parse;
    use ew_model::layer::{CopperLayer, Side};
    use ew_model::units::mm;

    const SOT23: &str = r#"(footprint "Package_TO_SOT_SMD:SOT-23"
        (layer "B.Cu") (uuid "125ea8ec-0cf9-4d29-9e6d-acb56a5a23b3") (at 10 20 90)
        (descr "SOT-23") (tags "SOT TO_SOT_SMD")
        (property "Reference" "Q1" (at 0 -2.4 90) (layer "B.SilkS") (effects (font (size 1 1) (thickness 0.15)) (justify mirror)))
        (property "Value" "BC817" (at 0 2.4 90) (layer "B.Fab") (hide yes))
        (property "Datasheet" "" (at 0 0 90) (layer "B.Fab") (hide yes))
        (path "/a/b")
        (attr smd exclude_from_bom)
        (fp_line (start 0.76 1.58) (end -0.7 1.58) (stroke (width 0.12) (type solid)) (layer "B.SilkS"))
        (fp_rect (start -1.7 -1.75) (end 1.7 1.75) (stroke (width 0.05) (type solid)) (fill no) (layer "B.CrtYd"))
        (fp_circle (center 0 0) (end 0.5 0) (stroke (width 0.1)) (fill yes) (layer "B.Fab"))
        (pad "1" smd roundrect (at -1 0.95 90) (size 1.475 0.6) (layers "B.Cu" "B.Paste" "B.Mask") (roundrect_rratio 0.25) (net "GND") (uuid "0df0b73d-700f-47ab-bea9-25e8cb1f3f66"))
        (pad "2" smd rect (at -1 -0.95 90) (size 1.475 0.6) (layers "B.Cu" "B.Paste" "B.Mask") (net 3 "VCC"))
        (pad "" np_thru_hole circle (at 0 0) (size 1 1) (drill 1) (layers "*.Cu" "*.Mask"))
        (model "${KICAD10_3DMODEL_DIR}/Package_TO_SOT_SMD.3dshapes/SOT-23.step" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 90))))"#;

    #[test]
    fn reads_a_bottom_footprint_as_seen_from_the_top() {
        let node = parse(SOT23).unwrap();
        let mut ids = Ids::default();
        let mut report = ImportReport::default();
        let fp = footprint(&node, 4, &mut ids, &mut report, "board");
        assert!(fp.bottom);
        assert_eq!(fp.designator, "Q1");
        assert_eq!(fp.value, "BC817");
        assert_eq!(fp.path.as_deref(), Some("/a/b"));
        assert_eq!(fp.at, (10.0, 20.0, 90.0));
        assert!(fp.attributes.exclude_from_bom);
        assert_eq!(fp.attributes.mounting, Mounting::Smd);
        // Pads: mirrored in x, y up, layers flipped to the top.
        let pad = &fp.pads[0];
        assert_eq!(pad.at, Point::new(mm(1), -nm(0.95)));
        assert_eq!(pad.rotation, Angle::ZERO, "90° absolute on a 90° footprint");
        assert!(pad.layers.contains(&LayerSpec::Layer(Layer::TOP_COPPER)));
        assert!(
            pad.layers
                .contains(&LayerSpec::Layer(Layer::Paste(Side::Top)))
        );
        assert_eq!(pad.shape, PadShape::RoundRect { ratio: 250 });
        // The model turns with the pads: 90° − 180° about z.
        assert_eq!(fp.models[0].rotation[2], Angle::DEG_270);
        assert_eq!(fp.pad_nets[0], Some(NetRef::Name("GND".into())));
        assert_eq!(fp.pad_nets[1], Some(NetRef::Name("VCC".into())));
        assert_eq!(fp.pad_nets[2], None);
        assert_eq!(fp.pads[2].kind, PadKind::NpThroughHole);
        assert_eq!(fp.pads[2].drill.map(|d| d.diameter), Some(mm(1)));
        assert_eq!(
            fp.pads[2].layers,
            vec![LayerSpec::AllCopper, LayerSpec::AllMask]
        );
        assert_eq!(pad.id.to_string(), "0df0b73d-700f-47ab-bea9-25e8cb1f3f66");
        // Graphics and texts.
        assert_eq!(fp.graphics.len(), 3);
        assert_eq!(fp.graphics[0].layer, Layer::Silkscreen(Side::Top));
        assert_eq!(fp.graphics[1].layer, Layer::Courtyard(Side::Top));
        assert!(fp.graphics[2].filled);
        assert_eq!(fp.texts.len(), 2);
        assert_eq!(fp.texts[0].kind, FootprintTextKind::Designator);
        assert!(fp.texts[0].visible);
        assert!(!fp.texts[1].visible);
        assert_eq!(fp.texts[0].layer, Layer::Silkscreen(Side::Top));
        let _ = CopperLayer::Top;
    }

    #[test]
    fn reads_net_references_of_every_version() {
        let new = parse(r#"(segment (net "GND"))"#).unwrap();
        assert_eq!(net_ref(&new), Some(NetRef::Name("GND".into())));
        let old = parse("(segment (net 5))").unwrap();
        assert_eq!(net_ref(&old), Some(NetRef::Code(5)));
        let pad = parse(r#"(pad (net 5 "VCC"))"#).unwrap();
        assert_eq!(net_ref(&pad), Some(NetRef::Name("VCC".into())));
    }

    #[test]
    fn reads_slots_and_old_text_items() {
        let text = r#"(module "Conn:Slot" (layer "F.Cu")
            (fp_text reference "J1" (at 0 -3) (layer "F.SilkS") (effects (font (size 1 1))))
            (fp_text user "${REFERENCE}" (at 0 0) (layer "F.Fab") (effects (font (size 1 1))))
            (pad "1" thru_hole oval (at 0 0) (size 3 2) (drill oval 2 1) (layers "*.Cu" "*.Mask")))"#;
        let node = parse(text).unwrap();
        let mut ids = Ids::default();
        let mut report = ImportReport::default();
        let fp = footprint(&node, 2, &mut ids, &mut report, "lib");
        assert_eq!(fp.designator, "J1");
        assert_eq!(fp.texts[1].text, "${REFERENCE}");
        let drill = fp.pads[0].drill.unwrap();
        assert_eq!((drill.diameter, drill.slot_length), (mm(1), Some(mm(2))));
    }
}
