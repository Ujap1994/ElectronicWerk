//! The power distribution analysis through the engine API, on the
//! synthetic power board: the pads of a net with suggestions, the analysis
//! with the saved setting, and pictures of the drop.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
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

fn open_power_board(dir: &std::path::Path) -> (Engine, Value) {
    let project = ew_synth::power::generate(7);
    let created = ew_format::store::create_project(&dir.join("Power"), &project).unwrap();
    let mut engine = Engine::without_journal();
    let snapshot = call(
        &mut engine,
        "project.open",
        json!({"path": created.root.join(&created.manifest_file)}),
    );
    let board = snapshot["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .clone();
    (engine, board)
}

#[test]
fn supply_nets_are_analysed_with_their_saved_setting() {
    let dir = tempfile::tempdir().unwrap();
    let (mut engine, board) = open_power_board(dir.path());

    // The pads of +5V, the connector as source and 5 V from the name.
    let pads = call(
        &mut engine,
        "pcb.powerPads",
        json!({"doc": board, "net": "+5V"}),
    );
    assert_eq!(pads["pads"].as_array().unwrap().len(), 4);
    assert_eq!(pads["suggested"]["source"]["designator"], "J1");
    assert_eq!(pads["suggested"]["voltage"], 5.0);
    assert!(pads["saved"].is_null());

    // The setting is kept with the board (one undo step).
    let setting = json!([{
        "net": "+5V",
        "source": {"designator": "J1", "pad": "1"},
        "voltage": 5.0,
        "loads": [
            {"designator": "U1", "pad": "1", "current": 0.3},
            {"designator": "U2", "pad": "1", "current": 1.5},
            {"designator": "U3", "pad": "1", "current": 0.02}
        ]
    }]);
    call(
        &mut engine,
        "document.setProperties",
        json!({"doc": board, "props": {"power": setting}}),
    );
    let pads = call(
        &mut engine,
        "pcb.powerPads",
        json!({"doc": board, "net": "+5V"}),
    );
    assert_eq!(pads["saved"]["loads"].as_array().unwrap().len(), 3);

    let result = call(
        &mut engine,
        "pcb.powerAnalysis",
        json!({"doc": board, "net": "+5V"}),
    );
    assert_eq!(result["converged"], true);
    let loads = result["loads"].as_array().unwrap();
    assert_eq!(loads.len(), 3);
    // U2 draws the most over the longest thin branch: the largest drop.
    let drop = |i: usize| loads[i]["drop"].as_f64().unwrap();
    assert!(drop(1) > drop(0) && drop(1) > drop(2), "{loads:?}");
    assert!(result["maxDrop"].as_f64().unwrap() > 0.01);
    assert!((result["current"].as_f64().unwrap() - 1.82).abs() < 1e-9);
    // The 0.5 mm branch is too thin for 1.5 A at 10 K.
    assert!(result["overloaded"]["tracks"].as_u64().unwrap() >= 1);
    let worst = &result["tracks"][0];
    assert!(worst["current"].as_f64().unwrap() > worst["limit"].as_f64().unwrap());
    let layers = result["layers"].as_array().unwrap();
    assert_eq!(layers[0]["name"], "Top");
    assert!(layers[0]["svg"].as_str().unwrap().starts_with("<svg"));

    // The ground pour: the source pin and the three ground pins.
    let ground = call(
        &mut engine,
        "pcb.powerAnalysis",
        json!({
            "doc": board,
            "net": "GND",
            "source": {"designator": "J1", "pad": "2"},
            "voltage": 0.0,
            "cell": 250_000,
            "loads": [
                {"designator": "U1", "pad": "4", "current": 0.3},
                {"designator": "U2", "pad": "4", "current": 1.5},
                {"designator": "U3", "pad": "4", "current": 0.02}
            ]
        }),
    );
    assert_eq!(ground["converged"], true);
    for load in ground["loads"].as_array().unwrap() {
        assert!(load["drop"].as_f64().unwrap() > 0.0, "{load}");
    }
    let spot = &ground["spots"][0];
    assert_eq!(spot["layer"], "cu.bottom");
    assert!(spot["density"].as_f64().unwrap() < spot["limit"].as_f64().unwrap());
    assert!(
        ground["layers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["svg"].as_str().unwrap().contains("<path d=\"M"))
    );

    // Unknown nets and pads.
    let unknown = error(
        &mut engine,
        "pcb.powerAnalysis",
        json!({"doc": board, "net": "VDD", "source": {"designator": "J1", "pad": "1"}, "voltage": 3.3}),
    );
    assert_eq!(unknown["code"], "notFound");
    let wrong = error(
        &mut engine,
        "pcb.powerAnalysis",
        json!({"doc": board, "net": "+5V", "source": {"designator": "J9", "pad": "1"}}),
    );
    assert_eq!(wrong["code"], "invalidParams");
}
