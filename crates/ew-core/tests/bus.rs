//! Bus routing through the engine API: `pcb.routeBus` routes the tracks
//! of several pads together and `pcb.addTracks` with `bus` puts them in as
//! one step that keeps every clearance.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "test helpers may panic and take owned JSON for brevity; board points fit i64"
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

#[test]
fn routes_the_left_pins_of_a_part_as_a_bus() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let result = call(
        &mut engine,
        "import.kicad",
        json!({
            "source": PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ew-kicad/tests/fixtures/blinky/blinky.kicad_pro"),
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
        .unwrap()
        .clone();
    let at = [u1["at"][0].as_f64().unwrap(), u1["at"][1].as_f64().unwrap()];
    // The pads on the left of the SOIC (no rotation): pins 1 to 4.
    let mut members: Vec<Value> = u1["pads"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["at"][0].as_f64().unwrap() < 0.0 && !p["net"].is_null())
        .map(|p| {
            json!({
                "net": p["net"],
                "start": [at[0] + p["at"][0].as_f64().unwrap(), at[1] + p["at"][1].as_f64().unwrap()],
            })
        })
        .collect();
    members.sort_by(|a, b| {
        a["start"][1]
            .as_f64()
            .unwrap()
            .total_cmp(&b["start"][1].as_f64().unwrap())
    });
    assert_eq!(members.len(), 4, "{u1}");

    // Towards the free space on the left.
    let target = [at[0] - 5e6, at[1]];
    let route = call(
        &mut engine,
        "pcb.routeBus",
        json!({
            "doc": board, "layer": "cu.top", "members": members,
            "width": 200_000, "target": target,
        }),
    );
    let tracks = route["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 4);
    assert!(
        tracks.iter().all(|t| t.as_array().unwrap().len() >= 3),
        "{route}"
    );
    // The ends sit side by side at the width plus the clearance.
    let pitch = 200_000.0 + route["spacing"].as_f64().unwrap();
    let mut ends: Vec<[f64; 2]> = tracks
        .iter()
        .map(|t| {
            let last = t.as_array().unwrap().last().unwrap();
            [last[0].as_f64().unwrap(), last[1].as_f64().unwrap()]
        })
        .collect();
    ends.sort_by(|a, b| a[1].total_cmp(&b[1]));
    for pair in ends.windows(2) {
        let d = (pair[1][0] - pair[0][0]).hypot(pair[1][1] - pair[0][1]);
        assert!((d - pitch).abs() < 2_000.0, "{ends:?}");
    }

    // Put it in: one step for all four nets.
    let point = |p: &Value| {
        json!([
            p[0].as_f64().unwrap().round() as i64,
            p[1].as_f64().unwrap().round() as i64
        ])
    };
    let segments = |t: &Value| json!([{"layer": "cu.top", "points": t.as_array().unwrap().iter().map(point).collect::<Vec<_>>()}]);
    let bus: Vec<Value> = (1..4)
        .map(|i| json!({"net": members[i]["net"], "segments": segments(&tracks[i])}))
        .collect();
    let added = call(
        &mut engine,
        "pcb.addTracks",
        json!({
            "doc": board, "net": members[0]["net"], "width": 200_000,
            "segments": segments(&tracks[0]), "bus": bus,
        }),
    );
    assert!(added["seq"].is_number(), "{added}");
    let new_ids: Vec<Value> = added["select"].as_array().unwrap().clone();
    assert!(new_ids.len() >= 8);

    let report = call(&mut engine, "pcb.drc", json!({"doc": board}));
    let bad: Vec<&Value> = report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| ["clearance", "short"].contains(&f["code"].as_str().unwrap()))
        .filter(|f| {
            f["targets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| new_ids.contains(&t["id"]))
        })
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");

    // One step to undo.
    call(&mut engine, "edit.undo", json!({}));
    let again = call(&mut engine, "document.get", json!({"doc": board}));
    assert_eq!(again["tracks"], pcb["tracks"]);
}
