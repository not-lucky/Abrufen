# LeetCode Problem Blueprint (22+ Card Standard)

Standard authoring blueprint for every LeetCode problem deck (`decks/leetcode/<NN-section>/<NN-problem>.yaml`). Each problem file should deliver **22 to 35 high-signal cards** so a learner can move cold from reading the prompt to delivering a bug-free, interview-grade solution with proofs and follow-ups.

---

## 1. File Header & `topic` Metadata

Every LeetCode problem file must begin with:

```yaml
# yaml-language-server: $schema=../../../schemas/abrufen.schema.json
# LeetCode #<N>: <Title> (<Section> #<NN>).
# Covers <primary approaches, key invariants, and trade-offs>.
schema_version: 1
defaults:
  difficulty: easy # easy | medium | hard
topic:
  id: lc.<NNNN> # zero-padded 4 digits, e.g. lc.0001
  name: "<NN>. <Title>"
  summary: One-sentence synthesis naming the optimal technique and complexity.
  problem:
    number: <N>
    title: <Title>
    difficulty: easy # easy | medium | hard
    platform: leetcode
    url: https://leetcode.com/problems/<slug>/
    statement: >-
      Full, self-contained problem statement including ALL numerical constraints
      (n bounds, value ranges, sign/zero/duplicate/uniqueness guarantees).
    io_examples:
      - input: "..."
        output: "..."
        explanation: "Standard representative case."
      - input: "..."
        output: "..."
        explanation: "Boundary or trap case (duplicates, negatives, empty/single element)."
  tags:
    - <pattern-tag-1>
    - <pattern-tag-2>
  sources:
    - https://leetcode.com/problems/<slug>/
  related:
    - lc.<section-slug>.overview
    # Only include topic.ids that ALREADY exist in decks/ (else W004).
```

---

## 2. Required 22+ Card Blueprint

Every LeetCode problem file must cover all **13 dimensions** below. Minimum count is **22 cards** (1 `core` card generating 4 Anki notes + 21 targeted cards); harder problems with 3+ viable approaches naturally land at 26–35 cards.

| # | Dimension | Card Type(s) | Min Cards | `card.id` Prefix | What Must Be Tested |
| --- | --- | --- | --- | --- | --- |
| 1 | **Canonical Multi-Facet Core** | `leetcode` | 1 | `core` | Full `intuition`, all approaches (brute force → intermediate → optimal) with runnable typed Python 3 code, `edge_cases`, `pitfalls`, `follow_ups`, `patterns`, `hint`. |
| 2 | **Problem & Constraints-to-Complexity Deduction** | `basic` or `mcq` | 1 | `constraints-<slug>` | Deduce target time/space ceiling from constraints (e.g., $n \le 10^5 \Rightarrow O(n \log n)$ or $O(n)$, ruling out $O(n^2)$; value range $[-10^9, 10^9] \Rightarrow$ no direct-index array). |
| 3 | **Brute Force Intuition & Exact Derivation** | `basic` + `cloze` | 2 | `approach-brute-intuition`, `approach-brute-complexity` | Why brute force is correct, exact operation count ($\frac{n(n-1)}{2}$ pairs, $2^n$ subsets, etc.), and *which* redundant work motivates optimization. |
| 4 | **Every Intermediate / Alternative Approach** | `basic` / `cloze` | 2–4 | `approach-<alt>-intuition`, `approach-<alt>-complexity` | Every distinct intermediate step (e.g., sorting + two pointers, two-pass hash map, min-heap of size $k$, memoized recursion) gets intuition + exact time/space derivation. |
| 5 | **Optimal Invariant + Amortized/Worst-Case Proof** | `basic` + `cloze` | 2–3 | `approach-optimal-intuition`, `approach-optimal-proof` | The loop/data-structure invariant that makes the optimal solution correct, plus an explicit amortized or worst-case proof (e.g., each element pushed/popped at most once, or hash worst-case $O(n^2)$ vs. expected $O(n)$). |
| 6 | **Invariant, Formula, Complexity & Code Cloze Drills** | `cloze` | 3–4 | `invariant-<slug>`, `formula-<slug>`, `code-<slug>` | Active-recall deletions on: (a) key loop invariant/guard, (b) index/math/recurrence formula, (c) time & auxiliary-vs-output space complexity, (d) the 1–3 load-bearing code lines. |
| 7 | **Dry-Run Traces (Standard & Edge Inputs)** | `code-output` | 2 | `trace-standard`, `trace-edge` | One trace on a representative multi-step input and one on a tricky edge input (duplicates, negatives, zeros, ties, single element). Step-by-step state table in `explanation` + `gotcha`. |
| 8 | **3 Distinct Bug Hunts** | `bug-hunt` | 3 | `bug-<failure-mode>` | **Minimum 3** distinct, realistic failure modes (never syntax typos). Each `bad_code` must demonstrably fail on a concrete input stated in `bug`/`explanation`, and `good_code` must pass. |
| 9 | **Key Language Primitives (`api`)** | `api` | 1–2 | `api-<primitive>` | Idiomatic stdlib primitives central to the problem (e.g., `collections.Counter`, `dict.get`, `defaultdict`, `heapq.heappush`, `bisect_left`, `ord(c) - ord('a')`) with signature, complexity, `when_to_use`, and pitfalls. |
| 10 | **Trade-Off Matrix** | `comparison` | 1 | `tradeoff-approaches` | Compare all approaches (brute → intermediate → optimal) across: Time (avg/worst), Auxiliary Space, Input Mutated?, Streaming/Sorted Support, and When to Pick. |
| 11 | **Complexity & Subtlety Traps** | `mcq` | 1–2 | `trap-<slug>` | High-discrimination multiple-choice traps (e.g., confusing $O(n \cdot k \log k)$ vs. $O(n \cdot k)$, forgetting output space vs. auxiliary space, mistaking nested loops for $O(n^2)$ when amortized $O(n)$). Include `why` on **every** option; no positional wording (`W001`). |
| 12 | **Cue-to-Pattern Recall** | `basic-reversed` | 1 | `cue-<slug>` | Bidirectional mapping: *Front:* concrete problem signal / constraint cue → *Back:* exact algorithmic pattern + canonical invariant. |
| 13 | **Edge Cases, Follow-Ups & Interview Communication** | `basic` | 2–3 | `edge-<slug>`, `followup-<slug>`, `comm-progression` | (a) Dedicated edge-case card (empty, size 1, all identical, overflow/negatives), (b) concrete follow-up adaptation (sorted input, streaming, $O(1)$ space, Unicode, k-way generalization), (c) interview progression card: how to narrate brute force → bottleneck → optimal → complexity → dry-run cleanly in 30–45 seconds. |

---

## 3. Constraints-to-Complexity Reference Table

Use this mapping when writing Dimension 2 (`constraints-*`) and Dimension 11 (`trap-*`) cards:

| Max $n$ | Typical Target Time | Feasible Patterns | Ruled Out |
| --- | --- | --- | --- |
| $n \le 12$ | $O(n!)$ or $O(2^n \cdot n)$ | Permutations, backtracking, bitmask DP | — |
| $n \le 20$–$25$ | $O(2^n)$ or $O(2^n \cdot n)$ | Subsets, meet-in-the-middle ($n \le 40$), bitmask DP | $O(n!)$ |
| $n \le 100$–$500$ | $O(n^3)$ | Floyd-Warshall, interval DP, 3-nested DP | $O(2^n)$ |
| $n \le 2 \times 10^3$–$5 \times 10^3$ | $O(n^2)$ | 2D DP, pairwise scans, simple graph adjacency matrix | $O(n^3)$ |
| $n \le 10^5$–$5 \times 10^5$ | $O(n \log n)$ or $O(n)$ | Sorting, binary search, heap, merge sort, hash map, two pointers, sliding window, monotonic stack | $O(n^2)$ |
| $n \le 10^6$–$10^7$ | $O(n)$ | Linear scan, bucket/counting sort, prefix sums, bit manipulation | $O(n \log n)$ (tight) |
| $n \ge 10^9$ | $O(\log n)$ or $O(\sqrt{n})$ or $O(1)$ | Binary search on answer, matrix exponentiation, math/closed form | $O(n)$ |

---

## 4. Quality Rules for Specific Card Types in LeetCode Decks

### `core` (`type: leetcode`)
- Order `approaches` strictly from **worst to best** (Brute Force → Intermediate(s) → Optimal).
- Every approach must include at least one clean, type-annotated Python 3 `implementation` that runs standalone without hidden imports (explicitly import `from collections import Counter, defaultdict, deque`, `import heapq`, etc., when used).
- Distinguish **auxiliary space** (extra memory beyond input and required output) from **total space** explicitly in `space` or `notes`.
- `intuition` must follow a 3-part rhythm: **Problem reframing** → **Key constraints** → **Core invariant**.

### `bug-hunt` (3 Distinct Failure Modes)
Select bugs from **different** categories rather than repeating the same mistake:
1. **Invariant / Order-of-Operations Bug:** e.g., inserting before lookup (self-reuse), updating `dp[i]` before reading `dp[i-1]` in a rolled array, advancing the wrong pointer.
2. **Boundary / Off-by-One / Edge-Case Bug:** e.g., `while left < right` vs `<=`, missing empty/single-element guard, wrong base case, ignoring negative numbers or zeros.
3. **Language / Data-Structure Pitfall:** e.g., `[[]] * n` shallow aliasing, mutating a `dict`/`list` while iterating, unhashable `list` as dict key, iterating over `nums` instead of `set(nums)`, integer division `//` rounding toward $-\infty$ on negatives in Python.

### `code-output` (Dry-Run Traces)
- Print or return a concise, unambiguous value (single line or small JSON-like list/dict).
- Quote boolean/null outputs (`"True"`, `"False"`, `"None"`) to prevent YAML type coercion.
- In `explanation`, walk through each iteration with a compact state trace (index, variables, data structure snapshot) so the learner can verify *where* their mental execution diverged.

### `comm-progression` (Interview Communication Card)
Structure the `back` as a 4-beat interview script:
1. **Clarify:** 2–3 high-signal questions to ask before coding (duplicates, negatives, mutability, empty input, multiple answers).
2. **Baseline:** State brute force in 1 sentence + identify the exact bottleneck operation.
3. **Optimize:** Name the data structure / invariant that eliminates the bottleneck + state exact time & auxiliary space.
4. **Verify:** Name the 2 concrete edge cases you will dry-run before finishing.

---

## 5. Verification Script Pattern

After authoring a LeetCode YAML file, validate both Abrufen lint and Python correctness:

```bash
abrufen lint --strict --deny-warnings decks/
abrufen build decks/
```

Then run a short `python3` verification script over the YAML file to:
1. Execute every `approaches[].implementations[].code` against all `io_examples` plus edge cases.
2. Execute every `code-output` snippet and assert exact match against `output`.
3. Execute every `bug-hunt` snippet and assert `bad_code` fails (wrong output or exception) on the documented counterexample while `good_code` passes.
