//! Version comparison: two versions of a document — the open one, its last
//! save, another file or a text (a Git revision the app read) — compared
//! object by object: what was added, removed and changed, with the area of
//! each object for the view.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use ew_model::document::{Document, DocumentKind};
use ew_model::id::Id;
use ew_model::project::Project;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::EngineError;
use crate::session::Session;

/// One version of a document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Source {
    /// The open document with its unsaved changes.
    #[default]
    Current,
    /// The document as last saved.
    Saved,
    /// Another file of the same kind.
    File {
        /// Its path.
        path: PathBuf,
    },
    /// The content of a file (for example a Git revision).
    Text {
        /// The file content.
        text: String,
        /// What it is, for the reply.
        #[serde(default)]
        label: Option<String>,
    },
}

/// What a version is, in the reply.
fn describe(source: &Source) -> Value {
    match source {
        Source::Current => serde_json::json!({"kind": "current"}),
        Source::Saved => serde_json::json!({"kind": "saved"}),
        Source::File { path } => serde_json::json!({"kind": "file", "path": path}),
        Source::Text { label, .. } => serde_json::json!({"kind": "text", "label": label}),
    }
}

fn parse(path: &Path, kind: DocumentKind, text: &str) -> Result<Document, EngineError> {
    ew_format::codec::decode_document(path, kind, text)
        .map(|decoded| decoded.value)
        .map_err(|error| EngineError::invalid_params(format!("{}: {error}", path.display())))
}

/// Reads a version of a document of the open project.
///
/// # Errors
///
/// When the document does not exist or the version cannot be read.
pub fn load(session: &Session, doc: Id, source: &Source) -> Result<Document, EngineError> {
    let project = session.project();
    let current = project
        .document(doc)
        .ok_or_else(|| EngineError::not_found(format!("no document {doc}")))?;
    let kind = current.kind();
    match source {
        Source::Current => Ok(current.clone()),
        Source::Saved => {
            let reference = project
                .reference(doc)
                .ok_or_else(|| EngineError::not_found(format!("no document {doc}")))?;
            let path = ew_format::store::resolve(session.root(), &reference.path);
            match std::fs::read_to_string(&path) {
                Ok(text) => parse(&path, kind, &text),
                // Never saved: the saved version is empty.
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    Ok(empty_like(current))
                }
                Err(error) => Err(EngineError::invalid_params(format!(
                    "cannot read {}: {error}",
                    path.display()
                ))),
            }
        }
        Source::File { path } => {
            let text = std::fs::read_to_string(path).map_err(|error| {
                EngineError::invalid_params(format!("cannot read {}: {error}", path.display()))
            })?;
            parse(path, kind, &text)
        }
        Source::Text { text, label } => {
            let name = label.clone().unwrap_or_else(|| "revision".to_owned());
            parse(Path::new(&name), kind, text)
        }
    }
}

/// A document of the same kind without content.
fn empty_like(document: &Document) -> Document {
    let mut object = fields(document);
    for v in object.values_mut() {
        if is_collection(v) {
            *v = Value::Array(Vec::new());
        }
    }
    let value = Value::Object(object);
    let rebuilt = match document {
        Document::Schematic(_) => serde_json::from_value(value).map(Document::Schematic),
        Document::Pcb(_) => serde_json::from_value(value).map(Document::Pcb),
        Document::Library(_) => serde_json::from_value(value).map(Document::Library),
        Document::Rules(_) => serde_json::from_value(value).map(Document::Rules),
        Document::OutputJob(_) => serde_json::from_value(value).map(Document::OutputJob),
        Document::System(_) => serde_json::from_value(value).map(Document::System),
    };
    rebuilt.unwrap_or_else(|_| document.clone())
}

/// The fields of a document.
fn fields(document: &Document) -> Map<String, Value> {
    let value = match document {
        Document::Schematic(d) => serde_json::to_value(d),
        Document::Pcb(d) => serde_json::to_value(d),
        Document::Library(d) => serde_json::to_value(d),
        Document::Rules(d) => serde_json::to_value(d),
        Document::OutputJob(d) => serde_json::to_value(d),
        Document::System(d) => serde_json::to_value(d),
    };
    match value {
        Ok(Value::Object(object)) => object,
        _ => Map::new(),
    }
}

/// `true` if a value is a collection: an array of objects with ids.
fn is_collection(value: &Value) -> bool {
    value.as_array().is_some_and(|items| {
        items
            .iter()
            .all(|item| item.get("id").and_then(Value::as_str).is_some())
    })
}

/// One difference.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// `added`, `removed` or `changed`.
    pub status: &'static str,
    /// What the object is (`footprint`, `track`, `symbol`, `wire` …).
    pub kind: String,
    /// Object id.
    pub id: String,
    /// A name for the list: designator, name, text or net.
    pub label: String,
    /// The fields that changed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    /// Where it is in the newer version (`[min x, min y, max x, max y]`, nm).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<[f64; 4]>,
    /// Where it was in the older version.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_bounds: Option<[f64; 4]>,
}

/// The result of a comparison.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    /// The differences: removed, changed, added; by kind and label.
    pub entries: Vec<Entry>,
    /// Document fields that changed (name, page, stack-up …).
    pub properties: Vec<String>,
    /// Counts by status.
    pub counts: BTreeMap<&'static str, usize>,
}

/// The kind of an object from the name of its collection.
fn singular(collection: &str) -> String {
    // `busEntries` → `busEntry`, `vias` → `via`, `noConnects` → `noConnect`.
    collection.strip_suffix("ies").map_or_else(
        || {
            collection
                .strip_suffix('s')
                .unwrap_or(collection)
                .to_owned()
        },
        |stem| format!("{stem}y"),
    )
}

/// Net names of a board, by id.
fn net_names(fields: &Map<String, Value>) -> HashMap<String, String> {
    fields
        .get("nets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|net| {
            Some((
                net.get("id")?.as_str()?.to_owned(),
                net.get("name")?.as_str()?.to_owned(),
            ))
        })
        .collect()
}

fn label_of(object: &Value, nets: &HashMap<String, String>) -> String {
    for key in ["designator", "name", "text", "reference"] {
        if let Some(text) = object
            .get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        {
            return text.chars().take(60).collect();
        }
    }
    match object.get("net").and_then(Value::as_str) {
        Some(net) => nets.get(net).cloned().unwrap_or_else(|| net.to_owned()),
        None => String::new(),
    }
}

/// Compares two versions of a document.
#[must_use]
pub fn compare(base: &Document, target: &Document) -> Comparison {
    let (a, b) = (fields(base), fields(target));
    let (nets_a, nets_b) = (net_names(&a), net_names(&b));
    let mut out = Comparison::default();
    let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for key in keys {
        let (va, vb) = (a.get(key), b.get(key));
        let collection = va.is_none_or(is_collection) && vb.is_none_or(is_collection);
        let any_array = va.is_some_and(Value::is_array) || vb.is_some_and(Value::is_array);
        if !(collection && any_array) {
            if va != vb {
                out.properties.push(key.clone());
            }
            continue;
        }
        let index = |v: Option<&Value>| -> BTreeMap<String, Value> {
            v.and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|item| Some((item.get("id")?.as_str()?.to_owned(), item.clone())))
                .collect()
        };
        let (ia, ib) = (index(va), index(vb));
        let kind = singular(key);
        for (id, old) in &ia {
            match ib.get(id) {
                None => out.entries.push(Entry {
                    status: "removed",
                    kind: kind.clone(),
                    id: id.clone(),
                    label: label_of(old, &nets_a),
                    fields: Vec::new(),
                    bounds: None,
                    base_bounds: None,
                }),
                Some(new) if new != old => {
                    let mut changed: Vec<String> = Vec::new();
                    let empty = Map::new();
                    let (oa, ob) = (
                        old.as_object().unwrap_or(&empty),
                        new.as_object().unwrap_or(&empty),
                    );
                    for field in oa.keys().chain(ob.keys()) {
                        if oa.get(field) != ob.get(field) && !changed.contains(field) {
                            changed.push(field.clone());
                        }
                    }
                    changed.sort();
                    out.entries.push(Entry {
                        status: "changed",
                        kind: kind.clone(),
                        id: id.clone(),
                        label: label_of(new, &nets_b),
                        fields: changed,
                        bounds: None,
                        base_bounds: None,
                    });
                }
                Some(_) => {}
            }
        }
        for (id, new) in &ib {
            if !ia.contains_key(id) {
                out.entries.push(Entry {
                    status: "added",
                    kind: kind.clone(),
                    id: id.clone(),
                    label: label_of(new, &nets_b),
                    fields: Vec::new(),
                    bounds: None,
                    base_bounds: None,
                });
            }
        }
    }
    let rank = |s: &str| match s {
        "removed" => 0,
        "changed" => 1,
        _ => 2,
    };
    out.entries.sort_by(|x, y| {
        rank(x.status)
            .cmp(&rank(y.status))
            .then_with(|| x.kind.cmp(&y.kind))
            .then_with(|| ew_schematic::connectivity::natural_cmp(&x.label, &y.label))
            .then_with(|| x.id.cmp(&y.id))
    });
    for entry in &out.entries {
        *out.counts.entry(entry.status).or_insert(0) += 1;
    }
    for status in ["added", "removed", "changed"] {
        out.counts.entry(status).or_insert(0);
    }
    out
}

/// The project with a document replaced by another version (for scenes).
#[must_use]
pub fn with_version(project: &Project, doc: Id, mut version: Document) -> Project {
    let mut copy = project.clone();
    set_id(&mut version, doc);
    if let Some(slot) = copy.document_mut(doc) {
        *slot = version;
    }
    copy
}

/// Gives a document another id (a file of another project keeps its own).
fn set_id(document: &mut Document, id: Id) {
    match document {
        Document::Schematic(d) => d.id = id,
        Document::Pcb(d) => d.id = id,
        Document::Library(d) => d.id = id,
        Document::Rules(d) => d.id = id,
        Document::OutputJob(d) => d.id = id,
        Document::System(d) => d.id = id,
    }
}

/// The areas of the objects of a document version, by id.
fn boxes(project: &Project, doc: Id, resolve: &dyn Fn(&str) -> String) -> HashMap<u128, [f64; 4]> {
    let options = ew_scene::Options {
        resolve,
        labels: ew_scene::TitleLabels::default(),
    };
    ew_scene::build(project, doc, &options)
        .map(|scene| scene.object_boxes())
        .unwrap_or_default()
}

/// Compares two versions of a document of the open project and adds the
/// areas of the objects.
///
/// # Errors
///
/// When a version cannot be read.
pub fn compare_versions(
    session: &Session,
    doc: Id,
    base: &Source,
    target: &Source,
) -> Result<Value, EngineError> {
    let old = load(session, doc, base)?;
    let new = load(session, doc, target)?;
    let mut comparison = compare(&old, &new);
    let viewable = matches!(old.kind(), DocumentKind::Schematic | DocumentKind::Pcb);
    if viewable && !comparison.entries.is_empty() {
        let resolve = |text: &str| session.resolve_text(text, Some(doc));
        let project = session.project();
        let old_boxes = boxes(&with_version(project, doc, old), doc, &resolve);
        let new_boxes = boxes(&with_version(project, doc, new), doc, &resolve);
        for entry in &mut comparison.entries {
            let Ok(id) = entry.id.parse::<Id>() else {
                continue;
            };
            let key = id.as_u128();
            entry.bounds = new_boxes.get(&key).copied();
            entry.base_bounds = old_boxes.get(&key).copied();
            if entry.status == "changed" && entry.bounds == entry.base_bounds {
                entry.base_bounds = None;
            }
        }
    }
    Ok(serde_json::json!({
        "base": describe(base),
        "target": describe(target),
        "entries": comparison.entries,
        "properties": comparison.properties,
        "counts": comparison.counts,
    }))
}

/// Compares two document files of one kind (without a project).
///
/// # Errors
///
/// When a file cannot be read or is not a document of that kind.
pub fn compare_files(base: &Path, target: &Path) -> Result<Comparison, EngineError> {
    let kind = kind_of(target).or_else(|| kind_of(base)).ok_or_else(|| {
        EngineError::invalid_params("give a schematic (.ewsch), board (.ewpcb) or other document")
    })?;
    let read = |path: &Path| -> Result<Document, EngineError> {
        let text = std::fs::read_to_string(path).map_err(|error| {
            EngineError::invalid_params(format!("cannot read {}: {error}", path.display()))
        })?;
        parse(path, kind, &text)
    };
    Ok(compare(&read(base)?, &read(target)?))
}

/// The document kind of a file from its extension.
fn kind_of(path: &Path) -> Option<DocumentKind> {
    match path.extension()?.to_str()? {
        "ewsch" => Some(DocumentKind::Schematic),
        "ewpcb" => Some(DocumentKind::Pcb),
        "ewlib" => Some(DocumentKind::Library),
        "ewrules" => Some(DocumentKind::Rules),
        "ewout" => Some(DocumentKind::OutputJob),
        "ewsys" => Some(DocumentKind::System),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_from_collections() {
        assert_eq!(singular("footprints"), "footprint");
        assert_eq!(singular("vias"), "via");
        assert_eq!(singular("busEntries"), "busEntry");
        assert_eq!(singular("mechanical"), "mechanical");
    }
}
