//! Embedded JSON Schema Draft 2020-12 validator and YAML 1.2 loader.

use std::sync::LazyLock;

use jsonschema::Validator;
use thiserror::Error;

use crate::model::Document;

/// Embedded canonical Abrufen Schema v1 JSON Schema (Draft 2020-12).
pub const SCHEMA_V1_JSON: &str = include_str!("../../../schemas/abrufen.schema.json");

static COMPILED_SCHEMA: LazyLock<Validator> = LazyLock::new(|| {
    let schema_value: serde_json::Value =
        serde_json::from_str(SCHEMA_V1_JSON).expect("embedded schema JSON must be valid");
    jsonschema::draft202012::new(&schema_value).expect("embedded Draft 2020-12 schema must compile")
});

/// Structured schema validation violation returned for `E002`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaViolation {
    /// JSON Pointer path inside the YAML document (e.g. `/cards/0/options`).
    pub instance_path: String,
    /// Human-readable validation message.
    pub message: String,
}

/// Errors returned while parsing or validating a YAML document.
#[derive(Debug, Error)]
pub enum ParseError {
    /// YAML 1.2 syntax or deserialization error (`E001`).
    #[error("invalid YAML 1.2 syntax: {0}")]
    YamlSyntax(String),
    /// One or more JSON Schema Draft 2020-12 violations (`E002`).
    #[error("document failed Abrufen Schema v1 validation ({} error(s))", .0.len())]
    SchemaViolations(Vec<SchemaViolation>),
}

/// Parses a YAML 1.2 string, validates it against `schemas/abrufen.schema.json`,
/// and deserializes it into a strongly typed [`Document`].
pub fn parse_and_validate_yaml(input: &str) -> Result<Document, ParseError> {
    let raw_value: serde_json::Value =
        serde_saphyr::from_str(input).map_err(|err| ParseError::YamlSyntax(err.to_string()))?;

    let violations: Vec<SchemaViolation> = COMPILED_SCHEMA
        .iter_errors(&raw_value)
        .map(|err| SchemaViolation {
            instance_path: err.instance_path.to_string(),
            message: err.to_string(),
        })
        .collect();

    if !violations.is_empty() {
        return Err(ParseError::SchemaViolations(violations));
    }

    serde_json::from_value(raw_value).map_err(|err| ParseError::YamlSyntax(err.to_string()))
}
