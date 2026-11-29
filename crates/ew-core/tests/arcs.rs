//! Arc tracks through the engine API: a route with `arcRadius` shows its
//! rounded path, `pcb.addTracks` puts the arcs in, and `pcb.roundCorners`
//! rounds the corners of routed tracks (and turns arcs back into corners)
//! without breaking any clearance.

#![allow(
    clippy::unwrap_used,
    clippy::needless_pass_by_value,
    reason = "test helpers may panic and take owned JSON for brevity"
)]

use std::path::PathBuf;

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

fn fixture(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn open_blinky(engine: &mut Engine, dir: &std::path::Path) -> (Value, Value) {
    let result = call(
        engine,
        "import.kicad",
        json!({
            "source": fixture("../ew-eagle/tests/fixtures/blinky/blinky.sch"),
            "path": dir.join("blinky"),
        }),
    );
    let board = result["project"]["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["kind"] == "pcb")
        .unwrap()["id"]
        .clone();
    let pcb = call(engine, "document.get", json!({"doc": board}));
    (board, pcb)
}

fn net(pcb: &Value, name: &str) -> Value {
    pcb["nets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["name"] == name)
        .unwrap()["id"]
        .clone()
}

/// Clearance and short findings in the free corner of the board.
fn problems(engine: &mut Engine, board: &Value) -> Vec<Value> {
    let report = call(engine, "pcb.drc", json!({"doc": board}));
    report["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["code"] == "clearance" || f["code"] == "short")
        .filter(|f| f["at"][0].as_i64().is_some_and(|x| x > 48 * MM))
        .cloned()
        .collect()
}

fn arcs_of(engine: &mut Engine, board: &Value) -> Vec<Value> {
    let pcb = call(engine, "document.get", json!({"doc": board}));
    pcb["tracks"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t.get("mid").is_some_and(|m| !m.is_null()))
        .cloned()
        .collect()
}

#[test]
fn routes_get_arcs_and_routed_corners_round() {
    let dir = tempfile::tempdir().unwrap();
    let mut engine = Engine::without_journal();
    let (board, pcb) = open_blinky(&mut engine, dir.path());
    let n1 = net(&pcb, "N$1");

    // A route with a 45° bend in the free corner of the board: the drawn
    // path follows an arc (more points than the corner path).
    let route = call(
        &mut engine,
        "pcb.route",
        json!({
            "doc": board, "layer": "cu.top", "net": n1, "width": 250_000,
            "start": [50 * MM, 3 * MM], "target": [60 * MM, 8 * MM],
            "arcRadius": 2 * MM,
        }),
    );
    assert_eq!(route["reached"], true);
    let points = route["points"].as_array().unwrap().len();
    assert_eq!(points, 3, "{route}");
    let drawn = route["drawn"].as_array().unwrap();
    assert!(drawn.len() > points, "{route}");
    assert_eq!(drawn[0], route["points"][0]);
    assert_eq!(drawn.last(), route["points"].as_array().unwrap().last());

    // Two fixed segments that meet at a corner: one path, both corners
    // rounded.
    let added = call(
        &mut engine,
        "pcb.addTracks",
        json!({
            "doc": board, "net": n1, "width": 250_000, "arcRadius": 2 * MM,
            "segments": [
                {"layer": "cu.top", "points": [[50 * MM, 3 * MM], [55 * MM, 3 * MM]]},
                {"layer": "cu.top", "points": [[55 * MM, 3 * MM], [60 * MM, 8 * MM], [60 * MM, 12 * MM]]},
            ],
        }),
    );
    assert!(added["seq"].is_number());
    assert_eq!(arcs_of(&mut engine, &board).len(), 2);
    assert_eq!(problems(&mut engine, &board), Vec::<Value>::new());

    // Turn them back into corners, then round them again from the board.
    let ids: Vec<Value> = added["select"].as_array().unwrap().clone();
    let sharp = call(
        &mut engine,
        "pcb.roundCorners",
        json!({"doc": board, "ids": ids, "sharpen": true, "apply": true}),
    );
    assert_eq!(sharp["sharpened"], 2, "{sharp}");
    assert_eq!(arcs_of(&mut engine, &board).len(), 0);
    let sharp_ids = sharp["select"].clone();

    // The preview changes nothing. Only the tracks named are joined: the
    // two halves of each former arc, each a chain with one corner.
    let preview = call(
        &mut engine,
        "pcb.roundCorners",
        json!({"doc": board, "ids": sharp_ids, "radius": MM}),
    );
    assert_eq!(preview["rounded"], 2, "{preview}");
    assert_eq!(
        preview["tracks"].as_array().unwrap().len(),
        6,
        "{preview:#}"
    );
    assert_eq!(preview["hidden"].as_array().unwrap().len(), 4);
    assert_eq!(arcs_of(&mut engine, &board).len(), 0);

    let round = call(
        &mut engine,
        "pcb.roundCorners",
        json!({"doc": board, "ids": sharp_ids, "radius": MM, "apply": true}),
    );
    assert_eq!(round["rounded"], 2, "{round}");
    assert_eq!(arcs_of(&mut engine, &board).len(), 2);
    assert_eq!(problems(&mut engine, &board), Vec::<Value>::new());

    // With the scope `nets` one track is enough: the whole net is joined
    // into one chain (the arcs stop it, so nothing new to round).
    let one = round["select"][0].clone();
    let nets = call(
        &mut engine,
        "pcb.roundCorners",
        json!({"doc": board, "ids": [one], "scope": "nets", "radius": MM, "sharpen": true}),
    );
    assert_eq!(nets["sharpened"], 2, "{nets}");

    // A radius is needed unless the arcs are sharpened.
    let reply: Value = serde_json::from_str(&engine.dispatch(
        &json!({"method": "pcb.roundCorners", "params": {"doc": board, "ids": []}}).to_string(),
    ))
    .unwrap();
    assert!(reply.get("error").is_some(), "{reply}");
}
