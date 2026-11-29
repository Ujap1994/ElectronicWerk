//! `import.gerberProbe` and `import.gerber`: KiCad's Gerber, drill and
//! IPC-D-356 files of the blinky board, loose and in a ZIP archive, become
//! a new project with an editable board.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    reason = "test helpers may panic and take owned JSON for brevity"
)]

use std::io::Write as _;
use std::path::PathBuf;

use ew_core::Engine;
use serde_json::{Value, json};

fn call(engine: &mut Engine, method: &str, params: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &engine.dispatch(&json!({"method": method, "params": params}).to_string()),
    )
    .unwrap();
    assert!(reply.get("error").is_none(), "{method}: {reply}");
    reply["result"].clone()
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ew-output/tests/fixtures/blinky-kicad")
}

#[test]
fn gerbers_in_a_zip_become_a_project() {
    let dir = tempfile::tempdir().unwrap();
    // The files in a ZIP archive, as board makers get them.
    let zip_path = dir.path().join("blinky-gerbers.zip");
    {
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        for entry in std::fs::read_dir(fixtures()).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            zip.start_file(format!("gerber/{name}"), options).unwrap();
            zip.write_all(&std::fs::read(&path).unwrap()).unwrap();
        }
        zip.finish().unwrap();
    }
    let mut engine = Engine::without_journal();
    let probe = call(
        &mut engine,
        "import.gerberProbe",
        json!({"paths": [zip_path]}),
    );
    assert_eq!(probe["name"], "blinky");
    let files = probe["files"].as_array().unwrap();
    let role = |name: &str| {
        files
            .iter()
            .find(|f| f["name"] == name)
            .map(|f| f["role"].as_str().unwrap().to_owned())
            .unwrap()
    };
    assert_eq!(role("F_Cu.gtl"), "cu.top");
    assert_eq!(role("In2_Cu.g2"), "cu.in2");
    assert_eq!(role("B_Mask.gbs"), "mask.bottom");
    assert_eq!(role("Edge_Cuts.gm1"), "outline");
    assert_eq!(role("blinky.drl"), "drill");
    assert_eq!(role("blinky.d356"), "netlist");
    assert_eq!(role("README.md"), "ignore");
    assert_eq!(files[0]["role"], "cu.top", "copper first");
    assert!(
        probe["roles"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r == "cu.in4")
    );
    // Import everything as probed.
    let choices: Vec<Value> = files
        .iter()
        .map(|f| json!({"id": f["id"], "role": f["role"]}))
        .collect();
    let result = call(
        &mut engine,
        "import.gerber",
        json!({"files": choices, "path": dir.path().join("Blinky"), "name": "Blinky"}),
    );
    let summary = &result["summary"];
    assert_eq!(summary["layers"], 4);
    assert_eq!(summary["parts"], 8);
    assert_eq!(summary["vias"], 2);
    assert_eq!(summary["tracks"], 14);
    assert!(summary["namedNets"].as_u64().unwrap() >= 7);
    let project = &result["project"];
    assert_eq!(project["name"], "Blinky");
    let report = dir.path().join("Blinky").join("gerber-import-report.md");
    let text = std::fs::read_to_string(report).unwrap();
    assert!(text.contains("| F_Cu.gtl | cu.top |"), "{text}");
    assert!(text.contains("shorts in the files"), "{text}");
    // The board is a board of the project and can be checked.
    let board = project["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .clone();
    let drc = call(&mut engine, "pcb.drc", json!({"doc": board}));
    assert!(drc["findings"].as_array().is_some());
}

#[test]
fn a_project_must_be_closed_and_copper_given() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let reply: Value = serde_json::from_str(
        &engine.dispatch(
            &json!({"method": "import.gerber", "params": {
            "files": [{"id": fixtures().join("F_Mask.gts"), "role": "mask.top"}],
            "path": dir.path().join("X"), "name": "X"}})
            .to_string(),
        ),
    )
    .unwrap();
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("no copper")
    );
    let reply: Value = serde_json::from_str(
        &engine.dispatch(
            &json!({"method": "import.gerber", "params": {
            "files": [{"id": fixtures().join("F_Cu.gtl"), "role": "copper"}],
            "path": dir.path().join("X"), "name": "X"}})
            .to_string(),
        ),
    )
    .unwrap();
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap()
            .contains("unknown role")
    );
}
