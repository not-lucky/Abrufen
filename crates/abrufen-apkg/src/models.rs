//! Canonical Anki Note Types, Bento Grid Modular CSS design system, and interactive MCQ JS runtime.

use crate::ids::model_id;

/// Base dark-first Bento Grid Modular (`05-bento-grid`) CSS design system with themeable `--ab-*` tokens.
pub const BENTO_BASE_CSS: &str = r#"
:root, .nightMode {
  --ab-bg: #0a0b10;
  --ab-surface: #141722;
  --ab-surface-2: #191d2b;
  --ab-code-bg: #0b0d14;
  --ab-border: #23283a;
  --ab-border-strong: #363d56;
  --ab-text: #e8ebf4;
  --ab-text-soft: #b8bfd4;
  --ab-muted: #7c849d;
  --ab-accent: #7aa2f7;
  --ab-accent-soft: rgba(122, 162, 247, 0.14);
  --ab-ok: #4ade80;
  --ab-ok-soft: rgba(74, 222, 128, 0.13);
  --ab-err: #f87171;
  --ab-err-soft: rgba(248, 113, 113, 0.13);
  --ab-warn: #fbbf24;
  --ab-warn-soft: rgba(251, 191, 36, 0.14);
  --ab-tok-kw: #c099ff;
  --ab-tok-fn: #7aa2f7;
  --ab-tok-ty: #2ac3de;
  --ab-tok-str: #9ece6a;
  --ab-tok-num: #ff9e64;
  --ab-tok-cm: #5c6582;
  --ab-tok-op: #89ddff;
  --ab-tok-var: #e0af68;
}
@media (prefers-color-scheme: light) {
  body:not(.nightMode) {
    --ab-bg: #f3f5fa;
    --ab-surface: #ffffff;
    --ab-surface-2: #f8f9fc;
    --ab-code-bg: #0f121a;
    --ab-border: #dce1ee;
    --ab-border-strong: #bcc5da;
    --ab-text: #151822;
    --ab-text-soft: #3a4258;
    --ab-muted: #66708a;
  }
}
.card {
  margin: 0;
  padding: 14px;
  background: var(--ab-bg);
  color: var(--ab-text);
  font-family: "Inter", -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  line-height: 1.55;
  text-align: left;
}
.ab-bento {
  max-width: 760px;
  margin: 0 auto;
  background: var(--ab-bg);
  border: 1px solid var(--ab-border);
  border-radius: 16px;
  padding: 12px;
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  gap: 10px;
}
.ab-tile {
  background: var(--ab-surface);
  border: 1px solid var(--ab-border);
  border-radius: 11px;
  padding: 12px 14px;
  min-width: 0;
  overflow-x: auto;
}
.ab-tile-prompt { grid-column: span 8; }
.ab-tile-meta { grid-column: span 4; display: flex; flex-direction: column; justify-content: center; gap: 4px; }
.ab-tile-full { grid-column: span 12; }
.ab-tile-code { grid-column: span 12; background: var(--ab-code-bg); overflow-x: auto; }
.ab-tile-half { grid-column: span 6; }
@media (max-width: 600px) {
  .ab-tile-prompt, .ab-tile-meta, .ab-tile-half { grid-column: span 12; }
}
.ab-lbl {
  font-size: 10px;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  color: var(--ab-muted);
  margin-bottom: 4px;
}
.ab-prompt { font-size: 15.5px; font-weight: 600; color: var(--ab-text); }
.ab-meta-val { font-size: 12.5px; font-weight: 600; color: var(--ab-warn); }
.ab-code, .ab-diff {
  margin: 0;
  font-family: "JetBrains Mono", "Fira Code", ui-monospace, Menlo, Consolas, monospace;
  font-size: 12.5px;
  line-height: 1.6;
  color: #e8ebf4;
  overflow-x: auto;
}
.ab-tok-keyword { color: var(--ab-tok-kw); }
.ab-tok-entity.ab-tok-name.ab-tok-function { color: var(--ab-tok-fn); }
.ab-tok-storage.ab-tok-type, .ab-tok-support.ab-tok-type { color: var(--ab-tok-ty); }
.ab-tok-string { color: var(--ab-tok-str); }
.ab-tok-constant.ab-tok-numeric { color: var(--ab-tok-num); }
.ab-tok-comment { color: var(--ab-tok-cm); font-style: italic; }
.ab-diff-del { display: block; background: var(--ab-err-soft); color: #ffdcd7; }
.ab-diff-add { display: block; background: var(--ab-ok-soft); color: #d2fedb; }
.ab-diff-ctx { display: block; color: var(--ab-muted); }
.ab-mcq-list { display: flex; flex-direction: column; gap: 7px; }
.ab-mcq-opt {
  display: flex; gap: 10px; align-items: flex-start;
  padding: 9px 11px; border: 1px solid var(--ab-border);
  border-radius: 8px; background: var(--ab-surface-2);
  cursor: pointer; user-select: none;
}
.ab-mcq-opt.ab-selected { border-color: var(--ab-accent); background: var(--ab-accent-soft); }
.ab-mcq-opt.ab-opt-hit { border-color: var(--ab-ok); background: var(--ab-ok-soft); }
.ab-mcq-opt.ab-opt-missed { border-color: var(--ab-ok); border-style: dashed; background: rgba(74, 222, 128, 0.06); }
.ab-mcq-opt.ab-opt-wrong { border-color: var(--ab-err); background: var(--ab-err-soft); }
.ab-mcq-opt.ab-opt-neutral { opacity: 0.58; }
.ab-mcq-badge {
  width: 22px; height: 22px; border-radius: 6px; background: var(--ab-surface);
  border: 1px solid var(--ab-border); font-family: monospace; font-size: 11px;
  display: grid; place-items: center; flex-shrink: 0; color: var(--ab-muted);
}
.ab-mcq-why { margin-top: 6px; font-size: 12px; color: var(--ab-text-soft); }
.ab-mcq-banner { font-weight: 700; font-size: 13px; margin-bottom: 8px; color: var(--ab-accent); }
.ab-table { width: 100%; border-collapse: collapse; font-size: 13px; }
.ab-table th, .ab-table td { border: 1px solid var(--ab-border); padding: 7px 10px; }
.ab-table th { background: var(--ab-surface-2); color: var(--ab-accent); }
.ab-details summary {
  cursor: pointer;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  color: var(--ab-muted);
  user-select: none;
}
.ab-details-body { margin-top: 8px; }
.ab-badge {
  display: inline-block;
  padding: 1px 7px;
  border-radius: 999px;
  font-size: 11px;
  font-weight: 600;
  vertical-align: middle;
  background: var(--ab-surface-2);
  border: 1px solid var(--ab-border);
  color: var(--ab-text-soft);
}
.ab-badge-easy { color: var(--ab-ok); border-color: var(--ab-ok); background: var(--ab-ok-soft); }
.ab-badge-medium { color: var(--ab-warn); border-color: var(--ab-warn); background: var(--ab-warn-soft); }
.ab-badge-hard { color: var(--ab-err); border-color: var(--ab-err); background: var(--ab-err-soft); }
.ab-io-item + .ab-io-item { margin-top: 6px; }
.ab-io-expl { font-size: 12px; color: var(--ab-muted); margin-top: 2px; }
.ab-tile a { color: var(--ab-accent); text-decoration: underline; word-break: break-word; }
.ab-mermaid { display: flex; justify-content: center; overflow-x: auto; padding: 6px 0; }
.ab-mermaid img { max-width: 100%; height: auto; }
.ab-code-tabs { margin-top: 8px; margin-bottom: 12px; }
.ab-tab-bar { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 8px; }
.ab-tab-btn { background: var(--ab-surface-alt); color: var(--ab-muted); border: 1px solid var(--ab-border); border-radius: 6px; padding: 4px 10px; font-size: 0.82em; font-weight: 600; cursor: pointer; }
.ab-tab-btn[aria-selected="true"] { background: var(--ab-accent); color: #ffffff; border-color: var(--ab-accent); }
.ab-tab-panel[hidden] { display: none; }
.ab-code-tabs .ab-code { background: var(--ab-code-bg); padding: 10px 12px; border-radius: 8px; }
"#;

/// Event-delegated tab switcher for polyglot `Abrufen::LeetCode` code implementations.
/// Uses a single-slot `window.__abrufenTabsHandler` so Anki's persistent webview never leaks listeners.
pub const LEETCODE_TABS_JS: &str = r#"<script>
(() => {
  if (window.__abrufenTabsHandler) {
    document.removeEventListener("click", window.__abrufenTabsHandler);
  }
  window.__abrufenTabsHandler = (ev) => {
    const btn = ev.target && ev.target.closest ? ev.target.closest(".ab-tab-btn") : null;
    if (!btn) return;
    const root = btn.closest(".ab-code-tabs");
    if (!root) return;
    const idx = btn.dataset.tabIdx;
    root.querySelectorAll(":scope > .ab-tab-bar > .ab-tab-btn").forEach((b) => {
      b.setAttribute("aria-selected", String(b.dataset.tabIdx === idx));
    });
    root.querySelectorAll(":scope > .ab-tab-panel").forEach((p) => {
      p.hidden = p.dataset.tabIdx !== idx;
    });
  };
  document.addEventListener("click", window.__abrufenTabsHandler);
})();
</script>"#;

/// Hardened interactive MCQ Front-side JS runtime (IIFE, single-slot key handler, `WebView` fallback, `MathJax` re-typeset).
pub const MCQ_FRONT_JS: &str = r#"
<script>
(() => {
  const dataEl = document.getElementById("ab-mcq-data");
  const root = document.getElementById("ab-mcq-root");
  if (!dataEl || !root) return;
  const key = root.dataset.key || "";
  const selection = root.dataset.selection || "single";
  const shuffle = root.dataset.shuffle !== "false";
  const opts = JSON.parse(dataEl.textContent || "[]");
  const stateKey = "abrufen:mcq:" + key;
  const order = opts.map((_, i) => i);
  if (shuffle) {
    for (let i = order.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [order[i], order[j]] = [order[j], order[i]];
    }
  }
  const state = { order, selected: [] };
  const save = () => {
    try { sessionStorage.setItem(stateKey, JSON.stringify(state)); } catch (_) {}
    window.__abrufenMcqState = window.__abrufenMcqState || {};
    window.__abrufenMcqState[stateKey] = state;
  };
  save();
  const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
  const render = () => {
    root.innerHTML = "";
    const list = document.createElement("div");
    list.className = "ab-mcq-list";
    order.forEach((origIdx, pos) => {
      const item = opts[origIdx];
      const btn = document.createElement("div");
      const active = state.selected.includes(origIdx);
      btn.className = "ab-mcq-opt" + (active ? " ab-selected" : "");
      btn.setAttribute("role", selection === "multiple" ? "checkbox" : "radio");
      btn.setAttribute("aria-checked", String(active));
      btn.innerHTML = `<span class="ab-mcq-badge">${letters[pos] || pos + 1}</span><div>${item.html}</div>`;
      btn.addEventListener("click", () => {
        if (selection === "single") {
          state.selected = [origIdx];
        } else {
          const idx = state.selected.indexOf(origIdx);
          if (idx >= 0) state.selected.splice(idx, 1);
          else state.selected.push(origIdx);
        }
        save();
        render();
      });
      list.appendChild(btn);
    });
    root.appendChild(list);
    if (window.MathJax && typeof window.MathJax.typesetPromise === "function") {
      window.MathJax.typesetPromise([root]).catch(() => {});
    }
  };
  render();
  if (window.__abrufenKeyHandler) {
    document.removeEventListener("keydown", window.__abrufenKeyHandler);
  }
  window.__abrufenKeyHandler = (ev) => {
    if (ev.ctrlKey || ev.metaKey || ev.altKey) return;
    if (ev.target && ["INPUT", "TEXTAREA"].includes(ev.target.tagName)) return;
    const n = Number.parseInt(ev.key, 10);
    if (n >= 1 && n <= order.length) {
      const origIdx = order[n - 1];
      if (selection === "single") state.selected = [origIdx];
      else {
        const idx = state.selected.indexOf(origIdx);
        if (idx >= 0) state.selected.splice(idx, 1);
        else state.selected.push(origIdx);
      }
      save();
      render();
    }
  };
  document.addEventListener("keydown", window.__abrufenKeyHandler);
})();
</script>
"#;

/// Hardened interactive MCQ Back-side JS runtime (unbinds Front key handler so Anki `1`–`4` ease keys work cleanly).
pub const MCQ_BACK_JS: &str = r#"
<script>
(() => {
  if (window.__abrufenKeyHandler) {
    document.removeEventListener("keydown", window.__abrufenKeyHandler);
    window.__abrufenKeyHandler = null;
  }
  const dataEl = document.getElementById("ab-mcq-data");
  const root = document.getElementById("ab-mcq-root");
  if (!dataEl || !root) return;
  const key = root.dataset.key || "";
  const opts = JSON.parse(dataEl.textContent || "[]");
  const stateKey = "abrufen:mcq:" + key;
  let state = null;
  try { state = JSON.parse(sessionStorage.getItem(stateKey) || "null"); } catch (_) {}
  if (!state && window.__abrufenMcqState) state = window.__abrufenMcqState[stateKey] || null;
  const order = (state && Array.isArray(state.order) && state.order.length === opts.length)
    ? state.order : opts.map((_, i) => i);
  const selected = (state && Array.isArray(state.selected)) ? state.selected : [];
  const totalCorrect = opts.filter((o) => o.correct).length;
  const hits = opts.filter((o, i) => o.correct && selected.includes(i)).length;
  const wrongs = opts.filter((o, i) => !o.correct && selected.includes(i)).length;
  const banner = document.createElement("div");
  banner.className = "ab-mcq-banner";
  if (hits === totalCorrect && wrongs === 0) banner.textContent = "Correct!";
  else if (hits > 0) banner.textContent = `Partially correct (${hits}/${totalCorrect})`;
  else banner.textContent = "Incorrect";
  root.innerHTML = "";
  root.appendChild(banner);
  const letters = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
  const list = document.createElement("div");
  list.className = "ab-mcq-list";
  order.forEach((origIdx, pos) => {
    const item = opts[origIdx];
    const picked = selected.includes(origIdx);
    let cls = "ab-opt-neutral";
    let tag = "";
    if (item.correct && picked) { cls = "ab-opt-hit"; tag = "✓ Your answer — Correct"; }
    else if (item.correct && !picked) { cls = "ab-opt-missed"; tag = "✓ Correct answer"; }
    else if (!item.correct && picked) { cls = "ab-opt-wrong"; tag = "✗ Your answer — Incorrect"; }
    const row = document.createElement("div");
    row.className = "ab-mcq-opt " + cls;
    const whyHtml = item.why ? `<div class="ab-mcq-why">${item.why}</div>` : "";
    const tagHtml = tag ? `<div class="ab-lbl">${tag}</div>` : "";
    row.innerHTML = `<span class="ab-mcq-badge">${letters[pos] || pos + 1}</span><div>${tagHtml}${item.html}${whyHtml}</div>`;
    list.appendChild(row);
  });
  root.appendChild(list);
  if (window.MathJax && typeof window.MathJax.typesetPromise === "function") {
    window.MathJax.typesetPromise([root]).catch(() => {});
  }
})();
</script>
"#;

/// Composes the base Bento Grid Modular stylesheet with optional appended custom theme CSS.
#[must_use]
pub fn compose_stylesheet(custom_css: Option<&str>) -> String {
    let mut full_css = BENTO_BASE_CSS.to_owned();
    if let Some(extra_css) = custom_css
        && !extra_css.trim().is_empty()
    {
        full_css.push('\n');
        full_css.push_str(extra_css);
    }
    full_css
}

/// Canonical Anki Note Type definition.
#[derive(Debug, Clone)]
pub struct AnkiModelSpec {
    /// Canonical model name (e.g. `Abrufen::MCQ`).
    pub name: &'static str,
    /// Deterministic 63-bit Anki Model ID.
    pub id: i64,
    /// Anki model type (`0` = standard, `1` = cloze).
    pub model_type: u8,
    /// Ordered field names (Field 0 is always `AbrufenKey`).
    pub fields: &'static [&'static str],
    /// Card templates `(name, qfmt, afmt)`.
    pub templates: Vec<(&'static str, String, String)>,
}

/// Collapsible Front-side Hint tile rendered only when `{{Hint}}` is non-empty.
const HINT_DETAILS_TILE: &str = "{{#Hint}}<div class=\"ab-tile ab-tile-full\"><details class=\"ab-details\"><summary>Hint</summary><div class=\"ab-details-body\">{{Hint}}</div></details></div>{{/Hint}}";

/// Back-side Extra and Sources tiles rendered conditionally when populated.
const EXTRA_SOURCES_TILES: &str = "{{#Extra}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Extra</div>{{Extra}}</div>{{/Extra}}{{#Sources}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Sources</div>{{Sources}}</div>{{/Sources}}";

/// Collapsible `LeetCode` problem statement and constraints tile rendered when non-empty.
const PROBLEM_STATEMENT_TILE: &str = "{{#ProblemStatement}}<div class=\"ab-tile ab-tile-full\"><details class=\"ab-details\"><summary>Problem Statement &amp; Constraints</summary><div class=\"ab-details-body\">{{ProblemStatement}}</div></details></div>{{/ProblemStatement}}";

/// Returns all 9 canonical Abrufen Anki Note Type specifications using the Bento Grid Modular UI.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "defines all 9 canonical Anki Note Types"
)]
pub fn canonical_models() -> Vec<AnkiModelSpec> {
    vec![
        AnkiModelSpec {
            name: "Abrufen::Basic",
            id: model_id("Abrufen::Basic"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Front",
                "Back",
                "Media",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![(
                "Card 1",
                bento_front(
                    "{{TopicHeader}}",
                    "{{Front}}",
                    "{{#Media}}<div class=\"ab-tile ab-tile-full\">{{Media}}</div>{{/Media}}{{#Hint}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Hint</div>{{Hint}}</div>{{/Hint}}",
                ),
                bento_back(
                    "{{TopicHeader}}",
                    "{{Front}}",
                    "<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Answer</div>{{Back}}</div>{{#Extra}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Extra</div>{{Extra}}</div>{{/Extra}}{{#Sources}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Sources</div>{{Sources}}</div>{{/Sources}}",
                ),
            )],
        },
        AnkiModelSpec {
            name: "Abrufen::BasicReversed",
            id: model_id("Abrufen::BasicReversed"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Front",
                "Back",
                "Media",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![
                (
                    "Forward",
                    bento_front("{{TopicHeader}}", "{{Front}}", HINT_DETAILS_TILE),
                    bento_back(
                        "{{TopicHeader}}",
                        "{{Front}}",
                        &format!(
                            "<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Answer</div>{{{{Back}}}}</div>{EXTRA_SOURCES_TILES}"
                        ),
                    ),
                ),
                (
                    "Reverse",
                    bento_front("{{TopicHeader}}", "{{Back}}", HINT_DETAILS_TILE),
                    bento_back(
                        "{{TopicHeader}}",
                        "{{Back}}",
                        &format!(
                            "<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Answer</div>{{{{Front}}}}</div>{EXTRA_SOURCES_TILES}"
                        ),
                    ),
                ),
            ],
        },
        AnkiModelSpec {
            name: "Abrufen::Cloze",
            id: model_id("Abrufen::Cloze"),
            model_type: 1,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Text",
                "Media",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![(
                "Cloze",
                bento_front("{{TopicHeader}}", "{{cloze:Text}}", ""),
                bento_back(
                    "{{TopicHeader}}",
                    "{{cloze:Text}}",
                    "{{#Extra}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Extra</div>{{Extra}}</div>{{/Extra}}",
                ),
            )],
        },
        AnkiModelSpec {
            name: "Abrufen::MCQ",
            id: model_id("Abrufen::MCQ"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Prompt",
                "Code",
                "Media",
                "OptionsJson",
                "OptionsFallback",
                "Selection",
                "Shuffle",
                "Explanation",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![(
                "MCQ",
                format!(
                    "{}{MCQ_FRONT_JS}",
                    bento_front(
                        "{{TopicHeader}}",
                        "{{Prompt}}",
                        &format!(
                            "{{{{#Code}}}}<div class=\"ab-tile ab-tile-code\">{{{{Code}}}}</div>{{{{/Code}}}}<div class=\"ab-tile ab-tile-full\"><script type=\"application/json\" id=\"ab-mcq-data\">{{{{OptionsJson}}}}</script><div id=\"ab-mcq-root\" data-key=\"{{{{AbrufenKey}}}}\" data-selection=\"{{{{Selection}}}}\" data-shuffle=\"{{{{Shuffle}}}}\">{{{{OptionsFallback}}}}</div></div>{HINT_DETAILS_TILE}"
                        ),
                    )
                ),
                format!(
                    "{}{MCQ_BACK_JS}",
                    bento_back(
                        "{{TopicHeader}}",
                        "{{Prompt}}",
                        &format!(
                            "{{{{#Code}}}}<div class=\"ab-tile ab-tile-code\">{{{{Code}}}}</div>{{{{/Code}}}}<div class=\"ab-tile ab-tile-full\"><script type=\"application/json\" id=\"ab-mcq-data\">{{{{OptionsJson}}}}</script><div id=\"ab-mcq-root\" data-key=\"{{{{AbrufenKey}}}}\" data-selection=\"{{{{Selection}}}}\" data-shuffle=\"{{{{Shuffle}}}}\">{{{{OptionsFallback}}}}</div></div>{{{{#Explanation}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Explanation</div>{{{{Explanation}}}}</div>{{{{/Explanation}}}}{EXTRA_SOURCES_TILES}"
                        ),
                    )
                ),
            )],
        },
        AnkiModelSpec {
            name: "Abrufen::LeetCode",
            id: model_id("Abrufen::LeetCode"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "FacetLabel",
                "ProblemHeader",
                "FacetPrompt",
                "IOExamples",
                "Intuition",
                "Patterns",
                "ApproachesHtml",
                "EdgeCases",
                "Pitfalls",
                "FollowUps",
                "Hint",
                "Extra",
                "Sources",
                "Related",
                "ProblemStatement",
            ],
            templates: vec![(
                "LeetCode",
                bento_front(
                    "{{TopicHeader}} · {{FacetLabel}}",
                    "{{ProblemHeader}}{{FacetPrompt}}",
                    &format!(
                        "{PROBLEM_STATEMENT_TILE}{{{{#IOExamples}}}}<div class=\"ab-tile ab-tile-full\">{{{{IOExamples}}}}</div>{{{{/IOExamples}}}}{HINT_DETAILS_TILE}"
                    ),
                ),
                bento_back(
                    "{{TopicHeader}} · {{FacetLabel}}",
                    "{{ProblemHeader}}{{FacetPrompt}}",
                    &format!(
                        "{PROBLEM_STATEMENT_TILE}{{{{#Patterns}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Patterns</div>{{{{Patterns}}}}</div>{{{{/Patterns}}}}{{{{#Intuition}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Intuition</div>{{{{Intuition}}}}</div>{{{{/Intuition}}}}{{{{#ApproachesHtml}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Approaches</div>{{{{ApproachesHtml}}}}</div>{{{{/ApproachesHtml}}}}{{{{#EdgeCases}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Edge Cases</div>{{{{EdgeCases}}}}</div>{{{{/EdgeCases}}}}{{{{#Pitfalls}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Pitfalls</div>{{{{Pitfalls}}}}</div>{{{{/Pitfalls}}}}{{{{#FollowUps}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Follow-Ups</div>{{{{FollowUps}}}}</div>{{{{/FollowUps}}}}{EXTRA_SOURCES_TILES}{LEETCODE_TABS_JS}"
                    ),
                ),
            )],
        },
        AnkiModelSpec {
            name: "Abrufen::CodeOutput",
            id: model_id("Abrufen::CodeOutput"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Prompt",
                "Code",
                "Media",
                "Output",
                "Explanation",
                "Gotcha",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![(
                "CodeOutput",
                bento_front(
                    "{{TopicHeader}}",
                    "{{Prompt}}",
                    &format!(
                        "<div class=\"ab-tile ab-tile-code\">{{{{Code}}}}</div>{HINT_DETAILS_TILE}"
                    ),
                ),
                bento_back(
                    "{{TopicHeader}}",
                    "{{Prompt}}",
                    &format!(
                        "<div class=\"ab-tile ab-tile-code\">{{{{Code}}}}</div><div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Output</div>{{{{Output}}}}</div><div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Explanation</div>{{{{Explanation}}}}{{{{#Gotcha}}}}<div class=\"ab-lbl\" style=\"margin-top:8px;\">Gotcha</div>{{{{Gotcha}}}}{{{{/Gotcha}}}}</div>{EXTRA_SOURCES_TILES}"
                    ),
                ),
            )],
        },
        AnkiModelSpec {
            name: "Abrufen::BugHunt",
            id: model_id("Abrufen::BugHunt"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Prompt",
                "BadCode",
                "GoodCode",
                "DiffHtml",
                "Bug",
                "Explanation",
                "Media",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![(
                "BugHunt",
                bento_front(
                    "{{TopicHeader}}",
                    "{{Prompt}}",
                    &format!(
                        "<div class=\"ab-tile ab-tile-code\"><div class=\"ab-lbl\">Buggy Code</div>{{{{BadCode}}}}</div>{HINT_DETAILS_TILE}"
                    ),
                ),
                bento_back(
                    "{{TopicHeader}}",
                    "{{Prompt}}",
                    &format!(
                        "<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Bug</div>{{{{Bug}}}}</div><div class=\"ab-tile ab-tile-code\"><div class=\"ab-lbl\">Diff</div>{{{{DiffHtml}}}}</div><div class=\"ab-tile ab-tile-code\"><div class=\"ab-lbl\">Fixed Code</div>{{{{GoodCode}}}}</div>{{{{#Explanation}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Explanation</div>{{{{Explanation}}}}</div>{{{{/Explanation}}}}{EXTRA_SOURCES_TILES}"
                    ),
                ),
            )],
        },
        AnkiModelSpec {
            name: "Abrufen::API",
            id: model_id("Abrufen::API"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Symbol",
                "Signature",
                "Summary",
                "WhenToUse",
                "CodeExamples",
                "Alternatives",
                "Bidirectional",
                "Media",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![
                (
                    "Symbol -> Usage",
                    bento_front(
                        "{{TopicHeader}}",
                        "<code>{{Symbol}}</code>",
                        "{{#Signature}}<div class=\"ab-tile ab-tile-code\">{{Signature}}</div>{{/Signature}}",
                    ),
                    bento_back(
                        "{{TopicHeader}}",
                        "<code>{{Symbol}}</code>",
                        "<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Summary</div>{{Summary}}</div>{{#WhenToUse}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">When To Use</div>{{WhenToUse}}</div>{{/WhenToUse}}{{#CodeExamples}}<div class=\"ab-tile ab-tile-code\">{{CodeExamples}}</div>{{/CodeExamples}}{{#Alternatives}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Alternatives</div>{{Alternatives}}</div>{{/Alternatives}}",
                    ),
                ),
                (
                    "Usage -> Symbol",
                    "{{#Bidirectional}}".to_owned()
                        + &bento_front("{{TopicHeader}}", "{{Summary}}", "")
                        + "{{/Bidirectional}}",
                    bento_back(
                        "{{TopicHeader}}",
                        "{{Summary}}",
                        "<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Symbol</div><code>{{Symbol}}</code></div>",
                    ),
                ),
            ],
        },
        AnkiModelSpec {
            name: "Abrufen::Comparison",
            id: model_id("Abrufen::Comparison"),
            model_type: 0,
            fields: &[
                "AbrufenKey",
                "TopicHeader",
                "Prompt",
                "TableHtml",
                "Explanation",
                "Media",
                "Hint",
                "Extra",
                "Sources",
                "Related",
            ],
            templates: vec![(
                "Comparison",
                bento_front("{{TopicHeader}}", "{{Prompt}}", HINT_DETAILS_TILE),
                bento_back(
                    "{{TopicHeader}}",
                    "{{Prompt}}",
                    &format!(
                        "<div class=\"ab-tile ab-tile-full\">{{{{TableHtml}}}}</div>{{{{#Explanation}}}}<div class=\"ab-tile ab-tile-full\"><div class=\"ab-lbl\">Explanation</div>{{{{Explanation}}}}</div>{{{{/Explanation}}}}{EXTRA_SOURCES_TILES}"
                    ),
                ),
            )],
        },
    ]
}

fn bento_front(header: &str, prompt: &str, body_tiles: &str) -> String {
    format!(
        "<div class=\"ab-bento\"><div class=\"ab-tile ab-tile-prompt\"><div class=\"ab-lbl\">{header}</div><div class=\"ab-prompt\">{prompt}</div></div><div class=\"ab-tile ab-tile-meta\"><div class=\"ab-lbl\">Abrufen</div><div class=\"ab-meta-val\">Bento Grid</div></div>{body_tiles}</div>"
    )
}

fn bento_back(header: &str, prompt: &str, body_tiles: &str) -> String {
    bento_front(header, prompt, body_tiles)
}
