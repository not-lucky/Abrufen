//! Testable CLI command execution, configuration precedence, and stream-disciplined handlers.

mod preview;
mod test_runner;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use abrufen_apkg::{
    BundledMedia, CompiledNote, DraftPolicy, TimestampMode, canonical_models, compile_cards,
    write_apkg,
};
use abrufen_lint::{
    Diagnostic, LinkScope, LintConfig, LintReport, LintSummary, RuleLevel, Severity, Span,
    StrictMode, WarnPolicy, lint_topics,
};
use abrufen_schema::{
    CardStatus, DiscoveryError, DiscoveryMode, LoadedTopic, ParseError, SCHEMA_V1_JSON,
    load_topics, resolve_card,
};
use abrufen_sync::{OrphanScan, PrunePolicy, SyncConfig, SyncMode, sync_notes};
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use clap_complete::Shell;
use notify::RecursiveMode;
use notify_debouncer_mini::new_debouncer;
use serde::Deserialize;

/// Exit code for success.
pub const EXIT_OK: u8 = 0;
/// Exit code for runtime, I/O, packaging, or `AnkiConnect` error.
pub const EXIT_RUNTIME: u8 = 1;
/// Exit code for YAML/schema validation or lint failure.
pub const EXIT_LINT: u8 = 2;
/// Exit code for CLI argument parsing or invalid flag combination.
pub const EXIT_USAGE: u8 = 3;

/// Abrufen — declarative YAML-to-Anki compiler, linter, and sync CLI.
#[derive(Debug, Parser)]
#[command(name = "abrufen", version, about)]
pub struct Cli {
    /// Path to `abrufen.toml` (auto-discovered upward if omitted).
    #[arg(short, long, global = true, env = "ABRUFEN_CONFIG")]
    pub config: Option<PathBuf>,

    /// Control ANSI color output.
    #[arg(long, global = true, value_enum, default_value_t = ColorChoice::Auto)]
    pub color: ColorChoice,

    /// Increase diagnostic verbosity on stderr.
    #[arg(short, long, global = true, conflicts_with = "quiet")]
    pub verbose: bool,

    /// Suppress non-critical stderr output.
    #[arg(short, long, global = true, conflicts_with = "verbose")]
    pub quiet: bool,

    /// Subcommand to execute.
    #[command(subcommand)]
    pub command: Command,
}

/// Color mode flag.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ColorChoice {
    /// Automatic TTY / `NO_COLOR` detection.
    Auto,
    /// Always emit ANSI colors.
    Always,
    /// Never emit ANSI colors.
    Never,
}

/// Top-level CLI subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Compile topic YAML files or directories into a deterministic `.apkg` archive.
    Build(BuildArgs),
    /// Validate YAML syntax, JSON Schema v1, MCQ sanity, and cohesion rules.
    Lint(LintArgs),
    /// Compile and sync incremental updates to Anki Desktop via `AnkiConnect`.
    Sync(SyncArgs),
    /// Scaffold a new Abrufen deck repository.
    Init(InitArgs),
    /// Inspect resolved deck hierarchy, card counts, and tags.
    Inspect(InspectArgs),
    /// Compile topics and preview generated Anki notes without writing an `.apkg` archive.
    Preview(PreviewArgs),
    /// Schema utilities (`export`).
    Schema {
        /// Schema action.
        #[command(subcommand)]
        action: SchemaAction,
    },
    /// Syntax-check and execute code snippets (`code-output`, `bug-hunt`, `leetcode`, `api`).
    Test(TestArgs),
    /// Generate shell completion scripts.
    Completions {
        /// Target shell (`bash`, `zsh`, `fish`, `powershell`).
        shell: Shell,
    },
}

/// Arguments for `abrufen build`.
#[derive(Debug, clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent clap CLI boolean flags"
)]
pub struct BuildArgs {
    /// Topic YAML files or directories to compile.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Output `.apkg` file path.
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// ZIP entry timestamp mode (`epoch` for deterministic builds, `now` for current time).
    #[arg(long, value_enum, default_value_t = TimestampArg::Epoch)]
    pub timestamp: TimestampArg,
    /// Disable upward `_deck.yaml` inheritance.
    #[arg(long)]
    pub standalone: bool,
    /// Include `status: draft` cards (tagged `abrufen::draft`).
    #[arg(long)]
    pub include_drafts: bool,
    /// Allow external code/media paths outside the workspace root.
    #[arg(long)]
    pub allow_external_files: bool,
    /// Enable strict cohesion checks and promote positional MCQ shuffle to error.
    #[arg(long, env = "ABRUFEN_STRICT")]
    pub strict: bool,
    /// Fail build if any lint warning is emitted.
    #[arg(long, env = "ABRUFEN_DENY_WARNINGS")]
    pub deny_warnings: bool,
    /// Watch input paths and rebuild automatically on changes (250ms debounce).
    #[arg(long)]
    pub watch: bool,
    /// Print the written `.apkg` path to stdout.
    #[arg(long)]
    pub print_output_path: bool,
}

/// Timestamp CLI argument.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum TimestampArg {
    /// Fixed canonical epoch `2020-01-01T00:00:00Z`.
    Epoch,
    /// Current wall-clock timestamp.
    Now,
}

/// Arguments for `abrufen lint`.
#[derive(Debug, clap::Args)]
pub struct LintArgs {
    /// Topic YAML files or directories to lint.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Enable strict cohesion checks.
    #[arg(long, env = "ABRUFEN_STRICT")]
    pub strict: bool,
    /// Fail with exit code 2 on warnings.
    #[arg(long, env = "ABRUFEN_DENY_WARNINGS")]
    pub deny_warnings: bool,
    /// Override `max_cards_per_topic` threshold.
    #[arg(long)]
    pub max_cards: Option<usize>,
    /// Override `max_cloze_deletions` threshold before `W012` triggers.
    #[arg(long)]
    pub max_cloze_deletions: Option<usize>,
    /// Diagnostic output format.
    #[arg(long, value_enum, default_value_t = LintFormat::Text)]
    pub format: LintFormat,
    /// Disable upward `_deck.yaml` inheritance and cross-file `related` checks.
    #[arg(long)]
    pub standalone: bool,
}

/// Lint output format.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum LintFormat {
    /// Human-readable text on stderr.
    Text,
    /// Versioned JSON on stdout.
    Json,
    /// SARIF 2.1.0 on stdout.
    Sarif,
}

/// Arguments for `abrufen sync`.
#[derive(Debug, clap::Args)]
pub struct SyncArgs {
    /// Topic YAML files or directories to sync.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// `AnkiConnect` endpoint URL.
    #[arg(long, env = "ABRUFEN_ANKICONNECT_URL")]
    pub url: Option<String>,
    /// Compute sync plan without mutating Anki.
    #[arg(long)]
    pub dry_run: bool,
    /// Delete orphaned notes from Anki.
    #[arg(long)]
    pub prune: bool,
    /// Include `status: draft` cards.
    #[arg(long)]
    pub include_drafts: bool,
    /// Sync only cards belonging to these `topic.id` values (repeatable).
    #[arg(long = "topic")]
    pub topic: Vec<String>,
    /// Sync only cards carrying at least one of these tags (repeatable).
    #[arg(long = "filter")]
    pub filter: Vec<String>,
    /// Output format (`text` or `json`).
    #[arg(long, value_enum, default_value_t = SyncFormat::Text)]
    pub format: SyncFormat,
}

/// Sync output format.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SyncFormat {
    /// Human-readable summary on stderr.
    Text,
    /// Versioned JSON on stdout.
    Json,
}

/// Arguments for `abrufen init`.
#[derive(Debug, clap::Args)]
pub struct InitArgs {
    /// Target directory to scaffold (defaults to current directory).
    #[arg(default_value = ".")]
    pub dir: PathBuf,
    /// Starter template preset.
    #[arg(long, value_enum, default_value_t = InitTemplate::General)]
    pub template: InitTemplate,
}

/// Repository starter template.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum InitTemplate {
    /// General software engineering starter deck.
    General,
    /// Algorithmic problem-solving starter deck.
    Leetcode,
    /// Minimal single-card starter deck.
    Minimal,
}

/// Arguments for `abrufen inspect`.
#[derive(Debug, clap::Args)]
pub struct InspectArgs {
    /// Topic YAML files or directories to inspect.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Output format (`table`, `json`, `dot`).
    #[arg(long, value_enum, default_value_t = InspectFormat::Table)]
    pub format: InspectFormat,
    /// Disable upward `_deck.yaml` inheritance.
    #[arg(long)]
    pub standalone: bool,
    /// Print per-topic card-type coverage breakdown.
    #[arg(long)]
    pub stats: bool,
}

/// Inspect output format.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum InspectFormat {
    /// Human-readable summary table on stdout.
    Table,
    /// Structured JSON on stdout.
    Json,
    /// Graphviz DOT `related` graph on stdout.
    Dot,
}

/// Arguments for `abrufen preview`.
#[derive(Debug, clap::Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent clap CLI boolean flags"
)]
pub struct PreviewArgs {
    /// Topic YAML files or directories to preview.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Output format (`text`, `json`, or `html`).
    #[arg(long, value_enum, default_value_t = PreviewFormat::Text)]
    pub format: PreviewFormat,
    /// Disable upward `_deck.yaml` inheritance.
    #[arg(long)]
    pub standalone: bool,
    /// Include `status: draft` cards (tagged `abrufen::draft`).
    #[arg(long)]
    pub include_drafts: bool,
    /// Allow external code/media paths outside the workspace root.
    #[arg(long)]
    pub allow_external_files: bool,
    /// Serve the interactive HTML preview on a local loopback HTTP server (`--format html` only).
    #[arg(long)]
    pub serve: bool,
    /// Port to bind when `--serve` is enabled (defaults to `8787`, `0` for ephemeral).
    #[arg(long, default_value_t = 8787)]
    pub port: u16,
    /// Watch input paths and automatically rebuild the preview (requires `--serve` or `--output`).
    #[arg(long)]
    pub watch: bool,
    /// Optional output file path (prints to stdout when omitted).
    #[arg(short, long)]
    pub output: Option<PathBuf>,
}

/// Preview output format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PreviewFormat {
    /// Human-readable plain-text preview.
    Text,
    /// Structured JSON preview.
    Json,
    /// Self-contained HTML preview with Bento stylesheet.
    Html,
}

/// Arguments for `abrufen test`.
#[derive(Debug, clap::Args)]
pub struct TestArgs {
    /// Topic YAML files or directories to test.
    #[arg(required = true)]
    pub paths: Vec<PathBuf>,
    /// Opt-in language runner specification (repeatable, e.g. `--runner python3` or `--runner python=/usr/bin/python3`).
    #[arg(short = 'r', long = "runner")]
    pub runner: Vec<String>,
    /// Per-snippet execution timeout in seconds.
    #[arg(long, default_value_t = 5)]
    pub timeout: u64,
    /// Output format (`text` or `json`).
    #[arg(long, value_enum, default_value_t = TestFormat::Text)]
    pub format: TestFormat,
    /// Disable upward `_deck.yaml` inheritance.
    #[arg(long)]
    pub standalone: bool,
    /// Include `status: draft` cards.
    #[arg(long)]
    pub include_drafts: bool,
    /// Allow external code snippets outside the workspace root.
    #[arg(long)]
    pub allow_external_files: bool,
}

/// Output format for `abrufen test`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TestFormat {
    /// Human-readable summary and failures on stderr.
    Text,
    /// Structured JSON on stdout.
    Json,
}

/// Subcommands under `abrufen schema`.
#[derive(Debug, Subcommand)]
pub enum SchemaAction {
    /// Print the embedded Schema v1 JSON Schema (Draft 2020-12).
    Export {
        /// Optional output path (prints to stdout when omitted).
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

#[derive(Debug, Default, Deserialize)]
struct FileConfig {
    #[serde(default)]
    build: FileBuildConfig,
    #[serde(default)]
    sync: FileSyncConfig,
    #[serde(default)]
    lint: FileLintConfig,
}

#[derive(Debug, Default, Deserialize)]
struct FileBuildConfig {
    output: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize)]
struct FileSyncConfig {
    url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct FileLintConfig {
    max_cards_per_topic: Option<usize>,
    max_cloze_deletions: Option<usize>,
    strict: Option<bool>,
    deny_warnings: Option<bool>,
    #[serde(default)]
    rules: BTreeMap<String, RuleLevel>,
}

/// Executes a parsed [`Cli`] command with injectable `stdout` and `stderr` writers.
pub fn run<W1: Write, W2: Write>(cli: Cli, stdout: &mut W1, stderr: &mut W2) -> ExitCode {
    let (file_cfg, config_dir) = match load_file_config(cli.config.as_deref()) {
        Ok(pair) => pair,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return ExitCode::from(EXIT_RUNTIME);
        }
    };
    let code = match cli.command {
        Command::Build(args) => cmd_build(
            &args,
            &file_cfg,
            config_dir.as_deref(),
            cli.verbose,
            cli.quiet,
            stdout,
            stderr,
        ),
        Command::Lint(args) => cmd_lint(
            &args,
            &file_cfg,
            config_dir.as_deref(),
            cli.verbose,
            stdout,
            stderr,
        ),
        Command::Sync(args) => cmd_sync(
            &args,
            &file_cfg,
            config_dir.as_deref(),
            cli.quiet,
            stdout,
            stderr,
        ),
        Command::Init(args) => cmd_init(&args, cli.quiet, stderr),
        Command::Inspect(args) => cmd_inspect(&args, stdout, stderr),
        Command::Preview(args) => cmd_preview(&args, config_dir.as_deref(), stdout, stderr),
        Command::Schema { action } => cmd_schema(&action, stdout, stderr),
        Command::Test(args) => cmd_test(&args, config_dir.as_deref(), cli.quiet, stdout, stderr),
        Command::Completions { shell } => {
            let mut cmd = Cli::command();
            clap_complete::generate(shell, &mut cmd, "abrufen", stdout);
            EXIT_OK
        }
    };
    ExitCode::from(code)
}

const WATCH_DEBOUNCE_MS: u64 = 250;
const WATCH_IGNORED_DIRS: &[&str] = &[".git", ".abrufen-cache", "dist", "target"];

/// Returns `true` when a filesystem watch event path should be ignored by `abrufen build --watch`.
#[must_use]
pub fn should_ignore_watch_path(path: &Path, output_path: &Path) -> bool {
    if path == output_path {
        return true;
    }
    if let (Ok(canon_path), Ok(canon_out)) = (fs::canonicalize(path), fs::canonicalize(output_path))
        && canon_path == canon_out
    {
        return true;
    }
    if path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("apkg"))
    {
        return true;
    }
    for component in path.components() {
        if let Component::Normal(segment) = component
            && let Some(name) = segment.to_str()
            && WATCH_IGNORED_DIRS.contains(&name)
        {
            return true;
        }
    }
    false
}

/// Loads and deduplicates all `build.custom_css_file` stylesheets referenced by `topics`.
///
/// Enforces workspace-root path containment unless `allow_external_files` is enabled.
pub fn load_custom_css(
    topics: &[LoadedTopic],
    workspace_root: Option<&Path>,
    allow_external_files: bool,
) -> Result<Option<String>, String> {
    let canon_root = workspace_root.and_then(|root| fs::canonicalize(root).ok());
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut combined = String::new();

    for topic in topics {
        let Some(candidate) = topic.effective_custom_css_path.as_deref() else {
            continue;
        };
        let canonical = fs::canonicalize(candidate).map_err(|err| {
            format!(
                "failed to read build.custom_css_file '{}': {err}",
                candidate.display()
            )
        })?;

        if !allow_external_files
            && let Some(root) = canon_root.as_deref()
            && !canonical.starts_with(root)
        {
            return Err(format!(
                "build.custom_css_file '{}' escapes workspace root '{}'",
                canonical.display(),
                root.display()
            ));
        }

        if !seen.insert(canonical.clone()) {
            continue;
        }

        let content = fs::read_to_string(&canonical).map_err(|err| {
            format!(
                "failed to read build.custom_css_file '{}': {err}",
                canonical.display()
            )
        })?;
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&content);
    }

    if combined.is_empty() {
        Ok(None)
    } else {
        Ok(Some(combined))
    }
}

fn resolve_build_output_path(args: &BuildArgs, cfg: &FileConfig) -> PathBuf {
    args.output
        .clone()
        .or_else(|| cfg.build.output.clone())
        .unwrap_or_else(|| PathBuf::from("dist/abrufen.apkg"))
}

fn cmd_build<W1: Write, W2: Write>(
    args: &BuildArgs,
    cfg: &FileConfig,
    config_dir: Option<&Path>,
    verbose: bool,
    quiet: bool,
    stdout: &mut W1,
    stderr: &mut W2,
) -> u8 {
    let initial_code = run_single_build(args, cfg, config_dir, verbose, quiet, stdout, stderr);
    if !args.watch {
        return initial_code;
    }

    let output_path = resolve_build_output_path(args, cfg);
    let (tx, rx) = mpsc::channel();
    let mut debouncer = match new_debouncer(Duration::from_millis(WATCH_DEBOUNCE_MS), tx) {
        Ok(d) => d,
        Err(err) => {
            let _ = writeln!(stderr, "error initializing file watcher: {err}");
            return EXIT_RUNTIME;
        }
    };

    for path in &args.paths {
        let mode = if path.is_dir() {
            RecursiveMode::Recursive
        } else {
            RecursiveMode::NonRecursive
        };
        if let Err(err) = debouncer.watcher().watch(path, mode) {
            let _ = writeln!(stderr, "error watching '{}': {err}", path.display());
            return EXIT_RUNTIME;
        }
    }

    if !quiet {
        let _ = writeln!(stderr, "Watching for changes (press Ctrl-C to stop)...");
        let _ = stderr.flush();
    }

    while let Ok(batch) = rx.recv() {
        match batch {
            Ok(events) => {
                let has_relevant = events
                    .iter()
                    .any(|ev| !should_ignore_watch_path(&ev.path, &output_path));
                if has_relevant {
                    let _ = run_single_build(args, cfg, config_dir, verbose, quiet, stdout, stderr);
                    let _ = stdout.flush();
                    let _ = stderr.flush();
                }
            }
            Err(err) => {
                if !quiet {
                    let _ = writeln!(stderr, "watch error: {err}");
                }
            }
        }
    }

    EXIT_OK
}

#[expect(
    clippy::too_many_lines,
    reason = "orchestrates topic load, lint gate, CSS load, compile, and apkg write"
)]
fn run_single_build<W1: Write, W2: Write>(
    args: &BuildArgs,
    cfg: &FileConfig,
    config_dir: Option<&Path>,
    verbose: bool,
    quiet: bool,
    stdout: &mut W1,
    stderr: &mut W2,
) -> u8 {
    let mode = if args.standalone {
        DiscoveryMode::Standalone
    } else {
        DiscoveryMode::InheritAncestors
    };
    let topics = match load_topics(&args.paths, mode) {
        Ok(t) => t,
        Err(err) => return report_discovery_error(&err, stderr),
    };

    let strict = if args.strict || cfg.lint.strict.unwrap_or(false) {
        StrictMode::Strict
    } else {
        StrictMode::Normal
    };
    let warn_policy = if args.deny_warnings || cfg.lint.deny_warnings.unwrap_or(false) {
        WarnPolicy::DenyWarnings
    } else {
        WarnPolicy::AllowWarnings
    };
    let defaults = LintConfig::default();
    let lint_cfg = LintConfig {
        max_cards_per_topic: cfg
            .lint
            .max_cards_per_topic
            .unwrap_or(defaults.max_cards_per_topic),
        max_cloze_deletions: cfg
            .lint
            .max_cloze_deletions
            .unwrap_or(defaults.max_cloze_deletions),
        strict,
        warn_policy,
        link_scope: if args.standalone {
            LinkScope::Standalone
        } else {
            LinkScope::MultiFile
        },
        workspace_root: resolve_workspace_root(config_dir, &args.paths),
        allow_external_files: args.allow_external_files,
        is_known_lang: Some(abrufen_apkg::is_known_syntax_lang),
        rules: cfg.lint.rules.clone(),
    };

    let report = lint_topics(&topics, &lint_cfg);
    if !quiet {
        let _ = write!(stderr, "{}", report.format_text(verbose));
    }
    if report.should_fail(warn_policy) {
        return EXIT_LINT;
    }

    let custom_css = match load_custom_css(
        &topics,
        lint_cfg.workspace_root.as_deref(),
        args.allow_external_files,
    ) {
        Ok(css) => css,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_RUNTIME;
        }
    };

    let resolved = match resolve_all_cards(&topics) {
        Ok(cards) => cards,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_LINT;
        }
    };

    let draft_policy = if args.include_drafts {
        DraftPolicy::IncludeDrafts
    } else {
        DraftPolicy::ExcludeDrafts
    };
    let (notes, media) = match compile_cards(
        &resolved,
        draft_policy,
        lint_cfg.workspace_root.as_deref(),
        args.allow_external_files,
    ) {
        Ok(pair) => pair,
        Err(err) => {
            let _ = writeln!(stderr, "error: {err}");
            return EXIT_RUNTIME;
        }
    };

    let output_path = resolve_build_output_path(args, cfg);
    let ts_mode = match args.timestamp {
        TimestampArg::Epoch => TimestampMode::FixedEpoch,
        TimestampArg::Now => TimestampMode::Now,
    };

    if let Err(err) = write_apkg(&output_path, &notes, &media, custom_css.as_deref(), ts_mode) {
        let _ = writeln!(stderr, "error: {err}");
        return EXIT_RUNTIME;
    }

    if args.print_output_path
        && let Err(err) = writeln!(stdout, "{}", output_path.display())
        && err.kind() != ErrorKind::BrokenPipe
    {
        return EXIT_RUNTIME;
    }
    if !quiet {
        let _ = writeln!(
            stderr,
            "Built {} note(s) and {} media file(s) -> {}",
            notes.len(),
            media.len(),
            output_path.display()
        );
    }
    EXIT_OK
}

fn cmd_lint<W1: Write, W2: Write>(
    args: &LintArgs,
    cfg: &FileConfig,
    config_dir: Option<&Path>,
    verbose: bool,
    stdout: &mut W1,
    stderr: &mut W2,
) -> u8 {
    let mode = if args.standalone {
        DiscoveryMode::Standalone
    } else {
        DiscoveryMode::InheritAncestors
    };
    let topics = match load_topics(&args.paths, mode) {
        Ok(t) => t,
        Err(err) => {
            // Emit parse/schema discovery errors through the same report formatter so
            // `--format text|json|sarif` all receive every structured violation.
            if let Some(report) = discovery_error_to_lint_report(&err) {
                if let Err(code) = emit_lint_report(&report, args.format, verbose, stdout, stderr) {
                    return code;
                }
                return EXIT_LINT;
            }
            return report_discovery_error(&err, stderr);
        }
    };

    let strict = if args.strict || cfg.lint.strict.unwrap_or(false) {
        StrictMode::Strict
    } else {
        StrictMode::Normal
    };
    let warn_policy = if args.deny_warnings || cfg.lint.deny_warnings.unwrap_or(false) {
        WarnPolicy::DenyWarnings
    } else {
        WarnPolicy::AllowWarnings
    };
    let defaults = LintConfig::default();
    let lint_cfg = LintConfig {
        max_cards_per_topic: args
            .max_cards
            .or(cfg.lint.max_cards_per_topic)
            .unwrap_or(defaults.max_cards_per_topic),
        max_cloze_deletions: args
            .max_cloze_deletions
            .or(cfg.lint.max_cloze_deletions)
            .unwrap_or(defaults.max_cloze_deletions),
        strict,
        warn_policy,
        link_scope: if args.standalone {
            LinkScope::Standalone
        } else {
            LinkScope::MultiFile
        },
        workspace_root: resolve_workspace_root(config_dir, &args.paths),
        allow_external_files: false,
        is_known_lang: Some(abrufen_apkg::is_known_syntax_lang),
        rules: cfg.lint.rules.clone(),
    };

    let report = lint_topics(&topics, &lint_cfg);
    if let Err(code) = emit_lint_report(&report, args.format, verbose, stdout, stderr) {
        return code;
    }

    if report.should_fail(warn_policy) {
        EXIT_LINT
    } else {
        EXIT_OK
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "orchestrates sync discovery, lint gate, compile, and report emission"
)]
fn cmd_sync<W1: Write, W2: Write>(
    args: &SyncArgs,
    cfg: &FileConfig,
    config_dir: Option<&Path>,
    quiet: bool,
    stdout: &mut W1,
    stderr: &mut W2,
) -> u8 {
    let is_selective = !args.topic.is_empty() || !args.filter.is_empty();
    if args.prune && is_selective {
        let _ = writeln!(
            stderr,
            "error: --prune cannot be combined with selective sync flags (--topic / --filter)"
        );
        return EXIT_USAGE;
    }

    let topics = match load_topics(&args.paths, DiscoveryMode::InheritAncestors) {
        Ok(t) => t,
        Err(err) => return report_discovery_error(&err, stderr),
    };
    let workspace_root = resolve_workspace_root(config_dir, &args.paths);
    let defaults = LintConfig::default();
    let lint_cfg = LintConfig {
        max_cards_per_topic: cfg
            .lint
            .max_cards_per_topic
            .unwrap_or(defaults.max_cards_per_topic),
        max_cloze_deletions: cfg
            .lint
            .max_cloze_deletions
            .unwrap_or(defaults.max_cloze_deletions),
        workspace_root: workspace_root.clone(),
        is_known_lang: Some(abrufen_apkg::is_known_syntax_lang),
        rules: cfg.lint.rules.clone(),
        ..defaults
    };
    let report = lint_topics(&topics, &lint_cfg);
    if report.should_fail(WarnPolicy::AllowWarnings) {
        let _ = write!(stderr, "{}", report.format_text(false));
        return EXIT_LINT;
    }

    let custom_css = match load_custom_css(&topics, workspace_root.as_deref(), false) {
        Ok(css) => css,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_RUNTIME;
        }
    };

    let mut resolved = match resolve_all_cards(&topics) {
        Ok(cards) => cards,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_LINT;
        }
    };

    if is_selective {
        // OR within repeated values of the same flag, AND across --topic and --filter.
        resolved.retain(|card| {
            let topic_ok =
                args.topic.is_empty() || args.topic.iter().any(|t| t == card.topic_id.as_str());
            let tag_ok = args.filter.is_empty()
                || args
                    .filter
                    .iter()
                    .any(|tag| card.tags.iter().any(|ct| ct.as_str() == tag));
            topic_ok && tag_ok
        });
        if resolved.is_empty() {
            let _ = writeln!(
                stderr,
                "error: selective sync filter matched 0 cards (topic={:?}, filter={:?})",
                args.topic, args.filter
            );
            return EXIT_RUNTIME;
        }
    }

    let draft_policy = if args.include_drafts {
        DraftPolicy::IncludeDrafts
    } else {
        DraftPolicy::ExcludeDrafts
    };
    let (notes, media) =
        match compile_cards(&resolved, draft_policy, workspace_root.as_deref(), false) {
            Ok(pair) => pair,
            Err(err) => {
                let _ = writeln!(stderr, "error: {err}");
                return EXIT_RUNTIME;
            }
        };

    // Collect build.anki_options_preset per target deck, failing fast on conflicts.
    let active_decks: BTreeSet<&str> = notes.iter().map(|n| n.deck_name.as_str()).collect();
    let mut deck_options_presets: BTreeMap<String, String> = BTreeMap::new();
    for t in &topics {
        if !active_decks.contains(t.deck_name.as_str()) {
            continue;
        }
        if let Some(preset) = t.effective_build.anki_options_preset.as_deref()
            && !preset.trim().is_empty()
        {
            if let Some(prev) = deck_options_presets.get(&t.deck_name)
                && prev != preset
            {
                let _ = writeln!(
                    stderr,
                    "error: conflicting anki_options_preset for deck '{}': '{}' vs '{}'",
                    t.deck_name, prev, preset
                );
                return EXIT_RUNTIME;
            }
            deck_options_presets.insert(t.deck_name.clone(), preset.to_owned());
        }
    }

    let sync_cfg = SyncConfig {
        url: args
            .url
            .clone()
            .or_else(|| cfg.sync.url.clone())
            .unwrap_or_else(|| "http://127.0.0.1:8765".to_owned()),
        api_key: std::env::var("ABRUFEN_ANKICONNECT_KEY").ok(),
        mode: if args.dry_run {
            SyncMode::DryRun
        } else {
            SyncMode::Apply
        },
        prune: if args.prune {
            PrunePolicy::PruneOrphans
        } else {
            PrunePolicy::KeepOrphans
        },
        orphan_scan: if is_selective {
            OrphanScan::Skipped
        } else {
            OrphanScan::Enabled
        },
        custom_css,
        deck_options_presets,
    };

    match sync_notes(&sync_cfg, &notes, &media) {
        Ok(sync_report) => {
            match args.format {
                SyncFormat::Json => match serde_json::to_string_pretty(&sync_report) {
                    Ok(json) => {
                        if let Err(err) = writeln!(stdout, "{json}")
                            && err.kind() != ErrorKind::BrokenPipe
                        {
                            return EXIT_RUNTIME;
                        }
                    }
                    Err(err) => {
                        let _ = writeln!(stderr, "error: {err}");
                        return EXIT_RUNTIME;
                    }
                },
                SyncFormat::Text => {
                    if !quiet {
                        let _ = writeln!(
                            stderr,
                            "Sync {} — created: {}, updated: {}, orphaned: {}, pruned: {}, media: {}",
                            if sync_report.dry_run {
                                "(dry-run)"
                            } else {
                                "complete"
                            },
                            sync_report.notes_created,
                            sync_report.notes_updated,
                            sync_report.notes_orphaned,
                            sync_report.notes_pruned,
                            sync_report.media_uploaded
                        );
                    }
                }
            }
            EXIT_OK
        }
        Err(err) => {
            let _ = writeln!(stderr, "error: {err}");
            EXIT_RUNTIME
        }
    }
}

fn cmd_init<W2: Write>(args: &InitArgs, quiet: bool, stderr: &mut W2) -> u8 {
    let decks_dir = args.dir.join("decks");
    if let Err(err) = fs::create_dir_all(&decks_dir) {
        let _ = writeln!(stderr, "error creating {}: {err}", decks_dir.display());
        return EXIT_RUNTIME;
    }

    let toml_content = "[build]\noutput = \"dist/all-decks.apkg\"\n\n[lint]\nmax_cards_per_topic = 100\nstrict = false\n";
    let deck_yaml = "# yaml-language-server: $schema=../schemas/abrufen.schema.json\nschema_version: 1\nkind: directory\ndirectory:\n  root: true\n  name: Abrufen\ndefaults:\n  content_format: markdown\n";
    let topic_yaml = match args.template {
        InitTemplate::General => {
            "# yaml-language-server: $schema=../schemas/abrufen.schema.json\nschema_version: 1\ntopic:\n  id: starter.welcome\n  name: Welcome\ncards:\n  - id: first-mcq\n    type: mcq\n    difficulty: easy\n    prompt: What is Abrufen's default card UI layout?\n    options:\n      - text: Bento Grid Modular\n        correct: true\n        why: Twelve-column responsive dark-first tile grid.\n      - text: Plain unstyled table\n        correct: false\n        why: Abrufen renders structured responsive Bento cards rather than unstyled tables.\n"
        }
        InitTemplate::Minimal => {
            "# yaml-language-server: $schema=../schemas/abrufen.schema.json\nschema_version: 1\ntopic:\n  id: starter.minimal\n  name: Minimal\ncards:\n  - id: first-card\n    type: basic\n    front: What does Abrufen compile?\n    back: Declarative Schema v1 YAML flashcards into deterministic Anki `.apkg` packages.\n"
        }
        InitTemplate::Leetcode => {
            "# yaml-language-server: $schema=../schemas/abrufen.schema.json\nschema_version: 1\ntopic:\n  id: lc.0001\n  name: Two Sum\n  problem:\n    number: 1\n    title: Two Sum\n    difficulty: easy\ncards:\n  - id: core\n    type: leetcode\n    intuition: Store seen numbers in a hash map to look up complements in O(1).\n    approaches:\n      - name: One-pass Hash Map\n        time: O(n)\n        space: O(n)\n"
        }
    };

    if let Err(err) = fs::write(args.dir.join("abrufen.toml"), toml_content)
        .and_then(|()| fs::write(decks_dir.join("_deck.yaml"), deck_yaml))
        .and_then(|()| fs::write(decks_dir.join("starter.yaml"), topic_yaml))
    {
        let _ = writeln!(stderr, "error writing starter files: {err}");
        return EXIT_RUNTIME;
    }

    if !quiet {
        let _ = writeln!(
            stderr,
            "Initialized Abrufen repository in {}",
            args.dir.display()
        );
    }
    EXIT_OK
}

#[derive(serde::Serialize)]
struct TopicCoverageStats {
    topic_id: String,
    deck: String,
    total: usize,
    by_type: BTreeMap<String, usize>,
    by_difficulty: BTreeMap<String, usize>,
}

#[expect(
    clippy::too_many_lines,
    reason = "aggregates status/type/deck/related metrics and formats table/json/dot output"
)]
fn cmd_inspect<W1: Write, W2: Write>(args: &InspectArgs, stdout: &mut W1, stderr: &mut W2) -> u8 {
    let mode = if args.standalone {
        DiscoveryMode::Standalone
    } else {
        DiscoveryMode::InheritAncestors
    };
    let topics = match load_topics(&args.paths, mode) {
        Ok(t) => t,
        Err(err) => return report_discovery_error(&err, stderr),
    };

    let mut total_cards = 0usize;
    let mut active_cards = 0usize;
    let mut draft_cards = 0usize;
    let mut suspended_cards = 0usize;
    let mut deck_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_type: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_difficulty: BTreeMap<String, usize> = BTreeMap::new();
    let mut known_topics: BTreeSet<String> = BTreeSet::new();
    let mut known_cards: BTreeSet<String> = BTreeSet::new();

    for t in &topics {
        if let Some(topic) = &t.document.topic {
            let tid = topic.id.as_str().to_owned();
            known_topics.insert(tid.clone());
            if let Some(cards) = &t.document.cards {
                for c in cards {
                    if let Some(cid) = &c.id {
                        known_cards.insert(format!("{tid}::{cid}"));
                    }
                }
            }
        }
    }

    let mut topic_stats: Vec<TopicCoverageStats> = Vec::with_capacity(topics.len());
    let mut unresolved_related: BTreeSet<String> = BTreeSet::new();
    for t in &topics {
        let cards = t.document.cards.as_deref().unwrap_or(&[]);
        total_cards += cards.len();
        *deck_counts.entry(t.deck_name.clone()).or_default() += cards.len();
        let mut topic_by_type: BTreeMap<String, usize> = BTreeMap::new();
        let mut topic_by_diff: BTreeMap<String, usize> = BTreeMap::new();
        if !args.standalone
            && let Some(topic) = &t.document.topic
        {
            for rel in &topic.related {
                if !known_topics.contains(rel.as_str()) {
                    unresolved_related.insert(rel.as_str().to_owned());
                }
            }
        }
        for c in cards {
            match c
                .status
                .or(t.effective_defaults.status)
                .unwrap_or(CardStatus::Active)
            {
                CardStatus::Active => active_cards += 1,
                CardStatus::Draft => draft_cards += 1,
                CardStatus::Suspended => suspended_cards += 1,
            }
            let type_label = c
                .card_type
                .or(t.effective_defaults.card_type)
                .map_or("unknown", abrufen_schema::CardType::as_str);
            *by_type.entry(type_label.to_owned()).or_default() += 1;
            *topic_by_type.entry(type_label.to_owned()).or_default() += 1;
            let diff_label = c
                .difficulty
                .or(t.effective_defaults.difficulty)
                .map_or("unset", abrufen_schema::Difficulty::as_str);
            *by_difficulty.entry(diff_label.to_owned()).or_default() += 1;
            *topic_by_diff.entry(diff_label.to_owned()).or_default() += 1;
            if !args.standalone {
                for rel in &c.related {
                    let ok = if rel.contains("::") {
                        known_cards.contains(rel)
                    } else {
                        known_topics.contains(rel)
                    };
                    if !ok {
                        unresolved_related.insert(rel.clone());
                    }
                }
            }
        }
        let topic_id = t.document.topic.as_ref().map_or_else(
            || t.path.display().to_string(),
            |tp| tp.id.as_str().to_owned(),
        );
        topic_stats.push(TopicCoverageStats {
            topic_id,
            deck: t.deck_name.clone(),
            total: cards.len(),
            by_type: topic_by_type,
            by_difficulty: topic_by_diff,
        });
    }

    let write_res = match args.format {
        InspectFormat::Json => {
            let mut payload = serde_json::json!({
                "schema_version": 1,
                "topics": topics.len(),
                "total_cards": total_cards,
                "active_cards": active_cards,
                "draft_cards": draft_cards,
                "suspended_cards": suspended_cards,
                "by_type": by_type,
                "by_difficulty": by_difficulty,
                "decks": deck_counts,
                "unresolved_related": unresolved_related,
            });
            if args.stats
                && let Some(obj) = payload.as_object_mut()
                && let Ok(stats_val) = serde_json::to_value(&topic_stats)
            {
                obj.insert("topic_stats".to_owned(), stats_val);
            }
            match serde_json::to_string_pretty(&payload) {
                Ok(json) => writeln!(stdout, "{json}"),
                Err(err) => {
                    let _ = writeln!(stderr, "error: {err}");
                    return EXIT_RUNTIME;
                }
            }
        }
        InspectFormat::Table => (|| -> std::io::Result<()> {
            writeln!(
                stdout,
                "Topics: {} | Cards: {} (active: {}, draft: {}, suspended: {})",
                topics.len(),
                total_cards,
                active_cards,
                draft_cards,
                suspended_cards
            )?;
            for (deck, count) in &deck_counts {
                writeln!(stdout, "  {deck}: {count}")?;
            }
            if args.stats && !topic_stats.is_empty() {
                const STATS_COLS: [(&str, &str); 9] = [
                    ("leetcode", "lc"),
                    ("cloze", "clz"),
                    ("code-output", "out"),
                    ("bug-hunt", "bug"),
                    ("comparison", "cmp"),
                    ("mcq", "mcq"),
                    ("api", "api"),
                    ("basic", "bas"),
                    ("basic-reversed", "rev"),
                ];
                let id_w = topic_stats
                    .iter()
                    .map(|ts| ts.topic_id.len())
                    .max()
                    .unwrap_or(5)
                    .max(5);
                writeln!(stdout, "\nTopic Coverage Stats:")?;
                write!(stdout, "  {:<id_w$}  {:>5}", "Topic", "total")?;
                for (_, short) in STATS_COLS {
                    write!(stdout, "  {short:>4}")?;
                }
                writeln!(stdout, "  {:>4}  {:>4}  {:>4}  {:>4}", "easy", "med", "hard", "%e")?;
                for ts in &topic_stats {
                    write!(stdout, "  {:<id_w$}  {:>5}", ts.topic_id, ts.total)?;
                    for (full, _) in STATS_COLS {
                        let count = ts.by_type.get(full).copied().unwrap_or(0);
                        write!(stdout, "  {count:>4}")?;
                    }
                    let easy = ts.by_difficulty.get("easy").copied().unwrap_or(0);
                    let med = ts.by_difficulty.get("medium").copied().unwrap_or(0);
                    let hard = ts.by_difficulty.get("hard").copied().unwrap_or(0);
                    let easy_pct = (easy * 100).checked_div(ts.total).unwrap_or(0);
                    writeln!(stdout, "  {easy:>4}  {med:>4}  {hard:>4}  {easy_pct:>3}%")?;
                }
            }
            if !unresolved_related.is_empty() {
                writeln!(
                    stdout,
                    "Unresolved related: {}",
                    unresolved_related
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                )?;
            }
            Ok(())
        })(),
        InspectFormat::Dot => (|| -> std::io::Result<()> {
            writeln!(stdout, "digraph abrufen {{")?;
            for t in &topics {
                if let Some(topic) = &t.document.topic {
                    for rel in &topic.related {
                        writeln!(stdout, "  \"{}\" -> \"{}\";", topic.id, rel)?;
                    }
                }
            }
            writeln!(stdout, "}}")
        })(),
    };
    if let Err(err) = write_res
        && err.kind() != ErrorKind::BrokenPipe
    {
        let _ = writeln!(stderr, "error writing stdout: {err}");
        return EXIT_RUNTIME;
    }
    EXIT_OK
}

fn cmd_schema<W1: Write, W2: Write>(action: &SchemaAction, stdout: &mut W1, stderr: &mut W2) -> u8 {
    match action {
        SchemaAction::Export { output } => {
            if let Some(path) = output {
                if let Err(err) = fs::write(path, SCHEMA_V1_JSON) {
                    let _ = writeln!(stderr, "error writing {}: {err}", path.display());
                    return EXIT_RUNTIME;
                }
            } else if let Err(err) = stdout.write_all(SCHEMA_V1_JSON.as_bytes())
                && err.kind() != ErrorKind::BrokenPipe
            {
                let _ = writeln!(stderr, "error writing stdout: {err}");
                return EXIT_RUNTIME;
            }
            EXIT_OK
        }
    }
}

fn resolve_all_cards(
    topics: &[LoadedTopic],
) -> Result<Vec<abrufen_schema::ResolvedCard>, abrufen_schema::ResolveError> {
    let mut out = Vec::new();
    for topic in topics {
        if let Some(raw_cards) = &topic.document.cards {
            for (idx, raw) in raw_cards.iter().enumerate() {
                out.push(resolve_card(topic, raw, idx)?);
            }
        }
    }
    Ok(out)
}

fn build_preview_bundle(
    args: &PreviewArgs,
    config_dir: Option<&Path>,
    media_mode: preview::MediaMode,
    live_reload: bool,
) -> Result<(String, BTreeMap<String, BundledMedia>), (u8, String)> {
    let mode = if args.standalone {
        DiscoveryMode::Standalone
    } else {
        DiscoveryMode::InheritAncestors
    };
    let topics = load_topics(&args.paths, mode).map_err(|err| {
        let code = if discovery_error_to_lint_report(&err).is_some() {
            EXIT_LINT
        } else {
            EXIT_RUNTIME
        };
        (code, err.to_string())
    })?;

    let workspace_root = resolve_workspace_root(config_dir, &args.paths);
    let custom_css = if args.format == PreviewFormat::Html {
        load_custom_css(
            &topics,
            workspace_root.as_deref(),
            args.allow_external_files,
        )
        .map_err(|msg| (EXIT_RUNTIME, msg))?
    } else {
        None
    };

    let resolved = resolve_all_cards(&topics).map_err(|msg| (EXIT_LINT, msg.to_string()))?;
    let draft_policy = if args.include_drafts {
        DraftPolicy::IncludeDrafts
    } else {
        DraftPolicy::ExcludeDrafts
    };
    let (notes, media) = compile_cards(
        &resolved,
        draft_policy,
        workspace_root.as_deref(),
        args.allow_external_files,
    )
    .map_err(|err| (EXIT_RUNTIME, err.to_string()))?;

    let rendered = format_preview_output(
        &notes,
        &media,
        args.format,
        custom_css.as_deref(),
        media_mode,
        live_reload,
    )
    .map_err(|err| (EXIT_RUNTIME, err.to_string()))?;
    Ok((rendered, media))
}

/// Compiles discovered topics and writes or serves a `text`, `json`, or interactive `html` preview.
#[expect(
    clippy::too_many_lines,
    reason = "orchestrates flag validation, static write, --serve HTTP loop, and --watch rebuilds"
)]
fn cmd_preview<W1: Write, W2: Write>(
    args: &PreviewArgs,
    config_dir: Option<&Path>,
    stdout: &mut W1,
    stderr: &mut W2,
) -> u8 {
    if args.serve && args.format != PreviewFormat::Html {
        let _ = writeln!(stderr, "error: --serve requires --format html");
        return EXIT_USAGE;
    }
    if args.watch && !args.serve && args.output.is_none() {
        let _ = writeln!(
            stderr,
            "error: --watch requires either --serve or --output <PATH>"
        );
        return EXIT_USAGE;
    }

    let media_mode = if args.serve {
        preview::MediaMode::ServeRoute
    } else {
        preview::MediaMode::InlineDataUri
    };

    let (rendered, media) =
        match build_preview_bundle(args, config_dir, media_mode, args.serve && args.watch) {
            Ok(pair) => pair,
            Err((code, msg)) => {
                let _ = writeln!(stderr, "error: {msg}");
                return code;
            }
        };

    if args.serve {
        let listener = match std::net::TcpListener::bind(("127.0.0.1", args.port)) {
            Ok(l) => l,
            Err(err) => {
                let _ = writeln!(stderr, "error binding 127.0.0.1:{}: {err}", args.port);
                return EXIT_RUNTIME;
            }
        };
        let actual_addr = match listener.local_addr() {
            Ok(a) => a,
            Err(err) => {
                let _ = writeln!(stderr, "error reading bound address: {err}");
                return EXIT_RUNTIME;
            }
        };
        let state = std::sync::Arc::new(std::sync::RwLock::new(preview::PreviewState {
            version: 1,
            html: rendered,
            media,
        }));

        if args.watch {
            let watch_paths = args.paths.clone();
            let watch_standalone = args.standalone;
            let watch_include_drafts = args.include_drafts;
            let watch_allow_external = args.allow_external_files;
            let watch_cfg_dir = config_dir.map(Path::to_path_buf);
            let watch_state = std::sync::Arc::clone(&state);
            std::thread::spawn(move || {
                let (tx, rx) = mpsc::channel();
                let Ok(mut debouncer) = new_debouncer(Duration::from_millis(WATCH_DEBOUNCE_MS), tx)
                else {
                    return;
                };
                for input in &watch_paths {
                    let rec = if input.is_dir() {
                        RecursiveMode::Recursive
                    } else {
                        RecursiveMode::NonRecursive
                    };
                    let _ = debouncer.watcher().watch(input, rec);
                }
                let dummy_out = PathBuf::new();
                let rebuild_args = PreviewArgs {
                    paths: watch_paths,
                    format: PreviewFormat::Html,
                    standalone: watch_standalone,
                    include_drafts: watch_include_drafts,
                    allow_external_files: watch_allow_external,
                    serve: true,
                    port: 0,
                    watch: true,
                    output: None,
                };
                while let Ok(Ok(events)) = rx.recv() {
                    if !events
                        .iter()
                        .any(|ev| !should_ignore_watch_path(&ev.path, &dummy_out))
                    {
                        continue;
                    }
                    if let Ok((new_html, new_media)) = build_preview_bundle(
                        &rebuild_args,
                        watch_cfg_dir.as_deref(),
                        preview::MediaMode::ServeRoute,
                        true,
                    ) {
                        let mut guard = watch_state
                            .write()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        guard.version += 1;
                        guard.html = new_html;
                        guard.media = new_media;
                    }
                }
            });
        }

        let _ = writeln!(
            stderr,
            "Serving interactive preview at http://{actual_addr}/"
        );
        let _ = stderr.flush();
        preview::serve_preview(&listener, &state);
        return EXIT_OK;
    }

    if let Some(output_path) = &args.output {
        if let Some(parent) = output_path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(err) = fs::create_dir_all(parent)
        {
            let _ = writeln!(stderr, "error creating {}: {err}", parent.display());
            return EXIT_RUNTIME;
        }
        if let Err(err) = fs::write(output_path, &rendered) {
            let _ = writeln!(stderr, "error writing {}: {err}", output_path.display());
            return EXIT_RUNTIME;
        }
        if args.watch {
            let (tx, rx) = mpsc::channel();
            let mut debouncer = match new_debouncer(Duration::from_millis(WATCH_DEBOUNCE_MS), tx) {
                Ok(d) => d,
                Err(err) => {
                    let _ = writeln!(stderr, "error starting file watcher: {err}");
                    return EXIT_RUNTIME;
                }
            };
            for input in &args.paths {
                let rec = if input.is_dir() {
                    RecursiveMode::Recursive
                } else {
                    RecursiveMode::NonRecursive
                };
                if let Err(err) = debouncer.watcher().watch(input, rec) {
                    let _ = writeln!(stderr, "error watching {}: {err}", input.display());
                    return EXIT_RUNTIME;
                }
            }
            let _ = writeln!(
                stderr,
                "Watching for preview changes -> {}",
                output_path.display()
            );
            let _ = stderr.flush();
            while let Ok(batch) = rx.recv() {
                if let Ok(events) = batch
                    && events
                        .iter()
                        .any(|ev| !should_ignore_watch_path(&ev.path, output_path))
                {
                    match build_preview_bundle(args, config_dir, media_mode, false) {
                        Ok((new_html, _)) => {
                            if let Err(err) = fs::write(output_path, &new_html) {
                                let _ = writeln!(
                                    stderr,
                                    "error writing {}: {err}",
                                    output_path.display()
                                );
                            }
                        }
                        Err((_, msg)) => {
                            let _ = writeln!(stderr, "preview rebuild error: {msg}");
                        }
                    }
                    let _ = stderr.flush();
                }
            }
        }
    } else if let Err(err) = stdout.write_all(rendered.as_bytes())
        && err.kind() != ErrorKind::BrokenPipe
    {
        let _ = writeln!(stderr, "error writing stdout: {err}");
        return EXIT_RUNTIME;
    }

    EXIT_OK
}

/// Resolves ordered `(field_name, field_value)` pairs for a [`CompiledNote`].
fn named_note_fields<'a>(
    note: &'a CompiledNote,
    model_fields: &BTreeMap<&'static str, &'static [&'static str]>,
) -> Vec<(String, &'a str)> {
    let builtin = model_fields.get(note.model_name.as_str()).copied();
    note.fields
        .iter()
        .enumerate()
        .map(|(idx, value)| {
            let name = note
                .custom_field_names
                .as_ref()
                .and_then(|names| names.get(idx).cloned())
                .or_else(|| {
                    builtin
                        .and_then(|names| names.get(idx).copied())
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| format!("Field{idx}"));
            (name, value.as_str())
        })
        .collect()
}

/// Formats compiled notes into `text`, `json`, or interactive `html` preview output.
fn format_preview_output(
    notes: &[CompiledNote],
    media: &BTreeMap<String, BundledMedia>,
    format: PreviewFormat,
    custom_css: Option<&str>,
    media_mode: preview::MediaMode,
    live_reload: bool,
) -> Result<String, serde_json::Error> {
    let model_fields: BTreeMap<&'static str, &'static [&'static str]> = canonical_models()
        .into_iter()
        .map(|spec| (spec.name, spec.fields))
        .collect();

    match format {
        PreviewFormat::Text => {
            let mut out = String::new();
            let total = notes.len();
            for (idx, note) in notes.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                let _ = writeln!(out, "[{}/{}] {}", idx + 1, total, note.canonical_key);
                let _ = writeln!(out, "Deck:  {}", note.deck_name);
                if note.suspended {
                    let _ = writeln!(
                        out,
                        "Model: {} (cards: {}, suspended)",
                        note.model_name, note.card_count
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "Model: {} (cards: {})",
                        note.model_name, note.card_count
                    );
                }
                if note.tags.is_empty() {
                    out.push_str("Tags:  (none)\n");
                } else {
                    let _ = writeln!(out, "Tags:  {}", note.tags.join(", "));
                }
                out.push_str("Fields:\n");
                for (name, value) in named_note_fields(note, &model_fields) {
                    if value.is_empty() {
                        continue;
                    }
                    let _ = writeln!(out, "  {name}: {value}");
                }
            }
            Ok(out)
        }
        PreviewFormat::Json => {
            let items: Vec<serde_json::Value> = notes
                .iter()
                .map(|note| {
                    let fields_map: serde_json::Map<String, serde_json::Value> =
                        named_note_fields(note, &model_fields)
                            .into_iter()
                            .map(|(k, v)| (k, serde_json::Value::String(v.to_owned())))
                            .collect();
                    serde_json::json!({
                        "canonical_key": note.canonical_key,
                        "deck_name": note.deck_name,
                        "model_name": note.model_name,
                        "card_count": note.card_count,
                        "suspended": note.suspended,
                        "tags": note.tags,
                        "fields": fields_map,
                    })
                })
                .collect();
            let payload = serde_json::json!({
                "schema_version": 1,
                "note_count": notes.len(),
                "notes": items,
            });
            let mut json = serde_json::to_string_pretty(&payload)?;
            json.push('\n');
            Ok(json)
        }
        PreviewFormat::Html => preview::render_interactive_preview_html(
            notes,
            media,
            custom_css,
            media_mode,
            live_reload,
        ),
    }
}

/// Formats and emits a [`LintReport`] to `stderr` (`text`) or `stdout` (`json`/`sarif`).
fn emit_lint_report<W1: Write, W2: Write>(
    report: &LintReport,
    format: LintFormat,
    verbose: bool,
    stdout: &mut W1,
    stderr: &mut W2,
) -> Result<(), u8> {
    match format {
        LintFormat::Text => {
            let _ = write!(stderr, "{}", report.format_text(verbose));
            Ok(())
        }
        LintFormat::Json => match report.format_json() {
            Ok(json) => {
                if let Err(err) = writeln!(stdout, "{json}")
                    && err.kind() != ErrorKind::BrokenPipe
                {
                    return Err(EXIT_RUNTIME);
                }
                Ok(())
            }
            Err(err) => {
                let _ = writeln!(stderr, "error: {err}");
                Err(EXIT_RUNTIME)
            }
        },
        LintFormat::Sarif => match report.format_sarif() {
            Ok(sarif) => {
                if let Err(err) = writeln!(stdout, "{sarif}")
                    && err.kind() != ErrorKind::BrokenPipe
                {
                    return Err(EXIT_RUNTIME);
                }
                Ok(())
            }
            Err(err) => {
                let _ = writeln!(stderr, "error: {err}");
                Err(EXIT_RUNTIME)
            }
        },
    }
}

/// Converts parse and schema discovery failures into a structured [`LintReport`].
///
/// Returns `None` for runtime I/O or missing-path errors so callers fall back to
/// [`report_discovery_error`] with [`EXIT_RUNTIME`].
fn discovery_error_to_lint_report(err: &DiscoveryError) -> Option<LintReport> {
    let diagnostics = match err {
        DiscoveryError::Parse {
            path,
            source: ParseError::SchemaViolations(violations),
        } => violations
            .iter()
            .map(|v| {
                let ptr = if v.instance_path.is_empty() {
                    "/"
                } else {
                    v.instance_path.as_str()
                };
                Diagnostic {
                    code: "E002".to_owned(),
                    rule: "schema-violation".to_owned(),
                    severity: Severity::Error,
                    file: path.clone(),
                    span: Span::default(),
                    message: format!("{ptr}: {}", v.message),
                    help: None,
                }
            })
            .collect(),
        DiscoveryError::Parse {
            path,
            source: ParseError::YamlSyntax(msg),
        } => vec![Diagnostic {
            code: "E001".to_owned(),
            rule: "yaml-syntax".to_owned(),
            severity: Severity::Error,
            file: path.clone(),
            span: Span::default(),
            message: msg.clone(),
            help: None,
        }],
        DiscoveryError::WrongFileKind { path, detail } => vec![Diagnostic {
            code: "E002".to_owned(),
            rule: "wrong-file-kind".to_owned(),
            severity: Severity::Error,
            file: path.clone(),
            span: Span::default(),
            message: detail.clone(),
            help: None,
        }],
        DiscoveryError::Io { .. } | DiscoveryError::NotFound(_) => return None,
    };

    let errors = diagnostics.len();
    Some(LintReport {
        schema_version: 1,
        diagnostics,
        summary: LintSummary {
            errors,
            warnings: 0,
            infos: 0,
        },
    })
}

/// Reports a [`DiscoveryError`] to `stderr`, enumerating every `SchemaViolation` for `E002`.
fn report_discovery_error<W2: Write>(err: &DiscoveryError, stderr: &mut W2) -> u8 {
    let _ = writeln!(stderr, "error: {err}");
    if let DiscoveryError::Parse {
        source: ParseError::SchemaViolations(violations),
        ..
    } = err
    {
        for violation in violations {
            let ptr = if violation.instance_path.is_empty() {
                "/"
            } else {
                violation.instance_path.as_str()
            };
            let _ = writeln!(stderr, "  - {ptr}: {}", violation.message);
        }
    }
    match err {
        DiscoveryError::Parse { .. } | DiscoveryError::WrongFileKind { .. } => EXIT_LINT,
        DiscoveryError::Io { .. } | DiscoveryError::NotFound(_) => EXIT_RUNTIME,
    }
}

fn load_file_config(explicit: Option<&Path>) -> Result<(FileConfig, Option<PathBuf>), String> {
    let candidate = if let Some(path) = explicit {
        if !path.is_file() {
            return Err(format!("config file '{}' does not exist", path.display()));
        }
        Some(path.to_path_buf())
    } else {
        std::env::current_dir().ok().and_then(|mut dir| {
            loop {
                let p = dir.join("abrufen.toml");
                if p.is_file() {
                    return Some(p);
                }
                if !dir.pop() {
                    return None;
                }
            }
        })
    };

    let Some(path) = candidate else {
        return Ok((FileConfig::default(), None));
    };
    let text = fs::read_to_string(&path)
        .map_err(|err| format!("failed to read config '{}': {err}", path.display()))?;
    let parsed: FileConfig = toml::from_str(&text)
        .map_err(|err| format!("invalid TOML in '{}': {err}", path.display()))?;
    let dir = path.parent().map(Path::to_path_buf);
    Ok((parsed, dir))
}

fn resolve_workspace_root(config_dir: Option<&Path>, inputs: &[PathBuf]) -> Option<PathBuf> {
    if let Some(dir) = config_dir {
        return Some(dir.to_path_buf());
    }
    if let Some(first) = inputs.first() {
        let start = if first.is_dir() {
            Some(first.as_path())
        } else {
            first.parent()
        };
        let mut cursor = start;
        while let Some(dir) = cursor {
            if dir.join("abrufen.toml").is_file() || dir.join(".git").exists() {
                return Some(dir.to_path_buf());
            }
            cursor = dir.parent();
        }
        if let Some(base) = start
            && !base.as_os_str().is_empty()
        {
            return Some(base.to_path_buf());
        }
    }
    std::env::current_dir().ok()
}

fn cmd_test<W1: Write, W2: Write>(
    args: &TestArgs,
    config_dir: Option<&Path>,
    quiet: bool,
    stdout: &mut W1,
    stderr: &mut W2,
) -> u8 {
    if args.runner.is_empty() {
        let _ = writeln!(
            stderr,
            "error: no --runner specified (example: abrufen test decks/ --runner python3)"
        );
        return EXIT_USAGE;
    }

    let runners = match test_runner::RunnerRegistry::parse_specs(&args.runner) {
        Ok(r) => r,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_USAGE;
        }
    };
    if let Err(msg) = runners.verify_available() {
        let _ = writeln!(stderr, "error: {msg}");
        return EXIT_RUNTIME;
    }

    let mode = if args.standalone {
        DiscoveryMode::Standalone
    } else {
        DiscoveryMode::InheritAncestors
    };
    let topics = match load_topics(&args.paths, mode) {
        Ok(t) => t,
        Err(err) => return report_discovery_error(&err, stderr),
    };
    let resolved = match resolve_all_cards(&topics) {
        Ok(cards) => cards,
        Err(msg) => {
            let _ = writeln!(stderr, "error: {msg}");
            return EXIT_LINT;
        }
    };

    let workspace_root = resolve_workspace_root(config_dir, &args.paths);
    let report = test_runner::run_snippet_tests(
        &resolved,
        &runners,
        args.include_drafts,
        workspace_root.as_deref(),
        args.allow_external_files,
        Duration::from_secs(args.timeout.max(1)),
    );

    if (args.format == TestFormat::Json || !quiet)
        && let Err(err) =
            test_runner::emit_test_report(&report, args.format == TestFormat::Json, stdout, stderr)
        && err.kind() != ErrorKind::BrokenPipe
    {
        let _ = writeln!(stderr, "error writing test report: {err}");
        return EXIT_RUNTIME;
    }

    if report.checks_failed > 0 {
        EXIT_LINT
    } else {
        EXIT_OK
    }
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn watch_filter_ignores_build_artifacts_vcs_cache_and_apkg_outputs() {
        let out = Path::new("custom/out.apkg");
        assert!(should_ignore_watch_path(Path::new(".git/HEAD"), out));
        assert!(should_ignore_watch_path(
            Path::new("repo/.git/objects/ab"),
            out
        ));
        assert!(should_ignore_watch_path(
            Path::new(".abrufen-cache/mermaid/abc.svg"),
            out
        ));
        assert!(should_ignore_watch_path(Path::new("dist/decks.apkg"), out));
        assert!(should_ignore_watch_path(
            Path::new("target/debug/abrufen"),
            out
        ));
        assert!(should_ignore_watch_path(Path::new("decks/temp.apkg"), out));
        assert!(should_ignore_watch_path(Path::new("custom/out.apkg"), out));

        assert!(!should_ignore_watch_path(
            Path::new("decks/go/goroutines.yaml"),
            out
        ));
        assert!(!should_ignore_watch_path(Path::new("decks/theme.css"), out));
    }

    #[test]
    fn load_custom_css_deduplicates_shared_files_and_enforces_workspace_containment() {
        let outer = TempDir::new().expect("outer tempdir");
        let workspace = outer.path().join("workspace");
        let decks = workspace.join("decks");
        fs::create_dir_all(&decks).expect("create decks");

        let shared_css = decks.join("theme.css");
        fs::write(&shared_css, ":root { --ab-accent: #00ffcc; }").expect("write css");

        let topic_a = decks.join("a.yaml");
        let topic_b = decks.join("b.yaml");
        fs::write(
            &topic_a,
            "schema_version: 1
build:
  custom_css_file: ./theme.css
topic:
  id: demo.a
  name: A
cards:
  - id: c1
    type: basic
    front: Q1
    back: A1
",
        )
        .expect("write a");
        fs::write(
            &topic_b,
            "schema_version: 1
build:
  custom_css_file: ./theme.css
topic:
  id: demo.b
  name: B
cards:
  - id: c1
    type: basic
    front: Q2
    back: A2
",
        )
        .expect("write b");

        let topics =
            load_topics(std::slice::from_ref(&decks), DiscoveryMode::Standalone).expect("load");
        let css = load_custom_css(&topics, Some(&workspace), false)
            .expect("load css")
            .expect("some css");
        assert_eq!(css.matches("--ab-accent: #00ffcc").count(), 1);

        // Now verify workspace escape is rejected unless allow_external_files is true.
        let outside_css = outer.path().join("outside.css");
        fs::write(&outside_css, ":root { --ab-accent: #ff0000; }").expect("write outside");
        let escaping_topic = decks.join("escape.yaml");
        fs::write(
            &escaping_topic,
            "schema_version: 1
build:
  custom_css_file: ../../outside.css
topic:
  id: demo.escape
  name: Escape
cards:
  - id: c1
    type: basic
    front: Q
    back: A
",
        )
        .expect("write escape");

        let esc_topics = load_topics(&[escaping_topic], DiscoveryMode::Standalone).expect("load");
        let err = load_custom_css(&esc_topics, Some(&workspace), false)
            .expect_err("escape must be rejected");
        assert!(err.contains("escapes workspace root"));

        let allowed = load_custom_css(&esc_topics, Some(&workspace), true)
            .expect("allowed with flag")
            .expect("some css");
        assert!(allowed.contains("--ab-accent: #ff0000"));
    }
}
