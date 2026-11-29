//! A KiCad project whose parts have units on several sheets comes over one
//! to one (`crates/ew-kicad/tests/fixtures/units`, made by
//! `scripts/make-kicad-units-fixture.py`): the nets have KiCad's names, the
//! units are one part, and updating the board from the schematic finds
//! nothing to change.

#![allow(clippy::unwrap_used, reason = "test helpers may panic")]

use std::path::PathBuf;

use ew_model::document::{Document, DocumentKind};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ew-kicad/tests/fixtures/units")
        .join(name)
}

#[test]
fn units_on_two_sheets_are_one_part_with_kicads_net_names() {
    let mut imported = ew_kicad::import_project(&fixture("units.kicad_pro"), None).unwrap();
    ew_core::import::link_footprints(&mut imported.project);
    let project = &imported.project;
    let connectivity = ew_schematic::analyze(project);
    assert!(
        connectivity.problems.is_empty(),
        "{:?}",
        connectivity.problems
    );

    // Every net has the name KiCad gives it, single pins included.
    let text = std::fs::read_to_string(fixture("units.net")).unwrap();
    let (expected, _) = ew_kicad::netlist::parse(&text).unwrap();
    assert_eq!(connectivity.netlist(), expected.nets);

    // J1 is one part with the pins of both units.
    let (parts, problems) = ew_pcb::sync::parts(project, &connectivity);
    assert!(problems.is_empty(), "{problems:?}");
    let j1 = parts.iter().find(|p| p.designator == "J1").unwrap();
    assert_eq!(j1.units.len(), 2);
    assert_eq!(
        j1.pins.keys().map(String::as_str).collect::<Vec<_>>(),
        ["1", "2", "3", "4"]
    );
    assert_eq!(j1.pins["3"].as_deref(), Some("Net-(D2-A)"));
    // Lone pins have no net on the board side.
    assert_eq!(j1.pins["4"], None);

    // The board matches the schematic: no change, and the board check finds
    // no difference (KiCad's `unconnected-(…)` nets are no nets).
    let board = project
        .documents_of(DocumentKind::Pcb)
        .next()
        .map(|entry| entry.id)
        .unwrap();
    let Some(Document::Pcb(pcb)) = project.document(board) else {
        panic!("no board");
    };
    let diff = ew_pcb::sync::diff(project, &connectivity, pcb);
    assert!(diff.changes.is_empty(), "{:#?}", diff.changes);
    assert!(diff.problems.is_empty(), "{:#?}", diff.problems);
}
