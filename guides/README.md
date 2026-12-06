# Abrufen Authoring Guides

Modular, subject-specific authoring guides for creating high-retention **Abrufen** YAML 1.2 flashcard decks (`schemas/abrufen.schema.json`). Pair these content guides with `.agents/skills/abrufen-deck-authoring/SKILL.md` for exact YAML schema rules, quoting/MathJax traps, and lint codes (`E001`–`E015`, `W001`–`W010`).

---

## Guide Index

| Guide | Scope | Read When |
| --- | --- | --- |
| [`guides/README.md`](README.md) | Universal quality rubric, 10 card types, anti-patterns, sizing, GUID discipline | Starting any new deck or auditing card quality |
| [`guides/dsa/leetcode-problem-blueprint.md`](dsa/leetcode-problem-blueprint.md) | 22+ card blueprint for every LeetCode problem file | Authoring any `decks/leetcode/<NN-section>/<NN-problem>.yaml` |
| [`guides/dsa/arrays-and-hashing.md`](dsa/arrays-and-hashing.md) | Hash sets/maps, canonical keys, frequency buckets, prefix/suffix, 2D bitmasks | Authoring Arrays & Hashing decks or overviews |
| [`guides/dsa/two-pointers-and-sliding-window.md`](dsa/two-pointers-and-sliding-window.md) | Sorted opposite-ends, fast/slow, fixed/variable windows, monotonic deque | Authoring Two Pointers or Sliding Window decks |
| [`guides/dsa/trees-and-graphs.md`](dsa/trees-and-graphs.md) | DFS/BFS, cycles, topological sort, Union-Find, Dijkstra/Bellman-Ford/MST | Authoring Trees, Graphs, or Shortest Path decks |
| [`guides/dsa/dynamic-programming.md`](dsa/dynamic-programming.md) | State design, recurrences, memoization vs. tabulation, space optimization | Authoring 1D/2D/Knapsack/Interval/LCS/LIS DP decks |
| [`guides/systems/system-design.md`](systems/system-design.md) | Capacity math, scaling, caching, sharding, CAP/PACELC, queues, failure modes | Authoring System Design & Distributed Systems decks |
| [`guides/languages/rust.md`](languages/rust.md) | Ownership, lifetimes, `Result`, traits, smart pointers, iterators, `Send`/`Sync` | Authoring Rust language or concurrency decks |
| [`guides/languages/python.md`](languages/python.md) | Object model, `dict`/`set` internals, stdlib complexities, closures, GIL/`asyncio` | Authoring Python internals or idiom decks |

---

## 1. Universal Flashcard Quality Rubric

Every card must pass four gates before it belongs in a deck:

1. **Atomicity (Minimum-Information Principle):** Test **one** discrete fact, invariant, complexity bound, failure mode, or decision boundary per card. Split multi-part answers ("list 5 pros and 5 cons") into focused cards (`comparison` for structured matrices, `cloze` for formulas, `basic` for single mechanisms).
2. **Active Recall over Passive Recognition:** Prompts must force retrieval of *why*, *when*, or *what breaks*, not yes/no recognition.
   - Weak: *"Is HashMap lookup $O(1)$?"*
   - Strong: *"Under what condition does hash-table lookup degrade from $O(1)$ to $O(n)$, and how does Python mitigate hash-flooding?"*
3. **Self-Contained Context:** A card appears in isolation during review months later. Always state the domain, input constraints, and language/runtime assumptions inside the prompt—never write *"In the previous problem..."* or *"In Approach 2..."*.
4. **Verifiable Grounding:** Every code snippet must execute cleanly; every `bug-hunt` `bad_code` must demonstrably fail on a concrete counterexample; every complexity bound must distinguish average vs. worst-case and auxiliary vs. output space.

---

## 2. When to Use Each of the 10 Abrufen Card Types

Choose the card type that best matches the cognitive skill being tested—do not default to `basic` for everything.

| Card Type | Primary Cognitive Skill | Best Used For | Required Fields |
| --- | --- | --- | --- |
| `basic` | Conceptual recall, intuition, "why" explanations | Approach rationale, edge-case handling, follow-up adaptations, proof sketches | `front`, `back` |
| `basic-reversed` | Bidirectional cue ↔ concept mapping | Problem cue ↔ algorithmic pattern, term ↔ definition, complexity class ↔ constraint ceiling | `front`, `back` |
| `cloze` | Exact recall of invariants, formulas, syntax, bounds | Loop invariants, recurrence relations, index math, complexity expressions, key code lines | `text` (sequential `{{c1::...}}`, no gaps → `W009`) |
| `mcq` | Discrimination under pressure & trap resistance | Complexity traps, constraint-driven approach selection, CAP/consistency trade-offs | `prompt`, `options` (`>=2`, `why` on every option; no positional text when `shuffle: true` → `W001`) |
| `code-output` | Mental execution & state tracing | Dry-run traces on tricky inputs, mutation/aliasing effects, Rust drop/move order, Python closures | `code`, `output`, `explanation` (+ `gotcha`) |
| `bug-hunt` | Debugging & invariant violation detection | Off-by-one, self-reuse, shallow-copy aliasing, borrow-checker errors, wrong loop order | `bad_code`, `good_code`, `bug` (+ `explanation`) |
| `comparison` | Structured trade-off synthesis | Comparing 2–5 approaches, data structures, protocols, or language primitives side-by-side | `items` (`>=2`), `criteria` (`values.len() == items.len()` → `E009`) |
| `api` | Idiomatic standard-library & primitive fluency | Language APIs (`collections.Counter`, `heapq`, `Iterator::fold`, `Rc::clone`), signatures, complexity | `symbol`, `summary` (+ `signature`, `when_to_use`, `code_examples`, `alternatives`, `bidirectional`) |
| `leetcode` | Multi-facet canonical problem reference | The `core` card of a LeetCode topic (`generate: [intuition, complexity, edge-cases, code]`) | `intuition`, `approaches` (+ `topic.problem` to avoid `W005`) |
| `custom` | Specialized Anki note types outside built-ins | Domain templates requiring custom fields and a named `model` (`E014` if missing) | `fields`, `model` (or `defaults.model`) |

---

## 3. Anti-Patterns to Reject

Reject and rewrite any card exhibiting these failure modes:

- **Orphaned pronouns / cross-card coupling:** *"Why does this approach fail on duplicates?"* without naming the problem and approach.
- **Laundry-list backs:** Unstructured 8-bullet walls of text on a `basic` card. Convert to a `comparison` table or split into atomic cards.
- **Trivial cloze deletions:** Clozing stop-words or obvious verbs (`{{c1::returns}}`) instead of the load-bearing invariant, bound, or operator (`{{c1::<=}}`, `{{c1::O(n \log k)}}`).
- **Over-clozing:** 6+ independent deletions in one paragraph. Cap at **1–3 tightly coupled deletions** per `cloze` card (or group coupled tokens under the same `c1` index when they must be recalled together).
- **Positional MCQ options:** `"All of the above"`, `"Both A and B"`, `"Option 2"` with `shuffle: true` (triggers `W001`, error under `--strict`).
- **Unexplained MCQ distractors:** Every `mcq` option—correct and incorrect—should carry a concise `why` explaining *why* it holds or fails.
- **Synthetic/toy `bug-hunt` bugs:** Syntax typos (`pritn`) or missing colons. Every `bug-hunt` must isolate a **semantic or subtle runtime/logic bug** with a concrete failing input.
- **Unquoted YAML/MathJax hazards:** Double-quoted MathJax (`"$O(n \log n)$"` corrupts `\l` or `\t`), unquoted `"Yes"`/`"No"`/`"true"` booleans in comparison tables, or plain scalars containing `: `. Always use literal block scalars (`|`) or single quotes (`'...'`) for MathJax.
- **Missing `topic.id` or `card.id`:** Omitting `card.id` triggers `W006` and breaks Anki review history on reorder.

---

## 4. Target Card Counts by Topic Size

`abrufen.toml` enforces `max_cards_per_topic = 100` (`W002` under `--strict`). Aim for dense, non-redundant coverage matched to scope:

| Topic Scope | Target Card Count | Composition Guidance |
| --- | --- | --- |
| **Section Overview** (`00-*-overview.yaml`) | 12–20 cards | Pattern-recognition `basic-reversed`, `comparison` matrices, constraint-to-complexity `mcq`, cross-problem `cloze` invariants |
| **Single LeetCode Problem** (`<NN>-<slug>.yaml`) | 22–35 cards | Follow [`guides/dsa/leetcode-problem-blueprint.md`](dsa/leetcode-problem-blueprint.md) (1 `leetcode` `core` + 21+ targeted drills) |
| **DSA Algorithm Deep-Dive** (e.g., Dijkstra, Union-Find) | 18–30 cards | Invariants (`cloze`), implementations (`code-output`), 3+ `bug-hunt`, `comparison` vs. alternatives, complexity `mcq` |
| **System Design Topic** (e.g., Caching, Sharding) | 20–35 cards | Back-of-the-envelope `cloze`, architecture `comparison`, failure-mode `mcq`, protocol/mechanism `basic` |
| **Language Core Topic** (e.g., Rust Lifetimes, Python Closures) | 20–35 cards | Heavy `code-output`, `bug-hunt`, `api`, and mental-model `basic`/`cloze` cards |
| **Narrow Subtopic / API Reference** | 8–15 cards | Focused `api`, `code-output`, and 2+ `bug-hunt` gotchas |

If a topic naturally exceeds ~45 cards, split it into cohesive subtopic files under the same directory `_deck.yaml` rather than stuffing one file toward the 100-card ceiling.

---

## 5. Stable GUID & Identifier Discipline

Abrufen derives deterministic Anki note GUIDs from `<topic.id>::<card.id>`. Changing either identifier after syncing orphans review history in Anki.

1. **`topic.id`** (`^[a-z0-9][a-z0-9._-]*$`, globally unique):
   - LeetCode problems: `lc.<NNNN>` (zero-padded 4 digits, e.g., `lc.0001`, `lc.0128`).
   - Section overviews: `lc.<section-slug>.overview` (e.g., `lc.arrays-hashing.overview`).
   - Non-LeetCode subjects: `<domain>.<subtopic>` (e.g., `sys.caching`, `rust.ownership`, `py.closures`).
2. **`card.id`** (`^[a-zA-Z0-9_.-]+$`, unique within the topic file, **mandatory**):
   - Always use stable, semantic kebab-case prefixes:
     - `core` — canonical `leetcode` card
     - `constraints-<slug>` — constraint-to-complexity deduction
     - `approach-<slug>-intuition`, `approach-<slug>-complexity` — per-approach drills
     - `invariant-<slug>`, `formula-<slug>` — `cloze` invariants & recurrences
     - `trace-<slug>` — `code-output` dry runs
     - `bug-<slug>` — `bug-hunt` cards
     - `api-<slug>` — `api` primitive cards
     - `tradeoff-<slug>` — `comparison` matrices
     - `trap-<slug>` — `mcq` complexity/design traps
     - `cue-<slug>` — `basic-reversed` pattern cues
     - `edge-<slug>`, `followup-<slug>`, `comm-<slug>` — edge cases, follow-ups, interview progression
3. **Never renumber or rename existing IDs** when inserting or reordering cards. To retire a card without losing history, set `status: suspended` rather than reusing its `id` for a different question.

---

## 6. Pre-Delivery Verification Checklist

Before finishing any deck edit:
1. `abrufen lint --strict --deny-warnings decks/` exits `0` (0 errors, 0 warnings).
2. `abrufen inspect decks/` confirms deck hierarchy, card counts, and tags.
3. `abrufen build decks/` succeeds cleanly.
4. Execute every runnable code snippet (`approaches[].implementations`, `code-output`, and `bug-hunt` proving `bad_code` fails while `good_code` passes) in the target language runtime.
