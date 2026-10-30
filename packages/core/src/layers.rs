//! A repository's layers (docs/pulls.md, §3.1): its admins' names for where a file sits, in the
//! order a pull request's changed files are read ("Schema", then "Models", … then "UI"), each
//! with a description saying which files it holds. Claude places each changed file in one of
//! them and orders the files within each; whatever fits none goes to [`OTHER`], always last.
//!
//! The API keeps them in that order (api/src/repositories.rs) and the desktop reads them; the
//! rules here are pure, so both read a list the same way: [`tidied`] trims what an admin typed,
//! [`check_layers`] says why a list won't do.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most layers a repository has: more stops being an order a reader keeps in mind.
pub const MAX_LAYERS: usize = 12;

/// The longest name, in characters: a heading over its files ("Schema · 2 files").
pub const MAX_NAME_CHARS: usize = 40;

/// The longest description, in characters: which files it holds, for Claude to place them.
pub const MAX_DESCRIPTION_CHARS: usize = 300;

/// The layer after the repository's own, for what fits none of them (docs, CI, a lock file):
/// never one of its own names, whatever the case.
pub const OTHER: &str = "Other";

/// One layer. In JSON: `{ "name": "Schema", "description": "SQL migrations under api/migrations" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Layer {
    /// One line, 1 to 40 characters, unique in the repository whatever its case: "Schema".
    pub name: String,
    /// Which files it holds, 1 to 300 characters: "SQL migrations under api/migrations".
    pub description: String,
}

/// A repository's layers, in the order its changed files are read: `{ "layers": [ … ] }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Layers {
    pub layers: Vec<Layer>,
}

/// `layers` as kept: each name and description trimmed, in the same order.
///
///   [{ " Schema ", " SQL migrations " }] → [{ "Schema", "SQL migrations" }]
pub fn tidied(layers: &[Layer]) -> Vec<Layer> {
    layers
        .iter()
        .map(|layer| Layer {
            name: layer.name.trim().to_string(),
            description: layer.description.trim().to_string(),
        })
        .collect()
}

/// Why `layers` (already [`tidied`]) can't be a repository's, or `None` when they can. The first
/// problem found is said, naming the layer when it is one's.
///
/// | layers                                   | result                                         |
/// | ---------------------------------------- | ---------------------------------------------- |
/// | none, or Schema, Models, UI               | `None`                                         |
/// | 13 layers                                | "a repository has at most 12 layers"           |
/// | a name `""`                              | "each layer needs a name"                      |
/// | a name of 41 characters                  | "the layer \"…\"'s name is at most 40 characters" |
/// | a name over two lines                    | "the layer \"Sch…\"'s name is one line"        |
/// | `Other`, `other`                         | "\"Other\" is kept for what fits no layer; …"  |
/// | Schema and `schema`                      | "two layers are named \"schema\"; …"           |
/// | a description `""` or of 301 characters  | "the layer \"Schema\" needs a description of …" |
pub fn check_layers(layers: &[Layer]) -> Option<String> {
    if layers.len() > MAX_LAYERS {
        return Some(format!("a repository has at most {MAX_LAYERS} layers"));
    }

    // Each layer on its own: a name, one line, not too long, not Other's; a description.
    for layer in layers {
        if let Some(problem) = layer_problem(layer) {
            return Some(problem);
        }
    }

    // Two of one name, whatever their case: the second found is named.
    for (index, layer) in layers.iter().enumerate() {
        let taken = layers[..index]
            .iter()
            .any(|before| before.name.eq_ignore_ascii_case(&layer.name));
        if taken {
            return Some(format!(
                "two layers are named \"{}\"; give each its own name",
                layer.name
            ));
        }
    }
    None
}

/// Why one layer won't do on its own, or `None`.
fn layer_problem(layer: &Layer) -> Option<String> {
    let Layer { name, description } = layer;
    if name.is_empty() {
        return Some("each layer needs a name".to_string());
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Some(format!(
            "the layer \"{name}\"'s name is at most {MAX_NAME_CHARS} characters"
        ));
    }
    if name.contains(['\n', '\r']) {
        return Some(format!(
            "the layer \"{}\"'s name is one line",
            first_line(name)
        ));
    }
    if name.eq_ignore_ascii_case(OTHER) {
        return Some(format!(
            "\"{OTHER}\" is kept for what fits no layer; name the layer otherwise"
        ));
    }
    let length = description.chars().count();
    if length == 0 || length > MAX_DESCRIPTION_CHARS {
        return Some(format!(
            "the layer \"{name}\" needs a description of 1 to {MAX_DESCRIPTION_CHARS} characters: \
             which files it holds"
        ));
    }
    None
}

/// A name's first line, for a problem to name it: "Sch\nema" → "Sch".
fn first_line(name: &str) -> &str {
    name.lines().next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(name: &str, description: &str) -> Layer {
        Layer {
            name: name.to_string(),
            description: description.to_string(),
        }
    }

    #[test]
    fn keeps_named_and_described_layers_in_their_order() {
        let layers = [
            layer("Schema", "SQL migrations under api/migrations"),
            layer("Models", "Queries under api/src/models"),
            layer("UI", &"é".repeat(MAX_DESCRIPTION_CHARS)),
        ];

        assert_eq!(check_layers(&layers), None);
        assert_eq!(check_layers(&[]), None, "none at all, every file in Other");
    }

    #[test]
    fn trims_what_an_admin_typed() {
        let tidy = tidied(&[layer("  Schema ", "\n SQL migrations  ")]);

        assert_eq!(tidy, [layer("Schema", "SQL migrations")]);
    }

    #[test]
    fn refuses_layers_it_cannot_keep() {
        let many: Vec<Layer> = (0..=MAX_LAYERS)
            .map(|n| layer(&format!("L{n}"), "x"))
            .collect();
        let problem = |layers: &[Layer]| check_layers(layers).unwrap();

        assert_eq!(problem(&many), "a repository has at most 12 layers");
        assert_eq!(problem(&[layer("", "x")]), "each layer needs a name");
        assert!(problem(&[layer(&"x".repeat(41), "x")]).ends_with("is at most 40 characters"));
        assert_eq!(
            problem(&[layer("Sch\nema", "x")]),
            "the layer \"Sch\"'s name is one line"
        );
        assert!(problem(&[layer("other", "x")]).starts_with("\"Other\" is kept"));
        assert_eq!(
            problem(&[layer("Schema", "x"), layer("schema", "y")]),
            "two layers are named \"schema\"; give each its own name"
        );
        assert!(problem(&[layer("Schema", "")]).starts_with("the layer \"Schema\" needs"));
        assert!(problem(&[layer("Schema", &"x".repeat(301))]).contains("1 to 300"));
    }
}
