//! ODB++ (format 8.1): the whole board as one product model — the layer
//! matrix with the stack-up, the features of every copper, mask, paste,
//! silkscreen and drill layer, the board profile, the packages, components
//! and nets (`eda/data`) and the CAD netlist for the electrical test.
//! Board makers and assembly houses read it instead of Gerber, drill,
//! placement and netlist files.
//!
//! The product model is a folder tree; [`tgz`] packs it the usual way, as a
//! gzip-compressed tar file with the product model folder at its root.
//!
//! Conventions of the format, as the specification defines them:
//! coordinates in mm (or inches), symbol sizes in µm (or mils), angles
//! clockwise, pads first rotated and then mirrored along the x axis,
//! islands of surfaces clockwise and holes counter-clockwise.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::io::Write as _;

use ew_model::layer::{CopperLayer, Layer, Side};
use ew_model::pcb::{
    DielectricKind, FootprintInstance, Mounting, Pad, PadKind, PadShape, Pcb, StackupLayer,
};
use ew_pcb::geom::{self, Core, Shape, V, Xform};
use ew_pcb::items::{footprint_xform, pad_shape};
use ew_schematic::connectivity::natural_cmp;

use crate::OutputFile;
use crate::art::{BoardArt, Feature, Function};
use crate::drill::{Hole, HoleKind, holes};

/// Curves of custom shapes become segments within this deviation (nm).
const TOLERANCE: f64 = 1_000.0;

/// The step that holds the board.
pub const STEP: &str = "pcb";

/// Units of a product model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Units {
    /// Millimetres (symbol sizes in µm).
    #[default]
    Mm,
    /// Inches (symbol sizes in mils).
    Inch,
}

/// Context of the product model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// Application version.
    pub version: String,
    /// Creation time (ISO 8601); empty for reproducible files.
    pub created: String,
}

/// Number formats of one unit system.
#[derive(Debug, Clone, Copy)]
struct Fmt {
    inch: bool,
}

fn trimmed(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" || text.is_empty() {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

impl Fmt {
    /// A coordinate or length (mm or inches).
    fn at(self, nm: f64) -> String {
        if self.inch {
            trimmed(nm / 25_400_000.0, 7)
        } else {
            trimmed(nm / 1e6, 6)
        }
    }

    /// A point.
    fn p(self, v: V) -> String {
        format!("{} {}", self.at(v.x), self.at(v.y))
    }

    /// A symbol size (µm or mils).
    fn size(self, nm: f64) -> String {
        if self.inch {
            trimmed(nm / 25_400.0, 4)
        } else {
            trimmed(nm / 1e3, 3)
        }
    }

    const fn units(self) -> &'static str {
        if self.inch { "INCH" } else { "MM" }
    }
}

/// A clockwise angle in degrees, `0 ≤ a < 360`, from a counter-clockwise
/// one in radians.
fn clockwise(ccw: f64) -> String {
    let degrees = (-ccw.to_degrees()).rem_euclid(360.0);
    let text = trimmed(degrees, 3);
    if text == "360" { "0".to_owned() } else { text }
}

/// A counter-clockwise angle in radians as degrees `0 ≤ a < 360`.
fn degrees(ccw: f64) -> String {
    let text = trimmed(ccw.to_degrees().rem_euclid(360.0), 3);
    if text == "360" { "0".to_owned() } else { text }
}

/// A legal ODB++ entity name: lower case letters, digits, `-_.+`, at most
/// 64 characters, not starting with `.-+` and not ending with a dot.
#[must_use]
pub fn entity_name(text: &str, fallback: &str) -> String {
    let mut name: String = text
        .trim()
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.' | '+') {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    while name.ends_with('.') {
        name.pop();
    }
    if name.starts_with(['.', '-', '+']) {
        name.insert(0, 'b');
        name.truncate(64);
    }
    if name.is_empty() {
        fallback.to_owned()
    } else {
        name
    }
}

/// A name for space-separated records: printable ASCII without blanks and
/// semicolons.
fn word(text: &str) -> String {
    let out: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() && c != ';' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() { "_".to_owned() } else { out }
}

/// Unique words for names: the second `A` becomes `A_2`.
#[derive(Default)]
struct Unique {
    used: HashMap<String, usize>,
}

impl Unique {
    fn name(&mut self, text: &str) -> String {
        let base = word(text);
        let count = self.used.entry(base.clone()).or_insert(0);
        *count += 1;
        if *count == 1 {
            base
        } else {
            let name = format!("{base}_{count}");
            self.used.insert(name.clone(), 1);
            name
        }
    }
}

/// `yyyymmdd.hhmmss` of an ISO 8601 time.
fn odb_date(iso: &str) -> String {
    let digits: String = iso.chars().filter(char::is_ascii_digit).take(14).collect();
    if digits.len() == 14 {
        format!("{}.{}", &digits[..8], &digits[8..])
    } else {
        "19700101.000000".to_owned()
    }
}

/// The ODB++ name of a board layer.
#[must_use]
pub fn layer_name(layer: Layer) -> String {
    entity_name(&layer.to_string(), "layer")
}

/// What a pad flash looks like as a symbol.
enum Symbol {
    /// A standard symbol name, its centre and its clockwise rotation.
    Standard(String, V, String),
    /// A shape that needs a user-defined symbol: its contours relative to
    /// the flash point.
    User(Vec<Vec<Vec<V>>>),
}

/// The standard symbol of a shape: discs are `r`, stadiums `oval`,
/// rectangles (rounded or not) `rect`; anything else is `None`.
fn standard_symbol(shape: &Shape, f: Fmt) -> Option<(String, V, f64)> {
    let r = shape.radius;
    match &shape.core {
        Core::Point(p) => (r > 0.0).then(|| (format!("r{}", f.size(2.0 * r)), *p, 0.0)),
        Core::Segment(a, b) => {
            let length = a.dist(*b);
            if r <= 0.0 {
                return None;
            }
            let center = V::new(f64::midpoint(a.x, b.x), f64::midpoint(a.y, b.y));
            if length < 1.0 {
                return Some((format!("r{}", f.size(2.0 * r)), center, 0.0));
            }
            let angle = (b.y - a.y).atan2(b.x - a.x);
            Some((
                format!("oval{}x{}", f.size(length + 2.0 * r), f.size(2.0 * r)),
                center,
                angle,
            ))
        }
        Core::Poly(poly) => {
            let ring = poly.outline();
            if !poly.holes().is_empty() || ring.len() != 4 {
                return None;
            }
            let e0 = ring[1].sub(ring[0]);
            let e1 = ring[2].sub(ring[1]);
            let e2 = ring[3].sub(ring[2]);
            let (w, h) = (e0.len(), e1.len());
            if w < 1.0 || h < 1.0 {
                return None;
            }
            // Right angles and opposite sides equal (within 1 nm).
            let dot = (e0.x * e1.x + e0.y * e1.y).abs() / (w * h);
            if dot > 1e-6 || e0.add(e2).len() > 2.0 {
                return None;
            }
            let center = V::new(
                (ring[0].x + ring[1].x + ring[2].x + ring[3].x) / 4.0,
                (ring[0].y + ring[1].y + ring[2].y + ring[3].y) / 4.0,
            );
            let angle = e0.y.atan2(e0.x);
            let name = if r > 0.0 {
                format!(
                    "rect{}x{}xr{}",
                    f.size(w + 2.0 * r),
                    f.size(h + 2.0 * r),
                    f.size(r)
                )
            } else {
                format!("rect{}x{}", f.size(w), f.size(h))
            };
            Some((name, center, angle))
        }
    }
}

fn symbol_of(shape: &Shape, at: V, f: Fmt) -> Symbol {
    if let Some((name, center, angle)) = standard_symbol(shape, f) {
        // Rectangles and ovals look the same turned half a turn.
        let angle = angle.rem_euclid(std::f64::consts::PI);
        return Symbol::Standard(name, center, clockwise(angle));
    }
    let contours = shape
        .outlines(0.0, TOLERANCE)
        .into_iter()
        .map(|polygon| {
            polygon
                .into_iter()
                .map(|ring| ring.into_iter().map(|p| p.sub(at)).collect())
                .collect()
        })
        .collect();
    Symbol::User(contours)
}

/// Writes the polygons of a surface: islands clockwise, holes
/// counter-clockwise, each ring closed.
fn contour(out: &mut String, f: Fmt, polygons: &[Vec<Vec<V>>]) {
    for polygon in polygons {
        for (i, ring) in polygon.iter().enumerate() {
            if ring.len() < 3 {
                continue;
            }
            let island = i == 0;
            let ccw = geom::signed_area2(ring) > 0.0;
            let mut points: Vec<V> = ring.clone();
            // Islands turn clockwise, holes counter-clockwise.
            if island == ccw {
                points.reverse();
            }
            let _ = writeln!(
                out,
                "OB {} {}",
                f.p(points[0]),
                if island { "I" } else { "H" }
            );
            for p in points[1..].iter().chain(std::iter::once(&points[0])) {
                let _ = writeln!(out, "OS {}", f.p(*p));
            }
            out.push_str("OE\n");
        }
    }
}

// Feature attributes, the same table in every features file.
const ATTR_PAD_USAGE: usize = 0;
const ATTR_SMD: usize = 1;
const ATTR_DRILL: usize = 2;
const ATTR_NAMES: [&str; 3] = [".pad_usage", ".smd", ".drill"];
// Options of `.pad_usage` and `.drill`.
const PAD_TOEPRINT: usize = 0;
const PAD_VIA: usize = 1;
const DRILL_PLATED: usize = 0;
const DRILL_NON_PLATED: usize = 1;
const DRILL_VIA: usize = 2;

/// One features file being written.
struct Features {
    f: Fmt,
    symbols: Vec<String>,
    index: HashMap<String, usize>,
    body: String,
    count: usize,
}

impl Features {
    fn new(f: Fmt) -> Self {
        Self {
            f,
            symbols: Vec::new(),
            index: HashMap::new(),
            body: String::new(),
            count: 0,
        }
    }

    fn symbol(&mut self, name: &str) -> usize {
        if let Some(i) = self.index.get(name) {
            return *i;
        }
        let i = self.symbols.len();
        self.symbols.push(name.to_owned());
        self.index.insert(name.to_owned(), i);
        i
    }

    fn round(&mut self, width: f64) -> usize {
        // The format's smallest width is 1/400 µm.
        let name = format!("r{}", self.f.size(width.max(2.5)));
        self.symbol(&name)
    }

    /// Adds a feature line and returns its number in the file.
    fn push(&mut self, line: &str) -> usize {
        self.body.push_str(line);
        if !line.ends_with('\n') {
            self.body.push('\n');
        }
        self.count += 1;
        self.count - 1
    }

    fn pad(&mut self, symbol: usize, at: V, tool: usize, rotation: &str, attrs: &str) -> usize {
        let line = format!("P {} {symbol} P {tool} 8 {rotation}{attrs}", self.f.p(at));
        self.push(&line)
    }

    fn line(&mut self, a: V, b: V, width: f64, tool: usize, attrs: &str) -> usize {
        let symbol = self.round(width);
        let line = format!("L {} {} {symbol} P {tool}{attrs}", self.f.p(a), self.f.p(b));
        self.push(&line)
    }

    fn arc(&mut self, start: V, end: V, center: V, ccw: bool, width: f64) -> usize {
        let symbol = self.round(width);
        let line = format!(
            "A {} {} {} {symbol} P 0 {}",
            self.f.p(start),
            self.f.p(end),
            self.f.p(center),
            if ccw { "N" } else { "Y" }
        );
        self.push(&line)
    }

    fn surface(&mut self, polygons: &[Vec<Vec<V>>]) -> usize {
        let mut text = String::from("S P 0\n");
        contour(&mut text, self.f, polygons);
        text.push_str("SE\n");
        self.push(&text)
    }

    fn finish(&self) -> String {
        let mut out = format!(
            "UNITS={}\n#\n#Num Features\n#\nF {}\n#\n#Feature symbol names\n#\n",
            self.f.units(),
            self.count
        );
        for (i, name) in self.symbols.iter().enumerate() {
            let _ = writeln!(out, "${i} {name}");
        }
        out.push_str("#\n#Feature attribute names\n#\n");
        for (i, name) in ATTR_NAMES.iter().enumerate() {
            let _ = writeln!(out, "@{i} {name}");
        }
        out.push_str("#\n#Feature attribute text strings\n#\n#\n#Layer features\n#\n");
        out.push_str(&self.body);
        out
    }
}

/// What a copper feature belongs to, for the subnets of `eda/data`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Owner {
    /// A pad: side (0 top, 1 bottom), component and pad index.
    Pin(usize, usize, usize),
    /// A via, by its rounded position.
    Via(i64, i64),
    /// A track.
    Trace,
    /// A zone fill.
    Plane,
}

/// A feature reference in `eda/data`: hole or copper, layer, feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Fid {
    hole: bool,
    layer: usize,
    feature: usize,
}

/// A subnet of `eda/data`: its record and its features.
struct Subnet {
    head: String,
    fids: Vec<Fid>,
}

/// A component of one side.
struct Component<'a> {
    fp: &'a FootprintInstance,
    name: String,
    package: usize,
}

/// A package: one footprint shape, written from its first footprint.
struct Package<'a> {
    name: String,
    source: &'a FootprintInstance,
}

/// One pad's place in the component files.
#[derive(Clone, Copy)]
struct PinRef {
    side: usize,
    component: usize,
    pad: usize,
    at: V,
}

/// Matches flashes and holes to pads.
struct Pins {
    by_number: HashMap<(String, String), Vec<PinRef>>,
    holes: Vec<(V, PinRef)>,
}

impl Pins {
    fn find(&self, designator: &str, number: &str, at: V) -> Option<PinRef> {
        self.by_number
            .get(&(designator.to_owned(), number.to_owned()))?
            .iter()
            .min_by(|a, b| a.at.dist(at).total_cmp(&b.at.dist(at)))
            .copied()
    }

    fn hole(&self, at: V) -> Option<PinRef> {
        self.holes
            .iter()
            .filter(|(p, _)| p.dist(at) < 1_000.0)
            .min_by(|a, b| a.0.dist(at).total_cmp(&b.0.dist(at)))
            .map(|(_, pin)| *pin)
    }
}

/// The centre of a hole.
fn hole_center(hole: &Hole) -> V {
    hole.end.map_or(hole.start, |end| {
        V::new(
            f64::midpoint(hole.start.x, end.x),
            f64::midpoint(hole.start.y, end.y),
        )
    })
}

fn via_key(at: V) -> Owner {
    // Vias closer than 1 µm are the same via.
    Owner::Via(
        (at.x / 1_000.0).round() as i64,
        (at.y / 1_000.0).round() as i64,
    )
}

/// The rows of the matrix, top to bottom as the specification recommends.
#[derive(Debug, Clone)]
struct Row {
    name: String,
    context: &'static str,
    kind: &'static str,
    layer: Option<Layer>,
    extra: String,
}

/// The package key of a footprint: its name and the geometry of its pads.
fn package_key(fp: &FootprintInstance) -> String {
    let mut key = fp.footprint.clone();
    for pad in &fp.pads {
        let _ = write!(
            key,
            "|{}:{:?}:{:?}:{:?}:{:?}:{:?}:{:?}",
            pad.number, pad.at, pad.size, pad.shape, pad.rotation, pad.drill, pad.kind
        );
    }
    key
}

/// The outline record of a pad in package coordinates.
fn pin_outline(pad: &Pad, f: Fmt) -> String {
    if pad.shape == PadShape::Circle {
        return format!(
            "CR {} {} {}\n",
            f.at(pad.at.x as f64),
            f.at(pad.at.y as f64),
            f.at(pad.size.w as f64 / 2.0)
        );
    }
    let b = pad_shape(pad, &Xform::IDENTITY, 0.0).bbox();
    format!(
        "RC {} {} {} {}\n",
        f.at(b.min.x),
        f.at(b.min.y),
        f.at(b.max.x - b.min.x),
        f.at(b.max.y - b.min.y)
    )
}

/// A package record with its outline and pins.
fn package_record(name: &str, fp: &FootprintInstance, f: Fmt) -> String {
    let mut lo = V::new(f64::MAX, f64::MAX);
    let mut hi = V::new(f64::MIN, f64::MIN);
    let mut grow = |b: geom::BBox| {
        lo = V::new(lo.x.min(b.min.x), lo.y.min(b.min.y));
        hi = V::new(hi.x.max(b.max.x), hi.y.max(b.max.y));
    };
    for pad in &fp.pads {
        grow(pad_shape(pad, &Xform::IDENTITY, 0.0).bbox());
    }
    for graphic in &fp.graphics {
        if let Some(r) = graphic.geometry.bounds() {
            grow(geom::BBox {
                min: V::new(r.min.x as f64, r.min.y as f64),
                max: V::new(r.max.x as f64, r.max.y as f64),
            });
        }
    }
    if lo.x > hi.x {
        lo = V::new(-500_000.0, -500_000.0);
        hi = V::new(500_000.0, 500_000.0);
    }
    let mut pitch: Option<f64> = None;
    for (i, a) in fp.pads.iter().enumerate() {
        for b in &fp.pads[i + 1..] {
            let d = V::of(a.at).dist(V::of(b.at));
            pitch = Some(pitch.map_or(d, |p| p.min(d)));
        }
    }
    let pitch = pitch.unwrap_or(0.0);
    let mut out = format!(
        "PKG {} {} {} {} {} {}\n",
        word(name),
        f.at(pitch),
        f.at(lo.x),
        f.at(lo.y),
        f.at(hi.x),
        f.at(hi.y)
    );
    let _ = writeln!(
        out,
        "RC {} {} {} {}",
        f.at(lo.x),
        f.at(lo.y),
        f.at(hi.x - lo.x),
        f.at(hi.y - lo.y)
    );
    let mut names = Unique::default();
    for (i, pad) in fp.pads.iter().enumerate() {
        let (kind, etype, mtype) = match pad.kind {
            PadKind::Smd | PadKind::Connector => ("S", "E", "S"),
            PadKind::ThroughHole => ("T", "E", "T"),
            PadKind::NpThroughHole => ("T", "N", "H"),
        };
        let _ = writeln!(
            out,
            "PIN {} {kind} {} {} 0 {etype} {mtype}",
            names.name(&pin_name(pad, i)),
            f.at(pad.at.x as f64),
            f.at(pad.at.y as f64)
        );
        out.push_str(&pin_outline(pad, f));
    }
    out
}

fn pin_name(pad: &Pad, index: usize) -> String {
    if pad.number.trim().is_empty() {
        format!("_{}", index + 1)
    } else {
        pad.number.clone()
    }
}

/// The ODB++ files of a board, with paths relative to the product model
/// folder (`matrix/matrix`, `steps/pcb/…`).
#[must_use]
#[allow(clippy::too_many_lines, reason = "one file after the other")]
pub fn files(art: &BoardArt<'_>, units: Units, context: &Context) -> Vec<OutputFile> {
    let f = Fmt {
        inch: units == Units::Inch,
    };
    let pcb: &Pcb = art.pcb();
    let stack: Vec<CopperLayer> = pcb.stackup.copper_layers().collect();
    let last = stack.len().saturating_sub(1);
    let mut out: Vec<OutputFile> = Vec::new();
    let step = format!("steps/{STEP}");

    // Nets: $NONE$ first, then every board net by name.
    let mut net_names = Unique::default();
    net_names.used.insert("$NONE$".to_owned(), 1);
    let mut nets: Vec<&ew_model::pcb::Net> = pcb.nets.iter().collect();
    nets.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    let mut net_index: HashMap<String, usize> = HashMap::new();
    let mut net_list: Vec<String> = vec!["$NONE$".to_owned()];
    for net in &nets {
        if net_index.contains_key(&net.name) {
            continue;
        }
        net_index.insert(net.name.clone(), net_list.len());
        net_list.push(net_names.name(&net.name));
    }
    let net_of = |name: Option<&String>| -> usize {
        name.and_then(|n| net_index.get(n)).copied().unwrap_or(0)
    };
    let net_by_id: HashMap<_, _> = pcb.nets.iter().map(|n| (n.id, n.name.clone())).collect();

    // Packages and components.
    let mut packages: Vec<Package<'_>> = Vec::new();
    let mut package_of: HashMap<String, usize> = HashMap::new();
    let mut package_names = Unique::default();
    let mut sides: [Vec<Component<'_>>; 2] = [Vec::new(), Vec::new()];
    let mut footprints: Vec<&FootprintInstance> = pcb.footprints.iter().collect();
    footprints.sort_by(|a, b| natural_cmp(&a.designator, &b.designator));
    let mut component_names = Unique::default();
    for fp in &footprints {
        let key = package_key(fp);
        let package = *package_of.entry(key).or_insert_with(|| {
            packages.push(Package {
                name: package_names.name(if fp.footprint.is_empty() {
                    "package"
                } else {
                    &fp.footprint
                }),
                source: fp,
            });
            packages.len() - 1
        });
        let side = usize::from(fp.side == Side::Bottom);
        let name = component_names.name(&fp.designator);
        sides[side].push(Component { fp, name, package });
    }
    let mut pins = Pins {
        by_number: HashMap::new(),
        holes: Vec::new(),
    };
    for (side, components) in sides.iter().enumerate() {
        for (ci, c) in components.iter().enumerate() {
            let xf = footprint_xform(c.fp);
            for (pi, pad) in c.fp.pads.iter().enumerate() {
                let at = xf.apply(V::of(pad.at));
                let pin = PinRef {
                    side,
                    component: ci,
                    pad: pi,
                    at,
                };
                pins.by_number
                    .entry((c.fp.designator.clone(), pad.number.clone()))
                    .or_default()
                    .push(pin);
                if let Some(drill) = pad.drill {
                    let offset = V::of(drill.offset).rotate(geom::radians(pad.rotation));
                    pins.holes.push((xf.apply(V::of(pad.at).add(offset)), pin));
                }
            }
        }
    }

    // Matrix rows.
    let mut rows: Vec<Row> = Vec::new();
    let row = |name: String, context, kind, layer: Option<Layer>| Row {
        name,
        context,
        kind,
        layer,
        extra: String::new(),
    };
    rows.push(row("comp_+_top".into(), "BOARD", "COMPONENT", None));
    for (layer, kind) in [
        (Layer::Paste(Side::Top), "SOLDER_PASTE"),
        (Layer::Silkscreen(Side::Top), "SILK_SCREEN"),
        (Layer::SolderMask(Side::Top), "SOLDER_MASK"),
    ] {
        rows.push(row(layer_name(layer), "BOARD", kind, Some(layer)));
    }
    let mut dielectric = 0;
    for entry in &pcb.stackup.layers {
        match entry {
            StackupLayer::Copper { layer, .. } => {
                let layer = Layer::Copper(*layer);
                rows.push(row(layer_name(layer), "BOARD", "SIGNAL", Some(layer)));
            }
            StackupLayer::Dielectric { kind, material, .. } => {
                dielectric += 1;
                let mut r = row(
                    format!("dielectric_{dielectric}"),
                    "BOARD",
                    "DIELECTRIC",
                    None,
                );
                r.extra = format!(
                    "    DIELECTRIC_TYPE={}\n    DIELECTRIC_NAME={}\n",
                    match kind {
                        DielectricKind::Core => "CORE",
                        DielectricKind::Prepreg => "PREPREG",
                    },
                    material.replace(['\n', '\r'], " ")
                );
                rows.push(r);
            }
            StackupLayer::Silkscreen { .. } | StackupLayer::SolderMask { .. } => {}
        }
    }
    for (layer, kind) in [
        (Layer::SolderMask(Side::Bottom), "SOLDER_MASK"),
        (Layer::Silkscreen(Side::Bottom), "SILK_SCREEN"),
        (Layer::Paste(Side::Bottom), "SOLDER_PASTE"),
    ] {
        rows.push(row(layer_name(layer), "BOARD", kind, Some(layer)));
    }
    rows.push(row("comp_+_bot".into(), "BOARD", "COMPONENT", None));
    // Drill layers: from the top, deepest first.
    let all_holes = holes(pcb);
    let mut spans: BTreeMap<(usize, std::cmp::Reverse<usize>), Vec<&Hole>> = BTreeMap::new();
    for hole in &all_holes {
        spans
            .entry((hole.span.0, std::cmp::Reverse(hole.span.1)))
            .or_default()
            .push(hole);
    }
    let copper_name = |i: usize| {
        layer_name(Layer::Copper(
            stack.get(i).copied().unwrap_or(CopperLayer::Top),
        ))
    };
    let mut drill_rows: Vec<(String, Vec<&Hole>)> = Vec::new();
    for ((a, std::cmp::Reverse(b)), list) in &spans {
        let name = if *a == 0 && *b == last {
            "drill".to_owned()
        } else {
            format!("drill.{}-{}", a + 1, b + 1)
        };
        let mut r = row(name.clone(), "BOARD", "DRILL", None);
        r.extra = format!(
            "    START_NAME={}\n    END_NAME={}\n",
            copper_name(*a),
            copper_name(*b)
        );
        rows.push(r);
        drill_rows.push((name, list.clone()));
    }
    // Drawings.
    let mut misc = vec![Layer::Outline];
    for side in [Side::Top, Side::Bottom] {
        misc.extend([
            Layer::Fabrication(side),
            Layer::Courtyard(side),
            Layer::Adhesive(side),
        ]);
    }
    let mut extra_layers: Vec<Layer> = pcb
        .shapes
        .iter()
        .map(|s| s.layer)
        .chain(pcb.texts.iter().map(|t| t.layer))
        .filter(|l| matches!(l, Layer::Mechanical(_) | Layer::User(_)))
        .collect();
    extra_layers.sort_by_key(ToString::to_string);
    extra_layers.dedup();
    misc.extend(extra_layers);
    let mut misc_features: Vec<(Layer, Vec<Feature>)> = Vec::new();
    for layer in misc {
        let list = art.features(layer);
        if layer != Layer::Outline && list.is_empty() {
            continue;
        }
        rows.push(row(layer_name(layer), "MISC", "DOCUMENT", Some(layer)));
        misc_features.push((layer, list));
    }

    // `eda/data` layers: copper and drill layers.
    let mut lyr: Vec<String> = stack
        .iter()
        .map(|c| layer_name(Layer::Copper(*c)))
        .collect();
    lyr.extend(drill_rows.iter().map(|(name, _)| name.clone()));

    // Features of the board layers, collecting the copper of every net.
    let mut user_symbols: BTreeMap<String, String> = BTreeMap::new();
    let mut user_index: HashMap<String, String> = HashMap::new();
    // net → owner → features.
    let mut subnets: BTreeMap<usize, BTreeMap<Owner, Vec<Fid>>> = BTreeMap::new();
    let mut traces: BTreeMap<usize, Vec<Fid>> = BTreeMap::new();
    let mut planes: BTreeMap<usize, Vec<Fid>> = BTreeMap::new();
    let layer_dir = |name: &str| format!("{step}/layers/{name}");
    for r in &rows {
        let Some(layer) = r.layer else {
            continue;
        };
        if r.context == "MISC" {
            continue;
        }
        let copper_index = match layer {
            Layer::Copper(c) => stack.iter().position(|own| *own == c),
            _ => None,
        };
        let mut file = Features::new(f);
        for feature in art.features(layer) {
            let net = feature
                .attributes()
                .net
                .as_ref()
                .filter(|n| !n.is_empty() && *n != "N/C");
            let net = net_of(net);
            let (number, owner) = match &feature {
                Feature::Flash {
                    at,
                    shape,
                    function,
                    attributes,
                } => {
                    let mut attrs = String::new();
                    let owner = match function {
                        Function::ViaPad => {
                            attrs = format!(";{ATTR_PAD_USAGE}={PAD_VIA}");
                            Some(via_key(*at))
                        }
                        Function::SmdPad
                        | Function::ComponentPad
                        | Function::ConnectorPad
                        | Function::WasherPad => {
                            attrs = format!(";{ATTR_PAD_USAGE}={PAD_TOEPRINT}");
                            if *function == Function::SmdPad || *function == Function::ConnectorPad
                            {
                                let _ = write!(attrs, ",{ATTR_SMD}");
                            }
                            attributes.pin.as_ref().and_then(|(designator, number)| {
                                pins.find(designator, number, *at)
                                    .map(|p| Owner::Pin(p.side, p.component, p.pad))
                            })
                        }
                        _ => None,
                    };
                    let number = match symbol_of(shape, *at, f) {
                        Symbol::Standard(name, center, rotation) => {
                            let s = file.symbol(&name);
                            file.pad(s, center, 0, &rotation, &attrs)
                        }
                        Symbol::User(contours) => {
                            let mut body = String::new();
                            contour(&mut body, f, &contours);
                            let name = user_index
                                .entry(body.clone())
                                .or_insert_with(|| {
                                    let name = format!("ew_pad_{}", user_symbols.len() + 1);
                                    user_symbols.insert(name.clone(), body);
                                    name
                                })
                                .clone();
                            let s = file.symbol(&name);
                            file.pad(s, *at, 0, "0", &attrs)
                        }
                    };
                    (number, owner)
                }
                Feature::Line {
                    a,
                    b,
                    width,
                    function,
                    ..
                } => (
                    file.line(*a, *b, *width, 0, ""),
                    (*function == Function::Conductor).then_some(Owner::Trace),
                ),
                Feature::Arc {
                    start,
                    end,
                    center,
                    ccw,
                    width,
                    function,
                    ..
                } => (
                    file.arc(*start, *end, *center, *ccw, *width),
                    (*function == Function::Conductor).then_some(Owner::Trace),
                ),
                Feature::Region {
                    outline,
                    holes,
                    function,
                    ..
                } => {
                    let mut polygon = vec![outline.clone()];
                    polygon.extend(holes.iter().cloned());
                    (
                        file.surface(&[polygon]),
                        (*function == Function::Conductor).then_some(Owner::Plane),
                    )
                }
            };
            if let (Some(index), Some(owner)) = (copper_index, owner) {
                let fid = Fid {
                    hole: false,
                    layer: index,
                    feature: number,
                };
                match owner {
                    Owner::Trace => traces.entry(net).or_default().push(fid),
                    Owner::Plane => planes.entry(net).or_default().push(fid),
                    owner => subnets
                        .entry(net)
                        .or_default()
                        .entry(owner)
                        .or_default()
                        .push(fid),
                }
            }
        }
        out.push(OutputFile::text(
            format!("{}/features", layer_dir(&r.name)),
            file.finish(),
        ));
    }

    // Drill layers.
    for (d, (name, list)) in drill_rows.iter().enumerate() {
        let mut file = Features::new(f);
        let mut tools: Vec<(HoleKind, i64)> = Vec::new();
        let lyr_index = stack.len() + d;
        for hole in list {
            let key = (hole.kind, hole.diameter.round() as i64);
            let tool = tools.iter().position(|t| *t == key).unwrap_or_else(|| {
                tools.push(key);
                tools.len() - 1
            }) + 1;
            let option = match hole.kind {
                HoleKind::Via => DRILL_VIA,
                HoleKind::Component => DRILL_PLATED,
                HoleKind::Mechanical => DRILL_NON_PLATED,
            };
            let attrs = format!(";{ATTR_DRILL}={option}");
            let number = if let Some(end) = hole.end {
                file.line(hole.start, end, hole.diameter, tool, &attrs)
            } else {
                let s = file.round(hole.diameter);
                file.pad(s, hole.start, tool, "0", &attrs)
            };
            let fid = Fid {
                hole: true,
                layer: lyr_index,
                feature: number,
            };
            let center = hole_center(hole);
            let owner = match hole.kind {
                HoleKind::Via => Some(via_key(center)),
                HoleKind::Component => pins
                    .hole(center)
                    .map(|p| Owner::Pin(p.side, p.component, p.pad)),
                HoleKind::Mechanical => None,
            };
            if let Some(owner) = owner {
                // The net of the copper that owns the hole.
                let net = subnets
                    .iter()
                    .find(|(_, owners)| owners.contains_key(&owner))
                    .map(|(n, _)| *n);
                if let Some(net) = net {
                    subnets
                        .entry(net)
                        .or_default()
                        .entry(owner)
                        .or_default()
                        .push(fid);
                }
            }
        }
        let mut text = format!("UNITS={}\nTHICKNESS=0\nUSER_PARAMS=\n", f.units());
        for (i, (kind, diameter)) in tools.iter().enumerate() {
            let size = f.size(*diameter as f64);
            let _ = write!(
                text,
                "TOOLS {{\n    NUM={}\n    TYPE={}\n    TYPE2=STANDARD\n    MIN_TOL=0\n    MAX_TOL=0\n    BIT=\n    FINISH_SIZE={size}\n    DRILL_SIZE={size}\n}}\n\n",
                i + 1,
                match kind {
                    HoleKind::Via => "VIA",
                    HoleKind::Component => "PLATED",
                    HoleKind::Mechanical => "NON_PLATED",
                }
            );
        }
        out.push(OutputFile::text(format!("{}/tools", layer_dir(name)), text));
        out.push(OutputFile::text(
            format!("{}/features", layer_dir(name)),
            file.finish(),
        ));
    }

    // Drawings, dielectric layers.
    for (layer, list) in &misc_features {
        let mut file = Features::new(f);
        for feature in list {
            match feature {
                Feature::Flash { at, shape, .. } => match symbol_of(shape, *at, f) {
                    Symbol::Standard(name, center, rotation) => {
                        let s = file.symbol(&name);
                        file.pad(s, center, 0, &rotation, "");
                    }
                    Symbol::User(contours) => {
                        file.surface(
                            &contours
                                .iter()
                                .map(|p| {
                                    p.iter()
                                        .map(|r| r.iter().map(|q| q.add(*at)).collect())
                                        .collect()
                                })
                                .collect::<Vec<Vec<Vec<V>>>>(),
                        );
                    }
                },
                Feature::Line { a, b, width, .. } => {
                    file.line(*a, *b, *width, 0, "");
                }
                Feature::Arc {
                    start,
                    end,
                    center,
                    ccw,
                    width,
                    ..
                } => {
                    file.arc(*start, *end, *center, *ccw, *width);
                }
                Feature::Region { outline, holes, .. } => {
                    let mut polygon = vec![outline.clone()];
                    polygon.extend(holes.iter().cloned());
                    file.surface(&[polygon]);
                }
            }
        }
        out.push(OutputFile::text(
            format!("{}/features", layer_dir(&layer_name(*layer))),
            file.finish(),
        ));
    }
    for r in rows.iter().filter(|r| r.kind == "DIELECTRIC") {
        out.push(OutputFile::text(
            format!("{}/features", layer_dir(&r.name)),
            Features::new(f).finish(),
        ));
    }

    // Subnets in file order: toeprints, traces, vias, planes.
    let mut net_subnets: Vec<Vec<Subnet>> = net_list.iter().map(|_| Vec::new()).collect();
    // (side, component, pad) → (net, subnet)
    let mut toeprint: HashMap<(usize, usize, usize), (usize, usize)> = HashMap::new();
    for (side, components) in sides.iter().enumerate() {
        for (ci, c) in components.iter().enumerate() {
            for (pi, pad) in c.fp.pads.iter().enumerate() {
                let net = net_of(pad.net.and_then(|id| net_by_id.get(&id)));
                let owner = Owner::Pin(side, ci, pi);
                let fids = subnets
                    .get(&net)
                    .and_then(|o| o.get(&owner))
                    .cloned()
                    .unwrap_or_default();
                let list = &mut net_subnets[net];
                toeprint.insert((side, ci, pi), (net, list.len()));
                list.push(Subnet {
                    head: format!("SNT TOP {} {ci} {pi}", if side == 0 { "T" } else { "B" }),
                    fids,
                });
            }
        }
    }
    for (net, fids) in &traces {
        for fid in fids {
            net_subnets[*net].push(Subnet {
                head: "SNT TRC".into(),
                fids: vec![*fid],
            });
        }
    }
    for (net, owners) in &subnets {
        for (owner, fids) in owners {
            if matches!(owner, Owner::Via(..)) {
                net_subnets[*net].push(Subnet {
                    head: "SNT VIA".into(),
                    fids: fids.clone(),
                });
            }
        }
    }
    for (net, fids) in &planes {
        for fid in fids {
            net_subnets[*net].push(Subnet {
                head: "SNT PLN S E 0".into(),
                fids: vec![*fid],
            });
        }
    }

    // eda/data.
    let mut eda = format!(
        "# {}\nHDR ElectronicWerk {}\nUNITS={}\nLYR {}\n#\n#Net attribute names\n#\n#\n#Net attribute text strings\n#\n",
        context.created,
        context.version,
        f.units(),
        lyr.join(" ")
    );
    for (i, (name, list)) in net_list.iter().zip(&net_subnets).enumerate() {
        let _ = writeln!(eda, "# NET {i}\nNET {name}");
        for subnet in list {
            eda.push_str(&subnet.head);
            eda.push('\n');
            for fid in &subnet.fids {
                let _ = writeln!(
                    eda,
                    "FID {} {} {}",
                    if fid.hole { "H" } else { "C" },
                    fid.layer,
                    fid.feature
                );
            }
        }
    }
    for (i, package) in packages.iter().enumerate() {
        let _ = writeln!(eda, "#\n# PKG {i}");
        eda.push_str(&package_record(&package.name, package.source, f));
    }
    out.push(OutputFile::text(format!("{step}/eda/data"), eda));

    // Component layers.
    for (side, components) in sides.iter().enumerate() {
        let mut text = format!(
            "UNITS={}\n#\n#Component attribute names\n#\n@0 .comp_mount_type\n@1 .no_pop\n#\n#Component attribute text strings\n#\n",
            f.units()
        );
        for (ci, c) in components.iter().enumerate() {
            let fp = c.fp;
            let xf = footprint_xform(fp);
            let mirror = if side == 1 { "M" } else { "N" };
            // Ours: mirror x, then turn counter-clockwise by θ. ODB++:
            // turn clockwise by φ, then mirror x. On the top φ = −θ; on
            // the bottom the two agree for φ = θ.
            let rotation = |ccw: f64| {
                if side == 1 {
                    degrees(ccw)
                } else {
                    clockwise(ccw)
                }
            };
            let mount = match fp.attributes.mounting {
                Mounting::Smd => 1,
                Mounting::ThroughHole => 2,
                Mounting::Other => 0,
            };
            let part = if fp.value.trim().is_empty() {
                &fp.footprint
            } else {
                &fp.value
            };
            let _ = writeln!(
                text,
                "# CMP {ci}\nCMP {} {} {} {mirror} {} {};0={mount}{}",
                c.package,
                f.p(xf.offset),
                rotation(xf.angle),
                c.name,
                word(part),
                if fp.attributes.dnp { ",1" } else { "" }
            );
            let _ = writeln!(text, "PRP Value '{}'", fp.value.replace('\'', "`"));
            let mut names = Unique::default();
            for (pi, pad) in fp.pads.iter().enumerate() {
                let at = xf.apply(V::of(pad.at));
                let local = geom::radians(pad.rotation);
                let angle = if side == 1 {
                    xf.angle - local
                } else {
                    xf.angle + local
                };
                let (net, subnet) = toeprint.get(&(side, ci, pi)).copied().unwrap_or((0, 0));
                let _ = writeln!(
                    text,
                    "TOP {pi} {} {} {mirror} {net} {subnet} {}",
                    f.p(at),
                    rotation(angle),
                    names.name(&pin_name(pad, pi))
                );
            }
            text.push_str("#\n");
        }
        let name = if side == 0 {
            "comp_+_top"
        } else {
            "comp_+_bot"
        };
        out.push(OutputFile::text(
            format!("{}/components", layer_dir(name)),
            text,
        ));
        out.push(OutputFile::text(
            format!("{}/features", layer_dir(name)),
            Features::new(f).finish(),
        ));
    }

    // CAD netlist: the pads and vias of every net.
    let mut netlist = String::from("H optimize n staggered n\nUNITS=");
    let _ = writeln!(netlist, "{}", f.units());
    let mut serial: BTreeMap<usize, usize> = BTreeMap::new();
    let mut points = String::new();
    let mut point = |net: usize, line: String, serial: &mut BTreeMap<usize, usize>| {
        let next = serial.len();
        let n = *serial.entry(net).or_insert(next);
        let _ = writeln!(points, "{n} {line}");
    };
    for (side, components) in sides.iter().enumerate() {
        for c in components {
            let xf = footprint_xform(c.fp);
            for pad in &c.fp.pads {
                let net = net_of(pad.net.and_then(|id| net_by_id.get(&id)));
                if net == 0 || pad.kind == PadKind::NpThroughHole {
                    continue;
                }
                let at = xf.apply(V::of(pad.at));
                match pad.drill {
                    Some(drill) if pad.kind == PadKind::ThroughHole => {
                        point(
                            net,
                            format!("{} {} B e e", f.at(drill.diameter as f64 / 2.0), f.p(at)),
                            &mut serial,
                        );
                    }
                    _ => {
                        let b = pad_shape(pad, &xf, 0.0).bbox();
                        // On the copper of the part's side; covered on the
                        // other side.
                        let (side_code, exp) = if side == 0 { ("T", "s") } else { ("D", "p") };
                        point(
                            net,
                            format!(
                                "0 {} {side_code} {} {} e {exp}",
                                f.p(at),
                                f.at(b.max.x - b.min.x),
                                f.at(b.max.y - b.min.y)
                            ),
                            &mut serial,
                        );
                    }
                }
            }
        }
    }
    for via in &pcb.vias {
        let net = net_of(via.net.and_then(|id| net_by_id.get(&id)));
        if net == 0 {
            continue;
        }
        let index = |l: CopperLayer| stack.iter().position(|own| *own == l).unwrap_or(0);
        let (a, b) = (
            index(via.from).min(index(via.to)),
            index(via.from).max(index(via.to)),
        );
        let side_code = match (a == 0, b == last) {
            (true, true) => "B",
            (true, false) => "T",
            (false, true) => "D",
            (false, false) => "I",
        };
        let covered = via
            .fill
            .map_or(art.options().tent_vias, ew_model::pcb::ViaFill::covered);
        point(
            net,
            format!(
                "{} {} {side_code} e {} v",
                f.at(via.drill as f64 / 2.0),
                f.p(V::of(via.at)),
                if covered { "c" } else { "e" }
            ),
            &mut serial,
        );
    }
    let mut by_serial: Vec<(usize, usize)> = serial.iter().map(|(net, s)| (*s, *net)).collect();
    by_serial.sort_unstable();
    for (s, net) in by_serial {
        let _ = writeln!(netlist, "${s} {}", net_list[net]);
    }
    netlist.push_str("#\n#Netlist points\n#\n");
    netlist.push_str(&points);
    out.push(OutputFile::text(
        format!("{step}/netlists/cadnet/netlist"),
        netlist,
    ));

    // Profile: the board outline with its cut-outs.
    let outline = ew_pcb::items::outline(pcb);
    let mut profile = format!(
        "UNITS={}\n#\n#Num Features\n#\nF 1\n#\n#Layer features\n#\n",
        f.units()
    );
    let mut rings: Vec<Vec<V>> = outline.rings.clone();
    if rings.is_empty() {
        // No outline: the box around everything on the copper.
        let mut lo = V::new(f64::MAX, f64::MAX);
        let mut hi = V::new(f64::MIN, f64::MIN);
        for layer in stack.iter().map(|c| Layer::Copper(*c)) {
            for feature in art.features(layer) {
                let b = match &feature {
                    Feature::Flash { shape, .. } => shape.bbox(),
                    Feature::Line { a, b, width, .. } => Shape::stadium(*a, *b, width / 2.0).bbox(),
                    Feature::Arc {
                        start, end, width, ..
                    } => Shape::stadium(*start, *end, width / 2.0).bbox(),
                    Feature::Region { outline, .. } => {
                        Shape::polygon(outline.clone(), Vec::new(), 0.0).bbox()
                    }
                };
                lo = V::new(lo.x.min(b.min.x), lo.y.min(b.min.y));
                hi = V::new(hi.x.max(b.max.x), hi.y.max(b.max.y));
            }
        }
        if lo.x < hi.x {
            rings.push(vec![lo, V::new(hi.x, lo.y), hi, V::new(lo.x, hi.y)]);
        }
    }
    if rings.is_empty() {
        profile = profile.replace("F 1", "F 0");
    } else {
        profile.push_str("S P 0\n");
        contour(&mut profile, f, &[rings]);
        profile.push_str("SE\n");
    }
    out.push(OutputFile::text(format!("{step}/profile"), profile));
    out.push(OutputFile::text(
        format!("{step}/stephdr"),
        format!(
            "UNITS={}\nX_DATUM=0\nY_DATUM=0\nX_ORIGIN=0\nY_ORIGIN=0\nTOP_ACTIVE=0\nBOTTOM_ACTIVE=0\nRIGHT_ACTIVE=0\nLEFT_ACTIVE=0\nAFFECTING_BOM=\nAFFECTING_BOM_CHANGED=0\n",
            f.units()
        ),
    ));

    // User-defined symbols.
    for (name, body) in &user_symbols {
        out.push(OutputFile::text(
            format!("symbols/{name}/features"),
            format!(
                "UNITS={}\n#\n#Num Features\n#\nF 1\n#\n#Layer features\n#\nS P 0\n{body}SE\n",
                f.units()
            ),
        ));
    }

    // Matrix, info, font.
    let mut matrix = format!(
        "STEP {{\n    COL=1\n    NAME={}\n}}\n\n",
        STEP.to_uppercase()
    );
    for (i, r) in rows.iter().enumerate() {
        let _ = write!(
            matrix,
            "LAYER {{\n    ROW={}\n    CONTEXT={}\n    TYPE={}\n    NAME={}\n    OLD_NAME=\n    POLARITY=POSITIVE\n{}    COLOR=0\n}}\n\n",
            i + 1,
            r.context,
            r.kind,
            r.name.to_uppercase(),
            r.extra
        );
    }
    out.push(OutputFile::text("matrix/matrix", matrix));
    let date = odb_date(&context.created);
    out.push(OutputFile::text(
        "misc/info",
        format!(
            "UNITS={}\nPRODUCT_MODEL_NAME={}\nODB_VERSION_MAJOR=8\nODB_VERSION_MINOR=1\nODB_SOURCE=ElectronicWerk\nCREATION_DATE={date}\nSAVE_DATE={date}\nSAVE_APP=ElectronicWerk {}\n",
            f.units(),
            entity_name(&pcb.name, "board"),
            context.version
        ),
    ));
    out.push(OutputFile::text("fonts/standard", standard_font()));
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The `standard` font: our own stroke font, characters 0.2 high.
#[must_use]
pub fn standard_font() -> String {
    let mut out = String::from("XSIZE 0.302000\nYSIZE 0.302000\nOFFSET 0.000000\n");
    for code in 0x21_u8..0x7f {
        let c = char::from(code);
        let _ = writeln!(out, "CHAR {c}");
        for stroke in crate::font::glyph(c) {
            for pair in stroke.windows(2) {
                let _ = writeln!(
                    out,
                    "LINE {:.6} {:.6} {:.6} {:.6} P R 0.024000",
                    pair[0][0] * 0.02,
                    pair[0][1] * 0.02,
                    pair[1][0] * 0.02,
                    pair[1][1] * 0.02
                );
            }
        }
        out.push_str("ECHAR\n");
    }
    out
}

/// A product model as a gzip-compressed tar file, under the folder `root`.
#[must_use]
pub fn tgz(root: &str, files: &[OutputFile]) -> Vec<u8> {
    let mut tar = Vec::new();
    let mut dirs: Vec<String> = vec![format!("{root}/")];
    for file in files {
        let mut path = String::from(root);
        let parts: Vec<&str> = file.name.split('/').collect();
        for part in &parts[..parts.len().saturating_sub(1)] {
            path.push('/');
            path.push_str(part);
            let dir = format!("{path}/");
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    for dir in &dirs {
        tar_entry(&mut tar, dir, &[], true);
    }
    for file in files {
        tar_entry(
            &mut tar,
            &format!("{root}/{}", file.name),
            &file.data,
            false,
        );
    }
    // Two empty blocks end the archive.
    tar.extend(std::iter::repeat_n(0_u8, 1024));
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    let _ = encoder.write_all(&tar);
    encoder.finish().unwrap_or_default()
}

/// One ustar entry: a 512-byte header and the data padded to 512 bytes.
fn tar_entry(out: &mut Vec<u8>, path: &str, data: &[u8], dir: bool) {
    let mut header = [0_u8; 512];
    let bytes = path.as_bytes();
    // Long paths: the part before a slash goes into the prefix field.
    let (prefix, name) = if bytes.len() > 100 {
        let split = path[..path.len().min(155)]
            .rfind('/')
            .filter(|i| path.len() - i - 1 <= 100)
            .unwrap_or(0);
        (&path[..split], &path[split + 1..])
    } else {
        ("", path)
    };
    let put = |header: &mut [u8; 512], at: usize, len: usize, text: &[u8]| {
        let n = text.len().min(len);
        header[at..at + n].copy_from_slice(&text[..n]);
    };
    put(&mut header, 0, 100, name.as_bytes());
    put(
        &mut header,
        100,
        8,
        if dir { b"0000755\0" } else { b"0000644\0" },
    );
    put(&mut header, 108, 8, b"0000000\0");
    put(&mut header, 116, 8, b"0000000\0");
    put(
        &mut header,
        124,
        12,
        format!("{:011o}\0", data.len()).as_bytes(),
    );
    put(&mut header, 136, 12, b"00000000000\0");
    header[156] = if dir { b'5' } else { b'0' };
    put(&mut header, 257, 6, b"ustar\0");
    put(&mut header, 263, 2, b"00");
    put(&mut header, 345, 155, prefix.as_bytes());
    // The checksum is computed with its own field as blanks.
    header[148..156].copy_from_slice(b"        ");
    let sum: u32 = header.iter().map(|b| u32::from(*b)).sum();
    put(&mut header, 148, 8, format!("{sum:06o}\0 ").as_bytes());
    out.extend_from_slice(&header);
    out.extend_from_slice(data);
    let pad = (512 - data.len() % 512) % 512;
    out.extend(std::iter::repeat_n(0_u8, pad));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_rules_of_the_format() {
        assert_eq!(entity_name("My Board (v2)", "x"), "my_board__v2_");
        assert_eq!(entity_name(".hidden.", "x"), "b.hidden");
        assert_eq!(entity_name("", "board"), "board");
        assert_eq!(entity_name(&"a".repeat(80), "x").len(), 64);
        assert_eq!(layer_name(Layer::Copper(CopperLayer::Inner(2))), "cu.in2");
        assert_eq!(word("GND 1;2"), "GND_1_2");
        assert_eq!(odb_date("2026-11-29T16:11:37Z"), "20261129.161137");
        assert_eq!(odb_date(""), "19700101.000000");
    }

    #[test]
    fn angles_are_clockwise() {
        assert_eq!(clockwise(0.0), "0");
        assert_eq!(clockwise(std::f64::consts::FRAC_PI_2), "270");
        assert_eq!(clockwise(-std::f64::consts::FRAC_PI_2), "90");
        assert_eq!(degrees(std::f64::consts::FRAC_PI_2), "90");
    }

    #[test]
    fn shapes_become_standard_symbols() {
        let f = Fmt { inch: false };
        let disc = Shape::disc(V::new(1e6, 2e6), 400_000.0);
        assert_eq!(standard_symbol(&disc, f).unwrap().0, "r800");
        let oval = Shape::stadium(V::new(0.0, 0.0), V::new(0.0, 1e6), 500_000.0);
        let (name, center, angle) = standard_symbol(&oval, f).unwrap();
        assert_eq!(name, "oval2000x1000");
        assert!((center.y - 500_000.0).abs() < 1e-6);
        assert!((angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
        let rect = Shape::polygon(
            vec![
                V::new(0.0, 0.0),
                V::new(2e6, 0.0),
                V::new(2e6, 1e6),
                V::new(0.0, 1e6),
            ],
            Vec::new(),
            150_000.0,
        );
        assert_eq!(standard_symbol(&rect, f).unwrap().0, "rect2300x1300xr150");
        let trapezoid = Shape::polygon(
            vec![
                V::new(0.0, 0.0),
                V::new(2e6, 0.0),
                V::new(1.5e6, 1e6),
                V::new(0.5e6, 1e6),
            ],
            Vec::new(),
            0.0,
        );
        assert!(standard_symbol(&trapezoid, f).is_none());
        let inch = Fmt { inch: true };
        assert_eq!(standard_symbol(&disc, inch).unwrap().0, "r31.4961");
    }

    #[test]
    fn surfaces_turn_islands_clockwise_and_holes_counter_clockwise() {
        let f = Fmt { inch: false };
        let square = |s: f64| {
            vec![
                V::new(0.0, 0.0),
                V::new(s, 0.0),
                V::new(s, s),
                V::new(0.0, s),
            ]
        };
        let mut text = String::new();
        contour(&mut text, f, &[vec![square(4e6), square(1e6)]]);
        let lines: Vec<&str> = text.lines().collect();
        // Island, reversed: (0,4) → (4,4) → (4,0) → (0,0) is clockwise.
        assert_eq!(lines[0], "OB 0 4 I");
        assert_eq!(lines[1], "OS 4 4");
        let hole = lines.iter().position(|l| l.ends_with(" H")).unwrap();
        assert_eq!(lines[hole + 1], "OS 1 0");
    }

    #[test]
    fn tar_headers_are_valid() {
        let files = vec![OutputFile::text("matrix/matrix", "STEP {\n}\n".into())];
        let data = tgz("job", &files);
        let mut tar = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&data[..]), &mut tar).unwrap();
        // job/, job/matrix/, job/matrix/matrix, two end blocks.
        assert_eq!(tar.len(), 512 * 3 + 512 + 1024);
        let header = &tar[1024..1536];
        assert_eq!(&header[..17], b"job/matrix/matrix");
        assert_eq!(&header[257..262], b"ustar");
        let stored: u32 =
            u32::from_str_radix(std::str::from_utf8(&header[148..154]).unwrap().trim(), 8).unwrap();
        let mut copy = header.to_vec();
        copy[148..156].copy_from_slice(b"        ");
        assert_eq!(stored, copy.iter().map(|b| u32::from(*b)).sum::<u32>());
        assert_eq!(&tar[1536..1546], b"STEP {\n}\n\0");
    }
}
