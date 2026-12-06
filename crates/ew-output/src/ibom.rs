//! The interactive bill of materials: one self-contained HTML file for
//! assembling a board by hand. The table groups equal parts; a click on a
//! row shows where its parts are on the top and bottom views of the board,
//! a click on a part finds its row, and a box per row ticks off what is
//! placed (kept in the browser). Works offline, without any library.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use ew_model::layer::{CopperLayer, Layer, Side};
use ew_model::pcb::Pcb;
use ew_model::project::Project;
use ew_pcb::geom::V;
use serde::Serialize;

use crate::art::{BoardArt, Feature};
use crate::bom;
use crate::print;

/// Curves are drawn with this tolerance (nm).
const TOLERANCE: f64 = 20_000.0;

fn mm(v: f64) -> f64 {
    // `+ 0.0` turns -0 into 0.
    (v / 1e4).round() / 100.0 + 0.0
}

/// A point in the SVG: millimetres, y down.
fn point(out: &mut String, p: V) {
    let _ = write!(out, "{} {}", mm(p.x), mm(-p.y));
}

fn ring(out: &mut String, ring: &[V]) {
    for (i, p) in ring.iter().enumerate() {
        out.push(if i == 0 { 'M' } else { 'L' });
        point(out, *p);
    }
    out.push('Z');
}

/// The arc from `start` to `end` around `center` as an SVG arc.
fn arc(out: &mut String, start: V, end: V, center: V, ccw: bool) {
    let r = mm(center.dist(start));
    out.push('M');
    point(out, start);
    let cross =
        (start.x - center.x) * (end.y - center.y) - (start.y - center.y) * (end.x - center.x);
    let large = if ccw { cross < 0.0 } else { cross > 0.0 };
    // y is mirrored in the SVG: counter-clockwise becomes clockwise.
    let _ = write!(out, "A{r} {r} 0 {} {} ", u8::from(large), u8::from(!ccw));
    point(out, end);
}

#[derive(Serialize, Default)]
struct SideArt {
    /// Filled areas: pads and filled silkscreen.
    pads: String,
    silk_fill: String,
    /// Silkscreen strokes by width (mm).
    silk: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct PartArt {
    designator: String,
    side: &'static str,
    /// The part's box: x0, y0, x1, y1 (mm, y down).
    bbox: [f64; 4],
    pads: String,
}

#[derive(Serialize)]
struct Line {
    /// The cells, as the columns of the bill of materials.
    cells: Vec<String>,
    designators: Vec<String>,
    dnp: bool,
}

#[derive(Serialize)]
struct Data {
    title: String,
    details: Vec<(String, String)>,
    /// x0, y0, x1, y1 of the board (mm, y down).
    bounds: [f64; 4],
    outline: String,
    top: SideArt,
    bottom: SideArt,
    parts: Vec<PartArt>,
    headers: Vec<String>,
    /// Columns with numbers (right-aligned).
    numeric: Vec<bool>,
    lines: Vec<Line>,
}

fn side_art(art: &BoardArt<'_>, pcb: &Pcb, side: Side) -> SideArt {
    let mut out = SideArt::default();
    let copper = Layer::Copper(if side == Side::Top {
        CopperLayer::Top
    } else {
        CopperLayer::Bottom
    });
    let count = pcb.stackup.copper_count();
    for fp in &pcb.footprints {
        let xf = ew_pcb::items::footprint_xform(fp);
        for pad in &fp.pads {
            if crate::art::pad_on(fp, pad, copper, count) {
                for polygon in ew_pcb::items::pad_shape(pad, &xf, 0.0).outlines(0.0, TOLERANCE) {
                    for r in &polygon {
                        ring(&mut out.pads, r);
                    }
                }
            }
        }
    }
    for feature in art.features(Layer::Silkscreen(side)) {
        match feature {
            Feature::Line { a, b, width, .. } => {
                let path = out
                    .silk
                    .entry(format!("{}", mm(width).max(0.05)))
                    .or_default();
                path.push('M');
                point(path, a);
                path.push('L');
                point(path, b);
            }
            Feature::Arc {
                start,
                end,
                center,
                ccw,
                width,
                ..
            } => {
                let path = out
                    .silk
                    .entry(format!("{}", mm(width).max(0.05)))
                    .or_default();
                arc(path, start, end, center, ccw);
            }
            Feature::Region { outline, .. } => ring(&mut out.silk_fill, &outline),
            Feature::Flash { shape, .. } => {
                for polygon in shape.outlines(0.0, TOLERANCE) {
                    for r in &polygon {
                        ring(&mut out.silk_fill, r);
                    }
                }
            }
        }
    }
    out
}

/// The interactive bill of materials of a board, with the columns and
/// lines of `options`.
#[must_use]
pub fn html(
    project: &Project,
    pcb: &Pcb,
    art: &BoardArt<'_>,
    options: &bom::BomOptions,
    details: Vec<(String, String)>,
) -> String {
    let outline = ew_pcb::items::outline(pcb);
    let mut outline_path = String::new();
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for r in &outline.rings {
        ring(&mut outline_path, r);
        for p in r {
            bounds = [
                bounds[0].min(mm(p.x)),
                bounds[1].min(mm(-p.y)),
                bounds[2].max(mm(p.x)),
                bounds[3].max(mm(-p.y)),
            ];
        }
    }
    let mut parts = Vec::new();
    for fp in &pcb.footprints {
        let xf = ew_pcb::items::footprint_xform(fp);
        let mut pads = String::new();
        for pad in &fp.pads {
            for polygon in ew_pcb::items::pad_shape(pad, &xf, 0.0).outlines(0.0, TOLERANCE) {
                for r in &polygon {
                    ring(&mut pads, r);
                }
            }
        }
        let b = print::footprint_box(fp);
        let bbox = [mm(b[0]), mm(-b[3]), mm(b[2]), mm(-b[1])];
        if outline.rings.is_empty() {
            bounds = [
                bounds[0].min(bbox[0]),
                bounds[1].min(bbox[1]),
                bounds[2].max(bbox[2]),
                bounds[3].max(bbox[3]),
            ];
        }
        parts.push(PartArt {
            designator: fp.designator.clone(),
            side: if fp.side == Side::Bottom { "B" } else { "F" },
            bbox,
            pads,
        });
    }
    if !bounds[0].is_finite() {
        bounds = [0.0, 0.0, 10.0, 10.0];
    }
    // The lines and columns of the bill of materials.
    let all = bom::parts(project, Some(pcb));
    let lines = bom::lines(&all, options)
        .iter()
        .enumerate()
        .map(|(i, members)| Line {
            cells: bom::cells(members, i, &options.columns)
                .iter()
                .zip(&options.columns)
                .map(|(cell, column)| {
                    let text = cell.text();
                    // Footprints without their library: the table stays narrow.
                    if column.field == "footprint" {
                        text.rsplit(':').next().unwrap_or_default().to_owned()
                    } else {
                        text
                    }
                })
                .collect(),
            designators: members.iter().map(|p| p.designator.clone()).collect(),
            dnp: members.iter().all(|p| p.dnp),
        })
        .collect();
    let data = Data {
        title: if pcb.name == project.manifest.name {
            pcb.name.clone()
        } else {
            format!("{} – {}", project.manifest.name, pcb.name)
        },
        details,
        bounds,
        outline: outline_path,
        top: side_art(art, pcb, Side::Top),
        bottom: side_art(art, pcb, Side::Bottom),
        parts,
        headers: options.columns.iter().map(bom::Column::heading).collect(),
        numeric: options
            .columns
            .iter()
            .map(|c| matches!(c.field.as_str(), "item" | "quantity"))
            .collect(),
        lines,
    };
    let json = serde_json::to_string(&data)
        .unwrap_or_else(|_| "{}".to_owned())
        .replace("</", "<\\/");
    let title = bom::escape_xml(&data.title);
    PAGE.replace("{{title}}", &title).replace("{{data}}", &json)
}

const PAGE: &str = include_str!("ibom.html");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arcs_flip_with_the_y_axis() {
        let mut out = String::new();
        arc(
            &mut out,
            V::new(1e6, 0.0),
            V::new(0.0, 1e6),
            V::new(0.0, 0.0),
            true,
        );
        // A quarter circle, counter-clockwise on the board: clockwise in SVG.
        assert_eq!(out, "M1 0A1 1 0 0 0 0 -1");
    }
}
