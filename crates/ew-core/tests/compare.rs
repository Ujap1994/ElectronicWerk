//! `compare.documents`, `compare.files` and `view.scene` with a version:
//! a board changed after its last save, compared with that save, with
//! another file and with its text (as the app passes Git revisions).

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    reason = "test helpers may panic and take owned JSON for brevity"
)]

use ew_core::Engine;
use serde_json::{Value, json};

const MM: i64 = 1_000_000;

fn call(engine: &mut Engine, method: &str, params: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &engine.dispatch(&json!({"method": method, "params": params}).to_string()),
    )
    .unwrap();
    assert!(reply.get("error").is_none(), "{method}: {reply}");
    reply["result"].clone()
}

fn entries<'a>(result: &'a Value, status: &str) -> Vec<&'a Value> {
    result["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["status"] == status)
        .collect()
}

#[test]
fn a_changed_board_against_its_last_save() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let snapshot = call(
        &mut engine,
        "project.create",
        json!({"path": dir.path().join("Demo"), "name": "Demo", "template": "demo"}),
    );
    let board = snapshot["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // Nothing changed yet.
    let same = call(
        &mut engine,
        "compare.documents",
        json!({"doc": board, "base": {"kind": "saved"}}),
    );
    assert_eq!(same["entries"].as_array().unwrap().len(), 0, "{same}");
    let saved_path = dir.path().join("Demo/pcb");
    let saved_file = std::fs::read_dir(&saved_path)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|e| e == "ewpcb"))
        .unwrap();
    let saved_text = std::fs::read_to_string(&saved_file).unwrap();

    // Move a part, delete a track, add a text.
    let pcb = call(&mut engine, "document.get", json!({"doc": board}));
    let footprint = pcb["footprints"][0].clone();
    let designator = footprint["designator"].as_str().unwrap().to_owned();
    let fp_id = footprint["id"].as_str().unwrap().to_owned();
    call(
        &mut engine,
        "pcb.edit",
        json!({"doc": board, "op": "move", "ids": [fp_id], "offset": [5 * MM, 0]}),
    );
    let track = pcb["tracks"][0]["id"].as_str().unwrap().to_owned();
    call(
        &mut engine,
        "edit.apply",
        json!({"changes": [{"op": "delete", "doc": board, "id": track}]}),
    );
    let text = json!({
        "type": "boardText", "id": "00000000-0000-4000-8000-0000000000aa", "layer": "silk.top", "text": "REV B",
        "at": [10 * MM, 10 * MM], "style": {"size": MM, "thickness": 150_000}
    });
    call(
        &mut engine,
        "edit.apply",
        json!({"changes": [{"op": "insert", "doc": board, "object": text}]}),
    );

    let result = call(
        &mut engine,
        "compare.documents",
        json!({"doc": board, "base": {"kind": "saved"}}),
    );
    assert_eq!(result["base"]["kind"], "saved");
    assert_eq!(result["target"]["kind"], "current");
    let changed = entries(&result, "changed");
    let moved = changed.iter().find(|e| e["id"] == fp_id.as_str()).unwrap();
    assert_eq!(moved["kind"], "footprint");
    assert_eq!(moved["label"], designator.as_str());
    assert!(
        moved["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f == "at")
    );
    // Moved: the area now and before, 5 mm apart.
    let now = moved["bounds"].as_array().unwrap();
    let before = moved["baseBounds"].as_array().unwrap();
    let dx = now[0].as_f64().unwrap() - before[0].as_f64().unwrap();
    assert!((dx - 5e6).abs() < 1_000.0, "{dx}");
    let removed = entries(&result, "removed");
    let gone = removed.iter().find(|e| e["id"] == track.as_str()).unwrap();
    assert_eq!(gone["kind"], "track");
    assert!(gone["baseBounds"].is_array() && gone["bounds"].is_null());
    assert!(
        !gone["label"].as_str().unwrap().is_empty(),
        "a track shows its net"
    );
    let added = entries(&result, "added");
    assert!(
        added
            .iter()
            .any(|e| e["kind"] == "text" && e["label"] == "REV B")
    );
    assert_eq!(result["counts"]["removed"], removed.len());

    // The saved text (a Git revision) as the base gives the same.
    let as_text = call(
        &mut engine,
        "compare.documents",
        json!({"doc": board, "base": {"kind": "text", "text": saved_text, "label": "abc123"}}),
    );
    assert_eq!(as_text["entries"], result["entries"]);
    assert_eq!(as_text["base"]["label"], "abc123");

    // Two versions, neither of them the open one.
    let file = call(
        &mut engine,
        "compare.documents",
        json!({"doc": board, "base": {"kind": "file", "path": saved_file},
               "target": {"kind": "saved"}}),
    );
    assert_eq!(file["entries"].as_array().unwrap().len(), 0);

    // The scene of the saved version still has the deleted track.
    let current = call(
        &mut engine,
        "view.scene",
        json!({"doc": board, "encoding": "none"}),
    );
    let saved = call(
        &mut engine,
        "view.scene",
        json!({"doc": board, "encoding": "none", "source": {"kind": "saved"}}),
    );
    assert!(
        saved["objects"]["count"].as_u64().unwrap()
            > current["objects"]["count"].as_u64().unwrap() - 1,
        "{} / {}",
        saved["objects"]["count"],
        current["objects"]["count"]
    );

    // Two files without a project.
    call(&mut engine, "project.save", Value::Null);
    let old = dir.path().join("old.ewpcb");
    std::fs::write(&old, &saved_text).unwrap();
    let files = call(
        &mut engine,
        "compare.files",
        json!({"base": old, "target": saved_file}),
    );
    assert_eq!(files["entries"], strip_bounds(&result["entries"]));
}

/// Entries without their areas (two files have none).
fn strip_bounds(entries: &Value) -> Value {
    let mut entries = entries.clone();
    for e in entries.as_array_mut().unwrap() {
        let object = e.as_object_mut().unwrap();
        object.remove("bounds");
        object.remove("baseBounds");
    }
    entries
}
