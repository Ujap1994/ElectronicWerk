//! Gerber and drill files back into an editable board: copper draws become
//! tracks, flashes pads, plated holes with copper vias or through-hole
//! pads, copper regions zones; the nets follow from the connections of the
//! copper and take their names from the X2 attributes or an IPC-D-356
//! netlist; solder mask and paste openings become pad settings, silkscreen
//! and outline drawings.

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::{PI, TAU};
use std::fmt;
use std::str::FromStr;

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer, LayerSpec, Side};
use ew_model::pcb::{
    BoardShape, Drill, FilledArea, FootprintAttributes, FootprintInstance, IslandRemoval, Mounting,
    Net, Pad, PadKind, PadShape, Pcb, Stackup, Track, Via, Zone, ZoneFill,
};
use ew_model::shape::Geometry;
use ew_model::units::{Angle, Nm, Point, Size};
use ew_pcb::geom::{self, Core, Shape, V};
use ew_pcb::poly::{self, Polygons};
use ew_schematic::connectivity::natural_cmp;
use serde::Serialize;

use crate::fracture::fracture;
use crate::ipc356::{self, Point356};
use crate::read::{self, Aperture, Hit, Image, Primitive, PrimitiveKind};

/// Curves become segments within this deviation (nm).
const TOLERANCE: f64 = 1_000.0;

/// Where a copper file sits in the stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Position {
    /// The top layer.
    Top,
    /// An inner layer, 1 = the first below the top.
    Inner(u8),
    /// The bottom layer.
    Bottom,
}

/// What a file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// Copper of a layer.
    Copper(Position),
    /// Solder mask openings of a side.
    Mask(Side),
    /// Solder paste of a side.
    Paste(Side),
    /// Silkscreen of a side.
    Silk(Side),
    /// The board outline.
    Outline,
    /// Excellon drill file.
    Drill,
    /// IPC-D-356 netlist.
    Netlist,
    /// Not used.
    Ignore,
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let side = |s: Side| s.as_str();
        match self {
            Self::Copper(Position::Top) => f.write_str("cu.top"),
            Self::Copper(Position::Bottom) => f.write_str("cu.bottom"),
            Self::Copper(Position::Inner(n)) => write!(f, "cu.in{n}"),
            Self::Mask(s) => write!(f, "mask.{}", side(*s)),
            Self::Paste(s) => write!(f, "paste.{}", side(*s)),
            Self::Silk(s) => write!(f, "silk.{}", side(*s)),
            Self::Outline => f.write_str("outline"),
            Self::Drill => f.write_str("drill"),
            Self::Netlist => f.write_str("netlist"),
            Self::Ignore => f.write_str("ignore"),
        }
    }
}

impl FromStr for Role {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let side = |s: &str| match s {
            "top" => Some(Side::Top),
            "bottom" => Some(Side::Bottom),
            _ => None,
        };
        let role = match text {
            "cu.top" => Self::Copper(Position::Top),
            "cu.bottom" => Self::Copper(Position::Bottom),
            "outline" => Self::Outline,
            "drill" => Self::Drill,
            "netlist" => Self::Netlist,
            "ignore" => Self::Ignore,
            other => {
                if let Some(n) = other.strip_prefix("cu.in") {
                    let n: u8 = n.parse().map_err(|_| format!("unknown layer `{other}`"))?;
                    if n == 0 {
                        return Err(format!("unknown layer `{other}`"));
                    }
                    Self::Copper(Position::Inner(n))
                } else {
                    let (kind, s) = other
                        .split_once('.')
                        .ok_or_else(|| format!("unknown role `{other}`"))?;
                    let s = side(s).ok_or_else(|| format!("unknown role `{other}`"))?;
                    match kind {
                        "mask" => Self::Mask(s),
                        "paste" => Self::Paste(s),
                        "silk" => Self::Silk(s),
                        _ => return Err(format!("unknown role `{other}`")),
                    }
                }
            }
        };
        Ok(role)
    }
}

impl Serialize for Role {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_string())
    }
}

/// The role of an X2 `.FileFunction`.
fn role_of_function(function: &str) -> Option<Role> {
    let parts: Vec<&str> = function.split(',').collect();
    let side = |s: Option<&&str>| match s.copied() {
        Some("Top") => Some(Side::Top),
        Some("Bot") => Some(Side::Bottom),
        _ => None,
    };
    match parts.first().copied()? {
        "Copper" => {
            let index: u8 = parts.get(1)?.strip_prefix('L')?.parse().ok()?;
            Some(Role::Copper(match parts.get(2).copied() {
                Some("Top") => Position::Top,
                Some("Bot") => Position::Bottom,
                _ => Position::Inner(index.saturating_sub(1).max(1)),
            }))
        }
        "Soldermask" => side(parts.get(1)).map(Role::Mask),
        "Paste" => side(parts.get(1)).map(Role::Paste),
        "Legend" => side(parts.get(1)).map(Role::Silk),
        "Profile" => Some(Role::Outline),
        "Plated" | "NonPlated" => Some(Role::Drill),
        _ => Some(Role::Ignore),
    }
}

/// The role a file name suggests (Protel/Altium, KiCad and Eagle names).
fn role_of_name(name: &str) -> Option<Role> {
    let lower = name.to_ascii_lowercase();
    let stem_ext = lower.rsplit_once('.');
    let ext = stem_ext.map_or("", |(_, e)| e);
    let by_ext = match ext {
        "gtl" | "cmp" | "top" => Some(Role::Copper(Position::Top)),
        "gbl" | "sol" | "bot" => Some(Role::Copper(Position::Bottom)),
        "gts" | "stc" | "smt" => Some(Role::Mask(Side::Top)),
        "gbs" | "sts" | "smb" => Some(Role::Mask(Side::Bottom)),
        "gtp" | "crc" | "spt" => Some(Role::Paste(Side::Top)),
        "gbp" | "crs" | "spb" => Some(Role::Paste(Side::Bottom)),
        "gto" | "plc" | "sst" => Some(Role::Silk(Side::Top)),
        "gbo" | "pls" | "ssb" => Some(Role::Silk(Side::Bottom)),
        "gko" | "gm1" | "gml" | "gm" | "gmo" | "dim" | "mil" | "out" | "oln" => Some(Role::Outline),
        "drl" | "xln" | "drd" | "exc" | "nc" | "tap" => Some(Role::Drill),
        "ipc" | "d356" | "356" => Some(Role::Netlist),
        _ => None,
    };
    if by_ext.is_some() {
        return by_ext;
    }
    // Inner layers: .g1 … .g30, .gp1 (planes), .ly2 (Eagle), KiCad In1_Cu.
    let number = |text: &str| text.parse::<u8>().ok().filter(|n| *n > 0);
    if let Some(n) = ext.strip_prefix("gp").and_then(number) {
        return Some(Role::Copper(Position::Inner(n)));
    }
    if let Some(n) = ext.strip_prefix('g').and_then(number) {
        return Some(Role::Copper(Position::Inner(n)));
    }
    if let Some(n) = ext.strip_prefix("ly").and_then(number) {
        return Some(Role::Copper(Position::Inner(n.saturating_sub(1).max(1))));
    }
    let words = lower.replace(['-', '.', ' '], "_");
    let has = |w: &str| words.contains(w);
    if let Some(i) = words.find("in") {
        let rest = &words[i + 2..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() && rest[digits.len()..].starts_with("_cu") {
            if let Some(n) = number(&digits) {
                return Some(Role::Copper(Position::Inner(n)));
            }
        }
    }
    let top = has("f_") || has("top") || has("front");
    let bottom = has("b_") || has("bot") || has("back");
    let side = if bottom && !top {
        Side::Bottom
    } else {
        Side::Top
    };
    if has("edge_cuts") || has("outline") || has("profile") || has("contour") {
        return Some(Role::Outline);
    }
    if has("mask") || has("stop") {
        return Some(Role::Mask(side));
    }
    if has("paste") || has("cream") || has("stencil") {
        return Some(Role::Paste(side));
    }
    if has("silk") || has("legend") || has("overlay") {
        return Some(Role::Silk(side));
    }
    if has("_cu") || has("copper") || has("signal") {
        return Some(Role::Copper(if side == Side::Bottom {
            Position::Bottom
        } else {
            Position::Top
        }));
    }
    if has("drill") || has("npth") || has("pth") {
        return Some(Role::Drill);
    }
    None
}

/// The role of a file from its content and name.
#[must_use]
pub fn classify(name: &str, text: &str) -> Role {
    if ipc356::detect(text) {
        return Role::Netlist;
    }
    match read::detect(text) {
        Some(read::FileKind::Excellon) => Role::Drill,
        Some(read::FileKind::Gerber) => {
            let function = text
                .find("%TF.FileFunction,")
                .map(|i| &text[i + 17..])
                .and_then(|rest| rest.split('*').next());
            function
                .and_then(role_of_function)
                .or_else(|| role_of_name(name).filter(|r| *r != Role::Drill && *r != Role::Netlist))
                .unwrap_or(Role::Ignore)
        }
        None => Role::Ignore,
    }
}

/// One file to build the board from.
#[derive(Debug, Clone)]
pub struct Source {
    /// File name (for the report).
    pub name: String,
    /// What it holds.
    pub role: Role,
    /// Content.
    pub text: String,
}

/// A note of the build, translated by the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    /// What happened.
    pub code: &'static str,
    /// Values for the message.
    pub args: Vec<String>,
}

fn note(code: &'static str, args: &[String]) -> Note {
    Note {
        code,
        args: args.to_vec(),
    }
}

/// What a build made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Copper layers.
    pub layers: usize,
    /// Tracks (arcs included).
    pub tracks: usize,
    /// Vias.
    pub vias: usize,
    /// Pads.
    pub pads: usize,
    /// Parts (footprints with a designator from the files).
    pub parts: usize,
    /// Single pads without a part.
    pub loose_pads: usize,
    /// Copper areas as zones.
    pub zones: usize,
    /// Nets.
    pub nets: usize,
    /// Nets named from the files.
    pub named_nets: usize,
    /// Drawings on the silkscreen, mask, paste and outline.
    pub drawings: usize,
    /// Holes read.
    pub holes: usize,
    /// How the board was moved so its lower left corner is at (0, 0).
    pub shift: [Nm; 2],
    /// Notes.
    pub notes: Vec<Note>,
}

/// The built board and what it holds.
#[derive(Debug, Clone)]
pub struct Built {
    /// The board.
    pub pcb: Pcb,
    /// Its summary.
    pub summary: Summary,
}

/// The size and shape of a pad found in a flash.
#[derive(Debug, Clone, PartialEq)]
struct PadGeom {
    shape: PadShape,
    /// Width and height before rotation.
    w: f64,
    h: f64,
    /// Rotation, counter-clockwise radians.
    angle: f64,
    /// Centre.
    at: V,
}

/// Curves of flashes become segments within this deviation when a pad is
/// fitted to them (nm).
const FIT_TOLERANCE: f64 = 100.0;

/// The exact box of a shape in a frame turned by `angle`.
fn shape_extent(shape: &Shape, angle: f64) -> (V, V) {
    let points: Vec<V> = match &shape.core {
        Core::Point(p) => vec![*p],
        Core::Segment(a, b) => vec![*a, *b],
        Core::Poly(poly) => poly.outline().to_vec(),
    };
    let (lo, hi) = extent(&points, angle);
    let r = shape.radius;
    (lo.sub(V::new(r, r)), hi.add(V::new(r, r)))
}

/// The union of shapes as polygons.
fn union_of(shapes: &[(bool, Shape)], tolerance: f64) -> Polygons {
    let mut dark: Vec<Vec<Vec<V>>> = Vec::new();
    let mut clear: Vec<Vec<Vec<V>>> = Vec::new();
    for (on, shape) in shapes {
        if *on {
            dark.extend(shape.outlines(0.0, tolerance));
        } else {
            clear.extend(shape.outlines(0.0, tolerance));
        }
    }
    let united = poly::union(&dark);
    if clear.is_empty() {
        united
    } else {
        poly::difference(&united, &clear)
    }
}

/// Fits a pad to the copper of a flash: a circle, an oval, a rectangle
/// (rounded or not), else a custom outline.
fn fit(shapes: &[(bool, Shape)]) -> Option<PadGeom> {
    if let [(true, shape)] = shapes {
        let r = shape.radius;
        match &shape.core {
            Core::Point(p) if r > 0.0 => {
                return Some(PadGeom {
                    shape: PadShape::Circle,
                    w: 2.0 * r,
                    h: 2.0 * r,
                    angle: 0.0,
                    at: *p,
                });
            }
            Core::Segment(a, b) if r > 0.0 => {
                let length = a.dist(*b);
                let at = V::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
                if length < 1.0 {
                    return Some(PadGeom {
                        shape: PadShape::Circle,
                        w: 2.0 * r,
                        h: 2.0 * r,
                        angle: 0.0,
                        at,
                    });
                }
                return Some(PadGeom {
                    shape: PadShape::Oval,
                    w: length + 2.0 * r,
                    h: 2.0 * r,
                    angle: (b.y - a.y).atan2(b.x - a.x),
                    at,
                });
            }
            _ => {}
        }
    }
    let polygons = union_of(shapes, FIT_TOLERANCE);
    let [polygon] = polygons.as_slice() else {
        return None;
    };
    let outline = polygon.first()?;
    if outline.len() < 3 || polygon.len() > 1 {
        return custom(outline, polygon.len() > 1);
    }
    // The direction of the longest straight side, and the exact box of
    // the shapes in that direction.
    let hull = convex_hull(outline.clone());
    let area = geom::signed_area2(outline).abs() / 2.0;
    let mut angle = 0.0;
    let mut longest = 0.0;
    for (i, a) in hull.iter().enumerate() {
        let b = hull[(i + 1) % hull.len()];
        let length = a.dist(b);
        if length > longest + 1.0 {
            longest = length;
            angle = (b.y - a.y).atan2(b.x - a.x);
        }
    }
    let mut lo = V::new(f64::MAX, f64::MAX);
    let mut hi = V::new(f64::MIN, f64::MIN);
    for (_, shape) in shapes.iter().filter(|(on, _)| *on) {
        let (l, h) = shape_extent(shape, angle);
        lo = V::new(lo.x.min(l.x), lo.y.min(l.y));
        hi = V::new(hi.x.max(h.x), hi.y.max(h.y));
    }
    let (w, h) = (hi.x - lo.x, hi.y - lo.y);
    let at = V::new(f64::midpoint(lo.x, hi.x), f64::midpoint(lo.y, hi.y)).rotate(angle);
    let (w, h, angle) = if h > w {
        (h, w, angle + PI / 2.0)
    } else {
        (w, h, angle)
    };
    let angle = normal_angle(angle);
    let rect = w * h;
    let missing = rect - area;
    // Rounded corners take (4 − π) r² from the box.
    let r = (missing.max(0.0) / (4.0 - PI)).sqrt();
    let short = w.min(h);
    let geom = |shape: PadShape| PadGeom {
        shape,
        w,
        h,
        angle,
        at,
    };
    let candidate = if missing < rect * 1e-4 {
        geom(PadShape::Rect)
    } else if (r - short / 2.0).abs() < short * 0.02 + 1_000.0 {
        if (w - h).abs() < 1_000.0 {
            geom(PadShape::Circle)
        } else {
            geom(PadShape::Oval)
        }
    } else if r < short / 2.0 {
        let ratio = (r * 1000.0 / short).round().clamp(1.0, 500.0) as u16;
        geom(PadShape::RoundRect { ratio })
    } else {
        return custom(outline, false);
    };
    // The fit must cover the flash: compare the areas.
    let fitted = pad_area(&candidate);
    if (fitted - area).abs() > area * 0.01 + 1e6 {
        return custom(outline, false);
    }
    Some(candidate)
}

fn pad_area(g: &PadGeom) -> f64 {
    let short = g.w.min(g.h);
    match g.shape {
        PadShape::Circle => PI * g.w * g.w / 4.0,
        PadShape::Oval => g.w * g.h - (4.0 - PI) * short * short / 4.0,
        PadShape::RoundRect { ratio } => {
            let r = short * f64::from(ratio) / 1000.0;
            g.w * g.h - (4.0 - PI) * r * r
        }
        _ => g.w * g.h,
    }
}

/// A custom pad: the outline around its centre (holes are ignored).
fn custom(outline: &[V], _holes: bool) -> Option<PadGeom> {
    if outline.len() < 3 {
        return None;
    }
    let b = geom::BBox::of_points(outline);
    let at = b.center();
    Some(PadGeom {
        shape: PadShape::Custom {
            points: outline.iter().map(|p| p.sub(at).point()).collect(),
        },
        w: (b.max.x - b.min.x).max(1.0),
        h: (b.max.y - b.min.y).max(1.0),
        angle: 0.0,
        at,
    })
}

/// An angle in `[0, π)`: pads look the same turned half a turn.
fn normal_angle(angle: f64) -> f64 {
    let a = angle.rem_euclid(PI);
    // Snap to whole hundredths of a degree.
    let degrees = (a.to_degrees() * 100.0).round() / 100.0;
    if degrees >= 180.0 {
        0.0
    } else {
        degrees.to_radians()
    }
}

/// The box of points in a frame turned by `angle` (low and high corner in
/// that frame).
fn extent(points: &[V], angle: f64) -> (V, V) {
    let mut lo = V::new(f64::MAX, f64::MAX);
    let mut hi = V::new(f64::MIN, f64::MIN);
    for p in points {
        let q = p.rotate(-angle);
        lo = V::new(lo.x.min(q.x), lo.y.min(q.y));
        hi = V::new(hi.x.max(q.x), hi.y.max(q.y));
    }
    (lo, hi)
}

fn convex_hull(mut points: Vec<V>) -> Vec<V> {
    points.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    points.dedup_by(|a, b| a.dist(*b) < 1e-6);
    if points.len() < 3 {
        return points;
    }
    let cross = |o: V, a: V, b: V| (a.x - o.x) * (b.y - o.y) - (a.y - o.y) * (b.x - o.x);
    let mut lower: Vec<V> = Vec::new();
    for p in &points {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<V> = Vec::new();
    for p in points.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// The copper shape of a fitted pad.
fn pad_copper(g: &PadGeom) -> Shape {
    let pad = model_pad(g, PadKind::Smd, Vec::new(), None);
    ew_pcb::items::pad_shape(&pad, &geom::Xform::IDENTITY, 0.0)
}

fn angle_of(radians: f64) -> Angle {
    Angle::from_millidegrees((radians.to_degrees() * 1000.0).round() as i64)
}

fn nm(v: f64) -> Nm {
    v.round() as Nm
}

/// A model pad on the board (footprint at the origin, top side).
fn model_pad(g: &PadGeom, kind: PadKind, layers: Vec<LayerSpec>, drill: Option<Drill>) -> Pad {
    Pad {
        id: Id::random(),
        number: String::new(),
        net: None,
        kind,
        shape: g.shape.clone(),
        at: g.at.point(),
        rotation: angle_of(g.angle),
        size: Size::new(nm(g.w), nm(g.h)),
        drill,
        layers,
        clearance: None,
        mask_margin: None,
        stack: Vec::new(),
        paste_margin: None,
    }
}

/// A pad found in a flash on one copper layer.
#[derive(Debug, Clone)]
struct Flash {
    layer: usize,
    geom: PadGeom,
    shape: Shape,
    net: Option<String>,
    pin: Option<(String, String)>,
    function: Option<String>,
}

impl Flash {
    fn via_like(&self) -> bool {
        self.function
            .as_deref()
            .is_some_and(|f| f.starts_with("ViaPad"))
    }

    fn part_like(&self) -> bool {
        self.pin.is_some()
            || self.function.as_deref().is_some_and(|f| {
                f.starts_with("ComponentPad")
                    || f.starts_with("SMDPad")
                    || f.starts_with("ConnectorPad")
                    || f.starts_with("BGAPad")
                    || f.starts_with("WasherPad")
            })
    }
}

/// A hole of the drill files.
#[derive(Debug, Clone)]
struct HoleIn {
    at: V,
    end: Option<V>,
    diameter: f64,
    plated: bool,
    via: Option<bool>,
    /// First and last copper index.
    span: (usize, usize),
}

/// A pad of the new board, before it goes into a footprint.
#[derive(Debug, Clone)]
struct PadOut {
    geom: PadGeom,
    kind: PadKind,
    /// Copper indices the pad is on.
    layers: Vec<usize>,
    drill: Option<Drill>,
    pin: Option<(String, String)>,
    nets: Vec<String>,
    mask: [Option<f64>; 2],
    paste: [Option<f64>; 2],
}

/// A copper element for the connections.
#[derive(Debug, Clone)]
enum Element {
    Track(usize),
    Pad(usize),
    Via(usize),
    Area(usize),
}

/// A dark copper polygon (outline and holes) and the net it was drawn in.
type Piece = (Vec<Vec<V>>, Option<String>);

/// A copper area of a layer.
#[derive(Debug, Clone)]
struct Area {
    layer: usize,
    outline: Vec<V>,
    holes: Vec<Vec<V>>,
    nets: Vec<String>,
}

/// A track of the new board.
#[derive(Debug, Clone)]
struct TrackOut {
    layer: usize,
    from: V,
    to: V,
    mid: Option<V>,
    width: f64,
    net: Option<String>,
}

/// A via of the new board.
#[derive(Debug, Clone)]
struct ViaOut {
    at: V,
    diameter: f64,
    drill: f64,
    span: (usize, usize),
    nets: Vec<String>,
}

/// Union–find.
struct Groups {
    parent: Vec<usize>,
}

impl Groups {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n).collect(),
        }
    }

    fn find(&mut self, mut a: usize) -> usize {
        while self.parent[a] != a {
            self.parent[a] = self.parent[self.parent[a]];
            a = self.parent[a];
        }
        a
    }

    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            self.parent[ra.max(rb)] = ra.min(rb);
        }
    }
}

/// The copper indices of a drill file's `Plated,1,4,…` function.
fn span_of(function: Option<&str>, count: usize) -> (usize, usize) {
    let last = count.saturating_sub(1);
    let Some(function) = function else {
        return (0, last);
    };
    let parts: Vec<&str> = function.split(',').collect();
    let a = parts.get(1).and_then(|p| p.parse::<usize>().ok());
    let b = parts.get(2).and_then(|p| p.parse::<usize>().ok());
    match (a, b) {
        (Some(a), Some(b)) if a >= 1 && b >= 1 => {
            let (a, b) = (a.min(b) - 1, a.max(b) - 1);
            (a.min(last), b.min(last))
        }
        _ => (0, last),
    }
}

/// The middle point of an arc.
fn arc_mid(from: V, to: V, center: V, ccw: bool) -> V {
    let a0 = (from.y - center.y).atan2(from.x - center.x);
    let a1 = (to.y - center.y).atan2(to.x - center.x);
    let mut sweep = if ccw { a1 - a0 } else { a0 - a1 };
    if sweep <= 0.0 {
        sweep += TAU;
    }
    let mid = if ccw {
        a0 + sweep / 2.0
    } else {
        a0 - sweep / 2.0
    };
    let r = from.dist(center);
    center.add(V::new(r * mid.cos(), r * mid.sin()))
}

/// The polygons a draw with a non-round aperture covers.
fn swept(aperture: &Aperture, points: &[V]) -> Polygons {
    let mut parts: Vec<Vec<Vec<V>>> = Vec::new();
    for pair in points.windows(2) {
        let mut hull: Vec<V> = Vec::new();
        for (_, s) in aperture
            .flash(pair[0])
            .into_iter()
            .chain(aperture.flash(pair[1]))
        {
            for polygon in s.outlines(0.0, TOLERANCE) {
                if let Some(ring) = polygon.first() {
                    hull.extend(ring.iter().copied());
                }
            }
        }
        let hull = convex_hull(hull);
        if hull.len() >= 3 {
            parts.push(vec![hull]);
        }
    }
    poly::union(&parts)
}

/// Most common name.
fn vote(names: &[String]) -> Option<(String, usize)> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for n in names {
        let n = n.trim();
        if n.is_empty() || n == "N/C" || n.starts_with("$NONE") {
            continue;
        }
        *counts.entry(n).or_insert(0) += 1;
    }
    let distinct = counts.len();
    counts
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(n, _)| (n.to_owned(), distinct))
}

/// Builds a board from Gerber, drill and netlist files.
///
/// # Errors
///
/// When no file has copper.
#[allow(
    clippy::too_many_lines,
    reason = "the steps of the conversion, in order"
)]
pub fn build(sources: &[Source], name: &str) -> Result<Built, String> {
    let mut summary = Summary::default();
    let mut notes: Vec<Note> = Vec::new();

    // Read every file.
    let mut copper_sources: Vec<(Position, &Source, Image)> = Vec::new();
    let mut others: Vec<(Role, &Source, Image)> = Vec::new();
    let mut drills: Vec<(&Source, Image)> = Vec::new();
    let mut netlist: Vec<Point356> = Vec::new();
    for source in sources {
        match source.role {
            Role::Copper(position) => {
                copper_sources.push((position, source, read::gerber_primitives(&source.text)));
            }
            Role::Drill => drills.push((source, read::excellon(&source.text))),
            Role::Netlist => netlist.extend(ipc356::read(&source.text)),
            Role::Ignore => {}
            role => others.push((role, source, read::gerber_primitives(&source.text))),
        }
    }
    if copper_sources.is_empty() {
        return Err("no copper layer among the files".to_owned());
    }
    copper_sources.sort_by_key(|(p, s, _)| (*p, s.name.clone()));
    let count = copper_sources.len();
    let layer_count = if count <= 1 { 1 } else { count + count % 2 };
    let stack = CopperLayer::stack(u8::try_from(layer_count).unwrap_or(2));
    let copper_layer = |i: usize| -> CopperLayer {
        if count > 1 && i == count - 1 {
            CopperLayer::Bottom
        } else {
            stack.get(i).copied().unwrap_or(CopperLayer::Top)
        }
    };
    summary.layers = layer_count;
    for (_, source, image) in &copper_sources {
        if !image.warnings.is_empty() {
            notes.push(note(
                "warnings",
                &[source.name.clone(), image.warnings.len().to_string()],
            ));
        }
    }

    // Holes.
    let mut holes: Vec<HoleIn> = Vec::new();
    for (_, image) in &drills {
        let span = span_of(image.function.as_deref(), count);
        let file_plated = image
            .function
            .as_deref()
            .map(|f| !f.starts_with("NonPlated"));
        for Hit {
            at,
            end,
            diameter,
            plated,
            function,
        } in &image.hits
        {
            if *diameter <= 0.0 {
                continue;
            }
            let via = function.as_deref().and_then(|f| {
                if f.contains("ViaDrill") {
                    Some(true)
                } else if f.contains("ComponentDrill") || f.contains("MechanicalDrill") {
                    Some(false)
                } else {
                    None
                }
            });
            holes.push(HoleIn {
                at: *at,
                end: *end,
                diameter: *diameter,
                plated: plated.or(file_plated).unwrap_or(true),
                via,
                span,
            });
        }
    }
    summary.holes = holes.len();
    if drills.is_empty() {
        notes.push(note("noDrill", &[]));
    }

    // Copper primitives.
    let mut flashes: Vec<Flash> = Vec::new();
    let mut tracks: Vec<TrackOut> = Vec::new();
    let mut dark_areas: Vec<Vec<Piece>> = vec![Vec::new(); count];
    let mut clear_areas: Vec<Vec<Vec<Vec<V>>>> = vec![Vec::new(); count];
    let mut odd_draws = 0_usize;
    for (layer, (_, _, image)) in copper_sources.iter().enumerate() {
        for p in &image.primitives {
            let Primitive {
                dark,
                kind,
                aperture,
                function,
                net,
                pin,
                ..
            } = p;
            if !dark {
                // Clear objects cut the copper areas.
                let shapes: Vec<Shape> = match kind {
                    PrimitiveKind::Flash { at } => aperture
                        .as_ref()
                        .map(|a| a.flash(*at).into_iter().map(|(_, s)| s).collect())
                        .unwrap_or_default(),
                    PrimitiveKind::Line { from, to } => match aperture.as_deref() {
                        Some(Aperture::Circle(d)) => vec![Shape::stadium(*from, *to, d / 2.0)],
                        _ => Vec::new(),
                    },
                    PrimitiveKind::Arc { .. } => Vec::new(),
                    PrimitiveKind::Region { contours } => contours
                        .iter()
                        .map(|c| Shape::polygon(c.clone(), Vec::new(), 0.0))
                        .collect(),
                };
                for s in shapes {
                    clear_areas[layer].extend(s.outlines(0.0, TOLERANCE));
                }
                continue;
            }
            match kind {
                PrimitiveKind::Flash { at } => {
                    let Some(aperture) = aperture else { continue };
                    let shapes = aperture.flash(*at);
                    let Some(geom) = fit(&shapes) else { continue };
                    let shape = pad_copper(&geom);
                    flashes.push(Flash {
                        layer,
                        geom,
                        shape,
                        net: net.clone(),
                        pin: pin.clone(),
                        function: function.clone(),
                    });
                }
                PrimitiveKind::Line { from, to } => match aperture.as_deref() {
                    Some(Aperture::Circle(d)) if *d > 0.0 => {
                        if from.dist(*to) < 1.0 {
                            // A dot: a round pad.
                            let geom = PadGeom {
                                shape: PadShape::Circle,
                                w: *d,
                                h: *d,
                                angle: 0.0,
                                at: *from,
                            };
                            let shape = pad_copper(&geom);
                            flashes.push(Flash {
                                layer,
                                geom,
                                shape,
                                net: net.clone(),
                                pin: pin.clone(),
                                function: function.clone(),
                            });
                        } else {
                            tracks.push(TrackOut {
                                layer,
                                from: *from,
                                to: *to,
                                mid: None,
                                width: *d,
                                net: net.clone(),
                            });
                        }
                    }
                    Some(other) => {
                        odd_draws += 1;
                        for polygon in swept(other, &[*from, *to]) {
                            dark_areas[layer].push((polygon, net.clone()));
                        }
                    }
                    None => {}
                },
                PrimitiveKind::Arc {
                    from,
                    to,
                    center,
                    ccw,
                } => match aperture.as_deref() {
                    Some(Aperture::Circle(d)) if *d > 0.0 => {
                        if from.dist(*to) < 1.0 {
                            // A full circle: two half arcs.
                            let opposite = center.sub(from.sub(*center));
                            for (a, b) in [(*from, opposite), (opposite, *from)] {
                                let mid = arc_mid(a, b, *center, *ccw);
                                tracks.push(TrackOut {
                                    layer,
                                    from: a,
                                    to: b,
                                    mid: Some(mid),
                                    width: *d,
                                    net: net.clone(),
                                });
                            }
                        } else {
                            tracks.push(TrackOut {
                                layer,
                                from: *from,
                                to: *to,
                                mid: Some(arc_mid(*from, *to, *center, *ccw)),
                                width: *d,
                                net: net.clone(),
                            });
                        }
                    }
                    Some(other) => {
                        odd_draws += 1;
                        let mid = arc_mid(*from, *to, *center, *ccw);
                        let points = geom::arc_points(*from, mid, *to, TOLERANCE);
                        for polygon in swept(other, &points) {
                            dark_areas[layer].push((polygon, net.clone()));
                        }
                    }
                    None => {}
                },
                PrimitiveKind::Region { contours } => {
                    let pad_region = pin.is_some()
                        || function.as_deref().is_some_and(|f| {
                            f.starts_with("SMDPad")
                                || f.starts_with("ComponentPad")
                                || f.starts_with("ConnectorPad")
                                || f.starts_with("BGAPad")
                        });
                    if pad_region && contours.len() == 1 {
                        let shapes =
                            vec![(true, Shape::polygon(contours[0].clone(), Vec::new(), 0.0))];
                        if let Some(geom) = fit(&shapes) {
                            let shape = pad_copper(&geom);
                            flashes.push(Flash {
                                layer,
                                geom,
                                shape,
                                net: net.clone(),
                                pin: pin.clone(),
                                function: function.clone(),
                            });
                            continue;
                        }
                    }
                    for c in contours {
                        dark_areas[layer].push((vec![c.clone()], net.clone()));
                    }
                }
            }
        }
    }
    if odd_draws > 0 {
        notes.push(note("oddDraws", &[odd_draws.to_string()]));
    }

    // Copper areas: dark regions united, clear objects removed.
    let mut areas: Vec<Area> = Vec::new();
    for layer in 0..count {
        if dark_areas[layer].is_empty() {
            continue;
        }
        let all: Vec<Vec<Vec<V>>> = dark_areas[layer].iter().map(|(p, _)| p.clone()).collect();
        let mut united = poly::union(&all);
        if !clear_areas[layer].is_empty() {
            united = poly::difference(&united, &clear_areas[layer]);
        }
        for polygon in united {
            let Some((outline, holes)) = polygon.split_first() else {
                continue;
            };
            if outline.len() < 3 {
                continue;
            }
            let shape = Shape::polygon(outline.clone(), holes.to_vec(), 0.0);
            let nets: Vec<String> = dark_areas[layer]
                .iter()
                .filter(|(p, _)| {
                    p.first()
                        .and_then(|r| r.first())
                        .is_some_and(|q| shape.contains(*q))
                })
                .filter_map(|(_, n)| n.clone())
                .collect();
            areas.push(Area {
                layer,
                outline: outline.clone(),
                holes: holes.to_vec(),
                nets,
            });
        }
    }

    // Holes with their copper: vias, through-hole pads, mounting holes.
    let mut used = vec![false; flashes.len()];
    let mut pads: Vec<PadOut> = Vec::new();
    let mut vias: Vec<ViaOut> = Vec::new();
    let ipc_at = |at: V, reach: f64| -> Option<&Point356> {
        netlist
            .iter()
            .filter(|p| p.at.dist(at) <= reach)
            .min_by(|a, b| a.at.dist(at).total_cmp(&b.at.dist(at)))
    };
    let mut flash_index: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let cell = |v: V| ((v.x / 1e6).floor() as i64, (v.y / 1e6).floor() as i64);
    for (i, f) in flashes.iter().enumerate() {
        let b = f.shape.bbox();
        let (x0, y0) = cell(b.min);
        let (x1, y1) = cell(b.max);
        for x in x0..=x1 {
            for y in y0..=y1 {
                flash_index.entry((x, y)).or_default().push(i);
            }
        }
    }
    let flashes_at = |p: V| -> Vec<usize> {
        flash_index
            .get(&cell(p))
            .map(|list| {
                list.iter()
                    .copied()
                    .filter(|i| flashes[*i].shape.contains(p))
                    .collect()
            })
            .unwrap_or_default()
    };
    for hole in &holes {
        let center = hole.end.map_or(hole.at, |end| {
            V::new(
                f64::midpoint(hole.at.x, end.x),
                f64::midpoint(hole.at.y, end.y),
            )
        });
        // The copper centred on the hole; other pads around it (a via in
        // a pad) stay pads.
        let found: Vec<usize> = flashes_at(center)
            .into_iter()
            .filter(|i| {
                !used[*i] && flashes[*i].geom.at.dist(center) <= hole.diameter / 2.0 + 1_000.0
            })
            .collect();
        let slot = hole.end.map(|end| hole.at.dist(end) + hole.diameter);
        let slot_angle = hole
            .end
            .map_or(0.0, |end| (end.y - hole.at.y).atan2(end.x - hole.at.x));
        if !hole.plated {
            // A mounting hole; copper around it becomes its ring.
            let copper = found
                .iter()
                .map(|i| &flashes[*i])
                .max_by(|a, b| (a.geom.w * a.geom.h).total_cmp(&(b.geom.w * b.geom.h)));
            let geom = copper.map_or_else(
                || PadGeom {
                    shape: if slot.is_some() {
                        PadShape::Oval
                    } else {
                        PadShape::Circle
                    },
                    w: slot.unwrap_or(hole.diameter),
                    h: hole.diameter,
                    angle: normal_angle(slot_angle),
                    at: center,
                },
                |f| f.geom.clone(),
            );
            for i in &found {
                used[*i] = true;
            }
            pads.push(PadOut {
                geom,
                kind: PadKind::NpThroughHole,
                layers: (0..count).collect(),
                drill: Some(Drill {
                    diameter: nm(hole.diameter),
                    slot_length: slot.map(nm),
                    offset: Point::ORIGIN,
                }),
                pin: None,
                nets: Vec::new(),
                mask: [None; 2],
                paste: [None; 2],
            });
            continue;
        }
        let candidates: Vec<&Flash> = found.iter().map(|i| &flashes[*i]).collect();
        let ipc = ipc_at(center, hole.diameter / 2.0 + 1_000.0);
        let via = if candidates.iter().any(|f| f.via_like()) || hole.via == Some(true) {
            true
        } else if candidates.iter().any(|f| f.part_like()) || hole.via == Some(false) {
            false
        } else if let Some(p) = ipc {
            p.designator == "VIA"
        } else {
            let round = candidates
                .iter()
                .all(|f| f.geom.shape == PadShape::Circle && f.geom.w <= 1_300_000.0);
            hole.diameter <= 600_000.0 && round && slot.is_none()
        };
        let nets: Vec<String> = candidates
            .iter()
            .filter_map(|f| f.net.clone())
            .chain(ipc.map(|p| p.net.clone()))
            .collect();
        if via {
            // Pads of parts with a via in them keep their own pad.
            let found: Vec<usize> = found
                .into_iter()
                .filter(|i| flashes[*i].via_like() || !flashes[*i].part_like())
                .collect();
            let diameter = found
                .iter()
                .map(|i| flashes[*i].geom.w.max(flashes[*i].geom.h))
                .fold(0.0, f64::max);
            let diameter = if diameter > hole.diameter {
                diameter
            } else {
                hole.diameter + 200_000.0
            };
            for i in &found {
                used[*i] = true;
            }
            vias.push(ViaOut {
                at: center,
                diameter,
                drill: hole.diameter,
                span: hole.span,
                nets,
            });
            continue;
        }
        // A through-hole pad: the copper of the top-most layer.
        let top = candidates.iter().min_by_key(|f| f.layer).copied();
        let geom = top.map_or_else(
            || PadGeom {
                shape: PadShape::Circle,
                w: hole.diameter,
                h: hole.diameter,
                angle: 0.0,
                at: center,
            },
            |f| f.geom.clone(),
        );
        let pin = candidates.iter().find_map(|f| f.pin.clone()).or_else(|| {
            ipc.filter(|p| p.designator != "VIA" && !p.designator.is_empty())
                .map(|p| (p.designator.clone(), p.pin.clone()))
        });
        for i in &found {
            used[*i] = true;
        }
        let offset = center.sub(geom.at).rotate(-geom.angle);
        pads.push(PadOut {
            geom,
            kind: PadKind::ThroughHole,
            layers: (hole.span.0..=hole.span.1).collect(),
            drill: Some(Drill {
                diameter: nm(hole.diameter),
                slot_length: slot.map(nm),
                offset: if offset.len() < 1_000.0 {
                    Point::ORIGIN
                } else {
                    offset.point()
                },
            }),
            pin,
            nets,
            mask: [None; 2],
            paste: [None; 2],
        });
    }
    // The other flashes: surface pads.
    for (i, f) in flashes.iter().enumerate() {
        if used[i] {
            continue;
        }
        let ipc = ipc_at(f.geom.at, f.geom.w.max(f.geom.h) / 2.0);
        let pin = f.pin.clone().or_else(|| {
            ipc.filter(|p| p.designator != "VIA" && !p.designator.is_empty())
                .map(|p| (p.designator.clone(), p.pin.clone()))
        });
        pads.push(PadOut {
            geom: f.geom.clone(),
            kind: PadKind::Smd,
            layers: vec![f.layer],
            drill: None,
            pin,
            nets: f
                .net
                .iter()
                .cloned()
                .chain(ipc.map(|p| p.net.clone()))
                .collect(),
            mask: [None; 2],
            paste: [None; 2],
        });
    }

    // Connections: copper that touches is one net.
    let mut elements: Vec<Element> = Vec::new();
    let mut nodes: Vec<(usize, Shape, usize)> = Vec::new();
    for (i, t) in tracks.iter().enumerate() {
        let e = elements.len();
        elements.push(Element::Track(i));
        match t.mid {
            Some(mid) => {
                let points = geom::arc_points(t.from, mid, t.to, TOLERANCE);
                for pair in points.windows(2) {
                    nodes.push((t.layer, Shape::stadium(pair[0], pair[1], t.width / 2.0), e));
                }
            }
            None => nodes.push((t.layer, Shape::stadium(t.from, t.to, t.width / 2.0), e)),
        }
    }
    for (i, p) in pads.iter().enumerate() {
        let e = elements.len();
        elements.push(Element::Pad(i));
        let shape = pad_copper(&p.geom);
        for layer in &p.layers {
            nodes.push((*layer, shape.clone(), e));
        }
    }
    for (i, v) in vias.iter().enumerate() {
        let e = elements.len();
        elements.push(Element::Via(i));
        for layer in v.span.0..=v.span.1 {
            nodes.push((layer, Shape::disc(v.at, v.diameter / 2.0), e));
        }
    }
    for (i, a) in areas.iter().enumerate() {
        let e = elements.len();
        elements.push(Element::Area(i));
        nodes.push((
            a.layer,
            Shape::polygon(a.outline.clone(), a.holes.clone(), 0.0),
            e,
        ));
    }
    let mut groups = Groups::new(elements.len());
    for layer in 0..count {
        let on: Vec<&(usize, Shape, usize)> = nodes.iter().filter(|n| n.0 == layer).collect();
        let tree = rstar::RTree::bulk_load(
            on.iter()
                .enumerate()
                .map(|(i, n)| {
                    let b = n.1.bbox().grow(1.0);
                    rstar::primitives::GeomWithData::new(
                        rstar::primitives::Rectangle::from_corners(
                            [b.min.x, b.min.y],
                            [b.max.x, b.max.y],
                        ),
                        i,
                    )
                })
                .collect(),
        );
        for (i, n) in on.iter().enumerate() {
            let b = n.1.bbox().grow(1.0);
            let envelope = rstar::AABB::from_corners([b.min.x, b.min.y], [b.max.x, b.max.y]);
            for hit in tree.locate_in_envelope_intersecting(envelope) {
                let j = hit.data;
                if j <= i || on[j].2 == n.2 {
                    continue;
                }
                if groups.find(n.2) == groups.find(on[j].2) {
                    continue;
                }
                if n.1.touches(&on[j].1) {
                    groups.join(n.2, on[j].2);
                }
            }
        }
    }

    // Net names: the X2 or netlist names of each group, else made up.
    let mut by_group: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for e in 0..elements.len() {
        by_group.entry(groups.find(e)).or_default().push(e);
    }
    let element_nets = |e: &Element| -> Vec<String> {
        match e {
            Element::Track(i) => tracks[*i].net.iter().cloned().collect(),
            Element::Pad(i) => pads[*i].nets.clone(),
            Element::Via(i) => vias[*i].nets.clone(),
            Element::Area(i) => areas[*i].nets.clone(),
        }
    };
    let mut group_net: HashMap<usize, String> = HashMap::new();
    let mut shorts: Vec<String> = Vec::new();
    let mut generated = 0_usize;
    let mut named = std::collections::BTreeSet::new();
    for (root, members) in &by_group {
        let names: Vec<String> = members
            .iter()
            .flat_map(|e| element_nets(&elements[*e]))
            .collect();
        if let Some((name, distinct)) = vote(&names) {
            if distinct > 1 {
                let mut all: Vec<String> = names
                    .iter()
                    .filter(|n| !n.is_empty() && *n != "N/C")
                    .cloned()
                    .collect();
                all.sort();
                all.dedup();
                shorts.push(all.join(", "));
            }
            named.insert(name.clone());
            group_net.insert(*root, name);
            continue;
        }
        let has_pad = members
            .iter()
            .any(|e| matches!(elements[*e], Element::Pad(_)));
        if members.len() < 2
            || !has_pad
                && !members
                    .iter()
                    .any(|e| matches!(elements[*e], Element::Via(_)))
        {
            continue;
        }
        // KiCad's way: Net-(D1-Pad2) after the first pad with a pin.
        let first_pin = members
            .iter()
            .filter_map(|e| match elements[*e] {
                Element::Pad(i) => pads[i].pin.clone(),
                _ => None,
            })
            .min_by(|a, b| natural_cmp(&a.0, &b.0).then(natural_cmp(&a.1, &b.1)));
        generated += 1;
        let name = first_pin.map_or_else(
            || format!("Net-{generated}"),
            |(d, p)| format!("Net-({d}-Pad{p})"),
        );
        group_net.insert(*root, name);
    }
    if !shorts.is_empty() {
        notes.push(note(
            "shorts",
            &[shorts.len().to_string(), shorts.join("; ")],
        ));
    }
    let mut net_ids: BTreeMap<String, Id> = BTreeMap::new();
    let mut net_of = |e: usize, groups: &mut Groups| -> Option<Id> {
        let name = group_net.get(&groups.find(e))?;
        Some(*net_ids.entry(name.clone()).or_insert_with(Id::random))
    };
    let mut element_net: Vec<Option<Id>> = Vec::with_capacity(elements.len());
    for e in 0..elements.len() {
        element_net.push(net_of(e, &mut groups));
    }

    // Solder mask and paste: openings over pads set their margins.
    let mut drawings: Vec<(Layer, Vec<Geometry>, f64, bool)> = Vec::new();
    let mut via_openings = 0_usize;
    for (role, _, image) in &others {
        let (side, mask) = match role {
            Role::Mask(s) => (*s, true),
            Role::Paste(s) => (*s, false),
            _ => continue,
        };
        let outer = if side == Side::Top { 0 } else { count - 1 };
        let si = usize::from(side == Side::Bottom);
        for p in image.primitives.iter().filter(|p| p.dark) {
            let shapes = match &p.kind {
                PrimitiveKind::Flash { at } => p.aperture.as_ref().map(|a| a.flash(*at)),
                PrimitiveKind::Region { contours } if contours.len() == 1 => Some(vec![(
                    true,
                    Shape::polygon(contours[0].clone(), Vec::new(), 0.0),
                )]),
                _ => None,
            };
            let geom = shapes.as_ref().and_then(|s| fit(s));
            let matched = geom.as_ref().and_then(|g| {
                pads.iter_mut().find(|pad| {
                    pad.layers.contains(&outer)
                        && pad.geom.at.dist(g.at) < 2_000.0
                        && if mask {
                            pad.mask[si].is_none()
                        } else {
                            pad.paste[si].is_none()
                        }
                })
            });
            if let (Some(pad), Some(g)) = (matched, geom.as_ref()) {
                let margin = ((g.w - pad.geom.w) + (g.h - pad.geom.h)) / 4.0;
                if mask {
                    pad.mask[si] = Some(margin);
                } else {
                    pad.paste[si] = Some(margin);
                }
                continue;
            }
            if mask
                && let Some(g) = &geom
                && vias.iter().any(|v| v.at.dist(g.at) < 2_000.0)
            {
                via_openings += 1;
                continue;
            }
            let layer = if mask {
                Layer::SolderMask(side)
            } else {
                Layer::Paste(side)
            };
            drawing_of(p, layer, &mut drawings);
        }
    }
    if via_openings > 0 {
        notes.push(note("viaOpenings", &[via_openings.to_string()]));
    }

    // Silkscreen and outline.
    let mut outline_found = false;
    for (role, _, image) in &others {
        let layer = match role {
            Role::Silk(s) => Layer::Silkscreen(*s),
            Role::Outline => {
                outline_found = true;
                Layer::Outline
            }
            _ => continue,
        };
        for p in image.primitives.iter().filter(|p| p.dark) {
            if layer == Layer::Outline && matches!(p.kind, PrimitiveKind::Flash { .. }) {
                continue;
            }
            drawing_of(p, layer, &mut drawings);
        }
    }

    // Bounds and the shift to (0, 0).
    let mut lo = V::new(f64::MAX, f64::MAX);
    let mut hi = V::new(f64::MIN, f64::MIN);
    let mut grow = |b: geom::BBox| {
        lo = V::new(lo.x.min(b.min.x), lo.y.min(b.min.y));
        hi = V::new(hi.x.max(b.max.x), hi.y.max(b.max.y));
    };
    let outline_geoms: Vec<&Geometry> = drawings
        .iter()
        .filter(|d| d.0 == Layer::Outline)
        .flat_map(|d| d.1.iter())
        .collect();
    for g in &outline_geoms {
        if let Some(r) = g.bounds() {
            grow(geom::BBox {
                min: V::new(r.min.x as f64, r.min.y as f64),
                max: V::new(r.max.x as f64, r.max.y as f64),
            });
        }
    }
    if outline_geoms.is_empty() {
        for n in &nodes {
            grow(n.1.bbox());
        }
        if lo.x <= hi.x {
            // No outline: a rectangle 1 mm around the copper.
            lo = lo.sub(V::new(1e6, 1e6));
            hi = hi.add(V::new(1e6, 1e6));
            drawings.push((
                Layer::Outline,
                vec![Geometry::Rect {
                    start: lo.point(),
                    end: hi.point(),
                }],
                100_000.0,
                false,
            ));
            notes.push(note(
                if outline_found {
                    "emptyOutline"
                } else {
                    "noOutline"
                },
                &[],
            ));
        }
    }
    if lo.x > hi.x {
        lo = V::new(0.0, 0.0);
    }
    let shift = V::new(-lo.x, -lo.y);
    let shift_point = |p: Point| Point::new(p.x + nm(shift.x), p.y + nm(shift.y));
    let at = |v: V| v.add(shift).point();
    summary.shift = [nm(shift.x), nm(shift.y)];

    // The board.
    let mut pcb = Pcb::new(
        Id::random(),
        name,
        Stackup::standard(
            u8::try_from(layer_count).unwrap_or(2),
            ew_model::pcb::STANDARD_THICKNESS,
        ),
    );
    for (name, id) in &net_ids {
        pcb.nets.insert(Net {
            id: *id,
            name: name.clone(),
            class: String::new(),
        });
    }
    summary.nets = net_ids.len();
    summary.named_nets = net_ids.keys().filter(|n| named.contains(*n)).count();
    if summary.named_nets == 0 && summary.nets > 0 {
        notes.push(note("generatedNets", &[summary.nets.to_string()]));
    }
    for (e, element) in elements.iter().enumerate() {
        let net = element_net[e];
        match element {
            Element::Track(i) => {
                let t = &tracks[*i];
                pcb.tracks.insert(Track {
                    id: Id::random(),
                    layer: copper_layer(t.layer),
                    net,
                    width: nm(t.width),
                    start: at(t.from),
                    end: at(t.to),
                    mid: t.mid.map(at),
                    locked: false,
                });
                summary.tracks += 1;
            }
            Element::Via(i) => {
                let v = &vias[*i];
                pcb.vias.insert(Via {
                    id: Id::random(),
                    at: at(v.at),
                    diameter: nm(v.diameter),
                    drill: nm(v.drill),
                    net,
                    from: copper_layer(v.span.0),
                    to: copper_layer(v.span.1),
                    micro: false,
                    fill: None,
                    locked: false,
                });
                summary.vias += 1;
            }
            Element::Area(i) => {
                let a = &areas[*i];
                let layer = copper_layer(a.layer);
                let points: Vec<Point> = a.outline.iter().map(|p| at(*p)).collect();
                let holes: Vec<Vec<Point>> = a
                    .holes
                    .iter()
                    .map(|h| h.iter().map(|p| at(*p)).collect())
                    .collect();
                pcb.zones.insert(Zone {
                    id: Id::random(),
                    name: String::new(),
                    net,
                    layers: vec![layer],
                    outline: points.clone(),
                    holes: Vec::new(),
                    priority: 0,
                    keepout: None,
                    fill: ZoneFill {
                        island_removal: IslandRemoval::Never,
                        ..ZoneFill::default()
                    },
                    filled: vec![FilledArea {
                        layer,
                        points,
                        holes,
                    }],
                    teardrop: false,
                    flex: None,
                });
                summary.zones += 1;
            }
            Element::Pad(_) => {}
        }
    }

    // Pads into footprints: by designator, else one footprint per pad.
    let mut parts: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut loose: Vec<usize> = Vec::new();
    let pad_elements: HashMap<usize, usize> = elements
        .iter()
        .enumerate()
        .filter_map(|(e, el)| match el {
            Element::Pad(i) => Some((*i, e)),
            _ => None,
        })
        .collect();
    for (i, pad) in pads.iter().enumerate() {
        match &pad.pin {
            Some((designator, _)) if !designator.is_empty() => {
                parts.entry(designator.clone()).or_default().push(i);
            }
            _ => loose.push(i),
        }
    }
    let footprint = |designator: String, footprint: String, members: &[usize], pcb: &mut Pcb| {
        let mut lo = V::new(f64::MAX, f64::MAX);
        let mut hi = V::new(f64::MIN, f64::MIN);
        for i in members {
            let b = pad_copper(&pads[*i].geom).bbox();
            lo = V::new(lo.x.min(b.min.x), lo.y.min(b.min.y));
            hi = V::new(hi.x.max(b.max.x), hi.y.max(b.max.y));
        }
        let origin = V::new(f64::midpoint(lo.x, hi.x), f64::midpoint(lo.y, hi.y));
        let smd: Vec<&PadOut> = members
            .iter()
            .map(|i| &pads[*i])
            .filter(|p| p.kind == PadKind::Smd)
            .collect();
        let bottom = !smd.is_empty() && smd.iter().all(|p| p.layers == [count - 1] && count > 1);
        let side = if bottom { Side::Bottom } else { Side::Top };
        let mut out_pads = Vec::new();
        for (k, i) in members.iter().enumerate() {
            let p = &pads[*i];
            let mut local = p.geom.clone();
            let d = p.geom.at.sub(origin);
            if bottom {
                local.at = V::new(-d.x, d.y);
                local.angle = normal_angle(PI - p.geom.angle);
            } else {
                local.at = d;
            }
            if let PadShape::Custom { points } = &mut local.shape
                && bottom
            {
                for q in points.iter_mut() {
                    q.x = -q.x;
                }
            }
            let mut layers: Vec<LayerSpec> = Vec::new();
            if p.kind == PadKind::Smd {
                layers.push(LayerSpec::Layer(Layer::Copper(
                    if p.layers[0] == 0 || bottom {
                        CopperLayer::Top
                    } else {
                        copper_layer(p.layers[0])
                    },
                )));
                let si = usize::from(bottom);
                if p.mask[si].is_some() {
                    layers.push(LayerSpec::Layer(Layer::SolderMask(Side::Top)));
                }
                if p.paste[si].is_some() {
                    layers.push(LayerSpec::Layer(Layer::Paste(Side::Top)));
                }
            } else {
                layers.push(LayerSpec::AllCopper);
                if p.mask[0].is_some() || p.mask[1].is_some() {
                    layers.push(LayerSpec::AllMask);
                }
            }
            let mut pad = model_pad(&local, p.kind, layers, p.drill);
            pad.number = p
                .pin
                .as_ref()
                .map_or_else(|| (k + 1).to_string(), |(_, n)| n.clone());
            if p.kind == PadKind::NpThroughHole {
                pad.number = String::new();
            }
            pad.net = pad_elements.get(i).and_then(|e| element_net[*e]);
            let si = usize::from(bottom);
            pad.mask_margin = p.mask[si]
                .or(p.mask[1 - si])
                .map(nm)
                .filter(|m| m.abs() > 500);
            pad.paste_margin = p.paste[si].map(nm).filter(|m| m.abs() > 500);
            out_pads.push(pad);
        }
        let mounting = if members
            .iter()
            .any(|i| pads[*i].kind == PadKind::ThroughHole)
        {
            Mounting::ThroughHole
        } else if members
            .iter()
            .all(|i| pads[*i].kind == PadKind::NpThroughHole)
        {
            Mounting::Other
        } else {
            Mounting::Smd
        };
        pcb.footprints.insert(FootprintInstance {
            id: Id::random(),
            component: None,
            footprint,
            designator,
            value: String::new(),
            at: at(origin),
            rotation: Angle::ZERO,
            side,
            locked: false,
            pads: out_pads,
            graphics: Vec::new(),
            texts: Vec::new(),
            models: Vec::new(),
            properties: BTreeMap::new(),
            attributes: FootprintAttributes {
                mounting,
                ..FootprintAttributes::default()
            },
            keepouts: Vec::new(),
            net_ties: Vec::new(),
        });
    };
    for (designator, members) in &parts {
        footprint(
            designator.clone(),
            format!("Gerber:{designator}"),
            members,
            &mut pcb,
        );
        summary.parts += 1;
    }
    let mut holes_n = 0;
    let mut pads_n = 0;
    loose.sort_by(|a, b| {
        let (pa, pb) = (pads[*a].geom.at, pads[*b].geom.at);
        pb.y.total_cmp(&pa.y).then(pa.x.total_cmp(&pb.x))
    });
    for i in loose {
        if pads[i].kind == PadKind::NpThroughHole {
            holes_n += 1;
            footprint(
                format!("H{holes_n}"),
                "MountingHole".to_owned(),
                &[i],
                &mut pcb,
            );
        } else {
            pads_n += 1;
            footprint(
                format!("P{pads_n}"),
                "Gerber:Pad".to_owned(),
                &[i],
                &mut pcb,
            );
            summary.loose_pads += 1;
        }
    }
    summary.pads = pads.len();
    if summary.loose_pads > 0 {
        notes.push(note("loosePads", &[summary.loose_pads.to_string()]));
    }

    // Drawings.
    for (layer, geometries, width, filled) in drawings {
        for geometry in geometries {
            pcb.shapes.insert(BoardShape {
                id: Id::random(),
                layer,
                geometry: shift_geometry(&geometry, &shift_point),
                width: nm(width),
                filled,
            });
            summary.drawings += 1;
        }
    }
    summary.notes = notes;
    Ok(Built { pcb, summary })
}

/// A geometry moved point by point.
fn shift_geometry(g: &Geometry, f: &dyn Fn(Point) -> Point) -> Geometry {
    match g {
        Geometry::Line { start, end } => Geometry::Line {
            start: f(*start),
            end: f(*end),
        },
        Geometry::Rect { start, end } => Geometry::Rect {
            start: f(*start),
            end: f(*end),
        },
        Geometry::Circle { center, radius } => Geometry::Circle {
            center: f(*center),
            radius: *radius,
        },
        Geometry::Arc { start, mid, end } => Geometry::Arc {
            start: f(*start),
            mid: f(*mid),
            end: f(*end),
        },
        Geometry::Polyline { points } => Geometry::Polyline {
            points: points.iter().map(|p| f(*p)).collect(),
        },
        Geometry::Polygon { points } => Geometry::Polygon {
            points: points.iter().map(|p| f(*p)).collect(),
        },
        Geometry::Bezier {
            start,
            control1,
            control2,
            end,
        } => Geometry::Bezier {
            start: f(*start),
            control1: f(*control1),
            control2: f(*control2),
            end: f(*end),
        },
    }
}

/// A drawing of a primitive: lines and arcs with their width, flashes and
/// regions as filled polygons.
fn drawing_of(p: &Primitive, layer: Layer, out: &mut Vec<(Layer, Vec<Geometry>, f64, bool)>) {
    let width = match p.aperture.as_deref() {
        Some(Aperture::Circle(d) | Aperture::Polygon(d, ..)) => *d,
        Some(Aperture::Rect(w, h) | Aperture::Obround(w, h)) => w.min(*h),
        _ => 100_000.0,
    };
    match &p.kind {
        PrimitiveKind::Line { from, to } => {
            out.push((
                layer,
                vec![Geometry::Line {
                    start: from.point(),
                    end: to.point(),
                }],
                width,
                false,
            ));
        }
        PrimitiveKind::Arc {
            from,
            to,
            center,
            ccw,
        } => {
            let g = if from.dist(*to) < 1.0 {
                Geometry::Circle {
                    center: center.point(),
                    radius: nm(from.dist(*center)),
                }
            } else {
                Geometry::Arc {
                    start: from.point(),
                    mid: arc_mid(*from, *to, *center, *ccw).point(),
                    end: to.point(),
                }
            };
            out.push((layer, vec![g], width, false));
        }
        PrimitiveKind::Flash { at } => {
            let Some(aperture) = &p.aperture else { return };
            if let Aperture::Circle(d) = **aperture {
                out.push((
                    layer,
                    vec![Geometry::Circle {
                        center: at.point(),
                        radius: nm(d / 2.0),
                    }],
                    0.0,
                    true,
                ));
                return;
            }
            let polygons = union_of(&aperture.flash(*at), TOLERANCE);
            out.push((layer, filled(&polygons), 0.0, true));
        }
        PrimitiveKind::Region { contours } => {
            let rings: Vec<Vec<Vec<V>>> = contours.iter().map(|c| vec![c.clone()]).collect();
            let polygons = poly::union(&rings);
            out.push((layer, filled(&polygons), 0.0, true));
        }
    }
}

/// Filled polygons, holes joined to their outline.
fn filled(polygons: &Polygons) -> Vec<Geometry> {
    polygons
        .iter()
        .filter_map(|polygon| {
            let (outline, holes) = polygon.split_first()?;
            (outline.len() >= 3).then(|| Geometry::Polygon {
                points: fracture(outline, holes).into_iter().map(V::point).collect(),
            })
        })
        .collect()
}

/// The keys of the roles for the app, top to bottom.
#[must_use]
pub fn roles(inner: u8) -> Vec<String> {
    let mut out = vec!["cu.top".to_owned()];
    out.extend((1..=inner).map(|n| format!("cu.in{n}")));
    out.push("cu.bottom".to_owned());
    for s in ["top", "bottom"] {
        out.push(format!("mask.{s}"));
        out.push(format!("paste.{s}"));
        out.push(format!("silk.{s}"));
    }
    out.extend(["outline", "drill", "netlist", "ignore"].map(str::to_owned));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roles_from_names_and_functions() {
        let gerber = |f: &str| format!("%FSLAX46Y46*%\n%MOMM*%\n%TF.FileFunction,{f}*%\nM02*\n");
        assert_eq!(
            classify("x.gbr", &gerber("Copper,L1,Top")),
            Role::Copper(Position::Top)
        );
        assert_eq!(
            classify("x.gbr", &gerber("Copper,L3,Inr")),
            Role::Copper(Position::Inner(2))
        );
        assert_eq!(
            classify("x.gbr", &gerber("Copper,L4,Bot")),
            Role::Copper(Position::Bottom)
        );
        assert_eq!(
            classify("x.gbr", &gerber("Soldermask,Bot")),
            Role::Mask(Side::Bottom)
        );
        assert_eq!(classify("x.gbr", &gerber("Profile,NP")), Role::Outline);
        let plain = "%FSLAX46Y46*%\n%MOMM*%\nM02*\n";
        assert_eq!(classify("board.GTL", plain), Role::Copper(Position::Top));
        assert_eq!(
            classify("board.g2", plain),
            Role::Copper(Position::Inner(2))
        );
        assert_eq!(
            classify("board-B_Cu.gbr", plain),
            Role::Copper(Position::Bottom)
        );
        assert_eq!(
            classify("board-In1_Cu.gbr", plain),
            Role::Copper(Position::Inner(1))
        );
        assert_eq!(classify("board-F_Mask.gbr", plain), Role::Mask(Side::Top));
        assert_eq!(
            classify("board-B_Silkscreen.gbr", plain),
            Role::Silk(Side::Bottom)
        );
        assert_eq!(classify("board-Edge_Cuts.gbr", plain), Role::Outline);
        assert_eq!(classify("board.sts", plain), Role::Mask(Side::Bottom));
        assert_eq!(classify("readme.gbr", plain), Role::Ignore);
        assert_eq!(classify("x.drl", "M48\nMETRIC\n%\nM30\n"), Role::Drill);
        for role in roles(2) {
            assert_eq!(role.parse::<Role>().unwrap().to_string(), role);
        }
    }

    #[test]
    fn flashes_fit_the_pad_shapes() {
        let at = V::new(1e6, 2e6);
        let circle = fit(&Aperture::Circle(1e6).flash(at)).unwrap();
        assert_eq!(circle.shape, PadShape::Circle);
        let rect = fit(&Aperture::Rect(2e6, 1e6).flash(at)).unwrap();
        assert_eq!(rect.shape, PadShape::Rect);
        assert!((rect.w - 2e6).abs() < 1.0 && (rect.h - 1e6).abs() < 1.0);
        assert!(rect.at.dist(at) < 1.0);
        let oval = fit(&Aperture::Obround(1e6, 3e6).flash(at)).unwrap();
        assert_eq!(oval.shape, PadShape::Oval);
        assert!((oval.angle - PI / 2.0).abs() < 1e-6, "{}", oval.angle);
        // KiCad's rounded rectangle macro: circles at the corners, a
        // polygon and two rectangles.
        let r = 250_000.0;
        let (w, h) = (2e6, 1.2e6);
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let mut shapes: Vec<(bool, Shape)> = corners
            .iter()
            .map(|(sx, sy)| {
                (
                    true,
                    Shape::disc(at.add(V::new(sx * (w / 2.0 - r), sy * (h / 2.0 - r))), r),
                )
            })
            .collect();
        let inner = |hw: f64, hh: f64| {
            vec![
                at.add(V::new(-hw, -hh)),
                at.add(V::new(hw, -hh)),
                at.add(V::new(hw, hh)),
                at.add(V::new(-hw, hh)),
            ]
        };
        shapes.push((
            true,
            Shape::polygon(inner(w / 2.0, h / 2.0 - r), Vec::new(), 0.0),
        ));
        shapes.push((
            true,
            Shape::polygon(inner(w / 2.0 - r, h / 2.0), Vec::new(), 0.0),
        ));
        let rounded = fit(&shapes).unwrap();
        let PadShape::RoundRect { ratio } = rounded.shape else {
            panic!("{rounded:?}");
        };
        assert!((f64::from(ratio) - r * 1000.0 / h).abs() <= 3.0, "{ratio}");
        assert!((rounded.w - w).abs() < 2_000.0 && (rounded.h - h).abs() < 2_000.0);
        // A turned rectangle (outline macro).
        let turned: Vec<V> = inner(1e6, 0.5e6)
            .into_iter()
            .map(|p| p.sub(at).rotate(0.5).add(at))
            .collect();
        let t = fit(&[(true, Shape::polygon(turned, Vec::new(), 0.0))]).unwrap();
        assert_eq!(t.shape, PadShape::Rect);
        assert!((t.angle - 0.5).abs() < 1e-3, "{}", t.angle);
        // A trapezoid stays a custom pad.
        let trapezoid = vec![
            V::new(0.0, 0.0),
            V::new(2e6, 0.0),
            V::new(1.5e6, 1e6),
            V::new(0.5e6, 1e6),
        ];
        let c = fit(&[(true, Shape::polygon(trapezoid, Vec::new(), 0.0))]).unwrap();
        assert!(matches!(c.shape, PadShape::Custom { .. }));
    }

    #[test]
    fn drill_spans() {
        assert_eq!(span_of(Some("Plated,1,4,PTH"), 4), (0, 3));
        assert_eq!(span_of(Some("Plated,1,2,Blind"), 4), (0, 1));
        assert_eq!(span_of(Some("NonPlated,1,2,NPTH"), 2), (0, 1));
        assert_eq!(span_of(None, 6), (0, 5));
    }
}
