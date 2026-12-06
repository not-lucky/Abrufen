//! Deterministic deck tree discovery, `_deck.yaml` inheritance, and card resolution.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use ignore::WalkBuilder;
use rayon::prelude::*;
use thiserror::Error;

use crate::id::{CanonicalKey, LocalCardId, Tag};
use crate::model::{
    AutoTagsConfig, BuildConfig, CardPayload, CardStatus, CardType, ContentFormat, Defaults,
    Document, FileKind, LeetCodeFacet, LoadedTopic, McqSelection, RawCard, ResolvedCard, Stack,
};
use crate::validate::{ParseError, parse_and_validate_yaml};

/// Controls whether single-file builds walk upward for ancestor `_deck.yaml` files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiscoveryMode {
    /// Walk upward to discover ancestor `_deck.yaml` files until a root boundary.
    #[default]
    InheritAncestors,
    /// Standalone single-file compilation without ancestor `_deck.yaml` discovery.
    Standalone,
}

/// Errors encountered during repository discovery or file loading.
#[derive(Debug, Error)]
pub enum DiscoveryError {
    /// I/O failure reading a file or directory.
    #[error("failed to read '{}': {source}", path.display())]
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// Input path does not exist.
    #[error("input path does not exist: '{}'", .0.display())]
    NotFound(PathBuf),
    /// YAML parsing or JSON Schema validation failure.
    #[error("validation failed in '{}': {source}", path.display())]
    Parse {
        /// Path that failed.
        path: PathBuf,
        /// Underlying parse/schema error.
        #[source]
        source: ParseError,
    },
    /// A `_deck.yaml` file was not marked `kind: directory`, or a topic file was marked `directory`.
    #[error("unexpected file kind in '{}': {detail}", path.display())]
    WrongFileKind {
        /// Offending file path.
        path: PathBuf,
        /// Human explanation.
        detail: String,
    },
}

/// Errors returned when resolving a [`RawCard`] into a strongly typed [`ResolvedCard`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ResolveError {
    /// Owning document did not contain a `topic` header.
    #[error("missing topic metadata")]
    MissingTopic,
    /// Card omitted `type` and inherited no `defaults.type`.
    #[error("missing card type (and no defaults.type inherited)")]
    MissingCardType,
    /// Card is missing a required type-specific field after inheritance.
    #[error("{card_type} card requires '{field}'")]
    MissingField {
        /// Resolved card type name.
        card_type: &'static str,
        /// Missing field name.
        field: &'static str,
    },
}

struct AncestorStep {
    dir_path: PathBuf,
    is_deck_root: bool,
    doc: Option<Document>,
}

/// Discovers and loads all topic files from one or more input paths (files or directories).
pub fn load_topics(
    inputs: &[PathBuf],
    mode: DiscoveryMode,
) -> Result<Vec<LoadedTopic>, DiscoveryError> {
    // Map canonical path -> (lexical path, optional explicit input directory root)
    let mut discovered: BTreeMap<PathBuf, (PathBuf, Option<PathBuf>)> = BTreeMap::new();

    for input in inputs {
        if !input.exists() {
            return Err(DiscoveryError::NotFound(input.clone()));
        }
        if input.is_file() {
            let key = fs::canonicalize(input).unwrap_or_else(|_| input.clone());
            discovered
                .entry(key)
                .or_insert_with(|| (input.clone(), None));
        } else if input.is_dir() {
            let input_root = fs::canonicalize(input).unwrap_or_else(|_| input.clone());
            let mut walker = WalkBuilder::new(input);
            walker
                .hidden(true)
                .git_ignore(true)
                .add_custom_ignore_filename(".abrufenignore")
                .follow_links(false);

            for entry in walker.build().flatten() {
                let path = entry.path();
                if !path.is_file() || !is_topic_yaml(path) {
                    continue;
                }
                let key = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
                discovered
                    .entry(key)
                    .or_insert_with(|| (path.to_path_buf(), Some(input_root.clone())));
            }
        }
    }

    // Sort deterministically by lexical path before parallel parsing.
    let mut ordered_inputs: Vec<(PathBuf, Option<PathBuf>)> = discovered.into_values().collect();
    ordered_inputs.sort_by(|a, b| a.0.cmp(&b.0));

    // Parse and schema-validate all topic YAML files in parallel while preserving sorted order.
    let parsed_topics: Vec<(PathBuf, Option<PathBuf>, String, Document)> = ordered_inputs
        .into_par_iter()
        .map(|(path, explicit_root)| {
            let raw_source = fs::read_to_string(&path).map_err(|source| DiscoveryError::Io {
                path: path.clone(),
                source,
            })?;
            let document =
                parse_and_validate_yaml(&raw_source).map_err(|source| DiscoveryError::Parse {
                    path: path.clone(),
                    source,
                })?;
            if document.kind != FileKind::Topic {
                return Err(DiscoveryError::WrongFileKind {
                    path,
                    detail: "expected 'kind: topic' for topic file".to_owned(),
                });
            }
            Ok((path, explicit_root, raw_source, document))
        })
        .collect::<Result<Vec<_>, DiscoveryError>>()?;

    let mut deck_cache: BTreeMap<PathBuf, Document> = BTreeMap::new();
    let mut topics = Vec::with_capacity(parsed_topics.len());

    for (path, explicit_root, raw_source, document) in parsed_topics {
        let loaded = assemble_loaded_topic(
            path,
            explicit_root.as_deref(),
            raw_source,
            document,
            mode,
            &mut deck_cache,
        )?;
        topics.push(loaded);
    }

    Ok(topics)
}

/// Resolves a single [`RawCard`] within its owning [`LoadedTopic`] into a typed [`ResolvedCard`].
///
/// Difficulty resolves in precedence order: `card.difficulty`, inherited `defaults.difficulty`,
/// then `topic.problem.difficulty`.
pub fn resolve_card(
    topic_ctx: &LoadedTopic,
    raw: &RawCard,
    index: usize,
) -> Result<ResolvedCard, ResolveError> {
    let topic = topic_ctx
        .document
        .topic
        .as_ref()
        .ok_or(ResolveError::MissingTopic)?;

    let card_type = raw
        .card_type
        .or(topic_ctx.effective_defaults.card_type)
        .ok_or(ResolveError::MissingCardType)?;

    let has_explicit_id = raw.id.is_some();
    let card_id = raw
        .id
        .clone()
        .unwrap_or_else(|| LocalCardId::fallback_for_index(index));
    let key = CanonicalKey::new(&topic.id, &card_id);

    let status = raw
        .status
        .or(topic_ctx.effective_defaults.status)
        .unwrap_or(CardStatus::Active);
    // Fall back to `topic.problem.difficulty` so LeetCode topic cards inherit `difficulty::<level>`
    // auto-tags without duplicating `defaults.difficulty`.
    let difficulty = raw
        .difficulty
        .or(topic_ctx.effective_defaults.difficulty)
        .or_else(|| topic.problem.as_ref().map(|p| p.difficulty));
    let content_format = raw
        .content_format
        .or(topic_ctx.effective_defaults.content_format)
        .unwrap_or(ContentFormat::Markdown);
    let stack = match &raw.stack {
        Some(child) => topic_ctx.effective_stack.merge(child),
        None => topic_ctx.effective_stack.clone(),
    };
    let code_language = topic_ctx
        .effective_defaults
        .code_language
        .clone()
        .or_else(|| stack.language.clone());

    let mut tags = topic_ctx.effective_tags.clone();
    tags.extend(raw.tags.iter().cloned());

    let auto_tags = topic_ctx
        .effective_build
        .auto_tags
        .clone()
        .unwrap_or_default();
    apply_auto_tags(
        &mut tags,
        &auto_tags,
        &stack,
        &raw.patterns,
        difficulty,
        card_type,
    );

    let mut sources = topic.sources.clone();
    for src in &raw.sources {
        if !sources.contains(src) {
            sources.push(src.clone());
        }
    }

    let payload = build_payload(card_type, raw, topic_ctx)?;

    Ok(ResolvedCard {
        key,
        topic_id: topic.id.clone(),
        topic_name: topic.name.clone(),
        card_id,
        has_explicit_id,
        deck_name: topic_ctx.deck_name.clone(),
        source_file: topic_ctx.path.clone(),
        card_type,
        status,
        difficulty,
        content_format,
        code_language,
        stack,
        build: topic_ctx.effective_build.clone(),
        tags,
        sources,
        media: raw.media.clone(),
        related: raw.related.clone(),
        hint: raw.hint.clone(),
        extra: raw.extra.clone(),
        payload,
    })
}

fn missing(card_type: CardType, field: &'static str) -> ResolveError {
    ResolveError::MissingField {
        card_type: card_type.as_str(),
        field,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "exhaustive dispatch across all 10 schema card types"
)]
fn build_payload(
    card_type: CardType,
    raw: &RawCard,
    topic_ctx: &LoadedTopic,
) -> Result<CardPayload, ResolveError> {
    let topic = topic_ctx.document.topic.as_ref();
    match card_type {
        CardType::Basic | CardType::BasicReversed => Ok(CardPayload::Basic {
            front: raw
                .front
                .clone()
                .ok_or_else(|| missing(card_type, "front"))?,
            back: raw.back.clone().ok_or_else(|| missing(card_type, "back"))?,
            reversed: card_type == CardType::BasicReversed,
        }),
        CardType::Cloze => Ok(CardPayload::Cloze {
            text: raw.text.clone().ok_or_else(|| missing(card_type, "text"))?,
        }),
        CardType::Mcq => Ok(CardPayload::Mcq {
            prompt: raw
                .prompt
                .clone()
                .ok_or_else(|| missing(card_type, "prompt"))?,
            code: raw.code.clone(),
            selection: raw.selection.unwrap_or(McqSelection::Single),
            shuffle: raw
                .shuffle
                .or(topic_ctx.effective_defaults.mcq_shuffle)
                .unwrap_or(true),
            options: raw
                .options
                .clone()
                .ok_or_else(|| missing(card_type, "options"))?,
            explanation: raw.explanation.clone(),
        }),
        CardType::Leetcode => Ok(CardPayload::Leetcode {
            problem: raw
                .problem
                .clone()
                .or_else(|| topic.and_then(|t| t.problem.clone())),
            intuition: raw
                .intuition
                .clone()
                .ok_or_else(|| missing(card_type, "intuition"))?,
            patterns: raw.patterns.clone(),
            approaches: raw
                .approaches
                .clone()
                .ok_or_else(|| missing(card_type, "approaches"))?,
            edge_cases: raw.edge_cases.clone(),
            pitfalls: raw.pitfalls.clone(),
            follow_ups: raw.follow_ups.clone(),
            generate: raw
                .generate
                .clone()
                .or_else(|| topic_ctx.effective_defaults.generate.clone())
                .unwrap_or_else(|| vec![LeetCodeFacet::Intuition]),
        }),
        CardType::CodeOutput => Ok(CardPayload::CodeOutput {
            prompt: raw.prompt.clone(),
            code: raw.code.clone().ok_or_else(|| missing(card_type, "code"))?,
            output: raw
                .output
                .clone()
                .ok_or_else(|| missing(card_type, "output"))?,
            explanation: raw
                .explanation
                .clone()
                .ok_or_else(|| missing(card_type, "explanation"))?,
            gotcha: raw.gotcha.clone(),
        }),
        CardType::BugHunt => Ok(CardPayload::BugHunt {
            prompt: raw.prompt.clone(),
            bad_code: raw
                .bad_code
                .clone()
                .ok_or_else(|| missing(card_type, "bad_code"))?,
            good_code: raw
                .good_code
                .clone()
                .ok_or_else(|| missing(card_type, "good_code"))?,
            bug: raw.bug.clone().ok_or_else(|| missing(card_type, "bug"))?,
            explanation: raw.explanation.clone(),
        }),
        CardType::Api => Ok(CardPayload::Api {
            symbol: raw
                .symbol
                .clone()
                .ok_or_else(|| missing(card_type, "symbol"))?,
            signature: raw.signature.clone(),
            summary: raw
                .summary
                .clone()
                .ok_or_else(|| missing(card_type, "summary"))?,
            when_to_use: raw.when_to_use.clone(),
            code_examples: raw.code_examples.clone(),
            alternatives: raw.alternatives.clone(),
            bidirectional: raw.bidirectional.unwrap_or(false),
        }),
        CardType::Comparison => Ok(CardPayload::Comparison {
            prompt: raw.prompt.clone(),
            items: raw
                .items
                .clone()
                .ok_or_else(|| missing(card_type, "items"))?,
            criteria: raw
                .criteria
                .clone()
                .ok_or_else(|| missing(card_type, "criteria"))?,
            explanation: raw.explanation.clone(),
        }),
        CardType::Custom => {
            let model = raw
                .model
                .clone()
                .or_else(|| topic_ctx.effective_defaults.model.clone())
                .ok_or_else(|| missing(card_type, "model"))?;
            let fields = raw
                .fields
                .clone()
                .ok_or_else(|| missing(card_type, "fields"))?;
            Ok(CardPayload::Custom { model, fields })
        }
    }
}

fn assemble_loaded_topic(
    path: PathBuf,
    explicit_root: Option<&Path>,
    raw_source: String,
    document: Document,
    mode: DiscoveryMode,
    deck_cache: &mut BTreeMap<PathBuf, Document>,
) -> Result<LoadedTopic, DiscoveryError> {
    let ancestors = match mode {
        DiscoveryMode::Standalone => Vec::new(),
        DiscoveryMode::InheritAncestors => load_ancestor_chain(&path, explicit_root, deck_cache)?,
    };

    let mut effective_defaults = Defaults::default();
    let mut effective_build = BuildConfig::default();
    let mut effective_custom_css_path: Option<PathBuf> = None;
    let mut effective_stack = Stack::default();
    let mut effective_tags: BTreeSet<Tag> = BTreeSet::new();
    let mut deck_segments: Vec<String> = Vec::new();

    for step in &ancestors {
        if let Some(dir_doc) = &step.doc {
            if let Some(meta) = &dir_doc.directory {
                if let Some(name) = &meta.name {
                    deck_segments.push(name.clone());
                } else if !step.is_deck_root
                    && let Some(folder) = step.dir_path.file_name().and_then(|n| n.to_str())
                {
                    deck_segments.push(title_case_segment(folder));
                }
                if let Some(stack) = &meta.stack {
                    effective_stack = effective_stack.merge(stack);
                }
                effective_tags.extend(meta.tags.iter().cloned());
            } else if !step.is_deck_root
                && let Some(folder) = step.dir_path.file_name().and_then(|n| n.to_str())
            {
                deck_segments.push(title_case_segment(folder));
            }

            if let Some(defs) = &dir_doc.defaults {
                effective_defaults = effective_defaults.merge(defs);
                effective_tags.extend(defs.tags.iter().cloned());
            }
            if let Some(build) = &dir_doc.build {
                effective_build = effective_build.merge(build);
                if let Some(css_rel) = &build.custom_css_file {
                    effective_custom_css_path = Some(step.dir_path.join(css_rel));
                }
            }
        } else if !step.is_deck_root
            && let Some(folder) = step.dir_path.file_name().and_then(|n| n.to_str())
        {
            deck_segments.push(title_case_segment(folder));
        }
    }

    if let Some(defs) = &document.defaults {
        effective_defaults = effective_defaults.merge(defs);
        effective_tags.extend(defs.tags.iter().cloned());
    }
    if let Some(build) = &document.build {
        effective_build = effective_build.merge(build);
        if let Some(css_rel) = &build.custom_css_file {
            let base = path.parent().unwrap_or_else(|| Path::new("."));
            effective_custom_css_path = Some(base.join(css_rel));
        }
    }

    let topic = document
        .topic
        .as_ref()
        .expect("validated topic document has topic");
    if let Some(stack) = &topic.stack {
        effective_stack = effective_stack.merge(stack);
    }
    effective_tags.extend(topic.tags.iter().cloned());

    let deck_name = if let Some(override_name) = &topic.deck_override {
        override_name.clone()
    } else if deck_segments.is_empty() {
        topic.name.clone()
    } else {
        deck_segments.push(topic.name.clone());
        deck_segments.join("::")
    };

    Ok(LoadedTopic {
        path,
        deck_name,
        raw_source,
        document,
        effective_defaults,
        effective_build,
        effective_custom_css_path,
        effective_stack,
        effective_tags,
    })
}

/// Walks upward from `topic_path`'s parent directory to collect ancestor `_deck.yaml` files and
/// intermediate deck segments, ordered root-to-leaf.
///
/// Stops at the first declared root (`directory.root: true`) or workspace boundary (`abrufen.toml`
/// or `.git`). Falls back to `explicit_root` only if neither boundary exists above it, so
/// targeting a subdirectory still inherits all ancestor `_deck.yaml` configs in the deck tree.
fn load_ancestor_chain(
    topic_path: &Path,
    explicit_root: Option<&Path>,
    cache: &mut BTreeMap<PathBuf, Document>,
) -> Result<Vec<AncestorStep>, DiscoveryError> {
    let mut chain: Vec<AncestorStep> = Vec::new();
    let mut cursor = topic_path.parent();
    let mut hit_hard_root = false;
    let mut explicit_root_idx: Option<usize> = None;

    while let Some(dir) = cursor {
        let deck_file = dir.join("_deck.yaml");
        let is_workspace_boundary = dir.join("abrufen.toml").exists() || dir.join(".git").exists();
        if explicit_root_idx.is_none()
            && explicit_root.is_some_and(|root| {
                fs::canonicalize(dir).map_or_else(|_| dir == root, |canon| canon == root)
            })
        {
            explicit_root_idx = Some(chain.len());
        }

        let parsed_doc = if deck_file.is_file() {
            let doc = if let Some(cached) = cache.get(&deck_file) {
                cached.clone()
            } else {
                let text = fs::read_to_string(&deck_file).map_err(|source| DiscoveryError::Io {
                    path: deck_file.clone(),
                    source,
                })?;
                let parsed =
                    parse_and_validate_yaml(&text).map_err(|source| DiscoveryError::Parse {
                        path: deck_file.clone(),
                        source,
                    })?;
                if parsed.kind != FileKind::Directory {
                    return Err(DiscoveryError::WrongFileKind {
                        path: deck_file.clone(),
                        detail: "_deck.yaml must declare 'kind: directory'".to_owned(),
                    });
                }
                cache.insert(deck_file.clone(), parsed.clone());
                parsed
            };
            Some(doc)
        } else {
            None
        };

        let is_declared_root = parsed_doc
            .as_ref()
            .and_then(|d| d.directory.as_ref())
            .is_some_and(|m| m.root);
        let is_hard_root = is_declared_root || is_workspace_boundary;

        chain.push(AncestorStep {
            dir_path: dir.to_path_buf(),
            is_deck_root: is_hard_root,
            doc: parsed_doc,
        });

        if is_hard_root {
            hit_hard_root = true;
            break;
        }
        cursor = dir.parent();
    }

    if !hit_hard_root {
        if let Some(root_idx) = explicit_root_idx {
            // Neither a declared root nor a workspace boundary exists above the explicitly
            // targeted directory: treat `explicit_root` as the deck root and drop OS ancestors.
            chain.truncate(root_idx + 1);
            if let Some(root_step) = chain.last_mut() {
                root_step.is_deck_root = true;
            }
        } else {
            // Outside any deck root: retain only explicit `_deck.yaml` ancestors (do not invent
            // segments from arbitrary OS root folders like `/tmp/...` or `/home/...`).
            chain.retain(|step| step.doc.is_some());
        }
    }

    chain.reverse();
    Ok(chain)
}

fn is_topic_yaml(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if name.starts_with('.') || name.starts_with('_') {
        return false;
    }
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("yaml" | "yml")
    )
}

fn title_case_segment(segment: &str) -> String {
    segment
        .split(['_', '-'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn apply_auto_tags(
    tags: &mut BTreeSet<Tag>,
    cfg: &AutoTagsConfig,
    stack: &Stack,
    patterns: &[Tag],
    difficulty: Option<crate::model::Difficulty>,
    card_type: CardType,
) {
    if cfg.from_stack.unwrap_or(true) {
        for val in [
            stack.language.as_deref(),
            stack.framework.as_deref(),
            stack.library.as_deref(),
            stack.runtime.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if let Ok(tag) = Tag::try_new(format!("stack::{}", Tag::normalize_segment(val))) {
                tags.insert(tag);
            }
        }
    }
    if cfg.from_patterns.unwrap_or(true) {
        for p in patterns {
            if let Ok(tag) = Tag::try_new(format!("pattern::{}", p.as_str())) {
                tags.insert(tag);
            }
        }
    }
    if cfg.from_difficulty.unwrap_or(true)
        && let Some(diff) = difficulty
        && let Ok(tag) = Tag::try_new(format!("difficulty::{}", diff.as_str()))
    {
        tags.insert(tag);
    }
    if cfg.from_type.unwrap_or(false)
        && let Ok(tag) = Tag::try_new(format!("type::{}", card_type.as_str()))
    {
        tags.insert(tag);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;
    use crate::model::Difficulty;

    #[test]
    fn subdirectory_input_inherits_ancestors_up_to_declared_root() {
        let dir = TempDir::new().expect("create temp dir");
        let root_decks = dir.path().join("decks");
        let leetcode_dir = root_decks.join("leetcode");
        let arrays_dir = leetcode_dir.join("01-arrays-and-hashing");
        fs::create_dir_all(&arrays_dir).expect("create nested dirs");

        fs::write(
            root_decks.join("_deck.yaml"),
            r"
schema_version: 1
kind: directory
directory:
  root: true
  tags: [global]
defaults:
  content_format: markdown
",
        )
        .expect("write root _deck.yaml");

        fs::write(
            leetcode_dir.join("_deck.yaml"),
            r"
schema_version: 1
kind: directory
directory:
  name: LeetCode
  stack:
    language: python
  tags: [algo]
defaults:
  type: leetcode
",
        )
        .expect("write leetcode _deck.yaml");

        fs::write(
            arrays_dir.join("_deck.yaml"),
            r"
schema_version: 1
kind: directory
directory:
  name: Arrays & Hashing
  tags: [arrays]
",
        )
        .expect("write arrays _deck.yaml");

        fs::write(
            arrays_dir.join("two-sum.yaml"),
            r"
schema_version: 1
topic:
  id: lc.two-sum
  name: Two Sum
  problem:
    number: 1
    title: Two Sum
    difficulty: easy
cards:
  - id: core
    intuition: Store complement indices in a hash map.
    approaches:
      - name: Hash Map
        time: O(n)
        space: O(n)
",
        )
        .expect("write topic");

        // Targeting the leaf subdirectory directly must still walk up to `decks/_deck.yaml`.
        let topics =
            load_topics(&[arrays_dir], DiscoveryMode::InheritAncestors).expect("load topics");
        assert_eq!(topics.len(), 1);
        let loaded = &topics[0];
        assert_eq!(loaded.deck_name, "LeetCode::Arrays & Hashing::Two Sum");
        assert_eq!(loaded.effective_stack.language.as_deref(), Some("python"));
        assert_eq!(
            loaded.effective_defaults.card_type,
            Some(CardType::Leetcode)
        );
        assert!(
            loaded
                .effective_tags
                .contains(&Tag::try_new("global").expect("tag"))
        );
        assert!(
            loaded
                .effective_tags
                .contains(&Tag::try_new("algo").expect("tag"))
        );
        assert!(
            loaded
                .effective_tags
                .contains(&Tag::try_new("arrays").expect("tag"))
        );
    }

    #[test]
    fn subdirectory_input_falls_back_to_explicit_root_without_boundary() {
        let dir = TempDir::new().expect("create temp dir");
        let explicit = dir.path().join("standalone");
        let sub = explicit.join("graphs");
        fs::create_dir_all(&sub).expect("create dirs");

        fs::write(
            sub.join("bfs.yaml"),
            r"
schema_version: 1
topic:
  id: graphs.bfs
  name: BFS
cards:
  - id: q1
    type: basic
    front: Queue or stack?
    back: Queue.
",
        )
        .expect("write topic");

        let topics =
            load_topics(&[explicit], DiscoveryMode::InheritAncestors).expect("load topics");
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].deck_name, "Graphs::BFS");
    }

    #[test]
    fn resolve_card_falls_back_to_topic_problem_difficulty_with_precedence() {
        let dir = TempDir::new().expect("create temp dir");
        let fallback_file = dir.path().join("fallback.yaml");
        fs::write(
            &fallback_file,
            r"
schema_version: 1
topic:
  id: lc.group-anagrams
  name: Group Anagrams
  problem:
    number: 49
    title: Group Anagrams
    difficulty: medium
cards:
  - id: inherited
    type: leetcode
    intuition: Key by 26-letter frequency tuple.
    approaches:
      - { name: Count Tuple, time: O(n * k), space: O(n * k) }
  - id: card-override
    type: leetcode
    difficulty: hard
    intuition: Explicit card difficulty wins.
    approaches:
      - { name: Sort Key, time: O(n * k log k), space: O(n * k) }
",
        )
        .expect("write fallback topic");

        let defaults_file = dir.path().join("defaults.yaml");
        fs::write(
            &defaults_file,
            r"
schema_version: 1
topic:
  id: lc.two-sum
  name: Two Sum
  problem:
    number: 1
    title: Two Sum
    difficulty: medium
defaults:
  type: leetcode
  difficulty: easy
cards:
  - id: from-defaults
    intuition: Defaults difficulty overrides topic.problem.difficulty.
    approaches:
      - { name: Hash Map, time: O(n), space: O(n) }
  - id: card-wins
    difficulty: hard
    intuition: Card difficulty overrides defaults.difficulty.
    approaches:
      - { name: Hash Map, time: O(n), space: O(n) }
",
        )
        .expect("write defaults topic");

        let topics = load_topics(&[fallback_file, defaults_file], DiscoveryMode::Standalone)
            .expect("load topics");
        let has_tag = |card: &ResolvedCard, name: &str| {
            card.tags.contains(&Tag::try_new(name).expect("valid tag"))
        };

        let fallback = topics
            .iter()
            .find(|t| t.path.ends_with("fallback.yaml"))
            .expect("fallback topic");
        let fb_cards = fallback.document.cards.as_ref().expect("cards");

        let inherited = resolve_card(fallback, &fb_cards[0], 0).expect("resolve");
        assert_eq!(inherited.difficulty, Some(Difficulty::Medium));
        assert!(has_tag(&inherited, "difficulty::medium"));

        let card_override = resolve_card(fallback, &fb_cards[1], 1).expect("resolve");
        assert_eq!(card_override.difficulty, Some(Difficulty::Hard));
        assert!(has_tag(&card_override, "difficulty::hard"));
        assert!(!has_tag(&card_override, "difficulty::medium"));

        let defaults = topics
            .iter()
            .find(|t| t.path.ends_with("defaults.yaml"))
            .expect("defaults topic");
        let def_cards = defaults.document.cards.as_ref().expect("cards");

        let from_defaults = resolve_card(defaults, &def_cards[0], 0).expect("resolve");
        assert_eq!(from_defaults.difficulty, Some(Difficulty::Easy));
        assert!(has_tag(&from_defaults, "difficulty::easy"));

        let card_wins = resolve_card(defaults, &def_cards[1], 1).expect("resolve");
        assert_eq!(card_wins.difficulty, Some(Difficulty::Hard));
        assert!(has_tag(&card_wins, "difficulty::hard"));
    }
}
