# AGENTS.PROJECT.md

Project-specific addendum to `AGENTS.md` for **Abrufen**.

## 1. Stack & Toolchain Commands
- **Stack:** Rust 2024 workspace (6 crates: `abrufen-schema`, `abrufen-lint`, `abrufen-render`, `abrufen-apkg`, `abrufen-sync`, `abrufen-cli`), YAML 1.2 (`serde-saphyr`), JSON Schema Draft 2020-12 (`schemas/abrufen.schema.json`), Nix flake (`flake.nix`), and Python 3 for LeetCode reference implementations.
- **DevShell:** Enter with `nix develop` (provides `cargo`, `cargo-nextest`, `check-jsonschema`, `yamllint`, `jq`, `sqlite`, `taplo`, plus `menu` aliases `check`, `clippy`, `fmt`, `schema-check`, `tests`).
- **Deck CLI commands** (run `abrufen` from the Nix package/PATH or `cargo run --bin abrufen --`):
  - `abrufen lint --strict --deny-warnings decks/` — validate YAML 1.2 syntax, JSON Schema v1, and all lint rules (`E001`–`E015`, `W001`–`W013`).
  - `abrufen inspect decks/
abrufen preview decks/ --format text` — inspect resolved Anki deck hierarchy, card counts, and tags (`--format table|json|dot`).
  - `abrufen build decks/` — compile deterministic `.apkg` archive to `dist/all-decks.apkg` (configured in `abrufen.toml`; pass `--include-drafts` to inspect draft cards or `--watch` for live rebuilds).
  - `abrufen sync decks/ --dry-run` — preview incremental AnkiConnect sync plan without mutating Anki.

## 2. Deck Directory & Ordering Convention
- **Layout:** `decks/leetcode/<NN-section>/<NN-problem>.yaml` using two-digit zero-padded prefixes matching NeetCode / Blind 75 ordering (e.g., `decks/leetcode/01-arrays-and-hashing/03-two-sum.yaml`).
- **Section overview file:** `00-<section-slug>-overview.yaml` in each section directory (e.g., `00-arrays-and-hashing-overview.yaml`, `topic.name: "00. Pattern Recognition & Overview"`).
- **`_deck.yaml` hierarchy (`kind: directory`):**
  1. `decks/_deck.yaml` — sets `directory.root: true` (stops upward inheritance without adding a `"Decks"` segment) plus global `defaults` and `build` settings.
  2. `decks/leetcode/_deck.yaml` — sets `directory.name: LeetCode`, Python `stack` / `code_language`, shared tags (`dsa`, `leetcode`), and `defaults.generate: [intuition, complexity, edge-cases, code]`.
  3. `decks/leetcode/<NN-section>/_deck.yaml` — sets `directory.name: "<NN>. <Section Name>"` and `topic::<section-slug>` tag.
- Resolved Anki deck names inherit automatically as `LeetCode::<NN>. <Section Name>::<topic.name>`. Omit `topic.deck_override` unless intentionally breaking out of the directory hierarchy.

## 3. Identifier Conventions
- **`topic.id`** (`LogicalId`, `^[a-z0-9][a-z0-9._-]*$`, globally unique):
  - LeetCode problems: zero-padded 4-digit problem number `lc.<NNNN>` (e.g., `lc.0001`, `lc.0217`).
  - Section overviews: `lc.<section-slug>.overview` (e.g., `lc.arrays-hashing.overview`).
- **`card.id`** (`LocalCardId`, `^[a-zA-Z0-9_.-]+$`, unique per topic file, compiled as `<topic.id>::<card.id>`):
  - Mandatory on every card (prevents `W006` and keeps Anki note GUIDs stable across reorders).
  - Use semantic kebab-case names: `core`, `approach-<slug>-intuition`, `approach-<slug>-complexity`, `invariant-<slug>`, `trace-<slug>`, `bug-<slug>`, `tradeoff-<slug>`, `edge-<slug>`, `followup-<slug>`.

## 4. Target LeetCode Card Depth
Author each LeetCode problem topic for comprehensive interview recall (within `max_cards_per_topic = 100` in `abrufen.toml`):
- **`core` (`leetcode`):** 4-facet card (`intuition`, `complexity`, `edge-cases`, `code`) with complete `topic.problem` metadata (number, title, difficulty, URL, statement with constraints, `io_examples`), all viable approaches (brute-force through optimal) with runnable Python implementations, `edge_cases`, `pitfalls`, and `follow_ups`.
- **Per-approach drills (`basic` / `cloze`):** Dedicated cards for every approach's core intuition, mechanics, and time/space complexity derivation.
- **Invariants & formulas (`cloze`):** Targeted deletions on loop invariants, recurrence/index formulas, and complexity bounds.
- **Dry-run traces (`code-output`):** Step-by-step execution traces on tricky or representative inputs.
- **Bug hunts (`bug-hunt`):** Multiple cards isolating real failure modes (self-reuse, off-by-one, shallow-copy aliasing, wrong update order, boundary handling).
- **Trade-offs (`comparison`):** Structured tables comparing approaches, data structures, or related problem constraints.
- **Edge cases & follow-ups (`mcq` / `basic`):** Constraint-driven technique selection, boundary cases, and follow-up variants.

See `.agents/skills/abrufen-deck-authoring/SKILL.md` for full YAML authoring rules, card schemas, quoting/MathJax traps, and lint codes, and `guides/README.md` for modular subject/topic authoring guides (`guides/dsa/`, `guides/systems/`, `guides/languages/`).

## 5. Verification Expectations for Deck Changes
Run all of the following after final deck edits:
1. **Schema & strict lint:** `abrufen lint --strict --deny-warnings decks/` exits `0` with zero errors and zero warnings.
2. **Deterministic build:** `abrufen build decks/` succeeds and updates `dist/all-decks.apkg`.
3. **Python functional tests:** Execute all Python code snippets in modified/added deck files (`approaches[].implementations`, `code-output`, and `bug-hunt` verifying `bad_code` reproduces the stated bug while `good_code` passes) against representative and edge-case inputs using `python3`.
