//! Real-process integration tests for the `abrufen` CLI binary.

use std::fs::{self, File};
use std::io::Read;
use std::process::Command;

use abrufen_apkg::{MediaEntries, register_unicase_collation};
use rusqlite::Connection;
use tempfile::TempDir;
use zip::ZipArchive;

struct RunOutput {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

impl RunOutput {
    fn assert_success(&self) -> &Self {
        assert_eq!(
            self.code,
            Some(0),
            "expected exit code 0, got {:?}\nstdout:\n{}\nstderr:\n{}",
            self.code,
            self.stdout,
            self.stderr
        );
        self
    }

    fn assert_code(&self, expected: i32) -> &Self {
        assert_eq!(
            self.code,
            Some(expected),
            "expected exit code {expected}, got {:?}\nstdout:\n{}\nstderr:\n{}",
            self.code,
            self.stdout,
            self.stderr
        );
        self
    }

    fn assert_stdout_contains(&self, needle: &str) -> &Self {
        assert!(
            self.stdout.contains(needle),
            "expected stdout to contain {needle:?}\nstdout:\n{}",
            self.stdout
        );
        self
    }

    fn assert_stdout_not_contains(&self, needle: &str) -> &Self {
        assert!(
            !self.stdout.contains(needle),
            "expected stdout NOT to contain {needle:?}\nstdout:\n{}",
            self.stdout
        );
        self
    }

    fn assert_stdout_empty(&self) -> &Self {
        assert!(
            self.stdout.is_empty(),
            "expected empty stdout, got:\n{}",
            self.stdout
        );
        self
    }

    fn assert_stderr_contains(&self, needle: &str) -> &Self {
        assert!(
            self.stderr.contains(needle),
            "expected stderr to contain {needle:?}\nstderr:\n{}",
            self.stderr
        );
        self
    }

    fn assert_stderr_not_contains(&self, needle: &str) -> &Self {
        assert!(
            !self.stderr.contains(needle),
            "expected stderr NOT to contain {needle:?}\nstderr:\n{}",
            self.stderr
        );
        self
    }
}

fn abrufen() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_abrufen"));
    cmd.env_clear();
    cmd
}

fn run(cmd: &mut Command) -> RunOutput {
    let out = cmd.output().expect("execute abrufen binary");
    RunOutput {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

#[test]
fn help_and_version_exit_zero() {
    run(abrufen().arg("--help"))
        .assert_success()
        .assert_stdout_contains("abrufen");
    run(abrufen().arg("--version"))
        .assert_success()
        .assert_stdout_contains(env!("CARGO_PKG_VERSION"));
}

#[test]
fn build_help_exposes_watch_and_rejects_removed_format_flag() {
    run(abrufen().args(["build", "--help"]))
        .assert_success()
        .assert_stdout_contains("--watch")
        .assert_stdout_not_contains("--format");

    let dir = TempDir::new().expect("tempdir");
    run(abrufen().args([
        "build",
        dir.path().to_str().expect("utf8"),
        "--format",
        "legacy",
    ]))
    .assert_code(3)
    .assert_stdout_empty();
}

#[test]
fn unknown_flag_exits_with_code_three() {
    run(abrufen().arg("--nonexistent-flag"))
        .assert_code(3)
        .assert_stdout_empty();
}

#[test]
fn schema_export_matches_committed_schema() {
    let expected = include_str!("../../../schemas/abrufen.schema.json");
    let out = run(abrufen().args(["schema", "export"]));
    out.assert_success();
    assert_eq!(out.stdout, expected);
}

#[test]
fn end_to_end_init_lint_build_inspect_and_dry_run_sync() {
    let dir = TempDir::new().expect("tempdir");

    // 1. init
    run(abrufen().args(["init", dir.path().to_str().expect("utf8 path")])).assert_success();

    let decks = dir.path().join("decks");
    let apkg = dir.path().join("dist/out.apkg");

    // 2. lint --strict --deny-warnings --format json
    run(abrufen().args([
        "lint",
        decks.to_str().expect("path"),
        "--strict",
        "--deny-warnings",
        "--format",
        "json",
    ]))
    .assert_success()
    .assert_stdout_contains("\"errors\": 0");

    // 3. build --print-output-path
    run(abrufen().args([
        "build",
        decks.to_str().expect("path"),
        "-o",
        apkg.to_str().expect("apkg"),
        "--print-output-path",
    ]))
    .assert_success()
    .assert_stdout_contains("out.apkg");
    assert!(apkg.is_file(), "expected .apkg output file to exist");

    // 4. inspect --format json
    run(abrufen().args(["inspect", decks.to_str().expect("path"), "--format", "json"]))
        .assert_success()
        .assert_stdout_contains("\"total_cards\": 1");

    // 5. sync --dry-run --format json
    run(abrufen().args([
        "sync",
        decks.to_str().expect("path"),
        "--dry-run",
        "--format",
        "json",
    ]))
    .assert_success()
    .assert_stdout_contains("\"dry_run\": true");
}

#[test]
fn build_emits_modern_anki21b_with_protobuf_media_and_deduplicated_custom_css() {
    let dir = TempDir::new().expect("tempdir");
    let decks = dir.path().join("decks");
    fs::create_dir_all(&decks).expect("create decks");

    fs::write(
        decks.join("theme.css"),
        ":root { --ab-accent: #ff55aa; }\n.custom-marker { opacity: 1; }\n",
    )
    .expect("write css");
    fs::write(decks.join("diagram.png"), b"fake-png-bytes").expect("write media");
    fs::write(
        decks.join("_deck.yaml"),
        "schema_version: 1\nkind: directory\ndirectory:\n  root: true\n  name: ModernTest\nbuild:\n  custom_css_file: ./theme.css\n",
    )
    .expect("write _deck.yaml");
    fs::write(
        decks.join("topic_a.yaml"),
        "schema_version: 1\ntopic:\n  id: mod.a\n  name: Topic A\ncards:\n  - id: c1\n    type: basic\n    front: Front A\n    back: Back A\n    media:\n      - path: ./diagram.png\n        alt: Diagram\n",
    )
    .expect("write topic_a");
    fs::write(
        decks.join("topic_b.yaml"),
        "schema_version: 1\ntopic:\n  id: mod.b\n  name: Topic B\ncards:\n  - id: c1\n    type: basic\n    front: Front B\n    back: Back B\n",
    )
    .expect("write topic_b");

    let apkg = dir.path().join("dist/modern.apkg");
    run(abrufen().current_dir(dir.path()).args([
        "build",
        decks.to_str().expect("decks"),
        "-o",
        apkg.to_str().expect("apkg"),
    ]))
    .assert_success();

    let mut archive = ZipArchive::new(File::open(&apkg).expect("open apkg")).expect("zip");
    assert!(archive.by_name("collection.anki21").is_err());
    assert!(archive.by_name("collection.anki2").is_err());

    // Decompress collection.anki21b and verify SQLite + custom CSS appended once per model.
    let mut db_zstd = Vec::new();
    archive
        .by_name("collection.anki21b")
        .expect("collection.anki21b")
        .read_to_end(&mut db_zstd)
        .expect("read anki21b");
    let db_raw = zstd::stream::decode_all(db_zstd.as_slice()).expect("decompress anki21b");
    assert!(db_raw.starts_with(b"SQLite format 3\0"));

    let db_path = dir.path().join("decompressed.sqlite");
    fs::write(&db_path, &db_raw).expect("write sqlite");
    let conn = Connection::open(&db_path).expect("open sqlite");
    register_unicase_collation(&conn).expect("register unicase");
    let schema_ver: i64 = conn
        .query_row("SELECT ver FROM col WHERE id = 1", [], |r| r.get(0))
        .expect("schema ver");
    assert_eq!(schema_ver, 18);

    let note_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM notes", [], |r| r.get(0))
        .expect("count notes");
    assert_eq!(note_count, 2);

    let nt_cfg: Vec<u8> = conn
        .query_row(
            "SELECT config FROM notetypes WHERE name = 'Abrufen::Basic'",
            [],
            |r| r.get(0),
        )
        .expect("basic notetype config");
    let css = String::from_utf8_lossy(&nt_cfg);
    assert!(css.contains("ab-bento"));
    assert_eq!(
        css.matches("--ab-accent: #ff55aa").count(),
        1,
        "shared custom_css_file must be deduplicated across topics"
    );

    // Verify zstd-compressed protobuf MediaEntries and zstd-compressed media entry "0".
    let mut media_zstd = Vec::new();
    archive
        .by_name("media")
        .expect("media entry")
        .read_to_end(&mut media_zstd)
        .expect("read media");
    let media_raw = zstd::stream::decode_all(media_zstd.as_slice()).expect("decompress media");
    let entries = MediaEntries::decode_protobuf(media_raw.as_slice()).expect("decode MediaEntries");
    assert_eq!(entries.entries.len(), 1);
    assert!(entries.entries[0].name.starts_with("abrufen_"));
    assert!(
        std::path::Path::new(&entries.entries[0].name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
    );
    assert_eq!(entries.entries[0].size, 14);
    assert_eq!(entries.entries[0].sha1.len(), 20);

    let mut asset_zstd = Vec::new();
    archive
        .by_name("0")
        .expect("media 0")
        .read_to_end(&mut asset_zstd)
        .expect("read media 0");
    let asset_raw = zstd::stream::decode_all(asset_zstd.as_slice()).expect("decompress media 0");
    assert_eq!(asset_raw, b"fake-png-bytes");
}

#[test]
fn malformed_yaml_returns_exit_two_without_panicking() {
    let dir = TempDir::new().expect("tempdir");
    let bad = dir.path().join("broken.yaml");
    fs::write(&bad, "schema_version: 1\ntopic: [unclosed").expect("write");

    run(abrufen().args(["lint", bad.to_str().expect("path")]))
        .assert_code(2)
        .assert_stderr_not_contains("panicked at");
}

#[test]
fn config_precedence_and_missing_explicit_config_error() {
    let dir = TempDir::new().expect("tempdir");
    let decks = dir.path().join("decks");
    fs::create_dir_all(&decks).expect("create decks");
    fs::write(
        dir.path().join("abrufen.toml"),
        "[lint]\nmax_cards_per_topic = 1\nstrict = true\n",
    )
    .expect("write toml");
    fs::write(
        decks.join("cards.yaml"),
        "schema_version: 1\ntopic:\n  id: cfg.test\n  name: Cfg\ncards:\n  - id: c1\n    type: basic\n    front: Q1\n    back: A1\n  - id: c2\n    type: basic\n    front: Q2\n    back: A2\n",
    )
    .expect("write yaml");

    // 1. Missing explicit --config must fail with exit code 1 (not silently fall back).
    run(abrufen().args([
        "--config",
        dir.path()
            .join("does-not-exist.toml")
            .to_str()
            .expect("path"),
        "lint",
        decks.to_str().expect("decks"),
    ]))
    .assert_code(1);

    // 2. TOML strict=true + max_cards=1 triggers W002; with --deny-warnings fails with exit 2.
    run(abrufen().current_dir(dir.path()).args([
        "lint",
        decks.to_str().expect("decks"),
        "--deny-warnings",
    ]))
    .assert_code(2)
    .assert_stderr_contains("W002");

    // 3. CLI --max-cards 5 overrides TOML max_cards_per_topic=1 so lint passes.
    run(abrufen().current_dir(dir.path()).args([
        "lint",
        decks.to_str().expect("decks"),
        "--max-cards",
        "5",
        "--deny-warnings",
    ]))
    .assert_success();

    // 4. Env ABRUFEN_DENY_WARNINGS=true triggers exit 2 without CLI --deny-warnings.
    run(abrufen()
        .current_dir(dir.path())
        .env("ABRUFEN_DENY_WARNINGS", "true")
        .args(["lint", decks.to_str().expect("decks")]))
    .assert_code(2);
}

#[test]
fn inspect_sarif_completions_and_nested_inherited_css_work_from_other_cwd() {
    let dir = TempDir::new().expect("tempdir");
    let other_cwd = TempDir::new().expect("other cwd");
    let decks = dir.path().join("decks");
    let nested = decks.join("rust").join("ownership");
    fs::create_dir_all(&nested).expect("create nested");

    fs::write(decks.join("theme.css"), ":root { --ab-accent: #abcdef; }").expect("write css");
    fs::write(
        decks.join("_deck.yaml"),
        "schema_version: 1\nkind: directory\ndirectory:\n  root: true\nbuild:\n  custom_css_file: ./theme.css\n",
    )
    .expect("write _deck.yaml");
    fs::write(
        nested.join("borrowing.yaml"),
        "schema_version: 1\ntopic:\n  id: rust.borrowing\n  name: Borrowing\n  related: [rust.missing]\ncards:\n  - id: c1\n    type: basic\n    status: suspended\n    front: Q\n    back: A\n",
    )
    .expect("write borrowing.yaml");

    // Build from a completely different working directory; inherited CSS from parent _deck.yaml must resolve!
    let apkg = dir.path().join("dist/nested.apkg");
    run(abrufen().current_dir(other_cwd.path()).args([
        "build",
        decks.to_str().expect("decks"),
        "-o",
        apkg.to_str().expect("apkg"),
    ]))
    .assert_success();
    assert!(apkg.is_file());

    // Inspect JSON reports suspended_cards, by_type, and unresolved_related.
    run(abrufen().args([
        "inspect",
        decks.to_str().expect("decks"),
        "--format",
        "json",
    ]))
    .assert_success()
    .assert_stdout_contains("\"suspended_cards\": 1")
    .assert_stdout_contains("\"basic\": 1")
    .assert_stdout_contains("rust.missing");

    // Inspect DOT emits Graphviz graph.
    run(abrufen().args(["inspect", decks.to_str().expect("decks"), "--format", "dot"]))
        .assert_success()
        .assert_stdout_contains("\"rust.borrowing\" -> \"rust.missing\"");

    // Lint SARIF emits valid SARIF 2.1.0 with W004 (isolated from repo-root abrufen.toml).
    run(abrufen().current_dir(other_cwd.path()).args([
        "lint",
        decks.to_str().expect("decks"),
        "--format",
        "sarif",
    ]))
    .assert_success()
    .assert_stdout_contains("\"version\": \"2.1.0\"")
    .assert_stdout_contains("W004");

    // Completions emit shell script cleanly.
    run(abrufen().args(["completions", "bash"]))
        .assert_success()
        .assert_stdout_contains("abrufen");
}

#[test]
fn init_scaffolds_max_cards_per_topic_100() {
    let dir = TempDir::new().expect("tempdir");
    run(abrufen().args(["init", dir.path().to_str().expect("utf8 path")])).assert_success();
    let toml = fs::read_to_string(dir.path().join("abrufen.toml")).expect("read abrufen.toml");
    assert!(
        toml.contains("max_cards_per_topic = 100"),
        "expected max_cards_per_topic = 100 in abrufen.toml, got:
{toml}"
    );
}

#[test]
fn lint_reports_detailed_e002_schema_violations_in_text_json_and_sarif() {
    let dir = TempDir::new().expect("tempdir");
    let invalid = dir.path().join("invalid.yaml");
    // Triggers E002 violations at `/topic/id` (uppercase disallowed) and `/cards/0/text` (c0 disallowed).
    fs::write(
        &invalid,
        r#"schema_version: 1
topic:
  id: BadTopicId
  name: Invalid Topic
cards:
  - id: c1
    type: cloze
    text: "Invalid {{c0::zero}} cloze"
"#,
    )
    .expect("write invalid yaml");

    let path_str = invalid.to_str().expect("utf8 path");

    // 1. Text format on stderr includes E002 and exact instance_path entries.
    run(abrufen().args(["lint", path_str]))
        .assert_code(2)
        .assert_stdout_empty()
        .assert_stderr_contains("E002")
        .assert_stderr_contains("/topic/id")
        .assert_stderr_contains("/cards/0/text");

    // 2. JSON format on stdout emits structured diagnostics for every SchemaViolation.
    let json_out = run(abrufen().args(["lint", path_str, "--format", "json"]));
    json_out.assert_code(2);
    let parsed: serde_json::Value =
        serde_json::from_str(&json_out.stdout).expect("valid lint json");
    let diags = parsed["diagnostics"].as_array().expect("diagnostics array");
    assert!(
        diags.len() >= 2,
        "expected >= 2 E002 diagnostics, got {diags:?}"
    );
    assert!(diags.iter().all(|d| d["code"] == "E002"));
    assert!(diags.iter().any(|d| {
        d["message"]
            .as_str()
            .is_some_and(|m| m.contains("/topic/id"))
    }));
    assert!(diags.iter().any(|d| {
        d["message"]
            .as_str()
            .is_some_and(|m| m.contains("/cards/0/text"))
    }));

    // 3. SARIF format on stdout emits SARIF 2.1.0 results for every SchemaViolation.
    let sarif_out = run(abrufen().args(["lint", path_str, "--format", "sarif"]));
    sarif_out.assert_code(2);
    let sarif: serde_json::Value =
        serde_json::from_str(&sarif_out.stdout).expect("valid sarif json");
    assert_eq!(sarif["version"], "2.1.0");
    let results = sarif["runs"][0]["results"]
        .as_array()
        .expect("sarif results");
    assert!(
        results.len() >= 2,
        "expected >= 2 SARIF results, got {results:?}"
    );
    assert!(results.iter().all(|r| r["ruleId"] == "E002"));
    assert!(results.iter().any(|r| {
        r["message"]["text"]
            .as_str()
            .is_some_and(|m| m.contains("/topic/id"))
    }));
    assert!(results.iter().any(|r| {
        r["message"]["text"]
            .as_str()
            .is_some_and(|m| m.contains("/cards/0/text"))
    }));

    // 4. Shared discovery error reporting in `build` also lists individual instance paths.
    run(abrufen().args(["build", path_str]))
        .assert_code(2)
        .assert_stderr_contains("/topic/id")
        .assert_stderr_contains("/cards/0/text");
}

#[test]
fn preview_outputs_compiled_notes_in_text_json_and_html_formats() {
    let dir = TempDir::new().expect("tempdir");
    let decks = dir.path().join("decks");
    fs::create_dir_all(&decks).expect("create decks");

    fs::write(
        decks.join("_deck.yaml"),
        "schema_version: 1
kind: directory
directory:
  root: true
  name: PreviewRoot
  tags: [root-tag]
",
    )
    .expect("write _deck.yaml");
    fs::write(
        decks.join("sample.yaml"),
        r"schema_version: 1
topic:
  id: demo.preview
  name: Preview Topic
cards:
  - id: active-card
    type: basic
    tags: [rust]
    front: What is `Ownership`?
    back: Each value has a single owner.
  - id: draft-card
    type: basic
    status: draft
    front: Draft question
    back: Draft answer
",
    )
    .expect("write sample.yaml");

    let decks_str = decks.to_str().expect("decks path");

    // 1. Default text preview excludes drafts and shows deck, model, key, tags, and rendered fields.
    run(abrufen().args(["preview", decks_str]))
        .assert_success()
        .assert_stdout_contains("demo.preview::active-card")
        .assert_stdout_contains("Deck:  PreviewRoot::Preview Topic")
        .assert_stdout_contains("Model: Abrufen::Basic")
        .assert_stdout_contains("root-tag")
        .assert_stdout_contains("rust")
        .assert_stdout_contains("<code>Ownership</code>")
        .assert_stdout_not_contains("demo.preview::draft-card");

    // 2. JSON preview with --include-drafts includes both notes and structured fields.
    let json_out =
        run(abrufen().args(["preview", decks_str, "--format", "json", "--include-drafts"]));
    json_out.assert_success();
    let parsed: serde_json::Value =
        serde_json::from_str(&json_out.stdout).expect("valid preview json");
    assert_eq!(parsed["schema_version"], 1);
    assert_eq!(parsed["note_count"], 2);
    let notes = parsed["notes"].as_array().expect("notes array");
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0]["canonical_key"], "demo.preview::active-card");
    assert_eq!(notes[0]["deck_name"], "PreviewRoot::Preview Topic");
    assert_eq!(notes[0]["model_name"], "Abrufen::Basic");
    assert!(
        notes[0]["fields"]["Front"]
            .as_str()
            .is_some_and(|f| f.contains("<code>Ownership</code>"))
    );
    assert_eq!(notes[1]["canonical_key"], "demo.preview::draft-card");
    assert!(
        notes[1]["tags"]
            .as_array()
            .is_some_and(|t| t.iter().any(|v| v == "abrufen::draft"))
    );

    // 3. HTML preview written to -o file produces self-contained HTML with Bento stylesheet.
    let html_path = dir.path().join("out/preview.html");
    run(abrufen().args([
        "preview",
        decks_str,
        "--format",
        "html",
        "-o",
        html_path.to_str().expect("html path"),
    ]))
    .assert_success()
    .assert_stdout_empty();
    let html = fs::read_to_string(&html_path).expect("read preview html");
    assert!(html.contains("<!DOCTYPE html>"));
    assert!(html.contains("ab-bento"));
    assert!(html.contains("MathJax"));
    assert!(html.contains("ab-pv-flip"));
    let marker = "<script type=\"application/json\" id=\"ab-preview-cards\">";
    let start = html.find(marker).expect("embedded preview JSON");
    let after = &html[start + marker.len()..];
    let end = after.find("</script>").expect("closing script");
    let cards: serde_json::Value = serde_json::from_str(&after[..end]).expect("parse cards JSON");
    let first = &cards.as_array().expect("cards array")[0];
    assert_eq!(first["key"], "demo.preview::active-card");
    assert!(
        first["front_html"]
            .as_str()
            .unwrap()
            .contains("<code>Ownership</code>")
    );

    // --serve requires --format html (EXIT_USAGE = 3)
    run(abrufen().args(["preview", decks_str, "--serve"])).assert_code(3);

    // --watch without --serve or --output exits with EXIT_USAGE (3)
    run(abrufen().args(["preview", decks_str, "--format", "html", "--watch"])).assert_code(3);
}

#[test]
fn lint_emits_w011_w012_w013_and_inspect_stats_reports_per_topic_breakdown() {
    let dir = TempDir::new().unwrap();
    let topic = dir.path().join("sample.yaml");
    fs::write(
        &topic,
        r#"schema_version: 1
topic:
  id: stats.sample
  name: Stats Sample
cards:
  - id: b1
    type: basic
    front: Explain how consistent hashing distributes keys across a ring of nodes
    back: Keys map to the next clockwise node.
  - id: b2
    type: basic
    front: Explain how consistent hashing distributes keys across ring of nodes
    back: Same concept.
  - id: c1
    type: cloze
    text: "{{c1::a}} {{c2::b}} {{c3::c}} {{c4::d}} {{c5::e}} {{c6::f}}"
  - id: out1
    type: code-output
    code:
      lang: madeuplangxyz
      code: "print(1)"
    output: "1"
    explanation: Prints 1.
"#,
    )
    .unwrap();

    let lint = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "lint",
            "--standalone",
            "--format",
            "json",
            "--deny-warnings",
            topic.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(lint.status.code(), Some(2));
    let lint_json: serde_json::Value = serde_json::from_slice(&lint.stdout).unwrap();
    let codes: Vec<&str> = lint_json["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["code"].as_str())
        .collect();
    assert!(codes.contains(&"W011"), "expected W011 in {codes:?}");
    assert!(codes.contains(&"W012"), "expected W012 in {codes:?}");
    assert!(codes.contains(&"W013"), "expected W013 in {codes:?}");

    let inspect_table = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "inspect",
            "--standalone",
            "--stats",
            topic.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(inspect_table.status.code(), Some(0));
    let table_out = String::from_utf8_lossy(&inspect_table.stdout);
    assert!(table_out.contains("Topic Coverage Stats:"));
    assert!(table_out.contains("stats.sample"));

    let inspect_json = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "inspect",
            "--standalone",
            "--stats",
            "--format",
            "json",
            topic.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(inspect_json.status.code(), Some(0));
    let parsed: serde_json::Value = serde_json::from_slice(&inspect_json.stdout).unwrap();
    let ts = parsed["topic_stats"].as_array().unwrap();
    assert_eq!(ts.len(), 1);
    assert_eq!(ts[0]["topic_id"], "stats.sample");
    assert_eq!(ts[0]["by_type"]["basic"], 2);
    assert_eq!(ts[0]["by_type"]["cloze"], 1);
    assert_eq!(ts[0]["by_type"]["code-output"], 1);
}

#[test]
fn sync_supports_selective_topic_and_filter_and_rejects_prune_combination() {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("t1.yaml"),
        r"schema_version: 1
topic:
  id: topic.alpha
  name: Alpha
  tags: [group-a]
build:
  anki_options_preset: InterviewFSRS
cards:
  - id: c1
    type: basic
    front: Alpha Q
    back: Alpha A
",
    )
    .unwrap();
    fs::write(
        dir.path().join("t2.yaml"),
        r"schema_version: 1
topic:
  id: topic.beta
  name: Beta
  tags: [group-b]
cards:
  - id: c1
    type: basic
    front: Beta Q
    back: Beta A
",
    )
    .unwrap();

    // --topic selects only topic.alpha (1 note, 1 preset)
    let out = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "sync",
            "--dry-run",
            "--format",
            "json",
            "--topic",
            "topic.alpha",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["notes_created"], 1);
    assert_eq!(json["deck_presets_applied"], 1);

    // --filter selects only group-b (1 note, 0 presets)
    let out_tag = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "sync",
            "--dry-run",
            "--format",
            "json",
            "--filter",
            "group-b",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out_tag.status.code(), Some(0));
    let json_tag: serde_json::Value = serde_json::from_slice(&out_tag.stdout).unwrap();
    assert_eq!(json_tag["notes_created"], 1);
    assert_eq!(json_tag["deck_presets_applied"], 0);

    // --prune + --topic must exit with EXIT_USAGE (3)
    let bad = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "sync",
            "--dry-run",
            "--prune",
            "--topic",
            "topic.alpha",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(3));

    // Unknown --topic must exit with EXIT_RUNTIME (1)
    let missing = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "sync",
            "--dry-run",
            "--topic",
            "topic.doesnotexist",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
}

#[test]
fn test_subcommand_checks_syntax_code_output_and_bug_hunt_and_rejects_missing_runner() {
    let dir = TempDir::new().unwrap();
    let ok_topic = dir.path().join("ok.yaml");
    fs::write(
        &ok_topic,
        r#"schema_version: 1
topic:
  id: py.ok
  name: Python OK
defaults:
  code_language: python
cards:
  - id: out1
    type: code-output
    code:
      lang: python
      code: |
        print(2 + 2)
    output: "4"
    explanation: Prints 4.
  - id: bh1
    type: bug-hunt
    bad_code:
      lang: python
      code: |
        def add(a, b):
            return a - b
    good_code:
      lang: python
      code: |
        def add(a, b):
            return a + b
    bug: Subtracted instead of adding.
"#,
    )
    .unwrap();

    // Missing --runner exits with EXIT_USAGE (3)
    let no_runner = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args(["test", "--standalone", ok_topic.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(no_runner.status.code(), Some(3));

    // Passing topic with --runner python3
    let pass = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "test",
            "--standalone",
            "--runner",
            "python3",
            "--format",
            "json",
            ok_topic.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(pass.status.code(), Some(0));
    let report: serde_json::Value = serde_json::from_slice(&pass.stdout).unwrap();
    assert_eq!(report["checks_failed"], 0);
    assert!(report["checks_passed"].as_u64().unwrap() >= 5);

    // Failing topic: code-output mismatch + identical bug-hunt
    let bad_topic = dir.path().join("bad.yaml");
    fs::write(
        &bad_topic,
        r#"schema_version: 1
topic:
  id: py.bad
  name: Python Bad
cards:
  - id: out_wrong
    type: code-output
    code:
      lang: python
      code: "print('actual')"
    output: "expected"
    explanation: Mismatch test.
  - id: bh_same
    type: bug-hunt
    bad_code:
      lang: python
      code: "x = 1"
    good_code:
      lang: python
      code: "x = 1"
    bug: Identical snippets.
"#,
    )
    .unwrap();

    let fail = Command::new(env!("CARGO_BIN_EXE_abrufen"))
        .args([
            "test",
            "--standalone",
            "--runner",
            "python3",
            "--format",
            "json",
            bad_topic.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(fail.status.code(), Some(2));
    let fail_report: serde_json::Value = serde_json::from_slice(&fail.stdout).unwrap();
    assert_eq!(fail_report["checks_failed"], 2);
}
