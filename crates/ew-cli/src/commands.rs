//! Implementation of the `ewerk` commands.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use ew_core::Engine;
use ew_core::info::EngineInfo;
use ew_synth::DesignSize;
use serde_json::{Value, json};

use crate::{Command, Export3dArgs, ImportCommand, NewArgs, OutputsCommand, ProjectCommand};

/// A command failure with a message for standard error.
#[derive(Debug)]
pub struct Failure(pub(crate) String);

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<serde_json::Error> for Failure {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}

pub(crate) type Outcome = Result<ExitCode, Failure>;

/// Calls one engine method and turns an error reply into a failure.
pub(crate) fn call(engine: &mut Engine, method: &str, params: Value) -> Result<Value, Failure> {
    let mut request = serde_json::Map::new();
    request.insert("method".to_owned(), Value::String(method.to_owned()));
    request.insert("params".to_owned(), params);
    let request = Value::Object(request).to_string();
    let reply: Value = serde_json::from_str(&engine.dispatch(&request))?;
    match reply.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err(Failure(
            reply["error"]["message"]
                .as_str()
                .unwrap_or("unknown engine error")
                .to_owned(),
        )),
    }
}

pub(crate) fn print_json(out: &mut impl Write, value: &Value) -> io::Result<()> {
    writeln!(
        out,
        "{}",
        serde_json::to_string_pretty(value).unwrap_or_default()
    )
}

#[allow(
    clippy::cast_precision_loss,
    reason = "lengths are displayed with three decimals"
)]
fn format_mm(nm: &Value) -> String {
    nm.as_i64().map_or_else(
        || "?".to_owned(),
        |value| format!("{:.3} mm", value as f64 / 1e6),
    )
}

pub fn run(command: Command, out: &mut impl Write) -> Outcome {
    match command {
        Command::Info { json } => info(json, out),
        Command::Call { method, params } => call_once(&method, &params, out),
        Command::Methods { json } => {
            if json {
                print_json(out, &ew_core::docs::methods())?;
            } else {
                for method in ew_core::rpc::METHODS {
                    writeln!(out, "{method}")?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Mcp(args) => {
            let stdin = io::stdin().lock();
            crate::mcp::serve(stdin, out, &args)
        }
        Command::Script(args) => crate::script::run(&args, out),
        Command::Schematic(command) => crate::design::schematic(command, out),
        Command::Assembly {
            path,
            order,
            first_side,
            board,
            json,
        } => assembly(&path, &order, &first_side, board, json, out),
        Command::Board(command) => crate::design::board(command, out),
        Command::Rpc { events, no_journal } => {
            let stdin = io::stdin().lock();
            rpc(stdin, out, events, !no_journal)
        }
        Command::Project(command) => project(command, out),
        Command::Import(command) => import(command, out),
        Command::Library(command) => crate::library::run(command, out),
        Command::Part(command) => crate::part::run(command, out),
        Command::Mechanical(command) => crate::mechanical::run(command, out),
        Command::System(command) => crate::system::run(command, out),
        Command::Outputs(command) => outputs(command, out),
        Command::Export3d(args) => export_3d(&args, out),
        Command::Diff { base, target, json } => diff(&base, &target, json, out),
        Command::Synth {
            size,
            dir,
            seed,
            json,
        } => synth(&size, &dir, seed, json, out),
        Command::Bench { size, json } => bench(&size, json, out),
    }
}

/// `ewerk diff`: two document files compared object by object.
fn diff(base: &Path, target: &Path, json: bool, out: &mut impl Write) -> Outcome {
    let mut engine = Engine::without_journal();
    // A file given by the shell as `<(…)` is a pipe: read it here.
    let read = |path: &Path| -> Result<PathBuf, Failure> {
        let has_kind = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.starts_with("ew"));
        if has_kind {
            return Ok(path.to_path_buf());
        }
        Err(Failure(format!(
            "{} is not an ElectronicWerk document (.ewsch, .ewpcb, .ewlib, .ewrules, .ewout, .ewsys)",
            path.display()
        )))
    };
    // The kind comes from whichever file has an extension; a pipe takes it
    // from the other one.
    let (base_path, target_path) = match (read(base), read(target)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(_), Ok(b)) => (copy_with_extension(base, &b)?, b),
        (Ok(a), Err(_)) => {
            let b = copy_with_extension(target, &a)?;
            (a, b)
        }
        (Err(error), Err(_)) => return Err(error),
    };
    let result = call(
        &mut engine,
        "compare.files",
        json!({"base": base_path, "target": target_path}),
    )?;
    let entries = result["entries"].as_array().cloned().unwrap_or_default();
    let properties = result["properties"].as_array().cloned().unwrap_or_default();
    if json {
        print_json(out, &result)?;
    } else if entries.is_empty() && properties.is_empty() {
        writeln!(out, "No differences.")?;
    } else {
        for e in &entries {
            let sign = match e["status"].as_str() {
                Some("added") => '+',
                Some("removed") => '-',
                _ => '~',
            };
            let fields: Vec<&str> = e["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            let label = e["label"].as_str().unwrap_or("");
            write!(
                out,
                "{sign} {} {}",
                e["kind"].as_str().unwrap_or(""),
                if label.is_empty() {
                    e["id"].as_str().unwrap_or("")
                } else {
                    label
                }
            )?;
            if fields.is_empty() {
                writeln!(out)?;
            } else {
                writeln!(out, " ({})", fields.join(", "))?;
            }
        }
        for p in &properties {
            writeln!(out, "~ document {}", p.as_str().unwrap_or(""))?;
        }
        let counts = &result["counts"];
        writeln!(
            out,
            "{} added, {} removed, {} changed",
            counts["added"], counts["removed"], counts["changed"]
        )?;
    }
    Ok(if entries.is_empty() && properties.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// A file without a document extension (a pipe) copied to a temporary file
/// with the extension of `like`.
fn copy_with_extension(path: &Path, like: &Path) -> Result<PathBuf, Failure> {
    let bytes =
        std::fs::read(path).map_err(|e| Failure(format!("cannot read {}: {e}", path.display())))?;
    let extension = like.extension().and_then(|e| e.to_str()).unwrap_or("ewpcb");
    let target = std::env::temp_dir().join(format!(
        "ewerk-diff-{}-{}.{extension}",
        std::process::id(),
        ew_model::id::Id::random()
    ));
    std::fs::write(&target, bytes)
        .map_err(|e| Failure(format!("cannot write {}: {e}", target.display())))?;
    Ok(target)
}

fn info(json: bool, out: &mut impl Write) -> Outcome {
    let info = EngineInfo::current();
    if json {
        writeln!(out, "{}", serde_json::to_string_pretty(&info)?)?;
    } else {
        writeln!(out, "{} {}", info.name, info.version)?;
        writeln!(out, "Target:  {}-{}", info.os, info.arch)?;
        writeln!(out, "Threads: {}", info.threads)?;
        writeln!(
            out,
            "Build:   {}",
            if info.debug { "debug" } else { "release" }
        )?;
    }
    Ok(ExitCode::SUCCESS)
}

fn call_once(method: &str, params: &str, out: &mut impl Write) -> Outcome {
    let params: Value = serde_json::from_str(params)
        .map_err(|err| Failure(format!("params are not valid JSON: {err}")))?;
    let request = json!({ "method": method, "params": params });
    let reply = ew_core::rpc::dispatch(&request.to_string());
    writeln!(out, "{reply}")?;
    let failed =
        serde_json::from_str::<Value>(&reply).map_or(true, |value| value.get("error").is_some());
    Ok(if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

/// Line-based session: `{"id": 1, "method": …, "params": …}` in,
/// `{"id": 1, "result": …}` out. Requests with `"jsonrpc": "2.0"` (and
/// batches) get JSON-RPC 2.0 replies with numeric error codes;
/// notifications (no `id`) get none.
pub fn rpc(
    input: impl io::BufRead,
    out: &mut impl Write,
    events: bool,
    journaling: bool,
) -> Outcome {
    let mut engine = if journaling {
        Engine::new()
    } else {
        Engine::without_journal()
    };
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) if !batch.is_empty() => {
                let replies: Vec<Value> = batch
                    .into_iter()
                    .filter_map(|request| rpc2_request(&mut engine, request))
                    .collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(value) if value.get("jsonrpc").is_some() => rpc2_request(&mut engine, value),
            Ok(value) => Some(short_request(&mut engine, value)?),
            Err(err) if line.contains("\"jsonrpc\"") || line.trim_start().starts_with('[') => {
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {"code": -32700, "message": format!("parse error: {err}")},
                }))
            }
            Err(err) => Some(json!({
                "id": null,
                "error": {"code": "invalidRequest", "message": format!("malformed request: {err}")},
            })),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}")?;
        }
        for event in engine.take_events() {
            if events {
                writeln!(out, "{}", json!({"event": event}))?;
            }
        }
        out.flush()?;
    }
    Ok(ExitCode::SUCCESS)
}

/// The short form: the engine's reply plus the request's `id`.
fn short_request(engine: &mut Engine, mut value: Value) -> Result<Value, Failure> {
    let id = value
        .as_object_mut()
        .and_then(|object| object.remove("id"))
        .unwrap_or(Value::Null);
    let reply: Value = serde_json::from_str(&engine.dispatch(&value.to_string()))?;
    let mut message = json!({"id": id});
    if let (Some(target), Some(source)) = (message.as_object_mut(), reply.as_object()) {
        target.extend(source.clone());
    }
    Ok(message)
}

/// A JSON-RPC 2.0 request; `None` for notifications.
fn rpc2_request(engine: &mut Engine, value: Value) -> Option<Value> {
    let Value::Object(mut object) = value else {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": null,
            "error": {"code": -32600, "message": "a request is an object"},
        }));
    };
    let id = object.remove("id");
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || !object.get("method").is_some_and(Value::is_string)
    {
        return Some(json!({
            "jsonrpc": "2.0",
            "id": id.unwrap_or(Value::Null),
            "error": {"code": -32600, "message": "not a JSON-RPC 2.0 request"},
        }));
    }
    let request = json!({
        "method": object["method"],
        "params": object.get("params").cloned().unwrap_or(Value::Null),
    });
    let reply: Value = serde_json::from_str(&engine.dispatch(&request.to_string()))
        .unwrap_or_else(|_| json!({"error": {"code": "internal", "message": "bad engine reply"}}));
    let id = id?;
    Some(match reply.get("error") {
        None => json!({"jsonrpc": "2.0", "id": id, "result": reply["result"]}),
        Some(error) => {
            let code = error["code"].as_str().unwrap_or("internal");
            let number = match code {
                "invalidRequest" => -32600,
                "methodNotFound" => -32601,
                "invalidParams" => -32602,
                "internal" => -32603,
                _ => -32000,
            };
            json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": number, "message": error["message"], "data": {"code": code}},
            })
        }
    })
}

fn print_statistics(stats: &Value, out: &mut impl Write) -> io::Result<()> {
    let s = &stats["schematic"];
    writeln!(
        out,
        "Schematic: sheets {}, parts {}, pins {}, nets {} (named {}, with one pin {})",
        s["sheets"], s["parts"], s["pins"], s["nets"], s["namedNets"], s["singlePinNets"]
    )?;
    let b = &stats["bom"];
    writeln!(
        out,
        "BOM:       lines {}, parts to place {}, not populated {}, without footprint {}, without part number {}",
        b["lines"], b["parts"], b["dnp"], b["withoutFootprint"], b["withoutPartNumber"]
    )?;
    for board in stats["boards"].as_array().into_iter().flatten() {
        let size = board["size"].as_array().map_or_else(
            || "no outline".to_owned(),
            |s| format!("{} × {} mm", s[0], s[1]),
        );
        writeln!(
            out,
            "Board {}: {size}, {} cm², copper layers {}",
            board["board"].as_str().unwrap_or(""),
            board["area"],
            board["copperLayers"]
        )?;
        let fp = &board["footprints"];
        writeln!(
            out,
            "  footprints {} (top {}, bottom {}; SMD {}, THT {}), pads {}, vias {}",
            fp["total"],
            fp["top"],
            fp["bottom"],
            fp["smd"],
            fp["throughHole"],
            board["pads"]["total"],
            board["vias"]
        )?;
        writeln!(
            out,
            "  tracks: segments {}, length {} mm; thinnest {} mm, smallest hole {} mm",
            board["tracks"]["segments"],
            board["tracks"]["length"],
            board["smallest"]["track"],
            board["smallest"]["hole"]
        )?;
        for drill in board["holes"]["drills"].as_array().into_iter().flatten() {
            writeln!(
                out,
                "  hole {:>6} mm: {} plated, {} non-plated",
                drill["diameter"], drill["plated"], drill["nonPlated"]
            )?;
        }
        let routing = &board["routing"];
        writeln!(
            out,
            "  routing {:.1} % (unrouted {} of {} connections)",
            routing["completion"].as_f64().unwrap_or(0.0) * 100.0,
            routing["unrouted"],
            routing["connections"]
        )?;
    }
    Ok(())
}

fn assembly(
    path: &Path,
    order: &str,
    first_side: &str,
    board: Option<String>,
    json: bool,
    out: &mut impl Write,
) -> Outcome {
    let mut engine = Engine::without_journal();
    call(&mut engine, "project.open", json!({ "path": path }))?;
    let mut params = json!({ "order": order, "firstSide": first_side });
    if let Some(board) = board {
        params["board"] = Value::String(board);
    }
    let plan = call(&mut engine, "assembly.plan", params)?;
    if json {
        print_json(out, &plan)?;
        return Ok(ExitCode::SUCCESS);
    }
    let placed: std::collections::BTreeSet<&str> = plan["placed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    writeln!(
        out,
        "{}: {} of {} parts placed",
        plan["board"].as_str().unwrap_or(""),
        plan["done"],
        plan["total"]
    )?;
    for (index, group) in plan["groups"].as_array().into_iter().flatten().enumerate() {
        let parts: Vec<String> = group["designators"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|d| {
                if placed.contains(d) {
                    format!("[x] {d}")
                } else {
                    format!("[ ] {d}")
                }
            })
            .collect();
        writeln!(
            out,
            "{:>3}. {:<6} {:<12} {:<28} {}",
            index + 1,
            group["side"].as_str().unwrap_or(""),
            group["value"].as_str().unwrap_or(""),
            group["footprint"].as_str().unwrap_or(""),
            parts.join("  ")
        )?;
    }
    let dnp: Vec<&str> = plan["dnp"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if !dnp.is_empty() {
        writeln!(out, "Not populated: {}", dnp.join(", "))?;
    }
    Ok(ExitCode::SUCCESS)
}

fn print_findings(report: &Value, out: &mut impl Write) -> io::Result<()> {
    for finding in report["findings"].as_array().into_iter().flatten() {
        let count = finding["count"].as_u64().unwrap_or(1);
        let times = if count > 1 {
            format!(" (×{count})")
        } else {
            String::new()
        };
        let file = finding["file"]
            .as_str()
            .map(|f| format!("{f}: "))
            .unwrap_or_default();
        writeln!(
            out,
            "{:<8}{file}{} [{}]{times}",
            finding["severity"].as_str().unwrap_or(""),
            finding["message"].as_str().unwrap_or(""),
            finding["code"].as_str().unwrap_or("")
        )?;
    }
    Ok(())
}

/// `ewerk import gerber`: the files with their roles, then the new
/// project with the board built from them.
#[allow(clippy::too_many_arguments, reason = "the options of one command")]
fn import_gerber(
    engine: &mut Engine,
    dir: &Path,
    sources: &[PathBuf],
    name: Option<String>,
    roles: &[String],
    dry_run: bool,
    json: bool,
    out: &mut impl Write,
) -> Outcome {
    let probe = call(engine, "import.gerberProbe", json!({"paths": sources}))?;
    let mut files: Vec<Value> = probe["files"].as_array().cloned().unwrap_or_default();
    for assignment in roles {
        let Some((file, role)) = assignment.split_once('=') else {
            return Err(Failure(format!("`{assignment}` is not FILE=ROLE")));
        };
        let matched = files
            .iter_mut()
            .filter(|f| {
                f["name"].as_str() == Some(file)
                    || f["id"].as_str().is_some_and(|id| id.ends_with(file))
            })
            .map(|f| f["role"] = Value::String(role.to_owned()))
            .count();
        if matched == 0 {
            return Err(Failure(format!("no file `{file}` among the sources")));
        }
    }
    if dry_run {
        if json {
            print_json(out, &json!({"files": files}))?;
        } else {
            for f in &files {
                writeln!(
                    out,
                    "{:<12} {}",
                    f["role"].as_str().unwrap_or(""),
                    f["name"].as_str().unwrap_or("")
                )?;
            }
        }
        return Ok(ExitCode::SUCCESS);
    }
    let choices: Vec<Value> = files
        .iter()
        .map(|f| json!({"id": f["id"], "role": f["role"]}))
        .collect();
    let name = name.unwrap_or_else(|| probe["name"].as_str().unwrap_or("Gerber board").to_owned());
    let result = call(
        engine,
        "import.gerber",
        json!({"files": choices, "path": dir, "name": name}),
    )?;
    if json {
        print_json(out, &result)?;
        return Ok(ExitCode::SUCCESS);
    }
    let s = &result["summary"];
    writeln!(
        out,
        "Built {} from {} files into {}",
        name,
        files.iter().filter(|f| f["role"] != "ignore").count(),
        result["project"]["path"].as_str().unwrap_or("")
    )?;
    writeln!(
        out,
        "{} copper layers, {} tracks, {} vias, {} pads ({} parts), {} zones, {} nets ({} named in the files)",
        s["layers"],
        s["tracks"],
        s["vias"],
        s["pads"],
        s["parts"],
        s["zones"],
        s["nets"],
        s["namedNets"]
    )?;
    for note in s["notes"].as_array().into_iter().flatten() {
        let args: Vec<String> = note["args"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|a| a.as_str().map(str::to_owned))
            .collect();
        let text = ew_core::gerber_import::note_text(note["code"].as_str().unwrap_or(""), &args);
        writeln!(out, "note: {text}")?;
    }
    writeln!(
        out,
        "Report: {}",
        Path::new(result["project"]["path"].as_str().unwrap_or("."))
            .join(result["reportFile"].as_str().unwrap_or(""))
            .display()
    )?;
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_lines, reason = "one arm per import command")]
fn import(command: ImportCommand, out: &mut impl Write) -> Outcome {
    let mut engine = Engine::without_journal();
    match command {
        ImportCommand::Kicad {
            source,
            dir,
            name,
            json,
        }
        | ImportCommand::Eagle {
            source,
            dir,
            name,
            json,
        } => {
            let mut params = json!({"source": source, "path": dir});
            if let Some(name) = name {
                params["name"] = Value::String(name);
            }
            let result = call(&mut engine, "import.kicad", params)?;
            let report = &result["report"];
            if json {
                print_json(out, &result)?;
            } else {
                let project = &result["project"];
                writeln!(
                    out,
                    "Imported {} into {}",
                    report["source"].as_str().unwrap_or(""),
                    project["path"].as_str().unwrap_or("")
                )?;
                let counts: Vec<String> = report["counts"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(kind, n)| format!("{n} {kind}"))
                    .collect();
                writeln!(out, "{}", counts.join(", "))?;
                print_findings(report, out)?;
                writeln!(
                    out,
                    "Report: {}",
                    Path::new(project["path"].as_str().unwrap_or("."))
                        .join(result["reportFile"].as_str().unwrap_or(""))
                        .display()
                )?;
            }
            let errors = report["findings"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|f| f["severity"] == "error")
                .count();
            Ok(if errors == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        ImportCommand::Gerber {
            dir,
            sources,
            name,
            roles,
            dry_run,
            json,
        } => import_gerber(
            &mut engine,
            &dir,
            &sources,
            name,
            &roles,
            dry_run,
            json,
            out,
        ),
        ImportCommand::Library {
            source,
            project,
            nickname,
            json,
        } => {
            call(&mut engine, "project.open", json!({"path": project}))?;
            let mut params = json!({"source": source});
            if let Some(nickname) = nickname {
                params["nickname"] = Value::String(nickname);
            }
            let result = call(&mut engine, "import.library", params)?;
            call(&mut engine, "project.save", Value::Null)?;
            if json {
                print_json(out, &result)?;
            } else {
                writeln!(
                    out,
                    "Added {} symbols and {} footprints to the project library.",
                    result["symbols"], result["footprints"]
                )?;
                print_findings(&result["report"], out)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        ImportCommand::Archive {
            source,
            project,
            nickname,
            use_library,
            dry_run,
            json,
        } => {
            call(&mut engine, "project.open", json!({"path": project}))?;
            let mut params = json!({"path": absolute(&source)?});
            if let Some(nickname) = nickname {
                params["nickname"] = Value::String(nickname);
            }
            let preview = call(&mut engine, "import.archivePreview", params.clone())?;
            if dry_run {
                if json {
                    print_json(out, &preview)?;
                } else {
                    print_download(&preview, out)?;
                }
                return Ok(ExitCode::SUCCESS);
            }
            if use_library {
                let replace: Vec<Value> = preview["footprints"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|f| f.get("duplicate").is_some())
                    .map(|f| f["name"].clone())
                    .collect();
                params["useLibrary"] = Value::Array(replace);
            }
            let result = call(&mut engine, "import.archive", params)?;
            call(&mut engine, "project.save", Value::Null)?;
            if json {
                print_json(out, &result)?;
            } else {
                print_download(&preview, out)?;
                writeln!(
                    out,
                    "Added {} symbols, {} footprints and {} 3D models ({} replaced by the base library, {} already there).",
                    result["symbols"],
                    result["footprints"],
                    result["models"],
                    result["replaced"],
                    result["skipped"]
                )?;
            }
            Ok(ExitCode::SUCCESS)
        }
        ImportCommand::Netlist {
            source,
            project,
            apply,
            json,
        } => {
            call(&mut engine, "project.open", json!({"path": project}))?;
            let result = call(
                &mut engine,
                "import.netlist",
                json!({"source": source, "apply": apply}),
            )?;
            if apply {
                call(&mut engine, "project.save", Value::Null)?;
            }
            if json {
                print_json(out, &result)?;
            } else {
                print_netlist(&result, apply, out)?;
            }
            let comparison = &result["comparison"];
            let equivalent = comparison["matchingNets"] == comparison["nets"]
                && comparison["differences"]
                    .as_array()
                    .is_none_or(Vec::is_empty)
                && comparison["missingComponents"]
                    .as_array()
                    .is_none_or(Vec::is_empty);
            Ok(if equivalent || apply {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
    }
}

/// An absolute path (engine requests are not relative to the shell).
fn absolute(path: &Path) -> Result<PathBuf, Failure> {
    Ok(if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    })
}

fn print_download(preview: &Value, out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "{} ({})",
        preview["file"].as_str().unwrap_or_default(),
        preview["provider"].as_str().unwrap_or("unknown source")
    )?;
    for (label, key) in [("symbol", "symbols"), ("footprint", "footprints")] {
        for item in preview[key].as_array().into_iter().flatten() {
            let mut line = format!("  {label:<9} {}", item["name"].as_str().unwrap_or_default());
            if item["exists"] == true {
                line.push_str(" (already in the library)");
            }
            if let Some(duplicate) = item.get("duplicate") {
                let _ = write!(
                    line,
                    " — base library: {} ({})",
                    duplicate["name"].as_str().unwrap_or_default(),
                    duplicate["class"].as_str().unwrap_or_default()
                );
            }
            writeln!(out, "{line}")?;
        }
    }
    for model in preview["models"].as_array().into_iter().flatten() {
        writeln!(
            out,
            "  3D model  {}{}",
            model["file"].as_str().unwrap_or_default(),
            if model["used"] == true {
                ""
            } else {
                " (not used)"
            }
        )?;
    }
    for problem in preview["problems"].as_array().into_iter().flatten() {
        writeln!(out, "  problem   {}", problem.as_str().unwrap_or_default())?;
    }
    Ok(())
}

fn print_netlist(result: &Value, apply: bool, out: &mut impl Write) -> io::Result<()> {
    let comparison = &result["comparison"];
    writeln!(
        out,
        "{} netlist: {} nets, {} components. {} of {} connected nets match the board ({} with the same name).",
        result["format"].as_str().unwrap_or(""),
        result["nets"],
        result["components"],
        comparison["matchingNets"],
        comparison["nets"],
        comparison["sameNames"]
    )?;
    for difference in comparison["differences"]
        .as_array()
        .into_iter()
        .flatten()
        .take(50)
    {
        let unconnected = if difference["unconnected"].as_bool() == Some(true) {
            " (not connected)"
        } else {
            ""
        };
        writeln!(
            out,
            "  {}-{}: netlist {}{unconnected} / board {}",
            difference["reference"].as_str().unwrap_or(""),
            difference["pin"].as_str().unwrap_or(""),
            difference["expected"].as_str().unwrap_or("—"),
            difference["actual"].as_str().unwrap_or("—")
        )?;
    }
    for (key, label) in [
        ("missingFootprints", "Not on the board"),
        ("extraFootprints", "Not in the netlist"),
    ] {
        let list: Vec<&str> = result[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        if !list.is_empty() {
            writeln!(out, "{label}: {}", list.join(", "))?;
        }
    }
    if apply {
        writeln!(
            out,
            "Applied: {} pads changed, {} nets created; the project was saved.",
            result["changedPads"], result["newNets"]
        )?;
    } else if result["changedPads"].as_u64().unwrap_or(0) > 0 {
        writeln!(
            out,
            "Run with --apply to change {} pads.",
            result["changedPads"]
        )?;
    }
    Ok(())
}

/// The output jobs of an opened project as `(id, name)`.
fn output_jobs(engine: &mut Engine) -> Result<Vec<(String, String)>, Failure> {
    let info = call(engine, "project.info", Value::Null)?;
    Ok(info["documents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["kind"] == "outputJob")
        .map(|d| {
            (
                d["id"].as_str().unwrap_or_default().to_owned(),
                d["name"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect())
}

fn export_3d(args: &Export3dArgs, out: &mut impl Write) -> Outcome {
    let mut engine = Engine::without_journal();
    call(&mut engine, "project.open", json!({"path": args.path}))?;
    let info = call(&mut engine, "project.info", Value::Null)?;
    let boards: Vec<&Value> = info["documents"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["kind"] == "pcb")
        .collect();
    let board = match &args.board {
        Some(wanted) => boards
            .iter()
            .find(|d| d["name"] == wanted.as_str() || d["id"] == wanted.as_str()),
        None => boards.first(),
    }
    .ok_or_else(|| Failure("the project has no such board".to_owned()))?;
    let extension = match args.format.as_str() {
        "glb" => "glb",
        "vrml" => "wrl",
        "step" => "step",
        other => {
            return Err(Failure(format!(
                "unknown format `{other}` (step, glb or vrml)"
            )));
        }
    };
    let target = args.output.clone().unwrap_or_else(|| {
        Path::new(&format!(
            "{}.{extension}",
            board["name"].as_str().unwrap_or("board")
        ))
        .to_path_buf()
    });
    let target = if target.is_absolute() {
        target
    } else {
        std::env::current_dir()?.join(target)
    };
    let report = call(
        &mut engine,
        "board3d.export",
        json!({
            "doc": board["id"],
            "path": target,
            "format": args.format,
            "origin": args.origin,
            "includeDnp": args.include_dnp,
            "units": args.units,
            "mechanical": args.mechanical,
        }),
    )?;
    if args.json {
        print_json(out, &report)?;
    } else {
        writeln!(
            out,
            "{} → {} ({} bytes)",
            board["name"].as_str().unwrap_or_default(),
            target.display(),
            report["bytes"]
        )?;
        writeln!(
            out,
            "  {} parts placed, {} exact models, {} from meshes",
            report["placed"], report["exact"], report["faceted"]
        )?;
        for missing in report["missing"].as_array().into_iter().flatten() {
            writeln!(out, "  not found: {}", missing.as_str().unwrap_or_default())?;
        }
        for warning in report["warnings"].as_array().into_iter().flatten() {
            writeln!(out, "  {}", warning.as_str().unwrap_or_default())?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_lines, reason = "one arm per subcommand")]
fn outputs(command: OutputsCommand, out: &mut impl Write) -> Outcome {
    let mut engine = Engine::without_journal();
    match command {
        OutputsCommand::Presets { json } => {
            let presets = call(&mut engine, "outputs.presets", Value::Null)?;
            if json {
                print_json(out, &presets)?;
            } else {
                for preset in presets.as_array().into_iter().flatten() {
                    writeln!(
                        out,
                        "{:<14} {}",
                        preset["id"].as_str().unwrap_or_default(),
                        preset["description"].as_str().unwrap_or_default()
                    )?;
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        OutputsCommand::List { path, json } => {
            call(&mut engine, "project.open", json!({"path": path}))?;
            let mut list = Vec::new();
            for (id, name) in output_jobs(&mut engine)? {
                let doc = call(&mut engine, "document.get", json!({"doc": id}))?;
                list.push(json!({"id": id, "name": name, "directory": doc["directory"], "outputs": doc["outputs"]}));
            }
            if json {
                print_json(out, &Value::Array(list))?;
            } else {
                for job in &list {
                    writeln!(
                        out,
                        "{} → {}",
                        job["name"].as_str().unwrap_or_default(),
                        job["directory"].as_str().unwrap_or_default()
                    )?;
                    for output in job["outputs"].as_array().into_iter().flatten() {
                        writeln!(
                            out,
                            "  {} {:<24} {}",
                            if output["enabled"] == false { "-" } else { "+" },
                            output["name"].as_str().unwrap_or_default(),
                            output["kind"].as_str().unwrap_or_default()
                        )?;
                    }
                }
            }
            Ok(ExitCode::SUCCESS)
        }
        OutputsCommand::Run {
            path,
            job,
            outputs,
            json,
        } => {
            call(&mut engine, "project.open", json!({"path": path}))?;
            let jobs = output_jobs(&mut engine)?;
            let (id, name) = match &job {
                Some(wanted) => jobs
                    .iter()
                    .find(|(id, name)| id == wanted || name.eq_ignore_ascii_case(wanted))
                    .cloned()
                    .ok_or_else(|| Failure(format!("no output job `{wanted}`")))?,
                None => jobs
                    .first()
                    .cloned()
                    .ok_or_else(|| Failure("the project has no output job".to_owned()))?,
            };
            let mut params = json!({"job": id});
            if !outputs.is_empty() {
                let doc = call(&mut engine, "document.get", json!({"doc": id}))?;
                let mut ids = Vec::new();
                for wanted in &outputs {
                    let found = doc["outputs"].as_array().into_iter().flatten().find(|o| {
                        o["id"] == wanted.as_str()
                            || o["name"]
                                .as_str()
                                .is_some_and(|n| n.eq_ignore_ascii_case(wanted))
                    });
                    let found = found
                        .ok_or_else(|| Failure(format!("no output `{wanted}` in `{name}`")))?;
                    ids.push(found["id"].clone());
                }
                params["outputs"] = Value::Array(ids);
            }
            let report = call(&mut engine, "outputs.run", params)?;
            let failed = report["results"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|r| r["status"] == "failed");
            if json {
                print_json(out, &report)?;
            } else {
                writeln!(
                    out,
                    "{name} → {}",
                    report["directory"].as_str().unwrap_or_default()
                )?;
                for result in report["results"].as_array().into_iter().flatten() {
                    let files = result["files"].as_array().map_or(0, Vec::len);
                    let detail = result["message"].as_str().map_or_else(
                        || format!("{files} file{}", if files == 1 { "" } else { "s" }),
                        str::to_owned,
                    );
                    writeln!(
                        out,
                        "  {:<8} {:<24} {detail}",
                        result["status"].as_str().unwrap_or_default(),
                        result["name"].as_str().unwrap_or_default()
                    )?;
                }
            }
            Ok(if failed {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            })
        }
    }
}

/// `ewerk project export-kicad`.
fn export_kicad(
    engine: &mut Engine,
    path: &Path,
    output: Option<PathBuf>,
    json: bool,
    out: &mut impl Write,
) -> Outcome {
    let snapshot = call(engine, "project.open", json!({"path": path}))?;
    let output = output.unwrap_or_else(|| {
        let root = Path::new(snapshot["path"].as_str().unwrap_or("."));
        let name =
            ew_format::store::sanitize_file_name(snapshot["name"].as_str().unwrap_or("project"));
        root.parent().unwrap_or(root).join(format!("{name}-kicad"))
    });
    let result = call(engine, "project.exportKicad", json!({"path": output}))?;
    if json {
        print_json(out, &result)?;
    } else {
        writeln!(
            out,
            "Wrote the KiCad project {} ({} files)",
            result["project"].as_str().unwrap_or_default(),
            result["files"].as_array().map_or(0, Vec::len)
        )?;
        for note in result["notes"].as_array().into_iter().flatten() {
            writeln!(
                out,
                "Note: {}",
                note["message"].as_str().unwrap_or_default()
            )?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn project(command: ProjectCommand, out: &mut impl Write) -> Outcome {
    let mut engine = Engine::without_journal();
    match command {
        ProjectCommand::New(args) => project_new(&mut engine, args, out),
        ProjectCommand::Info { path, json } => {
            let snapshot = call(&mut engine, "project.open", json!({"path": path}))?;
            if json {
                print_json(out, &snapshot)?;
            } else {
                print_summary(&snapshot, out)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        ProjectCommand::Validate { path, json } => {
            let report = call(&mut engine, "project.validate", json!({"path": path}))?;
            if json {
                print_json(out, &report)?;
            } else {
                print_report(&report, out)?;
            }
            let errors = report["errors"].as_u64().unwrap_or(0);
            Ok(if errors == 0 {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            })
        }
        ProjectCommand::Archive { path, output } => {
            let snapshot = call(&mut engine, "project.open", json!({"path": path}))?;
            let output = output.unwrap_or_else(|| {
                let root = Path::new(snapshot["path"].as_str().unwrap_or("."));
                let name = ew_format::store::sanitize_file_name(
                    snapshot["name"].as_str().unwrap_or("project"),
                );
                root.parent().unwrap_or(root).join(format!("{name}.zip"))
            });
            let report = call(&mut engine, "project.archive", json!({"path": output}))?;
            writeln!(
                out,
                "Archived {} files ({} bytes) to {}",
                report["files"],
                report["bytes"],
                output.display()
            )?;
            Ok(ExitCode::SUCCESS)
        }
        ProjectCommand::ExportKicad { path, output, json } => {
            export_kicad(&mut engine, &path, output, json, out)
        }
        ProjectCommand::Upgrade { path } => {
            let snapshot = call(&mut engine, "project.open", json!({"path": path}))?;
            let needed = snapshot["needsUpgrade"].as_bool().unwrap_or(false);
            let report = call(&mut engine, "project.save", json!({"all": true}))?;
            let written = report["written"].as_array().map_or(0, Vec::len);
            writeln!(
                out,
                "{} {written} files in schema version {}.",
                if needed {
                    "Upgraded and wrote"
                } else {
                    "Already current; rewrote"
                },
                ew_format::SCHEMA_VERSION
            )?;
            Ok(ExitCode::SUCCESS)
        }
        ProjectCommand::Stats { path, json } => {
            call(&mut engine, "project.open", json!({ "path": path }))?;
            let stats = call(&mut engine, "project.statistics", Value::Null)?;
            if json {
                print_json(out, &stats)?;
            } else {
                print_statistics(&stats, out)?;
            }
            Ok(ExitCode::SUCCESS)
        }
        ProjectCommand::Templates => {
            let templates = call(&mut engine, "project.templates", Value::Null)?;
            for template in templates.as_array().into_iter().flatten() {
                let board = &template["board"];
                let detail = if board.is_null() {
                    String::from("no board")
                } else {
                    format!(
                        "{} × {}, {} layers",
                        format_mm(&board["width"]),
                        format_mm(&board["height"]),
                        board["layers"]
                    )
                };
                writeln!(
                    out,
                    "{:<16} {detail}",
                    template["id"].as_str().unwrap_or_default()
                )?;
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn project_new(engine: &mut Engine, args: NewArgs, out: &mut impl Write) -> Outcome {
    let name = args.name.unwrap_or_else(|| {
        args.dir.file_name().map_or_else(
            || "Project".to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
    });
    let templates = call(engine, "project.templates", Value::Null)?;
    let defaults = templates
        .as_array()
        .and_then(|list| {
            list.iter()
                .find(|template| template["id"] == args.template.as_str())
        })
        .map_or(Value::Null, |template| template["board"].clone());
    let mut params = json!({
        "path": args.dir,
        "name": name,
        "template": args.template,
        "units": args.units,
    });
    if defaults.is_object() {
        let mut board = defaults;
        let to_nm = ew_model::units::from_mm;
        if let Some(width) = args.width {
            board["width"] = json!(to_nm(width));
        }
        if let Some(height) = args.height {
            board["height"] = json!(to_nm(height));
        }
        if let Some(layers) = args.layers {
            board["layers"] = json!(layers);
        }
        if let Some(thickness) = args.thickness {
            board["thickness"] = json!(to_nm(thickness));
        }
        params["board"] = board;
    }
    let snapshot = call(engine, "project.create", params)?;
    if args.json {
        print_json(out, &snapshot)?;
    } else {
        writeln!(
            out,
            "Created {}",
            snapshot["manifestPath"].as_str().unwrap_or_default()
        )?;
        print_summary(&snapshot, out)?;
    }
    Ok(ExitCode::SUCCESS)
}

fn print_summary(snapshot: &Value, out: &mut impl Write) -> io::Result<()> {
    writeln!(
        out,
        "Project:   {}",
        snapshot["name"].as_str().unwrap_or_default()
    )?;
    let revision = snapshot["revision"].as_str().unwrap_or_default();
    if !revision.is_empty() {
        writeln!(out, "Revision:  {revision}")?;
    }
    writeln!(
        out,
        "Folder:    {}",
        snapshot["path"].as_str().unwrap_or_default()
    )?;
    if let Some(variables) = snapshot["variables"].as_object()
        && !variables.is_empty()
    {
        writeln!(out, "Variables:")?;
        for (key, value) in variables {
            writeln!(out, "  {key} = {}", value.as_str().unwrap_or_default())?;
        }
    }
    writeln!(out, "Documents:")?;
    for document in snapshot["documents"].as_array().into_iter().flatten() {
        let stats = &document["stats"];
        let detail = match document["kind"].as_str().unwrap_or_default() {
            "schematic" => format!("{} symbols, {} wires", stats["symbols"], stats["wires"]),
            "pcb" => {
                let size = &stats["boardSize"];
                let outline = if size.is_array() {
                    format!("{} × {}, ", format_mm(&size[0]), format_mm(&size[1]))
                } else {
                    String::new()
                };
                format!(
                    "{outline}{} layers, {} footprints, {} tracks, {} vias",
                    stats["copperLayers"], stats["footprints"], stats["tracks"], stats["vias"]
                )
            }
            "library" => format!(
                "{} symbols, {} footprints",
                stats["symbols"], stats["footprints"]
            ),
            "rules" => format!("{} net classes", stats["netClasses"]),
            "outputJob" => format!("{} outputs", stats["outputs"]),
            _ => String::new(),
        };
        writeln!(
            out,
            "  {:<10} {:<34} {detail}",
            document["kind"].as_str().unwrap_or_default(),
            document["path"].as_str().unwrap_or_default()
        )?;
    }
    if snapshot["recovery"].is_object() {
        writeln!(
            out,
            "Note: the project has unsaved changes from a session that ended unexpectedly. Open it in ElectronicWerk to restore them."
        )?;
    }
    Ok(())
}

fn print_report(report: &Value, out: &mut impl Write) -> io::Result<()> {
    for issue in report["issues"].as_array().into_iter().flatten() {
        let severity = issue["severity"].as_str().unwrap_or("info");
        let path = issue["path"]
            .as_str()
            .map(|path| format!("{path}: "))
            .unwrap_or_default();
        writeln!(
            out,
            "{severity:<7} {path}{} [{}]",
            issue["message"].as_str().unwrap_or_default(),
            issue["code"].as_str().unwrap_or_default()
        )?;
    }
    writeln!(
        out,
        "{} documents, {} objects checked: {} errors, {} warnings.",
        report["documents"], report["objects"], report["errors"], report["warnings"]
    )?;
    Ok(())
}

fn parse_size(size: &str) -> Result<DesignSize, Failure> {
    size.parse().map_err(Failure)
}

/// `ewerk synth datasheets <dir>`: the synthetic datasheets of the part
/// generator (`ew7021.pdf`, `ew4410.pdf`).
fn synth_datasheets(dir: &Path, json: bool, out: &mut impl Write) -> Outcome {
    std::fs::create_dir_all(dir).map_err(|err| Failure(format!("{}: {err}", dir.display())))?;
    let mut files = Vec::new();
    for (name, data) in [
        ("ew7021.pdf", ew_synth::datasheet::ew7021()),
        ("ew4410.pdf", ew_synth::datasheet::ew4410()),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, data).map_err(|err| Failure(format!("{}: {err}", path.display())))?;
        files.push(path.to_string_lossy().into_owned());
    }
    if json {
        print_json(out, &json!({ "files": files }))?;
    } else {
        for file in &files {
            writeln!(out, "Wrote synthetic datasheet: {file}")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn synth(size: &str, dir: &Path, seed: u64, json: bool, out: &mut impl Write) -> Outcome {
    if size.eq_ignore_ascii_case("datasheet") || size.eq_ignore_ascii_case("datasheets") {
        return synth_datasheets(dir, json, out);
    }
    let started = Instant::now();
    // `channels`: a small design with a repeated sheet (channel layouts);
    // `system`: three boards joined by a header and a cable; `routing`: a
    // placed but unrouted board with a BGA and a QFN; `power`: supply
    // tracks and a ground pour for the power distribution analysis;
    // `rigidflex`: two rigid parts joined by a flexible strip.
    let (project, size_name) = if size.eq_ignore_ascii_case("channels") {
        (ew_synth::channels::generate(3, seed), "channels".to_owned())
    } else if size.eq_ignore_ascii_case("system") {
        (ew_synth::system::generate(seed), "system".to_owned())
    } else if size.eq_ignore_ascii_case("routing") {
        (ew_synth::routing::generate(seed), "routing".to_owned())
    } else if size.eq_ignore_ascii_case("power") {
        (ew_synth::power::generate(seed), "power".to_owned())
    } else if size.eq_ignore_ascii_case("rigidflex") {
        (ew_synth::rigidflex::generate(seed), "rigidflex".to_owned())
    } else {
        let size = parse_size(size)?;
        (ew_synth::generate(size, seed), size.name().to_owned())
    };
    let stats = ew_synth::stats(&project);
    let created =
        ew_format::store::create_project(dir, &project).map_err(|err| Failure(err.to_string()))?;
    let elapsed = started.elapsed();
    let manifest = created.root.join(&created.manifest_file);
    if json {
        print_json(
            out,
            &json!({
                "manifestPath": manifest.to_string_lossy(),
                "size": size_name,
                "seed": seed,
                "symbols": stats.symbols,
                "sheets": stats.sheets,
                "footprints": stats.footprints,
                "pads": stats.pads,
                "nets": stats.nets,
                "tracks": stats.tracks,
                "vias": stats.vias,
                "zones": stats.zones,
                "copperLayers": stats.copper_layers,
                "milliseconds": elapsed.as_millis(),
            }),
        )?;
    } else {
        writeln!(
            out,
            "Created synthetic {size_name} design: {}",
            manifest.display()
        )?;
        writeln!(
            out,
            "{} symbols on {} sheets, {} footprints ({} pads), {} nets, {} tracks, {} vias, {} zones, {} copper layers ({} ms)",
            stats.symbols,
            stats.sheets,
            stats.footprints,
            stats.pads,
            stats.nets,
            stats.tracks,
            stats.vias,
            stats.zones,
            stats.copper_layers,
            elapsed.as_millis()
        )?;
    }
    Ok(ExitCode::SUCCESS)
}

fn bench(size: &str, json: bool, out: &mut impl Write) -> Outcome {
    let size = parse_size(size)?;
    let dir = std::env::temp_dir().join(format!(
        "ewerk-bench-{}-{}",
        size.name(),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let project = ew_synth::generate(size, ew_synth::DEFAULT_SEED);
    let created =
        ew_format::store::create_project(&dir, &project).map_err(|err| Failure(err.to_string()))?;
    let mut open_ms = f64::MAX;
    let mut save_ms = f64::MAX;
    let mut scene_ms = f64::MAX;
    let mut primitives = 0;
    for _ in 0..3 {
        let started = Instant::now();
        let loaded =
            ew_format::store::load_project(&dir).map_err(|err| Failure(err.to_string()))?;
        open_ms = open_ms.min(started.elapsed().as_secs_f64() * 1e3);
        let board = loaded
            .project
            .documents_of(ew_model::document::DocumentKind::Pcb)
            .next()
            .map(|entry| entry.id);
        if let Some(board) = board {
            let options = ew_scene::Options {
                resolve: &str::to_owned,
                labels: ew_scene::TitleLabels::default(),
            };
            let started = Instant::now();
            let scene = ew_scene::build(&loaded.project, board, &options)
                .map_err(|err| Failure(err.to_string()))?;
            scene_ms = scene_ms.min(started.elapsed().as_secs_f64() * 1e3);
            let stats = scene.meta.stats;
            primitives =
                stats.segments + stats.arcs + stats.circles + stats.rects + stats.triangles;
        }
        let started = Instant::now();
        ew_format::store::save_project(
            &dir,
            &created.manifest_file,
            &loaded.project,
            &ew_format::SavePlan::everything(&loaded.project),
        )
        .map_err(|err| Failure(err.to_string()))?;
        save_ms = save_ms.min(started.elapsed().as_secs_f64() * 1e3);
    }
    let _ = std::fs::remove_dir_all(&dir);
    if json {
        print_json(
            out,
            &json!({
                "size": size.name(),
                "openMs": open_ms,
                "saveMs": save_ms,
                "sceneMs": scene_ms,
                "primitives": primitives,
            }),
        )?;
    } else {
        writeln!(
            out,
            "{size} design: open {open_ms:.0} ms, save {save_ms:.0} ms, board scene {scene_ms:.0} ms ({primitives} primitives) (best of 3)"
        )?;
    }
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_to_string(command: Command) -> (ExitCode, String) {
        let mut buffer = Vec::new();
        let code = run(command, &mut buffer).unwrap();
        (code, String::from_utf8(buffer).unwrap())
    }

    #[test]
    fn info_text_and_json() {
        let (code, output) = run_to_string(Command::Info { json: false });
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(output.contains(ew_core::VERSION));
        let (_, output) = run_to_string(Command::Info { json: true });
        let value: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["version"], ew_core::VERSION);
    }

    #[test]
    fn call_and_methods() {
        let (code, output) = run_to_string(Command::Call {
            method: "engine.ping".into(),
            params: "[1,2]".into(),
        });
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(output.contains(r#""echo":[1,2]"#));
        let (code, output) = run_to_string(Command::Call {
            method: "nope".into(),
            params: "null".into(),
        });
        assert_eq!(code, ExitCode::FAILURE);
        assert!(output.contains("methodNotFound"));
        let mut buffer = Vec::new();
        assert!(
            run(
                Command::Call {
                    method: "engine.ping".into(),
                    params: "{".into(),
                },
                &mut buffer
            )
            .is_err()
        );
        let (_, output) = run_to_string(Command::Methods { json: false });
        assert_eq!(output.lines().count(), ew_core::rpc::METHODS.len());
    }

    #[test]
    fn project_commands() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Blinky");
        let (code, output) = run_to_string(Command::Project(ProjectCommand::New(NewArgs {
            dir: target.clone(),
            name: None,
            template: "board-4l".into(),
            width: Some(50.0),
            height: Some(40.5),
            layers: None,
            thickness: None,
            units: "mm".into(),
            json: false,
        })));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(output.contains("Blinky.ewproj"), "{output}");
        assert!(
            output.contains("50.000 mm × 40.500 mm, 4 layers"),
            "{output}"
        );

        let (code, output) = run_to_string(Command::Project(ProjectCommand::Info {
            path: target.clone(),
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(output.contains("Project:   Blinky"));

        let (code, output) = run_to_string(Command::Project(ProjectCommand::Validate {
            path: target.clone(),
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(output.contains("0 errors"));

        std::fs::write(target.join("rules/design.ewrules"), "{").unwrap();
        let (code, output) = run_to_string(Command::Project(ProjectCommand::Validate {
            path: target.clone(),
            json: true,
        }));
        assert_eq!(code, ExitCode::FAILURE);
        assert!(output.contains("unreadable-document"));

        let (_, output) = run_to_string(Command::Project(ProjectCommand::Templates));
        assert!(output.contains("arduino-shield"));
    }

    #[test]
    fn archive_and_upgrade() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Arch");
        let _ = run_to_string(Command::Project(ProjectCommand::New(NewArgs {
            dir: target.clone(),
            name: Some("Arch".into()),
            template: "empty".into(),
            width: None,
            height: None,
            layers: None,
            thickness: None,
            units: "mil".into(),
            json: true,
        })));
        let (code, output) = run_to_string(Command::Project(ProjectCommand::Archive {
            path: target.clone(),
            output: None,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(dir.path().join("Arch.zip").is_file());
        let (code, output) = run_to_string(Command::Project(ProjectCommand::ExportKicad {
            path: target.clone(),
            output: None,
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(output.starts_with("Wrote the KiCad project"), "{output}");
        assert!(
            dir.path()
                .join("Arch-kicad")
                .join("Arch.kicad_pro")
                .is_file()
        );
        let (code, output) =
            run_to_string(Command::Project(ProjectCommand::Upgrade { path: target }));
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(output.contains("Already current"), "{output}");
    }

    #[test]
    fn imports_part_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Parts");
        let _ = run_to_string(Command::Project(ProjectCommand::New(NewArgs {
            dir: target.clone(),
            name: Some("Parts".into()),
            template: "empty".into(),
            width: None,
            height: None,
            layers: None,
            thickness: None,
            units: "mm".into(),
            json: true,
        })));
        let download = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ew-core/tests/fixtures/parts/ul_OPAMP-DEMO.zip");
        let (code, output) = run_to_string(Command::Import(ImportCommand::Archive {
            source: download.clone(),
            project: target.clone(),
            nickname: None,
            use_library: false,
            dry_run: true,
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(output.contains("UltraLibrarian:DBV0005A"), "{output}");
        assert!(!target.join("3d").exists(), "a dry run writes nothing");
        let (code, output) = run_to_string(Command::Import(ImportCommand::Archive {
            source: download,
            project: target.clone(),
            nickname: None,
            use_library: true,
            dry_run: false,
            json: true,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        let value: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["symbols"], 1);
        assert!(target.join("3d/UltraLibrarian/DBV0005A.step").is_file());
    }

    #[test]
    fn makes_parts_from_datasheets() {
        let dir = tempfile::tempdir().unwrap();
        let (code, output) = run_to_string(Command::Synth {
            size: "datasheets".into(),
            dir: dir.path().join("ds"),
            seed: 1,
            json: true,
        });
        assert_eq!(code, ExitCode::SUCCESS);
        let files: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(files["files"].as_array().unwrap().len(), 2);
        let pdf = dir.path().join("ds").join("ew4410.pdf");
        let draft = dir.path().join("ew4410.part.json");
        let (code, output) = run_to_string(Command::Part(crate::part::PartCommand::Extract {
            datasheet: pdf.clone(),
            out: Some(draft.clone()),
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(output.contains("Package QFN-32"), "{output}");
        let (_, output) = run_to_string(Command::Part(crate::part::PartCommand::Text {
            datasheet: pdf,
            from: Some(2),
            to: Some(2),
        }));
        assert!(output.contains("Pin Functions (continued)"));
        let project = dir.path().join("P");
        let mut engine = Engine::without_journal();
        call(
            &mut engine,
            "project.create",
            json!({"path": project, "name": "P", "template": "empty"}),
        )
        .unwrap();
        drop(engine);
        let (code, output) = run_to_string(Command::Part(crate::part::PartCommand::Generate {
            draft,
            project: project.clone(),
            package: "QFN-32".into(),
            library: None,
            density: Some("least".into()),
            name: None,
            no_model: false,
            json: true,
        }));
        assert_eq!(code, ExitCode::SUCCESS);
        let made: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(made["generated"]["component"], "EW4410_QFN-32");
        let model = made["generated"]["model"].as_str().unwrap();
        assert!(project.join(model).is_file());
    }

    #[test]
    fn synth_and_bench() {
        let dir = tempfile::tempdir().unwrap();
        let (code, output) = run_to_string(Command::Synth {
            size: "s".into(),
            dir: dir.path().join("s"),
            seed: 1,
            json: true,
        });
        assert_eq!(code, ExitCode::SUCCESS);
        let value: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["symbols"], 50);
        let mut buffer = Vec::new();
        assert!(
            run(
                Command::Synth {
                    size: "huge".into(),
                    dir: dir.path().join("x"),
                    seed: 1,
                    json: false,
                },
                &mut buffer
            )
            .is_err()
        );
        let (code, output) = run_to_string(Command::Bench {
            size: "S".into(),
            json: true,
        });
        assert_eq!(code, ExitCode::SUCCESS);
        assert!(output.contains("openMs"));
    }

    #[test]
    fn rpc_session_keeps_state() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("p");
        let input = format!(
            "{}\n\n{}\nnot json\n{}\n",
            json!({"id": 1, "method": "project.create", "params": {"path": path, "name": "P"}}),
            json!({"id": 2, "method": "project.setProperties", "params": {"revision": "C"}}),
            json!({"id": "x", "method": "project.info"}),
        );
        let mut buffer = Vec::new();
        let _ = rpc(input.as_bytes(), &mut buffer, true, false).unwrap();
        let lines: Vec<Value> = String::from_utf8(buffer)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        let replies: Vec<&Value> = lines
            .iter()
            .filter(|line| line.get("event").is_none())
            .collect();
        assert_eq!(replies.len(), 4);
        assert_eq!(replies[0]["id"], 1);
        assert!(replies[1]["result"]["dirty"].as_bool().unwrap());
        assert_eq!(replies[2]["error"]["code"], "invalidRequest");
        assert_eq!(replies[3]["id"], "x");
        assert_eq!(replies[3]["result"]["revision"], "C");
        assert!(lines.iter().any(|line| line["event"]["type"] == "changed"));
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../ew-kicad/tests/fixtures/blinky")
            .join(name)
    }

    #[test]
    fn imports_kicad_projects_libraries_and_netlists() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("Blinky");
        let (code, output) = run_to_string(Command::Import(ImportCommand::Kicad {
            source: fixture("blinky.kicad_pro"),
            dir: target.clone(),
            name: Some("Blinky".into()),
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(output.contains("8 footprints"), "{output}");
        assert!(output.contains("custom-rules"), "{output}");
        let eagle = dir.path().join("Eagle");
        let (code, output) = run_to_string(Command::Import(ImportCommand::Eagle {
            source: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../ew-eagle/tests/fixtures/blinky/blinky.sch"),
            dir: eagle.clone(),
            name: None,
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(output.contains("8 footprints"), "{output}");
        assert!(eagle.join("eagle-import-report.md").is_file());
        assert!(target.join("kicad-import-report.md").exists());

        let (code, output) = run_to_string(Command::Import(ImportCommand::Netlist {
            source: fixture("blinky.net"),
            project: target.clone(),
            apply: false,
            json: false,
        }));
        assert_eq!(code, ExitCode::SUCCESS, "{output}");
        assert!(output.contains("7 of 7 connected nets match"), "{output}");

        let (code, output) = run_to_string(Command::Import(ImportCommand::Library {
            source: fixture("Blinky.kicad_sym"),
            project: target.clone(),
            nickname: Some("Extra".into()),
            json: true,
        }));
        assert_eq!(code, ExitCode::SUCCESS);
        let value: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["symbols"], 2);
        let (_, output) = run_to_string(Command::Project(ProjectCommand::Info {
            path: target,
            json: false,
        }));
        assert!(output.contains("Blinky"));
    }
}
