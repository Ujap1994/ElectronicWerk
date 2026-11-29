//! Acceptance against a real KiCad project that stays on the developer's
//! machine and is never committed: the project is imported, and what KiCad
//! checks must come out the same — the ERC, the netlist (names and nodes),
//! the DRC with the schematic parity, an empty update of the board, and the
//! copper, mask, paste, outline and drill files pixel by pixel.
//!
//! Set `EW_ACCEPTANCE` to the `.kicad_pro` file and `EW_KICAD_CLI` to
//! KiCad's command line tool (it writes the references into a temporary
//! folder), then run
//! `cargo test --release -p ew-core --test acceptance -- --ignored --nocapture`.

#![allow(
    clippy::unwrap_used,
    clippy::print_stdout,
    clippy::cast_precision_loss,
    clippy::too_many_lines,
    clippy::needless_pass_by_value,
    reason = "a test that reports what it compares, with owned JSON for brevity"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use ew_core::Engine;
use ew_model::document::Document;
use ew_model::layer::{CopperLayer, Layer, Side};
use ew_model::pcb::Pcb;
use ew_output::art::{ArtOptions, BoardArt};
use ew_output::drill::{DrillOptions, drill_files};
use ew_output::gerber::{Context, GerberOptions, gerbers};
use ew_output::raster::Bitmap;
use ew_output::read::{self, Image};
use ew_pcb::geom::V;
use serde_json::{Value, json};

/// 25 µm pixels.
const PIXEL: f64 = 25_000.0;

fn call(engine: &mut Engine, method: &str, params: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &engine.dispatch(&json!({"method": method, "params": params}).to_string()),
    )
    .unwrap();
    assert!(reply.get("error").is_none(), "{method}: {reply}");
    reply["result"].clone()
}

fn kicad(cli: &str, args: &[&str]) {
    let output = Command::new(cli).args(args).output().unwrap();
    // kicad-cli exits with 5 when the checks find something; the report
    // is written anyway.
    assert!(
        output.status.success() || output.status.code() == Some(5),
        "kicad-cli {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The X2 file function of a Gerber file (`Copper,L1,Top`), or `Drill`.
fn function(text: &str) -> String {
    text.lines()
        .find_map(|line| {
            line.strip_prefix("%TF.FileFunction,")
                .and_then(|rest| rest.strip_suffix("*%"))
        })
        .map_or_else(|| "Drill".to_owned(), str::to_owned)
}

/// Pixels that differ, relative to the pixels of the reference.
fn compare(ours: &Image, theirs: &Image, offset: V) -> (usize, usize, f64) {
    let b = ours.bounds().or_else(|| theirs.bounds()).unwrap();
    let k = theirs.bounds().unwrap_or(b);
    let bounds = [
        b[0].min(k[0] + offset.x) - 1e6,
        b[1].min(k[1] + offset.y) - 1e6,
        b[2].max(k[2] + offset.x) + 1e6,
        b[3].max(k[3] + offset.y) + 1e6,
    ];
    let mine = Bitmap::of(ours, bounds, PIXEL, V::new(0.0, 0.0));
    let reference = Bitmap::of(theirs, bounds, PIXEL, offset);
    let differ = mine.difference(&reference);
    (
        mine.count(),
        reference.count(),
        differ as f64 / reference.count().max(1) as f64,
    )
}

fn board_of(project: &ew_model::project::Project) -> Pcb {
    project
        .documents
        .values()
        .find_map(|d| match d {
            Document::Pcb(pcb) => Some(pcb.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
#[ignore = "needs a private KiCad project (EW_ACCEPTANCE) and kicad-cli (EW_KICAD_CLI)"]
fn a_real_kicad_project_comes_over_one_to_one() {
    let (Ok(source), Ok(cli)) = (
        std::env::var("EW_ACCEPTANCE"),
        std::env::var("EW_KICAD_CLI"),
    ) else {
        println!("EW_ACCEPTANCE or EW_KICAD_CLI is not set; skipped");
        return;
    };
    let source = PathBuf::from(source);
    let stem = source.file_stem().unwrap().to_string_lossy().into_owned();
    let folder = source.parent().unwrap();
    let schematic = folder.join(format!("{stem}.kicad_sch"));
    let board_file = folder.join(format!("{stem}.kicad_pcb"));
    let tmp = tempfile::tempdir().unwrap();
    let refs = tmp.path().join("kicad");
    std::fs::create_dir_all(refs.join("gerber")).unwrap();
    let path = |p: &Path| p.to_string_lossy().into_owned();

    // KiCad's own results.
    let started = Instant::now();
    kicad(
        &cli,
        &[
            "sch",
            "erc",
            "--format",
            "json",
            "-o",
            &path(&refs.join("erc.json")),
            &path(&schematic),
        ],
    );
    kicad(
        &cli,
        &[
            "pcb",
            "drc",
            "--schematic-parity",
            "--format",
            "json",
            "-o",
            &path(&refs.join("drc.json")),
            &path(&board_file),
        ],
    );
    kicad(
        &cli,
        &[
            "sch",
            "export",
            "netlist",
            "--format",
            "kicadsexpr",
            "-o",
            &path(&refs.join("netlist.net")),
            &path(&schematic),
        ],
    );
    println!("KiCad references: {:?}", started.elapsed());

    // The import through the engine, as the app does it.
    let started = Instant::now();
    let mut engine = Engine::without_journal();
    let imported = call(
        &mut engine,
        "import.kicad",
        json!({"source": source, "path": tmp.path().join("project")}),
    );
    println!("import: {:?}", started.elapsed());
    let findings = imported["report"]["findings"].as_array().unwrap();
    for finding in findings {
        println!(
            "  {} {} {}",
            finding["severity"].as_str().unwrap_or_default(),
            finding["code"].as_str().unwrap_or_default(),
            finding["message"].as_str().unwrap_or_default()
        );
    }
    assert!(
        !findings.iter().any(|f| f["severity"] == "error"),
        "import errors"
    );
    let board = imported["project"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .clone();

    // 1. ERC.
    let erc = read_json(&refs.join("erc.json"));
    let kicad_erc = erc["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["violations"].as_array().unwrap().iter())
        .filter(|v| v["severity"] == "error")
        .count();
    let ours = call(&mut engine, "schematic.erc", json!({}));
    println!(
        "ERC: KiCad {kicad_erc} errors; ElectronicWerk {} errors, {} warnings",
        ours["errors"], ours["warnings"]
    );
    if kicad_erc == 0 {
        assert_eq!(ours["errors"], 0, "{:#}", ours["issues"]);
    }

    // 2. Netlist: the same nets with the same names and the same pins.
    let text = std::fs::read_to_string(refs.join("netlist.net")).unwrap();
    let (expected, _) = ew_kicad::netlist::parse(&text).unwrap();
    let project = ew_kicad::import_project(&source, None).unwrap().project;
    let connectivity = ew_schematic::analyze(&project);
    let actual = connectivity.netlist();
    let differ: Vec<&String> = expected
        .nets
        .keys()
        .chain(actual.keys())
        .filter(|name| expected.nets.get(*name) != actual.get(*name))
        .collect();
    println!(
        "netlist: KiCad {} nets, ElectronicWerk {} nets, {} differ",
        expected.nets.len(),
        actual.len(),
        differ.len()
    );
    for name in differ.iter().take(10) {
        println!(
            "  {name}: KiCad {:?}, ours {:?}",
            expected.nets.get(*name),
            actual.get(*name)
        );
    }
    assert_eq!(differ.len(), 0, "the netlists differ");

    // 3. DRC with the schematic parity.
    let drc = read_json(&refs.join("drc.json"));
    let errors = |list: &Value| {
        list.as_array()
            .map_or(0, |l| l.iter().filter(|v| v["severity"] == "error").count())
    };
    let (kicad_errors, kicad_unconnected, kicad_parity) = (
        errors(&drc["violations"]),
        drc["unconnected_items"].as_array().map_or(0, Vec::len),
        drc["schematic_parity"].as_array().map_or(0, Vec::len),
    );
    let started = Instant::now();
    let ours = call(&mut engine, "pcb.drc", json!({"doc": board}));
    println!(
        "DRC: KiCad {kicad_errors} errors, {kicad_unconnected} unconnected, {kicad_parity} parity; \
         ElectronicWerk {} errors, {} warnings, {} unrouted ({:?})",
        ours["counts"]["errors"],
        ours["counts"]["warnings"],
        ours["counts"]["unrouted"],
        started.elapsed()
    );
    let mut codes: BTreeMap<String, usize> = BTreeMap::new();
    for finding in ours["findings"].as_array().unwrap() {
        *codes
            .entry(format!(
                "{} {}",
                finding["severity"].as_str().unwrap_or_default(),
                finding["code"].as_str().unwrap_or_default()
            ))
            .or_default() += 1;
    }
    println!("  {codes:?}");
    if kicad_errors + kicad_parity == 0 {
        assert_eq!(ours["counts"]["errors"], 0);
    }
    if kicad_unconnected == 0 {
        assert_eq!(ours["counts"]["unrouted"], 0);
    }

    // 4. Updating the board from the schematic changes nothing.
    let preview = call(&mut engine, "pcb.syncPreview", json!({"doc": board}));
    let changes = preview["changes"].as_array().unwrap();
    println!("update board: {} changes", changes.len());
    assert!(changes.is_empty(), "{:#}", preview["changes"]);

    // 5. Manufacturing files: copper, mask, paste, outline and drill.
    let pcb = board_of(&project);
    let mut layers: Vec<Layer> = pcb.stackup.copper_layers().map(Layer::Copper).collect();
    layers.extend([
        Layer::SolderMask(Side::Top),
        Layer::SolderMask(Side::Bottom),
        Layer::Paste(Side::Top),
        Layer::Paste(Side::Bottom),
        Layer::Outline,
    ]);
    let names: Vec<String> = pcb
        .stackup
        .copper_layers()
        .map(|layer| match layer {
            CopperLayer::Top => "F.Cu".to_owned(),
            CopperLayer::Bottom => "B.Cu".to_owned(),
            CopperLayer::Inner(n) => format!("In{n}.Cu"),
        })
        .chain(
            ["F.Mask", "B.Mask", "F.Paste", "B.Paste", "Edge.Cuts"]
                .iter()
                .map(|s| (*s).to_owned()),
        )
        .collect();
    let gerber_dir = refs.join("gerber");
    kicad(
        &cli,
        &[
            "pcb",
            "export",
            "gerbers",
            "--layers",
            &names.join(","),
            "-o",
            &format!("{}/", path(&gerber_dir)),
            &path(&board_file),
        ],
    );
    kicad(
        &cli,
        &[
            "pcb",
            "export",
            "drill",
            "-o",
            &format!("{}/", path(&gerber_dir)),
            &path(&board_file),
        ],
    );
    let mut theirs: BTreeMap<String, Image> = BTreeMap::new();
    for entry in std::fs::read_dir(&gerber_dir).unwrap() {
        let file = entry.unwrap().path();
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        if file.extension().is_some_and(|e| e == "gbrjob") {
            continue;
        }
        if let Some(image) = read::read(&text) {
            theirs.insert(function(&text), image);
        }
    }
    let resolve = |s: &str| s.to_owned();
    // KiCad puts paste on the pads of parts that are not populated; we
    // leave it out unless asked (no solder where nothing is placed).
    let art = BoardArt::new(
        &pcb,
        ArtOptions {
            paste_dnp: true,
            ..ArtOptions::default()
        },
        &resolve,
    );
    let options = GerberOptions {
        layers,
        ..GerberOptions::default()
    };
    let context = Context {
        version: "test".into(),
        created: String::new(),
        project: stem.clone(),
        guid: "00000000-0000-0000-0000-000000000000".into(),
        revision: String::new(),
        stem: stem.clone(),
    };
    let mut ours: BTreeMap<String, Image> = BTreeMap::new();
    for file in gerbers(&art, &options, &context) {
        if file.name.ends_with(".gbrjob") {
            continue;
        }
        let text = String::from_utf8(file.data).unwrap();
        ours.insert(function(&text), read::read(&text).unwrap());
    }
    for file in drill_files(&pcb, DrillOptions { merge: true }, &stem, "test", "") {
        let text = String::from_utf8(file.data).unwrap();
        ours.insert("Drill".to_owned(), read::read(&text).unwrap());
    }
    let outline = "Profile,NP";
    let offset = {
        let (a, b) = (
            ours[outline].bounds().unwrap(),
            theirs[outline].bounds().unwrap(),
        );
        V::new(a[0] - b[0], a[1] - b[1])
    };
    let mut worst = 0.0_f64;
    for (function, reference) in &theirs {
        let Some(mine) = ours.get(function) else {
            println!("  {function}: no file of ours");
            worst = 1.0;
            continue;
        };
        let (a, b, ratio) = compare(mine, reference, offset);
        println!(
            "  {function}: ours {a} px, KiCad {b} px, {:.3} % differ",
            ratio * 100.0
        );
        let limit = if function == outline { 0.02 } else { 0.01 };
        if ratio > limit {
            worst = worst.max(ratio);
        }
    }
    assert!(worst == 0.0, "a layer differs by {:.3} %", worst * 100.0);
}
