//! The built-in autorouter through the engine API: a whole board routed
//! from scratch keeps every rule, a run in the background reports its
//! progress and is applied as one step, and a board that changed during a
//! run is not overwritten.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    reason = "test helpers may panic and take owned JSON for brevity"
)]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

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

fn open(engine: &mut Engine, dir: &Path, source: &str) -> Value {
    let result = call(
        engine,
        "import.kicad",
        json!({
            "source": PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(source),
            "path": dir.join("board"),
        }),
    );
    result["project"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .clone()
}

fn findings(engine: &mut Engine, board: &Value, codes: &[&str]) -> Vec<String> {
    let report = call(engine, "pcb.drc", json!({"doc": board}));
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| codes.contains(&f["code"].as_str().unwrap()))
        .map(|f| format!("{} {}", f["code"], f["message"]))
        .collect()
}

#[test]
fn routes_a_board_from_scratch() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let board = open(
        &mut engine,
        dir.path(),
        "../ew-eagle/tests/fixtures/blinky/blinky.sch",
    );
    // The fixture breaks some rules already; the run must not add any.
    let codes = ["clearance", "short", "hole-to-hole", "copper-to-edge"];
    let before = findings(&mut engine, &board, &codes).len();
    let started = Instant::now();
    let result = call(
        &mut engine,
        "pcb.autoroute",
        json!({"doc": board, "ripup": true, "wait": true}),
    );
    let seconds = started.elapsed().as_secs_f64();
    assert!(result["seq"].is_number(), "{result}");
    assert_eq!(result["routed"], result["total"], "{result:#}");
    assert!(result["total"].as_u64().unwrap() >= 8, "{result}");
    assert!(seconds < 60.0, "{seconds} s");
    assert_eq!(
        findings(&mut engine, &board, &["unrouted"]),
        Vec::<String>::new()
    );
    let after = findings(&mut engine, &board, &codes);
    assert!(after.len() <= before, "{after:#?}");

    // Every new track bends by 45° at most and runs in one of the eight
    // directions.
    let pcb = call(&mut engine, "document.get", json!({"doc": board}));
    let new: Vec<&Value> = pcb["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| {
            result["select"]
                .as_array()
                .unwrap()
                .iter()
                .any(|id| *id == t["id"])
        })
        .collect();
    assert_ne!(new.len(), 0);
    for t in new {
        let dx = (t["end"][0].as_f64().unwrap() - t["start"][0].as_f64().unwrap()).abs();
        let dy = (t["end"][1].as_f64().unwrap() - t["start"][1].as_f64().unwrap()).abs();
        assert!(dx < 2.0 || dy < 2.0 || (dx - dy).abs() < 2.0, "{t}");
    }

    // One step to undo.
    assert_eq!(engine_undo_label(&mut engine), "auto-route");
}

fn engine_undo_label(engine: &mut Engine) -> String {
    let history = call(engine, "edit.history", json!(null));
    history["state"]["undoLabel"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

fn wait_done(engine: &mut Engine, job: &Value) -> Value {
    let started = Instant::now();
    loop {
        let status = call(engine, "pcb.autorouteStatus", json!({"job": job}));
        if status["state"] == "done" {
            return status;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "{status}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn runs_in_the_background() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let board = open(
        &mut engine,
        dir.path(),
        "../ew-eagle/tests/fixtures/blinky/blinky.sch",
    );
    let started = call(
        &mut engine,
        "pcb.autoroute",
        json!({"doc": board, "ripup": true, "layers": ["cu.top", "cu.bottom"]}),
    );
    let job = started["job"].clone();
    let status = wait_done(&mut engine, &job);
    let result = &status["result"];
    assert_eq!(result["routed"], result["total"], "{status:#}");
    assert!(status["progress"]["total"].as_u64().unwrap() > 0);
    let applied = call(&mut engine, "pcb.autorouteApply", json!({"job": job}));
    assert!(applied["seq"].is_number(), "{applied}");
    // The run is gone once applied.
    assert!(!error(&mut engine, "pcb.autorouteStatus", json!({"job": job})).is_null());

    // A board that changes during the run keeps its change.
    call(&mut engine, "edit.undo", json!({}));
    let second = call(
        &mut engine,
        "pcb.autoroute",
        json!({"doc": board, "ripup": true}),
    )["job"]
        .clone();
    wait_done(&mut engine, &second);
    let pcb = call(&mut engine, "document.get", json!({"doc": board}));
    let net = pcb["nets"][0]["id"].clone();
    call(
        &mut engine,
        "pcb.addTracks",
        json!({
            "doc": board, "net": net, "width": 250_000,
            "segments": [{"layer": "cu.top", "points": [[101_000_000, 81_000_000], [102_000_000, 81_000_000]]}],
        }),
    );
    let conflict = error(&mut engine, "pcb.autorouteApply", json!({"job": second}));
    assert_eq!(conflict["code"], "conflict", "{conflict}");

    // A stopped run keeps what it routed so far; it can be thrown away.
    let third = call(&mut engine, "pcb.autoroute", json!({"doc": board}))["job"].clone();
    call(&mut engine, "pcb.autorouteCancel", json!({"job": third}));
    let stopped = wait_done(&mut engine, &third);
    assert_eq!(stopped["state"], "done");
    call(&mut engine, "pcb.autorouteDiscard", json!({"job": third}));
}
