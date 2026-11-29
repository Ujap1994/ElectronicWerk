//! Fan-out through the engine API: `pcb.fanout` previews and applies vias
//! with short tracks at the pads of a part, skips connected pads and keeps
//! every clearance.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    reason = "test helpers may panic and take owned JSON for brevity"
)]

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

fn error(engine: &mut Engine, method: &str, params: Value) -> Value {
    let reply: Value = serde_json::from_str(
        &engine.dispatch(&json!({"method": method, "params": params}).to_string()),
    )
    .unwrap();
    reply["error"].clone()
}

#[test]
fn fans_out_the_free_pads_of_a_part() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let result = call(
        &mut engine,
        "import.kicad",
        json!({
            "source": PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ew-eagle/tests/fixtures/blinky/blinky.sch"),
            "path": dir.path().join("blinky"),
        }),
    );
    let board = result["project"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .clone();
    let pcb = call(&mut engine, "document.get", json!({"doc": board}));
    let u1 = pcb["footprints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["designator"] == "U1")
        .unwrap()["id"]
        .clone();
    let vias_before = pcb["vias"].as_array().map_or(0, Vec::len);

    // The preview changes nothing.
    let preview = call(
        &mut engine,
        "pcb.fanout",
        json!({"doc": board, "footprints": [u1]}),
    );
    assert_eq!(preview["parts"][0]["package"], "perimeter", "{preview}");
    let planned = preview["vias"].as_u64().unwrap();
    assert!(planned > 0, "{preview}");
    assert_eq!(
        preview["preview"]["vias"].as_array().unwrap().len() as u64,
        planned
    );
    let again = call(&mut engine, "document.get", json!({"doc": board}));
    assert_eq!(again["vias"].as_array().map_or(0, Vec::len), vias_before);

    let applied = call(
        &mut engine,
        "pcb.fanout",
        json!({"doc": board, "footprints": [u1], "apply": true}),
    );
    assert!(applied["seq"].is_number(), "{applied}");
    assert_eq!(applied["vias"], preview["vias"]);
    let after = call(&mut engine, "document.get", json!({"doc": board}));
    assert_eq!(
        after["vias"].as_array().map_or(0, Vec::len) as u64,
        vias_before as u64 + planned
    );

    // The new copper keeps the rules: no new clearance or short findings.
    let report = call(&mut engine, "pcb.drc", json!({"doc": board}));
    let new_ids: Vec<&Value> = applied["select"].as_array().unwrap().iter().collect();
    let bad: Vec<&Value> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| ["clearance", "short", "hole-to-hole"].contains(&f["code"].as_str().unwrap()))
        .filter(|f| {
            f["targets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| new_ids.contains(&&t["id"]))
        })
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");

    // A second fan-out finds every pad connected.
    let second = call(
        &mut engine,
        "pcb.fanout",
        json!({"doc": board, "footprints": [u1]}),
    );
    assert_eq!(second["vias"], 0, "{second}");
    assert!(second["reasons"]["connected"].as_u64().unwrap() >= planned);

    // Errors: no parts, microvias the rules do not allow, a bad size.
    assert!(
        !error(
            &mut engine,
            "pcb.fanout",
            json!({"doc": board, "footprints": []})
        )
        .is_null()
    );
    assert!(
        !error(
            &mut engine,
            "pcb.fanout",
            json!({"doc": board, "footprints": [u1], "via": "micro"})
        )
        .is_null()
    );
    assert!(
        !error(
            &mut engine,
            "pcb.fanout",
            json!({"doc": board, "footprints": [u1], "diameter": 0})
        )
        .is_null()
    );
}
