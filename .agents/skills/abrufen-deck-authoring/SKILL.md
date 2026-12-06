---
name: abrufen-deck-authoring
description: Comprehensive authoring, QA, and verification guide for Abrufen YAML 1.2 Anki decks (Schema v1), covering $schema paths, _deck.yaml inheritance, all 10 card types, YAML/MathJax/Markdown/Anki rendering traps, full lint rules (E001-E015, W001-W013), quality & sizing rubrics, course/LeetCode/systems blueprints, and runtime verification workflows.
---

# Abrufen Deck Authoring (Schema v1)

Authoritative guide for designing, writing, auditing, and verifying Abrufen YAML 1.2 Anki decks under `decks/` against `schemas/abrufen.schema.json` (Draft 2020-12) and `crates/abrufen-lint` (`E001`–`E015`, `W001`–`W013`).

### Bundled References (Read When Needed)
- [`references/card-templates.md`](references/card-templates.md) — Copy-pasteable, schema-valid YAML templates and Good vs. Bad contrasts for all 10 card types.
- [`references/course-and-subject-blueprints.md`](references/course-and-subject-blueprints.md) — Detailed blueprints for multi-part course decks (e.g., Full Stack Open), LeetCode problem/overview decks, and language/systems decks.
- [`references/verification-and-qa.md`](references/verification-and-qa.md) — End-to-end QA checklist, Nix DevShell commands, Python & Node.js runtime verification scripts, and `E001`–`W013` remediation playbook.

---

## 1. `$schema` Relative Paths & File Headers

Always place the `yaml-language-server` schema directive on **line 1** with the exact relative path to `schemas/abrufen.schema.json`, followed by a concise 2–3 line file header comment explaining the file's scope and role:

| File location | Line 1 directive |
| --- | --- |
| `decks/_deck.yaml` | `# yaml-language-server: $schema=../schemas/abrufen.schema.json` |
| `decks/<subject>/_deck.yaml` | `# yaml-language-server: $schema=../../schemas/abrufen.schema.json` |
| `decks/<subject>/<NN-section>/_deck.yaml` | `# yaml-language-server: $schema=../../../schemas/abrufen.schema.json` |
| `decks/<subject>/<NN-section>/<NN-topic>.yaml` | `# yaml-language-server: $schema=../../../schemas/abrufen.schema.json` |

Top-level key order in topic files: `schema_version` → `defaults` → `topic` → `cards`.

---

## 2. `_deck.yaml` Inheritance & Resolution

- `_deck.yaml` files declare `schema_version: 1` and `kind: directory`, and **forbid** `topic` and `cards`.
- Topic files default to `kind: topic` (omit `kind`), **require** `topic` and `cards`, and **forbid** `directory`.
- **Upward walk:** Discovery walks upward from a topic file until a root boundary: `directory.root: true`, `abrufen.toml`, `.git`, or an explicit directory input root. `--standalone` disables upward inheritance and skips `W004` cross-file link checks.
- **Anki deck path:** Non-root ancestors each contribute `directory.name` (or Title-Cased folder name if omitted), joined with `::`, ending with `topic.name` (e.g., `Full Stack Open::02. Communicating with server::2a. Rendering a collection, modules` or `LeetCode::01. Arrays & Hashing::03. Two Sum`). `decks/_deck.yaml` sets `root: true` with no `name` so `"Decks"` is omitted. Omit `topic.deck_override` unless intentionally breaking out of the directory hierarchy.
- **Merge precedence (child overrides parent):**
  - `defaults`: `type`, `model`, `content_format` (`markdown` | `html` | `plain`), `code_language`, `difficulty`, `status` (`active` | `draft` | `suspended`), `generate`, `mcq_shuffle` (`true`), `tags`.
  - `build`: `anki_options_preset`, `mathjax` (`true`), `mermaid_render` (`svg` | `png` | `none`), `highlight_theme` (`github-dark`), `custom_css_file` (resolved relative to the declaring YAML file), `auto_tags` (`from_stack`, `from_patterns`, `from_difficulty`, `from_type`).
  - `stack`: per-field merge (`language`, `framework`, `library`, `runtime`, `version`).
  - `tags`: deduplicated union of ancestor `directory.tags` + `defaults.tags` + `topic.tags` + `card.tags` + `auto_tags` (`stack::*`, `pattern::*`, `difficulty::*`, optional `type::*`).
  - `sources`: deduplicated union of `topic.sources` + `card.sources`.

---

## 3. Identifier & GUID Stability Discipline

Abrufen derives deterministic Anki note GUIDs from `<topic.id>::<card.id>`. Changing either ID after syncing orphans Anki review history.

- **`topic.id`** (`LogicalId`, `^[a-z0-9][a-z0-9._-]*$`, globally unique → `E003`):
  - Course decks: `<course>.<NN>.<subpart-slug>` (e.g., `fso.02.getting-data-from-server`, `fso.03.saving-data-to-mongo-db`).
  - LeetCode problems: `lc.<NNNN>` (e.g., `lc.0001`); section overviews: `lc.<section-slug>.overview`.
  - General subjects: `<domain>.<subtopic>` (e.g., `sys.caching`, `rust.ownership`, `py.closures`).
- **`card.id`** (`LocalCardId`, `^[a-zA-Z0-9_.-]+$`, unique per topic file → `E004`, **mandatory** → `W006`):
  - Use stable, semantic kebab-case prefixes: `core`, `api-<slug>`, `bug-<slug>`, `trace-<slug>`, `<slug>-cloze`, `<slug>-mcq`, `<x>-vs-<y>` / `<slug>-comparison`, `approach-<slug>-intuition`, `invariant-<slug>`, `edge-<slug>`, `followup-<slug>`.
- **Never rename or renumber existing `topic.id` or `card.id` values** when expanding, reordering, or editing an existing deck. To retire a card without losing Anki history, set `status: suspended` instead of reusing its `id` for a different question.
- **`related`** (`RelatedRef`): `<topic.id>` or `<topic.id>::<card.id>`. Every target must exist in the deck tree or triggers `W004`.
- **`tags`** (`Tag`, `^[a-zA-Z0-9_:.-]+$`): no whitespace; use `::` for hierarchy (e.g., `subpart::2c`, `topic::hooks`, `topic::university-credits`).

---

## 4. All 10 Card Types & Selection Rules

All cards support common fields: `id` (always set), `type` (or inherited `defaults.type`), `status` (`active` | `draft` | `suspended`), `difficulty` (`easy` | `medium` | `hard`), `content_format`, `stack` (avoid mixing `>= 2` distinct card-level stack overrides in one topic → `W003`), `tags`, `sources`, `media`, `related`, `hint`, `extra`.

Mixing fields from another card type triggers `E015`. See [`references/card-templates.md`](references/card-templates.md) for full YAML examples.

| Type | Required Fields | Optional / Key Fields | Primary Cognitive Skill & Use |
| --- | --- | --- | --- |
| `basic` | `front`, `back` | common fields | Conceptual recall, "why/when" explanations, architecture rationale, follow-ups |
| `basic-reversed` | `front`, `back` | common fields | Bidirectional cue ↔ concept; keep `back` atomic (move explanations to `extra:` so the reverse card never leaks the answer) |
| `cloze` | `text` (`{{c1::...}}`) | common fields | Exact syntax, invariants, formulas, CLI commands, API call order (1–3 deletions ideal; `>5` → `W012`, gaps → `W009`) |
| `mcq` | `prompt`, `options` (`>=2`, `>=1` `correct: true`) | `code`, `selection` (`single`\|`multiple`), `shuffle` (`true`), `explanation` | Trap resistance & discrimination; include `why:` on **100% of options**; never use positional wording when `shuffle: true` (`W001`) |
| `code-output` | `code` (`CodeSnippet`), `output`, `explanation` | `prompt`, `gotcha` | Mental execution, async/event-loop order, state/closure/scoping/mutation traces |
| `bug-hunt` | `bad_code` (`CodeSnippet`), `good_code` (`CodeSnippet`), `bug` | `prompt`, `explanation` | Real semantic/runtime/config bugs (never syntax typos); prompt **must** match exact symbols/rules in `bad_code`/`good_code` |
| `comparison` | `items` (`>=2`), `criteria` (`>=1` `{aspect, values}`) | `prompt`, `explanation` | Side-by-side trade-off matrices (`values.len() == items.len()` → `E009`); every row must differentiate items (no dead rows) |
| `api` | `symbol`, `summary` | `signature`, `when_to_use` (str\|list), `code_examples`, `alternatives`, `bidirectional` | Idiomatic stdlib/framework/CLI primitives; populate `signature`, `when_to_use` list, `code_examples`, `alternatives`, `bidirectional: true` |
| `leetcode` | `intuition`, `approaches` (non-empty) | `problem` (inherits `topic.problem` → `W005`), `patterns`, `generate`, `edge_cases`, `pitfalls`, `follow_ups` | Canonical 4-facet (`intuition`, `complexity`, `edge-cases`, `code`) problem card |
| `custom` | `fields` (non-empty map), `model` (or `defaults.model` → `E014`) | common fields | Specialized Anki note types outside built-in models |

### `CodeSnippet` Contract (used by `leetcode`, `code-output`, `bug-hunt`, `mcq`, `api`)
- Must provide **either** `code` (inline string) **or** `file` (workspace-relative path), never both.
- With `file`: may specify **either** `region` (`#region <name>` / `#endregion` → `E005`) **or** `lines` (`"42"` or `"10-28"` → `E006`), never both.
- Always set an explicit `syntect`-recognized `lang` token (e.g., `javascript`, `python`, `rust`, `css`, `html`, `json`, `bash`, `toml`, `http` — unrecognized tokens trigger `W013`). Match repo conventions (e.g., use `javascript` for JS/JSX snippets in Full Stack Open).

---

## 5. Quality Rubric, Sizing & Difficulty Calibration

### Four Non-Negotiable Quality Gates
1. **Atomicity:** One discrete concept, invariant, failure mode, or decision boundary per card. Split laundry-list `basic` backs and 5+ deletion clozes into focused cards.
2. **Active Recall over Recognition:** Ask *why*, *when*, *what breaks*, or *what prints* — never yes/no trivia or pure spec-year/version trivia (unless version semantics matter directly, e.g., ESLint 9 flat config or Express 5).
3. **Self-Contained Context:** Every card is reviewed in isolation months later. State the language, framework, runtime, and constraints inside the prompt—never write *"In the previous card..."* or *"In Exercise 2.7..."* without naming what it does.
4. **Verifiable Grounding:** Standalone code snippets must run cleanly in their target runtime (`node`, `python3`, etc.), and `bug-hunt` `bad_code` must genuinely reproduce the stated bug while `good_code` fixes it.

### Card Count & Sizing Philosophy
- `abrufen.toml` sets `max_cards_per_topic = 100` (`W002` under `--strict`).
- **Size naturally to content density—never artificially pin every file to a rigid number.**
  - Light/introductory subparts: **25–40 cards**
  - Standard course subparts / deep dives: **55–75 cards**
  - Dense subparts with many exercises & pitfalls: **65–85 cards** (staying safely under 100)
  - LeetCode problems: **22–35 cards**; section overviews: **12–20 cards**
- **User-deletability bias:** When in doubt on a useful pitfall, edge case, or exercise nuance, **include slightly more cards rather than fewer**—learners can easily delete or suspend extra cards, but cannot recall missing ones. Tag optional logistics/meta cards (e.g., `topic::university-credits`) so learners can bulk-filter them.

### Card-Type Variety & Difficulty Calibration
- Never default to 50%+ `basic` cards on technical topics. Every technical subpart should include healthy counts of `bug-hunt`, `code-output`, `cloze`, `mcq`, `comparison`, `api`, and `basic-reversed`.
- **Calibrate `difficulty` across `easy`, `medium`, and `hard`:** Avoid marking an entire technical deck `easy` or omitting `hard`. Reserve `hard` for multi-step async/closure/event-loop traces, subtle middleware/precedence ordering bugs, security/CORS/validation traps, and non-obvious configuration gotchas.
- Group cards into logical sections using 2-space-indented 75-hyphen comment dividers:
  ```yaml
    # ---------------------------------------------------------------------------
    # <Section Title> (<N> cards)
    # ---------------------------------------------------------------------------
  ```

---

## 6. YAML 1.2, MathJax, Markdown & Anki Rendering Traps

| Hazard | Wrong (Breaks or Corrupts) | Right |
| --- | --- | --- |
| **MathJax backslashes** | `"$O(n \log n)$"` (`\l`, `\t` parsed as YAML escapes) | `'$O(n \log n)$'` or literal block `|` |
| **Boolean/null lookalikes** | `Yes`, `No`, `true`, `false`, `null`, `~` unquoted | `"Yes"`, `"No"`, `"true"`, `"false"` |
| **Literal quotes inside single quotes** | `'"Yes"'`, `'"No (only in dev)"'` (renders visible `"`!) | `"Yes"`, `"No (only in dev)"` |
| **Escaping inside `|` blocks** | `setNewNote('''')` or `` \`http://.../\${id}\` `` (literal `''''` and `\`!) | `setNewNote('')` and `` `http://.../${id}` `` |
| **Cloze next to braces (`{{{` or `}}}`)** | `{{{c2::'all'}}}`, `{{c1::component={Link}}}`, `{{c1::{ target }}}` (breaks Anki parser) | `{ {{c2::'all'}} }`, `component={ {{c1::Link}} }`, `{{c1::{ target }::hint}}` |
| **Empty cloze deletion** | `'{{c2::}}'` (empty body fails Anki cloze generation and leaks quotes) | `{{c2::''}}` (keep quotes/delimiters inside the cloze so the body is non-empty) |
| **Nested backticks in Markdown** | `` `Bearer ${token}` ``, `` `styled.button`...`` ``, `` `'expected `username`...'` `` | `` `` `Bearer ${token}` `` `` (double backticks with matching outer spaces when inner text starts/ends with `` ` ``) |
| **Leading YAML indicators** | `` `const` ``, `#1`, `*ptr`, `[0]`, `{a}`, `- x` unquoted | `` '`const`' ``, `'#1'`, `"[0]"` |
| **Colon-space (`: `) in plain scalar** | Unquoted `prompt:`, `why:`, `values:`, `when_to_use:` with `{ k: v }`, `display: none`, or `TypeError: ...` | Default to literal block `|` for prose fields and double-quote any single-line scalar containing `: ` |
| **Single quote inside `'...'`** | `'don't mutate'` | `'don''t mutate'` (only inside `'...'`, NEVER inside `|`) |

---

## 7. Complete Lint Rules Reference (`E001`–`E015`, `W001`–`W013`)

`abrufen.toml` enables `strict = true` and `max_cards_per_topic = 100`. Under `--strict`, `W001` is promoted to **error** and `W002`/`W003` are active. Under `--deny-warnings`, any warning exits `2`.

| Code | Rule name | Severity | Meaning |
| --- | --- | --- | --- |
| `E001` | YAML parse error | error | Invalid YAML 1.2 syntax or deserialization failure |
| `E002` | Schema violation | error | Fails `schemas/abrufen.schema.json` (Draft 2020-12) |
| `E003` | `duplicate-topic-id` | error | Same `topic.id` declared in multiple files |
| `E004` | `duplicate-card-id` | error | Duplicate local `card.id` within a topic file |
| `E005` | `missing-code-region` | error | `#region <name>` / `#endregion` missing, duplicated, or unclosed |
| `E006` | `invalid-code-source` | error | Snippet `file` missing, non-UTF-8, out-of-bounds `lines`, or escapes workspace |
| `E007` | `missing-media-asset` | error | `card.media`, local Markdown image, or `custom_css_file` missing or escapes workspace |
| `E008` | `missing-card-type` | error | Card omits `type` and inherits no `defaults.type` |
| `E009` | `comparison-arity-mismatch` | error | `criteria[].values.len() != items.len()` |
| `E010` | `mcq-single-multiple-correct` | error | `selection: single` MCQ has `> 1` correct options |
| `E011` | `mcq-no-correct-option` | error | MCQ has `0` options with `correct: true` |
| `E012` | `mcq-too-few-options` | error | MCQ has `< 2` options |
| `E013` | `mcq-duplicate-option` | error | Duplicate whitespace-normalized MCQ option text |
| `E014` | `missing-custom-model` | error | `custom` card has neither `card.model` nor `defaults.model` |
| `E015` | `invalid-card-fields` | error | Missing required type field or incompatible foreign field present |
| `W001` | `mcq-positional-shuffle` | warn (`error` in `--strict`) | Shuffled MCQ option references position (`above`, `Option A`, etc.) |
| `W002` | `cohesion-card-limit` | warn (`--strict`) | Topic card count exceeds `max_cards_per_topic` (`100` in `abrufen.toml`) |
| `W003` | `cohesion-mixed-stacks` | warn (`--strict`) | Topic mixes `>= 2` distinct card-level `stack` overrides |
| `W004` | `unresolved-related-id` | warn | `related` references unknown `topic.id` or `topic.id::card.id` (skipped with `--standalone`) |
| `W005` | `leetcode-missing-problem` | warn | `leetcode` card has neither `card.problem` nor `topic.problem` |
| `W006` | `missing-card-id` | warn | Card omits explicit `id` (makes Anki GUID reorder-sensitive) |
| `W007` | `empty-topic-cards` | warn | Topic has an empty `cards: []` list |
| `W008` | `mcq-multiple-single-correct` | warn | `selection: multiple` MCQ has only `1` correct option |
| `W009` | `cloze-nonsequential-index` | warn | Cloze indices have gaps (e.g., `c1`, `c3` without `c2`) |
| `W010` | `draft-cards-present` | info | Topic contains `status: draft` cards omitted from default builds |
| `W011` | `duplicate-prompt` | warn | Within-topic near-duplicate prompt (exact match or Jaccard `>= 0.85` on `>= 4` tokens) |
| `W012` | `cloze-excessive-deletions` | warn | Distinct cloze indices exceed `max_cloze_deletions` (default `5`) |
| `W013` | `unknown-code-lang` | warn | Snippet `lang` (or extension/fallback) unrecognized by `syntect` |

---

## 8. Authoring & Verification Workflow

Always execute these checks after final deck edits (if `abrufen` is not yet installed, download the prebuilt release binary from GitHub Releases rather than compiling from source — see [`references/verification-and-qa.md`](references/verification-and-qa.md)):

1. **Strict schema & cross-deck lint:**
   `abrufen lint --strict --deny-warnings decks/` → exit `0`, 0 errors, 0 warnings.
   *(Use `--standalone <file>` during isolated single-file authoring; always run full `decks/` before committing.)*
2. **YAML formatting lint (`.yamllint.yml`):**
   `yamllint decks/` → exit `0`.
3. **Hierarchy & count inspection:**
   `abrufen inspect decks/` (or `abrufen inspect decks/<subject>/`) → confirm Anki deck paths, active card counts, and zero unexpected drafts.
4. **Static hygiene, rendering traps & runtime code execution:**
   - Run automated checks for `'"`, `{{{c[0-9]`, `}}}` cloze collisions, empty clozes (`{{cN::}}`), nested backticks, `''''`, and dead `comparison` rows (identical values across all columns) — see [`references/verification-and-qa.md`](references/verification-and-qa.md).
   - Run standalone `code-output` and `bug-hunt` snippets in their native runtime (`node` for JS/TS, `python3` for Python) to confirm exact stdout/errors and bug reproduction.
   - For multi-file deck batches, run a read-only audit pass checking difficulty balance (avoid >40% `easy`), `bug-hunt` prompt/code alignment, and cross-subpart deduplication before the final build.
5. **Deterministic `.apkg` build:**
   `abrufen build --strict --deny-warnings decks/` → cleanly updates `dist/all-decks.apkg`.
