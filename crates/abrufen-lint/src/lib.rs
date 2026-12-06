//! Static analysis rules (`E001`–`E015`, `W001`–`W017`) and diagnostic formatters for Abrufen.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use abrufen_schema::{
    CardStatus, CardType, CodeSnippet, ContentFormat, LoadedTopic, McqSelection, RawCard,
};
use regex::Regex;
use serde::{Deserialize, Serialize};

static POSITIONAL_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(\b(all|none|both|neither)\s+of\s+the\s+(above|below)\b|\b(both|either|neither)\s+[A-F]\s+(and|or)\s+[A-F]\b|\boption\s+[A-F]\b|\b(above|below)\s+options?\b)",
    )
    .expect("valid positional mcq regex")
});

static CLOZE_INDEX_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{c([0-9]+)::").expect("valid cloze regex"));

static REGION_START_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?://|#|--|/\*|<!--)\s*#?region(?:\s+([^\s*/<>]+))?")
        .expect("valid region regex")
});

static MD_IMAGE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"!\[[^\]]*\]\(([^)\s]+)(?:\s+"[^"]*")?\)"#).expect("valid markdown image regex")
});

static END_REGION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(//|#|--|/\*|<!--)\s*#?endregion\b").expect("valid endregion regex")
});

static CLOZE_EMPTY_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{\{c[0-9]+::(?:::[^}]*)?\}\}").expect("valid empty cloze regex")
});

static CLOZE_TRIPLE_BRACE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{\{\{c[0-9]+::|\{\{c[0-9]+::(?:[^}]|\}[^}])*?\}\}\}")
        .expect("valid cloze triple brace regex")
});

static CLOZE_SPAN_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\{\{c([0-9]+)::((?:[^}]|\}[^}])*?)\}\}").expect("valid cloze span regex")
});

static RAW_HTML_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"</?[A-Za-z][A-Za-z0-9._-]*(?:\s|>|/)").expect("valid raw html tag regex")
});

static INLINE_CODE_SPAN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"`+[^`]*`+").expect("valid inline code span regex"));

static DOUBLE_BT_SPAN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"``(?:[^`]|`[^`])+``").expect("valid double backtick regex"));

static SINGLE_BT_SPAN_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"`[^`\n]+`").expect("valid single backtick regex"));

/// Diagnostic severity level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Blocks compilation (`exit 2`).
    Error,
    /// Reported; blocks compilation when [`WarnPolicy::DenyWarnings`] is active.
    Warning,
    /// Informational diagnostic.
    Info,
}

impl Severity {
    /// Lowercase string label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Info => "info",
        }
    }
}

/// Rule override level in `abrufen.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleLevel {
    /// Disable the rule.
    Off,
    /// Emit as info.
    Info,
    /// Emit as warning.
    Warning,
    /// Emit as error.
    Error,
}

/// Controls opt-in strict cohesion and MCQ checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StrictMode {
    /// Standard lint mode.
    #[default]
    Normal,
    /// Enables `W002`/`W003` and promotes `W001` to `error`.
    Strict,
}

/// Controls whether warnings fail `lint`/`build`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WarnPolicy {
    /// Warnings do not fail exit code.
    #[default]
    AllowWarnings,
    /// Warnings fail with exit code `2`.
    DenyWarnings,
}

/// Controls whether cross-file `related` link checks run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkScope {
    /// Validate `related` references across all loaded topics.
    #[default]
    MultiFile,
    /// Skip cross-file `related` resolution (`--standalone`).
    Standalone,
}

/// Default maximum distinct cloze deletion indices before `W012` triggers.
pub const DEFAULT_MAX_CLOZE_DELETIONS: usize = 5;

/// Linter execution configuration.
#[derive(Debug, Clone)]
pub struct LintConfig {
    /// Maximum cards per topic before `W002` triggers in strict mode (defaults to `100`).
    pub max_cards_per_topic: usize,
    /// Maximum distinct cloze deletions on a single cloze card before `W012` triggers (defaults to `5`).
    pub max_cloze_deletions: usize,
    /// Strict mode toggle.
    pub strict: StrictMode,
    /// Warning exit policy.
    pub warn_policy: WarnPolicy,
    /// Cross-file link scope.
    pub link_scope: LinkScope,
    /// Workspace root for path containment checks.
    pub workspace_root: Option<PathBuf>,
    /// Allow external code snippets outside workspace root.
    pub allow_external_files: bool,
    /// Optional syntax-language recognizer injected by callers (e.g., `abrufen_render::is_known_syntax_lang`)
    /// so `W013` (`unknown-code-lang`) stays decoupled from `syntect` while sharing the exact lookup logic.
    pub is_known_lang: Option<fn(&str) -> bool>,
    /// Per-rule severity overrides keyed by rule name.
    pub rules: BTreeMap<String, RuleLevel>,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            max_cards_per_topic: 100,
            max_cloze_deletions: DEFAULT_MAX_CLOZE_DELETIONS,
            strict: StrictMode::Normal,
            warn_policy: WarnPolicy::AllowWarnings,
            link_scope: LinkScope::MultiFile,
            workspace_root: None,
            allow_external_files: false,
            is_known_lang: None,
            rules: BTreeMap::new(),
        }
    }
}

/// Source location span for a diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Span {
    /// 1-indexed start line.
    pub line: usize,
    /// 1-indexed start column.
    pub col: usize,
    /// 1-indexed end line.
    pub end_line: usize,
    /// 1-indexed end column.
    pub end_col: usize,
}

impl Default for Span {
    fn default() -> Self {
        Self {
            line: 1,
            col: 1,
            end_line: 1,
            end_col: 1,
        }
    }
}

/// A single structured lint diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Diagnostic {
    /// Rule code (e.g. `E010`, `W001`).
    pub code: String,
    /// Rule kebab-case name (e.g. `mcq-single-multiple-correct`).
    pub rule: String,
    /// Effective severity.
    pub severity: Severity,
    /// Source file path.
    pub file: PathBuf,
    /// Source span.
    pub span: Span,
    /// Human-readable message.
    pub message: String,
    /// Optional fix hint.
    pub help: Option<String>,
}

/// Summary counts of a lint run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct LintSummary {
    /// Count of `error` diagnostics.
    pub errors: usize,
    /// Count of `warning` diagnostics.
    pub warnings: usize,
    /// Count of `info` diagnostics.
    pub infos: usize,
}

/// Complete sorted lint report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LintReport {
    /// JSON contract schema version (`1`).
    pub schema_version: u32,
    /// Deterministically sorted diagnostics.
    pub diagnostics: Vec<Diagnostic>,
    /// Aggregate severity counts.
    pub summary: LintSummary,
}

impl LintReport {
    /// Returns `true` if the report should fail `lint`/`build` with exit code `2`.
    #[must_use]
    pub const fn should_fail(&self, policy: WarnPolicy) -> bool {
        self.summary.errors > 0
            || (matches!(policy, WarnPolicy::DenyWarnings) && self.summary.warnings > 0)
    }

    /// Formats the report as human-readable text diagnostics.
    #[must_use]
    pub fn format_text(&self, verbose: bool) -> String {
        let mut out = String::new();
        for diag in &self.diagnostics {
            if diag.severity == Severity::Info && !verbose {
                continue;
            }
            let _ = writeln!(
                out,
                "{}[{}]: {}\n  --> {}:{}:{}",
                diag.severity.as_str(),
                diag.code,
                diag.message,
                diag.file.display(),
                diag.span.line,
                diag.span.col
            );
            if let Some(help) = &diag.help {
                let _ = writeln!(out, "  = help: {help}");
            }
        }
        out
    }

    /// Formats the report as versioned JSON.
    pub fn format_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Formats the report as SARIF 2.1.0 JSON.
    pub fn format_sarif(&self) -> Result<String, serde_json::Error> {
        let results: Vec<serde_json::Value> = self
            .diagnostics
            .iter()
            .map(|d| {
                let level = match d.severity {
                    Severity::Error => "error",
                    Severity::Warning => "warning",
                    Severity::Info => "note",
                };
                serde_json::json!({
                    "ruleId": d.code,
                    "level": level,
                    "message": { "text": d.message },
                    "locations": [{
                        "physicalLocation": {
                            "artifactLocation": { "uri": d.file.to_string_lossy() },
                            "region": {
                                "startLine": d.span.line,
                                "startColumn": d.span.col
                            }
                        }
                    }]
                })
            })
            .collect();

        let sarif = serde_json::json!({
            "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
            "version": "2.1.0",
            "runs": [{
                "tool": {
                    "driver": {
                        "name": "abrufen",
                        "version": env!("CARGO_PKG_VERSION")
                    }
                },
                "results": results
            }]
        });
        serde_json::to_string_pretty(&sarif)
    }
}

/// Runs all semantic, MCQ, asset, and cohesion lint rules across `topics`.
#[must_use]
pub fn lint_topics(topics: &[LoadedTopic], config: &LintConfig) -> LintReport {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    // Index all known topic IDs and canonical card keys for E003 and W004.
    let mut topic_owners: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    let mut known_topics: BTreeSet<String> = BTreeSet::new();
    let mut known_cards: BTreeSet<String> = BTreeSet::new();

    for loaded in topics {
        if let Some(topic) = &loaded.document.topic {
            let tid = topic.id.as_str().to_owned();
            topic_owners
                .entry(tid.clone())
                .or_default()
                .push(loaded.path.clone());
            known_topics.insert(tid.clone());
            if let Some(cards) = &loaded.document.cards {
                for card in cards {
                    if let Some(cid) = &card.id {
                        known_cards.insert(format!("{tid}::{cid}"));
                    }
                }
            }
        }
    }

    // E003: duplicate-topic-id
    for (tid, files) in &topic_owners {
        if files.len() > 1 {
            let file_list = files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(", ");
            for file in files {
                push_diag(
                    &mut diagnostics,
                    config,
                    "E003",
                    "duplicate-topic-id",
                    Severity::Error,
                    file,
                    Span::default(),
                    format!("duplicate topic.id '{tid}' declared across: {file_list}"),
                    Some("assign a globally unique logical topic.id to each topic file".to_owned()),
                );
            }
        }
    }

    let canon_root = config
        .workspace_root
        .as_deref()
        .and_then(|root| fs::canonicalize(root).ok());

    for loaded in topics {
        lint_single_topic(
            loaded,
            config,
            canon_root.as_deref(),
            &known_topics,
            &known_cards,
            &mut diagnostics,
        );
    }

    diagnostics.sort_by(|a, b| {
        a.file
            .cmp(&b.file)
            .then_with(|| a.span.cmp(&b.span))
            .then_with(|| a.code.cmp(&b.code))
    });

    let mut summary = LintSummary::default();
    for d in &diagnostics {
        match d.severity {
            Severity::Error => summary.errors += 1,
            Severity::Warning => summary.warnings += 1,
            Severity::Info => summary.infos += 1,
        }
    }

    LintReport {
        schema_version: 1,
        diagnostics,
        summary,
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "evaluates per-topic cohesion, asset, and card rules"
)]
fn lint_single_topic(
    loaded: &LoadedTopic,
    config: &LintConfig,
    canon_root: Option<&Path>,
    known_topics: &BTreeSet<String>,
    known_cards: &BTreeSet<String>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let Some(topic) = &loaded.document.topic else {
        return;
    };
    let cards = loaded.document.cards.as_deref().unwrap_or(&[]);

    // Check custom_css_file existence (E007), resolved relative to its declaring YAML file.
    if let Some(css_path) = &loaded.effective_custom_css_path {
        check_resolved_asset_path(
            &loaded.path,
            css_path,
            "build.custom_css_file",
            &Span::default(),
            canon_root,
            config,
            diagnostics,
        );
    }

    // W007: empty-topic-cards
    if cards.is_empty() {
        push_diag(
            diagnostics,
            config,
            "W007",
            "empty-topic-cards",
            Severity::Warning,
            &loaded.path,
            Span::default(),
            format!("topic '{}' has an empty cards list", topic.id),
            Some("add at least one card or remove the empty topic file".to_owned()),
        );
    }

    // W002: cohesion-card-limit (enabled in --strict or explicit rule override)
    if (config.strict == StrictMode::Strict
        || config
            .rules
            .get("cohesion-card-limit")
            .is_some_and(|l| *l != RuleLevel::Off))
        && cards.len() > config.max_cards_per_topic
    {
        push_diag(
            diagnostics,
            config,
            "W002",
            "cohesion-card-limit",
            Severity::Warning,
            &loaded.path,
            Span::default(),
            format!(
                "topic '{}' has {} cards (limit: {})",
                topic.id,
                cards.len(),
                config.max_cards_per_topic
            ),
            Some("split this topic into smaller cohesive subtopic files".to_owned()),
        );
    }

    // W004 for topic.related
    if config.link_scope == LinkScope::MultiFile {
        for rel in &topic.related {
            if !known_topics.contains(rel.as_str()) {
                push_diag(
                    diagnostics,
                    config,
                    "W004",
                    "unresolved-related-id",
                    Severity::Warning,
                    &loaded.path,
                    Span::default(),
                    format!("topic.related references unknown topic '{rel}'"),
                    Some("verify the target topic.id or run with --standalone".to_owned()),
                );
            }
        }
    }

    let mut seen_card_ids: BTreeSet<String> = BTreeSet::new();
    let mut distinct_stacks: BTreeSet<String> = BTreeSet::new();
    let mut draft_count: usize = 0;

    for (idx, card) in cards.iter().enumerate() {
        let span = find_card_span(
            &loaded.raw_source,
            card.id.as_ref().map(abrufen_schema::LocalCardId::as_str),
            idx,
        );

        // W006 & E004: card.id checks
        if let Some(cid) = &card.id {
            if !seen_card_ids.insert(cid.as_str().to_owned()) {
                push_diag(
                    diagnostics,
                    config,
                    "E004",
                    "duplicate-card-id",
                    Severity::Error,
                    &loaded.path,
                    span.clone(),
                    format!("duplicate local card.id '{cid}' in topic '{}'", topic.id),
                    Some("make every card.id unique within this topic file".to_owned()),
                );
            }
        } else {
            push_diag(
                diagnostics,
                config,
                "W006",
                "missing-card-id",
                Severity::Warning,
                &loaded.path,
                span.clone(),
                format!("card at index {idx} omits 'id' (GUID will be reorder-sensitive)"),
                Some("add a stable local `id:` field to preserve Anki review history".to_owned()),
            );
        }

        // Track drafts for W010
        let status = card
            .status
            .or(loaded.effective_defaults.status)
            .unwrap_or(CardStatus::Active);
        if status == CardStatus::Draft {
            draft_count += 1;
        }

        // Track stack overrides for W003
        if let Some(st) = &card.stack {
            if let Some(lang) = &st.language
                && Some(lang.as_str()) != loaded.effective_stack.language.as_deref()
            {
                distinct_stacks.insert(format!("lang:{lang}"));
            }
            if let Some(fw) = &st.framework
                && Some(fw.as_str()) != loaded.effective_stack.framework.as_deref()
            {
                distinct_stacks.insert(format!("fw:{fw}"));
            }
        }

        // W004 for card.related
        if config.link_scope == LinkScope::MultiFile {
            for rel in &card.related {
                let exists = if rel.contains("::") {
                    known_cards.contains(rel)
                } else {
                    known_topics.contains(rel)
                };
                if !exists {
                    push_diag(
                        diagnostics,
                        config,
                        "W004",
                        "unresolved-related-id",
                        Severity::Warning,
                        &loaded.path,
                        span.clone(),
                        format!("card.related references unknown target '{rel}'"),
                        Some("verify the referenced topic.id or topic.id::card.id".to_owned()),
                    );
                }
            }
        }

        // E007: media assets & local Markdown image links
        for asset in &card.media {
            check_asset_path(
                &loaded.path,
                &asset.path,
                "card.media",
                &span,
                canon_root,
                config,
                diagnostics,
            );
        }
        let eff_fmt = card
            .content_format
            .or(loaded.effective_defaults.content_format)
            .unwrap_or(ContentFormat::Markdown);
        if eff_fmt == ContentFormat::Markdown {
            for img_url in collect_markdown_local_images(card) {
                check_asset_path(
                    &loaded.path,
                    &img_url,
                    "markdown image",
                    &span,
                    canon_root,
                    config,
                    diagnostics,
                );
            }
        }

        // Code snippets (E005, E006, W013)
        let fallback_lang = loaded
            .effective_defaults
            .code_language
            .as_deref()
            .or_else(|| card.stack.as_ref().and_then(|st| st.language.as_deref()))
            .or(loaded.effective_stack.language.as_deref());
        for snippet in collect_card_snippets(card) {
            check_code_snippet(
                &loaded.path,
                snippet,
                fallback_lang,
                &span,
                canon_root,
                config,
                diagnostics,
            );
        }

        // E008: missing-card-type
        let Some(card_type) = card.card_type.or(loaded.effective_defaults.card_type) else {
            push_diag(
                diagnostics,
                config,
                "E008",
                "missing-card-type",
                Severity::Error,
                &loaded.path,
                span,
                format!("card at index {idx} omits 'type' and no defaults.type is inherited"),
                Some(
                    "set `type:` on the card or `defaults.type:` in the file/_deck.yaml".to_owned(),
                ),
            );
            continue;
        };

        lint_card_by_type(loaded, card, card_type, &span, config, diagnostics);
    }

    // W011: duplicate-prompt (within-topic near-duplicate detection)
    check_duplicate_prompts(loaded, cards, config, diagnostics);

    // W003: cohesion-mixed-stacks
    if (config.strict == StrictMode::Strict
        || config
            .rules
            .get("cohesion-mixed-stacks")
            .is_some_and(|l| *l != RuleLevel::Off))
        && distinct_stacks.len() >= 2
    {
        push_diag(
            diagnostics,
            config,
            "W003",
            "cohesion-mixed-stacks",
            Severity::Warning,
            &loaded.path,
            Span::default(),
            format!(
                "topic '{}' mixes {} distinct stack overrides across cards",
                topic.id,
                distinct_stacks.len()
            ),
            Some("split unrelated technology stacks into separate topic files".to_owned()),
        );
    }

    // W010: draft-cards-present
    if draft_count > 0 {
        push_diag(
            diagnostics,
            config,
            "W010",
            "draft-cards-present",
            Severity::Info,
            &loaded.path,
            Span::default(),
            format!(
                "topic '{}' contains {draft_count} draft card(s) omitted from release builds",
                topic.id
            ),
            Some("pass --include-drafts to include them in a preview build".to_owned()),
        );
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "covers all 10 card types for E009-E015 and W001/W005/W008/W009"
)]
fn lint_card_by_type(
    loaded: &LoadedTopic,
    card: &RawCard,
    card_type: CardType,
    span: &Span,
    config: &LintConfig,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // E014: missing-custom-model
    if card_type == CardType::Custom
        && card.model.is_none()
        && loaded.effective_defaults.model.is_none()
    {
        push_diag(
            diagnostics,
            config,
            "E014",
            "missing-custom-model",
            Severity::Error,
            &loaded.path,
            span.clone(),
            "custom card has neither `card.model` nor inherited `defaults.model`".to_owned(),
            Some(
                "set `model:` on the card or `defaults.model:` in the topic/_deck.yaml".to_owned(),
            ),
        );
    }

    // E015: post-inheritance required fields & cross-type field checks
    if let Err(msg) = validate_required_fields(card, card_type) {
        push_diag(
            diagnostics,
            config,
            "E015",
            "invalid-card-fields",
            Severity::Error,
            &loaded.path,
            span.clone(),
            msg,
            Some(format!(
                "check required fields for type '{}'",
                card_type.as_str()
            )),
        );
    }
    for foreign in find_incompatible_fields(card, card_type) {
        push_diag(
            diagnostics,
            config,
            "E015",
            "invalid-card-fields",
            Severity::Error,
            &loaded.path,
            span.clone(),
            format!(
                "field '{foreign}' is not valid for resolved card type '{}'",
                card_type.as_str()
            ),
            Some("remove the incompatible field or fix the card's `type`".to_owned()),
        );
    }

    match card_type {
        CardType::Mcq => {
            if let Some(options) = &card.options {
                if options.len() < 2 {
                    push_diag(
                        diagnostics,
                        config,
                        "E012",
                        "mcq-too-few-options",
                        Severity::Error,
                        &loaded.path,
                        span.clone(),
                        format!(
                            "MCQ has only {} option(s); at least 2 required",
                            options.len()
                        ),
                        None,
                    );
                }
                let correct_count = options.iter().filter(|o| o.correct).count();
                let selection = card.selection.unwrap_or(McqSelection::Single);

                if correct_count == 0 {
                    push_diag(
                        diagnostics,
                        config,
                        "E011",
                        "mcq-no-correct-option",
                        Severity::Error,
                        &loaded.path,
                        span.clone(),
                        "MCQ has zero options marked `correct: true`".to_owned(),
                        Some("mark at least one option `correct: true`".to_owned()),
                    );
                } else if selection == McqSelection::Single && correct_count > 1 {
                    push_diag(
                        diagnostics,
                        config,
                        "E010",
                        "mcq-single-multiple-correct",
                        Severity::Error,
                        &loaded.path,
                        span.clone(),
                        format!(
                            "single-select MCQ has {correct_count} correct options (expected exactly 1)"
                        ),
                        Some(
                            "set `selection: multiple` or mark only one option `correct: true`"
                                .to_owned(),
                        ),
                    );
                } else if selection == McqSelection::Multiple && correct_count == 1 {
                    push_diag(
                        diagnostics,
                        config,
                        "W008",
                        "mcq-multiple-single-correct",
                        Severity::Warning,
                        &loaded.path,
                        span.clone(),
                        "multi-select MCQ has only 1 option marked `correct: true`".to_owned(),
                        Some(
                            "use `selection: single` unless multiple answers are intended"
                                .to_owned(),
                        ),
                    );
                }

                // E013: duplicate option text
                let mut seen_opts: BTreeSet<String> = BTreeSet::new();
                let shuffle = card
                    .shuffle
                    .or(loaded.effective_defaults.mcq_shuffle)
                    .unwrap_or(true);
                for opt in options {
                    let norm = opt.text.split_whitespace().collect::<Vec<_>>().join(" ");
                    if !seen_opts.insert(norm) {
                        push_diag(
                            diagnostics,
                            config,
                            "E013",
                            "mcq-duplicate-option",
                            Severity::Error,
                            &loaded.path,
                            span.clone(),
                            format!("duplicate MCQ option text: '{}'", opt.text.trim()),
                            Some("ensure every MCQ option has distinct text".to_owned()),
                        );
                    }
                    // W015: missing option rationale (`why`)
                    if opt.why.as_deref().is_none_or(|w| w.trim().is_empty()) {
                        push_diag(
                            diagnostics,
                            config,
                            "W015",
                            "mcq-missing-option-why",
                            Severity::Warning,
                            &loaded.path,
                            span.clone(),
                            format!(
                                "MCQ option '{}' is missing a `why` explanation",
                                opt.text.trim()
                            ),
                            Some("add a concise `why:` explaining why this option is right or wrong".to_owned()),
                        );
                    }
                    // W001: positional shuffle hazard
                    if shuffle && POSITIONAL_RE.is_match(&opt.text) {
                        let sev = if config.strict == StrictMode::Strict {
                            Severity::Error
                        } else {
                            Severity::Warning
                        };
                        push_diag(
                            diagnostics,
                            config,
                            "W001",
                            "mcq-positional-shuffle",
                            sev,
                            &loaded.path,
                            span.clone(),
                            format!(
                                "shuffled MCQ contains position-dependent option '{}'",
                                opt.text.trim()
                            ),
                            Some("set `shuffle: false` or rewrite the option to be order-independent".to_owned()),
                        );
                    }
                }
            }
        }
        CardType::Comparison => {
            if let (Some(items), Some(criteria)) = (&card.items, &card.criteria) {
                for criterion in criteria {
                    if criterion.values.len() != items.len() {
                        push_diag(
                            diagnostics,
                            config,
                            "E009",
                            "comparison-arity-mismatch",
                            Severity::Error,
                            &loaded.path,
                            span.clone(),
                            format!(
                                "comparison criterion '{}' has {} values, expected {} to match `items`",
                                criterion.aspect,
                                criterion.values.len(),
                                items.len()
                            ),
                            Some("align criteria[].values length with items.length".to_owned()),
                        );
                    }
                }
            }
        }
        CardType::Leetcode => {
            let has_problem = card.problem.is_some()
                || loaded
                    .document
                    .topic
                    .as_ref()
                    .and_then(|t| t.problem.as_ref())
                    .is_some();
            if !has_problem {
                push_diag(
                    diagnostics,
                    config,
                    "W005",
                    "leetcode-missing-problem",
                    Severity::Warning,
                    &loaded.path,
                    span.clone(),
                    "leetcode card has neither `card.problem` nor `topic.problem` defined"
                        .to_owned(),
                    Some(
                        "define `topic.problem` or `card.problem` for full problem headers"
                            .to_owned(),
                    ),
                );
            }
        }
        CardType::Cloze => {
            if let Some(text) = &card.text {
                let mut indices: BTreeSet<usize> = BTreeSet::new();
                for cap in CLOZE_INDEX_RE.captures_iter(text) {
                    if let Ok(n) = cap[1].parse::<usize>()
                        && n > 0
                    {
                        indices.insert(n);
                    }
                }
                let expected: BTreeSet<usize> = (1..=indices.len()).collect();
                if !indices.is_empty() && indices != expected {
                    push_diag(
                        diagnostics,
                        config,
                        "W009",
                        "cloze-nonsequential-index",
                        Severity::Warning,
                        &loaded.path,
                        span.clone(),
                        format!("cloze card uses non-contiguous indices: {indices:?}"),
                        Some("renumber cloze deletions sequentially starting at c1".to_owned()),
                    );
                }
                if indices.len() > config.max_cloze_deletions {
                    push_diag(
                        diagnostics,
                        config,
                        "W012",
                        "cloze-excessive-deletions",
                        Severity::Warning,
                        &loaded.path,
                        span.clone(),
                        format!(
                            "cloze card has {} distinct deletions (exceeds max_cloze_deletions={})",
                            indices.len(),
                            config.max_cloze_deletions
                        ),
                        Some("split into smaller atomic cloze cards to improve recall".to_owned()),
                    );
                }
                // W014: empty cloze deletions or triple-brace collisions that break Anki's parser.
                if CLOZE_EMPTY_RE.is_match(text) || CLOZE_TRIPLE_BRACE_RE.is_match(text) {
                    push_diag(
                        diagnostics,
                        config,
                        "W014",
                        "cloze-syntax-hazard",
                        Severity::Warning,
                        &loaded.path,
                        span.clone(),
                        "cloze text contains an empty deletion (`{{cN::}}`) or triple-brace collision (`{{{cN::` / `}}}`)"
                            .to_owned(),
                        Some(
                            "add a space between JSX/object braces and cloze delimiters (e.g. `{ {{c1::...}} }`) and keep deletion bodies non-empty"
                                .to_owned(),
                        ),
                    );
                }
                // W017: cloze self-leak (answer token appears verbatim unmasked elsewhere in the same card).
                for leaked in find_cloze_self_leaks(text) {
                    push_diag(
                        diagnostics,
                        config,
                        "W017",
                        "cloze-self-leak",
                        Severity::Info,
                        &loaded.path,
                        span.clone(),
                        format!(
                            "cloze answer '{leaked}' also appears verbatim outside cloze deletions in the same card"
                        ),
                        Some(
                            "reword the surrounding prose so the card does not give away the cloze answer"
                                .to_owned(),
                        ),
                    );
                }
            }
        }
        CardType::Api => {
            // W016: raw HTML/JSX tags outside backticks in `alternatives[].name` get stripped in Anki.
            for alt in &card.alternatives {
                let name = match alt {
                    abrufen_schema::AlternativeRef::Name(s) => s.as_str(),
                    abrufen_schema::AlternativeRef::Detailed { name, .. } => name.as_str(),
                };
                let stripped = INLINE_CODE_SPAN_RE.replace_all(name, "");
                if RAW_HTML_TAG_RE.is_match(&stripped) {
                    push_diag(
                        diagnostics,
                        config,
                        "W016",
                        "markdown-rendering-hazard",
                        Severity::Warning,
                        &loaded.path,
                        span.clone(),
                        format!(
                            "API alternative '{name}' contains raw HTML/JSX tags outside backticks"
                        ),
                        Some(
                            "wrap tags in backticks (e.g. `` `<Tag />` ``) so Anki does not strip them as raw HTML"
                                .to_owned(),
                        ),
                    );
                }
            }
        }
        _ => {}
    }

    // W016: nested single-backtick template literals inside inline Markdown code spans.
    check_nested_backticks(card, loaded, span, config, diagnostics);
}

/// Checks prose fields for broken nested single-backtick JS template literals (e.g. `` `fetch(`${url}`)` ``).
fn check_nested_backticks(
    card: &RawCard,
    loaded: &LoadedTopic,
    span: &Span,
    config: &LintConfig,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let prose_fields: [(&str, Option<&str>); 7] = [
        ("front", card.front.as_deref()),
        ("back", card.back.as_deref()),
        ("text", card.text.as_deref()),
        ("prompt", card.prompt.as_deref()),
        ("explanation", card.explanation.as_deref()),
        ("extra", card.extra.as_deref()),
        ("bug", card.bug.as_deref()),
    ];
    for (field_name, value) in prose_fields {
        let Some(text) = value else {
            continue;
        };
        if has_broken_nested_template_backticks(text) {
            push_diag(
                diagnostics,
                config,
                "W016",
                "markdown-rendering-hazard",
                Severity::Warning,
                &loaded.path,
                span.clone(),
                format!(
                    "field '{field_name}' contains a JS template literal nested inside single backticks"
                ),
                Some(
                    "wrap inline code containing backticks in double backticks (`` ... ``)"
                        .to_owned(),
                ),
            );
        }
    }
}

/// Returns `true` when `text` has a single-backtick inline span split by an inner template literal.
fn has_broken_nested_template_backticks(text: &str) -> bool {
    // Strip fenced code blocks before scanning inline Markdown spans.
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        // Strip balanced double-backtick spans first, then single-backtick spans.
        // In broken nested single-backtick code like `` `fetch(`${url}`)` ``, CommonMark pairs
        // the 1st and 2nd backticks, leaving `${url}` exposed outside any code span.
        if line.contains("${") && line.matches('`').count() >= 4 {
            let no_double = DOUBLE_BT_SPAN_RE.replace_all(line, " ");
            let outside_code = SINGLE_BT_SPAN_RE.replace_all(&no_double, " ");
            if outside_code.contains("${") {
                return true;
            }
        }
    }
    false
}

/// Finds standalone identifier/flag cloze answers (len >= 4) that also appear verbatim outside
/// all cloze deletions in the same `text`.
fn find_cloze_self_leaks(text: &str) -> Vec<String> {
    let outside = CLOZE_SPAN_RE.replace_all(text, " ");
    let mut leaked = BTreeSet::new();
    for cap in CLOZE_SPAN_RE.captures_iter(text) {
        let body = &cap[2];
        let ans = body.split("::").next().unwrap_or("").trim();
        if ans.len() < 4
            || !ans
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'/' | b'$' | b'-'))
        {
            continue;
        }
        if contains_standalone_token(&outside, ans) {
            leaked.insert(ans.to_owned());
        }
    }
    leaked.into_iter().collect()
}

fn contains_standalone_token(haystack: &str, needle: &str) -> bool {
    let is_token_byte = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$' | b'-');
    let bytes = haystack.as_bytes();
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0 || !is_token_byte(bytes[abs - 1]);
        let right_idx = abs + needle.len();
        let right_ok = right_idx >= bytes.len() || !is_token_byte(bytes[right_idx]);
        if left_ok && right_ok {
            return true;
        }
        start = abs + needle.len();
    }
    false
}

fn validate_required_fields(card: &RawCard, card_type: CardType) -> Result<(), String> {
    match card_type {
        CardType::Basic | CardType::BasicReversed => {
            if card.front.is_none() || card.back.is_none() {
                return Err("basic card requires both `front` and `back`".to_owned());
            }
        }
        CardType::Cloze => {
            if card.text.is_none() {
                return Err("cloze card requires `text`".to_owned());
            }
        }
        CardType::Mcq => {
            if card.prompt.is_none() || card.options.is_none() {
                return Err("mcq card requires both `prompt` and `options`".to_owned());
            }
        }
        CardType::Leetcode => {
            if card.intuition.is_none() || card.approaches.is_none() {
                return Err("leetcode card requires both `intuition` and `approaches`".to_owned());
            }
        }
        CardType::CodeOutput => {
            if card.code.is_none() || card.output.is_none() || card.explanation.is_none() {
                return Err(
                    "code-output card requires `code`, `output`, and `explanation`".to_owned(),
                );
            }
        }
        CardType::BugHunt => {
            if card.bad_code.is_none() || card.good_code.is_none() || card.bug.is_none() {
                return Err("bug-hunt card requires `bad_code`, `good_code`, and `bug`".to_owned());
            }
        }
        CardType::Api => {
            if card.symbol.is_none() || card.summary.is_none() {
                return Err("api card requires both `symbol` and `summary`".to_owned());
            }
        }
        CardType::Comparison => {
            if card.items.is_none() || card.criteria.is_none() {
                return Err("comparison card requires both `items` and `criteria`".to_owned());
            }
        }
        CardType::Custom => {
            if card.fields.is_none() {
                return Err("custom card requires `fields`".to_owned());
            }
        }
    }
    Ok(())
}

fn find_incompatible_fields(card: &RawCard, card_type: CardType) -> Vec<&'static str> {
    let mut bad = Vec::new();
    if (card.front.is_some() || card.back.is_some())
        && !matches!(card_type, CardType::Basic | CardType::BasicReversed)
    {
        bad.push("front/back");
    }
    if card.text.is_some() && card_type != CardType::Cloze {
        bad.push("text");
    }
    if (card.options.is_some() || card.selection.is_some() || card.shuffle.is_some())
        && card_type != CardType::Mcq
    {
        bad.push("options/selection/shuffle");
    }
    if (card.problem.is_some()
        || card.intuition.is_some()
        || card.approaches.is_some()
        || !card.patterns.is_empty()
        || !card.edge_cases.is_empty()
        || !card.pitfalls.is_empty()
        || !card.follow_ups.is_empty())
        && card_type != CardType::Leetcode
    {
        bad.push("leetcode fields");
    }
    if (card.output.is_some() || card.gotcha.is_some()) && card_type != CardType::CodeOutput {
        bad.push("output/gotcha");
    }
    if (card.bad_code.is_some() || card.good_code.is_some() || card.bug.is_some())
        && card_type != CardType::BugHunt
    {
        bad.push("bad_code/good_code/bug");
    }
    if (card.symbol.is_some()
        || card.signature.is_some()
        || card.summary.is_some()
        || card.when_to_use.is_some()
        || !card.code_examples.is_empty()
        || !card.alternatives.is_empty()
        || card.bidirectional.is_some())
        && card_type != CardType::Api
    {
        bad.push("api fields");
    }
    if (card.items.is_some() || card.criteria.is_some()) && card_type != CardType::Comparison {
        bad.push("items/criteria");
    }
    if (card.model.is_some() || card.fields.is_some()) && card_type != CardType::Custom {
        bad.push("model/fields");
    }
    if card.code.is_some() && !matches!(card_type, CardType::Mcq | CardType::CodeOutput) {
        bad.push("code");
    }
    bad
}

fn collect_markdown_local_images(card: &RawCard) -> Vec<String> {
    let mut texts: Vec<&str> = Vec::new();
    for opt in [
        card.front.as_deref(),
        card.back.as_deref(),
        card.text.as_deref(),
        card.prompt.as_deref(),
        card.explanation.as_deref(),
        card.hint.as_deref(),
        card.extra.as_deref(),
        card.intuition.as_deref(),
        card.bug.as_deref(),
        card.summary.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        texts.push(opt);
    }
    if let Some(opts) = &card.options {
        for o in opts {
            texts.push(&o.text);
            if let Some(w) = &o.why {
                texts.push(w);
            }
        }
    }
    let mut urls = Vec::new();
    for text in texts {
        for cap in MD_IMAGE_RE.captures_iter(text) {
            let url = cap[1].trim();
            if !(url.is_empty()
                || url.starts_with('#')
                || url.starts_with("//")
                || url.starts_with("http://")
                || url.starts_with("https://")
                || url.starts_with("data:")
                || url.starts_with("mailto:"))
            {
                urls.push(url.to_owned());
            }
        }
    }
    urls
}

fn collect_card_snippets(card: &RawCard) -> Vec<&CodeSnippet> {
    let mut out = Vec::new();
    if let Some(s) = &card.code {
        out.push(s);
    }
    if let Some(s) = &card.bad_code {
        out.push(s);
    }
    if let Some(s) = &card.good_code {
        out.push(s);
    }
    for s in &card.code_examples {
        out.push(s);
    }
    if let Some(approaches) = &card.approaches {
        for approach in approaches {
            for s in &approach.implementations {
                out.push(s);
            }
        }
    }
    out
}

#[expect(
    clippy::too_many_lines,
    reason = "validates path containment, region matching, and line bounds together"
)]
fn check_code_snippet(
    topic_file: &Path,
    snippet: &CodeSnippet,
    fallback_lang: Option<&str>,
    span: &Span,
    canon_root: Option<&Path>,
    config: &LintConfig,
    diagnostics: &mut Vec<Diagnostic>,
) {
    // W013: unknown-code-lang — check both inline and external snippets before returning early.
    if let Some(is_known) = config.is_known_lang {
        let ext_lang = snippet
            .file
            .as_deref()
            .and_then(|f| Path::new(f).extension().and_then(|e| e.to_str()));
        let effective_lang = snippet.lang.as_deref().or(ext_lang).or(fallback_lang);
        if let Some(lang) = effective_lang
            && !is_known(lang)
        {
            push_diag(
                diagnostics,
                config,
                "W013",
                "unknown-code-lang",
                Severity::Warning,
                topic_file,
                span.clone(),
                format!(
                    "code snippet language '{lang}' is not recognized by syntect and will fall back to plain text"
                ),
                Some("use a standard language token or extension supported by syntect".to_owned()),
            );
        }
    }

    let Some(rel_file) = &snippet.file else {
        return;
    };
    let base_dir = topic_file.parent().unwrap_or_else(|| Path::new("."));
    let candidate = base_dir.join(rel_file);
    let Ok(canonical) = fs::canonicalize(candidate) else {
        push_diag(
            diagnostics,
            config,
            "E006",
            "invalid-code-source",
            Severity::Error,
            topic_file,
            span.clone(),
            format!("code snippet file '{rel_file}' does not exist"),
            Some("check the path relative to the topic YAML file".to_owned()),
        );
        return;
    };

    if !config.allow_external_files
        && let Some(root) = canon_root
        && !canonical.starts_with(root)
    {
        push_diag(
            diagnostics,
            config,
            "E006",
            "invalid-code-source",
            Severity::Error,
            topic_file,
            span.clone(),
            format!("code snippet file '{rel_file}' escapes workspace root"),
            Some(
                "keep snippet files inside the workspace or pass --allow-external-files".to_owned(),
            ),
        );
        return;
    }

    let Ok(content) = fs::read_to_string(&canonical) else {
        push_diag(
            diagnostics,
            config,
            "E006",
            "invalid-code-source",
            Severity::Error,
            topic_file,
            span.clone(),
            format!("code snippet file '{rel_file}' is not valid UTF-8"),
            None,
        );
        return;
    };

    if let Some(region_name) = &snippet.region {
        let mut matches = 0usize;
        let mut depth = 0usize;
        for line in content.lines() {
            if depth == 0 {
                if let Some(cap) = REGION_START_RE.captures(line)
                    && cap
                        .get(1)
                        .is_some_and(|m| m.as_str().eq_ignore_ascii_case(region_name))
                {
                    matches += 1;
                    depth = 1;
                }
            } else if END_REGION_RE.is_match(line) {
                depth -= 1;
            } else if REGION_START_RE.is_match(line) {
                depth += 1;
            }
        }
        if matches != 1 || depth != 0 {
            push_diag(
                diagnostics,
                config,
                "E005",
                "missing-code-region",
                Severity::Error,
                topic_file,
                span.clone(),
                format!(
                    "region '{region_name}' in '{rel_file}' is missing, duplicated, or unclosed"
                ),
                Some(
                    "ensure exactly one matching `#region <name>` / `#endregion` pair exists"
                        .to_owned(),
                ),
            );
        }
    }

    if let Some(lines_spec) = &snippet.lines {
        let total_lines = content.lines().count();
        let valid_bounds = parse_line_range(lines_spec)
            .is_some_and(|(start, end)| start >= 1 && start <= end && end <= total_lines);
        if !valid_bounds {
            push_diag(
                diagnostics,
                config,
                "E006",
                "invalid-code-source",
                Severity::Error,
                topic_file,
                span.clone(),
                format!(
                    "line range '{lines_spec}' is out of bounds for '{rel_file}' ({total_lines} lines)"
                ),
                None,
            );
        }
    }
}

fn check_asset_path(
    topic_file: &Path,
    rel_path: &str,
    field_name: &str,
    span: &Span,
    canon_root: Option<&Path>,
    config: &LintConfig,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let base_dir = topic_file.parent().unwrap_or_else(|| Path::new("."));
    let candidate = base_dir.join(rel_path);
    check_resolved_asset_path(
        topic_file,
        &candidate,
        field_name,
        span,
        canon_root,
        config,
        diagnostics,
    );
}

fn check_resolved_asset_path(
    topic_file: &Path,
    candidate: &Path,
    field_name: &str,
    span: &Span,
    canon_root: Option<&Path>,
    config: &LintConfig,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let rel_path = candidate.display();
    let Ok(canonical) = fs::canonicalize(candidate) else {
        push_diag(
            diagnostics,
            config,
            "E007",
            "missing-media-asset",
            Severity::Error,
            topic_file,
            span.clone(),
            format!("{field_name} path '{rel_path}' does not exist"),
            Some("verify the asset path relative to the declaring YAML file".to_owned()),
        );
        return;
    };

    if !config.allow_external_files
        && let Some(root) = canon_root
        && !canonical.starts_with(root)
    {
        push_diag(
            diagnostics,
            config,
            "E007",
            "missing-media-asset",
            Severity::Error,
            topic_file,
            span.clone(),
            format!("{field_name} path '{rel_path}' escapes workspace root"),
            None,
        );
    }
}

fn parse_line_range(spec: &str) -> Option<(usize, usize)> {
    if let Some((a, b)) = spec.split_once('-') {
        Some((a.parse().ok()?, b.parse().ok()?))
    } else {
        let n = spec.parse().ok()?;
        Some((n, n))
    }
}

fn find_card_span(raw_source: &str, card_id: Option<&str>, index: usize) -> Span {
    if let Some(id) = card_id {
        let needles = [
            format!("id: {id}"),
            format!("id: \"{id}\""),
            format!("id: '{id}'"),
        ];
        for (i, line) in raw_source.lines().enumerate() {
            for needle in &needles {
                if let Some(col) = line.find(needle) {
                    return Span {
                        line: i + 1,
                        col: col + 1,
                        end_line: i + 1,
                        end_col: col + needle.len() + 1,
                    };
                }
            }
        }
    }

    // Locate the index-th sequence entry under the top-level `cards:` key.
    let mut in_cards = false;
    let mut card_indent: Option<usize> = None;
    let mut seen = 0usize;
    for (i, line) in raw_source.lines().enumerate() {
        let trimmed = line.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - trimmed.len();
        if !in_cards {
            if indent == 0 && trimmed.starts_with("cards:") {
                in_cards = true;
            }
            continue;
        }
        if indent == 0 && !trimmed.starts_with('-') {
            break;
        }
        if trimmed.starts_with("- ") || trimmed == "-" {
            let target_indent = *card_indent.get_or_insert(indent);
            if indent == target_indent {
                if seen == index {
                    return Span {
                        line: i + 1,
                        col: indent + 1,
                        end_line: i + 1,
                        end_col: line.len() + 1,
                    };
                }
                seen += 1;
            }
        }
    }

    Span::default()
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal diagnostic builder helper"
)]
fn push_diag(
    diagnostics: &mut Vec<Diagnostic>,
    config: &LintConfig,
    code: &str,
    rule: &str,
    default_severity: Severity,
    file: &Path,
    span: Span,
    message: String,
    help: Option<String>,
) {
    let effective = match config.rules.get(rule) {
        Some(RuleLevel::Off) => return,
        Some(RuleLevel::Info) => Severity::Info,
        Some(RuleLevel::Warning) => Severity::Warning,
        Some(RuleLevel::Error) => Severity::Error,
        None => default_severity,
    };
    diagnostics.push(Diagnostic {
        code: code.to_owned(),
        rule: rule.to_owned(),
        severity: effective,
        file: file.to_path_buf(),
        span,
        message,
        help,
    });
}

/// Minimum token count required before fuzzy Jaccard matching triggers `W011`.
const DUPLICATE_PROMPT_MIN_TOKENS: usize = 4;
/// Jaccard token similarity threshold (`>= 0.85`) for prose near-duplicate prompts.
const DUPLICATE_PROMPT_JACCARD_THRESHOLD: f64 = 0.85;

/// Prompt signature extracted from a card for within-topic `W011` (`duplicate-prompt`) checks.
enum PromptSignature {
    /// Prose prompt eligible for exact match or Jaccard token similarity.
    Prose {
        normalized: String,
        tokens: BTreeSet<String>,
    },
    /// Code-driven card (`code-output` / `bug-hunt`): exact `(prompt, code_identity)` match only
    /// so distinct traces or bug hunts sharing generic prompts never false-positive.
    ExactCode {
        normalized_prompt: String,
        code_identity: String,
    },
}

fn check_duplicate_prompts(
    loaded: &LoadedTopic,
    cards: &[RawCard],
    config: &LintConfig,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut seen: Vec<(String, PromptSignature)> = Vec::new();

    for (idx, card) in cards.iter().enumerate() {
        let Some(card_type) = card.card_type.or(loaded.effective_defaults.card_type) else {
            continue;
        };
        let Some(sig) = extract_prompt_signature(loaded, card, card_type) else {
            continue;
        };
        let label = card
            .id
            .as_ref()
            .map_or_else(|| format!("index {idx}"), |id| id.as_str().to_owned());

        let duplicate_of = seen.iter().find_map(|(prev_label, prev_sig)| {
            if signatures_match(prev_sig, &sig) {
                Some(prev_label.as_str())
            } else {
                None
            }
        });

        if let Some(prev_label) = duplicate_of {
            let span = find_card_span(
                &loaded.raw_source,
                card.id.as_ref().map(abrufen_schema::LocalCardId::as_str),
                idx,
            );
            push_diag(
                diagnostics,
                config,
                "W011",
                "duplicate-prompt",
                Severity::Warning,
                &loaded.path,
                span,
                format!("card '{label}' has a near-duplicate prompt with card '{prev_label}'"),
                Some("merge duplicate cards or differentiate their prompts clearly".to_owned()),
            );
        } else {
            seen.push((label, sig));
        }
    }
}

fn extract_prompt_signature(
    loaded: &LoadedTopic,
    card: &RawCard,
    card_type: CardType,
) -> Option<PromptSignature> {
    match card_type {
        CardType::Basic | CardType::BasicReversed => build_prose_signature(card.front.as_deref()?),
        CardType::Cloze => {
            let stripped = strip_cloze_wrappers(card.text.as_deref()?);
            build_prose_signature(&stripped)
        }
        CardType::Mcq => build_prose_signature(card.prompt.as_deref()?),
        CardType::Api => build_prose_signature(card.symbol.as_deref()?),
        CardType::Comparison => {
            let raw = card
                .prompt
                .clone()
                .or_else(|| card.items.as_ref().map(|items| items.join(" vs ")))?;
            build_prose_signature(&raw)
        }
        CardType::Leetcode => {
            let title = card
                .problem
                .as_ref()
                .or_else(|| {
                    loaded
                        .document
                        .topic
                        .as_ref()
                        .and_then(|t| t.problem.as_ref())
                })
                .map(|p| p.title.as_str())
                .unwrap_or_default();
            let intuition = card.intuition.as_deref().unwrap_or_default();
            build_prose_signature(&format!("{title} {intuition}"))
        }
        CardType::CodeOutput => {
            let prompt = normalize_prose(card.prompt.as_deref().unwrap_or_default());
            let code_id = snippet_identity(card.code.as_ref()?);
            if code_id.is_empty() {
                return None;
            }
            Some(PromptSignature::ExactCode {
                normalized_prompt: prompt,
                code_identity: code_id,
            })
        }
        CardType::BugHunt => {
            let prompt = normalize_prose(card.prompt.as_deref().unwrap_or_default());
            let code_id = snippet_identity(card.bad_code.as_ref()?);
            if code_id.is_empty() {
                return None;
            }
            Some(PromptSignature::ExactCode {
                normalized_prompt: prompt,
                code_identity: code_id,
            })
        }
        CardType::Custom => None,
    }
}

fn build_prose_signature(raw: &str) -> Option<PromptSignature> {
    let normalized = normalize_prose(raw);
    if normalized.is_empty() {
        return None;
    }
    let tokens: BTreeSet<String> = normalized.split_whitespace().map(str::to_owned).collect();
    Some(PromptSignature::Prose { normalized, tokens })
}

fn normalize_prose(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    out.trim().to_owned()
}

/// Strips `{{cN::answer::hint}}` wrappers to retain only the underlying cloze answer text.
fn strip_cloze_wrappers(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("{{c") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        if let Some(colon_pos) = after.find("::")
            && after[..colon_pos].bytes().all(|b| b.is_ascii_digit())
        {
            let body = &after[colon_pos + 2..];
            if let Some(end_pos) = body.find("}}") {
                let inner = &body[..end_pos];
                let answer = inner.split("::").next().unwrap_or(inner);
                out.push_str(answer);
                rest = &body[end_pos + 2..];
                continue;
            }
        }
        out.push_str("{{c");
        rest = after;
    }
    out.push_str(rest);
    out
}

fn snippet_identity(snippet: &CodeSnippet) -> String {
    if let Some(code) = &snippet.code {
        code.trim().to_owned()
    } else if let Some(file) = &snippet.file {
        format!(
            "file:{file}|region:{}|lines:{}",
            snippet.region.as_deref().unwrap_or(""),
            snippet.lines.as_deref().unwrap_or("")
        )
    } else {
        String::new()
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "card prompt token counts are small (< 1000), well within exact f64 range"
)]
fn signatures_match(a: &PromptSignature, b: &PromptSignature) -> bool {
    match (a, b) {
        (
            PromptSignature::ExactCode {
                normalized_prompt: pa,
                code_identity: ca,
            },
            PromptSignature::ExactCode {
                normalized_prompt: pb,
                code_identity: cb,
            },
        ) => pa == pb && ca == cb,
        (
            PromptSignature::Prose {
                normalized: na,
                tokens: ta,
            },
            PromptSignature::Prose {
                normalized: nb,
                tokens: tb,
            },
        ) => {
            if na == nb {
                return true;
            }
            if ta.len() < DUPLICATE_PROMPT_MIN_TOKENS || tb.len() < DUPLICATE_PROMPT_MIN_TOKENS {
                return false;
            }
            let intersection = ta.intersection(tb).count();
            let union = ta.union(tb).count();
            union > 0 && (intersection as f64 / union as f64) >= DUPLICATE_PROMPT_JACCARD_THRESHOLD
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use abrufen_schema::{DiscoveryMode, load_topics};
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn catches_mcq_single_multiple_correct_and_positional_shuffle() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("mcq.yaml");
        fs::write(
            &file,
            r"
schema_version: 1
topic:
  id: go.mcq
  name: MCQ
cards:
  - id: bad-single
    type: mcq
    prompt: Which are true?
    options:
      - text: Option A
        correct: true
      - text: All of the above
        correct: true
",
        )
        .expect("write");

        let topics = load_topics(&[file], DiscoveryMode::Standalone).expect("load");
        let report = lint_topics(
            &topics,
            &LintConfig {
                strict: StrictMode::Strict,
                ..LintConfig::default()
            },
        );
        let codes: Vec<&str> = report.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains(&"E010"), "expected E010 in {codes:?}");
        assert!(codes.contains(&"W001"), "expected W001 in {codes:?}");
        assert!(report.should_fail(WarnPolicy::AllowWarnings));
    }

    #[test]
    fn catches_duplicate_topic_id_and_comparison_arity() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(
            dir.path().join("a.yaml"),
            r"
schema_version: 1
topic:
  id: shared.id
  name: A
cards:
  - id: cmp
    type: comparison
    items: [Rc, Arc]
    criteria:
      - aspect: Thread-safe
        values: [Single-thread, Multi-thread, Extra]
",
        )
        .expect("write a");
        fs::write(
            dir.path().join("b.yaml"),
            r"
schema_version: 1
topic:
  id: shared.id
  name: B
cards: []
",
        )
        .expect("write b");

        let topics = load_topics(&[dir.path().to_path_buf()], DiscoveryMode::InheritAncestors)
            .expect("load");
        let report = lint_topics(&topics, &LintConfig::default());
        let codes: Vec<&str> = report.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains(&"E003"), "expected E003 in {codes:?}");
        assert!(codes.contains(&"E009"), "expected E009 in {codes:?}");
        assert!(codes.contains(&"W007"), "expected W007 in {codes:?}");
    }

    #[test]
    fn catches_all_core_rules_and_reports_accurate_spans_and_formats() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("rules.yaml");
        fs::write(
            &file,
            r"
schema_version: 1
topic:
  id: demo.rules
  name: Rules
  related: [missing.topic]
cards:
  - type: basic
    front: 'Missing ![img](./nope.png)'
    back: Answer
    options:
      - text: Straggler A
        correct: true
      - text: Straggler B
        correct: false
  - id: dup
    type: cloze
    text: 'First {{c1::a}} and third {{c3::b}}'
    status: draft
  - id: dup
    type: leetcode
    intuition: Think carefully
    approaches:
      - name: Brute
        time: O(n^2)
        space: O(1)
  - id: bad-custom
    type: custom
    fields:
      Front: hi
",
        )
        .expect("write");

        let topics = load_topics(&[file], DiscoveryMode::InheritAncestors).expect("load");
        let report = lint_topics(
            &topics,
            &LintConfig {
                workspace_root: Some(dir.path().to_path_buf()),
                ..LintConfig::default()
            },
        );
        let codes: Vec<&str> = report.diagnostics.iter().map(|d| d.code.as_str()).collect();
        for expected in [
            "E004", "E007", "E014", "E015", "W004", "W005", "W006", "W009", "W010",
        ] {
            assert!(
                codes.contains(&expected),
                "expected {expected} in {codes:?}"
            );
        }

        // Verify W006 span points at the actual card line (line 8), not line 1.
        let w006 = report
            .diagnostics
            .iter()
            .find(|d| d.code == "W006")
            .expect("W006");
        assert!(
            w006.span.line >= 7,
            "unexpected W006 line: {}",
            w006.span.line
        );

        // Verify JSON and SARIF formatters produce valid JSON.
        let json_out = report.format_json().expect("json");
        let parsed_json: serde_json::Value = serde_json::from_str(&json_out).expect("parse json");
        assert_eq!(parsed_json["schema_version"], 1);

        let sarif_out = report.format_sarif().expect("sarif");
        let parsed_sarif: serde_json::Value =
            serde_json::from_str(&sarif_out).expect("parse sarif");
        assert_eq!(parsed_sarif["version"], "2.1.0");
    }

    #[test]
    fn default_max_cards_per_topic_is_100() {
        assert_eq!(LintConfig::default().max_cards_per_topic, 100);
    }

    fn load_inline_topic(yaml: &str) -> LoadedTopic {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let file = dir.path().join("topic.yaml");
        fs::write(&file, yaml).expect("write yaml");
        abrufen_schema::load_topics(&[file], abrufen_schema::DiscoveryMode::Standalone)
            .expect("load topic")
            .into_iter()
            .next()
            .expect("one topic")
    }

    #[test]
    fn w011_flags_duplicate_and_near_duplicate_prompts_without_false_positive_on_code() {
        let yaml = r"
schema_version: 1
topic:
  id: dup.test
  name: Dup Test
cards:
  - id: c1
    type: basic
    front: What is the time complexity of binary search on a sorted array?
    back: O(log n)
  - id: c2
    type: basic
    front: What is the time complexity of binary search on sorted array?
    back: Logarithmic time.
  - id: bh1
    type: bug-hunt
    prompt: Find the bug
    bad_code:
      lang: python
      code: |
        res[i] = suffix
    good_code:
      lang: python
      code: |
        res[i] *= suffix
    bug: Overwrites instead of multiplying.
  - id: bh2
    type: bug-hunt
    prompt: Find the bug
    bad_code:
      lang: python
      code: |
        prefix *= nums[i]
        res[i] = prefix
    good_code:
      lang: python
      code: |
        res[i] = prefix
        prefix *= nums[i]
    bug: Updates prefix before assigning.
";
        let report = lint_topics(&[load_inline_topic(yaml)], &LintConfig::default());
        let w011: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "W011")
            .collect();
        assert_eq!(w011.len(), 1);
        assert!(w011[0].message.contains("c2"));
        assert!(w011[0].message.contains("c1"));
    }

    #[test]
    fn w012_flags_excessive_cloze_deletions_with_configurable_threshold() {
        let yaml = r#"
schema_version: 1
topic:
  id: cloze.max
  name: Cloze Max
cards:
  - id: c1
    type: cloze
    text: "{{c1::a}} {{c2::b}} {{c3::c}} {{c4::d}} {{c5::e}} {{c6::f}}"
"#;
        let report = lint_topics(&[load_inline_topic(yaml)], &LintConfig::default());
        assert!(report.diagnostics.iter().any(|d| d.code == "W012"));

        let relaxed = LintConfig {
            max_cloze_deletions: 6,
            ..LintConfig::default()
        };
        let report_ok = lint_topics(&[load_inline_topic(yaml)], &relaxed);
        assert!(!report_ok.diagnostics.iter().any(|d| d.code == "W012"));
    }

    #[test]
    fn w013_flags_unknown_code_lang_on_inline_snippets() {
        let yaml = r#"
schema_version: 1
topic:
  id: lang.test
  name: Lang Test
cards:
  - id: c1
    type: code-output
    code:
      lang: nonexistentlang
      code: "print(1)"
    output: "1"
    explanation: Prints 1.
"#;
        let cfg = LintConfig {
            is_known_lang: Some(|lang| matches!(lang, "python" | "rust" | "txt")),
            ..LintConfig::default()
        };
        let report = lint_topics(&[load_inline_topic(yaml)], &cfg);
        assert!(report.diagnostics.iter().any(|d| d.code == "W013"));
    }

    #[test]
    fn w014_flags_empty_cloze_and_triple_brace_collision() {
        let yaml = r#"
schema_version: 1
topic:
  id: cloze.hazard
  name: Cloze Hazard
cards:
  - id: c1
    type: cloze
    text: "Empty deletion: {{c1::}}."
  - id: c2
    type: cloze
    text: "JSX collision: `<p>{items.{{c1::join(' ')}}}</p>`."
  - id: c3
    type: cloze
    text: "Clean spaced JSX: `<p>{ items.{{c1::join(' ')}} }</p>`."
"#;
        let report = lint_topics(&[load_inline_topic(yaml)], &LintConfig::default());
        let w014: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "W014")
            .collect();
        assert_eq!(w014.len(), 2);
    }

    #[test]
    fn w015_flags_mcq_option_missing_why() {
        let yaml = r"
schema_version: 1
topic:
  id: mcq.why
  name: MCQ Why
cards:
  - id: m1
    type: mcq
    prompt: Pick one
    options:
      - text: Right
        correct: true
        why: Explains why right.
      - text: Wrong
        correct: false
";
        let report = lint_topics(&[load_inline_topic(yaml)], &LintConfig::default());
        assert_eq!(
            report
                .diagnostics
                .iter()
                .filter(|d| d.code == "W015")
                .count(),
            1
        );
    }

    #[test]
    fn w016_flags_raw_html_in_api_alt_and_nested_template_backticks() {
        let yaml = r#"
schema_version: 1
topic:
  id: md.hazard
  name: Markdown Hazard
cards:
  - id: a1
    type: api
    symbol: vite-plugin-svgr
    summary: Imports SVGs as components.
    alternatives:
      - name: Static SVG <img> import
        difference: Uses URL import.
  - id: b1
    type: basic
    front: How to delete an item?
    back: "Call `fetch(`${baseUrl}/${id}`, { method: 'DELETE' })`."
  - id: b2
    type: basic
    front: Clean double backticks?
    back: "Call ``fetch(`${baseUrl}/${id}`, { method: 'DELETE' })``."
"#;
        let report = lint_topics(&[load_inline_topic(yaml)], &LintConfig::default());
        let w016: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "W016")
            .collect();
        assert_eq!(w016.len(), 2);
    }

    #[test]
    fn w017_flags_cloze_self_leak_as_info_by_default() {
        let yaml = r#"
schema_version: 1
topic:
  id: cloze.leak
  name: Cloze Leak
cards:
  - id: c1
    type: cloze
    text: "Run `npm install {{c1::json-server}}` and add `json-server -p 3001 db.json`."
  - id: c2
    type: cloze
    text: "Install the mock REST server via `npm install {{c1::json-server}}`."
"#;
        let report = lint_topics(&[load_inline_topic(yaml)], &LintConfig::default());
        let w017: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == "W017")
            .collect();
        assert_eq!(w017.len(), 1);
        assert_eq!(w017[0].severity, Severity::Info);
        assert!(w017[0].message.contains("json-server"));
    }
}
