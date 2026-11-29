//! Engine side of "Gerber to board": the files of a folder, a ZIP archive
//! or a selection with the role each one probably has, and the board built
//! from them in a new project.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use ew_model::document::Document;
use ew_model::project::{Project, Units};
use ew_output::gerber_board::{self, Built, Role, Source, Summary};
use serde::{Deserialize, Serialize};

use crate::error::EngineError;
use crate::templates::{self, DocumentNames, NewProject};

/// The file the import report is saved to, in the new project's folder.
pub const REPORT_FILE: &str = "gerber-import-report.md";

/// Files larger than this are left out (bytes).
const MAX_FILE: u64 = 256 * 1024 * 1024;

/// At most this much is read from one ZIP archive (bytes).
const MAX_ARCHIVE: u64 = 1024 * 1024 * 1024;

/// Separates an archive and its entry in a file id.
const ENTRY: &str = "::";

/// One file found for the import.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbedFile {
    /// Id for `import.gerber`: the path, or `archive.zip::entry`.
    pub id: String,
    /// File name.
    pub name: String,
    /// `gerber`, `drill`, `netlist` or `other`.
    pub kind: &'static str,
    /// The X2 file function, if the file has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// The role it probably has.
    pub role: String,
    /// Size in bytes.
    pub size: usize,
}

/// The result of a probe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Probe {
    /// The files, sorted by role.
    pub files: Vec<ProbedFile>,
    /// Every role a file can have, top to bottom.
    pub roles: Vec<String>,
    /// A project name from the files.
    pub name: String,
}

/// A file of an `import.gerber` call.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FileChoice {
    /// Id from the probe.
    pub id: String,
    /// The role (`cu.top`, `mask.bottom`, `drill`, `ignore` …).
    pub role: String,
}

/// Reads one file of a selection (`archive.zip::entry` for archives).
fn read_file(id: &str) -> Result<(String, String), EngineError> {
    let error =
        |e: &dyn std::fmt::Display| EngineError::invalid_params(format!("cannot read {id}: {e}"));
    if let Some((archive, entry)) = id.split_once(ENTRY) {
        let file = std::fs::File::open(archive).map_err(|e| error(&e))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| error(&e))?;
        let mut item = zip.by_name(entry).map_err(|e| error(&e))?;
        let mut bytes = Vec::new();
        (&mut item)
            .take(MAX_FILE)
            .read_to_end(&mut bytes)
            .map_err(|e| error(&e))?;
        let name = Path::new(entry)
            .file_name()
            .map_or_else(|| entry.to_owned(), |n| n.to_string_lossy().into_owned());
        return Ok((name, String::from_utf8_lossy(&bytes).into_owned()));
    }
    let path = Path::new(id);
    let size = std::fs::metadata(path).map_err(|e| error(&e))?.len();
    if size > MAX_FILE {
        return Err(EngineError::invalid_params(format!("{id} is too large")));
    }
    let bytes = std::fs::read(path).map_err(|e| error(&e))?;
    let name = path
        .file_name()
        .map_or_else(|| id.to_owned(), |n| n.to_string_lossy().into_owned());
    Ok((name, String::from_utf8_lossy(&bytes).into_owned()))
}

fn kind_of(role: Role, text: &str) -> &'static str {
    match role {
        Role::Netlist => "netlist",
        Role::Drill => "drill",
        Role::Ignore => match ew_output::read::detect(text) {
            Some(ew_output::read::FileKind::Gerber) => "gerber",
            Some(ew_output::read::FileKind::Excellon) => "drill",
            None => "other",
        },
        _ => "gerber",
    }
}

fn probed(id: String, name: String, text: &str) -> ProbedFile {
    let role = gerber_board::classify(&name, text);
    let function = text
        .find("%TF.FileFunction,")
        .map(|i| &text[i + 17..])
        .and_then(|rest| rest.split('*').next())
        .or_else(|| {
            text.find("#@! TF.FileFunction,")
                .map(|i| &text[i + 20..])
                .and_then(|rest| rest.lines().next())
        })
        .map(|f| f.trim().to_owned());
    ProbedFile {
        kind: kind_of(role, text),
        role: role.to_string(),
        size: text.len(),
        function,
        id,
        name,
    }
}

/// Adds the files of a ZIP archive.
fn archive(path: &Path, out: &mut Vec<ProbedFile>) -> Result<(), EngineError> {
    let error = |e: &dyn std::fmt::Display| {
        EngineError::invalid_params(format!("cannot read {}: {e}", path.display()))
    };
    let file = std::fs::File::open(path).map_err(|e| error(&e))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| error(&e))?;
    let mut total = 0_u64;
    for i in 0..zip.len() {
        let mut item = zip.by_index(i).map_err(|e| error(&e))?;
        if item.is_dir() || item.size() > MAX_FILE {
            continue;
        }
        let Ok(entry) = item.name().map(std::borrow::Cow::into_owned) else {
            continue;
        };
        let name = Path::new(&entry)
            .file_name()
            .map_or_else(|| entry.clone(), |n| n.to_string_lossy().into_owned());
        if name.starts_with('.') || entry.starts_with("__MACOSX") {
            continue;
        }
        let mut bytes = Vec::new();
        (&mut item)
            .take(MAX_FILE)
            .read_to_end(&mut bytes)
            .map_err(|e| error(&e))?;
        total += bytes.len() as u64;
        if total > MAX_ARCHIVE {
            return Err(EngineError::invalid_params(format!(
                "{} holds too much data",
                path.display()
            )));
        }
        let text = String::from_utf8_lossy(&bytes);
        out.push(probed(
            format!("{}{ENTRY}{entry}", path.display()),
            name,
            &text,
        ));
    }
    Ok(())
}

/// The files of the chosen paths (files, folders, ZIP archives) with the
/// role each one probably has.
///
/// # Errors
///
/// When a path cannot be read.
pub fn probe(paths: &[PathBuf]) -> Result<Probe, EngineError> {
    let mut files: Vec<ProbedFile> = Vec::new();
    let add_file = |path: &Path, files: &mut Vec<ProbedFile>| -> Result<(), EngineError> {
        let is_zip = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
        if is_zip {
            return archive(path, files);
        }
        let id = path.display().to_string();
        let (name, text) = read_file(&id)?;
        files.push(probed(id, name, &text));
        Ok(())
    };
    for path in paths {
        if path.is_dir() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
                .map_err(|e| {
                    EngineError::invalid_params(format!("cannot read {}: {e}", path.display()))
                })?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    !p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with('.'))
                })
                .collect();
            entries.sort();
            for entry in entries {
                add_file(&entry, &mut files)?;
            }
        } else {
            add_file(path, &mut files)?;
        }
    }
    let order = |role: &str| -> (usize, String) {
        match role.parse::<Role>() {
            Ok(Role::Copper(gerber_board::Position::Top)) => (0, String::new()),
            Ok(Role::Copper(gerber_board::Position::Inner(n))) => (1, format!("{n:03}")),
            Ok(Role::Copper(gerber_board::Position::Bottom)) => (2, String::new()),
            Ok(Role::Mask(_) | Role::Paste(_) | Role::Silk(_)) => (3, role.to_owned()),
            Ok(Role::Outline) => (4, String::new()),
            Ok(Role::Drill) => (5, String::new()),
            Ok(Role::Netlist) => (6, String::new()),
            _ => (7, String::new()),
        }
    };
    files.sort_by(|a, b| {
        order(&a.role)
            .cmp(&order(&b.role))
            .then(a.name.cmp(&b.name))
    });
    let inner = files
        .iter()
        .filter_map(|f| match f.role.parse::<Role>() {
            Ok(Role::Copper(gerber_board::Position::Inner(n))) => Some(n),
            _ => None,
        })
        .max()
        .unwrap_or(0)
        .max(4);
    let name = paths
        .first()
        .map(|p| {
            let stem = if p.is_dir() {
                p.file_name()
            } else {
                p.file_stem()
            };
            stem.map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .map(|stem| clean_name(&stem))
        .unwrap_or_default();
    Ok(Probe {
        files,
        roles: gerber_board::roles(inner),
        name,
    })
}

/// A project name from a file name: without layer suffixes like `-F_Cu`.
fn clean_name(stem: &str) -> String {
    let mut name = stem.to_owned();
    for suffix in [
        "-F_Cu", "-B_Cu", "_F_Cu", "-gerber", "_gerber", "-gerbers", "_gerbers", "-Gerber",
        "_Gerber",
    ] {
        if let Some(rest) = name.strip_suffix(suffix) {
            name = rest.to_owned();
        }
    }
    let name = name.trim().to_owned();
    if name.is_empty() {
        "Gerber board".to_owned()
    } else {
        name
    }
}

/// Builds the board of the chosen files.
///
/// # Errors
///
/// When a file cannot be read, a role is unknown or no file has copper.
pub fn build(files: &[FileChoice], name: &str) -> Result<Built, EngineError> {
    let mut sources = Vec::new();
    for file in files {
        let role: Role = file.role.parse().map_err(EngineError::invalid_params)?;
        if role == Role::Ignore {
            continue;
        }
        let (file_name, text) = read_file(&file.id)?;
        sources.push(Source {
            name: file_name,
            role,
            text,
        });
    }
    gerber_board::build(&sources, name).map_err(EngineError::invalid_params)
}

/// A new project with the built board as its board.
///
/// # Errors
///
/// When the project name is not valid.
pub fn project(built: Built, name: &str, names: DocumentNames) -> Result<Project, EngineError> {
    let mut project = templates::build(&NewProject {
        name: name.to_owned(),
        template: "board-2l".to_owned(),
        board: None,
        units: Units::default(),
        names,
    })?;
    let board = project.documents.values_mut().find_map(|doc| match doc {
        Document::Pcb(pcb) => Some(pcb),
        _ => None,
    });
    if let Some(pcb) = board {
        let mut new = built.pcb;
        new.id = pcb.id;
        new.name.clone_from(&pcb.name);
        *pcb = new;
    }
    Ok(project)
}

/// The import report as Markdown.
#[must_use]
pub fn report(summary: &Summary, files: &[FileChoice]) -> String {
    use std::fmt::Write as _;
    let mut out =
        String::from("# Gerber import\n\n## Files\n\n| File | Used as |\n| --- | --- |\n");
    for file in files {
        let name = file
            .id
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(&file.id)
            .rsplit(ENTRY)
            .next()
            .unwrap_or(&file.id);
        let _ = writeln!(out, "| {name} | {} |", file.role);
    }
    let _ = write!(
        out,
        "\n## Board\n\n- Copper layers: {}\n- Tracks: {}\n- Vias: {}\n- Pads: {} ({} parts, {} single pads)\n- Zones: {}\n- Nets: {} ({} named in the files)\n- Drawings: {}\n- Holes: {}\n",
        summary.layers,
        summary.tracks,
        summary.vias,
        summary.pads,
        summary.parts,
        summary.loose_pads,
        summary.zones,
        summary.nets,
        summary.named_nets,
        summary.drawings,
        summary.holes
    );
    if !summary.notes.is_empty() {
        out.push_str("\n## Notes\n\n");
        for note in &summary.notes {
            let _ = writeln!(out, "- {}", note_text(note.code, &note.args));
        }
    }
    out
}

/// The English text of a note of the build.
#[must_use]
pub fn note_text(code: &str, args: &[String]) -> String {
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    match code {
        "noDrill" => {
            "No drill file: vias and through-hole pads could not be told apart from surface pads."
                .to_owned()
        }
        "noOutline" => {
            "No outline file: the outline is a rectangle 1 mm around the copper.".to_owned()
        }
        "emptyOutline" => {
            "The outline file has no lines: the outline is a rectangle 1 mm around the copper."
                .to_owned()
        }
        "oddDraws" => format!(
            "{} draws with non-round apertures became copper areas.",
            arg(0)
        ),
        "shorts" => format!(
            "{} groups of copper join nets of different names (shorts in the files): {}.",
            arg(0),
            arg(1)
        ),
        "generatedNets" => format!(
            "The files name no nets: {} nets are named after their first pad.",
            arg(0)
        ),
        "loosePads" => format!(
            "{} pads belong to no part in the files and became parts of one pad (P1, P2, …).",
            arg(0)
        ),
        "viaOpenings" => format!(
            "{} vias have openings in the solder mask; the outputs tent vias unless switched off.",
            arg(0)
        ),
        "warnings" => format!(
            "{}: {} problems were skipped while reading.",
            arg(0),
            arg(1)
        ),
        other => other.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_without_layer_suffixes() {
        assert_eq!(clean_name("blinky-F_Cu"), "blinky");
        assert_eq!(clean_name("board_gerbers"), "board");
        assert_eq!(clean_name(""), "Gerber board");
    }
}
