//! Times of the 2D editor scene and the live 3D board of a real project
//! (for work on live updates):
//!
//! `EW_BOARD3D_PROJECT=<project folder> cargo test --release -p ew-core
//! --test board3d_profile -- --ignored --nocapture`

#![allow(clippy::unwrap_used, reason = "test helpers may panic")]

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::time::Instant;

use ew_board3d::board::{self, BoardOptions};
use ew_board3d::{place, scene};
use ew_model::document::Document;
use ew_model::pcb::Pcb;
use ew_model::project::Project;

fn say(text: &str) {
    std::io::Write::write_all(&mut std::io::stdout(), format!("{text}\n").as_bytes()).unwrap();
}

fn identity(text: &str) -> String {
    text.to_owned()
}

fn live() -> BoardOptions {
    BoardOptions {
        live: true,
        ..BoardOptions::default()
    }
}

/// The 2D scene of the layout editor, three times (the later ones reuse
/// the triangles of large pours).
fn editor_scene(project: &Project, pcb: &Pcb) {
    for _ in 0..3 {
        let options = ew_scene::Options {
            resolve: &identity,
            labels: ew_scene::TitleLabels::default(),
        };
        let start = Instant::now();
        let scene = ew_scene::build(project, pcb.id, &options).unwrap();
        say(&format!(
            "2D scene: {:?}, {} kB",
            start.elapsed(),
            scene.data.len() / 1000
        ));
    }
}

/// Which tiles of the live board change when a part in the middle turns.
fn turned_part(pcb: &Pcb) {
    let first = board::build(pcb, &identity, &live());
    let (meta, _) = scene::encode(&pcb.name, &first, Vec::new());
    let known: HashMap<String, String> = meta
        .meshes
        .iter()
        .map(|m| (m.key.clone(), m.hash.clone()))
        .collect();
    let mut edited = pcb.clone();
    let id = edited
        .footprints
        .iter()
        .nth(edited.footprints.len() / 2)
        .unwrap()
        .id;
    let fp = edited.footprints.get_mut(id).unwrap();
    fp.rotation = ew_model::units::Angle::from_degrees_f64(fp.rotation.degrees() + 90.0).unwrap();
    let start = Instant::now();
    let after = board::build(&edited, &identity, &live());
    let (meta, data) = scene::encode_known(&pcb.name, &after, Vec::new(), &known);
    let changed: Vec<String> = meta
        .meshes
        .iter()
        .filter(|m| !m.reused)
        .map(|m| format!("{} ({} triangles)", m.key, m.triangles))
        .collect();
    say(&format!(
        "turned part: {:?}, {} kB, changed {changed:?}",
        start.elapsed(),
        data.len() / 1000
    ));
}

/// The 3D board as exported and as the live view gets it.
fn board_3d(pcb: &Pcb) {
    for options in [BoardOptions::default(), live(), live()] {
        let start = Instant::now();
        let built = board::build(pcb, &identity, &options);
        let elapsed = start.elapsed();
        let parts = place::parts(pcb, &built.levels);
        let start = Instant::now();
        let (_, data) = scene::encode(&pcb.name, &built, parts);
        let encoded = start.elapsed();
        let mut sizes: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for layer in &built.layers {
            let key = layer.key();
            let entry = sizes
                .entry(key.split('#').next().unwrap_or("").to_owned())
                .or_default();
            entry.0 += layer.mesh.triangles();
            entry.1 += 1;
        }
        let sizes: Vec<String> = sizes
            .iter()
            .map(|(key, (triangles, tiles))| format!("{key} {triangles} ({tiles})"))
            .collect();
        say(&format!(
            "3D, live {}: build {elapsed:?}, encode {encoded:?}, {} MB; {}",
            options.live,
            data.len() / 1_000_000,
            sizes.join(", ")
        ));
    }
}

#[test]
#[ignore = "needs EW_BOARD3D_PROJECT; run in release mode"]
fn profile_the_editor_and_3d_scenes() {
    let Ok(dir) = std::env::var("EW_BOARD3D_PROJECT") else {
        return;
    };
    let loaded = ew_format::store::load_project(Path::new(&dir)).unwrap();
    let pcb = loaded
        .project
        .documents
        .values()
        .find_map(|d| match d {
            Document::Pcb(pcb) => Some(pcb.clone()),
            _ => None,
        })
        .unwrap();
    editor_scene(&loaded.project, &pcb);
    turned_part(&pcb);
    board_3d(&pcb);
}
