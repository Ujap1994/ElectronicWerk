//! Every kind of copper a board can have — rotated and rounded pads,
//! trapezoids, custom pads, slots, arcs, zone fills with holes, parts on the
//! bottom — written as Gerber and drill files, read back and compared with
//! the exact shapes of the board, pixel by pixel.

#![allow(
    clippy::unwrap_used,
    clippy::print_stderr,
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "test helpers"
)]

use ew_model::id::Id;
use ew_model::layer::{CopperLayer, Layer, Side};
use ew_model::pcb::{BoardShape, FootprintInstance, Net, Pcb, Stackup, Track, Via, Zone, ZoneFill};
use ew_model::shape::Geometry;
use ew_model::units::{Point, mm, um};
use ew_output::art::{ArtOptions, BoardArt};
use ew_output::drill::{DrillOptions, drill_files};
use ew_output::gerber::{Context, GerberOptions, gerbers};
use ew_output::raster::Bitmap;
use ew_output::read;
use ew_pcb::geom::V;
use ew_pcb::items::Board;
use serde_json::json;

const PIXEL: f64 = 10_000.0;

fn footprint(value: serde_json::Value) -> FootprintInstance {
    serde_json::from_value(value).unwrap()
}

fn test_board() -> Pcb {
    let mut pcb = Pcb::new(Id::random(), "test", Stackup::standard(2, mm(1) + um(600)));
    let gnd = Id::random();
    let sig = Id::random();
    for (id, name) in [(gnd, "GND"), (sig, "SIG,1")] {
        pcb.nets.insert(Net {
            id,
            name: name.into(),
            class: String::new(),
        });
    }
    pcb.shapes.insert(BoardShape {
        id: Id::random(),
        layer: Layer::Outline,
        geometry: Geometry::Rect {
            start: Point::mm(0, 0),
            end: Point::mm(40, 30),
        },
        width: um(100),
        filled: false,
    });
    let n = |id: Id| json!(id);
    pcb.footprints.insert(footprint(json!({
        "id": Id::random(),
        "footprint": "Mixed",
        "designator": "U1",
        "at": [mm(12), mm(15)],
        "rotation": 30,
        "pads": [
            { "id": Id::random(), "number": "1", "net": n(sig), "shape": "rect",
              "at": [mm(-4), mm(3)], "size": [um(1500), um(600)], "layers": ["cu.top", "mask.top", "paste.top"] },
            { "id": Id::random(), "number": "2", "shape": { "roundRect": { "ratio": 250 } },
              "at": [mm(-1), mm(3)], "rotation": 15, "size": [um(1600), um(900)], "layers": ["cu.top", "mask.top"] },
            { "id": Id::random(), "number": "3", "net": n(gnd), "shape": "oval",
              "at": [mm(2), mm(3)], "rotation": 45, "size": [mm(2), mm(1)], "layers": ["cu.top", "mask.top"] },
            { "id": Id::random(), "number": "4", "shape": { "trapezoid": { "delta": [um(400), 0] } },
              "at": [mm(-4), mm(-2)], "size": [mm(2), um(1200)], "layers": ["cu.top"] },
            { "id": Id::random(), "number": "5", "shape": { "custom": { "points": [
                [0, 0], [mm(2), 0], [mm(2), um(600)], [um(600), um(600)], [um(600), mm(2)], [0, mm(2)]
              ] } },
              "at": [mm(0), mm(-3)], "size": [um(600), um(600)], "layers": ["cu.top"] },
            { "id": Id::random(), "number": "6", "shape": "circle",
              "at": [mm(4), mm(-2)], "size": [um(1200), um(1200)], "layers": ["cu.top"] }
        ]
    })));
    pcb.footprints.insert(footprint(json!({
        "id": Id::random(),
        "footprint": "Header",
        "designator": "J1",
        "at": [mm(30), mm(12)],
        "rotation": 90,
        "side": "bottom",
        "pads": [
            { "id": Id::random(), "number": "1", "net": n(gnd), "kind": "throughHole", "shape": "rect",
              "at": [0, 0], "size": [um(1700), um(1700)], "drill": { "diameter": mm(1) },
              "layers": ["cu.*", "mask.*"] },
            { "id": Id::random(), "number": "2", "net": n(sig), "kind": "throughHole", "shape": "oval",
              "at": [mm(3), 0], "size": [mm(3), um(1500)],
              "drill": { "diameter": um(700), "slotLength": um(2000) },
              "layers": ["cu.*", "mask.*"] },
            { "id": Id::random(), "number": "3", "shape": "rect",
              "at": [mm(6), mm(1)], "size": [mm(2), mm(1)], "layers": ["cu.top", "mask.top"] }
        ]
    })));
    pcb.footprints.insert(footprint(json!({
        "id": Id::random(),
        "footprint": "Hole",
        "designator": "H1",
        "at": [mm(35), mm(25)],
        "pads": [
            { "id": Id::random(), "number": "", "kind": "npThroughHole", "shape": "circle",
              "at": [0, 0], "size": [mm(3), mm(3)], "drill": { "diameter": mm(3) },
              "layers": ["cu.*", "mask.*"] }
        ]
    })));
    pcb.tracks.insert(Track {
        id: Id::random(),
        layer: CopperLayer::Top,
        net: Some(sig),
        width: um(300),
        start: Point::mm(4, 4),
        end: Point::mm(10, 4),
        mid: None,
        locked: false,
    });
    pcb.tracks.insert(Track {
        id: Id::random(),
        layer: CopperLayer::Top,
        net: Some(sig),
        width: um(400),
        start: Point::mm(20, 4),
        end: Point::mm(26, 4),
        mid: Some(Point::mm(23, 7)),
        locked: false,
    });
    pcb.tracks.insert(Track {
        id: Id::random(),
        layer: CopperLayer::Bottom,
        net: Some(sig),
        width: um(250),
        start: Point::mm(26, 4),
        end: Point::mm(30, 8),
        mid: Some(Point::new(mm(29), mm(5))),
        locked: false,
    });
    pcb.vias.insert(Via {
        id: Id::random(),
        at: Point::mm(26, 4),
        diameter: um(800),
        drill: um(400),
        net: Some(sig),
        from: CopperLayer::Top,
        to: CopperLayer::Bottom,
        micro: false,
        fill: None,
        locked: false,
    });
    let zone = Zone {
        id: Id::random(),
        name: "GND".into(),
        net: Some(gnd),
        layers: vec![CopperLayer::Top, CopperLayer::Bottom],
        outline: vec![
            Point::mm(1, 1),
            Point::mm(39, 1),
            Point::mm(39, 29),
            Point::mm(1, 29),
        ],
        holes: Vec::new(),
        priority: 0,
        keepout: None,
        fill: ZoneFill::default(),
        filled: Vec::new(),
        teardrop: false,
        flex: None,
    };
    let zone_id = zone.id;
    pcb.zones.insert(zone);
    let fills = ew_pcb::fill::fill(&pcb, None, None);
    for filled in fills {
        if let Some(z) = pcb.zones.get_mut(filled.zone) {
            z.filled = filled.areas;
        }
    }
    let holes: usize = pcb
        .zones
        .get(zone_id)
        .unwrap()
        .filled
        .iter()
        .map(|a| a.holes.len())
        .sum();
    assert!(holes > 0, "the fill should have holes around other nets");
    pcb
}

fn context() -> Context {
    Context {
        version: "test".into(),
        created: String::new(),
        project: "test".into(),
        guid: "x".into(),
        revision: "1".into(),
        stem: "test".into(),
    }
}

#[test]
fn gerbers_draw_the_exact_copper() {
    let pcb = test_board();
    let resolve = |s: &str| s.to_owned();
    let art = BoardArt::new(&pcb, ArtOptions::default(), &resolve);
    let options = GerberOptions {
        layers: vec![
            Layer::Copper(CopperLayer::Top),
            Layer::Copper(CopperLayer::Bottom),
        ],
        job_file: false,
        ..GerberOptions::default()
    };
    let files = gerbers(&art, &options, &context());
    let board = Board::new(&pcb);
    let bounds = [-1e6, -1e6, 41e6, 31e6];
    for (file, layer) in files.iter().zip([CopperLayer::Top, CopperLayer::Bottom]) {
        let text = String::from_utf8(file.data.clone()).unwrap();
        let image = read::read(&text).unwrap();
        assert!(image.warnings.is_empty(), "{:?}", image.warnings);
        let ours = Bitmap::of(&image, bounds, PIXEL, V::new(0.0, 0.0));
        let bit = board.layer_bit(layer).unwrap();
        let mut exact = Bitmap::new(bounds, PIXEL);
        // A mounting hole without a copper ring has no copper to plot.
        let bare_hole = |item: &&ew_pcb::items::CopperItem| match item.item {
            ew_pcb::items::ItemRef::Pad { footprint, index } => pcb
                .footprints
                .get(footprint)
                .and_then(|fp| fp.pads.get(index))
                .is_some_and(|pad| pad.kind == ew_model::pcb::PadKind::NpThroughHole),
            _ => false,
        };
        for item in board
            .copper
            .iter()
            .filter(|c| c.layers & bit != 0)
            .filter(|c| !bare_hole(c))
        {
            exact.paint(&item.shape, true, V::new(0.0, 0.0));
        }
        let differ = ours.difference(&exact);
        let ratio = differ as f64 / exact.count() as f64;
        eprintln!(
            "{}: {} px, differ {differ} ({:.4} %)",
            file.name,
            exact.count(),
            ratio * 100.0
        );
        if let Ok(dir) = std::env::var("EW_RASTER_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::write(dir.join(format!("{}-gerber.pgm", file.name)), ours.pgm()).unwrap();
            std::fs::write(dir.join(format!("{}-exact.pgm", file.name)), exact.pgm()).unwrap();
        }
        assert!(
            ratio < 0.0005,
            "{}: {:.4} % differ",
            file.name,
            ratio * 100.0
        );
    }
    // Net names with commas are escaped.
    let top = String::from_utf8(files[0].data.clone()).unwrap();
    assert!(top.contains("%TO.N,SIG\\u002C1*%"));
}

#[test]
fn drill_files_hold_every_hole() {
    let pcb = test_board();
    let files = drill_files(&pcb, DrillOptions::default(), "test", "test", "");
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["test-PTH.drl", "test-NPTH.drl"]);
    let pth = read::read(&String::from_utf8(files[0].data.clone()).unwrap()).unwrap();
    let npth = read::read(&String::from_utf8(files[1].data.clone()).unwrap()).unwrap();
    // Two plated pad holes (one a slot) and the via; one mounting hole.
    assert_eq!(pth.objects.len(), 3);
    assert_eq!(npth.objects.len(), 1);
    let board = Board::new(&pcb);
    for hole in &board.holes {
        let image = if hole.plated { &pth } else { &npth };
        let center = hole.shape.anchor();
        assert!(
            image.objects.iter().any(|o| o.shape.contains(center)),
            "hole at {center:?}"
        );
    }
    let slot = String::from_utf8(files[0].data.clone()).unwrap();
    assert!(slot.contains("G85"), "{slot}");
}

#[test]
fn bottom_parts_go_to_the_bottom_layers() {
    let pcb = test_board();
    let resolve = |s: &str| s.to_owned();
    let art = BoardArt::new(&pcb, ArtOptions::default(), &resolve);
    // Pad 3 of J1 is an SMD pad on the "top" of a part placed on the bottom.
    let bottom = art.features(Layer::Copper(CopperLayer::Bottom));
    let top = art.features(Layer::Copper(CopperLayer::Top));
    let pin = |features: &[ew_output::art::Feature], number: &str| {
        features.iter().any(|f| {
            f.attributes()
                .pin
                .as_ref()
                .is_some_and(|(d, n)| d == "J1" && n == number)
        })
    };
    assert!(pin(&bottom, "3") && !pin(&top, "3"));
    assert!(pin(&bottom, "1") && pin(&top, "1"));
    let mask = art.features(Layer::SolderMask(Side::Bottom));
    assert_eq!(mask.len(), 4, "J1 pads 1–3 and the mounting hole");
}

#[test]
fn drill_map_and_prints() {
    let pcb = test_board();
    let resolve = |s: &str| s.to_owned();
    let art = BoardArt::new(&pcb, ArtOptions::default(), &resolve);
    let doc = ew_output::drillmap::drill_map_doc(
        &art,
        &ew_output::drillmap::Labels::default(),
        "test",
        "",
    );
    let pdf = ew_output::pdf::write(&doc);
    assert!(pdf.starts_with(b"%PDF-1.7"));
    let svg = ew_output::svg::write(&doc.pages[0], &doc.title);
    assert!(svg.contains("<path"));
    if let Ok(dir) = std::env::var("EW_RASTER_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::write(dir.join("drillmap.pdf"), &pdf).unwrap();
        std::fs::write(dir.join("drillmap.svg"), &svg).unwrap();
    }
    // The legend lists the via, the two plated sizes and the mounting hole.
    assert_eq!(
        ew_output::drillmap::tools(&ew_output::drill::holes(&pcb)).len(),
        4
    );
}

/// A small reader for the features files we write: symbols `r`, `rect`
/// (rounded), `oval` and user symbols; pads, lines, arcs and surfaces.
mod odb_read {
    use std::collections::HashMap;

    use ew_pcb::geom::{Shape, V};

    fn num(text: &str) -> f64 {
        text.parse().unwrap()
    }

    /// The contours of the surfaces in a features file: (island, holes).
    pub fn surfaces(text: &str) -> Vec<(Vec<V>, Vec<Vec<V>>)> {
        let mut out: Vec<(Vec<V>, Vec<Vec<V>>)> = Vec::new();
        let mut ring: Vec<V> = Vec::new();
        let mut island = true;
        for line in text.lines() {
            let f: Vec<&str> = line.split_whitespace().collect();
            match f.first().copied() {
                Some("OB") => {
                    ring = vec![V::new(num(f[1]) * 1e6, num(f[2]) * 1e6)];
                    island = f[3] == "I";
                }
                Some("OS") => ring.push(V::new(num(f[1]) * 1e6, num(f[2]) * 1e6)),
                Some("OE") => {
                    ring.pop();
                    let area = ew_pcb::geom::signed_area2(&ring);
                    if island {
                        assert!(area < 0.0, "islands turn clockwise");
                        out.push((std::mem::take(&mut ring), Vec::new()));
                    } else {
                        assert!(area > 0.0, "holes turn counter-clockwise");
                        out.last_mut().unwrap().1.push(std::mem::take(&mut ring));
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn symbol(name: &str, at: V, cw: f64, user: &HashMap<String, String>) -> Vec<Shape> {
        let turn = -cw.to_radians();
        let place = |p: V| at.add(p.rotate(turn));
        if let Some(d) = name.strip_prefix('r').filter(|r| !r.starts_with('e')) {
            return vec![Shape::disc(at, num(d) * 1e3 / 2.0)];
        }
        if let Some(rest) = name.strip_prefix("rect") {
            let parts: Vec<&str> = rest.split('x').collect();
            let (w, h) = (num(parts[0]) * 1e3, num(parts[1]) * 1e3);
            let r = parts
                .get(2)
                .and_then(|p| p.strip_prefix('r'))
                .map_or(0.0, |r| num(r) * 1e3);
            let (hw, hh) = (w / 2.0 - r, h / 2.0 - r);
            let ring = vec![
                place(V::new(-hw, -hh)),
                place(V::new(hw, -hh)),
                place(V::new(hw, hh)),
                place(V::new(-hw, hh)),
            ];
            return vec![Shape::polygon(ring, Vec::new(), r)];
        }
        if let Some(rest) = name.strip_prefix("oval") {
            let (w, h) = rest.split_once('x').unwrap();
            let (w, h) = (num(w) * 1e3, num(h) * 1e3);
            let r = w.min(h) / 2.0;
            let (dx, dy) = ((w / 2.0 - r).max(0.0), (h / 2.0 - r).max(0.0));
            return vec![Shape::stadium(
                place(V::new(-dx, -dy)),
                place(V::new(dx, dy)),
                r,
            )];
        }
        let body = user.get(name).unwrap_or_else(|| panic!("symbol {name}"));
        surfaces(body)
            .into_iter()
            .map(|(island, holes)| {
                let shift = |ring: Vec<V>| ring.into_iter().map(|p| p.add(at)).collect();
                Shape::polygon(shift(island), holes.into_iter().map(shift).collect(), 0.0)
            })
            .collect()
    }

    /// The shapes of a features file (dark only: we write positive
    /// features).
    pub fn shapes(text: &str, user: &HashMap<String, String>) -> Vec<Shape> {
        assert!(text.starts_with("UNITS=MM"));
        let mut symbols: Vec<String> = Vec::new();
        let mut out = Vec::new();
        let mut surface = String::new();
        let mut in_surface = false;
        let mut count = 0;
        for line in text.lines() {
            if in_surface {
                surface.push_str(line);
                surface.push('\n');
                if line == "SE" {
                    in_surface = false;
                    for (island, holes) in surfaces(&surface) {
                        out.push(Shape::polygon(island, holes, 0.0));
                    }
                    surface.clear();
                }
                continue;
            }
            let record = line.split(';').next().unwrap();
            let f: Vec<&str> = record.split_whitespace().collect();
            match f.first().copied() {
                Some(s) if s.starts_with('$') => symbols.push(f[1].to_owned()),
                Some("P") => {
                    count += 1;
                    let at = V::new(num(f[1]) * 1e6, num(f[2]) * 1e6);
                    let name = &symbols[f[3].parse::<usize>().unwrap()];
                    assert_eq!(f[6], "8");
                    out.extend(symbol(name, at, num(f[7]), user));
                }
                Some("L") => {
                    count += 1;
                    let a = V::new(num(f[1]) * 1e6, num(f[2]) * 1e6);
                    let b = V::new(num(f[3]) * 1e6, num(f[4]) * 1e6);
                    let name = &symbols[f[5].parse::<usize>().unwrap()];
                    let width = num(&name[1..]) * 1e3;
                    out.push(Shape::stadium(a, b, width / 2.0));
                }
                Some("A") => {
                    count += 1;
                    let p = |i: usize| V::new(num(f[i]) * 1e6, num(f[i + 1]) * 1e6);
                    let (s, e, c) = (p(1), p(3), p(5));
                    let name = &symbols[f[7].parse::<usize>().unwrap()];
                    let width = num(&name[1..]) * 1e3;
                    let cw = f[10] == "Y";
                    let a0 = (s.y - c.y).atan2(s.x - c.x);
                    let a1 = (e.y - c.y).atan2(e.x - c.x);
                    let mut sweep = if cw { a0 - a1 } else { a1 - a0 };
                    if sweep <= 0.0 {
                        sweep += std::f64::consts::TAU;
                    }
                    let r = s.dist(c);
                    let steps = 64;
                    let mut last = s;
                    for k in 1..=steps {
                        let t = f64::from(k) / f64::from(steps);
                        let a = if cw { a0 - sweep * t } else { a0 + sweep * t };
                        let q = c.add(V::new(r * a.cos(), r * a.sin()));
                        out.push(Shape::stadium(last, q, width / 2.0));
                        last = q;
                    }
                }
                Some("S") => {
                    count += 1;
                    in_surface = true;
                    surface.clear();
                }
                _ => {}
            }
        }
        let declared: usize = text
            .lines()
            .find_map(|l| l.strip_prefix("F "))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(declared, count, "F counts every feature");
        out
    }
}

#[test]
fn odb_draws_the_exact_copper_and_links_every_pad() {
    use std::collections::HashMap;

    let pcb = test_board();
    let resolve = |s: &str| s.to_owned();
    let art = BoardArt::new(&pcb, ArtOptions::default(), &resolve);
    let files = ew_output::odb::files(
        &art,
        ew_output::odb::Units::Mm,
        &ew_output::odb::Context {
            version: "test".into(),
            created: "2026-11-29T12:00:00Z".into(),
        },
    );
    let text = |name: &str| -> String {
        let file = files
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("no {name}"));
        String::from_utf8(file.data.clone()).unwrap()
    };
    // Every mandatory file.
    for name in [
        "matrix/matrix",
        "misc/info",
        "fonts/standard",
        "steps/pcb/stephdr",
        "steps/pcb/profile",
        "steps/pcb/eda/data",
        "steps/pcb/netlists/cadnet/netlist",
        "steps/pcb/layers/comp_+_top/components",
        "steps/pcb/layers/comp_+_bot/components",
        "steps/pcb/layers/drill/tools",
    ] {
        text(name);
    }
    // Every matrix layer has its features.
    let matrix = text("matrix/matrix");
    for name in matrix
        .lines()
        .filter_map(|l| l.trim().strip_prefix("NAME="))
        .filter(|n| *n != "PCB")
    {
        text(&format!(
            "steps/pcb/layers/{}/features",
            name.to_ascii_lowercase()
        ));
    }
    let user: HashMap<String, String> = files
        .iter()
        .filter_map(|f| {
            let name = f.name.strip_prefix("symbols/")?.strip_suffix("/features")?;
            Some((name.to_owned(), String::from_utf8(f.data.clone()).unwrap()))
        })
        .collect();
    assert!(
        !user.is_empty(),
        "trapezoid and custom pads are user symbols"
    );

    // The copper, read back, is the exact copper.
    let board = Board::new(&pcb);
    let bounds = [-1e6, -1e6, 41e6, 31e6];
    for (name, layer) in [
        ("cu.top", CopperLayer::Top),
        ("cu.bottom", CopperLayer::Bottom),
    ] {
        let features = text(&format!("steps/pcb/layers/{name}/features"));
        let mut ours = Bitmap::new(bounds, PIXEL);
        for shape in odb_read::shapes(&features, &user) {
            ours.paint(&shape, true, V::new(0.0, 0.0));
        }
        let bit = board.layer_bit(layer).unwrap();
        let mut exact = Bitmap::new(bounds, PIXEL);
        let bare_hole = |item: &&ew_pcb::items::CopperItem| match item.item {
            ew_pcb::items::ItemRef::Pad { footprint, index } => pcb
                .footprints
                .get(footprint)
                .and_then(|fp| fp.pads.get(index))
                .is_some_and(|pad| pad.kind == ew_model::pcb::PadKind::NpThroughHole),
            _ => false,
        };
        for item in board
            .copper
            .iter()
            .filter(|c| c.layers & bit != 0)
            .filter(|c| !bare_hole(c))
        {
            exact.paint(&item.shape, true, V::new(0.0, 0.0));
        }
        let differ = ours.difference(&exact);
        let ratio = differ as f64 / exact.count() as f64;
        eprintln!(
            "{name}: {} px, differ {differ} ({:.4} %)",
            exact.count(),
            ratio * 100.0
        );
        if let Ok(dir) = std::env::var("EW_RASTER_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::write(dir.join(format!("{name}-odb.pgm")), ours.pgm()).unwrap();
        }
        assert!(ratio < 0.0005, "{name}: {:.4} % differ", ratio * 100.0);
    }

    // eda/data: every FID points at a feature, every toeprint at its
    // subnet.
    let eda = text("steps/pcb/eda/data");
    let lyr: Vec<&str> = eda
        .lines()
        .find_map(|l| l.strip_prefix("LYR "))
        .unwrap()
        .split(' ')
        .collect();
    let counts: Vec<usize> = lyr
        .iter()
        .map(|l| {
            text(&format!("steps/pcb/layers/{l}/features"))
                .lines()
                .find_map(|x| x.strip_prefix("F "))
                .unwrap()
                .parse()
                .unwrap()
        })
        .collect();
    let mut nets: Vec<(String, Vec<String>)> = Vec::new();
    for line in eda.lines() {
        if let Some(name) = line.strip_prefix("NET ") {
            nets.push((name.to_owned(), Vec::new()));
        } else if line.starts_with("SNT ") {
            nets.last_mut().unwrap().1.push(line.to_owned());
        } else if let Some(fid) = line.strip_prefix("FID ") {
            let f: Vec<&str> = fid.split(' ').collect();
            let (layer, feature): (usize, usize) = (f[1].parse().unwrap(), f[2].parse().unwrap());
            assert!(feature < counts[layer], "FID {fid}");
            assert_eq!(f[0] == "H", lyr[layer].starts_with("drill"), "FID {fid}");
        }
    }
    assert_eq!(nets[0].0, "$NONE$");
    let names: Vec<&str> = nets.iter().map(|n| n.0.as_str()).collect();
    assert!(
        names.contains(&"GND") && names.contains(&"SIG,1"),
        "{names:?}"
    );
    // Through-hole pads own their hole, vias their pads and holes.
    assert!(eda.contains("SNT VIA\nFID C 0"));
    assert!(eda.contains("FID H "));
    assert_eq!(
        eda.matches("PKG ").count() - eda.matches("# PKG ").count(),
        3
    );
    for (side, file) in [("T", "comp_+_top"), ("B", "comp_+_bot")] {
        let components = text(&format!("steps/pcb/layers/{file}/components"));
        for line in components.lines() {
            if let Some(top) = line.strip_prefix("TOP ") {
                let f: Vec<&str> = top.split(' ').collect();
                let (net, subnet): (usize, usize) = (f[5].parse().unwrap(), f[6].parse().unwrap());
                let head = &nets[net].1[subnet];
                assert!(
                    head.starts_with(&format!("SNT TOP {side} "))
                        && head.ends_with(&format!(" {}", f[0])),
                    "{top} → {head}"
                );
            }
        }
    }
    // J1 on the bottom is mirrored; U1 is turned 30° counter-clockwise,
    // which is 330° clockwise.
    let bottom = text("steps/pcb/layers/comp_+_bot/components");
    assert!(bottom.contains(" M J1 "), "{bottom}");
    let top = text("steps/pcb/layers/comp_+_top/components");
    assert!(top.contains(" 330 N U1 "), "{top}");
    // The netlist: pads and the via of SIG,1 and GND.
    let netlist = text("steps/pcb/netlists/cadnet/netlist");
    assert!(netlist.starts_with("H optimize n staggered n\n"));
    assert!(netlist.contains(" GND\n") && netlist.contains(" SIG,1\n"));
    assert!(
        netlist.lines().any(|l| l.ends_with(" B e c v")),
        "{netlist}"
    );
    // The profile is the outline, clockwise.
    let profile = text("steps/pcb/profile");
    assert_eq!(odb_read::surfaces(&profile).len(), 1);
    // A product model packed as .tgz.
    let tgz = ew_output::odb::tgz("test", &files);
    assert_eq!(&tgz[..2], &[0x1f, 0x8b]);
}

/// The manufacturing files of the test board, with or without X2
/// attributes, and optionally its IPC-D-356 netlist, as import sources.
fn manufacturing_files(
    pcb: &Pcb,
    attributes: bool,
    netlist: bool,
) -> Vec<ew_output::gerber_board::Source> {
    use ew_output::gerber_board::{Role, Source, classify};
    let resolve = |s: &str| s.to_owned();
    let art = BoardArt::new(pcb, ArtOptions::default(), &resolve);
    let options = GerberOptions {
        attributes,
        job_file: false,
        ..GerberOptions::default()
    };
    let mut out: Vec<Source> = Vec::new();
    let files = gerbers(&art, &options, &context())
        .into_iter()
        .chain(drill_files(
            pcb,
            DrillOptions::default(),
            "test",
            "test",
            "",
        ));
    for file in files {
        let text = String::from_utf8(file.data).unwrap();
        let role = classify(&file.name, &text);
        out.push(Source {
            name: file.name,
            role,
            text,
        });
    }
    if netlist {
        out.push(Source {
            name: "test.d356".into(),
            role: Role::Netlist,
            text: ew_output::ipc356::netlist(pcb, true, "test"),
        });
    }
    out
}

/// The pads of a board: designator, number, position, net name, copper.
fn pad_nets(pcb: &Pcb) -> Vec<(String, String, V, Option<String>, ew_pcb::geom::Shape)> {
    let names: std::collections::HashMap<_, _> =
        pcb.nets.iter().map(|n| (n.id, n.name.clone())).collect();
    let mut out = Vec::new();
    for fp in &pcb.footprints {
        let xf = ew_pcb::items::footprint_xform(fp);
        for pad in &fp.pads {
            out.push((
                fp.designator.clone(),
                pad.number.clone(),
                xf.apply(V::of(pad.at)),
                pad.net.and_then(|n| names.get(&n).cloned()),
                ew_pcb::items::pad_shape(pad, &xf, 0.0),
            ));
        }
    }
    out
}

/// The copper of a board on a layer, painted with an offset.
fn copper_bitmap(pcb: &Pcb, layer: CopperLayer, bounds: [f64; 4], offset: V) -> Bitmap {
    let board = Board::new(pcb);
    let bit = board.layer_bit(layer).unwrap();
    let mut map = Bitmap::new(bounds, PIXEL);
    for item in board.copper.iter().filter(|c| c.layers & bit != 0) {
        let bare_hole = match item.item {
            ew_pcb::items::ItemRef::Pad { footprint, index } => pcb
                .footprints
                .get(footprint)
                .and_then(|fp| fp.pads.get(index))
                .is_some_and(|pad| pad.kind == ew_model::pcb::PadKind::NpThroughHole),
            _ => false,
        };
        if !bare_hole {
            map.paint(&item.shape, true, offset);
        }
    }
    map
}

#[test]
fn gerber_files_become_the_board_again() {
    use ew_output::gerber_board::{Role, build};
    let pcb = test_board();
    let sources = manufacturing_files(&pcb, true, false);
    let roles: Vec<String> = sources.iter().map(|s| s.role.to_string()).collect();
    for role in [
        "cu.top",
        "cu.bottom",
        "mask.top",
        "mask.bottom",
        "silk.top",
        "outline",
        "drill",
    ] {
        assert!(roles.iter().any(|r| r == role), "{role} in {roles:?}");
    }
    assert!(!sources.iter().any(|s| s.role == Role::Netlist));
    let built = build(&sources, "rebuilt").unwrap();
    let rebuilt = &built.pcb;
    eprintln!("{:#?}", built.summary);
    assert_eq!(built.summary.layers, 2);
    assert_eq!(rebuilt.tracks.len(), pcb.tracks.len());
    assert_eq!(rebuilt.vias.len(), pcb.vias.len());
    // Every part with its pads, and every pad in the net it had.
    let mut designators: Vec<&str> = rebuilt
        .footprints
        .iter()
        .map(|f| f.designator.as_str())
        .collect();
    designators.sort_unstable();
    assert_eq!(designators, ["H1", "J1", "U1"]);
    let shift = V::new(built.summary.shift[0] as f64, built.summary.shift[1] as f64);
    let ours = pad_nets(rebuilt);
    for (designator, number, at, net, _) in pad_nets(&pcb) {
        if designator == "H1" {
            continue;
        }
        let found = ours
            .iter()
            .find(|(d, n, ..)| *d == designator && *n == number)
            .unwrap_or_else(|| panic!("{designator}-{number}"));
        assert!(
            found.4.contains(at.add(shift)),
            "{designator}-{number} at {:?}",
            found.2
        );
        if net.is_some() {
            assert_eq!(found.3, net, "{designator}-{number}");
        }
    }
    // J1 is on the bottom again, its pads mirrored.
    let j1 = rebuilt
        .footprints
        .iter()
        .find(|f| f.designator == "J1")
        .unwrap();
    assert_eq!(j1.side, Side::Bottom);
    // The copper is the same, pixel by pixel.
    let bounds = [-1e6, -1e6, 41e6, 31e6];
    for layer in [CopperLayer::Top, CopperLayer::Bottom] {
        let before = copper_bitmap(&pcb, layer, bounds, V::new(0.0, 0.0));
        let after = copper_bitmap(rebuilt, layer, bounds, V::new(-shift.x, -shift.y));
        let differ = before.difference(&after);
        let ratio = differ as f64 / before.count() as f64;
        eprintln!(
            "{layer:?}: {} px, differ {differ} ({:.4} %)",
            before.count(),
            ratio * 100.0
        );
        if let Ok(dir) = std::env::var("EW_RASTER_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::write(dir.join(format!("{layer:?}-before.pgm")), before.pgm()).unwrap();
            std::fs::write(dir.join(format!("{layer:?}-after.pgm")), after.pgm()).unwrap();
        }
        assert!(ratio < 0.002, "{layer:?}: {:.4} % differ", ratio * 100.0);
    }
}

#[test]
fn plain_gerbers_get_their_nets_from_the_netlist_or_the_copper() {
    use ew_output::gerber_board::build;
    let pcb = test_board();
    let before = pad_nets(&pcb);
    // Without attributes, with the IPC-D-356 netlist: names and parts.
    let built = build(&manufacturing_files(&pcb, false, true), "rebuilt").unwrap();
    eprintln!("{:#?}", built.summary);
    let shift = V::new(built.summary.shift[0] as f64, built.summary.shift[1] as f64);
    let ours = pad_nets(&built.pcb);
    for (designator, number, at, net, _) in &before {
        if designator == "H1" || net.is_none() {
            continue;
        }
        let found = ours
            .iter()
            .find(|p| p.4.contains(at.add(shift)))
            .unwrap_or_else(|| panic!("{designator}-{number}"));
        assert_eq!((&found.0, &found.1), (designator, number));
        assert_eq!(&found.3, net, "{designator}-{number}");
    }
    // Without both: single pads, nets from the copper.
    let built = build(&manufacturing_files(&pcb, false, false), "rebuilt").unwrap();
    eprintln!("{:#?}", built.summary);
    let ours = pad_nets(&built.pcb);
    let net_at = |at: V| {
        ours.iter()
            .find(|p| p.4.contains(at.add(shift)))
            .map(|p| p.3.clone())
            .unwrap()
    };
    // The copper does not join pads of different nets (the test board
    // is not routed completely, so pads of one net may stay apart).
    let mut joined = 0;
    for (i, a) in before.iter().enumerate() {
        for b in &before[i + 1..] {
            if a.0 == "H1" || b.0 == "H1" || a.3.is_none() || b.3.is_none() {
                continue;
            }
            let (na, nb) = (net_at(a.2), net_at(b.2));
            if na.is_some() && na == nb {
                joined += 1;
                assert_eq!(a.3, b.3, "{}-{} and {}-{}", a.0, a.1, b.0, b.1);
            }
        }
    }
    assert!(joined > 0, "the copper joins some pads");
}

#[test]
fn outlines_without_a_width_are_plotted() {
    let mut pcb = test_board();
    for shape in pcb.shapes.iter_mut().filter(|s| s.layer == Layer::Outline) {
        shape.width = 0;
    }
    let resolve = |s: &str| s.to_owned();
    let art = BoardArt::new(&pcb, ArtOptions::default(), &resolve);
    let lines = art.features(Layer::Outline);
    assert_eq!(lines.len(), 4, "the four sides of the rectangle");
}
