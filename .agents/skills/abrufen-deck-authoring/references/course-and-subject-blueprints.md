# Course, LeetCode & Subject Deck Blueprints

Use these blueprints to structure new Abrufen decks consistently across subjects while matching existing repo conventions.

---

## 1. Multi-Part Course Decks (e.g., `decks/fullstackopen/`)

### Directory & Manifest Layout
```text
decks/<course-slug>/
├── _deck.yaml                         # Course root segment, shared language/code_language, course tags
├── 00-<part-0-slug>/
│   ├── _deck.yaml                     # directory.name: "00. <Part Title>", part-specific stack & tags
│   ├── 01-<subpart-a-slug>.yaml       # topic.id: <course>.00.<slug>, topic.name: "0a. <Subpart Title>"
│   └── 02-<subpart-b-slug>.yaml
├── 01-<part-1-slug>/
│   ├── _deck.yaml
│   └── 01-<subpart-a-slug>.yaml
...
```

### Metadata Conventions
- **Course `_deck.yaml`:** Sets `directory.name`, `stack.language`, shared `tags` (e.g., `fullstackopen`, `web-dev`), and `defaults.code_language`.
- **Part `_deck.yaml`:** Sets `directory.name: "<NN>. <Part Title>"`, part-specific `stack` (e.g., `{ language: javascript, framework: react }` or `{ language: javascript, framework: express, runtime: nodejs }`), and `tags: [part<N>, <tech>, topic::<part-slug>]`.
- **Subpart `.yaml`:**
  - Zero-padded sequence filename: `01-<slug>.yaml` (`a`), `02-<slug>.yaml` (`b`), etc.
  - `topic.id`: `<course>.<NN>.<subpart-slug>` (e.g., `fso.02.getting-data-from-server`).
  - `topic.name`: `"<N><letter>. <Subpart Title>"` (matches official course title).
  - `topic.tags`: `[subpart::<N><letter>, <2-4 core concept tags>]`.
  - `topic.sources`: `[<part overview URL>, <exact subpart URL>]`.
  - `topic.related`: chain sequentially to the immediately preceding subpart's `topic.id` (e.g., `2a` → `fso.01.complex-state-debugging`, `2b` → `fso.02.rendering-a-collection-modules`).
  - **Zero card-level `stack` overrides** inside a subpart file (prevents `W003`).

### Coverage & Sizing Guidelines for Course Subparts
- **Ground in the latest live syllabus** before planning—never author from memory (e.g., Node `node --watch` replacing `nodemon`, Express 5, Mongoose 8 `{ family: 4 }` + `findById`/`save`, ESLint 9 flat config `eslint.config.mjs`).
- **Size naturally to subpart density (roughly 25–85 cards, max 100):**
  - Intro/logistics subparts: ~25–35 cards; tag optional administrative/grading cards (e.g., `topic::university-credits`) so self-learners can bulk-delete them.
  - Standard technical subparts: ~55–68 cards.
  - Heavy subparts with many exercises & runtime traps: ~65–80 cards.
- **Give exercises dedicated coverage:** Course exercises (e.g., Unicafe, Anecdotes, Courseinfo, Phonebook, Data for countries) hide the highest-value real-world pitfalls (`<table><tbody>` nesting, `Array.fill(0)` vs `fill({})`, partial `PUT` wiping fields, `Object.values(country.languages)`, unanchored regexes, Morgan before `express.json()`). Never compress 5 exercises into one 5-cloze card.
- **Cross-subpart deduplication:** When an adjacent subpart revisits a topic (e.g., `dotenv` in 3c vs. production DB debugging in 3d), keep the foundational card in the earlier subpart and focus the later subpart's card on the new angle (e.g., `502 Bad Gateway` / `connecting to undefined` debugging).
- **Card-type mix target per 60-card subpart:**
  - `basic` + `basic-reversed`: ~15–20 (keep `basic` under 35%)
  - `cloze`: ~9–12
  - `bug-hunt`: ~7–11
  - `mcq`: ~6–8
  - `comparison`: ~4–7
  - `code-output`: ~3–6
  - `api`: ~3–5
- **Difficulty distribution:** Mix `easy`, `medium`, and `hard` realistically (e.g., ~25–35% `easy`, ~55–65% `medium`, ~5–15% `hard`).

---

## 2. LeetCode Problem & Section Overview Decks (`decks/leetcode/`)

### Layout
- `decks/leetcode/<NN-section>/_deck.yaml` → `directory.name: "<NN>. <Section Name>"`, `tags: [topic::<section-slug>]`.
- `decks/leetcode/<NN-section>/00-<section-slug>-overview.yaml` → `topic.id: lc.<section-slug>.overview`, `topic.name: "00. Pattern Recognition & Overview"`, 12–20 cards (`basic-reversed` pattern cues, `comparison` matrices, constraint-to-complexity `mcq`, cross-problem `cloze`).
- `decks/leetcode/<NN-section>/<NN-problem>.yaml` → `topic.id: lc.<NNNN>`, `topic.name: "<NN>. <Title>"`, 22–35 cards:
  1. `core` (`type: leetcode`) with full `topic.problem` metadata (`number`, `title`, `difficulty`, `platform`, `url`, `statement` with constraints, 2–3 `io_examples`), `patterns`, `intuition`, brute-force → optimal `approaches` with typed Python 3 code, `edge_cases`, `pitfalls`, `follow_ups`.
  2. Per-approach intuition & complexity (`basic` / `cloze`) distinguishing average vs. worst-case and auxiliary vs. output space.
  3. Loop invariants, index expressions, and recurrences (`cloze`).
  4. Concrete dry-run traces on tricky inputs (`code-output`).
  5. 2+ semantic `bug-hunt` cards (self-reuse, off-by-one, `[[]] * n` aliasing, wrong update order).
  6. Approach/data-structure trade-off table (`comparison`).
  7. Constraint-driven `mcq` and follow-up variants (`basic`).

---

## 3. Language, Systems & API Deep-Dive Decks

- **Language core topics** (e.g., Rust Ownership, Python Closures, JS Event Loop): 20–40 cards; lean heavily on `code-output` traces, `bug-hunt` compiler/runtime traps, and `api` cards.
- **Systems & architecture topics** (e.g., Caching, Sharding, HTTP/TLS, Deployment): 20–40 cards; lean on `comparison` trade-off matrices, failure-mode `mcq`, back-of-the-envelope `cloze`, and protocol `basic` cards.
- **Narrow API / CLI references**: 10–20 cards; focused `api` cards with runnable `code_examples` and 2+ `bug-hunt` misuse gotchas.
