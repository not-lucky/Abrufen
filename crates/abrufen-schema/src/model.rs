//! Schema v1 AST types, enums, and resolved card structures.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::Deserialize;

use crate::id::{CanonicalKey, LocalCardId, LogicalId, Tag};

/// Top-level YAML file kind (`topic` or `directory`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileKind {
    /// Single cohesive subtopic file (`<subtopic>.yaml`).
    #[default]
    Topic,
    /// Directory ambient defaults file (`_deck.yaml`).
    Directory,
}

/// All 10 supported Abrufen card types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardType {
    /// Front -> Back card.
    Basic,
    /// Forward and reverse card pair.
    BasicReversed,
    /// Anki Cloze deletion card.
    Cloze,
    /// Interactive single- or multi-select multiple-choice card.
    Mcq,
    /// Algorithmic problem drill expanding into facet notes.
    Leetcode,
    /// Code execution output tracing card.
    CodeOutput,
    /// Bug identification and fix diff card.
    BugHunt,
    /// Symbol/signature/usage API recall card.
    Api,
    /// Multi-item structured comparison matrix card.
    Comparison,
    /// Pass-through card mapped to a user-specified Anki Note Type.
    Custom,
}

impl CardType {
    /// Returns the canonical kebab-case schema name for this card type.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Basic => "basic",
            Self::BasicReversed => "basic-reversed",
            Self::Cloze => "cloze",
            Self::Mcq => "mcq",
            Self::Leetcode => "leetcode",
            Self::CodeOutput => "code-output",
            Self::BugHunt => "bug-hunt",
            Self::Api => "api",
            Self::Comparison => "comparison",
            Self::Custom => "custom",
        }
    }
}

/// Content markup format for card text fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ContentFormat {
    /// `CommonMark` + GFM with `MathJax` protection.
    #[default]
    Markdown,
    /// Raw HTML passed through verbatim.
    Html,
    /// Escaped plain text with `<br>` line breaks.
    Plain,
}

/// Card difficulty rating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Difficulty {
    /// Introductory / recall-level card.
    Easy,
    /// Standard working-knowledge card.
    Medium,
    /// Deep nuance or edge-case card.
    Hard,
}

impl Difficulty {
    /// Returns the lowercase schema string for this difficulty.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Medium => "medium",
            Self::Hard => "hard",
        }
    }
}

/// Card lifecycle status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardStatus {
    /// Active card compiled into the live review queue.
    #[default]
    Active,
    /// Work-in-progress card excluded unless `--include-drafts` is passed.
    Draft,
    /// Compiled into Anki with suspended card queue (`-1`).
    Suspended,
}

/// MCQ selection mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McqSelection {
    /// Exactly one correct option (radio button behavior).
    #[default]
    Single,
    /// One or more correct options (checkbox behavior).
    Multiple,
}

/// Mermaid diagram rendering target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MermaidRender {
    /// Leave raw `<pre class="mermaid">` blocks.
    None,
    /// Pre-render diagrams as content-hashed SVG assets.
    #[default]
    Svg,
    /// Pre-render diagrams as content-hashed PNG assets.
    Png,
}

/// Supported `LeetCode` note expansion facets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LeetCodeFacet {
    /// Problem prompt -> core intuition, patterns, approaches.
    Intuition,
    /// Problem + approaches -> time/space complexity table.
    Complexity,
    /// Problem -> edge cases, pitfalls, follow-ups.
    EdgeCases,
    /// Problem -> highlighted reference implementations.
    Code,
}

impl LeetCodeFacet {
    /// Returns the canonical kebab-case facet identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Intuition => "intuition",
            Self::Complexity => "complexity",
            Self::EdgeCases => "edge-cases",
            Self::Code => "code",
        }
    }
}

/// Technology stack metadata (shallow-merged across `_deck.yaml`, topic, and card).
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stack {
    /// Primary programming language (e.g. `go`, `rust`, `python`).
    pub language: Option<String>,
    /// Web/application framework (e.g. `react`, `axum`).
    pub framework: Option<String>,
    /// Key library or ecosystem crate.
    pub library: Option<String>,
    /// Execution runtime (e.g. `tokio`, `node`, `jvm`).
    pub runtime: Option<String>,
    /// Version specifier (e.g. `1.23`, `1.85`).
    pub version: Option<String>,
}

impl Stack {
    /// Merges `child` fields over `self`, preserving inherited parent fields where `child` is `None`.
    #[must_use]
    pub fn merge(&self, child: &Self) -> Self {
        Self {
            language: child.language.clone().or_else(|| self.language.clone()),
            framework: child.framework.clone().or_else(|| self.framework.clone()),
            library: child.library.clone().or_else(|| self.library.clone()),
            runtime: child.runtime.clone().or_else(|| self.runtime.clone()),
            version: child.version.clone().or_else(|| self.version.clone()),
        }
    }

    /// Formats a concise display badge for the stack (e.g. `Go 1.23`).
    #[must_use]
    pub fn display_label(&self) -> Option<String> {
        let base = self
            .language
            .as_deref()
            .or(self.framework.as_deref())
            .or(self.library.as_deref())
            .or(self.runtime.as_deref())?;
        Some(match &self.version {
            Some(ver) => format!("{base} {ver}"),
            None => base.to_owned(),
        })
    }
}

/// Auto-tag generation toggles.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AutoTagsConfig {
    /// Emit `stack::<field>` tags.
    pub from_stack: Option<bool>,
    /// Emit `pattern::<p>` tags.
    pub from_patterns: Option<bool>,
    /// Emit `difficulty::<level>` tags.
    pub from_difficulty: Option<bool>,
    /// Emit `type::<card.type>` tags.
    pub from_type: Option<bool>,
}

impl Default for AutoTagsConfig {
    fn default() -> Self {
        Self {
            from_stack: Some(true),
            from_patterns: Some(true),
            from_difficulty: Some(true),
            from_type: Some(false),
        }
    }
}

impl AutoTagsConfig {
    /// Merges `child` overrides on top of `self`.
    #[must_use]
    pub fn merge(&self, child: &Self) -> Self {
        Self {
            from_stack: child.from_stack.or(self.from_stack),
            from_patterns: child.from_patterns.or(self.from_patterns),
            from_difficulty: child.from_difficulty.or(self.from_difficulty),
            from_type: child.from_type.or(self.from_type),
        }
    }
}

/// Build configuration block allowed on `_deck.yaml` and topic files.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildConfig {
    /// Optional Anki deck options preset name.
    pub anki_options_preset: Option<String>,
    /// Enable `MathJax` protection and delimiter normalization.
    pub mathjax: Option<bool>,
    /// Mermaid diagram render mode.
    pub mermaid_render: Option<MermaidRender>,
    /// Syntax highlighting theme name (default `github-dark`).
    pub highlight_theme: Option<String>,
    /// Path to custom CSS file appended after base Bento Grid stylesheet.
    pub custom_css_file: Option<String>,
    /// Auto-tag generation configuration.
    pub auto_tags: Option<AutoTagsConfig>,
}

impl BuildConfig {
    /// Merges `child` build settings over `self`.
    #[must_use]
    pub fn merge(&self, child: &Self) -> Self {
        let auto_tags = match (&self.auto_tags, &child.auto_tags) {
            (Some(a), Some(b)) => Some(a.merge(b)),
            (None, Some(b)) => Some(AutoTagsConfig::default().merge(b)),
            (Some(a), None) => Some(a.clone()),
            (None, None) => None,
        };
        Self {
            anki_options_preset: child
                .anki_options_preset
                .clone()
                .or_else(|| self.anki_options_preset.clone()),
            mathjax: child.mathjax.or(self.mathjax),
            mermaid_render: child.mermaid_render.or(self.mermaid_render),
            highlight_theme: child
                .highlight_theme
                .clone()
                .or_else(|| self.highlight_theme.clone()),
            custom_css_file: child
                .custom_css_file
                .clone()
                .or_else(|| self.custom_css_file.clone()),
            auto_tags,
        }
    }
}

/// Inheritable card defaults block allowed on `_deck.yaml` and topic files.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Defaults {
    /// Default card type.
    #[serde(rename = "type")]
    pub card_type: Option<CardType>,
    /// Default custom Anki Note Type name.
    pub model: Option<String>,
    /// Default content format.
    pub content_format: Option<ContentFormat>,
    /// Default code language for syntax highlighting.
    pub code_language: Option<String>,
    /// Default difficulty rating.
    pub difficulty: Option<Difficulty>,
    /// Default lifecycle status.
    pub status: Option<CardStatus>,
    /// Default `LeetCode` facets to generate.
    pub generate: Option<Vec<LeetCodeFacet>>,
    /// Default MCQ shuffle setting.
    pub mcq_shuffle: Option<bool>,
    /// Default tags merged into descendant cards.
    #[serde(default)]
    pub tags: Vec<Tag>,
}

impl Defaults {
    /// Merges `child` defaults over `self`, taking set union on tags.
    #[must_use]
    pub fn merge(&self, child: &Self) -> Self {
        let mut tags: BTreeSet<Tag> = self.tags.iter().cloned().collect();
        tags.extend(child.tags.iter().cloned());
        Self {
            card_type: child.card_type.or(self.card_type),
            model: child.model.clone().or_else(|| self.model.clone()),
            content_format: child.content_format.or(self.content_format),
            code_language: child
                .code_language
                .clone()
                .or_else(|| self.code_language.clone()),
            difficulty: child.difficulty.or(self.difficulty),
            status: child.status.or(self.status),
            generate: child.generate.clone().or_else(|| self.generate.clone()),
            mcq_shuffle: child.mcq_shuffle.or(self.mcq_shuffle),
            tags: tags.into_iter().collect(),
        }
    }
}

/// Directory metadata block in `_deck.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DirectoryMeta {
    /// Display name for this deck hierarchy segment.
    pub name: Option<String>,
    /// Deck description injected into Anki metadata.
    pub description: Option<String>,
    /// Stops upward `_deck.yaml` inheritance when `true`.
    #[serde(default)]
    pub root: bool,
    /// Ambient stack inherited by descendant topics.
    pub stack: Option<Stack>,
    /// Ambient tags inherited by descendant cards.
    #[serde(default)]
    pub tags: Vec<Tag>,
}

/// Input/output example for a `LeetCode` problem.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IoExample {
    /// Example input text.
    pub input: String,
    /// Expected output text.
    pub output: String,
    /// Optional walkthrough explanation.
    pub explanation: Option<String>,
}

/// Coding problem metadata shared at topic or card level.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeetCodeProblem {
    /// Problem number or identifier.
    pub number: Option<serde_json::Value>,
    /// Problem title.
    pub title: String,
    /// Hosting platform (defaults to `leetcode`).
    pub platform: Option<String>,
    /// Canonical problem URL.
    pub url: Option<String>,
    /// Problem difficulty.
    pub difficulty: Difficulty,
    /// Company tags.
    #[serde(default)]
    pub companies: Vec<String>,
    /// Problem statement body.
    pub statement: Option<String>,
    /// Representative I/O examples.
    #[serde(default)]
    pub io_examples: Vec<IoExample>,
}

/// Topic header metadata on `kind: topic` files.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Topic {
    /// Globally unique path-independent topic ID.
    pub id: LogicalId,
    /// Human-readable subtopic name (leaf subdeck segment).
    pub name: String,
    /// Short one-to-two sentence subtopic summary.
    pub summary: Option<String>,
    /// Explicit Anki deck path overriding computed directory hierarchy.
    pub deck_override: Option<String>,
    /// Technology stack metadata.
    pub stack: Option<Stack>,
    /// Optional shared algorithmic problem metadata.
    pub problem: Option<LeetCodeProblem>,
    /// Topic-level tags.
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Reference sources or URLs.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Soft logical links to related topics.
    #[serde(default)]
    pub related: Vec<LogicalId>,
}

/// Inline or external code snippet reference.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeSnippet {
    /// Explicit syntax highlighting language override.
    pub lang: Option<String>,
    /// Optional caption displayed above the code block.
    pub title: Option<String>,
    /// Inline source code (mutually exclusive with `file`).
    pub code: Option<String>,
    /// External file path relative to the owning YAML file.
    pub file: Option<String>,
    /// Named `#region` block inside `file` (mutually exclusive with `lines`).
    pub region: Option<String>,
    /// 1-indexed inclusive line or `M-N` range inside `file`.
    pub lines: Option<String>,
    /// Optional annotation rendered below the code block.
    pub notes: Option<String>,
}

/// Local media asset attached to a card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaAsset {
    /// Relative path to image or audio asset.
    pub path: String,
    /// Accessible alt text.
    pub alt: Option<String>,
    /// Marks image as eligible for image-occlusion tooling.
    #[serde(default)]
    pub occlusion: bool,
}

/// Single option within an MCQ card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McqOption {
    /// Option display text (rendered as Markdown/`MathJax`).
    pub text: String,
    /// Whether this option is correct.
    pub correct: bool,
    /// Optional rationale displayed on the Back side.
    pub why: Option<String>,
}

/// Algorithmic approach entry inside a `leetcode` card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approach {
    /// Approach title (e.g. `Sliding Window + Last-Seen Map`).
    pub name: String,
    /// Time complexity notation (e.g. `O(n)`).
    pub time: String,
    /// Space complexity notation (e.g. `O(min(n, Σ))`).
    pub space: String,
    /// Trade-off notes.
    pub notes: Option<String>,
    /// Reference code implementations.
    #[serde(default)]
    pub implementations: Vec<CodeSnippet>,
}

/// Comparison row in a `comparison` card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComparisonCriterion {
    /// Comparison dimension (e.g. `Thread Safety`).
    pub aspect: String,
    /// Cell values corresponding 1:1 with `card.items`.
    pub values: Vec<String>,
}

/// Alternative API entry (either a bare string or structured `{ name, difference }`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum AlternativeRef {
    /// Simple alternative name.
    Name(String),
    /// Named alternative with explicit contrast.
    Detailed {
        /// Alternative symbol or API name.
        name: String,
        /// Key difference vs. the primary API.
        difference: String,
    },
}

/// Flexible `when_to_use` field (single string or bullet list).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum StringOrList {
    /// Single paragraph string.
    Single(String),
    /// Bullet list of guidance strings.
    List(Vec<String>),
}

/// Raw deserialized card before inheritance resolution and typed payload conversion.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawCard {
    /// Optional topic-local card ID.
    pub id: Option<LocalCardId>,
    /// Optional card type (inherits `defaults.type` when omitted).
    #[serde(rename = "type")]
    pub card_type: Option<CardType>,
    /// Optional lifecycle status.
    pub status: Option<CardStatus>,
    /// Optional difficulty rating.
    pub difficulty: Option<Difficulty>,
    /// Optional content format override.
    pub content_format: Option<ContentFormat>,
    /// Optional stack override.
    pub stack: Option<Stack>,
    /// Optional `LeetCode` facet list override.
    pub generate: Option<Vec<LeetCodeFacet>>,
    /// Card-level tags.
    #[serde(default)]
    pub tags: Vec<Tag>,
    /// Card-level sources.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Card-level media assets.
    #[serde(default)]
    pub media: Vec<MediaAsset>,
    /// Soft logical references (`topic.id` or `topic.id::card.id`).
    #[serde(default)]
    pub related: Vec<String>,
    /// Optional front-side hint.
    pub hint: Option<String>,
    /// Optional extra notes shown on the Back side.
    pub extra: Option<String>,

    /// `basic` / `basic-reversed` front text.
    pub front: Option<String>,
    /// `basic` / `basic-reversed` back text.
    pub back: Option<String>,
    /// `cloze` text containing `{{cN::...}}`.
    pub text: Option<String>,

    /// Prompt text (`mcq`, `code-output`, `bug-hunt`, `comparison`).
    pub prompt: Option<String>,
    /// Primary code snippet (`mcq`, `code-output`).
    pub code: Option<CodeSnippet>,

    /// `mcq` selection mode.
    pub selection: Option<McqSelection>,
    /// `mcq` shuffle override.
    pub shuffle: Option<bool>,
    /// `mcq` answer options.
    pub options: Option<Vec<McqOption>>,

    /// `leetcode` problem override.
    pub problem: Option<LeetCodeProblem>,
    /// `leetcode` algorithmic pattern tags.
    #[serde(default)]
    pub patterns: Vec<Tag>,
    /// `leetcode` intuition explanation.
    pub intuition: Option<String>,
    /// `leetcode` approaches list.
    pub approaches: Option<Vec<Approach>>,
    /// `leetcode` edge cases.
    #[serde(default)]
    pub edge_cases: Vec<String>,
    /// `leetcode` pitfalls.
    #[serde(default)]
    pub pitfalls: Vec<String>,
    /// `leetcode` follow-up questions.
    #[serde(default)]
    pub follow_ups: Vec<String>,

    /// `code-output` expected output.
    pub output: Option<String>,
    /// Detailed explanation (`mcq`, `code-output`, `bug-hunt`, `comparison`).
    pub explanation: Option<String>,
    /// `code-output` gotcha callout.
    pub gotcha: Option<String>,

    /// `bug-hunt` buggy snippet.
    pub bad_code: Option<CodeSnippet>,
    /// `bug-hunt` fixed snippet.
    pub good_code: Option<CodeSnippet>,
    /// `bug-hunt` concise bug diagnosis.
    pub bug: Option<String>,

    /// `api` symbol name.
    pub symbol: Option<String>,
    /// `api` type/function signature.
    pub signature: Option<String>,
    /// `api` concise summary.
    pub summary: Option<String>,
    /// `api` usage guidance.
    pub when_to_use: Option<StringOrList>,
    /// `api` code examples.
    #[serde(default)]
    pub code_examples: Vec<CodeSnippet>,
    /// `api` alternatives.
    #[serde(default)]
    pub alternatives: Vec<AlternativeRef>,
    /// `api` bidirectional card toggle.
    pub bidirectional: Option<bool>,

    /// `comparison` compared item names.
    pub items: Option<Vec<String>>,
    /// `comparison` evaluation rows.
    pub criteria: Option<Vec<ComparisonCriterion>>,

    /// `custom` Anki Note Type name.
    pub model: Option<String>,
    /// `custom` raw field key-value map.
    pub fields: Option<BTreeMap<String, String>>,
}

/// Top-level parsed Abrufen Schema v1 YAML document.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    /// Must equal `1`.
    pub schema_version: u32,
    /// `topic` (default) or `directory`.
    #[serde(default)]
    pub kind: FileKind,
    /// Topic header (required for `kind: topic`).
    pub topic: Option<Topic>,
    /// Directory metadata (allowed only for `kind: directory`).
    pub directory: Option<DirectoryMeta>,
    /// Ambient or file-level card defaults.
    pub defaults: Option<Defaults>,
    /// Build and rendering settings.
    pub build: Option<BuildConfig>,
    /// Card definitions (required for `kind: topic`).
    pub cards: Option<Vec<RawCard>>,
}

/// Strongly typed card payload making invalid card states unrepresentable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardPayload {
    /// `basic` or `basic-reversed`.
    Basic {
        /// Front side content.
        front: String,
        /// Back side content.
        back: String,
        /// Whether a reverse card is generated.
        reversed: bool,
    },
    /// `cloze` deletion note.
    Cloze {
        /// Cloze-annotated text.
        text: String,
    },
    /// Interactive multiple-choice note.
    Mcq {
        /// Question prompt.
        prompt: String,
        /// Optional supporting code snippet.
        code: Option<CodeSnippet>,
        /// Selection mode (`single` or `multiple`).
        selection: McqSelection,
        /// Effective shuffle setting.
        shuffle: bool,
        /// Answer options.
        options: Vec<McqOption>,
        /// Card-level explanation.
        explanation: Option<String>,
    },
    /// `LeetCode` algorithmic drill.
    Leetcode {
        /// Optional problem metadata.
        problem: Option<LeetCodeProblem>,
        /// Core intuition.
        intuition: String,
        /// Algorithmic patterns.
        patterns: Vec<Tag>,
        /// Approaches with complexity and optional code.
        approaches: Vec<Approach>,
        /// Edge cases.
        edge_cases: Vec<String>,
        /// Pitfalls.
        pitfalls: Vec<String>,
        /// Follow-up questions.
        follow_ups: Vec<String>,
        /// Active facets to generate.
        generate: Vec<LeetCodeFacet>,
    },
    /// Code execution output tracing card.
    CodeOutput {
        /// Optional prompt text.
        prompt: Option<String>,
        /// Code snippet to trace.
        code: CodeSnippet,
        /// Expected output.
        output: String,
        /// Trace explanation.
        explanation: String,
        /// Optional gotcha callout.
        gotcha: Option<String>,
    },
    /// Bug hunt diff card.
    BugHunt {
        /// Optional prompt text.
        prompt: Option<String>,
        /// Buggy code snippet.
        bad_code: CodeSnippet,
        /// Fixed code snippet.
        good_code: CodeSnippet,
        /// Concise diagnosis of the bug.
        bug: String,
        /// Optional extended explanation.
        explanation: Option<String>,
    },
    /// API recall card.
    Api {
        /// Symbol or API name.
        symbol: String,
        /// Optional signature.
        signature: Option<String>,
        /// Concise summary.
        summary: String,
        /// Optional usage guidance.
        when_to_use: Option<StringOrList>,
        /// Code examples.
        code_examples: Vec<CodeSnippet>,
        /// Alternative APIs.
        alternatives: Vec<AlternativeRef>,
        /// Whether a reverse card is generated.
        bidirectional: bool,
    },
    /// Structured comparison matrix card.
    Comparison {
        /// Optional prompt text.
        prompt: Option<String>,
        /// Compared item labels.
        items: Vec<String>,
        /// Matrix rows.
        criteria: Vec<ComparisonCriterion>,
        /// Optional summary explanation.
        explanation: Option<String>,
    },
    /// User-defined Anki Note Type card.
    Custom {
        /// Resolved Anki Note Type name.
        model: String,
        /// Field name -> value mapping.
        fields: BTreeMap<String, String>,
    },
}

/// Fully normalized card after inheriting `_deck.yaml`, topic, and `defaults` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedCard {
    /// Canonical globally unique card key (`<topic.id>::<card.id>`).
    pub key: CanonicalKey,
    /// Owning topic's logical ID.
    pub topic_id: LogicalId,
    /// Owning topic's human-readable name.
    pub topic_name: String,
    /// Local card ID (explicit or `card-<index>` fallback).
    pub card_id: LocalCardId,
    /// Whether `card.id` was explicitly declared in YAML.
    pub has_explicit_id: bool,
    /// Target Anki deck path (`::`-delimited).
    pub deck_name: String,
    /// Source topic file path.
    pub source_file: PathBuf,
    /// Effective card type.
    pub card_type: CardType,
    /// Effective lifecycle status.
    pub status: CardStatus,
    /// Effective difficulty rating.
    pub difficulty: Option<Difficulty>,
    /// Effective content markup format.
    pub content_format: ContentFormat,
    /// Effective default code language.
    pub code_language: Option<String>,
    /// Merged technology stack.
    pub stack: Stack,
    /// Effective build settings.
    pub build: BuildConfig,
    /// Sorted, deduplicated effective tags (including auto-tags).
    pub tags: BTreeSet<Tag>,
    /// Ordered, deduplicated sources.
    pub sources: Vec<String>,
    /// Card media assets.
    pub media: Vec<MediaAsset>,
    /// Soft logical links.
    pub related: Vec<String>,
    /// Optional hint.
    pub hint: Option<String>,
    /// Optional extra notes.
    pub extra: Option<String>,
    /// Typed card-specific payload.
    pub payload: CardPayload,
}

/// Loaded topic file paired with its ancestor `_deck.yaml` inheritance chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedTopic {
    /// Path to the topic YAML file.
    pub path: PathBuf,
    /// Computed target Anki deck path.
    pub deck_name: String,
    /// Raw YAML source text (retained for diagnostic spans).
    pub raw_source: String,
    /// Parsed topic document.
    pub document: Document,
    /// Merged ambient defaults from ancestor `_deck.yaml` files and the topic file.
    pub effective_defaults: Defaults,
    /// Merged build config from ancestor `_deck.yaml` files and the topic file.
    pub effective_build: BuildConfig,
    /// Resolved path to `build.custom_css_file` relative to its declaring YAML file.
    pub effective_custom_css_path: Option<PathBuf>,
    /// Merged stack from ancestor `_deck.yaml` files and `topic.stack`.
    pub effective_stack: Stack,
    /// Merged tags from ancestor `_deck.yaml` files and `topic.tags`.
    pub effective_tags: BTreeSet<Tag>,
}
