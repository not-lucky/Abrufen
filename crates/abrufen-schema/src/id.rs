//! Validated logical identifier newtypes for Abrufen Schema v1.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Deserializer};
use thiserror::Error;

fn is_valid_logical_id(s: &str) -> bool {
    let bytes = s.as_bytes();
    matches!(bytes.first(), Some(b) if b.is_ascii_lowercase() || b.is_ascii_digit())
        && bytes.iter().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}

fn is_valid_local_card_id(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn is_valid_tag(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':' | b'.' | b'-'))
}

/// Error returned when parsing a validated identifier fails.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum IdParseError {
    /// Logical topic identifier did not match `^[a-z0-9][a-z0-9._-]*$`.
    #[error("invalid logical topic id '{0}': must match ^[a-z0-9][a-z0-9._-]*$")]
    InvalidLogicalId(String),
    /// Local card identifier did not match `^[a-zA-Z0-9_.-]+$`.
    #[error("invalid local card id '{0}': must match ^[a-zA-Z0-9_.-]+$")]
    InvalidLocalCardId(String),
    /// Tag did not match `^[a-zA-Z0-9_:.-]+$`.
    #[error("invalid tag '{0}': must match ^[a-zA-Z0-9_:.-]+$")]
    InvalidTag(String),
}

/// Globally unique, path-independent topic identifier (e.g. `go.goroutines`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LogicalId(String);

impl LogicalId {
    /// Creates a new [`LogicalId`] after validating format invariants.
    pub fn try_new(value: impl Into<String>) -> Result<Self, IdParseError> {
        let s = value.into();
        if is_valid_logical_id(&s) {
            Ok(Self(s))
        } else {
            Err(IdParseError::InvalidLogicalId(s))
        }
    }

    /// Returns the underlying identifier string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for LogicalId {
    type Err = IdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_new(s)
    }
}

impl fmt::Display for LogicalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for LogicalId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::try_new(raw).map_err(serde::de::Error::custom)
    }
}

/// Topic-scoped card identifier (e.g. `mcq-initial-stack`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalCardId(String);

impl LocalCardId {
    /// Creates a new [`LocalCardId`] after validating format invariants.
    pub fn try_new(value: impl Into<String>) -> Result<Self, IdParseError> {
        let s = value.into();
        if is_valid_local_card_id(&s) {
            Ok(Self(s))
        } else {
            Err(IdParseError::InvalidLocalCardId(s))
        }
    }

    /// Derives a fallback index-based card id (`card-{index}`) for cards omitting `id`.
    #[must_use]
    pub fn fallback_for_index(index: usize) -> Self {
        Self(format!("card-{index}"))
    }

    /// Returns the underlying identifier string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for LocalCardId {
    type Err = IdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_new(s)
    }
}

impl fmt::Display for LocalCardId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for LocalCardId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::try_new(raw).map_err(serde::de::Error::custom)
    }
}

/// Validated Anki-compatible tag (no whitespace; supports `::` namespaces).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tag(String);

impl Tag {
    /// Creates a new [`Tag`] after validating format invariants.
    pub fn try_new(value: impl Into<String>) -> Result<Self, IdParseError> {
        let s = value.into();
        if is_valid_tag(&s) {
            Ok(Self(s))
        } else {
            Err(IdParseError::InvalidTag(s))
        }
    }

    /// Normalizes a free-form label into a valid tag segment (lowercased, spaces to `-`).
    #[must_use]
    pub fn normalize_segment(raw: &str) -> String {
        raw.trim()
            .to_lowercase()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':') {
                    c
                } else {
                    '-'
                }
            })
            .collect()
    }

    /// Returns the underlying tag string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl FromStr for Tag {
    type Err = IdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_new(s)
    }
}

impl fmt::Display for Tag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Tag {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::try_new(raw).map_err(serde::de::Error::custom)
    }
}

/// Canonical globally unique note key (`<topic.id>::<card.id>[::<facet>]`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CanonicalKey(String);

impl CanonicalKey {
    /// Builds a canonical key for a single-note card.
    #[must_use]
    pub fn new(topic_id: &LogicalId, card_id: &LocalCardId) -> Self {
        Self(format!("{topic_id}::{card_id}"))
    }

    /// Builds a canonical key for a multi-note card facet (e.g. `leetcode` facets).
    #[must_use]
    pub fn with_facet(topic_id: &LogicalId, card_id: &LocalCardId, facet: &str) -> Self {
        Self(format!("{topic_id}::{card_id}::{facet}"))
    }

    /// Returns the underlying canonical key string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CanonicalKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
