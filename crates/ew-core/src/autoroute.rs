//! The built-in autorouter in the engine (`pcb.autoroute*`).
//!
//! A run works on a copy of the board in a background thread, so the
//! engine keeps answering: `pcb.autoroute` starts it, `pcb.autorouteStatus`
//! tells how far it is, `pcb.autorouteCancel` stops it (what is routed so
//! far stays available), and `pcb.autorouteApply` puts the result into the
//! board as one undo step — if the board has not changed meanwhile. With
//! `wait` the run happens in the call itself and is applied at once (for
//! scripts and the command line).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use ew_model::id::Id;
use ew_model::layer::CopperLayer;
use ew_model::object::Object;
use ew_model::pcb::Pcb;
use ew_model::project::Project;
use ew_pcb::autoroute::{self, Options, Outcome, Progress};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::change::Request;
use crate::error::EngineError;
use crate::pcb::{Outcome as PcbOutcome, board, rules};

/// History label of an applied run.
pub const LABEL: &str = "auto-route";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StartParams {
    doc: Id,
    /// Net names (or ids) to route (default: every net).
    #[serde(default)]
    nets: Option<Vec<String>>,
    #[serde(default)]
    layers: Option<Vec<CopperLayer>>,
    #[serde(default = "yes")]
    vias: bool,
    #[serde(default)]
    corners: ew_pcb::route::Corners,
    #[serde(default)]
    passes: Option<usize>,
    #[serde(default)]
    ripup: bool,
    /// Track width for every net (nm).
    #[serde(default)]
    width: Option<f64>,
    /// Run in the call and apply the result at once.
    #[serde(default)]
    wait: bool,
}

const fn yes() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct JobParams {
    job: Id,
}

/// A run in the background.
#[derive(Debug)]
struct Job {
    id: Id,
    doc: Id,
    /// The board when the run started (applying needs the same board).
    original: Pcb,
    started: Instant,
    progress: Arc<Mutex<Progress>>,
    cancel: Arc<AtomicBool>,
    handle: Option<JoinHandle<Outcome>>,
    result: Option<Outcome>,
    seconds: f64,
}

/// The run of the engine (one at a time).
#[derive(Debug, Default)]
pub struct Jobs {
    job: Option<Job>,
}

impl Jobs {
    fn job(&mut self, id: Id) -> Result<&mut Job, EngineError> {
        self.job
            .as_mut()
            .filter(|job| job.id == id)
            .ok_or_else(|| EngineError::not_found(format!("no autorouter run {id}")))
    }
}

impl Job {
    /// Takes the result of a finished thread.
    fn poll(&mut self) {
        if self.result.is_none()
            && self.handle.as_ref().is_some_and(JoinHandle::is_finished)
            && let Some(handle) = self.handle.take()
        {
            self.seconds = self.started.elapsed().as_secs_f64();
            self.result = Some(handle.join().unwrap_or_default());
        }
    }
}

/// The options of a start request, with the net names resolved.
fn options(pcb: &Pcb, params: &StartParams) -> Result<Options, EngineError> {
    let nets = match &params.nets {
        None => None,
        Some(names) => {
            let mut ids = Vec::new();
            for name in names {
                // `LED_A` also finds the local net `/LED_A`.
                let suffix = format!("/{name}");
                let mut matches = pcb.nets.iter().filter(|net| net.name.ends_with(&suffix));
                let net = pcb
                    .nets
                    .iter()
                    .find(|net| &net.name == name || net.id.to_string() == *name)
                    .or_else(|| match (matches.next(), matches.next()) {
                        (Some(net), None) => Some(net),
                        _ => None,
                    })
                    .ok_or_else(|| EngineError::not_found(format!("no net {name} on the board")))?;
                ids.push(net.id);
            }
            Some(ids)
        }
    };
    if let Some(layers) = &params.layers {
        for layer in layers {
            if !pcb
                .stackup
                .has_layer(ew_model::layer::Layer::Copper(*layer))
            {
                return Err(EngineError::invalid_params(format!(
                    "the board has no layer {layer}"
                )));
            }
        }
        if layers.is_empty() {
            return Err(EngineError::invalid_params("choose at least one layer"));
        }
    }
    if params.width.is_some_and(|w| !(w > 0.0 && w < 20e6)) {
        return Err(EngineError::invalid_params(
            "the width must be between 0 and 20 mm",
        ));
    }
    let defaults = Options::default();
    Ok(Options {
        nets,
        layers: params.layers.clone(),
        vias: params.vias,
        corners: params.corners,
        passes: params.passes.unwrap_or(defaults.passes).min(50),
        ripup: params.ripup,
        grid: None,
        width: params.width,
    })
}

/// The summary of a result.
fn summary(outcome: &Outcome, seconds: f64) -> Value {
    json!({
        "routed": outcome.routed,
        "total": outcome.total,
        "failed": outcome.failed,
        "nets": outcome.per_net,
        "tracks": outcome.tracks.len(),
        "vias": outcome.vias.len(),
        "removed": outcome.removed.len(),
        "passes": outcome.passes,
        "cancelled": outcome.cancelled,
        "grid": outcome.grid,
        "seconds": seconds,
    })
}

/// The requests that put a result into the board, with the zones filled
/// again around the new copper.
pub(crate) fn requests(
    doc: Id,
    pcb: &Pcb,
    rules: Option<&ew_model::rules::Rules>,
    outcome: Outcome,
) -> (Vec<Request>, Vec<Id>) {
    let mut after = pcb.clone();
    let mut requests: Vec<Request> = Vec::new();
    for &id in &outcome.removed {
        after.tracks.remove(id);
        after.vias.remove(id);
        requests.push(Request::Delete { doc, id });
    }
    let mut select = Vec::new();
    for track in outcome.tracks {
        select.push(track.id);
        after.tracks.insert(track.clone());
        requests.push(Request::Insert {
            doc,
            object: Object::Track(track),
        });
    }
    for via in outcome.vias {
        select.push(via.id);
        after.vias.insert(via.clone());
        requests.push(Request::Insert {
            doc,
            object: Object::Via(via),
        });
    }
    if !after.zones.is_empty() {
        requests.extend(crate::pcb::refill(doc, &after, rules));
    }
    (requests, select)
}

/// The `pcb.autoroute*` methods.
///
/// # Errors
///
/// Unknown boards, nets or runs, a run while another one is going, a board
/// that changed during the run.
#[allow(clippy::too_many_lines, reason = "one match over the methods")]
pub fn call(
    project: &Project,
    method: &str,
    params: &Value,
    jobs: &mut Jobs,
) -> Result<PcbOutcome, EngineError> {
    let parse = |value: &Value| -> Result<JobParams, EngineError> {
        serde_json::from_value(value.clone())
            .map_err(|error| EngineError::invalid_params(error.to_string()))
    };
    match method {
        "pcb.autoroute" => {
            let params: StartParams = serde_json::from_value(params.clone())
                .map_err(|error| EngineError::invalid_params(error.to_string()))?;
            let pcb = board(project, params.doc)?;
            let options = options(pcb, &params)?;
            let saved = rules(project).map(|(_, r)| r.clone());
            if params.wait {
                let started = Instant::now();
                let outcome =
                    autoroute::autoroute(pcb, saved.as_ref(), &options, &|_: Progress| true);
                let mut reply = summary(&outcome, started.elapsed().as_secs_f64());
                if outcome.tracks.is_empty()
                    && outcome.vias.is_empty()
                    && outcome.removed.is_empty()
                {
                    return Ok(PcbOutcome::Read(reply));
                }
                let (requests, select) = requests(params.doc, pcb, saved.as_ref(), outcome);
                if let Some(map) = reply.as_object_mut() {
                    map.insert("select".into(), json!(select));
                }
                return Ok(PcbOutcome::Commit {
                    label: LABEL,
                    requests,
                    reply,
                });
            }
            if let Some(job) = jobs.job.as_mut() {
                job.poll();
                if job.result.is_none() {
                    return Err(EngineError::conflict(
                        "the autorouter is already running: wait for it or stop it",
                    ));
                }
            }
            let progress = Arc::new(Mutex::new(Progress::default()));
            let cancel = Arc::new(AtomicBool::new(false));
            let copy = pcb.clone();
            let (thread_progress, thread_cancel) = (Arc::clone(&progress), Arc::clone(&cancel));
            let handle = std::thread::Builder::new()
                .name("autoroute".into())
                .spawn(move || {
                    let observer = |p: Progress| {
                        *thread_progress
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner) = p;
                        !thread_cancel.load(Ordering::Relaxed)
                    };
                    autoroute::autoroute(&copy, saved.as_ref(), &options, &observer)
                })
                .map_err(EngineError::internal)?;
            let id = Id::random();
            jobs.job = Some(Job {
                id,
                doc: params.doc,
                original: pcb.clone(),
                started: Instant::now(),
                progress,
                cancel,
                handle: Some(handle),
                result: None,
                seconds: 0.0,
            });
            Ok(PcbOutcome::Read(json!({ "job": id })))
        }
        "pcb.autorouteStatus" => {
            let params = parse(params)?;
            let job = jobs.job(params.job)?;
            job.poll();
            let progress = *job.progress.lock().unwrap_or_else(PoisonError::into_inner);
            let reply = match &job.result {
                None => json!({
                    "state": "running",
                    "progress": progress,
                    "seconds": job.started.elapsed().as_secs_f64(),
                }),
                Some(outcome) => json!({
                    "state": "done",
                    "progress": progress,
                    "seconds": job.seconds,
                    "result": summary(outcome, job.seconds),
                }),
            };
            Ok(PcbOutcome::Read(reply))
        }
        "pcb.autorouteCancel" => {
            let params = parse(params)?;
            let job = jobs.job(params.job)?;
            job.cancel.store(true, Ordering::Relaxed);
            Ok(PcbOutcome::Read(json!({ "cancelled": true })))
        }
        "pcb.autorouteDiscard" => {
            let params = parse(params)?;
            let job = jobs.job(params.job)?;
            job.cancel.store(true, Ordering::Relaxed);
            jobs.job = None;
            Ok(PcbOutcome::Read(json!({ "discarded": true })))
        }
        "pcb.autorouteApply" => {
            let params = parse(params)?;
            let job = jobs.job(params.job)?;
            job.poll();
            if job.result.is_none() {
                return Err(EngineError::invalid_params(
                    "the autorouter is still running",
                ));
            }
            let doc = job.doc;
            let current = board(project, doc)?;
            if *current != job.original {
                jobs.job = None;
                return Err(EngineError::conflict(
                    "the board changed while the autorouter ran: route it again",
                ));
            }
            let seconds = job.seconds;
            let outcome = job.result.take().unwrap_or_default();
            jobs.job = None;
            let mut reply = summary(&outcome, seconds);
            if outcome.tracks.is_empty() && outcome.vias.is_empty() && outcome.removed.is_empty() {
                return Ok(PcbOutcome::Read(reply));
            }
            let (requests, select) =
                requests(doc, current, rules(project).map(|(_, r)| r), outcome);
            if let Some(map) = reply.as_object_mut() {
                map.insert("select".into(), json!(select));
            }
            Ok(PcbOutcome::Commit {
                label: LABEL,
                requests,
                reply,
            })
        }
        _ => Err(EngineError::new(
            crate::error::ErrorCode::MethodNotFound,
            format!("unknown method {method}"),
        )),
    }
}
