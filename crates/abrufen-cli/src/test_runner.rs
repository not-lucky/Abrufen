//! Automated snippet testing (`abrufen test <PATHS>...`) for deck code verification.
//!
//! Opt-in per language runner (e.g. `--runner python3`, `--runner node`). Syntax-checks every matching
//! [`CodeSnippet`] (`approaches[].implementations`, `code-output`, `bug-hunt.good_code`,
//! `api.code_examples`, `mcq.code`), executes every `code-output` card asserting stdout matches
//! `output`, and verifies every `bug-hunt` `good_code` differs from `bad_code` and runs cleanly.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use abrufen_apkg::extract_snippet_source;
use abrufen_schema::{CardPayload, CardStatus, CodeSnippet, ResolvedCard};
use serde::Serialize;
use tempfile::TempDir;

/// Maximum bytes captured from a single snippet's `stdout` or `stderr` stream (1 MiB).
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

/// Supported snippet runner language families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RunnerLang {
    /// Python 3 (`python`, `python3`, `py`).
    Python,
    /// JavaScript / Node.js (`javascript`, `js`, `node`, `nodejs`).
    JavaScript,
}

impl RunnerLang {
    /// Normalizes a language token or file extension to a supported [`RunnerLang`].
    #[must_use]
    pub fn from_token(token: &str) -> Option<Self> {
        match token.trim().to_ascii_lowercase().as_str() {
            "python" | "python3" | "py" => Some(Self::Python),
            "javascript" | "js" | "node" | "nodejs" => Some(Self::JavaScript),
            _ => None,
        }
    }

    /// Canonical lowercase label for this language family.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::JavaScript => "javascript",
        }
    }

    /// Default executable name for this language family.
    #[must_use]
    pub const fn default_executable(self) -> &'static str {
        match self {
            Self::Python => "python3",
            Self::JavaScript => "node",
        }
    }

    /// File extension used when writing temporary snippet scripts.
    #[must_use]
    pub const fn file_ext(self) -> &'static str {
        match self {
            Self::Python => "py",
            Self::JavaScript => "js",
        }
    }
}

/// Configured set of opt-in language runners (`lang -> executable path`).
#[derive(Debug, Clone, Default)]
pub struct RunnerRegistry {
    runners: BTreeMap<RunnerLang, PathBuf>,
}

impl RunnerRegistry {
    /// Parses CLI `--runner <SPEC>` values (e.g. `python3`, `python`, `python=/usr/bin/python3`).
    pub fn parse_specs(specs: &[String]) -> Result<Self, String> {
        let mut runners = BTreeMap::new();
        for spec in specs {
            let trimmed = spec.trim();
            if trimmed.is_empty() {
                return Err("empty --runner specification".to_owned());
            }
            if let Some((lang_part, exe_part)) = trimmed.split_once('=') {
                let lang = RunnerLang::from_token(lang_part).ok_or_else(|| {
                    format!("unsupported runner language '{lang_part}' (supported: python, javascript)")
                })?;
                let exe = exe_part.trim();
                if exe.is_empty() {
                    return Err(format!("missing executable path in --runner '{spec}'"));
                }
                runners.insert(lang, PathBuf::from(exe));
            } else {
                let lang = RunnerLang::from_token(trimmed).ok_or_else(|| {
                    format!("unsupported runner '{trimmed}' (supported: python, python3, py, node, nodejs, javascript, js)")
                })?;
                runners.insert(lang, PathBuf::from(lang.default_executable()));
            }
        }
        Ok(Self { runners })
    }

    /// Verifies that every configured runner executable can be spawned (`--version`).
    pub fn verify_available(&self) -> Result<(), String> {
        for (lang, exe) in &self.runners {
            let status = Command::new(exe)
                .arg("--version")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|e| {
                    format!(
                        "failed to invoke {} runner '{}': {e}",
                        lang.as_str(),
                        exe.display()
                    )
                })?;
            if !status.success() {
                return Err(format!(
                    "{} runner '{}' exited with {status} during --version check",
                    lang.as_str(),
                    exe.display()
                ));
            }
        }
        Ok(())
    }

    fn get(&self, lang: RunnerLang) -> Option<&Path> {
        self.runners.get(&lang).map(PathBuf::as_path)
    }
}

/// Single check failure recorded by [`run_snippet_tests`].
#[derive(Debug, Clone, Serialize)]
pub struct SnippetFailure {
    /// Canonical card key (`topic.id::card.id`).
    pub card_key: String,
    /// Kind of check that failed (`syntax`, `code-output`, `bug-hunt-diff`, `bug-hunt-run`).
    pub check: String,
    /// Source YAML file path.
    pub file: String,
    /// Human-readable failure explanation.
    pub message: String,
}

/// Aggregate report emitted by [`run_snippet_tests`].
#[derive(Debug, Clone, Default, Serialize)]
pub struct TestReport {
    /// Schema version for JSON output (`1`).
    pub schema_version: u32,
    /// Total checks executed (syntax + `code-output` + `bug-hunt`).
    pub checks_run: usize,
    /// Total checks passed.
    pub checks_passed: usize,
    /// Total checks failed.
    pub checks_failed: usize,
    /// Snippets skipped because their language had no enabled runner.
    pub snippets_skipped: usize,
    /// Detailed failure records.
    pub failures: Vec<SnippetFailure>,
}

impl TestReport {
    /// Formats a human-readable summary and failure listing.
    #[must_use]
    pub fn format_text(&self) -> String {
        let mut out = String::new();
        for f in &self.failures {
            let _ = writeln!(
                out,
                "FAIL [{}] {} ({}): {}",
                f.check, f.card_key, f.file, f.message
            );
        }
        let _ = writeln!(
            out,
            "Snippet tests: {} run, {} passed, {} failed, {} skipped",
            self.checks_run, self.checks_passed, self.checks_failed, self.snippets_skipped
        );
        out
    }
}

/// Executes all enabled snippet checks across `cards` with a per-snippet `timeout`.
#[expect(
    clippy::too_many_lines,
    reason = "dispatches syntax, code-output, and bug-hunt checks across all card variants"
)]
pub fn run_snippet_tests(
    cards: &[ResolvedCard],
    runners: &RunnerRegistry,
    include_drafts: bool,
    workspace_root: Option<&Path>,
    allow_external: bool,
    timeout: Duration,
) -> TestReport {
    let mut report = TestReport {
        schema_version: 1,
        ..TestReport::default()
    };

    for card in cards {
        if !include_drafts && card.status == CardStatus::Draft {
            continue;
        }
        let fallback_lang = card.code_language.as_deref();
        let file_label = card.source_file.display().to_string();
        let key = card.key.as_str();

        match &card.payload {
            CardPayload::Leetcode { approaches, .. } => {
                for approach in approaches {
                    for snippet in &approach.implementations {
                        check_snippet_syntax(
                            card,
                            snippet,
                            fallback_lang,
                            runners,
                            workspace_root,
                            allow_external,
                            timeout,
                            &mut report,
                        );
                    }
                }
            }
            CardPayload::Api { code_examples, .. } => {
                for snippet in code_examples {
                    check_snippet_syntax(
                        card,
                        snippet,
                        fallback_lang,
                        runners,
                        workspace_root,
                        allow_external,
                        timeout,
                        &mut report,
                    );
                }
            }
            CardPayload::Mcq {
                code: Some(snippet),
                ..
            } => {
                check_snippet_syntax(
                    card,
                    snippet,
                    fallback_lang,
                    runners,
                    workspace_root,
                    allow_external,
                    timeout,
                    &mut report,
                );
            }
            CardPayload::CodeOutput { code, output, .. } => {
                let Some((lang, exe, source)) = resolve_runnable_snippet(
                    card,
                    code,
                    fallback_lang,
                    runners,
                    workspace_root,
                    allow_external,
                    &mut report,
                ) else {
                    continue;
                };

                // 1. Syntax check
                record_result(
                    &mut report,
                    key,
                    "syntax",
                    &file_label,
                    run_syntax_check(lang, exe, &source, timeout),
                );

                // 2. Execute and assert stdout matches expected `output` verbatim (line-ending normalized).
                let exec_res = run_execute(lang, exe, &source, timeout).and_then(|actual_stdout| {
                    let norm_actual = normalize_output(&actual_stdout);
                    let norm_expected = normalize_output(output);
                    if norm_actual == norm_expected {
                        Ok(())
                    } else {
                        Err(format!(
                            "stdout mismatch:\n{}",
                            format_line_diff(&norm_expected, &norm_actual)
                        ))
                    }
                });
                record_result(&mut report, key, "code-output", &file_label, exec_res);
            }
            CardPayload::BugHunt {
                bad_code,
                good_code,
                ..
            } => {
                let Some((lang, exe, good_src)) = resolve_runnable_snippet(
                    card,
                    good_code,
                    fallback_lang,
                    runners,
                    workspace_root,
                    allow_external,
                    &mut report,
                ) else {
                    continue;
                };

                // 1. Verify good_code differs from bad_code (bad_code is not required to parse).
                let diff_res = extract_snippet_source(
                    &card.source_file,
                    bad_code,
                    workspace_root,
                    allow_external,
                )
                .map_err(|e| e.to_string())
                .and_then(|(bad_src, _)| {
                    if good_src.trim() == bad_src.trim() {
                        Err("good_code is identical to bad_code".to_owned())
                    } else {
                        Ok(())
                    }
                });
                record_result(&mut report, key, "bug-hunt-diff", &file_label, diff_res);

                // 2. Syntax-check good_code
                record_result(
                    &mut report,
                    key,
                    "syntax",
                    &file_label,
                    run_syntax_check(lang, exe, &good_src, timeout),
                );

                // 3. Execute good_code cleanly
                let run_res = run_execute(lang, exe, &good_src, timeout).map(|_| ());
                record_result(&mut report, key, "bug-hunt-run", &file_label, run_res);
            }
            _ => {}
        }
    }

    report
}

#[expect(
    clippy::too_many_arguments,
    reason = "threads card context, runner registry, workspace bounds, and report accumulator"
)]
fn check_snippet_syntax(
    card: &ResolvedCard,
    snippet: &CodeSnippet,
    fallback_lang: Option<&str>,
    runners: &RunnerRegistry,
    workspace_root: Option<&Path>,
    allow_external: bool,
    timeout: Duration,
    report: &mut TestReport,
) {
    let Some((lang, exe, source)) = resolve_runnable_snippet(
        card,
        snippet,
        fallback_lang,
        runners,
        workspace_root,
        allow_external,
        report,
    ) else {
        return;
    };
    let file_label = card.source_file.display().to_string();
    record_result(
        report,
        card.key.as_str(),
        "syntax",
        &file_label,
        run_syntax_check(lang, exe, &source, timeout),
    );
}

fn resolve_runnable_snippet<'a>(
    card: &ResolvedCard,
    snippet: &CodeSnippet,
    fallback_lang: Option<&str>,
    runners: &'a RunnerRegistry,
    workspace_root: Option<&Path>,
    allow_external: bool,
    report: &mut TestReport,
) -> Option<(RunnerLang, &'a Path, String)> {
    let (source, detected_lang) =
        match extract_snippet_source(&card.source_file, snippet, workspace_root, allow_external) {
            Ok(pair) => pair,
            Err(err) => {
                record_result(
                    report,
                    card.key.as_str(),
                    "extract",
                    &card.source_file.display().to_string(),
                    Err(err.to_string()),
                );
                return None;
            }
        };

    let lang_token = detected_lang.as_deref().or(fallback_lang).unwrap_or("");
    let Some(lang) = RunnerLang::from_token(lang_token) else {
        report.snippets_skipped += 1;
        return None;
    };
    let Some(exe) = runners.get(lang) else {
        report.snippets_skipped += 1;
        return None;
    };
    if lang == RunnerLang::JavaScript && is_non_standalone_js(&source) {
        report.snippets_skipped += 1;
        return None;
    }
    Some((lang, exe, source))
}

fn record_result(
    report: &mut TestReport,
    card_key: &str,
    check: &str,
    file: &str,
    result: Result<(), String>,
) {
    report.checks_run += 1;
    match result {
        Ok(()) => report.checks_passed += 1,
        Err(message) => {
            report.checks_failed += 1;
            report.failures.push(SnippetFailure {
                card_key: card_key.to_owned(),
                check: check.to_owned(),
                file: file.to_owned(),
                message,
            });
        }
    }
}

fn run_syntax_check(
    lang: RunnerLang,
    exe: &Path,
    source: &str,
    timeout: Duration,
) -> Result<(), String> {
    let tmp = TempDir::new().map_err(|e| format!("tempdir error: {e}"))?;
    let script = tmp.path().join(format!("snippet.{}", lang.file_ext()));
    fs::write(&script, source).map_err(|e| format!("write snippet error: {e}"))?;

    match lang {
        RunnerLang::Python => {
            let mut cmd = sanitized_command(exe, tmp.path());
            // Use `compile()` with `-B` so syntax checking writes zero `.pyc` bytecode files.
            cmd.arg("-B")
                .arg("-c")
                .arg("import sys; compile(open(sys.argv[1], encoding='utf-8').read(), sys.argv[1], 'exec')")
                .arg(&script);
            let out = run_with_timeout(cmd, timeout)?;
            if out.success {
                Ok(())
            } else {
                Err(format!("syntax error: {}", out.stderr.trim()))
            }
        }
        RunnerLang::JavaScript => {
            let mut cmd = sanitized_command(exe, tmp.path());
            cmd.arg("--check").arg(&script);
            let out = run_with_timeout(cmd, timeout)?;
            if out.success {
                Ok(())
            } else {
                Err(format!("syntax error: {}", out.stderr.trim()))
            }
        }
    }
}

/// Returns `true` when a JavaScript snippet relies on JSX, ESM imports/exports, browser/DOM
/// globals, or external frameworks/test runners that cannot execute standalone under `node`.
fn is_non_standalone_js(source: &str) -> bool {
    const SKIP_TOKENS: [&str; 31] = [
        "import ",
        "export ",
        "require(",
        "useState",
        "useEffect",
        "useRef",
        "useContext",
        "useMemo",
        "useCallback",
        "useQuery",
        "useMutation",
        "useQueryClient",
        "useParams",
        "useNavigate",
        "useLocation",
        "React.",
        "ReactDOM",
        "document.",
        "window.",
        "fetch(",
        "axios",
        "express",
        "mongoose",
        "defineConfig(",
        "renderHook(",
        "vi.mock(",
        "beforeEach(",
        "describe(",
        "test(",
        "/>",
        "</",
    ];
    SKIP_TOKENS.iter().any(|tok| source.contains(tok))
        || !source.contains("console.log")
}

fn run_execute(
    lang: RunnerLang,
    exe: &Path,
    source: &str,
    timeout: Duration,
) -> Result<String, String> {
    let tmp = TempDir::new().map_err(|e| format!("tempdir error: {e}"))?;
    let script = tmp.path().join(format!("snippet.{}", lang.file_ext()));
    fs::write(&script, source).map_err(|e| format!("write snippet error: {e}"))?;

    match lang {
        RunnerLang::Python => {
            let mut cmd = sanitized_command(exe, tmp.path());
            cmd.arg("-B").arg(&script);
            let out = run_with_timeout(cmd, timeout)?;
            if out.success {
                Ok(out.stdout)
            } else {
                Err(format!(
                    "exited with failure: {}",
                    if out.stderr.trim().is_empty() {
                        out.stdout.trim()
                    } else {
                        out.stderr.trim()
                    }
                ))
            }
        }
        RunnerLang::JavaScript => {
            let mut cmd = sanitized_command(exe, tmp.path());
            cmd.arg(&script);
            let out = run_with_timeout(cmd, timeout)?;
            if out.success {
                Ok(out.stdout)
            } else {
                Err(format!(
                    "exited with failure: {}",
                    if out.stderr.trim().is_empty() {
                        out.stdout.trim()
                    } else {
                        out.stderr.trim()
                    }
                ))
            }
        }
    }
}

/// Builds a child [`Command`] with a sanitized environment so secrets (like
/// `ABRUFEN_ANKICONNECT_KEY`) never leak into executed deck snippets.
fn sanitized_command(exe: &Path, work_dir: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.env_clear()
        .current_dir(work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in ["PATH", "HOME", "TMPDIR"] {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }
    cmd
}

struct ChildOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

/// Runs `cmd` while draining `stdout` and `stderr` concurrently on worker threads (capped at
/// [`MAX_OUTPUT_BYTES`]) so full OS pipes can never deadlock the timeout watchdog.
fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<ChildOutput, String> {
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to spawn runner: {e}"))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_thread = thread::spawn(move || read_capped(stdout_pipe));
    let stderr_thread = thread::spawn(move || read_capped(stderr_pipe));

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    break Err(format!("timed out after {}s", timeout.as_secs()));
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                break Err(format!("failed waiting on runner: {e}"));
            }
        }
    };

    let stdout = stdout_thread.join().unwrap_or_default();
    let stderr = stderr_thread.join().unwrap_or_default();

    let exit = status?;
    Ok(ChildOutput {
        success: exit.success(),
        stdout,
        stderr,
    })
}

fn read_capped<R: Read>(pipe: Option<R>) -> String {
    let Some(reader) = pipe else {
        return String::new();
    };
    let mut buf = Vec::new();
    let _ = reader.take(MAX_OUTPUT_BYTES as u64).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}

fn normalize_output(raw: &str) -> String {
    raw.replace("\r\n", "\n").trim_end_matches('\n').to_owned()
}

fn format_line_diff(expected: &str, actual: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "--- expected");
    for line in expected.lines() {
        let _ = writeln!(out, "- {line}");
    }
    let _ = writeln!(out, "+++ actual");
    for line in actual.lines() {
        let _ = writeln!(out, "+ {line}");
    }
    out
}

/// Writes the JSON or human-readable test report to the appropriate stream.
pub fn emit_test_report<W1: Write, W2: Write>(
    report: &TestReport,
    as_json: bool,
    stdout: &mut W1,
    stderr: &mut W2,
) -> std::io::Result<()> {
    if as_json {
        let json = serde_json::to_string_pretty(report).map_err(std::io::Error::other)?;
        writeln!(stdout, "{json}")
    } else {
        write!(stderr, "{}", report.format_text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runner_lang_parses_javascript_aliases() {
        for tok in ["javascript", "js", "node", "nodejs", "JS"] {
            assert_eq!(RunnerLang::from_token(tok), Some(RunnerLang::JavaScript));
        }
        let reg = RunnerRegistry::parse_specs(&["node".to_owned()]).expect("node runner parses");
        assert_eq!(reg.get(RunnerLang::JavaScript), Some(Path::new("node")));
    }

    #[test]
    fn non_standalone_js_skips_jsx_and_imports_but_allows_console_log() {
        assert!(is_non_standalone_js("import React from 'react'\nconsole.log(1)"));
        assert!(is_non_standalone_js("const el = <div>hi</div>\nconsole.log(el)"));
        assert!(is_non_standalone_js("const x = 1 + 2"));
        assert!(!is_non_standalone_js("const a = [1, 2]; console.log(a.length)"));
    }

    #[test]
    fn node_runner_checks_and_executes_standalone_js() {
        let exe = Path::new("node");
        if Command::new(exe).arg("--version").output().is_err() {
            return;
        }
        let code = "console.log(2 + 3)";
        run_syntax_check(RunnerLang::JavaScript, exe, code, Duration::from_secs(5))
            .expect("valid JS syntax");
        let out = run_execute(RunnerLang::JavaScript, exe, code, Duration::from_secs(5))
            .expect("valid JS execution");
        assert_eq!(normalize_output(&out), "5");
    }
}
