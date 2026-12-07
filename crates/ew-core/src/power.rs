//! The power distribution analysis through the engine API: the pads of a
//! supply net with suggestions for the source and voltage
//! (`pcb.powerPads`), and the analysis with pictures of the voltage drop
//! on every layer (`pcb.powerAnalysis`).

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "colour channels are clamped to 0–255; cell counts and board sizes fit f64"
)]

use std::fmt::Write as _;

use ew_model::layer::CopperLayer;
use ew_model::pcb::{PadKind, PadRef, Pcb, PowerLoad, PowerNet};
use ew_pcb::geom::{Core, V};
use ew_pcb::power::{LayerMap, Options, Report, analyse};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::EngineError;

/// Parameters of `pcb.powerPads`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PadsParams {
    /// The board.
    pub doc: ew_model::id::Id,
    /// Net name.
    pub net: String,
}

/// Parameters of `pcb.powerAnalysis`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisParams {
    /// The board.
    pub doc: ew_model::id::Id,
    /// Net name.
    pub net: String,
    /// The source pad (default: the saved setting of the net).
    #[serde(default)]
    pub source: Option<PadRef>,
    /// Voltage at the source (V).
    #[serde(default)]
    pub voltage: Option<f64>,
    /// The loads.
    #[serde(default)]
    pub loads: Option<Vec<PowerLoad>>,
    /// Copper temperature (°C, default 25).
    #[serde(default)]
    pub temperature: Option<f64>,
    /// Plating of via and hole walls (nm, default 25 µm).
    #[serde(default)]
    pub plating: Option<f64>,
    /// Cell size of zone copper (nm).
    #[serde(default)]
    pub cell: Option<f64>,
    /// Allowed temperature rise for the current limits (K, default 10).
    #[serde(default)]
    pub rise: Option<f64>,
    /// How many tracks and vias to list (default 50, the most loaded).
    #[serde(default)]
    pub limit: Option<usize>,
}

/// The voltage a net name says: `+3V3` → 3.3, `1V8` → 1.8, `+5V` → 5,
/// `-12V` → −12, `VCC_3.3V` → 3.3.
#[must_use]
pub fn voltage_of(name: &str) -> Option<f64> {
    let upper = name.to_uppercase();
    let bytes: Vec<char> = upper.chars().collect();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() || (start > 0 && bytes[start - 1].is_ascii_digit()) {
            continue;
        }
        let mut end = start;
        while end < bytes.len() && bytes[end].is_ascii_digit() {
            end += 1;
        }
        let whole: String = bytes[start..end].iter().collect();
        let negative = start > 0 && bytes[start - 1] == '-';
        let sign = if negative { -1.0 } else { 1.0 };
        // 3V3, 1V8: the V is the decimal point.
        if end < bytes.len() && bytes[end] == 'V' {
            let mut frac_end = end + 1;
            while frac_end < bytes.len() && bytes[frac_end].is_ascii_digit() {
                frac_end += 1;
            }
            let fraction: String = bytes[end + 1..frac_end].iter().collect();
            let text = if fraction.is_empty() {
                whole
            } else {
                format!("{whole}.{fraction}")
            };
            return text.parse::<f64>().ok().map(|v| sign * v);
        }
        // 3.3V
        if end + 1 < bytes.len() && (bytes[end] == '.' || bytes[end] == ',') {
            let mut frac_end = end + 1;
            while frac_end < bytes.len() && bytes[frac_end].is_ascii_digit() {
                frac_end += 1;
            }
            if frac_end < bytes.len() && bytes[frac_end] == 'V' && frac_end > end + 1 {
                let fraction: String = bytes[end + 1..frac_end].iter().collect();
                return format!("{whole}.{fraction}")
                    .parse::<f64>()
                    .ok()
                    .map(|v| sign * v);
            }
        }
    }
    None
}

/// Connectors first, then regulators (`U`, `VR`, `PS`), as the likely
/// source of a supply net.
fn source_rank(designator: &str) -> u8 {
    let prefix: String = designator
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .collect::<String>()
        .to_uppercase();
    match prefix.as_str() {
        "J" | "P" | "X" | "CN" | "CON" => 0,
        "VR" | "PS" | "REG" => 1,
        "U" | "IC" => 2,
        _ => 3,
    }
}

/// `pcb.powerPads`: the pads of a net, the saved setting and suggestions.
///
/// # Errors
///
/// Fails if the board has no such net.
pub fn pads(pcb: &Pcb, params: &PadsParams) -> Result<Value, EngineError> {
    let net = pcb
        .nets
        .iter()
        .find(|n| n.name == params.net)
        .ok_or_else(|| {
            EngineError::not_found(format!("the board has no net \"{}\"", params.net))
        })?;
    let mut list: Vec<(String, String, String, String, bool)> = Vec::new();
    for fp in &pcb.footprints {
        for pad in &fp.pads {
            if pad.net == Some(net.id) {
                list.push((
                    fp.designator.clone(),
                    pad.number.clone(),
                    fp.value.clone(),
                    fp.footprint.clone(),
                    pad.kind == PadKind::ThroughHole,
                ));
            }
        }
    }
    list.sort_by(|a, b| {
        ew_schematic::connectivity::natural_cmp(&a.0, &b.0)
            .then_with(|| ew_schematic::connectivity::natural_cmp(&a.1, &b.1))
    });
    let source = list
        .iter()
        .min_by_key(|p| source_rank(&p.0))
        .map(|p| json!({"designator": p.0, "pad": p.1}));
    let saved = pcb.power.iter().find(|p| p.net == params.net);
    Ok(json!({
        "pads": list
            .iter()
            .map(|(designator, pad, value, footprint, tht)| json!({
                "designator": designator,
                "pad": pad,
                "value": value,
                "footprint": footprint,
                "throughHole": tht,
            }))
            .collect::<Vec<_>>(),
        "suggested": {
            "source": source,
            "voltage": voltage_of(&params.net),
        },
        "saved": saved,
    }))
}

/// A colour of the drop scale: from green (no drop) over yellow to red
/// (the largest drop), 0 ≤ t ≤ 1.
fn color(t: f64) -> String {
    const STOPS: [(f64, [f64; 3]); 4] = [
        (0.0, [26.0, 150.0, 65.0]),
        (0.4, [166.0, 217.0, 106.0]),
        (0.7, [253.0, 174.0, 97.0]),
        (1.0, [215.0, 25.0, 28.0]),
    ];
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut out = STOPS[0].1;
    for pair in STOPS.windows(2) {
        let ((a, ca), (b, cb)) = (pair[0], pair[1]);
        if t >= a && t <= b {
            let f = (t - a) / (b - a);
            out = [0, 1, 2].map(|i| ca[i] + (cb[i] - ca[i]) * f);
        }
    }
    format!(
        "#{:02x}{:02x}{:02x}",
        out[0].round() as u8,
        out[1].round() as u8,
        out[2].round() as u8
    )
}

fn mm(v: f64) -> f64 {
    (v / 1e4).round() / 100.0 + 0.0
}

/// Steps of the colour scale.
const STEPS: f64 = 32.0;

/// The scale of a picture: the smallest and largest drop on the layer.
#[derive(Clone, Copy)]
struct Scale {
    min: f64,
    max: f64,
}

impl Scale {
    fn of(map: &LayerMap) -> Self {
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        let mut take = |v: f64| {
            if v.is_finite() {
                min = min.min(v);
                max = max.max(v);
            }
        };
        for v in &map.cells {
            take(f64::from(*v));
        }
        for (_, _, _, a, b) in &map.tracks {
            take(*a);
            take(*b);
        }
        for (_, d) in &map.pads {
            take(*d);
        }
        if min > max {
            return Self { min: 0.0, max: 0.0 };
        }
        Self { min, max }
    }

    /// The step of a drop on the scale.
    fn step(self, drop: f64) -> f64 {
        let span = self.max - self.min;
        if span <= 0.0 || !drop.is_finite() {
            return 0.0;
        }
        (((drop - self.min) / span) * STEPS).round() / STEPS
    }
}

/// A picture of one layer: the board outline, the zone cells, tracks, pads
/// and vias coloured by their drop (mm, y down).
fn svg(pcb: &Pcb, map: &LayerMap, scale: Scale) -> String {
    let outline = ew_pcb::items::outline(pcb);
    let mut lo = V::new(f64::MAX, f64::MAX);
    let mut hi = V::new(f64::MIN, f64::MIN);
    let mut grow = |p: V| {
        lo = V::new(lo.x.min(p.x), lo.y.min(p.y));
        hi = V::new(hi.x.max(p.x), hi.y.max(p.y));
    };
    for p in outline.rings.iter().flatten() {
        grow(*p);
    }
    for (a, b, w, _, _) in &map.tracks {
        grow(a.sub(V::new(*w, *w)));
        grow(b.add(V::new(*w, *w)));
    }
    for (shape, _) in &map.pads {
        let b = shape.bbox();
        grow(b.min);
        grow(b.max);
    }
    if map.columns > 0 {
        grow(V::new(map.origin[0], map.origin[1]));
        grow(V::new(
            map.origin[0] + map.cell * map.columns as f64,
            map.origin[1] + map.cell * map.rows as f64,
        ));
    }
    if lo.x > hi.x {
        lo = V::new(0.0, 0.0);
        hi = V::new(1e7, 1e7);
    }
    let margin = (hi.x - lo.x).max(hi.y - lo.y) * 0.03;
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}">"#,
        mm(lo.x - margin),
        mm(-(hi.y + margin)),
        mm(hi.x - lo.x + 2.0 * margin),
        mm(hi.y - lo.y + 2.0 * margin)
    );
    // The board.
    let mut path = String::new();
    for ring in &outline.rings {
        for (i, p) in ring.iter().enumerate() {
            let _ = write!(
                path,
                "{}{} {}",
                if i == 0 { 'M' } else { 'L' },
                mm(p.x),
                mm(-p.y)
            );
        }
        path.push('Z');
    }
    if !path.is_empty() {
        let _ = write!(
            out,
            r##"<path d="{path}" fill="#8080801f" fill-rule="evenodd" stroke="#888" stroke-width="0.15"/>"##
        );
    }
    cells_svg(&mut out, map, scale);
    tracks_svg(&mut out, map, scale);
    pads_svg(&mut out, map, scale);
    out.push_str("</svg>");
    out
}

/// Zone cells: runs of one colour per row.
fn cells_svg(out: &mut String, map: &LayerMap, scale: Scale) {
    // Zone cells: runs of one colour per row.
    if map.columns > 0 {
        let mut by_color: std::collections::BTreeMap<String, String> =
            std::collections::BTreeMap::new();
        let cell = map.cell;
        for row in 0..map.rows {
            let mut column = 0;
            while column < map.columns {
                let value = f64::from(map.cells[row * map.columns + column]);
                if value.is_nan() {
                    column += 1;
                    continue;
                }
                let s = scale.step(value);
                let mut end = column + 1;
                while end < map.columns {
                    let next = f64::from(map.cells[row * map.columns + end]);
                    if next.is_nan() || (scale.step(next) - s).abs() > 1e-9 {
                        break;
                    }
                    end += 1;
                }
                let x = map.origin[0] + column as f64 * cell;
                let y = map.origin[1] + (row + 1) as f64 * cell;
                let _ = write!(
                    by_color.entry(color(s)).or_default(),
                    "M{} {}h{}v{}h{}Z",
                    mm(x),
                    mm(-y),
                    mm((end - column) as f64 * cell),
                    mm(cell),
                    mm(-((end - column) as f64) * cell)
                );
                column = end;
            }
        }
        for (fill, d) in by_color {
            let _ = write!(out, r#"<path d="{d}" fill="{fill}"/>"#);
        }
    }
}

/// Tracks, in up to eight pieces for a smooth colour.
fn tracks_svg(out: &mut String, map: &LayerMap, scale: Scale) {
    // Tracks, in up to eight pieces for a smooth colour.
    for (a, b, width, da, db) in &map.tracks {
        let length = a.dist(*b);
        let pieces = ((length / 2e6).ceil() as usize).clamp(1, 8);
        for k in 0..pieces {
            let t0 = k as f64 / pieces as f64;
            let t1 = (k + 1) as f64 / pieces as f64;
            let p0 = a.add(b.sub(*a).scale(t0));
            let p1 = a.add(b.sub(*a).scale(t1));
            let d = da + (db - da) * (t0 + t1) / 2.0;
            let _ = write!(
                out,
                r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}" stroke-linecap="round"/>"#,
                mm(p0.x),
                mm(-p0.y),
                mm(p1.x),
                mm(-p1.y),
                color(scale.step(d)),
                mm(*width)
            );
        }
    }
}

/// Pads and vias.
fn pads_svg(out: &mut String, map: &LayerMap, scale: Scale) {
    // Pads and vias.
    for (shape, drop) in &map.pads {
        let fill = color(scale.step(*drop));
        if let Core::Point(p) = shape.core {
            let _ = write!(
                out,
                r##"<circle cx="{}" cy="{}" r="{}" fill="{fill}" stroke="#333" stroke-width="0.05"/>"##,
                mm(p.x),
                mm(-p.y),
                mm(shape.radius)
            );
            continue;
        }
        let mut d = String::new();
        for polygon in shape.outlines(0.0, 5_000.0) {
            for ring in polygon {
                for (i, p) in ring.iter().enumerate() {
                    let _ = write!(
                        d,
                        "{}{} {}",
                        if i == 0 { 'M' } else { 'L' },
                        mm(p.x),
                        mm(-p.y)
                    );
                }
                d.push('Z');
            }
        }
        let _ = write!(
            out,
            r##"<path d="{d}" fill="{fill}" stroke="#333" stroke-width="0.05"/>"##
        );
    }
}

fn layer_name(pcb: &Pcb, layer: CopperLayer) -> String {
    pcb.stackup
        .layers
        .iter()
        .find_map(|l| match l {
            ew_model::pcb::StackupLayer::Copper {
                layer: own, name, ..
            } if *own == layer && !name.is_empty() => Some(name.clone()),
            _ => None,
        })
        .unwrap_or_else(|| match layer {
            CopperLayer::Top => "Top".to_owned(),
            CopperLayer::Bottom => "Bottom".to_owned(),
            CopperLayer::Inner(n) => format!("Inner {n}"),
        })
}

/// `pcb.powerAnalysis`: the analysis of a supply net.
///
/// # Errors
///
/// Fails if the net or source pad does not exist, or no source or voltage
/// is given or saved.
pub fn analysis(pcb: &Pcb, params: &AnalysisParams) -> Result<Value, EngineError> {
    let saved = pcb.power.iter().find(|p| p.net == params.net);
    let source = params
        .source
        .clone()
        .or_else(|| saved.map(|s| s.source.clone()))
        .ok_or_else(|| EngineError::invalid_params("give the source pad"))?;
    let voltage = params
        .voltage
        .or_else(|| saved.map(|s| s.voltage))
        .or_else(|| voltage_of(&params.net))
        .ok_or_else(|| EngineError::invalid_params("give the voltage of the source"))?;
    let loads = params
        .loads
        .clone()
        .or_else(|| saved.map(|s| s.loads.clone()))
        .unwrap_or_default();
    let setup = PowerNet {
        net: params.net.clone(),
        source,
        voltage,
        loads,
    };
    let defaults = Options::default();
    let options = Options {
        temperature: params.temperature.unwrap_or(defaults.temperature),
        plating: params.plating.unwrap_or(defaults.plating).max(1_000.0),
        cell: params.cell.map(|c| c.max(10_000.0)),
        rise: params.rise.unwrap_or(defaults.rise).max(1.0),
    };
    let report: Report = analyse(pcb, &setup, &options).map_err(|error| match error {
        ew_pcb::power::PowerError::NoNet(_) => EngineError::not_found(error.to_string()),
        ew_pcb::power::PowerError::NoSource(..) => EngineError::invalid_params(error.to_string()),
    })?;
    let limit = params.limit.unwrap_or(50);
    let overloaded_tracks = report.tracks.iter().filter(|t| t.current > t.limit).count();
    let overloaded_vias = report.vias.iter().filter(|v| v.current > v.limit).count();
    Ok(json!({
        "net": setup.net,
        "voltage": voltage,
        "source": setup.source,
        "loads": report.loads,
        "current": report.current,
        "maxDrop": report.max_drop,
        "maxDropPercent": if voltage == 0.0 { 0.0 } else { report.max_drop / voltage.abs() * 100.0 },
        "loss": report.loss,
        "tracks": report.tracks.iter().take(limit).collect::<Vec<_>>(),
        "vias": report.vias.iter().take(limit).collect::<Vec<_>>(),
        "overloaded": {"tracks": overloaded_tracks, "vias": overloaded_vias},
        "spots": report.spots,
        "missing": report.missing,
        "layers": report.layers.iter().filter_map(|map| {
            let layer = map.layer?;
            let scale = Scale::of(map);
            Some(json!({
                "layer": layer,
                "name": layer_name(pcb, layer),
                "min": scale.min,
                "max": scale.max,
                "svg": svg(pcb, map, scale),
            }))
        }).collect::<Vec<_>>(),
        "colors": (0..=8).map(|i| color(f64::from(i) / 8.0)).collect::<Vec<_>>(),
        "options": {
            "temperature": options.temperature,
            "plating": options.plating,
            "rise": options.rise,
        },
        "cell": report.cell,
        "nodes": report.nodes,
        "iterations": report.iterations,
        "converged": report.converged,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn net_names_say_their_voltage() {
        assert_eq!(voltage_of("+3V3"), Some(3.3));
        assert_eq!(voltage_of("1V8"), Some(1.8));
        assert_eq!(voltage_of("+5V"), Some(5.0));
        assert_eq!(voltage_of("-12V"), Some(-12.0));
        assert_eq!(voltage_of("VCC_3.3V"), Some(3.3));
        assert_eq!(voltage_of("+12VA"), Some(12.0));
        assert_eq!(voltage_of("VCC"), None);
        assert_eq!(voltage_of("GND"), None);
    }

    #[test]
    fn the_scale_runs_from_green_to_red() {
        assert_eq!(color(0.0), "#1a9641");
        assert_eq!(color(1.0), "#d7191c");
        assert_eq!(color(f64::NAN), "#1a9641");
    }

    #[test]
    fn regulators_and_connectors_come_first() {
        assert!(source_rank("J3") < source_rank("U1"));
        assert!(source_rank("VR1") < source_rank("U1"));
        assert!(source_rank("U1") < source_rank("C1"));
    }
}
