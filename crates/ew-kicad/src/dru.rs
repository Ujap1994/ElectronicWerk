//! KiCad custom design rules (`.kicad_dru`) as custom rules of the
//! ElectronicWerk rule language.
//!
//! The two languages are close: `A.NetName == '*VCC'` becomes
//! `A.net == '*VCC'`, `A.Type == 'Via'` becomes `A.type == 'via'`,
//! `A.intersectsCourtyard('U1')` stays. Constraints map to the custom rule
//! constraints (`track_width`, `clearance`, `hole_size`, `via_diameter`,
//! `annular_width`, `hole_to_hole`, `edge_clearance`, `creepage`). A rule
//! that uses anything else is left out with a note, and so is a constraint
//! without a counterpart.

use ew_model::rules::{CustomRule, RuleConstraints};
use ew_model::units::Nm;

use crate::sexpr::{Sexp, parse};

/// The rules of a `.kicad_dru` file that translate, and a note for every
/// rule that does not (or only in part).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Translated {
    /// The custom rules, in the order of the file (later rules win, as in
    /// KiCad).
    pub rules: Vec<CustomRule>,
    /// What was left out, in English.
    pub notes: Vec<String>,
}

/// Translates the custom rules of a `.kicad_dru` file.
#[must_use]
pub fn read(text: &str) -> Translated {
    let mut out = Translated::default();
    // Comment lines start with `#`; the file holds several expressions.
    let body: String = text
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    let wrapped = format!("(rules\n{body}\n)");
    let root = match parse(&wrapped) {
        Ok(root) => root,
        Err(error) => {
            out.notes
                .push(format!("the custom rules could not be read: {error}"));
            return out;
        }
    };
    for rule in root.all("rule") {
        let name = rule.arg(0).unwrap_or("rule").to_owned();
        match translate(rule, &name) {
            Ok((custom, notes)) => {
                out.notes.extend(notes);
                out.rules.push(custom);
            }
            Err(reason) => out
                .notes
                .push(format!("“{name}” is not imported: {reason}")),
        }
    }
    out
}

fn translate(rule: &Sexp<'_>, name: &str) -> Result<(CustomRule, Vec<String>), String> {
    let mut notes = Vec::new();
    let mut parts = Vec::new();
    if let Some(text) = rule.value("condition") {
        let text = condition(text)?;
        if !text.is_empty() {
            parts.push(text);
        }
    }
    if let Some(layer) = rule.value("layer") {
        parts.push(layer_condition(layer)?);
    }
    let condition = match parts.len() {
        0 => String::new(),
        1 => parts.remove(0),
        _ => parts
            .iter()
            .map(|p| format!("({p})"))
            .collect::<Vec<_>>()
            .join(" && "),
    };
    let mut constraints = RuleConstraints::default();
    let mut any = false;
    for constraint in rule.all("constraint") {
        let kind = constraint.arg(0).unwrap_or_default();
        let min = constraint.value("min").map(length).transpose()?;
        let opt = constraint.value("opt").map(length).transpose()?;
        let max = constraint.value("max").map(length).transpose()?;
        let taken = match kind {
            "track_width" => {
                constraints.track_width_min = min;
                constraints.track_width = opt;
                constraints.track_width_max = max;
                true
            }
            "clearance" => set(&mut constraints.clearance, min),
            "hole_size" => set(&mut constraints.hole_min, min),
            "via_diameter" => set(&mut constraints.via_diameter_min, min),
            "annular_width" => set(&mut constraints.annular_ring_min, min),
            "hole_to_hole" => set(&mut constraints.hole_to_hole_min, min),
            "edge_clearance" => set(&mut constraints.edge_clearance, min),
            "creepage" => set(&mut constraints.creepage, min),
            _ => false,
        };
        if taken {
            any = true;
        } else {
            notes.push(format!(
                "“{name}”: the constraint {kind} has no counterpart and is left out"
            ));
        }
    }
    if !any {
        return Err("none of its constraints has a counterpart".to_owned());
    }
    let severity = rule.value("severity").unwrap_or("error");
    if severity == "warning" {
        notes.push(format!(
            "“{name}”: KiCad reports it as a warning; the check reports what it finds with the severity of the check"
        ));
    }
    Ok((
        CustomRule {
            name: name.to_owned(),
            enabled: severity != "ignore",
            condition,
            constraints,
        },
        notes,
    ))
}

fn set(slot: &mut Option<Nm>, value: Option<Nm>) -> bool {
    *slot = value;
    value.is_some()
}

/// `0.3mm`, `12mil`, `0.3` (millimetres) in nanometres.
fn length(text: &str) -> Result<Nm, String> {
    let text = text.trim();
    let (number, factor) = if let Some(n) = text.strip_suffix("mm") {
        (n, 1e6)
    } else if let Some(n) = text.strip_suffix("mil") {
        (n, 25_400.0)
    } else if let Some(n) = text.strip_suffix("um") {
        (n, 1e3)
    } else if let Some(n) = text.strip_suffix("in") {
        (n, 25.4e6)
    } else {
        (text, 1e6)
    };
    let value: f64 = number
        .trim()
        .parse()
        .map_err(|_| format!("the length {text} is not a number"))?;
    if !value.is_finite() || (value * factor).abs() > crate::common::LIMIT_MM * 1e6 {
        return Err(format!("the length {text} is out of range"));
    }
    #[allow(clippy::cast_possible_truncation, reason = "board lengths fit i64")]
    Ok((value * factor).round() as Nm)
}

/// The `(layer …)` clause of a rule as a condition.
fn layer_condition(layer: &str) -> Result<String, String> {
    Ok(match layer {
        "outer" => "A.layer == 'cu.top' || A.layer == 'cu.bottom'".to_owned(),
        "inner" => "A.layer == 'cu.in*'".to_owned(),
        name => format!("A.layer == '{}'", copper_layer(name)?),
    })
}

/// A KiCad copper layer name as ours.
fn copper_layer(name: &str) -> Result<String, String> {
    match name {
        "F.Cu" => Ok("cu.top".to_owned()),
        "B.Cu" => Ok("cu.bottom".to_owned()),
        "*.Cu" => Ok("cu.*".to_owned()),
        _ => name
            .strip_prefix("In")
            .and_then(|rest| rest.strip_suffix(".Cu"))
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit() || c == '*'))
            .map(|n| format!("cu.in{n}"))
            .ok_or_else(|| format!("the layer {name} is not a copper layer")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Type,
    Layer,
}

/// A KiCad rule condition in the ElectronicWerk rule language.
fn condition(text: &str) -> Result<String, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    // The kind of the property last compared: its string values translate.
    let mut kind = Kind::Plain;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            out.push(' ');
            i += 1;
        } else if c == '\'' || c == '"' {
            let end = (i + 1..chars.len())
                .find(|&j| chars[j] == c)
                .ok_or("a string is not closed")?;
            let value: String = chars[i + 1..end].iter().collect();
            let value = match kind {
                Kind::Plain => value,
                Kind::Type => item_type(&value)?,
                Kind::Layer => copper_layer(&value)?,
            };
            out.push('\'');
            out.push_str(&value);
            out.push('\'');
            i = end + 1;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if i < chars.len() && chars[i] == '.' && matches!(word.as_str(), "A" | "B") {
                i += 1;
                let start = i;
                while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let prop: String = chars[start..i].iter().collect();
                let call = chars[i..].iter().find(|c| !c.is_whitespace()) == Some(&'(');
                let (ours, next) = property(&prop, call)?;
                out.push_str(&word);
                out.push('.');
                out.push_str(ours);
                kind = next;
            } else if ["mm", "mil", "um", "in"].contains(&word.as_str())
                && out.ends_with(|c: char| c.is_ascii_digit())
            {
                // The unit of a number (`0.3mm`).
                out.push_str(&word);
            } else if word == "true" || word == "false" {
                out.push_str(&word);
            } else {
                return Err(format!("`{word}` has no counterpart"));
            }
        } else if c.is_ascii_digit() || c == '.' {
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                out.push(chars[i]);
                i += 1;
            }
        } else {
            let two: String = chars[i..chars.len().min(i + 2)].iter().collect();
            if ["==", "!=", "<=", ">=", "&&", "||"].contains(&two.as_str()) {
                if two == "&&" || two == "||" {
                    kind = Kind::Plain;
                }
                out.push_str(&two);
                i += 2;
            } else if "!<>(),".contains(c) {
                // A function argument or a group ends the comparison.
                if c == ')' {
                    kind = Kind::Plain;
                }
                out.push(c);
                i += 1;
            } else {
                return Err(format!("`{c}` has no counterpart"));
            }
        }
    }
    Ok(out.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// A KiCad property or function as ours, and the kind of its values.
fn property(name: &str, call: bool) -> Result<(&'static str, Kind), String> {
    let key: String = name
        .chars()
        .filter(|c| *c != '_')
        .flat_map(char::to_lowercase)
        .collect();
    if call {
        return match key.as_str() {
            "intersectscourtyard"
            | "insidecourtyard"
            | "intersectsfrontcourtyard"
            | "intersectsbackcourtyard" => Ok(("intersectsCourtyard", Kind::Plain)),
            "insidearea" | "intersectsarea" | "enclosedbyarea" => Ok(("insideZone", Kind::Plain)),
            _ => Err(format!("the function {name}() has no counterpart")),
        };
    }
    Ok(match key.as_str() {
        "netname" | "net" => ("net", Kind::Plain),
        "netclass" => ("netclass", Kind::Plain),
        "type" => ("type", Kind::Type),
        "layer" => ("layer", Kind::Layer),
        "reference" => ("designator", Kind::Plain),
        "librarylink" => ("footprint", Kind::Plain),
        "width" | "trackwidth" => ("width", Kind::Plain),
        "padnumber" => ("pad", Kind::Plain),
        "holesize" | "holesizex" | "drill" => ("drill", Kind::Plain),
        "viadiameter" | "padsizex" => ("diameter", Kind::Plain),
        _ => return Err(format!("the property {name} has no counterpart")),
    })
}

/// A KiCad item type as ours.
fn item_type(value: &str) -> Result<String, String> {
    match value.to_ascii_lowercase().as_str() {
        "track" | "arc" => Ok("track".to_owned()),
        "via" => Ok("via".to_owned()),
        "pad" => Ok("pad".to_owned()),
        "zone" => Ok("zone".to_owned()),
        _ => Err(format!("the item type {value} has no counterpart")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ew_model::units::mm;

    #[test]
    fn rules_translate_into_the_rule_language() {
        let text = r#"(version 1)
# A comment.
(rule "Supply"
  (severity error)
  (condition "(A.NetName == '*+12V' || A.NetName == '*HS_VS') && !A.intersectsCourtyard('D201')")
  (constraint track_width (min 0.3mm)))
(rule "Vias"
  (layer outer)
  (condition "A.Type == 'Via' && A.Net_Class == 'Power'")
  (constraint via_diameter (min 0.8mm))
  (constraint hole_size (min 0.4mm)))
(rule "Quiet" (severity ignore) (condition "A.Layer == 'In1.Cu'") (constraint clearance (min 8mil)))
(rule "Pairs" (condition "A.inDiffPair('USB*')") (constraint diff_pair_gap (min 0.2mm)))
(rule "Mixed" (constraint clearance (min 0.2mm)) (constraint length (max 50mm)))
"#;
        let out = read(text);
        assert_eq!(out.rules.len(), 4, "{out:#?}");
        let supply = &out.rules[0];
        assert_eq!(supply.name, "Supply");
        assert!(supply.enabled);
        assert_eq!(
            supply.condition,
            "(A.net == '*+12V' || A.net == '*HS_VS') && !A.intersectsCourtyard('D201')"
        );
        assert_eq!(supply.constraints.track_width_min, Some(mm(3) / 10));
        let vias = &out.rules[1];
        assert_eq!(
            vias.condition,
            "(A.type == 'via' && A.netclass == 'Power') && (A.layer == 'cu.top' || A.layer == 'cu.bottom')"
        );
        assert_eq!(vias.constraints.via_diameter_min, Some(800_000));
        assert_eq!(vias.constraints.hole_min, Some(400_000));
        let quiet = &out.rules[2];
        assert!(!quiet.enabled);
        assert_eq!(quiet.condition, "A.layer == 'cu.in1'");
        assert_eq!(quiet.constraints.clearance, Some(203_200));
        let mixed = &out.rules[3];
        assert_eq!(mixed.condition, "");
        assert_eq!(mixed.constraints.clearance, Some(200_000));
        assert_eq!(out.notes.len(), 2, "{:#?}", out.notes);
        assert!(out.notes[0].contains("Pairs") && out.notes[0].contains("inDiffPair"));
        assert!(out.notes[1].contains("length"));
    }
}
