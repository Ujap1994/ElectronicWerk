//! Output jobs through the engine API: presets, creating a job, running it
//! into the project folder, the BOM preview and the Gerber viewer scene.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "test helpers"
)]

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

fn error(engine: &mut Engine, method: &str, params: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &engine.dispatch(&json!({"method": method, "params": params}).to_string()),
    )
    .unwrap();
    reply["error"].clone()
}

#[test]
fn jobs_run_into_the_project_folder() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let snapshot = call(
        &mut engine,
        "project.create",
        json!({"path": dir.path().join("Demo"), "name": "Demo", "template": "demo"}),
    );
    let job = snapshot["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "outputJob")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let presets = call(&mut engine, "outputs.presets", json!({}));
    let ids: Vec<&str> = presets
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "generic",
            "jlcpcb",
            "pcbway",
            "aisler",
            "eurocircuits",
            "oshpark"
        ]
    );

    // The template's job is the generic preset; run it.
    let report = call(&mut engine, "outputs.run", json!({"job": job}));
    for result in report["results"].as_array().unwrap() {
        assert_eq!(result["status"], "done", "{result}");
    }
    let directory = std::path::PathBuf::from(report["directory"].as_str().unwrap());
    assert!(directory.starts_with(dir.path()));
    let paths: Vec<&str> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap())
        .collect();
    for path in &paths {
        assert!(directory.join(path).is_file(), "{path}");
    }
    assert!(paths.iter().any(|p| p.ends_with("-fabrication.zip")));

    // The Gerber viewer shows the generated files.
    let files = call(&mut engine, "outputs.files", json!({"job": job}));
    let list: Vec<String> = files["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap().to_owned())
        .collect();
    assert!(list.len() >= 10, "{list:?}");
    let scene = call(
        &mut engine,
        "gerber.scene",
        json!({"paths": list, "name": "Demo", "encoding": "none"}),
    );
    assert!(scene["layers"].as_array().unwrap().len() >= 10);
    assert!(
        scene["layers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["key"] == "cu.top")
    );
    assert_eq!(
        scene["problems"].as_array().unwrap().len(),
        0,
        "{}",
        scene["problems"]
    );

    // A second job from a preset, with undo.
    let created = call(
        &mut engine,
        "outputs.create",
        json!({"name": "JLCPCB", "preset": "jlcpcb"}),
    );
    let second = created["id"].as_str().unwrap().to_owned();
    let doc = call(&mut engine, "document.get", json!({"doc": second}));
    assert_eq!(doc["outputs"].as_array().unwrap().len(), 5);
    call(
        &mut engine,
        "outputs.applyPreset",
        json!({"job": second, "preset": "oshpark"}),
    );
    let doc = call(&mut engine, "document.get", json!({"doc": second}));
    assert_eq!(doc["outputs"].as_array().unwrap().len(), 3);
    call(&mut engine, "edit.undo", json!({}));
    let doc = call(&mut engine, "document.get", json!({"doc": second}));
    assert_eq!(doc["outputs"].as_array().unwrap().len(), 5);
    let bad = error(
        &mut engine,
        "outputs.applyPreset",
        json!({"job": second, "preset": "nope"}),
    );
    assert_eq!(bad["code"], "invalidParams");

    // The BOM preview with fields to choose from.
    let bom = call(&mut engine, "outputs.bom", json!({}));
    assert!(bom["rows"].as_array().unwrap().len() > 2);
    assert!(bom["fields"].as_array().unwrap().iter().any(|f| f == "MPN"));
    assert_eq!(bom["headers"][0], "Item");
}

#[test]
fn documentation_runs_in_a_job() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let snapshot = call(
        &mut engine,
        "project.create",
        json!({"path": dir.path().join("Doc"), "name": "Doc", "template": "demo"}),
    );
    let job = snapshot["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "outputJob")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut outputs = call(&mut engine, "document.properties", json!({"doc": job}))["outputs"]
        .as_array()
        .unwrap()
        .clone();
    outputs.push(
        json!({"id": "00000000-0000-4000-8000-0000000000d1", "name": "Sheets", "kind": "svg"}),
    );
    outputs.push(json!({"id": "00000000-0000-4000-8000-0000000000d2", "name": "Docs", "kind": "documentation"}));
    call(
        &mut engine,
        "document.setProperties",
        json!({"doc": job, "props": {"outputs": outputs}}),
    );
    let report = call(
        &mut engine,
        "outputs.run",
        json!({"job": job, "outputs": ["00000000-0000-4000-8000-0000000000d1", "00000000-0000-4000-8000-0000000000d2"]}),
    );
    let directory = std::path::PathBuf::from(report["directory"].as_str().unwrap());
    let files: Vec<String> = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap().to_owned())
        .collect();
    assert!(files.iter().any(|f| {
        std::path::Path::new(f)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
    }));
    let html = files
        .iter()
        .find(|f| f.ends_with("-documentation.html"))
        .unwrap();
    let page = std::fs::read_to_string(directory.join(html)).unwrap();
    assert!(page.contains("<h1>Doc</h1>"));
    assert!(page.contains("Sheet 1: Root"));
}

#[test]
fn interactive_bom_shows_the_parts_on_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let snapshot = call(
        &mut engine,
        "project.create",
        json!({"path": dir.path().join("Ibom"), "name": "Ibom", "template": "demo"}),
    );
    let job = snapshot["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "outputJob")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut outputs = call(&mut engine, "document.properties", json!({"doc": job}))["outputs"]
        .as_array()
        .unwrap()
        .clone();
    outputs.push(json!({
        "id": "00000000-0000-4000-8000-0000000000e1",
        "name": "Interactive BOM",
        "kind": "bom",
        "options": {"format": "interactive"}
    }));
    call(
        &mut engine,
        "document.setProperties",
        json!({"doc": job, "props": {"outputs": outputs}}),
    );
    let report = call(
        &mut engine,
        "outputs.run",
        json!({"job": job, "outputs": ["00000000-0000-4000-8000-0000000000e1"]}),
    );
    let directory = std::path::PathBuf::from(report["directory"].as_str().unwrap());
    let file = report["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap().to_owned())
        .find(|f| f.ends_with("-ibom.html"))
        .unwrap();
    let page = std::fs::read_to_string(directory.join(file)).unwrap();
    // One file without anything from the internet.
    assert!(!page.contains("<script src") && !page.contains("<link "));
    assert!(!page.contains("{{"));
    let start = page
        .find(r#"<script type="application/json" id="data">"#)
        .unwrap();
    let json_start = page[start..].find('>').unwrap() + start + 1;
    let json_end = page[json_start..].find("</script>").unwrap() + json_start;
    let data: Value = serde_json::from_str(&page[json_start..json_end]).unwrap();
    assert_eq!(data["headers"][0], "Item");
    let lines = data["lines"].as_array().unwrap();
    assert!(lines.len() > 2);
    // Every part of a line is drawn on the board with its pads.
    let parts = data["parts"].as_array().unwrap();
    for line in lines {
        for designator in line["designators"].as_array().unwrap() {
            let part = parts
                .iter()
                .find(|p| &p["designator"] == designator)
                .unwrap_or_else(|| panic!("{designator} is not on the board"));
            assert!(part["pads"].as_str().unwrap().starts_with('M'));
            let b: Vec<f64> = part["bbox"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_f64().unwrap())
                .collect();
            assert!(b[0] < b[2] && b[1] < b[3], "{designator}: {b:?}");
        }
    }
    assert!(data["outline"].as_str().unwrap().starts_with('M'));
    assert!(data["top"]["pads"].as_str().unwrap().starts_with('M'));
    let bounds: Vec<f64> = data["bounds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!(bounds[2] - bounds[0] > 10.0 && bounds[3] - bounds[1] > 10.0);
}

#[test]
fn panels_make_the_board_outputs() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let snapshot = call(
        &mut engine,
        "project.create",
        json!({"path": dir.path().join("Panel"), "name": "Panel", "template": "demo"}),
    );
    let job = snapshot["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "outputJob")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let single = call(&mut engine, "outputs.run", json!({"job": job}));
    let single_rows = placement_rows(&single);

    // Two boards side by side, V-score, no rails.
    call(
        &mut engine,
        "document.setProperties",
        json!({"doc": job, "props": {"panel": {
            "columns": 2, "rows": 1, "separation": "vScore", "rails": "none",
            "fiducials": false, "toolingHoles": false,
        }}}),
    );
    let report = call(&mut engine, "outputs.run", json!({"job": job}));
    for result in report["results"].as_array().unwrap() {
        assert_eq!(result["status"], "done", "{result}");
    }
    let files = paths(&report);
    assert!(
        files.iter().any(|f| f.contains("panel-User_1")),
        "V-score lines: {files:?}"
    );
    assert_eq!(placement_rows(&report), single_rows * 2);

    // Preview: size, warnings and a drawing.
    let preview = call(
        &mut engine,
        "outputs.panelPreview",
        json!({"settings": {"columns": 3, "rows": 2, "rails": "topBottom", "railWidth": 2_000_000}}),
    );
    assert_eq!(preview["boards"], 6);
    assert_eq!(preview["size"], json!([244.0, 130.0]));
    let codes: Vec<&str> = preview["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        ["toolingHolesNeedRails", "fiducialsNeedRails"],
        "rails too narrow"
    );
    assert!(preview["problem"].is_null());
    assert!(
        preview["svg"].as_str().unwrap().starts_with("<svg")
            || preview["svg"].as_str().unwrap().starts_with("<?xml")
    );
    let reply = error(
        &mut engine,
        "outputs.panelPreview",
        json!({"settings": {"columns": 0}}),
    );
    assert_eq!(reply["code"], "invalidParams");
}

fn paths(report: &Value) -> Vec<String> {
    report["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["path"].as_str().unwrap().to_owned())
        .collect()
}

/// Rows of the pick-and-place CSV files of a run.
fn placement_rows(report: &Value) -> usize {
    let directory = std::path::PathBuf::from(report["directory"].as_str().unwrap());
    paths(report)
        .iter()
        .filter(|f| f.contains("placement") && f.to_ascii_lowercase().ends_with("csv"))
        .map(|f| {
            std::fs::read_to_string(directory.join(f))
                .unwrap()
                .lines()
                .skip(1)
                .filter(|l| !l.is_empty())
                .count()
        })
        .sum()
}
