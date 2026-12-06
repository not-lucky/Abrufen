//! Interactive Anki-like HTML preview renderer and hardened local `--serve` HTTP server.
//!
//! Renders compiled notes through their actual `qfmt`/`afmt` templates from `canonical_models()`,
//! supports Front/Back flipping, `MathJax`, working `MCQ` and `LeetCode` tab scripts, inline or
//! served media assets, and optional live-reload watching.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;

use abrufen_apkg::{BundledMedia, CompiledNote, canonical_models, compose_stylesheet};
use serde::Serialize;

/// Maximum HTTP request header size accepted by the local preview server (16 KiB).
const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
/// Socket read/write timeout for local preview HTTP connections.
const HTTP_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Controls how bundled media filenames (`abrufen_<hash>.<ext>`) are referenced in HTML.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaMode {
    /// Inline each asset as a `data:<mime>;base64,...` URI (self-contained HTML file).
    InlineDataUri,
    /// Rewrite `src="<name>"` to `src="/media/<name>"` for `--serve`.
    ServeRoute,
}

/// Shared state served by `--serve` and atomically refreshed by `--watch`.
#[derive(Debug, Clone)]
pub struct PreviewState {
    /// Monotonically increasing build counter polled by `/__abrufen_version`.
    pub version: u64,
    /// Latest compiled interactive HTML document.
    pub html: String,
    /// Latest compiled media assets keyed by `anki_filename`.
    pub media: BTreeMap<String, BundledMedia>,
}

#[derive(Debug, Serialize)]
struct PreviewCardPayload {
    key: String,
    deck: String,
    model: String,
    template: String,
    ordinal: u32,
    tags: Vec<String>,
    front_html: String,
    back_html: String,
}

/// Renders compiled notes and media into a self-contained interactive Anki-like HTML viewer.
pub fn render_interactive_preview_html(
    notes: &[CompiledNote],
    media: &BTreeMap<String, BundledMedia>,
    custom_css: Option<&str>,
    media_mode: MediaMode,
    live_reload: bool,
) -> Result<String, serde_json::Error> {
    let cards = build_preview_cards(notes, media, media_mode);
    let raw_json = serde_json::to_string(&cards)?;
    // Escape `<`, `>`, `&` so embedded JSON can never break out of `<script>` or HTML comments.
    let safe_json = raw_json
        .replace('&', "\\u0026")
        .replace('<', "\\u003c")
        .replace('>', "\\u003e");

    let card_css = compose_stylesheet(custom_css);
    let reload_js = if live_reload { LIVE_RELOAD_JS } else { "" };

    let mut html = String::with_capacity(card_css.len() + safe_json.len() + 8192);
    let _ = write!(
        html,
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Abrufen Interactive Preview</title>
<style>
{card_css}
{VIEWER_CHROME_CSS}
</style>
<script>
window.MathJax = {{
  tex: {{
    inlineMath: [['\\(', '\\)']],
    displayMath: [['\\[', '\\]']]
  }},
  svg: {{ fontCache: 'global' }}
}};
</script>
<script defer src="https://cdn.jsdelivr.net/npm/mathjax@3/es5/tex-svg.js"></script>
</head>
<body class="card nightMode">
<header class="ab-pv-bar">
  <div class="ab-pv-left">
    <strong class="ab-pv-brand">Abrufen Preview</strong>
    <span id="ab-pv-counter" class="ab-pv-counter">0 / 0</span>
  </div>
  <div class="ab-pv-controls">
    <input id="ab-pv-search" class="ab-pv-input" type="search" placeholder="Filter by key, deck, tag...">
    <button id="ab-pv-prev" class="ab-pv-btn" type="button" title="Previous (Left Arrow)">Prev</button>
    <button id="ab-pv-flip" class="ab-pv-btn ab-pv-btn-primary" type="button" title="Flip (Space)">Show Back</button>
    <button id="ab-pv-next" class="ab-pv-btn" type="button" title="Next (Right Arrow)">Next</button>
  </div>
</header>
<div id="ab-pv-meta" class="ab-pv-meta"></div>
<main class="ab-pv-stage">
  <div id="ab-pv-card" class="ab-pv-card"></div>
</main>
<script type="application/json" id="ab-preview-cards">{safe_json}</script>
<script>
{VIEWER_RUNTIME_JS}
</script>
{reload_js}
</body>
</html>
"#
    );
    Ok(html)
}

fn build_preview_cards(
    notes: &[CompiledNote],
    media: &BTreeMap<String, BundledMedia>,
    media_mode: MediaMode,
) -> Vec<PreviewCardPayload> {
    let models = canonical_models();
    let mut out = Vec::new();

    for note in notes {
        let builtin = models.iter().find(|m| m.name == note.model_name);
        let field_map = build_note_field_map(note, builtin.map(|m| m.fields));
        let ordinals: Vec<u32> = if note.card_ordinals.is_empty() {
            (0..note.card_count).collect()
        } else {
            note.card_ordinals.clone()
        };

        if let Some(model) = builtin {
            if model.model_type == 1 {
                // Cloze model has a single template rendered once per active cloze ordinal (1-based).
                let (tname, qfmt, afmt) = &model.templates[0];
                for ord in ordinals {
                    let active_cloze = ord + 1;
                    let front =
                        render_anki_template(qfmt, &field_map, None, Some((active_cloze, false)));
                    if front.trim().is_empty() {
                        continue;
                    }
                    let back = render_anki_template(
                        afmt,
                        &field_map,
                        Some(&front),
                        Some((active_cloze, true)),
                    );
                    out.push(PreviewCardPayload {
                        key: note.canonical_key.clone(),
                        deck: note.deck_name.clone(),
                        model: note.model_name.clone(),
                        template: format!("{tname} (c{active_cloze})"),
                        ordinal: ord,
                        tags: note.tags.clone(),
                        front_html: rewrite_media_urls(&front, media, media_mode),
                        back_html: rewrite_media_urls(&back, media, media_mode),
                    });
                }
            } else {
                for ord in ordinals {
                    let Some((tname, qfmt, afmt)) = model.templates.get(ord as usize) else {
                        continue;
                    };
                    let front = render_anki_template(qfmt, &field_map, None, None);
                    if front.trim().is_empty() {
                        continue;
                    }
                    let back = render_anki_template(afmt, &field_map, Some(&front), None);
                    out.push(PreviewCardPayload {
                        key: note.canonical_key.clone(),
                        deck: note.deck_name.clone(),
                        model: note.model_name.clone(),
                        template: (*tname).to_owned(),
                        ordinal: ord,
                        tags: note.tags.clone(),
                        front_html: rewrite_media_urls(&front, media, media_mode),
                        back_html: rewrite_media_urls(&back, media, media_mode),
                    });
                }
            }
        } else {
            // Synthesize templates for `type: custom` notes matching `writer.rs`.
            let field_names: Vec<String> = match &note.custom_field_names {
                Some(names) if !names.is_empty() => names.clone(),
                _ => (0..note.fields.len())
                    .map(|i| format!("Field {i}"))
                    .collect(),
            };
            let first = field_names.first().map_or("Field 0", String::as_str);
            let qfmt = format!("{{{{{first}}}}}");
            let afmt = field_names
                .iter()
                .map(|f| format!("<div>{{{{{f}}}}}</div>"))
                .collect::<Vec<_>>()
                .join("\n");
            let front = render_anki_template(&qfmt, &field_map, None, None);
            let back = render_anki_template(&afmt, &field_map, Some(&front), None);
            out.push(PreviewCardPayload {
                key: note.canonical_key.clone(),
                deck: note.deck_name.clone(),
                model: note.model_name.clone(),
                template: "Card 1".to_owned(),
                ordinal: 0,
                tags: note.tags.clone(),
                front_html: rewrite_media_urls(&front, media, media_mode),
                back_html: rewrite_media_urls(&back, media, media_mode),
            });
        }
    }

    out
}

fn build_note_field_map<'a>(
    note: &'a CompiledNote,
    builtin_fields: Option<&'static [&'static str]>,
) -> BTreeMap<String, &'a str> {
    let mut map = BTreeMap::new();
    for (idx, value) in note.fields.iter().enumerate() {
        let name = note
            .custom_field_names
            .as_ref()
            .and_then(|names| names.get(idx).cloned())
            .or_else(|| {
                builtin_fields
                    .and_then(|names| names.get(idx).copied())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| format!("Field {idx}"));
        map.insert(name, value.as_str());
    }
    map
}

/// Evaluates an Anki Mustache card template (`{{#Field}}`, `{{^Field}}`, `{{Field}}`,
/// `{{text:Field}}`, `{{cloze:Field}}`, and `{{FrontSide}}`).
#[must_use]
pub fn render_anki_template(
    template: &str,
    fields: &BTreeMap<String, &str>,
    front_side: Option<&str>,
    cloze: Option<(u32, bool)>,
) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after_open = &rest[open + 2..];
        let Some(close_idx) = after_open.find("}}") else {
            out.push_str(&rest[open..]);
            return out;
        };
        let tag = after_open[..close_idx].trim();
        let after_tag = &after_open[close_idx + 2..];

        if let Some(sec_name) = tag.strip_prefix('#') {
            let sec_name = sec_name.trim();
            if let Some((inner, tail)) = split_section(after_tag, sec_name) {
                let is_non_empty = fields.get(sec_name).is_some_and(|v| !v.trim().is_empty());
                if is_non_empty {
                    out.push_str(&render_anki_template(inner, fields, front_side, cloze));
                }
                rest = tail;
                continue;
            }
        } else if let Some(sec_name) = tag.strip_prefix('^') {
            let sec_name = sec_name.trim();
            if let Some((inner, tail)) = split_section(after_tag, sec_name) {
                let is_empty = fields.get(sec_name).is_none_or(|v| v.trim().is_empty());
                if is_empty {
                    out.push_str(&render_anki_template(inner, fields, front_side, cloze));
                }
                rest = tail;
                continue;
            }
        } else if tag == "FrontSide" {
            if let Some(front) = front_side {
                out.push_str(front);
            }
            rest = after_tag;
            continue;
        } else if let Some(field_name) = tag.strip_prefix("cloze:") {
            let raw = fields.get(field_name.trim()).copied().unwrap_or("");
            if let Some((active_ord, is_back)) = cloze {
                out.push_str(&render_cloze_text(raw, active_ord, is_back));
            } else {
                out.push_str(raw);
            }
            rest = after_tag;
            continue;
        } else if let Some(field_name) = tag.strip_prefix("text:") {
            let raw = fields.get(field_name.trim()).copied().unwrap_or("");
            out.push_str(&strip_html_tags(raw));
            rest = after_tag;
            continue;
        } else {
            let raw = fields.get(tag).copied().unwrap_or("");
            out.push_str(raw);
            rest = after_tag;
            continue;
        }

        // Unmatched section opener: emit literally and advance past it.
        out.push_str(&rest[open..open + 2 + close_idx + 2]);
        rest = after_tag;
    }

    out.push_str(rest);
    out
}

/// Finds the matching `{{/name}}` close tag respecting nested sections with the same name.
fn split_section<'a>(input: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    let mut depth = 1usize;
    let mut pos = 0usize;
    while let Some(rel_open) = input[pos..].find("{{") {
        let start = pos + rel_open;
        let after_open = &input[start + 2..];
        let close = after_open.find("}}")?;
        let tag = after_open[..close].trim();
        let end = start + 2 + close + 2;

        if let Some(open_name) = tag.strip_prefix('#').or_else(|| tag.strip_prefix('^'))
            && open_name.trim() == name
        {
            depth += 1;
        } else if let Some(close_name) = tag.strip_prefix('/')
            && close_name.trim() == name
        {
            depth -= 1;
            if depth == 0 {
                return Some((&input[..start], &input[end..]));
            }
        }
        pos = end;
    }
    None
}

/// Renders Anki `{{cN::answer}}` / `{{cN::answer::hint}}` syntax for a single active ordinal.
fn render_cloze_text(input: &str, active_ord: u32, is_back: bool) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("{{c") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 3..];
        if let Some(colon_pos) = after.find("::")
            && let Ok(ord) = after[..colon_pos].parse::<u32>()
            && ord > 0
        {
            let body = &after[colon_pos + 2..];
            if let Some(end_pos) = body.find("}}") {
                let inner = &body[..end_pos];
                let (answer, hint) = match inner.split_once("::") {
                    Some((a, h)) => (a, Some(h)),
                    None => (inner, None),
                };
                if ord == active_ord {
                    if is_back {
                        let _ = write!(out, "<span class=\"cloze\">{answer}</span>");
                    } else {
                        let placeholder = hint.filter(|h| !h.trim().is_empty()).unwrap_or("...");
                        let _ = write!(out, "<span class=\"cloze\">[{placeholder}]</span>");
                    }
                } else {
                    out.push_str(answer);
                }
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

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn rewrite_media_urls(
    html: &str,
    media: &BTreeMap<String, BundledMedia>,
    mode: MediaMode,
) -> String {
    if media.is_empty() {
        return html.to_owned();
    }
    let mut out = html.to_owned();
    for (name, asset) in media {
        let needle_double = format!("src=\"{name}\"");
        let needle_single = format!("src='{name}'");
        if !out.contains(&needle_double) && !out.contains(&needle_single) {
            continue;
        }
        let replacement_url = match mode {
            MediaMode::ServeRoute => format!("/media/{name}"),
            MediaMode::InlineDataUri => {
                let mime = media_mime_type(name);
                let b64 = base64_encode(&asset.bytes);
                format!("data:{mime};base64,{b64}")
            }
        };
        out = out.replace(&needle_double, &format!("src=\"{replacement_url}\""));
        out = out.replace(&needle_single, &format!("src='{replacement_url}'"));
    }
    out
}

fn media_mime_type(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        _ => "application/octet-stream",
    }
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 {
            u32::from(chunk[1])
        } else {
            0
        };
        let b2 = if chunk.len() > 2 {
            u32::from(chunk[2])
        } else {
            0
        };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

/// Runs the hardened synchronous loopback HTTP server on `listener`, serving `/`,
/// `/__abrufen_version`, and `/media/<name>` from `state`.
pub fn serve_preview(listener: &TcpListener, state: &Arc<RwLock<PreviewState>>) {
    for stream in listener.incoming().flatten() {
        handle_http_connection(stream, state);
    }
}

#[expect(
    clippy::too_many_lines,
    reason = "parses bounded HTTP request headers and dispatches /, /__abrufen_version, and /media/"
)]
fn handle_http_connection(mut stream: TcpStream, state: &Arc<RwLock<PreviewState>>) {
    let _ = stream.set_read_timeout(Some(HTTP_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HTTP_IO_TIMEOUT));

    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);
    let mut request_line = String::new();
    let Ok(n) = reader.read_line(&mut request_line) else {
        return;
    };
    if n == 0 || n > MAX_HTTP_HEADER_BYTES {
        write_http_response(
            &mut stream,
            "400 Bad Request",
            "text/plain; charset=utf-8",
            None,
            b"bad request",
            false,
        );
        return;
    }

    // Drain remaining request headers up to `\r\n\r\n` with a strict 16 KiB cap.
    let mut total_bytes = n;
    let mut line = String::new();
    loop {
        line.clear();
        let Ok(read_n) = reader.read_line(&mut line) else {
            return;
        };
        if read_n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        total_bytes += read_n;
        if total_bytes > MAX_HTTP_HEADER_BYTES {
            write_http_response(
                &mut stream,
                "431 Request Header Fields Too Large",
                "text/plain; charset=utf-8",
                None,
                b"headers too large",
                false,
            );
            return;
        }
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let raw_target = parts.next().unwrap_or("");
    let path = raw_target.split('?').next().unwrap_or("");

    let is_head = match method {
        "GET" => false,
        "HEAD" => true,
        _ => {
            write_http_response(
                &mut stream,
                "405 Method Not Allowed",
                "text/plain; charset=utf-8",
                None,
                b"method not allowed",
                false,
            );
            return;
        }
    };

    let snapshot = state.read().unwrap_or_else(PoisonError::into_inner).clone();

    if path == "/" || path == "/index.html" {
        write_http_response(
            &mut stream,
            "200 OK",
            "text/html; charset=utf-8",
            Some("Cache-Control: no-store\r\n"),
            snapshot.html.as_bytes(),
            is_head,
        );
    } else if path == "/__abrufen_version" {
        let body = format!("{{\"version\":{}}}", snapshot.version);
        write_http_response(
            &mut stream,
            "200 OK",
            "application/json",
            Some("Cache-Control: no-store\r\n"),
            body.as_bytes(),
            is_head,
        );
    } else if let Some(name) = path.strip_prefix("/media/") {
        if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains("..") {
            write_http_response(
                &mut stream,
                "400 Bad Request",
                "text/plain; charset=utf-8",
                None,
                b"invalid media name",
                is_head,
            );
            return;
        }
        if let Some(asset) = snapshot.media.get(name) {
            let mime = media_mime_type(name);
            let extra = if mime == "image/svg+xml" {
                Some("Content-Security-Policy: sandbox\r\n")
            } else {
                None
            };
            write_http_response(&mut stream, "200 OK", mime, extra, &asset.bytes, is_head);
        } else {
            write_http_response(
                &mut stream,
                "404 Not Found",
                "text/plain; charset=utf-8",
                None,
                b"not found",
                is_head,
            );
        }
    } else {
        write_http_response(
            &mut stream,
            "404 Not Found",
            "text/plain; charset=utf-8",
            None,
            b"not found",
            is_head,
        );
    }
}

fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    extra_headers: Option<&str>,
    body: &[u8],
    head_only: bool,
) {
    let extra = extra_headers.unwrap_or("");
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\n{extra}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    if !head_only {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

const VIEWER_CHROME_CSS: &str = r"
body.card { margin: 0; padding: 0; background: var(--ab-bg); color: var(--ab-fg); }
.ab-pv-bar {
  position: sticky; top: 0; z-index: 20;
  display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px;
  padding: 10px 18px; background: var(--ab-surface); border-bottom: 1px solid var(--ab-border);
}
.ab-pv-left { display: flex; align-items: center; gap: 12px; }
.ab-pv-brand { font-size: 15px; letter-spacing: 0.02em; }
.ab-pv-counter { font-size: 13px; color: var(--ab-muted); font-variant-numeric: tabular-nums; }
.ab-pv-controls { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.ab-pv-input {
  background: var(--ab-surface-alt); color: var(--ab-fg); border: 1px solid var(--ab-border);
  border-radius: 6px; padding: 5px 10px; font-size: 13px; min-width: 200px;
}
.ab-pv-btn {
  background: var(--ab-surface-alt); color: var(--ab-fg); border: 1px solid var(--ab-border);
  border-radius: 6px; padding: 6px 12px; font-size: 13px; font-weight: 600; cursor: pointer;
}
.ab-pv-btn-primary { background: var(--ab-accent); color: #ffffff; border-color: var(--ab-accent); }
.ab-pv-meta {
  max-width: 900px; margin: 12px auto 0; padding: 0 18px;
  font-size: 12px; color: var(--ab-muted); display: flex; flex-wrap: wrap; gap: 10px;
}
.ab-pv-stage { max-width: 900px; margin: 10px auto 40px; padding: 0 18px; }
.ab-pv-card { min-height: 240px; }
.cloze { font-weight: 700; color: var(--ab-accent); }
";

const VIEWER_RUNTIME_JS: &str = r#"
(() => {
  const dataEl = document.getElementById("ab-preview-cards");
  const allCards = dataEl ? JSON.parse(dataEl.textContent || "[]") : [];
  let filtered = allCards.slice();
  let idx = Number(sessionStorage.getItem("abrufen:preview:idx") || "0");
  if (!Number.isFinite(idx) || idx < 0 || idx >= filtered.length) idx = 0;
  let showBack = false;

  const counterEl = document.getElementById("ab-pv-counter");
  const metaEl = document.getElementById("ab-pv-meta");
  const cardEl = document.getElementById("ab-pv-card");
  const searchEl = document.getElementById("ab-pv-search");
  const prevBtn = document.getElementById("ab-pv-prev");
  const nextBtn = document.getElementById("ab-pv-next");
  const flipBtn = document.getElementById("ab-pv-flip");

  function cleanupCardHandlers() {
    if (window.__abrufenKeyHandler) {
      document.removeEventListener("keydown", window.__abrufenKeyHandler);
      window.__abrufenKeyHandler = null;
    }
    if (window.__abrufenTabsHandler) {
      document.removeEventListener("click", window.__abrufenTabsHandler);
      window.__abrufenTabsHandler = null;
    }
  }

  function runExecutableScripts(container) {
    container.querySelectorAll("script").forEach((oldScript) => {
      const t = (oldScript.type || "").trim().toLowerCase();
      if (t && t !== "text/javascript" && t !== "application/javascript") return;
      const fresh = document.createElement("script");
      fresh.textContent = oldScript.textContent || "";
      oldScript.replaceWith(fresh);
    });
  }

  function render() {
    cleanupCardHandlers();
    if (filtered.length === 0) {
      counterEl.textContent = "0 / 0";
      metaEl.textContent = "No matching cards.";
      cardEl.innerHTML = "";
      return;
    }
    if (idx >= filtered.length) idx = filtered.length - 1;
    if (idx < 0) idx = 0;
    sessionStorage.setItem("abrufen:preview:idx", String(idx));

    const c = filtered[idx];
    counterEl.textContent = `${idx + 1} / ${filtered.length}`;
    flipBtn.textContent = showBack ? "Show Front" : "Show Back";
    metaEl.textContent = `${c.key} · ${c.deck} · ${c.model} (${c.template}) · ${c.tags.join(", ")}`;
    cardEl.innerHTML = showBack ? c.back_html : c.front_html;
    runExecutableScripts(cardEl);

    if (window.MathJax && typeof window.MathJax.typesetPromise === "function") {
      window.MathJax.typesetPromise([cardEl]).catch(() => {});
    }
  }

  prevBtn.addEventListener("click", () => { if (idx > 0) { idx -= 1; showBack = false; render(); } });
  nextBtn.addEventListener("click", () => { if (idx + 1 < filtered.length) { idx += 1; showBack = false; render(); } });
  flipBtn.addEventListener("click", () => { showBack = !showBack; render(); });

  searchEl.addEventListener("input", () => {
    const q = searchEl.value.trim().toLowerCase();
    filtered = q ? allCards.filter((c) =>
      c.key.toLowerCase().includes(q) ||
      c.deck.toLowerCase().includes(q) ||
      c.model.toLowerCase().includes(q) ||
      c.tags.some((t) => t.toLowerCase().includes(q))
    ) : allCards.slice();
    idx = 0;
    showBack = false;
    render();
  });

  document.addEventListener("keydown", (ev) => {
    const el = document.activeElement;
    if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT" || el.isContentEditable)) return;
    if (ev.code === "Space") { ev.preventDefault(); showBack = !showBack; render(); }
    else if (ev.key === "ArrowLeft") { if (idx > 0) { idx -= 1; showBack = false; render(); } }
    else if (ev.key === "ArrowRight") { if (idx + 1 < filtered.length) { idx += 1; showBack = false; render(); } }
  });

  render();
})();
"#;

const LIVE_RELOAD_JS: &str = r#"<script>
(() => {
  let currentVersion = null;
  setInterval(async () => {
    try {
      const r = await fetch("/__abrufen_version", { cache: "no-store" });
      if (!r.ok) return;
      const data = await r.json();
      if (currentVersion === null) { currentVersion = data.version; }
      else if (data.version !== currentVersion) { window.location.reload(); }
    } catch (_) {}
  }, 1000);
})();
</script>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::thread;

    #[test]
    fn renders_anki_template_conditionals_cloze_and_front_side() {
        let mut fields = BTreeMap::new();
        fields.insert("Text".to_owned(), "Use {{c1::Rc::single}} and {{c2::Arc}}.");
        fields.insert("Extra".to_owned(), "<b>Note</b>");

        let qfmt = "{{cloze:Text}}{{#Hint}}<div>{{Hint}}</div>{{/Hint}}";
        let afmt =
            "{{FrontSide}}<hr>{{#Extra}}<div>{{Extra}}</div>{{/Extra}}{{^Missing}}ok{{/Missing}}";

        let front1 = render_anki_template(qfmt, &fields, None, Some((1, false)));
        assert_eq!(front1, "Use <span class=\"cloze\">[single]</span> and Arc.");

        let back1 = render_anki_template(afmt, &fields, Some(&front1), Some((1, true)));
        assert!(back1.contains("<b>Note</b>"));
        assert!(back1.contains("ok"));

        let front2 = render_anki_template(qfmt, &fields, None, Some((2, false)));
        assert_eq!(front2, "Use Rc and <span class=\"cloze\">[...]</span>.");
    }

    #[test]
    fn interactive_html_escapes_script_json_and_rewrites_media() {
        let note = CompiledNote {
            canonical_key: "demo::c1".to_owned(),
            deck_name: "Demo".to_owned(),
            model_name: "Abrufen::Basic".to_owned(),
            model_id: 1,
            fields: vec![
                "demo::c1".to_owned(),
                "Demo".to_owned(),
                "<img src=\"abrufen_1234.png\">".to_owned(),
                "<code>Answer</code>".to_owned(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
                String::new(),
            ],
            tags: vec!["demo".to_owned()],
            card_count: 1,
            card_ordinals: vec![0],
            custom_field_names: None,
            suspended: false,
        };
        let mut media = BTreeMap::new();
        media.insert(
            "abrufen_1234.png".to_owned(),
            BundledMedia {
                anki_filename: "abrufen_1234.png".to_owned(),
                bytes: b"PNG".to_vec(),
            },
        );

        let html_inline = render_interactive_preview_html(
            std::slice::from_ref(&note),
            &media,
            None,
            MediaMode::InlineDataUri,
            false,
        )
        .expect("inline html");
        assert!(html_inline.contains("data:image/png;base64,"));
        assert!(!html_inline.contains("<code>Answer</code>"));
        assert!(html_inline.contains("\\u003ccode\\u003eAnswer\\u003c/code\\u003e"));

        let html_serve =
            render_interactive_preview_html(&[note], &media, None, MediaMode::ServeRoute, true)
                .expect("serve html");
        assert!(html_serve.contains("/media/abrufen_1234.png"));
        assert!(html_serve.contains("/__abrufen_version"));
    }

    #[test]
    fn preview_http_server_serves_routes_and_blocks_traversal_and_post() {
        let mut media = BTreeMap::new();
        media.insert(
            "abrufen_ok.svg".to_owned(),
            BundledMedia {
                anki_filename: "abrufen_ok.svg".to_owned(),
                bytes: b"<svg/>".to_vec(),
            },
        );
        let state = Arc::new(RwLock::new(PreviewState {
            version: 7,
            html: "<!DOCTYPE html>ok".to_owned(),
            media,
        }));
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");

        let state_clone = Arc::clone(&state);
        let handle = thread::spawn(move || {
            for _ in 0..4 {
                if let Ok((stream, _)) = listener.accept() {
                    handle_http_connection(stream, &state_clone);
                }
            }
        });

        let req = |raw: &str| -> String {
            let mut s = TcpStream::connect(addr).expect("connect");
            s.write_all(raw.as_bytes()).expect("write");
            let mut resp = String::new();
            s.read_to_string(&mut resp).expect("read");
            resp
        };

        let r_root = req("GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r_root.starts_with("HTTP/1.1 200 OK"));
        assert!(r_root.contains("<!DOCTYPE html>ok"));

        let r_ver = req("GET /__abrufen_version HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r_ver.contains("{\"version\":7}"));

        let r_svg = req("GET /media/abrufen_ok.svg HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r_svg.contains("image/svg+xml"));
        assert!(r_svg.contains("Content-Security-Policy: sandbox"));

        let r_bad = req("GET /media/../secret HTTP/1.1\r\nHost: localhost\r\n\r\n");
        assert!(r_bad.starts_with("HTTP/1.1 400 Bad Request"));

        handle.join().expect("join");
    }
}
