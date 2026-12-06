//! Content rendering pipeline: `CommonMark`/GFM, code-span-safe `MathJax`,
//! CSS-classed `syntect` highlighting, `#region`/`lines` extraction, unified diffs, and `BLAKE3` media bundling.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use abrufen_schema::{CodeSnippet, ContentFormat, MediaAsset, MermaidRender};
use pulldown_cmark::{CodeBlockKind, CowStr, Event, Options, Parser, Tag, TagEnd, html};
use regex::Regex;
use similar::{ChangeTag, TextDiff};
use syntect::html::{ClassStyle, ClassedHTMLGenerator};
use syntect::parsing::SyntaxSet;
use syntect::util::LinesWithEndings;
use thiserror::Error;

static SYNTAX_SET: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);
static REGION_START_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?://|#|--|/\*|<!--)\s*#?region(?:\s+([^\s*/<>]+))?").expect("valid region re")
});
static END_REGION_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?://|#|--|/\*|<!--)\s*#?endregion\b").expect("valid endregion re")
});

const MATH_TOKEN_PREFIX: &str = "ABRUFENMATHTOKEN";
const MATH_TOKEN_SUFFIX: &str = "END";

/// Errors returned during content or asset rendering.
#[derive(Debug, Error)]
pub enum RenderError {
    /// I/O error reading an external snippet or media asset.
    #[error("failed to read asset '{}': {source}", path.display())]
    Io {
        /// Path that failed.
        path: PathBuf,
        /// Underlying OS error.
        #[source]
        source: std::io::Error,
    },
    /// Path escaped the workspace root.
    #[error("path '{}' escapes workspace root", path.display())]
    PathEscape {
        /// Offending path.
        path: PathBuf,
    },
    /// Requested code region or line range could not be extracted.
    #[error("failed to extract code snippet: {0}")]
    SnippetExtraction(String),
    /// External Mermaid diagram rendering (`mmdc`) failed or timed out.
    #[error("mermaid diagram rendering failed: {0}")]
    MermaidFailed(String),
}

/// Timeout enforced on each external `mmdc` Mermaid diagram render invocation.
const MERMAID_RENDER_TIMEOUT: Duration = Duration::from_secs(15);

/// Options controlling content, `MathJax`, local media, and Mermaid rendering.
#[derive(Debug, Clone, Copy)]
pub struct RenderOptions<'a> {
    /// Source content format (`Markdown`, `Html`, or `Plain`).
    pub format: ContentFormat,
    /// Whether `MathJax` delimiters are shielded and normalized.
    pub mathjax_enabled: bool,
    /// How fenced `mermaid` code blocks are handled (`None`, `Svg`, or `Png`).
    pub mermaid_render: MermaidRender,
    /// Optional workspace root enforcing path containment for local assets.
    pub workspace_root: Option<&'a Path>,
    /// Whether local assets outside `workspace_root` are permitted.
    pub allow_external: bool,
}

/// Bundled media asset ready to emit into `.apkg` or upload via `AnkiConnect`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundledMedia {
    /// Deterministic `abrufen_<blake3_16>.<ext>` filename.
    pub anki_filename: String,
    /// Raw file bytes.
    pub bytes: Vec<u8>,
}

/// Renders text in the specified [`ContentFormat`], shielding `MathJax` expressions outside code spans.
#[must_use]
pub fn render_content(input: &str, format: ContentFormat, mathjax_enabled: bool) -> String {
    match format {
        ContentFormat::Html => input.to_owned(),
        ContentFormat::Plain => escape_html(input).replace('\n', "<br>"),
        ContentFormat::Markdown => render_markdown(input, mathjax_enabled),
    }
}

/// Renders text according to [`RenderOptions`], bundling any local Markdown image references
/// (`![alt](./img.png)`) and compiled `mermaid` diagrams into `media_store`.
pub fn render_content_with_media(
    input: &str,
    opts: RenderOptions<'_>,
    topic_file: &Path,
    media_store: &mut BTreeMap<String, BundledMedia>,
) -> Result<String, RenderError> {
    match opts.format {
        ContentFormat::Html => Ok(input.to_owned()),
        ContentFormat::Plain => Ok(escape_html(input).replace('\n', "<br>")),
        ContentFormat::Markdown => render_markdown_with_media(input, opts, topic_file, media_store),
    }
}

/// Renders `CommonMark` + GFM Markdown to HTML with code-span-precedence `MathJax` shielding.
#[must_use]
pub fn render_markdown(input: &str, mathjax_enabled: bool) -> String {
    let (shielded, tokens) = if mathjax_enabled {
        shield_mathjax(input)
    } else {
        (input.to_owned(), Vec::new())
    };

    let parser = Parser::new_ext(&shielded, gfm_options());
    let mut html_out = String::with_capacity(shielded.len() + 32);
    html::push_html(&mut html_out, parser);

    restore_math_tokens(html_out, &tokens)
}

/// Renders `CommonMark` + GFM Markdown to HTML, bundling local relative image links and
/// (when `opts.mermaid_render != MermaidRender::None`) compiled `mermaid` diagrams into `media_store`.
pub fn render_markdown_with_media(
    input: &str,
    opts: RenderOptions<'_>,
    topic_file: &Path,
    media_store: &mut BTreeMap<String, BundledMedia>,
) -> Result<String, RenderError> {
    render_markdown_with_media_and_bin(input, opts, topic_file, media_store, Path::new("mmdc"))
}

fn render_markdown_with_media_and_bin(
    input: &str,
    opts: RenderOptions<'_>,
    topic_file: &Path,
    media_store: &mut BTreeMap<String, BundledMedia>,
    mermaid_bin: &Path,
) -> Result<String, RenderError> {
    let (shielded, tokens) = if opts.mathjax_enabled {
        shield_mathjax(input)
    } else {
        (input.to_owned(), Vec::new())
    };

    let canon_root = opts.workspace_root.and_then(|r| fs::canonicalize(r).ok());
    let mut events: Vec<Event<'_>> = Vec::new();
    let mut mermaid_buf: Option<String> = None;

    for event in Parser::new_ext(&shielded, gfm_options()) {
        if let Some(buf) = mermaid_buf.as_mut() {
            match event {
                Event::Text(text) | Event::Code(text) => buf.push_str(&text),
                Event::End(TagEnd::CodeBlock) => {
                    let source = mermaid_buf.take().unwrap_or_default();
                    let anki_filename = render_mermaid_diagram(
                        &source,
                        opts.mermaid_render,
                        mermaid_bin,
                        media_store,
                    )?;
                    let html_block = format!(
                        "<div class=\"ab-mermaid\"><img src=\"{}\" alt=\"Mermaid diagram\"></div>",
                        escape_html(&anki_filename)
                    );
                    events.push(Event::Html(CowStr::Boxed(html_block.into_boxed_str())));
                }
                _ => {}
            }
            continue;
        }

        match event {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref info)))
                if opts.mermaid_render != MermaidRender::None
                    && info
                        .split_whitespace()
                        .next()
                        .is_some_and(|tok| tok.eq_ignore_ascii_case("mermaid")) =>
            {
                mermaid_buf = Some(String::new());
            }
            Event::Start(Tag::Image {
                link_type,
                dest_url,
                title,
                id,
            }) if is_local_media_url(&dest_url) => {
                let hashed = bundle_single_media(
                    topic_file,
                    &dest_url,
                    canon_root.as_deref(),
                    opts.allow_external,
                    media_store,
                )?;
                events.push(Event::Start(Tag::Image {
                    link_type,
                    dest_url: CowStr::Boxed(hashed.into_boxed_str()),
                    title,
                    id,
                }));
            }
            other => events.push(other),
        }
    }

    let mut html_out = String::with_capacity(shielded.len() + 32);
    html::push_html(&mut html_out, events.into_iter());
    Ok(restore_math_tokens(html_out, &tokens))
}

/// Compiles a Mermaid diagram via external `mmdc` into SVG or PNG bytes and deduplicates it
/// into `media_store` using a deterministic `BLAKE3` filename.
fn render_mermaid_diagram(
    source: &str,
    mode: MermaidRender,
    mermaid_bin: &Path,
    media_store: &mut BTreeMap<String, BundledMedia>,
) -> Result<String, RenderError> {
    let ext = match mode {
        MermaidRender::Svg => "svg",
        MermaidRender::Png => "png",
        MermaidRender::None => {
            return Err(RenderError::MermaidFailed(
                "mermaid rendering called with MermaidRender::None".to_owned(),
            ));
        }
    };

    let tmp_dir = tempfile::TempDir::new()
        .map_err(|e| RenderError::MermaidFailed(format!("failed to create temp directory: {e}")))?;
    let input_path = tmp_dir.path().join("diagram.mmd");
    let output_path = tmp_dir.path().join(format!("diagram.{ext}"));
    let stderr_path = tmp_dir.path().join("stderr.log");

    fs::write(&input_path, source)
        .map_err(|e| RenderError::MermaidFailed(format!("failed to write mermaid source: {e}")))?;
    let stderr_file = fs::File::create(&stderr_path)
        .map_err(|e| RenderError::MermaidFailed(format!("failed to create stderr log: {e}")))?;

    // Redirect stdout to null and stderr to a temp file to avoid OS pipe buffer deadlocks.
    let mut child = Command::new(mermaid_bin)
        .arg("-i")
        .arg(&input_path)
        .arg("-o")
        .arg(&output_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(stderr_file))
        .spawn()
        .map_err(|e| {
            RenderError::MermaidFailed(format!(
                "could not spawn '{}' (install mermaid-cli or set build.mermaid_render: none): {e}",
                mermaid_bin.display()
            ))
        })?;

    let deadline = Instant::now() + MERMAID_RENDER_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RenderError::MermaidFailed(format!(
                        "'{}' timed out after {}s",
                        mermaid_bin.display(),
                        MERMAID_RENDER_TIMEOUT.as_secs()
                    )));
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RenderError::MermaidFailed(format!(
                    "failed waiting on '{}': {e}",
                    mermaid_bin.display()
                )));
            }
        }
    };

    if !status.success() {
        let stderr_text = fs::read_to_string(&stderr_path).unwrap_or_default();
        return Err(RenderError::MermaidFailed(format!(
            "'{}' exited with {status}: {}",
            mermaid_bin.display(),
            stderr_text.trim()
        )));
    }

    let bytes = fs::read(&output_path).map_err(|e| {
        RenderError::MermaidFailed(format!("failed to read rendered {ext} output: {e}"))
    })?;
    let hash = blake3::hash(&bytes).to_hex();
    let short_hash = &hash.as_str()[..16];
    let anki_filename = format!("abrufen_{short_hash}.{ext}");
    media_store
        .entry(anki_filename.clone())
        .or_insert_with(|| BundledMedia {
            anki_filename: anki_filename.clone(),
            bytes,
        });
    Ok(anki_filename)
}

fn gfm_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options
}

/// Returns `true` if a Markdown image URL refers to a local filesystem asset rather than a remote or data URI.
#[must_use]
pub fn is_local_media_url(url: &str) -> bool {
    let trimmed = url.trim();
    !(trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("//")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("mailto:"))
}

/// Extracts raw source text for a [`CodeSnippet`] (inline or external `file` with optional `region`/`lines`).
pub fn extract_snippet_source(
    topic_file: &Path,
    snippet: &CodeSnippet,
    workspace_root: Option<&Path>,
    allow_external: bool,
) -> Result<(String, Option<String>), RenderError> {
    if let Some(inline) = &snippet.code {
        return Ok((dedent(inline), snippet.lang.clone()));
    }

    let rel_file = snippet.file.as_deref().ok_or_else(|| {
        RenderError::SnippetExtraction("snippet has neither code nor file".to_owned())
    })?;
    let base_dir = topic_file.parent().unwrap_or_else(|| Path::new("."));
    let candidate = base_dir.join(rel_file);
    let canonical = fs::canonicalize(&candidate).map_err(|source| RenderError::Io {
        path: candidate,
        source,
    })?;

    if !allow_external
        && let Some(root) = workspace_root
        && let Ok(canon_root) = fs::canonicalize(root)
        && !canonical.starts_with(&canon_root)
    {
        return Err(RenderError::PathEscape { path: canonical });
    }

    let content = fs::read_to_string(&canonical).map_err(|source| RenderError::Io {
        path: canonical.clone(),
        source,
    })?;

    let extracted = if let Some(region) = &snippet.region {
        extract_region(&content, region)?
    } else if let Some(lines) = &snippet.lines {
        extract_lines(&content, lines)?
    } else {
        content
    };

    let ext_lang = canonical
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_owned);
    Ok((dedent(&extracted), snippet.lang.clone().or(ext_lang)))
}

/// Renders already-extracted source code and snippet metadata into CSS-classed HTML.
#[must_use]
pub fn render_extracted_snippet(source: &str, lang: &str, snippet: &CodeSnippet) -> String {
    let highlighted = highlight_code(source, lang);

    let mut html_out = String::with_capacity(highlighted.len() + 64);
    if let Some(title) = &snippet.title {
        let _ = write!(
            html_out,
            "<div class=\"ab-code-title\">{}</div>",
            escape_html(title)
        );
    }
    let _ = write!(
        html_out,
        "<pre class=\"ab-code\" data-lang=\"{}\"><code>{highlighted}</code></pre>",
        escape_html(lang)
    );
    if let Some(notes) = &snippet.notes {
        let _ = write!(
            html_out,
            "<div class=\"ab-code-notes\">{}</div>",
            escape_html(notes)
        );
    }
    html_out
}

/// Renders a [`CodeSnippet`] to semantic CSS-classed HTML (`<pre class="ab-code">...</pre>`).
pub fn render_code_snippet(
    topic_file: &Path,
    snippet: &CodeSnippet,
    fallback_lang: Option<&str>,
    workspace_root: Option<&Path>,
    allow_external: bool,
) -> Result<String, RenderError> {
    let (source, detected_lang) =
        extract_snippet_source(topic_file, snippet, workspace_root, allow_external)?;
    let lang = detected_lang.as_deref().or(fallback_lang).unwrap_or("txt");
    Ok(render_extracted_snippet(&source, lang, snippet))
}

/// Returns `true` if `lang` is recognized by `syntect`'s bundled syntax set or is an explicit
/// plain-text identifier (`txt`, `text`, `plain`, `plaintext`).
///
/// This is the single source of truth shared between syntax highlighting and linter rule `W013`
/// (`unknown-code-lang`) so unknown tokens that silently fall back to plain text are flagged.
#[must_use]
pub fn is_known_syntax_lang(lang: &str) -> bool {
    let trimmed = lang.trim();
    if trimmed.is_empty() {
        return false;
    }
    if matches!(
        trimmed.to_ascii_lowercase().as_str(),
        "txt" | "text" | "plain" | "plaintext"
    ) {
        return true;
    }
    SYNTAX_SET.find_syntax_by_token(trimmed).is_some()
        || SYNTAX_SET.find_syntax_by_extension(trimmed).is_some()
}

/// Highlights source code into `<span class="ab-tok-...">` HTML using `syntect`.
#[must_use]
pub fn highlight_code(source: &str, lang: &str) -> String {
    let syntax = SYNTAX_SET
        .find_syntax_by_token(lang)
        .or_else(|| SYNTAX_SET.find_syntax_by_extension(lang))
        .unwrap_or_else(|| SYNTAX_SET.find_syntax_plain_text());

    let mut generator = ClassedHTMLGenerator::new_with_class_style(
        syntax,
        &SYNTAX_SET,
        ClassStyle::SpacedPrefixed { prefix: "ab-tok-" },
    );

    for line in LinesWithEndings::from(source) {
        if generator
            .parse_html_for_line_which_includes_newline(line)
            .is_err()
        {
            return escape_html(source);
        }
    }
    generator.finalize()
}

/// Generates a unified line-level HTML diff between `bad` and `good` code for `bug-hunt` cards.
#[must_use]
pub fn render_unified_diff(bad: &str, good: &str) -> String {
    let diff = TextDiff::from_lines(bad, good);
    let mut out = String::from("<pre class=\"ab-diff\">");
    for change in diff.iter_all_changes() {
        let (cls, prefix) = match change.tag() {
            ChangeTag::Delete => ("ab-diff-del", "- "),
            ChangeTag::Insert => ("ab-diff-add", "+ "),
            ChangeTag::Equal => ("ab-diff-ctx", "  "),
        };
        let line = change.value().trim_end_matches('\n');
        let _ = writeln!(
            out,
            "<span class=\"{cls}\">{prefix}{}</span>",
            escape_html(line)
        );
    }
    out.push_str("</pre>");
    out
}

/// Loads, hashes (`BLAKE3`, 16 hex chars), deduplicates, and renders `card.media` into `<figure>` HTML.
pub fn bundle_media_assets(
    topic_file: &Path,
    assets: &[MediaAsset],
    workspace_root: Option<&Path>,
    allow_external: bool,
    media_store: &mut BTreeMap<String, BundledMedia>,
) -> Result<String, RenderError> {
    if assets.is_empty() {
        return Ok(String::new());
    }
    let canon_root = workspace_root.and_then(|r| fs::canonicalize(r).ok());
    let mut html_out = String::new();

    for asset in assets {
        let anki_filename = bundle_single_media(
            topic_file,
            &asset.path,
            canon_root.as_deref(),
            allow_external,
            media_store,
        )?;

        let alt = escape_html(asset.alt.as_deref().unwrap_or(""));
        let occlusion_attr = if asset.occlusion {
            " data-ab-occlusion=\"true\""
        } else {
            ""
        };
        let _ = write!(
            html_out,
            "<figure class=\"ab-media\"{occlusion_attr}><img src=\"{anki_filename}\" alt=\"{alt}\"></figure>"
        );
    }

    Ok(html_out)
}

fn bundle_single_media(
    topic_file: &Path,
    rel_path: &str,
    canon_root: Option<&Path>,
    allow_external: bool,
    media_store: &mut BTreeMap<String, BundledMedia>,
) -> Result<String, RenderError> {
    let base_dir = topic_file.parent().unwrap_or_else(|| Path::new("."));
    let candidate = base_dir.join(rel_path);
    let canonical = fs::canonicalize(&candidate).map_err(|source| RenderError::Io {
        path: candidate,
        source,
    })?;
    if !allow_external
        && let Some(root) = canon_root
        && !canonical.starts_with(root)
    {
        return Err(RenderError::PathEscape { path: canonical });
    }

    let bytes = fs::read(&canonical).map_err(|source| RenderError::Io {
        path: canonical.clone(),
        source,
    })?;
    let ext = canonical
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin")
        .to_ascii_lowercase();
    let hash_hex = blake3::hash(&bytes).to_hex();
    let anki_filename = format!("abrufen_{}.{ext}", &hash_hex[..16]);

    media_store
        .entry(anki_filename.clone())
        .or_insert_with(|| BundledMedia {
            anki_filename: anki_filename.clone(),
            bytes,
        });

    Ok(anki_filename)
}

/// Strips a single outer `<p>...</p>` wrapper from rendered HTML for inline contexts
/// such as table headers, cells, or list items.
///
/// Multi-paragraph or non-paragraph HTML is returned trimmed without modifying inner tags.
#[must_use]
pub fn strip_outer_paragraph(html: &str) -> &str {
    let trimmed = html.trim();
    if let Some(inner) = trimmed
        .strip_prefix("<p>")
        .and_then(|s| s.strip_suffix("</p>"))
        && !inner.contains("</p>")
    {
        return inner;
    }
    trimmed
}

/// Escapes special HTML characters (`&`, `<`, `>`, `"`, `'`).
#[must_use]
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn restore_math_tokens(html_out: String, tokens: &[String]) -> String {
    if tokens.is_empty() {
        return html_out;
    }
    let mut result = String::with_capacity(html_out.len() + tokens.len() * 16);
    let mut rest = html_out.as_str();
    while let Some(pos) = rest.find(MATH_TOKEN_PREFIX) {
        result.push_str(&rest[..pos]);
        let after_prefix = &rest[pos + MATH_TOKEN_PREFIX.len()..];
        if let Some(end_pos) = after_prefix.find(MATH_TOKEN_SUFFIX)
            && let Ok(idx) = after_prefix[..end_pos].parse::<usize>()
            && let Some(math_html) = tokens.get(idx)
        {
            result.push_str(math_html);
            rest = &after_prefix[end_pos + MATH_TOKEN_SUFFIX.len()..];
            continue;
        }
        result.push_str(MATH_TOKEN_PREFIX);
        rest = after_prefix;
    }
    result.push_str(rest);
    result
}

fn shield_mathjax(input: &str) -> (String, Vec<String>) {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0;

    while i < len {
        // Fenced code blocks (``` or ~~~, 3+ chars) take strict precedence over MathJax.
        if (bytes[i] == b'`' || bytes[i] == b'~')
            && bytes[i..].iter().take_while(|&&b| b == bytes[i]).count() >= 3
        {
            let fence_char = bytes[i];
            let fence_len = bytes[i..].iter().take_while(|&&b| b == fence_char).count();
            let start = i;
            i += fence_len;
            while i < len {
                if bytes[i] == fence_char {
                    let run = bytes[i..].iter().take_while(|&&b| b == fence_char).count();
                    if run >= fence_len {
                        i += run;
                        break;
                    }
                    i += run;
                } else {
                    i += 1;
                }
            }
            out.push_str(&input[start..i]);
            continue;
        }

        // Inline code spans (`...`, ``...``, etc.) take strict precedence over MathJax.
        if bytes[i] == b'`' {
            let tick_len = bytes[i..].iter().take_while(|&&b| b == b'`').count();
            let start = i;
            i += tick_len;
            while i < len {
                if bytes[i] == b'`' {
                    let run = bytes[i..].iter().take_while(|&&b| b == b'`').count();
                    i += run;
                    if run == tick_len {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            out.push_str(&input[start..i]);
            continue;
        }

        // Native Anki display math \[...\]
        if bytes[i..].starts_with(b"\\[")
            && let Some(rel_end) = input[i + 2..].find("\\]")
        {
            let body = &input[i + 2..i + 2 + rel_end];
            let idx = tokens.len();
            tokens.push(format!("\\[{}\\]", escape_html(body.trim())));
            let _ = write!(out, "{MATH_TOKEN_PREFIX}{idx}{MATH_TOKEN_SUFFIX}");
            i = i + 4 + rel_end;
            continue;
        }

        // Native Anki inline math \(...\)
        if bytes[i..].starts_with(b"\\(")
            && let Some(rel_end) = input[i + 2..].find("\\)")
        {
            let body = &input[i + 2..i + 2 + rel_end];
            let idx = tokens.len();
            tokens.push(format!("\\({}\\)", escape_html(body)));
            let _ = write!(out, "{MATH_TOKEN_PREFIX}{idx}{MATH_TOKEN_SUFFIX}");
            i = i + 4 + rel_end;
            continue;
        }

        // Display math $$...$$
        if bytes[i..].starts_with(b"$$")
            && (i == 0 || bytes[i - 1] != b'\\')
            && let Some(rel_end) = input[i + 2..].find("$$")
        {
            let body = &input[i + 2..i + 2 + rel_end];
            let idx = tokens.len();
            tokens.push(format!("\\[{}\\]", escape_html(body.trim())));
            let _ = write!(out, "{MATH_TOKEN_PREFIX}{idx}{MATH_TOKEN_SUFFIX}");
            i = i + 4 + rel_end;
            continue;
        }

        // Inline math $...$ (single line, non-empty, not preceded by \, skips escaped \$ inside)
        if bytes[i] == b'$'
            && (i == 0 || bytes[i - 1] != b'\\')
            && i + 1 < len
            && bytes[i + 1] != b'$'
            && bytes[i + 1] != b' '
            && let Some(rel_end) = find_unescaped_dollar(&input[i + 1..])
        {
            let body = &input[i + 1..i + 1 + rel_end];
            if !body.is_empty() && !body.contains('\n') && !body.ends_with(' ') {
                let idx = tokens.len();
                tokens.push(format!("\\({}\\)", escape_html(body)));
                let _ = write!(out, "{MATH_TOKEN_PREFIX}{idx}{MATH_TOKEN_SUFFIX}");
                i = i + 2 + rel_end;
                continue;
            }
        }

        let ch = input[i..].chars().next().expect("valid utf8 boundary");
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, tokens)
}

fn find_unescaped_dollar(slice: &str) -> Option<usize> {
    let bytes = slice.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            return None;
        }
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'$' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn extract_region(content: &str, name: &str) -> Result<String, RenderError> {
    let mut extracted = Vec::new();
    let mut found = 0usize;
    let mut depth = 0usize;

    for line in content.lines() {
        if depth == 0 {
            if let Some(cap) = REGION_START_RE.captures(line)
                && cap
                    .get(1)
                    .is_some_and(|m| m.as_str().eq_ignore_ascii_case(name))
            {
                found += 1;
                depth = 1;
            }
        } else if END_REGION_RE.is_match(line) {
            depth -= 1;
            if depth > 0 {
                extracted.push(line);
            }
        } else {
            if REGION_START_RE.is_match(line) {
                depth += 1;
            }
            extracted.push(line);
        }
    }

    if found != 1 || depth != 0 {
        return Err(RenderError::SnippetExtraction(format!(
            "region '{name}' missing, duplicated, or unclosed"
        )));
    }
    Ok(extracted.join("\n"))
}

fn extract_lines(content: &str, spec: &str) -> Result<String, RenderError> {
    let (start, end): (usize, usize) = if let Some((a, b)) = spec.split_once('-') {
        (
            a.parse()
                .map_err(|_| RenderError::SnippetExtraction(format!("invalid line start '{a}'")))?,
            b.parse()
                .map_err(|_| RenderError::SnippetExtraction(format!("invalid line end '{b}'")))?,
        )
    } else {
        let n = spec
            .parse()
            .map_err(|_| RenderError::SnippetExtraction(format!("invalid line '{spec}'")))?;
        (n, n)
    };

    let all: Vec<&str> = content.lines().collect();
    if start == 0 || start > end || end > all.len() {
        return Err(RenderError::SnippetExtraction(format!(
            "line range '{spec}' out of bounds for {} lines",
            all.len()
        )));
    }
    Ok(all[start - 1..end].join("\n"))
}

fn dedent(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let min_indent = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);

    lines
        .into_iter()
        .map(|line| {
            if line.len() >= min_indent {
                &line[min_indent..]
            } else {
                line.trim_start()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn shields_mathjax_without_touching_code_spans() {
        let md = "Time is $O(n \\log n)$ and env var is `$HOME` or ``$PATH``.";
        let html = render_markdown(md, true);
        assert!(html.contains(r"\(O(n \log n)\)"), "got: {html}");
        assert!(html.contains("<code>$HOME</code>"), "got: {html}");
        assert!(html.contains("<code>$PATH</code>"), "got: {html}");
    }

    #[test]
    fn shields_native_anki_math_delimiters_and_tilde_fences() {
        let md = "Inline \\(a_1 + b_2\\) and display:\n\n\\[x_i * y_j\\]\n\n~~~bash\necho $HOME $USER\n~~~";
        let html = render_markdown(md, true);
        assert!(html.contains(r"\(a_1 + b_2\)"), "got: {html}");
        assert!(html.contains(r"\[x_i * y_j\]"), "got: {html}");
        assert!(html.contains("echo $HOME $USER"), "got: {html}");
    }

    #[test]
    fn extracts_region_and_dedents() {
        let dir = TempDir::new().expect("tempdir");
        let src_path = dir.path().join("demo.go");
        let topic_path = dir.path().join("topic.yaml");
        fs::write(
            &src_path,
            "package main\nfunc main() {\n    // #region core\n    x := 1\n    y := 2\n    // #endregion\n}\n",
        )
        .expect("write");

        let snippet = CodeSnippet {
            lang: Some("go".to_owned()),
            title: None,
            code: None,
            file: Some("demo.go".to_owned()),
            region: Some("core".to_owned()),
            lines: None,
            notes: None,
        };
        let (code, lang) = extract_snippet_source(&topic_path, &snippet, Some(dir.path()), false)
            .expect("extract");
        assert_eq!(lang.as_deref(), Some("go"));
        assert_eq!(code, "x := 1\ny := 2");
    }

    #[test]
    fn renders_unified_diff_and_blake3_media() {
        let diff = render_unified_diff("ch := make(chan int)\n", "ch := make(chan int, 1)\n");
        assert!(diff.contains("ab-diff-del"));
        assert!(diff.contains("ab-diff-add"));

        let dir = TempDir::new().expect("tempdir");
        let img = dir.path().join("diagram.png");
        fs::write(&img, b"fake-png-bytes").expect("write");
        let mut store = BTreeMap::new();
        let html = bundle_media_assets(
            &dir.path().join("topic.yaml"),
            &[MediaAsset {
                path: "diagram.png".to_owned(),
                alt: Some("Flow".to_owned()),
                occlusion: false,
            }],
            Some(dir.path()),
            false,
            &mut store,
        )
        .expect("bundle");
        assert_eq!(store.len(), 1);
        let name = store.keys().next().expect("key");
        assert!(
            name.starts_with("abrufen_")
                && Path::new(name)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        );
        assert!(html.contains(name));
    }

    #[test]
    fn bundles_local_markdown_images_and_preserves_remote_urls() {
        let dir = TempDir::new().expect("tempdir");
        fs::write(dir.path().join("arch.png"), b"png-bytes").expect("write png");
        let topic_path = dir.path().join("topic.yaml");
        let mut store = BTreeMap::new();
        let md = "Local ![arch](./arch.png) and remote ![ext](https://example.com/a.png).";
        let html = render_content_with_media(
            md,
            RenderOptions {
                format: ContentFormat::Markdown,
                mathjax_enabled: true,
                mermaid_render: MermaidRender::None,
                workspace_root: Some(dir.path()),
                allow_external: false,
            },
            &topic_path,
            &mut store,
        )
        .expect("render");
        assert_eq!(store.len(), 1);
        let hashed = store.keys().next().expect("hashed");
        assert!(html.contains(hashed), "got: {html}");
        assert!(html.contains("https://example.com/a.png"), "got: {html}");
    }

    #[test]
    fn strips_single_outer_paragraph_only() {
        let single = render_markdown("Use `HashMap` in $O(n)$", true);
        assert_eq!(
            strip_outer_paragraph(&single),
            r"Use <code>HashMap</code> in \(O(n)\)"
        );

        let multi = render_markdown("First para\n\nSecond para", true);
        assert_eq!(strip_outer_paragraph(&multi), multi.trim());
        assert_eq!(
            strip_outer_paragraph("plain &amp; text"),
            "plain &amp; text"
        );
    }

    #[test]
    fn renders_mermaid_blocks_to_svg_media_and_skips_when_none() {
        use std::os::unix::fs::PermissionsExt;

        // Place the executable test shim alongside the test binary so it works on `noexec` `/tmp` mounts.
        let exe_dir = std::env::current_exe()
            .expect("current exe")
            .parent()
            .expect("exe parent")
            .to_path_buf();
        let dir = tempfile::TempDir::new_in(exe_dir).expect("tempdir");
        let topic_file = dir.path().join("topic.yaml");
        let fake_mmdc = dir.path().join("fake-mmdc.sh");
        fs::write(
            &fake_mmdc,
            "#!/bin/sh\nwhile [ $# -gt 0 ]; do\n  if [ \"$1\" = \"-o\" ]; then out=\"$2\"; shift 2; else shift; fi\ndone\nprintf '<svg><text>ok</text></svg>' > \"$out\"\n",
        )
        .expect("write fake mmdc");
        fs::set_permissions(&fake_mmdc, fs::Permissions::from_mode(0o755)).expect("chmod");

        let md = "Before\n\n```mermaid\ngraph TD\n  A --> B\n```\n\nAfter";
        let mut store = BTreeMap::new();
        let html_svg = render_markdown_with_media_and_bin(
            md,
            RenderOptions {
                format: ContentFormat::Markdown,
                mathjax_enabled: true,
                mermaid_render: MermaidRender::Svg,
                workspace_root: Some(dir.path()),
                allow_external: false,
            },
            &topic_file,
            &mut store,
            &fake_mmdc,
        )
        .expect("mermaid svg render");
        assert_eq!(store.len(), 1);
        let asset = store.values().next().expect("asset");
        assert!(
            Path::new(&asset.anki_filename)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
        );
        assert!(html_svg.contains("<div class=\"ab-mermaid\"><img src=\"abrufen_"));

        let mut store_none = BTreeMap::new();
        let html_none = render_markdown_with_media_and_bin(
            md,
            RenderOptions {
                format: ContentFormat::Markdown,
                mathjax_enabled: true,
                mermaid_render: MermaidRender::None,
                workspace_root: Some(dir.path()),
                allow_external: false,
            },
            &topic_file,
            &mut store_none,
            &fake_mmdc,
        )
        .expect("mermaid none render");
        assert!(store_none.is_empty());
        assert!(html_none.contains("language-mermaid"));
    }

    #[test]
    fn mermaid_missing_binary_fails_fast() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let topic_file = dir.path().join("topic.yaml");
        let mut store = BTreeMap::new();
        let err = render_markdown_with_media_and_bin(
            "```mermaid\ngraph TD\nA-->B\n```",
            RenderOptions {
                format: ContentFormat::Markdown,
                mathjax_enabled: true,
                mermaid_render: MermaidRender::Svg,
                workspace_root: Some(dir.path()),
                allow_external: false,
            },
            &topic_file,
            &mut store,
            Path::new("/nonexistent/mmdc-bin"),
        )
        .unwrap_err();
        assert!(matches!(err, RenderError::MermaidFailed(_)));
    }
}
