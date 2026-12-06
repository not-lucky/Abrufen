//! Abrufen Schema v1 data model, YAML 1.2 loader, JSON Schema validator, and inheritance merger.

pub mod discover;
pub mod id;
pub mod model;
pub mod validate;

pub use discover::{DiscoveryError, DiscoveryMode, ResolveError, load_topics, resolve_card};
pub use id::{CanonicalKey, IdParseError, LocalCardId, LogicalId, Tag};
pub use model::{
    AlternativeRef, Approach, AutoTagsConfig, BuildConfig, CardPayload, CardStatus, CardType,
    CodeSnippet, ComparisonCriterion, ContentFormat, Defaults, Difficulty, DirectoryMeta, Document,
    FileKind, IoExample, LeetCodeFacet, LeetCodeProblem, LoadedTopic, McqOption, McqSelection,
    MediaAsset, MermaidRender, RawCard, ResolvedCard, Stack, StringOrList, Topic,
};
pub use validate::{ParseError, SCHEMA_V1_JSON, SchemaViolation, parse_and_validate_yaml};

const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Document>();
    assert_send_sync::<LoadedTopic>();
    assert_send_sync::<ResolvedCard>();
};

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn validates_logical_and_card_ids() {
        assert!(LogicalId::try_new("go.goroutines").is_ok());
        assert!(LogicalId::try_new("Go.Bad").is_err());
        assert!(LocalCardId::try_new("mcq-initial-stack").is_ok());
        assert!(LocalCardId::try_new("bad space").is_err());
        assert!(Tag::try_new("stack::go").is_ok());
        assert!(Tag::try_new("bad tag").is_err());
    }

    #[test]
    fn parses_valid_topic_and_rejects_schema_violations() {
        let valid = r"
schema_version: 1
topic:
  id: go.goroutines
  name: Goroutines
cards:
  - id: initial-stack
    type: mcq
    difficulty: easy
    prompt: How is a goroutine stack sized?
    options:
      - text: Starts at ~2 KB
        correct: true
      - text: Fixed 1 MB
        correct: false
";
        let doc = parse_and_validate_yaml(valid).expect("valid topic YAML should parse");
        assert_eq!(doc.schema_version, 1);
        assert_eq!(doc.kind, FileKind::Topic);

        let bad_cloze = r#"
schema_version: 1
topic:
  id: rust.cloze
  name: Cloze
cards:
  - id: c1
    type: cloze
    text: "Invalid {{c0::zero}} index"
"#;
        assert!(matches!(
            parse_and_validate_yaml(bad_cloze),
            Err(ParseError::SchemaViolations(_))
        ));
    }

    #[test]
    fn merges_directory_inheritance_and_stops_at_root() {
        let dir = TempDir::new().expect("create temp dir");
        let root_decks = dir.path().join("decks");
        let go_dir = root_decks.join("go");
        fs::create_dir_all(&go_dir).expect("create go dir");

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
            go_dir.join("_deck.yaml"),
            r#"
schema_version: 1
kind: directory
directory:
  name: Go
  stack:
    language: go
    version: "1.23"
  tags: [lang::go]
defaults:
  type: basic
"#,
        )
        .expect("write go _deck.yaml");

        let topic_path = go_dir.join("goroutines.yaml");
        fs::write(
            &topic_path,
            r"
schema_version: 1
topic:
  id: go.goroutines
  name: Goroutines
cards:
  - id: core
    difficulty: easy
    front: What is a goroutine?
    back: A lightweight execution thread managed by the Go runtime.
",
        )
        .expect("write goroutines.yaml");

        let topics =
            load_topics(&[root_decks], DiscoveryMode::InheritAncestors).expect("load topics");
        assert_eq!(topics.len(), 1);
        let loaded = &topics[0];
        assert_eq!(loaded.deck_name, "Go::Goroutines");
        assert_eq!(loaded.effective_stack.language.as_deref(), Some("go"));
        assert_eq!(loaded.effective_stack.version.as_deref(), Some("1.23"));

        let raw_cards = loaded.document.cards.as_ref().expect("cards");
        let card = resolve_card(loaded, &raw_cards[0], 0).expect("resolve card");
        assert_eq!(card.card_type, CardType::Basic);
        assert_eq!(card.key.as_str(), "go.goroutines::core");
        assert!(card.tags.contains(&Tag::try_new("global").expect("tag")));
        assert!(card.tags.contains(&Tag::try_new("lang::go").expect("tag")));
        assert!(card.tags.contains(&Tag::try_new("stack::go").expect("tag")));
        assert!(
            card.tags
                .contains(&Tag::try_new("difficulty::easy").expect("tag"))
        );
    }

    #[test]
    fn includes_intermediate_directories_without_deck_yaml_and_resolves_inherited_css() {
        let dir = TempDir::new().expect("create temp dir");
        let root_decks = dir.path().join("decks");
        let nested = root_decks.join("python").join("concurrency");
        fs::create_dir_all(&nested).expect("create nested dirs");

        fs::write(
            root_decks.join("theme.css"),
            ":root { --ab-accent: #112233; }",
        )
        .expect("write theme");
        fs::write(
            root_decks.join("_deck.yaml"),
            r"
schema_version: 1
kind: directory
directory:
  root: true
build:
  custom_css_file: ./theme.css
",
        )
        .expect("write root _deck.yaml");

        let topic_path = nested.join("threading.yaml");
        fs::write(
            &topic_path,
            r"
schema_version: 1
topic:
  id: python.threading
  name: Threading
cards:
  - id: gil
    type: basic
    front: What is the GIL?
    back: Global Interpreter Lock.
",
        )
        .expect("write threading.yaml");

        // Passing overlapping directory and file paths must deduplicate cleanly.
        let topics = load_topics(
            &[root_decks.clone(), topic_path],
            DiscoveryMode::InheritAncestors,
        )
        .expect("load topics");
        assert_eq!(topics.len(), 1);
        assert_eq!(topics[0].deck_name, "Python::Concurrency::Threading");
        assert_eq!(
            topics[0].effective_custom_css_path.as_deref(),
            Some(root_decks.join("./theme.css").as_path())
        );
    }

    #[test]
    fn resolve_card_returns_typed_errors() {
        let dir = TempDir::new().expect("tempdir");
        let path = dir.path().join("t.yaml");
        fs::write(
            &path,
            "schema_version: 1
topic:
  id: demo.t
  name: Demo
cards:
  - id: c1
    front: Q
",
        )
        .expect("write");
        let topics = load_topics(&[path], DiscoveryMode::Standalone).expect("load");
        let raw = &topics[0].document.cards.as_ref().expect("cards")[0];
        assert_eq!(
            resolve_card(&topics[0], raw, 0),
            Err(ResolveError::MissingCardType)
        );
    }
}
